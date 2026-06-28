# sp-reconciler Design

## Components
- Watcher (notify + tokio)
- Snapshot loader (JSON → internal model, tolerant)
- Conflict detector (compare against last authoritative + detect .sync-conflict-* files)
- Task grouper (by id)
- Rule engine (timestamp, modified, is archive/delete, size of diff)
- LLM client (HTTP to your llama.cpp endpoint, strict JSON output)
- Merger (produce new RootState snapshot)
- Writer (atomic write + rev like SP does)
- Notifier (for human fallback: log + simple file + optional Matrix/Brevo)
- History (timestamped copies or integrate with restic)

## Data model (current understanding from SP clone)
The Local File sync writes a dataStr that is essentially (or contains) the serialized app state.

Key parts we care about:
- tasks: { ids: [...], entities: { "taskid": TaskCopy, ... } }
- Other sections (projects, notes, timeTracking, config...) should be merged with simple last-wins or kept from authoritative unless clearly better.

Task important fields for conflict:
- title, notes
- timeSpentOnDay (map of day -> ms)
- dueDay / dueWithTime / deadline*
- doneOn, isDone
- parentId (subtask relationship)
- projectId, tagIds?
- repeatCfgId
- attachments, issue fields
- modified, created, etc.

For big diff detection: count changed fields or total diff size (e.g. notes length or timeSpent delta).

## LLM prompt contract (to be implemented)
Input: two Task versions (A from device1, B from authoritative or other device) + context (last clean timestamp, which device).

Output (strict JSON):
{
  "decision": "A" | "B" | "merge",
  "merged_task": { ... full or patch ... } | null,
  "confidence": 0.0-1.0,
  "reason": "short explanation"
}

If confidence < threshold or "decision" ambiguous → ask user.

## Conflict file for user
When human needed:
- Write `conflicts/pending-YYYYMMDD-HHMM-taskid.json` with both sides + LLM output.
- Log clearly.
- Optional: call a notify script (e.g. your existing mail or Matrix tools).

User resolves by editing or picking, then the tool can pick it up on next run.

## Keeping up with SP changes
1. When you update SP, diff the task.model.ts and related.
2. Update the Rust structs (add fields as Option or with defaults).
3. Add new example in schemas/vX.Y.Z.json

## Backups (always before resolution)
- Every time we are about to resolve, we copy the main data file + all .sync-conflict files to backups/ with timestamp prefix.
- Both sides of any conflict are preserved.
- Rollback via CLI subcommand or manual cp.

## LLM config
- Base URL + model name are separate env vars (SP_RECONCILER_LLM_BASE + SP_RECONCILER_LLM_MODEL).
- OpenAI compatible ( /v1/chat/completions style).
- List models with: curl $BASE/v1/models | jq '.data[].id'
- Priority: smallest models first (good enough for JSON task merge decisions).
4. If new fields affect conflicts (e.g. new time tracking fields), update rules + prompt.
5. Test roundtrip with real snapshots.

The parser should never hard-fail on unknown fields.

## Integration with your infra
- Run as systemd user service on the machine with llama.cpp.
- Point --data-dir to the Syncthing folder.
- Use restic (already in your setup) to snapshot the authoritative + conflicts dir.
- Later: expose simple status via HTTP or integrate status in lapacho if wanted.

## Non-goals (for v1)
- Full op-log CRDT (that would be contributing to SP itself).
- Automatic subtasks tree merge beyond parentId.
- Changing SP code.
