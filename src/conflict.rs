use crate::sp_types::{SpSnapshot, Task};
use std::collections::HashMap;

#[derive(Debug)]
pub struct TaskConflict {
    pub task_id: String,
    pub version_a: Task,
    pub version_b: Task,
}

pub fn extract_tasks(snapshot: &SpSnapshot) -> Vec<Task> {
    snapshot
        .data
        .task
        .as_ref()
        .map(|ts| ts.entities.values().cloned().collect())
        .unwrap_or_default()
}

/// Merge two snapshots. For tasks, use timestamp rule (newer modified/created wins).
/// Other data: simple "newer snapshot" wins for now (configurable later).
pub fn merge_snapshots(a: &SpSnapshot, b: &SpSnapshot) -> SpSnapshot {
    let mut merged = a.clone();

    let tasks_a: HashMap<_, _> = extract_tasks(a).into_iter().map(|t| (t.id.clone(), t)).collect();
    let tasks_b: HashMap<_, _> = extract_tasks(b).into_iter().map(|t| (t.id.clone(), t)).collect();

    let mut merged_entities = tasks_a.clone();

    for (id, tb) in tasks_b {
        if let Some(ta) = merged_entities.get(&id) {
            if tb.is_newer_than(ta) {
                merged_entities.insert(id, tb);
            }
        } else {
            merged_entities.insert(id, tb);
        }
    }

    if let Some(ref mut task_section) = merged.data.task {
        task_section.entities = merged_entities;
        task_section.ids = task_section.entities.keys().cloned().collect();
    }

    // naive: take higher timestamp
    if b.timestamp > a.timestamp {
        merged.timestamp = b.timestamp;
        merged.last_update = b.last_update;
    }

    merged
}
