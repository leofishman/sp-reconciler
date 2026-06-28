use serde::Serialize;
use crate::sp_types::Task;

/// Placeholder for OpenAI-compatible call (works with llama.cpp /v1, OpenAI, etc).
/// model must be passed (configure via SP_RECONCILER_LLM_MODEL).
pub async fn ask_llm_for_task_merge(
    endpoint: &str,
    model: &str,
    task_id: &str,
    _a: &Task,
    _b: &Task,
    _context: &str,
) -> anyhow::Result<LLMDecision> {
    // TODO: POST to {endpoint}/chat/completions with model, strict json response format.
    tracing::info!("LLM (model={}) would be called for task {} at {}", model, task_id, endpoint);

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
