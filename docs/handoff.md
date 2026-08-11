---
project: ptzcam-mcp-rs
plan_start_commit: d488208
last_updated_commit: d488208
branch: main
remote: https://github.com/JLFN/ptzcam-mcp.git
handoff_written_at_context_usage: ~5% (fresh session; signals.json not reliably written)
handoff_written_at: 2026-08-11T22:50:24+02:00
session_id: 019ff28c-9a8f-72c2-8f59-55e0a2e2f008 (parent orchestrator session)
---

# Handoff + executable plan — ptzcam-mcp (2026-08-11)

## 0. Rules for writing THIS document (read before editing, not just before reading)

- Only write or replace this file at a clean, verified, committed, pushed boundary. Never checkpoint mid-work.
- Start drafting once context usage crosses ~25%. Finalize and commit before 40% — do not wait for the threshold to begin writing. The writing is a summarization task and degrades like any other task under context pressure. Treat 25-35 as the drafting target and 40 as the hard cap.
- Every claim in "Current state" (section 2) must be re-verified by running the relevant command in this session, not copied or paraphrased from the previous handoff. If you cannot re-run it, mark it unverified rather than asserting it.
- Hard caps: "Current state" max 15 lines. "Guardrails and open items" max 15 lines. "Next unit plan" has no cap — it is the actual work spec. If a section would exceed its cap, cut detail; do not compress into denser prose (denser prose is where drift hides).
- Do NOT: replay prior units' logs (git log is the record), re-explain global rules already in ~/.opengrok/AGENTS.md, restate anything the staleness check in section 6 already covers, or record acceptance evidence you did not personally observe this session.
- The handoff-hooks binary (~/.opengrok/hooks/bin/handoff-hooks, the handoff automation registered 2026-08-11) scaffolds the frontmatter at SessionEnd/PreCompact, refreshes the progress/staleness readout at SessionStart, and warns when a unit's final commit lacks the "Unit: N complete" trailer. It is passive and fails open; keep the document in the template shape so the automation can manage it.

## 1. Session protocol (global rule 9)

This project is a sequence of work units (rounds); each unit ends with a verified, pushed commit set. On completing a unit: do not stop at the boundary. Begin drafting the next unit's plan text (section 3) once usage crosses ~30%; the 40% mark is when you cut over, not when you start writing.

1. Read context usage from the /context gauge (signals.json is not reliably written for sessions on this machine — if it exists, read contextTokensUsed / contextWindowTokens from the newest session dir under ~/.opengrok/sessions/; otherwise use the gauge and add a safety margin for the injected AGENTS.md and tool schemas).
2. If usage < 40%: continue immediately — write the next unit's plan into section 3 below, execute it, verify, commit, push, re-check usage, repeat.
3. At the ~40% threshold: do not pause or ask. Finish the write-up of this handoff (started per section 0's drafting rule), then launch a fresh session via ~/.local/bin/open-grok-handoff.

Standing rules currently in effect:
- Backup (global rule 7, yolo mode, 2026-08-10): runs at commit time whenever a commit changes open-grok config. No confirmation asked.
- Graphify rebuild (rule 12): at commit time.
- repo-rag reindex (rule 11, 2026-08-11): on demand only — no commit-time step; rebuild only when search must reflect new code.

## 2. Current state (2026-08-11 — initial release COMPLETE, verified)

- The repo is a Rust MCP server for PTZ camera control (rmcp 3.1, package ptzcam-mcp v0.1.1 per Cargo.toml): V4L2 pan/tilt/zoom on the video node plus a Sony VISCA codec over serial (ttyUSB, 9600 8N1) or VISCA-over-IP (TCP 52381). It exposes 15 JSON tools (status, position, absolute moves, directional drive, zoom, focus, home, reset, presets, power, raw frames, calibration probe, logical moves), a calibration flow for swapped/inverted axes, and ships two agent-facing skills (ptzcam-mcp, ptzcam-calibrate). README claims 34 unit tests plus live integration tests gated behind an env flag (tests/live.rs).
- Latest completed unit: the initial release. Git has exactly one commit — d488208 (2026-08-08, "feat(ptzcam-mcp): PTZ camera control MCP server"), branch main, remote https://github.com/JLFN/ptzcam-mcp.git, working tree clean (verified this session).
- Everything else about the code is in git (README.md, docs/SETUP.md, src/, tests/). Nothing older to reproduce here.

## 3. Next unit plan — none documented yet

Status: not started. No active plan is documented in the repo. Derive the next unit from git log and open issues (none exist yet); do not invent work. Natural candidates when the time comes: hardware-verified live tests (tests/live.rs are env-gated and never run against real camera hardware in this environment), the graphify graph (rule 12), or an OSV scan pass (rule 10) before the next push.

- Conventions for when a plan exists: write concrete phases with files, schemas, commands and per-phase acceptance checks; verify the live ground truth first (reference-implementation rule: copy 1:1 from the real source, never guess); the full verify/package/commit/push procedure with expected numbers, not "should pass".
- The FINAL commit of each unit carries the trailer "Unit: N complete" as its last body line, so a fresh session can reconstruct unit boundaries with git log --grep instead of reading diffs.
- When a unit completes: replace this section with the next unit's plan and fold the completed unit's outcome into section 2. Do not keep both.

## 4. Project facts a fresh session cannot re-derive

- What exists: the MCP server deliverable is bin/ptzcam-mcp (gitignored build artifact — the canonical builders build/linux/build.sh inside the repo, or the shared /data/build/linux/build.sh -p /data/ptzcam-mcp-rs, produce it and remove target/). src/ splits into v4l2.rs (kernel struct layouts, repr(C) i64 lesson documented in the README), visca.rs (codec, pure Rust unit-tested), transport.rs (serial + IP), calibration.rs. skills/ (ptzcam-mcp, ptzcam-calibrate) are synced to ~/.opengrok/skills/. docs/SETUP.md covers prerequisites (video group, dialout group) and install. This file is the first handoff; none existed before.
- Repositories and branches: single repo. Folder /data/ptzcam-mcp-rs, project/repo name ptzcam-mcp, branch main, remote github.com/JLFN/ptzcam-mcp.git. No companion repos or local-only remotes.
- Installed / registered: ~/.local/bin/ptzcam-mcp installed (Aug 8 2026, ~3.4 MB). Registered in ~/.opengrok/config.toml as [mcp_servers.ptzcam-mcp] with env PTZCAM_V4L2_DEVICE=/dev/video2, PTZCAM_SERIAL_PORT=/dev/ttyUSB0, PTZCAM_SERIAL_BAUD=9600; PTZCAM_IP_HOST unset by default. Live tests need real camera hardware (a V4L2 video node and/or a VISCA serial/IP link).
- No graphify graph exists for this repo yet (no graphify-rs-out/graph.json) — build one per rule 12 at the next commit time. Verification counts are not recorded here; run the suite and compare against the next unit's expected numbers.

## 5. Guardrails and open items

- Global rules in effect (from ~/.opengrok/AGENTS.md): no emojis / plain text / conventional commits with QA bodies (rules 1-3); web-fetch fallback chain with rustwright (4); canonical builder for deliverables, target/ removed (5); never publish private repos, visibility check (gh repo view) before any remote action (6); backup at commit time when open-grok config changes (7); browser automation only via MCP servers (8); session handoff protocol — no pause-and-ask (9); OSV scan before push (10); repo-rag on demand (11); graphify at commit time (12); FreeCAD GUI worker liveness — verify via listener and ps state, never SIGKILL (13).
- Project guardrails: no project AGENTS.md exists in /data/ptzcam-mcp-rs; the repo follows the global rules. bin/ is gitignored and must never be committed; the deliverable is rebuilt via the canonical builder and installed to ~/.local/bin/ptzcam-mcp.
- OPEN items: none known beyond the standing obligations above (graphify graph pending, OSV scan pending for the next push, live tests never hardware-verified in this environment). No known broken work or unfinished changes.

## 6. Progress and staleness check (run this first, every session)

Progress meter (how far through the plan we are — the diff you run after a crash or stop):
    cd /data/ptzcam-mcp-rs
    git log --oneline d488208..HEAD
    git diff --stat d488208..HEAD
    git log --grep "Unit: .* complete" d488208..HEAD
The diff shows what changed; the grep lists completed unit boundaries without reading diffs (each unit's final commit carries the "Unit: N complete" trailer, per section 3). Trust git over the plan headings: continue with the first unit whose work is NOT in the diff.

Staleness check (does this handoff predate newer work):
    cd /data/ptzcam-mcp-rs && git log --oneline d488208..HEAD
- Any output means this handoff predates newer commits. Read the log and diffs before trusting sections 2-5. Update last_updated_commit in the frontmatter when done.
- Branch or remote in the frontmatter differs from the actual repo: stop and reconcile before continuing; do not proceed on a guess.

This document is COMPLETE and self-contained: a new session can execute the project end to end from this file alone. It carries the plan ahead, the facts git cannot provide, and the guardrails. History is deliberately absent — git log and the project memory entry are the historical record, and the git diff from plan_start_commit is the progress meter.
