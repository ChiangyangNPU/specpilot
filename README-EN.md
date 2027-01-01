# SpecPilot

[简体中文](README.md) | [English](README-EN.md)

> A personal R&D workbench — a cross-platform (macOS + Windows) desktop app built with Tauri 2: open a project directory, pick an installed and authenticated Agent CLI (Claude Code / Codex), chat with it, or describe a requirement and let the built-in SpecPilot pipeline build it end to end while you browse and edit code in a tree view.

**Status: Stage 4 wrap-up (v0.0.1, not released yet).** Automated tests and signed builds pass; Checkpoint 2 manual acceptance is in progress (GUI walkthrough / real CLI end-to-end / Windows hardware).

SpecPilot is developed with its own SpecPilot pipeline. Design and verification artifacts live in [docs/](docs/):

- Project constitution [docs/00-constitution.md](docs/00-constitution.md)
- Product requirements baseline [docs/01-srs.md](docs/01-srs.md)
- Technical design [docs/02-design.md](docs/02-design.md) (review log: [docs/02-design-review.md](docs/02-design-review.md))
- Task list [docs/03-tasks.md](docs/03-tasks.md)
- Frozen test cases [docs/04-test-cases.md](docs/04-test-cases.md)
- Developer guide [docs/05-dev-doc.md](docs/05-dev-doc.md)
- Test report [docs/06-test-report.md](docs/06-test-report.md)
- Retrospective / lessons learned [docs/lessons.md](docs/lessons.md)
- Multi-remote git & push rules [docs/git-multi-remote.md](docs/git-multi-remote.md)
- Build, packaging & release guide [docs/打包发布.md](docs/打包发布.md) *(Chinese)*

Pipeline skill content is not stored in this repository; the app pulls it from the skill repository at runtime (local copy `../spec-pilot-skill-local/` is used for development):
[Gitee](https://gitee.com/ChiangyangNPU/spec-pilot) · [GitHub](https://github.com/ChiangyangNPU/spec-pilot)

## Features

### Workbench & files

- Three-column rounded-card layout (sessions / main area / file tree & Git panel) with draggable dividers whose widths persist; both sidebars can be shown/hidden and remember their state
- Open project folders, recent projects (SQLite persisted), missing-directory warnings and removal
- `.gitignore`-aware **hierarchical file tree**: collapse/expand folders (persisted), path filter (auto-expands matching paths), show/hide `node_modules` toggle
- CodeMirror 6 multi-tab editor (language highlighting, Cmd/Ctrl+S save, dirty indicator, reload on external changes)
- Quick Open (Cmd/Ctrl+K fuzzy file search)
- Git panel (change list, diff against HEAD, discard changes, commit, initialize Git, merge/clean up worktree branches)
- Built-in multi-tab terminal (xterm.js + portable-pty: create/switch/close terminals, shell sessions survive tab switches)

### Agents & chat

- Local Agent detection: install path, version, login state and sandbox capability hints for `claude` / `codex`; PATH is automatically augmented for GUI launches (supports Homebrew / npm-installed CLIs)
- Codex custom-provider login detection: understands `~/.codex/config.toml` written by CC Switch (`experimental_bearer_token` / `env_key` / `requires_openai_auth = false`) instead of falsely reporting "Not logged in"
- Streaming chat: create sessions per agent, Markdown rendering, tool-call cards (kind/target/status/exit code/output), stop generation; sessions and messages persisted in SQLite

### SpecPilot pipeline

- One-sentence requirement → run → stage bar aggregated by uiGroup; clarification cards, checkpoint panel (confirm / request changes / accept BLOCKED), circuit-breaker panel (new guidance resets), live agent stream, gate & command tabs
- TOML pipeline definition parsing/validation and the built-in 19-stage SpecPilot pipeline; custom pipelines can be created, edited, validated, duplicated, enabled/disabled in Settings
- Parallel worktree isolation (`workbench/<run-id>`), concurrency limit queueing, per-stage snapshot commits, merge/cleanup
- Skill source management: pull from Settings (Gitee → GitHub mirror fallback), check for updates, use a local directory; each run keeps a Skill snapshot
- Run audit & recovery: `run_events`, paginated command/agent logs, interrupted runs marked on exit and resumable from checkpoint, manual-intervention actions (retry / skip / mark done / treat as clarification)
- Native Rust gate engine (aligned with `specpilot.py` from the skill repo, with four bug fixes)

### UI & experience

- Custom title bar: no product name, icon only; macOS keeps native traffic lights and places "theme toggle + icon" on the mirrored right edge, Windows/Linux places "icon + theme toggle" on the left and draws its own minimize/maximize/close buttons; draggable, double-click to maximize
- Theme system: 6 color presets (Minimal White / Dark / Sepia / Eye-care Green / Liquid Glass / Liquid Glass Pro) × light/dark mode (system/light/dark); title-bar toggle with persistence
- Four center tabs (Chat / Pipeline / Editor / Terminal) with per-tab tinted backgrounds and active highlight; right-click menus for new session, save/close files, new/close terminals, refresh runs
- Settings dialog (TMD style): draggable by header, fixed size, single scrollable column with scroll-spy navigation; Appearance / Agents / Skill Source / Pipelines / General / Updates / About
- Chinese/English language switching (Settings → General → Language, live and persisted); shortcut help dialog (`Mod+/` or title-bar keyboard button)
- About page: app/version/copyright/email `chiangyangnpu@163.com`/GitHub/Gitee/MIT license/third-party components; external links open with the system handler
- App icon: `src/assets/mark.svg` is the single vector source (paper plane); Tauri CLI exports PNG / ICO / ICNS and Windows Store icons

### In-app updates

- Settings → Updates: check-on-startup toggle, Check button, status text, current version, Update Now / Restart Now
- `tauri-plugin-updater` with minisign signature verification; Gitee (primary) → GitHub (fallback) endpoints
- Supports `-Fix-N` hotfix version comparison (`0.0.1 → 0.0.1-Fix-1 → 0.0.1-Fix-2`, numeric increment; beta/rc never offered to stable users)
- Before restarting after installation, sends an `update://save-request` handshake to save all dirty editor tabs (5 s timeout fallback)
- macOS without Apple signing: the app is ad-hoc signed by Tauri; update bundles are signed with a minisign private key and verified with the embedded public key (same approach as TMD)

### Engineering & quality

- 151 Rust tests (148 unit + 3 fixture integration) and 49 front-end vitest cases; fmt, clippy, tsc, eslint, i18n check, production build and signed build all pass; core-module line coverage ≥ 70% (see docs/06-test-report.md)
- Performance smoke: `node scripts/perf-smoke.mjs` (10k-file tree ≤ 2 s, streaming latency ≤ 300 ms, cold start to first interactive frame ≤ 3 s — measured 985 ms on macOS)
- Pre-commit hook `.githooks/pre-commit` (cargo fmt for Rust changes, tsc for front-end/script changes)
- Release workflow `.github/workflows/release.yml` (tag `v*` triggers signed dual-platform builds, `latest.json` generation and GitHub/Gitee releases)

## Platforms & installation notes

- **macOS**: Tauri output is ad-hoc signed and not notarized by Apple; a `.dmg` downloaded from the web may be blocked by Gatekeeper on first launch — allow it under System Settings → Privacy & Security or right-click → Open.
- **Windows**: native CLI and native packaging (NSIS installer); WSL is not required.
- **Agent CLIs**: SpecPilot only invokes CLIs already installed on your machine and stores no credentials.
  - Claude Code: install and log in following the [official docs](https://docs.anthropic.com/en/docs/claude-code) (`claude auth status` shows login state);
  - Codex: install and log in following [openai/codex](https://github.com/openai/codex) (`codex login`), or configure a custom provider with CC Switch (detected automatically by SpecPilot).

## Quick start

```bash
npm install
npm run tauri dev
```

For development checks, packaging commands, update signing and release flow, see [docs/打包发布.md](docs/打包发布.md);
for commit & push rules (Gitee/GitHub dual remotes, single/dual push), see [docs/git-multi-remote.md](docs/git-multi-remote.md).

## License

MIT
