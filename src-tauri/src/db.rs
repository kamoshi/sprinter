use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use crate::models::{Sprint, Goal, ChatMessage};
use tauri::Manager;
use std::fs;
use std::path::PathBuf;

pub fn get_db_path(app_handle: &tauri::AppHandle) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().context("Failed to get app data directory")?;
    fs::create_dir_all(&data_dir).context("Failed to create data directory")?;
    Ok(data_dir.join("goals.db"))
}

pub fn get_conn(app_handle: &tauri::AppHandle) -> Result<Connection> {
    let path = get_db_path(app_handle)?;
    let conn = Connection::open(path).context("Failed to open database")?;
    
    // Ensure the journal table exists for users upgrading from older versions
    conn.execute(
        "CREATE TABLE IF NOT EXISTS journal (
            id         INTEGER PRIMARY KEY,
            date       TEXT NOT NULL UNIQUE,
            content    TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
        [],
    )?;
    
    Ok(conn)
}

pub fn get_model(app_handle: &tauri::AppHandle) -> Result<String> {
    let conn = get_conn(app_handle)?;
    // We check if the config table exists first to avoid breaking existing users.
    // If it doesn't exist, we fall back to a default.
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='config'")?;
    if !stmt.exists([])? {
        return Ok("gpt-oss:20b".to_string());
    }
    
    conn.query_row("SELECT value FROM config WHERE key = 'model'", [], |row| row.get(0))
        .context("Failed to get model from config. Please re-initialize or set the model.")
}

pub fn get_strictness(app_handle: &tauri::AppHandle) -> Result<String> {
    let conn = get_conn(app_handle)?;
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='config'")?;
    if !stmt.exists([])? {
        return Ok("strict".to_string());
    }
    
    let res: Result<String, _> = conn.query_row("SELECT value FROM config WHERE key = 'strictness'", [], |row| row.get(0));
    Ok(res.unwrap_or_else(|_| "strict".to_string()))
}

pub fn set_config(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO config (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )?;
    Ok(())
}

pub fn init_db(app_handle: &tauri::AppHandle) -> Result<()> {
    let mut conn = get_conn(app_handle)?;
    
    // Check if state table exists, return early if already initialized
    {
        let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name='state'")?;
        if stmt.exists([])? {
            return Ok(());
        }
    }
    
    let tx = conn.transaction()?;

    tx.execute_batch("
        CREATE TABLE state (
            points INTEGER DEFAULT 100
        );
        INSERT INTO state (points) VALUES (100);

        CREATE TABLE sprints (
            id INTEGER PRIMARY KEY,
            status TEXT NOT NULL,
            created_at TEXT NOT NULL,
            ended_at TEXT
        );

        CREATE TABLE goals (
            id INTEGER PRIMARY KEY,
            sprint_id INTEGER,
            description TEXT NOT NULL,
            stake INTEGER NOT NULL,
            deadline TEXT NOT NULL,
            evidence TEXT,
            status TEXT NOT NULL,
            attempts INTEGER DEFAULT 0,
            FOREIGN KEY(sprint_id) REFERENCES sprints(id)
        );

        CREATE TABLE chat_history (
            id INTEGER PRIMARY KEY,
            sprint_id INTEGER,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            created_at TEXT NOT NULL,
            FOREIGN KEY(sprint_id) REFERENCES sprints(id)
        );

        CREATE TABLE config (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE events (
            id INTEGER PRIMARY KEY,
            timestamp TEXT NOT NULL,
            event_type TEXT NOT NULL,
            goal_id INTEGER,
            points_delta INTEGER NOT NULL,
            description TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS journal (
            id         INTEGER PRIMARY KEY,
            date       TEXT NOT NULL UNIQUE,
            content    TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
    ")?;
    
    tx.commit()?;
    Ok(())
}

pub fn get_points(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT points FROM state", [], |row| row.get(0))
        .context("Failed to get points")
}

pub fn update_points(conn: &Connection, delta: i64) -> Result<i64> {
    let current = get_points(conn)?;
    let new_points = current + delta;
    conn.execute("UPDATE state SET points = ?1", params![new_points])?;
    Ok(new_points)
}

pub fn get_active_sprint(conn: &Connection) -> Result<Option<Sprint>> {
    conn.query_row(
        "SELECT id, status, created_at, ended_at FROM sprints WHERE status = 'active' LIMIT 1",
        [],
        |row| {
            Ok(Sprint {
                id: row.get(0)?,
                status: row.get(1)?,
                created_at: row.get(2)?,
                ended_at: row.get(3)?,
            })
        },
    ).optional().context("Failed to get active sprint")
}

pub fn get_all_sprints(conn: &Connection) -> Result<Vec<Sprint>> {
    let mut stmt = conn.prepare("SELECT id, status, created_at, ended_at FROM sprints ORDER BY id DESC")?;
    let sprints = stmt.query_map([], |row| {
        Ok(Sprint {
            id: row.get(0)?,
            status: row.get(1)?,
            created_at: row.get(2)?,
            ended_at: row.get(3)?,
        })
    })?.collect::<Result<Vec<_>, _>>()?;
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

pub fn add_goal(conn: &Connection, sprint_id: i64, description: &str, stake: i64, deadline: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO goals (sprint_id, description, stake, deadline, status) VALUES (?1, ?2, ?3, ?4, 'pending')",
        params![sprint_id, description, stake, deadline],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn get_pending_goals(conn: &Connection, sprint_id: i64) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare("SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts FROM goals WHERE sprint_id = ?1 AND status = 'pending'")?;
    let goals = stmt.query_map(params![sprint_id], |row| {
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
    })?.collect::<Result<Vec<_>, _>>()?;
    Ok(goals)
}

pub fn get_all_sprint_goals(conn: &Connection, sprint_id: i64) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare("SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts FROM goals WHERE sprint_id = ?1")?;
    let goals = stmt.query_map(params![sprint_id], |row| {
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
    })?.collect::<Result<Vec<_>, _>>()?;
    Ok(goals)
}

pub fn get_all_goals(conn: &Connection) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare("SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts FROM goals ORDER BY sprint_id DESC, id DESC")?;
    let goals = stmt.query_map([], |row| {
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
    })?.collect::<Result<Vec<_>, _>>()?;
    Ok(goals)
}

pub fn get_goal(conn: &Connection, goal_id: i64) -> Result<Option<Goal>> {
    conn.query_row(
        "SELECT id, sprint_id, description, stake, deadline, evidence, status, attempts FROM goals WHERE id = ?1",
        params![goal_id],
        |row| {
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
        },
    ).optional().context("Failed to get goal")
}

pub fn update_goal_status(conn: &Connection, goal_id: i64, status: &str, evidence: Option<&str>, attempts: i32) -> Result<()> {
    conn.execute(
        "UPDATE goals SET status = ?1, evidence = COALESCE(?2, evidence), attempts = ?3 WHERE id = ?4",
        params![status, evidence, attempts, goal_id],
    )?;
    Ok(())
}

pub fn log_event(conn: &Connection, event_type: &str, goal_id: Option<i64>, points_delta: i64, description: &str) -> Result<()> {
    let now = chrono::Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO events (timestamp, event_type, goal_id, points_delta, description) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now, event_type, goal_id, points_delta, description],
    )?;
    Ok(())
}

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
    let mut stmt = conn.prepare("SELECT date, content FROM journal WHERE date >= ?1 AND date <= ?2 ORDER BY date ASC")?;
    let entries = stmt.query_map(params![from, to], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?.collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

pub fn get_all_journal_entries(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT date, content FROM journal ORDER BY date ASC")?;
    let entries = stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?.collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

pub fn get_chat_history(conn: &Connection, sprint_id: i64) -> Result<Vec<ChatMessage>> {
    let mut stmt = conn.prepare("SELECT id, sprint_id, role, content, created_at FROM chat_history WHERE sprint_id = ?1 ORDER BY created_at ASC")?;
    let history = stmt.query_map(params![sprint_id], |row| {
        Ok(ChatMessage {
            id: row.get(0)?,
            sprint_id: row.get(1)?,
            role: row.get(2)?,
            content: row.get(3)?,
            created_at: row.get(4)?,
        })
    })?.collect::<Result<Vec<_>, _>>()?;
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
