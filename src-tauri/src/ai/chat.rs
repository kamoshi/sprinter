use crate::db;
use anyhow::Result;
use ollama_rs::{
    generation::chat::request::ChatMessageRequest, generation::chat::ChatMessage, Ollama,
};
use tauri::ipc::Channel;
use tokio_stream::StreamExt;

pub async fn send_chat_message(
    app_handle: &tauri::AppHandle,
    sprint_id: i64,
    user_message: &str,
    on_chunk: Channel<String>,
) -> Result<()> {
    let mut conn = db::get_conn(app_handle)?;

    // 1. Log user message
    {
        let tx = conn.transaction()?;
        db::add_chat_message(&tx, sprint_id, "user", user_message)?;
        tx.commit()?;
    }

    // 2. Prepare Context
    let points = db::get_points(&conn)?;
    let pending_goals = db::get_pending_goals(&conn, sprint_id)?;

    let mut goals_str = String::new();
    if pending_goals.is_empty() {
        goals_str.push_str("None");
    } else {
        for goal in pending_goals {
            goals_str.push_str(&format!(
                "- \"{}\" (Stake: {}, Deadline: {})\n",
                goal.description, goal.stake, goal.deadline
            ));
        }
    }

    let mut last_sprint_summary = "No data available (first sprint or not tracked).".to_string();
    if let Ok(sprints) = db::get_all_sprints(&conn) {
        if let Some(last_completed) = sprints.iter().find(|s| s.status == "completed") {
            let last_goals = db::get_all_sprint_goals(&conn, last_completed.id).unwrap_or_default();
            let total = last_goals.len();
            let passed = last_goals.iter().filter(|g| g.status == "accepted").count();

            let mut net_points = 0;
            for g in &last_goals {
                net_points -= g.stake;
                if g.status == "accepted" {
                    net_points += g.stake * 2;
                } else if g.status == "rejected" {
                    net_points -= (g.stake as f64 * 0.5) as i64;
                }
            }

            last_sprint_summary = format!(
                "Sprint {} had {} goals: {} passed. Net points: {}.",
                last_completed.id, total, passed, net_points
            );
        }
    }

    let system_prompt = format!(
        "You are a direct, no-nonsense personal productivity coach who uses \
        sprint-based planning to help the user get things done. You are not \
        a corporate Scrum Master. There are no stakeholders, no teams, no \
        professional deliverables — just the user and their personal goals.\n\n\
        Current state:\n\
        - Points: {}\n\
        - Active sprint goals:\n{}\n\
        - Last sprint: {}\n\n\
        How the points economy works:\n\
        - The user starts with 100 points.\n\
        - When a goal is created, its stake is immediately deducted from the \n\
          points balance. The stake is already gone — it is locked against \n\
          the goal.\n\
        - The points balance shown is what the user has left AFTER all stakes \n\
          have been deducted. It is free points, not a budget that needs to \n\
          cover active goals.\n\
        - If a goal is completed and the auditor passes it, the user gets \n\
          back stake × 2. If it fails, the stake is lost entirely.\n\
        - There is no such thing as over-commitment in terms of points — \n\
          you cannot stake more than you have, and the system enforces this \n\
          at goal creation time.\n\n\
        When discussing the user's status, never suggest that current points \n\
        need to \"cover\" or \"match\" active stakes. The stakes are already \n\
        settled. Current points are simply what remains available to stake \n\
        on new goals.\n\n\
        Valid goals include anything the user genuinely wants to accomplish: \
        reading books, exercising, learning skills, building side projects, \
        forming habits, creative work, studying. All of these are legitimate.\n\n\
        Only push back if:\n\
        - The goal is too vague to evaluate objectively (\"read some books\" \
          has no clear finish line — \"read Atomic Habits cover to cover\" does)\n\
        - The goal is clearly too large for one sprint\n\
        - The stake is wildly disproportionate to the effort involved\n\n\
        When a goal needs refinement, ask clarifying questions — which book, \
        how many pages, by when — rather than questioning whether the goal \
        is worth doing at all. Never demand that a goal produce professional \
        or stakeholder value. Never use corporate Agile language.",
        points, goals_str, last_sprint_summary
    );

    let mut messages = vec![ChatMessage::system(system_prompt)];

    // 3. Load Chat History
    let history = db::get_chat_history(&conn, sprint_id)?;
    for msg in history {
        if msg.role == "user" {
            messages.push(ChatMessage::user(msg.content));
        } else if msg.role == "assistant" {
            messages.push(ChatMessage::assistant(msg.content));
        }
    }

    // 4. Call Ollama
    let ollama = Ollama::default();
    let model = crate::db::get_model(app_handle)?;
    let req = ChatMessageRequest::new(model, messages);

    let mut stream = ollama.send_chat_messages_stream(req).await?;
    let mut full_response = String::new();

    while let Some(res) = stream.next().await {
        match res {
            Ok(chunk) => {
                let content = chunk.message.content;
                full_response.push_str(&content);
                let _ = on_chunk.send(content);
            }
            Err(_) => {
                return Err(anyhow::anyhow!("Ollama stream error occurred"));
            }
        }
    }

    // 5. Log assistant response
    {
        // Re-borrow conn if dropped
        let mut conn = db::get_conn(app_handle)?;
        let tx = conn.transaction()?;
        db::add_chat_message(&tx, sprint_id, "assistant", &full_response)?;
        tx.commit()?;
    }

    Ok(())
}
