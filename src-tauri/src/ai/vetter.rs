use anyhow::Result;
use ollama_rs::{generation::completion::request::GenerationRequest, Ollama};
use regex::Regex;

pub async fn evaluate(app_handle: &tauri::AppHandle, description: &str, stake: i64, points: i64) -> Result<(bool, String)> {
    let percentage = if points > 0 {
        (stake as f64 / points as f64) * 100.0
    } else {
        0.0
    };

    let system_prompt = format!(
        "You are a personal goal vetter. The user has a total balance of {} points.\n\
        They want to add this goal: \"{}\" with a stake of {} points.\n\
        This stake represents {:.1}% of their total points.\n\n\
        This is a personal productivity tool. Valid goals include reading, \
        exercise, learning, creative projects, habits, and side projects. \
        Do not penalise goals for lacking professional or stakeholder value.\n\n\
        Only output [INVALID] if:\n\
        - The goal is so vague it cannot be objectively evaluated \
          (e.g. \"get healthier\", \"do some coding\")\n\
        - The stake is clearly disproportionate to the effort, especially relative to their total wealth \
          (e.g. staking 30% of their net worth on a trivial 1-minute task like \"drink a glass of water\").\n\n\
        If the goal is specific enough to evaluate and the relative investment \
        is reasonable for the task's effort, \
        output [VALID]. When in doubt, pass it — the auditor will handle \
        evidence quality at submission time.\n\n\
        Reply EXACTLY with either [VALID] or [INVALID], followed by one sentence \
        of justification.",
        points, description, stake, percentage
    );

    let model = crate::db::get_model(app_handle)?;
    let ollama = Ollama::default();
    let res = ollama.generate(GenerationRequest::new(model, system_prompt)).await?;
    let response = res.response;

    let re_valid = Regex::new(r"\[VALID\]")?;
    let re_invalid = Regex::new(r"\[INVALID\]")?;

    let is_valid = re_valid.is_match(&response);
    let is_invalid = re_invalid.is_match(&response);

    if !is_valid && !is_invalid {
        return Ok((false, format!("Failed to parse AI response: {}", response)));
    }

    let justification = response
        .replace("[VALID]", "")
        .replace("[INVALID]", "")
        .trim()
        .to_string();

    Ok((is_valid, justification))
}
