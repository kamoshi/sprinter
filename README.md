# Sprinter

A personal productivity app built around sprint-based goal tracking with an AI
accountability layer. You stake points on goals, submit evidence when done, and
an AI auditor decides if you've actually completed them.

## How it works

**Points economy** - you start with 100 points. When you add a goal, its stake
is immediately deducted. Complete the goal and get back 2x the stake. Fail and
the stake is gone.

**Sprints** - everything happens inside a sprint. Start one, add goals, work on
them, then wrap the sprint to get an AI-generated retrospective.

**AI roles**
- *Vetter* - reviews new goals for clarity and fair staking before accepting them
- *Auditor* - evaluates submitted evidence and decides pass/fail (up to 3 attempts)
- *Coach* - a chat interface with context about your current sprint and goals
- *Retrospective* - generated at sprint wrap, streamed in real time

**Journal** - daily notes tied to the active sprint, used as context for the retrospective.

## Requirements

- [Ollama](https://ollama.com) running locally with at least one model pulled
- [Rust](https://rustup.rs)
- [Deno](https://deno.com)

## Development

```
deno task tauri dev
```

## Build

```
deno task tauri build
```

The dev build uses a separate `debug.sqlite` database so it won't touch your real data.

## Stack

- **Frontend** — SvelteKit, Svelte 5 (runes)
- **Backend** — Rust, Tauri 2
- **Database** — SQLite via rusqlite (bundled), WAL mode, automatic migrations
- **AI** — Ollama via ollama-rs, streamed responses rendered from Markdown via comrak

## License

GPL 2.0 or later