use serde::Serialize;
use crate::sp_types::Task;

/// Placeholder for llama.cpp call.
/// You will replace with actual HTTP call to your endpoint (OpenAI compatible or raw).
pub async fn ask_llm_for_task_merge(
    endpoint: &str,
    task_id: &str,
    _a: &Task,
    _b: &Task,
    _context: &str,
) -> anyhow::Result<LLMDecision> {
    // TODO: build prompt, post to /v1/chat/completions or your /completion, parse JSON.
    // For skeleton we always say "ask user".
    tracing::info!("LLM would be called for task {} at {}", task_id, endpoint);

    Ok(LLMDecision {
        decision: "ask_user".to_string(),
        confidence: 0.0,
        reason: "skeleton - not implemented".into(),
        merged: None,
    })
}

#[derive(Debug, Serialize)]
pub struct LLMDecision {
    pub decision: String, // "A" | "B" | "merge" | "ask_user"
    pub confidence: f32,
    pub reason: String,
    pub merged: Option<Task>,
}
