use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use crate::models::{Sprint, Goal, ChatMessage};
use tauri::Manager;
use std::fs;
use std::path::PathBuf;

pub fn get_db_path(app_handle: &tauri::AppHandle) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().context("Failed to get app data directory")?;
    fs::create_dir_all(&data_dir).context("Failed to create data directory")?;
    let db_file = if cfg!(debug_assertions) { "debug.sqlite" } else { "data.sqlite" };
    Ok(data_dir.join(db_file))
}

pub fn get_conn(app_handle: &tauri::AppHandle) -> Result<Connection> {
    let path = get_db_path(app_handle)?;
    let mut conn = Connection::open(path).context("Failed to open database")?;

    // WAL gives better concurrency and crash safety.
    // busy_timeout prevents immediate SQLITE_BUSY errors when async commands overlap.
    // foreign_keys must be enabled per-connection — SQLite leaves it OFF by default.
    conn.execute_batch("
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA busy_timeout = 5000;
        PRAGMA foreign_keys = ON;
    ")?;

    run_migrations(&mut conn)?;
    Ok(conn)
}

// ---------------------------------------------------------------------------
// Migration system
// ---------------------------------------------------------------------------

fn schema_version(conn: &Connection) -> Result<i32> {
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name='schema_version'",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(0);
    }
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |row| row.get(0),
    ).context("Failed to read schema version")
}

fn run_migrations(conn: &mut Connection) -> Result<()> {
    let version = schema_version(conn)?;

    if version < 1 {
        // Distinguish between a brand-new install and an existing DB that
        // pre-dates the migration system.
        let is_upgrade: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name='state'",
            [],
            |row| row.get(0),
        )?;
        if is_upgrade {
            migrate_upgrade_v1(conn)?;
        } else {
            migrate_fresh_v1(conn)?;
        }
    }

    // Future migrations go here: if version < 2 { migrate_v2(conn)?; }

    Ok(())
}

/// Full schema for a brand-new install — all constraints and indexes included.
fn migrate_fresh_v1(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch("
        CREATE TABLE schema_version (version INTEGER NOT NULL);

        -- Single-row table enforced by PK + CHECK.
        CREATE TABLE state (
            id     INTEGER PRIMARY KEY CHECK (id = 1),
            points INTEGER NOT NULL DEFAULT 100 CHECK (points >= 0)
        );
        INSERT INTO state (id, points) VALUES (1, 100);

        CREATE TABLE sprints (
            id         INTEGER PRIMARY KEY,
            status     TEXT NOT NULL CHECK (status IN ('active', 'completed')),
            created_at TEXT NOT NULL,
            ended_at   TEXT
        );
        -- Prevents two concurrent sprint_start calls from both succeeding.
        CREATE UNIQUE INDEX one_active_sprint ON sprints(status) WHERE status = 'active';

        CREATE TABLE goals (
            id          INTEGER PRIMARY KEY,
            sprint_id   INTEGER NOT NULL,
            description TEXT NOT NULL,
            stake       INTEGER NOT NULL CHECK (stake > 0),
            deadline    TEXT NOT NULL,
            evidence    TEXT,
            status      TEXT NOT NULL CHECK (status IN ('pending', 'accepted', 'failed', 'rejected')),
            attempts    INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
            FOREIGN KEY (sprint_id) REFERENCES sprints(id)
        );
        CREATE INDEX idx_goals_sprint_status ON goals(sprint_id, status);

        CREATE TABLE chat_history (
            id         INTEGER PRIMARY KEY,
            sprint_id  INTEGER NOT NULL,
            role       TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
            content    TEXT NOT NULL,
            created_at TEXT NOT NULL,
            FOREIGN KEY (sprint_id) REFERENCES sprints(id)
        );
        CREATE INDEX idx_chat_sprint ON chat_history(sprint_id);

        CREATE TABLE config (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE events (
            id           INTEGER PRIMARY KEY,
            timestamp    TEXT NOT NULL,
            event_type   TEXT NOT NULL,
            goal_id      INTEGER,
            points_delta INTEGER NOT NULL,
            description  TEXT NOT NULL,
            FOREIGN KEY (goal_id) REFERENCES goals(id)
        );

        CREATE TABLE journal (
            id         INTEGER PRIMARY KEY,
            date       TEXT NOT NULL UNIQUE,
            content    TEXT NOT NULL,
            created_at TEXT NOT NULL
        );

        INSERT INTO schema_version (version) VALUES (1);
    ")?;
    tx.commit()?;
    Ok(())
}

/// Upgrade an existing pre-migration database to v1.
/// Recreates tables with proper constraints while preserving all data.
///
/// PRAGMA foreign_keys cannot be changed inside a transaction, so we toggle
/// it around the transaction that does the table recreation.
fn migrate_upgrade_v1(conn: &mut Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;

    {
        let tx = conn.transaction()?;
        tx.execute_batch("
            CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);

            -- state: add enforced single-row PK and non-negative CHECK.
            -- The subquery safely handles an empty table or a NULL/negative balance.
            CREATE TABLE state_new (
                id     INTEGER PRIMARY KEY CHECK (id = 1),
                points INTEGER NOT NULL DEFAULT 100 CHECK (points >= 0)
            );
            INSERT INTO state_new (id, points) VALUES (1, (
                SELECT CASE
                    WHEN NOT EXISTS (SELECT 1 FROM state)                    THEN 100
                    WHEN (SELECT points FROM state LIMIT 1) IS NULL          THEN 100
                    WHEN (SELECT points FROM state LIMIT 1) < 0              THEN 0
                    ELSE (SELECT points FROM state LIMIT 1)
                END
            ));
            DROP TABLE state;
            ALTER TABLE state_new RENAME TO state;

            -- sprints: add CHECK on status.
            CREATE TABLE sprints_new (
                id         INTEGER PRIMARY KEY,
                status     TEXT NOT NULL CHECK (status IN ('active', 'completed')),
                created_at TEXT NOT NULL,
                ended_at   TEXT
            );
            INSERT INTO sprints_new SELECT id, status, created_at, ended_at FROM sprints;
            DROP TABLE sprints;
            ALTER TABLE sprints_new RENAME TO sprints;
            CREATE UNIQUE INDEX IF NOT EXISTS one_active_sprint ON sprints(status) WHERE status = 'active';

            -- goals: sprint_id NOT NULL, CHECK on status and stake.
            -- Rows with a NULL sprint_id are orphaned and dropped.
            CREATE TABLE goals_new (
                id          INTEGER PRIMARY KEY,
                sprint_id   INTEGER NOT NULL,
                description TEXT NOT NULL,
                stake       INTEGER NOT NULL CHECK (stake > 0),
                deadline    TEXT NOT NULL,
                evidence    TEXT,
                status      TEXT NOT NULL CHECK (status IN ('pending', 'accepted', 'failed', 'rejected')),
                attempts    INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
                FOREIGN KEY (sprint_id) REFERENCES sprints(id)
            );
            INSERT INTO goals_new
                SELECT id, sprint_id, description, stake, deadline, evidence, status, COALESCE(attempts, 0)
                FROM goals WHERE sprint_id IS NOT NULL;
            DROP TABLE goals;
            ALTER TABLE goals_new RENAME TO goals;
            CREATE INDEX IF NOT EXISTS idx_goals_sprint_status ON goals(sprint_id, status);

            -- chat_history: sprint_id NOT NULL, CHECK on role.
            CREATE TABLE chat_history_new (
                id         INTEGER PRIMARY KEY,
                sprint_id  INTEGER NOT NULL,
                role       TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
                content    TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY (sprint_id) REFERENCES sprints(id)
            );
            INSERT INTO chat_history_new
                SELECT id, sprint_id, role, content, created_at
                FROM chat_history WHERE sprint_id IS NOT NULL;
            DROP TABLE chat_history;
            ALTER TABLE chat_history_new RENAME TO chat_history;
            CREATE INDEX IF NOT EXISTS idx_chat_sprint ON chat_history(sprint_id);

            -- events: add FK on goal_id.
            CREATE TABLE events_new (
                id           INTEGER PRIMARY KEY,
                timestamp    TEXT NOT NULL,
                event_type   TEXT NOT NULL,
                goal_id      INTEGER,
                points_delta INTEGER NOT NULL,
                description  TEXT NOT NULL,
                FOREIGN KEY (goal_id) REFERENCES goals(id)
            );
            INSERT INTO events_new SELECT id, timestamp, event_type, goal_id, points_delta, description FROM events;
            DROP TABLE events;
            ALTER TABLE events_new RENAME TO events;

            -- journal was patched in via get_conn in the old code; ensure it exists.
            CREATE TABLE IF NOT EXISTS journal (
                id         INTEGER PRIMARY KEY,
                date       TEXT NOT NULL UNIQUE,
                content    TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            INSERT INTO schema_version (version) VALUES (1);
        ")?;
        tx.commit()?;
    }

    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

pub fn get_model(app_handle: &tauri::AppHandle) -> Result<String> {
    let conn = get_conn(app_handle)?;
    conn.query_row("SELECT value FROM config WHERE key = 'model'", [], |row| row.get(0))
        .context("Model not configured. Please run setup.")
}

pub fn get_strictness(app_handle: &tauri::AppHandle) -> Result<String> {
    let conn = get_conn(app_handle)?;
    Ok(conn.query_row("SELECT value FROM config WHERE key = 'strictness'", [], |row| row.get(0))
        .unwrap_or_else(|_| "strict".to_string()))
}

pub fn set_config(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO config (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Points
// ---------------------------------------------------------------------------

pub fn get_points(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT points FROM state", [], |row| row.get(0))
        .context("Failed to get points")
}

/// Atomically applies delta and returns the new balance.
pub fn update_points(conn: &Connection, delta: i64) -> Result<i64> {
    conn.query_row(
        "UPDATE state SET points = points + ?1 RETURNING points",
        params![delta],
        |row| row.get(0),
    ).context("Failed to update points")
}

// ---------------------------------------------------------------------------
// Sprints
// ---------------------------------------------------------------------------

pub fn get_active_sprint(conn: &Connection) -> Result<Option<Sprint>> {
    conn.query_row(
        "SELECT id, status, created_at, ended_at FROM sprints WHERE status = 'active' LIMIT 1",
        [],
        |row| Ok(Sprint {
            id: row.get(0)?,
            status: row.get(1)?,
            created_at: row.get(2)?,
            ended_at: row.get(3)?,
        }),
    ).optional().context("Failed to get active sprint")
}

pub fn get_all_sprints(conn: &Connection) -> Result<Vec<Sprint>> {
    let mut stmt = conn.prepare(
        "SELECT id, status, created_at, ended_at FROM sprints ORDER BY id DESC"
    )?;
    let sprints = stmt.query_map([], |row| Ok(Sprint {
        id: row.get(0)?,
        status: row.get(1)?,
        created_at: row.get(2)?,
        ended_at: row.get(3)?,
    }))?.collect::<Result<Vec<_>, _>>()?;
    Ok(sprints)
}

pub fn create_sprint(conn: &Connection) -> Result<i64> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO sprints (status, created_at) VALUES ('active', ?1)",
        params![now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn complete_sprint(conn: &Connection, sprint_id: i64) -> Result<()> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "UPDATE sprints SET status = 'completed', ended_at = ?1 WHERE id = ?2",
        params![now, sprint_id],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Goals
// ---------------------------------------------------------------------------

pub fn add_goal(conn: &Connection, sprint_id: i64, description: &str, stake: i64, deadline: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO goals (sprint_id, description, stake, deadline, status) VALUES (?1, ?2, ?3, ?4, 'pending')",
        params![sprint_id, description, stake, deadline],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn get_pending_goals(conn: &Connection, sprint_id: i64) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare(
        "SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts
         FROM goals WHERE sprint_id = ?1 AND status = 'pending'"
    )?;
    map_goals(stmt.query_map(params![sprint_id], goal_from_row)?)
}

pub fn get_all_sprint_goals(conn: &Connection, sprint_id: i64) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare(
        "SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts
         FROM goals WHERE sprint_id = ?1"
    )?;
    map_goals(stmt.query_map(params![sprint_id], goal_from_row)?)
}

pub fn get_all_goals(conn: &Connection) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare(
        "SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts
         FROM goals ORDER BY sprint_id DESC, id DESC"
    )?;
    map_goals(stmt.query_map([], goal_from_row)?)
}

pub fn get_goal(conn: &Connection, goal_id: i64) -> Result<Option<Goal>> {
    conn.query_row(
        "SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts
         FROM goals WHERE id = ?1",
        params![goal_id],
        goal_from_row,
    ).optional().context("Failed to get goal")
}

pub fn update_goal_status(conn: &Connection, goal_id: i64, status: &str, evidence: Option<&str>, attempts: i32) -> Result<()> {
    conn.execute(
        "UPDATE goals SET status = ?1, evidence = COALESCE(?2, evidence), attempts = ?3 WHERE id = ?4",
        params![status, evidence, attempts, goal_id],
    )?;
    Ok(())
}

fn goal_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get(0)?,
        sprint_id: row.get(1)?,
        description: row.get(2)?,
        stake: row.get(3)?,
        deadline: row.get(4)?,
        evidence: row.get(5)?,
        status: row.get(6)?,
        attempts: row.get(7)?,
    })
}

fn map_goals(
    mapped: rusqlite::MappedRows<'_, impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<Goal>>,
) -> Result<Vec<Goal>> {
    Ok(mapped.collect::<Result<Vec<_>, _>>()?)
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

pub fn log_event(conn: &Connection, event_type: &str, goal_id: Option<i64>, points_delta: i64, description: &str) -> Result<()> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO events (timestamp, event_type, goal_id, points_delta, description) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now, event_type, goal_id, points_delta, description],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Journal
// ---------------------------------------------------------------------------

pub fn get_journal_entry(conn: &Connection, date: &str) -> Option<String> {
    conn.query_row(
        "SELECT content FROM journal WHERE date = ?1",
        params![date],
        |row| row.get(0),
    ).optional().ok().flatten()
}

pub fn upsert_journal_entry(conn: &Connection, date: &str, content: &str) -> Result<()> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO journal (date, content, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(date) DO UPDATE SET content = ?2",
        params![date, content, now],
    )?;
    Ok(())
}

pub fn get_journal_entries_in_range(conn: &Connection, from: &str, to: &str) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT date, content FROM journal WHERE date >= ?1 AND date <= ?2 ORDER BY date ASC"
    )?;
    let entries = stmt.query_map(params![from, to], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

pub fn get_all_journal_entries(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT date, content FROM journal ORDER BY date ASC")?;
    let entries = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Chat
// ---------------------------------------------------------------------------

pub fn get_chat_history(conn: &Connection, sprint_id: i64) -> Result<Vec<ChatMessage>> {
    let mut stmt = conn.prepare(
        "SELECT id, sprint_id, role, content, created_at
         FROM chat_history WHERE sprint_id = ?1 ORDER BY created_at ASC"
    )?;
    let history = stmt.query_map(params![sprint_id], |row| Ok(ChatMessage {
        id: row.get(0)?,
        sprint_id: row.get(1)?,
        role: row.get(2)?,
        content: row.get(3)?,
        created_at: row.get(4)?,
    }))?.collect::<Result<Vec<_>, _>>()?;
    Ok(history)
}

pub fn add_chat_message(conn: &Connection, sprint_id: i64, role: &str, content: &str) -> Result<()> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO chat_history (sprint_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![sprint_id, role, content, now],
    )?;
    Ok(())
}
