use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sprint {
    pub id: i64,
    pub status: String, // "active", "completed"
    pub created_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Goal {
    pub id: i64,
    pub sprint_id: i64,
    pub description: String,
    pub stake: i64,
    pub deadline: String,
    pub evidence: Option<String>,
    pub status: String, // "pending", "accepted", "failed", "rejected"
    pub attempts: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: i64,
    pub sprint_id: i64,
    pub role: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalAddResponse {
    pub goal_id: i64,
    pub justification: String,
    pub stake: i64,
    pub new_balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalSubmitResponse {
    pub verdict: String,
    pub justification: String,
    pub payout: Option<i64>,
    pub new_balance: i64,
    pub attempts: i32,
    pub max_attempts: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SprintStartResponse {
    pub sprint_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SprintWrapResponse {
    pub sprint_id: i64,
    pub report: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusResponse {
    pub points: i64,
    pub active_sprint: Option<Sprint>,
    pub pending_goals: Vec<Goal>,
}
