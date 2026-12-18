<!-- Trapper Of The Year -->
<div align="center">

# vibe-like-xqc

**Vibe code like xQc. Keep the speed, skip the mistakes.**

[![CI](https://github.com/trapfella/vibe-like-xqc/actions/workflows/ci.yml/badge.svg)](https://github.com/trapfella/vibe-like-xqc/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/vibeguard-Rust-orange.svg)](vibeguard)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-8A63D2.svg)](SKILL.md)

A Claude Code skill for building games and apps fast with AI agent swarms, built from 71 hours of
xQc's live vibe-coding streams, plus **vibeguard**, a small Rust secret scanner.

</div>

---

## What is it

In December 2026 xQc built Roblox and Unreal Engine 5 games live on stream, with dozens of AI agents
at once. It was fast. It also set every agent loose on the same file, and put
permission dialogs and an API key authorisation on a live stream.

This skill keeps what worked and fixes what didn't. Every rule comes from a moment on stream: all 8
VODs from 8 to 17 Dec (71 h) were transcribed locally and searched, and each mistake in
[`SKILL.md`](SKILL.md) carries its VOD date and time.

> Not affiliated with or endorsed by xQc. No stream audio, video or transcripts are in this repo.

## What happened on stream

| On stream | VOD time | The fix in this skill |
|---|---|---|
| "53 agents working!" | 11 Dec 1:54 | Cap at 3–5 agents, cap editor instances, commit before big runs |
| "Every agent is editing the same file" | 11 Dec 2:55 | One git worktree and one file list per agent |
| Asked for UE5, an agent built a browser game | 13 Dec 3:15 | Each brief names engine, folder and deliverable; diff check every 15 min |
| Deleted a broken build: "basically a virus" | 13 Dec 7:49 | Checkpoint commits; abandon a branch instead of deleting files |
| "Allow all" permissions and an API key authorised live | 8 Dec 5:35, 13 Dec 3:46 | Least-privilege agents and a streaming-safety checklist |
| "I almost used 100,000 credits" | 15 Dec 10:07 | A budget per session, cheap models for scouts |

## How it works

The skill loads on its own when you vibe-code, run several agents, stream a coding session or check a
project for keys. It walks every build through the same loop:

1. **Checkpoint**: `git init` before the first prompt, a commit before every agent run
2. **Split**: 3–5 agents, each with its own worktree, files and one-line brief
3. **Play**: test in the engine after every change; the taste stays human
4. **Check**: read each agent's diff, stop the ones that drift, scrap bad directions early
5. **Ship safe**: scan for secrets with vibeguard, then merge one agent at a time

It also covers Roblox remote validation and DataStore safety, Unreal `Server, Reliable,
WithValidation` RPCs, secrets handling (`.env`, `HttpService:GetSecret()`, revoke first), prompt
injection from chat, and what leaks on screen when you stream.

## Quickstart

```sh
git clone https://github.com/trapfella/vibe-like-xqc ~/.claude/skills/secure-vibe-build
cd ~/.claude/skills/secure-vibe-build/vibeguard
cargo build --release
```

Needs a stable Rust toolchain. Restart Claude Code and the skill is ready; there is no command to run.

## vibeguard

```sh
vibeguard/target/release/vibeguard path/to/project
```

Finds API keys and tokens by their real formats (Anthropic, OpenAI, xAI, AWS, GitHub, Google, Slack,
Stripe, Hugging Face, ElevenLabs, Roblox `.ROBLOSECURITY` cookies, Discord webhooks, JWTs), private-key
blocks, hard-coded `api_key = "..."` values, and `.env` files missing from `.gitignore`.

- Prints only the first 6 characters of a match, so its own output is safe to show on stream
- Exit codes: `0` clean, `1` findings, `2` read error, so it works as a pre-commit or CI step
- Skips `.git`, `target`, `node_modules`, venvs, Unreal `Intermediate/Binaries/Saved`, binary files,
  files over 5 MB and symlinks
- Mark a known-safe line with a `vibeguard:allow` comment
- Standard library only: no dependencies

**Limits:** it matches patterns, so a key in an unknown format or split across lines is missed, and a
long random value assigned to a `token` name can be a false alarm. It does not read git history; on a
repo that was already pushed, check the history too, and revoke any key that was ever committed.

Pre-commit hook (`.git/hooks/pre-commit`):

```sh
#!/bin/sh
exec ~/.claude/skills/secure-vibe-build/vibeguard/target/release/vibeguard .
```

## Why it works

Agent swarms fail in three ways: agents collide on the same files, nobody can roll back a bad run,
and secrets leak through prompts, commits and the screen. The skill turns each into a habit that costs
seconds: worktrees stop collisions, checkpoint commits make every run reversible, and vibeguard plus
the streaming checklist keep keys out of sight. You keep the speed of the swarm without its mistakes.

## Development

```sh
cd vibeguard
cargo fmt --check && cargo clippy --release --all-targets -- -D warnings && cargo test --release
```

CI runs the same checks on Linux, Windows and macOS, then scans this repo with vibeguard.

## License

MIT. See [LICENSE](LICENSE).

<div align="center">

**Swarms are fast. Checkpoints make them safe.**

</div>
