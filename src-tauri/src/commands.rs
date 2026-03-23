use tauri::AppHandle;
use chrono::{Local, Duration};
use ollama_rs::Ollama;
use crate::{db, ai, models::*};

#[tauri::command]
pub async fn get_models() -> Result<Vec<String>, String> {
    let ollama = Ollama::default();
    let models = ollama.list_local_models().await.map_err(|e| e.to_string())?;
    Ok(models.into_iter().map(|m| m.name).collect())
}

#[tauri::command]
pub async fn init_db(app_handle: AppHandle, model: String) -> Result<(), String> {
    // Schema setup and migrations run automatically inside get_conn.
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    db::set_config(&conn, "model", &model).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn status(app_handle: AppHandle) -> Result<StatusResponse, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let points = db::get_points(&conn).map_err(|e| e.to_string())?;
    
    let active_sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?;
    
    let pending_goals = match &active_sprint {
        Some(sprint) => db::get_pending_goals(&conn, sprint.id).map_err(|e| e.to_string())?,
        None => vec![],
    };
    
    Ok(StatusResponse {
        points,
        active_sprint,
        pending_goals,
    })
}

#[tauri::command]
pub async fn sprint_start(app_handle: AppHandle) -> Result<SprintStartResponse, String> {
    let mut conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    if db::get_active_sprint(&conn).map_err(|e| e.to_string())?.is_some() {
        return Err("A sprint is already active.".to_string());
    }
    
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let id = db::create_sprint(&tx).map_err(|e| e.to_string())?;
    db::log_event(&tx, "sprint_started", None, 0, "Sprint started").map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    
    Ok(SprintStartResponse { sprint_id: id })
}

#[tauri::command]
pub async fn sprint_wrap(app_handle: AppHandle, on_chunk: tauri::ipc::Channel<String>) -> Result<SprintWrapResponse, String> {
    let mut conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?
        .ok_or_else(|| "No active sprint to wrap.".to_string())?;
    
    let goals = db::get_all_sprint_goals(&conn, sprint.id).map_err(|e| e.to_string())?;
    let points_after = db::get_points(&conn).map_err(|e| e.to_string())?;
    
    let mut net_change = 0;
    for goal in &goals {
        net_change -= goal.stake;
        if goal.status == "accepted" {
            net_change += goal.stake * 2;
        } else if goal.status == "rejected" {
            net_change -= (goal.stake as f64 * 0.5) as i64;
        }
    }
    let points_before = points_after - net_change;
    
    let start_date = sprint.created_at.clone();
    let end_date = Local::now().format("%Y-%m-%d").to_string();
    
    let from_date = start_date.split('T').next().unwrap_or(&start_date).to_string();
    let journal_entries = db::get_journal_entries_in_range(&conn, &from_date, &end_date).map_err(|e| e.to_string())?;
    
    let report = ai::retrospective::generate(&app_handle, &start_date, &end_date, points_before, points_after, &goals, journal_entries, on_chunk)
        .await.map_err(|e| e.to_string())?;
    
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    db::complete_sprint(&tx, sprint.id).map_err(|e| e.to_string())?;
    db::log_event(&tx, "sprint_wrapped", None, 0, "Sprint completed").map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    
    Ok(SprintWrapResponse {
        sprint_id: sprint.id,
        report: crate::markdown::to_html(&report),
    })
}

#[tauri::command]
pub async fn sprint_list(app_handle: AppHandle) -> Result<Vec<Sprint>, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    db::get_all_sprints(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn goal_add(app_handle: AppHandle, description: String, days: u32, stake: i64) -> Result<GoalAddResponse, String> {
    let mut conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?
        .ok_or_else(|| "No active sprint. Please start a sprint first.".to_string())?;
    
    let points = db::get_points(&conn).map_err(|e| e.to_string())?;
    if points < stake {
        return Err(format!("Insufficient points. You have {} points, but tried to stake {}.", points, stake));
    }
    
    let (is_valid, justification) = ai::vetter::evaluate(&app_handle, &description, stake, points).await.map_err(|e| e.to_string())?;
    
    if !is_valid {
        return Err(format!("Goal rejected by Vetter: {}", justification));
    }
    
    let deadline = (Local::now() + Duration::days(days as i64)).format("%Y-%m-%d").to_string();
    
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let goal_id = db::add_goal(&tx, sprint.id, &description, stake, &deadline).map_err(|e| e.to_string())?;
    let new_points = db::update_points(&tx, -stake).map_err(|e| e.to_string())?;
    db::log_event(&tx, "goal_added", Some(goal_id), -stake, "Goal added").map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    
    Ok(GoalAddResponse {
        goal_id,
        justification: crate::markdown::to_html(&justification),
        stake,
        new_balance: new_points,
    })
}

#[tauri::command]
pub async fn goal_submit(app_handle: AppHandle, id: i64, evidence: String) -> Result<GoalSubmitResponse, String> {
    let mut conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let goal = db::get_goal(&conn, id).map_err(|e| e.to_string())?
        .ok_or_else(|| "Goal not found".to_string())?;
    
    if goal.status != "pending" {
        return Err(format!("Goal is not pending. Current status: {}", goal.status));
    }
    
    let today = Local::now().format("%Y-%m-%d").to_string();
    if today > goal.deadline {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        db::update_goal_status(&tx, id, "failed", Some(&evidence), goal.attempts).map_err(|e| e.to_string())?;
        db::log_event(&tx, "goal_failed_deadline", Some(id), 0, "Missed deadline").map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        
        let points = db::get_points(&conn).map_err(|e| e.to_string())?;
        return Ok(GoalSubmitResponse {
            verdict: "FAILED_DEADLINE".to_string(),
            justification: format!("Deadline passed ({}). Stake burned.", goal.deadline),
            payout: None,
            new_balance: points,
            attempts: goal.attempts,
            max_attempts: 3,
        });
    }
    
    let attempts = goal.attempts + 1;
    const MAX_ATTEMPTS: i32 = 3;

    let sprint = db::get_all_sprints(&conn).map_err(|e| e.to_string())?
        .into_iter().find(|s| s.id == goal.sprint_id).ok_or_else(|| "Sprint not found".to_string())?;
    let from_date = sprint.created_at.split('T').next().unwrap_or(&sprint.created_at).to_string();
    let to_date = Local::now().format("%Y-%m-%d").to_string();
    let journal_entries = db::get_journal_entries_in_range(&conn, &from_date, &to_date).map_err(|e| e.to_string())?;

    let (verdict, justification) = ai::auditor::evaluate(&app_handle, &goal.description, goal.stake, &evidence, attempts, MAX_ATTEMPTS, journal_entries)
        .await.map_err(|e| e.to_string())?;
    
    let current_points = db::get_points(&conn).map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    
    let response = match verdict {
        ai::auditor::Verdict::Pass => {
            let payout = goal.stake * 2;
            let new_points = db::update_points(&tx, payout).map_err(|e| e.to_string())?;
            db::update_goal_status(&tx, id, "accepted", Some(&evidence), attempts).map_err(|e| e.to_string())?;
            db::log_event(&tx, "goal_accepted", Some(id), payout, "Goal accepted by auditor").map_err(|e| e.to_string())?;
            GoalSubmitResponse {
                verdict: "PASS".to_string(),
                justification: crate::markdown::to_html(&justification),
                payout: Some(payout),
                new_balance: new_points,
                attempts,
                max_attempts: MAX_ATTEMPTS,
            }
        }
        ai::auditor::Verdict::Fail => {
            if attempts >= MAX_ATTEMPTS {
                db::update_goal_status(&tx, id, "failed", Some(&evidence), attempts).map_err(|e| e.to_string())?;
                db::log_event(&tx, "goal_failed", Some(id), 0, "Goal failed by auditor (max attempts reached)").map_err(|e| e.to_string())?;
                GoalSubmitResponse {
                    verdict: "FAIL_MAX_ATTEMPTS".to_string(),
                    justification: crate::markdown::to_html(&justification),
                    payout: None,
                    new_balance: current_points,
                    attempts,
                    max_attempts: MAX_ATTEMPTS,
                }
            } else {
                db::update_goal_status(&tx, id, "pending", Some(&evidence), attempts).map_err(|e| e.to_string())?;
                db::log_event(&tx, "goal_submission_rejected", Some(id), 0, "Submission rejected as fail").map_err(|e| e.to_string())?;
                GoalSubmitResponse {
                    verdict: "FAIL_REJECTED".to_string(),
                    justification: crate::markdown::to_html(&justification),
                    payout: None,
                    new_balance: current_points,
                    attempts,
                    max_attempts: MAX_ATTEMPTS,
                }
            }
        }
    };
    
    tx.commit().map_err(|e| e.to_string())?;
    Ok(response)
}

#[tauri::command]
pub async fn goal_give_up(app_handle: AppHandle, id: i64) -> Result<i64, String> {
    let mut conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let goal = db::get_goal(&conn, id).map_err(|e| e.to_string())?.ok_or_else(|| "Goal not found".to_string())?;
    
    if goal.status != "pending" {
        return Err(format!("Cannot give up. Goal is not pending. Current status: {}", goal.status));
    }
    
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    db::update_goal_status(&tx, id, "failed", Some("Gave up"), goal.attempts).map_err(|e| e.to_string())?;
    db::log_event(&tx, "goal_given_up", Some(id), 0, "User gave up on goal").map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    
    Ok(goal.stake)
}

#[tauri::command]
pub async fn goal_list(app_handle: AppHandle, scope: String) -> Result<Vec<Goal>, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    
    let goals = match scope.to_lowercase().as_str() {
        "all" => db::get_all_goals(&conn).map_err(|e| e.to_string())?,
        "" => {
            if let Some(sprint) = db::get_active_sprint(&conn).map_err(|e| e.to_string())? {
                db::get_all_sprint_goals(&conn, sprint.id).map_err(|e| e.to_string())?
            } else {
                vec![]
            }
        },
        other => {
            if let Ok(sprint_id) = other.parse::<i64>() {
                db::get_all_sprint_goals(&conn, sprint_id).map_err(|e| e.to_string())?
            } else {
                return Err("Invalid scope. Use 'all', a sprint ID, or leave empty for active sprint.".to_string());
            }
        }
    };

    Ok(goals)
}

#[tauri::command]
pub async fn chat_history(app_handle: AppHandle) -> Result<Vec<ChatMessage>, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?
        .ok_or_else(|| "No active sprint.".to_string())?;

    let mut messages = db::get_chat_history(&conn, sprint.id).map_err(|e| e.to_string())?;
    for msg in &mut messages {
        if msg.role == "assistant" {
            msg.content = crate::markdown::to_html(&msg.content);
        }
    }
    Ok(messages)
}

#[tauri::command]
pub async fn chat_message(
    app_handle: AppHandle,
    message: String,
    on_chunk: tauri::ipc::Channel<String>
) -> Result<String, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    let sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?
        .ok_or_else(|| "No active sprint. Please start a sprint first to chat.".to_string())?;

    let full_markdown = ai::chat::send_chat_message(&app_handle, sprint.id, &message, on_chunk)
        .await.map_err(|e| e.to_string())?;
    Ok(crate::markdown::to_html(&full_markdown))
}

#[tauri::command]
pub async fn config_set_model(app_handle: AppHandle, model: String) -> Result<(), String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    db::set_config(&conn, "model", &model).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn config_set_strictness(app_handle: AppHandle, level: String) -> Result<(), String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    db::set_config(&conn, "strictness", &level).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn config_get(app_handle: AppHandle) -> Result<(String, String), String> {
    let model = db::get_model(&app_handle).unwrap_or_else(|_| "gpt-oss:20b".to_string());
    let strictness = db::get_strictness(&app_handle).unwrap_or_else(|_| "strict".to_string());
    Ok((model, strictness))
}

#[tauri::command]
pub async fn journal_save(app_handle: AppHandle, date: String, content: String) -> Result<(), String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    
    let active_sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?;
    if let Some(sprint) = active_sprint {
        let sprint_start = sprint.created_at.split('T').next().unwrap_or(&sprint.created_at);
        if date.as_str() < sprint_start {
            return Err(format!("Cannot edit journal entries from before the current sprint started ({}).", sprint_start));
        }
    } else {
        return Err("No active sprint. Please start a sprint first.".to_string());
    }

    db::upsert_journal_entry(&conn, &date, &content).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn journal_get(app_handle: AppHandle, date: String) -> Result<String, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;
    Ok(db::get_journal_entry(&conn, &date).unwrap_or_default())
}

#[tauri::command]
pub async fn journal_list(app_handle: AppHandle, scope: String) -> Result<Vec<(String, String)>, String> {
    let conn = db::get_conn(&app_handle).map_err(|e| e.to_string())?;

    let entries = if scope.to_lowercase() == "all" {
        db::get_all_journal_entries(&conn).map_err(|e| e.to_string())?
    } else {
        let active_sprint = db::get_active_sprint(&conn).map_err(|e| e.to_string())?;

        let (from, to) = match active_sprint {
            Some(sprint) => {
                let from_date = sprint.created_at.split('T').next().unwrap_or(&sprint.created_at).to_string();
                let to_date = chrono::Local::now().format("%Y-%m-%d").to_string();
                (from_date, to_date)
            }
            None => {
                let from_date = (chrono::Local::now() - chrono::Duration::days(7)).format("%Y-%m-%d").to_string();
                let to_date = chrono::Local::now().format("%Y-%m-%d").to_string();
                (from_date, to_date)
            }
        };

        db::get_journal_entries_in_range(&conn, &from, &to).map_err(|e| e.to_string())?
    };
    
    Ok(entries)
}

