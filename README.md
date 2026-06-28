# sp-reconciler

Small external reconciler for Super Productivity when using Local File sync (e.g. over Syncthing).

## Goals
- Allow safer multi-device use with file sync.
- Smart per-task conflict resolution.
- Timestamp wins for big divergent changes (like your Friday case).
- LLM (llama.cpp) for ambiguous cases.
- Human fallback when LLM is unsure.
- Keep history/versioning on the server side.
- Stay resilient to SP data format changes.

## How it works (high level)
1. You point SP on all devices to a Syncthing-synced folder.
2. This tool runs on your server/minisforum (where you have llama.cpp).
3. It watches the folder.
4. On incoming changes or Syncthing conflict files:
   - Load the SP state snapshot.
   - Group by task id.
   - Apply hard rules (timestamp, archive wins, etc.).
   - For remaining conflicts: call LLM with the two task versions.
   - If LLM can't decide confidently → create pending conflict and notify.
5. Write a clean merged authoritative state back.
6. Devices pull the merged version on next sync.

## Following SP upstream
SP task structure can change. We must track it.

- Copy relevant files from SP clone when updating:
  - src/app/features/tasks/task.model.ts
  - Any state export code in sync providers / local-file.
- Update `src/sp_types.rs` (or generated parts).
- Update the LLM prompt builder if new important fields appear.
- Keep example snapshots in `schemas/` for different SP versions.
- The parser uses tolerant deserialization (unknown fields are logged but ignored).

## Current status
Skeleton only. Parser + merge logic + LLM call to be built.

## Run
```
SP_RECONCILER_MAIN_FILE=your-sp-data-file.json \
SP_RECONCILER_LLM_BASE=http://your-llm:8080/v1 \
SP_RECONCILER_STRATEGY=timestamp \
cargo run -- --watch /path/to/syncthing/sp-folder
```

It will watch, load SP snapshots (tolerant parser), merge tasks using the strategy (timestamp first), write `authoritative.json`.

Configure SP Local File sync to point at the folder. Use authoritative as your "clean" target if you want.

See docs/design.md

## Config (env vars)
- SP_RECONCILER_MAIN_FILE : name of the main json SP writes
- SP_RECONCILER_LLM_BASE : OpenAI-compatible base (not used yet)
- SP_RECONCILER_STRATEGY : timestamp (only one for now)
