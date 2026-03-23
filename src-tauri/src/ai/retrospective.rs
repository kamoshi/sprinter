use anyhow::Result;
use crate::models::Goal;
use ollama_rs::{generation::completion::request::GenerationRequest, Ollama};
use tauri::ipc::Channel;
use tokio_stream::StreamExt;

pub async fn generate(
    app_handle: &tauri::AppHandle,
    start_date: &str,
    end_date: &str,
    points_before: i64,
    points_after: i64,
    goals: &[Goal],
    journal_entries: Vec<(String, String)>,
    on_chunk: Channel<String>,
) -> Result<String> {
    let delta = points_after - points_before;
    
    let mut goals_str = String::new();
    for goal in goals {
        let evidence = goal.evidence.as_deref().unwrap_or("No evidence");
        goals_str.push_str(&format!(
            "- Goal: \"{}\"\n  Stake: {} | Deadline: {} | Status: {}\n  Evidence: \"{}\"\n",
            goal.description, goal.stake, goal.deadline, goal.status, evidence
        ));
    }

    let journal_context = if journal_entries.is_empty() {
        String::new()
    } else {
        let mut context = String::from("\nDaily journal entries this sprint:\n");
        for (date, content) in journal_entries {
            context.push_str(&format!("[{}] {}\n", date, content));
        }
        context.push_str("\nUse these to inform your pattern analysis and recommendations. \nThey reflect what the user actually worked on day to day.\n");
        context
    };

    let system_prompt = format!(
        "You are reviewing a personal productivity sprint. Be honest and direct.\n\
        Do not soften bad results, but frame everything in terms of the user's\n\
        personal goals — not professional output or stakeholder value.\n\n\
        Sprint duration: {} to {}\n\
        Points at sprint start: {}\n\
        Points at sprint end: {}\n\
        Net change: {}\n\n\
        Sprint goals:\n\
        {}\n{}\n\
        Write a retrospective with these four sections:\n\
        1. Verdict — one sentence on whether this was a genuine sprint.\n\
        2. Pattern analysis — what patterns do you see across the goals?\n\
        3. Goal-by-goal notes — one line per goal with a higher-level observation.\n\
        4. Recommendation — one or two concrete suggestions for the next sprint.",
        start_date, end_date, points_before, points_after, delta, goals_str, journal_context
    );

    let model = crate::db::get_model(app_handle)?;
    let ollama = Ollama::default();
    let mut stream = ollama.generate_stream(GenerationRequest::new(model, system_prompt)).await?;

    let mut full_response = String::new();
    while let Some(res) = stream.next().await {
        match res {
            Ok(responses) => {
                for resp in responses {
                    full_response.push_str(&resp.response);
                    let _ = on_chunk.send(resp.response);
                }
            }
            Err(_) => return Err(anyhow::anyhow!("Ollama stream error occurred")),
        }
    }

    Ok(full_response)
}
