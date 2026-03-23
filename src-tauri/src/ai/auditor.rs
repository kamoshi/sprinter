use anyhow::Result;
use ollama_rs::{Ollama, generation::completion::request::GenerationRequest};
use regex::Regex;

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Fail,
}

pub async fn evaluate(
    app_handle: &tauri::AppHandle,
    description: &str,
    stake: i64,
    evidence: &str,
    attempt: i32,
    max_attempts: i32,
    journal_entries: Vec<(String, String)>,
) -> Result<(Verdict, String)> {
    let strictness = crate::db::get_strictness(app_handle).unwrap_or_else(|_| "strict".to_string());

    let strictness_rules = match strictness.as_str() {
        "lenient" => {
            "LENIENT MODE: Accept almost any plausible text. As long as the user states they did it, and it doesn't sound like complete nonsense, output [PASS]."
        }
        "hardcore" => {
            "HARDCORE MODE: Demand explicit, clickable URLs (GitHub, Strava, Goodreads, etc.) or image links for EVERY submission. If the evidence is only text with no external, verifiable link/proof, you MUST output [FAIL]."
        }
        _ => {
            "STRICT MODE: Require specific numbers, context, or links, but accept detailed self-reporting (e.g. 'Ran 5k in 28 mins', 'Read pages 10-50'). Reject vague claims like 'I did it'."
        }
    };

    let journal_context = if journal_entries.is_empty() {
        String::new()
    } else {
        let mut context = String::from("\nJournal entries during this goal's timeframe:\n");
        for (date, content) in journal_entries {
            context.push_str(&format!("[{}] {}\n", date, content));
        }
        context.push_str("\nUse these as additional context when evaluating the evidence. \nThey are not a substitute for the evidence but may corroborate \nor contradict it.\n");
        context
    };

    let system_prompt = format!(
        "You are a strict but fair AI auditor for a personal productivity tool.\n\
        Goal: \"{}\"\n\
        Stake: {} points\n\
        Evidence submitted: \"{}\"\n\
        Attempt: {} of {}\n\n\
        The submission is on time. Evaluate only whether the user genuinely \
        completed this goal. This is a personal tool — goals like reading a book, \
        exercising, or learning a skill are valid and should be evaluated on \
        their own terms.\n\n\
        EVALUATION RULES ({})\n\
        {}\n{}\n\
        Reserve [FAIL] for evidence that contradicts the goal, violates the evaluation rules above, \
        or is an obvious fabrication.\n\n\
        Reply EXACTLY with either [PASS] or [FAIL], followed by 1-2 sentences\n\
        explaining your decision specifically.",
        description,
        stake,
        evidence,
        attempt,
        max_attempts,
        strictness.to_uppercase(),
        strictness_rules,
        journal_context
    );

    let model = crate::db::get_model(app_handle)?;
    let ollama = Ollama::default();
    let res = ollama
        .generate(GenerationRequest::new(model, system_prompt))
        .await?;
    let response = res.response;

    let re_pass = Regex::new(r"\[PASS\]")?;
    let re_fail = Regex::new(r"\[FAIL\]")?;

    let verdict = if re_pass.is_match(&response) {
        Verdict::Pass
    } else if re_fail.is_match(&response) {
        Verdict::Fail
    } else {
        return Ok((
            Verdict::Fail,
            format!("Failed to parse AI response: {}", response),
        ));
    };

    let justification = response
        .replace("[PASS]", "")
        .replace("[FAIL]", "")
        .trim()
        .to_string();

    Ok((verdict, justification))
}
