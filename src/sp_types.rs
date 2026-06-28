use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Matches SP persisted format (from test data + code inspection):
/// { "data": { "task": { "ids": [], "entities": {..} }, "project":.., ... }, "timestamp": .. }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EntityState<T> {
    pub ids: Vec<String>,
    pub entities: HashMap<String, T>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TimeSpentOnDay(pub HashMap<String, u64>);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,

    #[serde(rename = "timeSpentOnDay")]
    pub time_spent_on_day: Option<TimeSpentOnDay>,

    #[serde(rename = "dueDay")]
    pub due_day: Option<String>,
    #[serde(rename = "dueWithTime")]
    pub due_with_time: Option<u64>,
    #[serde(rename = "deadlineDay")]
    pub deadline_day: Option<String>,
    #[serde(rename = "deadlineWithTime")]
    pub deadline_with_time: Option<u64>,

    #[serde(rename = "doneOn")]
    pub done_on: Option<u64>,
    #[serde(rename = "isDone")]
    pub is_done: Option<bool>,

    #[serde(rename = "parentId")]
    pub parent_id: Option<String>,
    #[serde(rename = "projectId")]
    pub project_id: Option<String>,

    pub modified: Option<u64>,
    pub created: Option<u64>,

    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SpData {
    pub task: Option<EntityState<Task>>,
    #[serde(flatten)]
    pub other: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SpSnapshot {
    // Support two formats:
    // 1. Wrapped (some sync snapshots): { "data": { "task": ... }, ... }
    // 2. Direct backup format (SP automatic backups): { "task": ..., "project": ..., ... }
    #[serde(default)]
    pub data: SpData,
    #[serde(rename = "crossModelVersion")]
    pub cross_model_version: Option<String>,
    #[serde(rename = "lastUpdate")]
    pub last_update: Option<u64>,
    pub timestamp: Option<u64>,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

impl SpSnapshot {
    /// Load from either format. If top level has "task", treat as direct.
    pub fn from_json_str(s: &str) -> Result<Self, serde_json::Error> {
        let mut v: serde_json::Value = serde_json::from_str(s)?;
        if v.get("task").is_some() && v.get("data").is_none() {
            // Direct backup format -> wrap it
            let mut wrapped = serde_json::json!({ "data": v });
            // move some top level if needed
            if let Some(ts) = wrapped["data"].as_object_mut().unwrap().remove("timestamp") {
                wrapped["timestamp"] = ts;
            }
            serde_json::from_value(wrapped)
        } else {
            serde_json::from_value(v)
        }
    }
}

impl Task {
    pub fn diff_score(&self, other: &Task) -> u32 {
        let mut score = 0u32;
        if self.title != other.title { score += 10; }
        if self.notes != other.notes { score += 20; }
        if self.time_spent_on_day != other.time_spent_on_day { score += 15; }
        if self.due_day != other.due_day || self.due_with_time != other.due_with_time { score += 8; }
        if self.deadline_day != other.deadline_day || self.deadline_with_time != other.deadline_with_time { score += 8; }
        if self.is_done != other.is_done || self.done_on != other.done_on { score += 12; }
        if self.parent_id != other.parent_id { score += 5; }
        score
    }

    pub fn is_newer_than(&self, other: &Task) -> bool {
        let s = self.modified.or(self.created).unwrap_or(0);
        let o = other.modified.or(other.created).unwrap_or(0);
        s > o
    }
}
