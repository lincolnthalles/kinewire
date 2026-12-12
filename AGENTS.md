# AGENTS.md

> Canonical instructions for AI assistants working on this codebase.

## Overview

Kinewire is a Rust user-space daemon to use the Xbox One Kinect (a.k.a Kinect v2) as a webcam on Linux via PipeWire.

## Sources

- `openspec/specs/**/spec.md` — intended behavior. Discover with `openspec list --specs`.
- `justfile` — normative for workflow commands. Discover available recipes with bare `just`
- `docs/SECURITY.md` — Security policy when reporting vulnerabilities.

When sources disagree: specs for intent, code/config for current behavior, this file for conventions.

## Specs & Domain Language

- Specs own observable _what_ + _why_; code owns _how_. Mechanics in `openspec/config.yaml: rules.specs`.
- One owning capability per behavior. When code changes behavior, update the owning spec in the same change; limit cleanup to touched capabilities.
- Terms follow `docs/GLOSSARY.md` (overrules default `domain-modeling` skill root `GLOSSARY.md`; domain-only, never general programming concepts). Architecture terms (`module`, `interface`, `seam`, `adapter`, `depth`, `leverage`, `locality`) follow `codebase-design` skill and never enter `docs/GLOSSARY.md`; durable _why_ goes to `docs/adr/` only when hard to reverse, surprising, and traded off. This triple gate overrules any skill suggestion to record more. If `docs/GLOSSARY.md` or `docs/adr/` does not yet exist, create lazily on the first resolved term or ADR per `domain-modeling` and do not block work on their absence.
- Never weaken a spec to match a bad implementation. Push back and grill the user when specs cannot be reconciled without degrading safety, correctness, or predictability.
- Spec change is done only when `openspec validate --specs` passes and every touched requirement passes the refactor test in `openspec/config.yaml` (`rules.specs`).

## Rules

- Do NOT run final/release builds as a means of testing (`just build`, `just install`). These require explicit user request or approval. This ban never covers validation and other routine development tasks.
- Run `just gate` before delivering code changes. When changing markdown files (docs or specs) only, run `dprint check` instead (`dprint fmt` if flagged) and skip `just gate`.
- Only when the current task requires reading, viewing, creating, or editing `CHANGELOG.md`, first load the `changelog` skill: call the skill tool with `id: changelog`, then follow that skill. Otherwise do not load the skill and do not open `CHANGELOG.md`. If the required skill cannot be loaded, report that once and leave `CHANGELOG.md` alone.
- When running long commands (e.g. `just test`) be patient and never kill them via PID. Rust lock contention can slow execution — this is expected.
- Prefer deep interface and integration coverage through public seams; keep unit tests only for pure domain logic.

## Coding Standards

**MUST** read `docs/CODING_STANDARDS.md` **before writing or editing any code** for any code-writing or code-review task: General for all code, plus the Rust section if that's the touched language, and cite the applicable sections in your summary. If that file is missing or unreadable, continue with this file alone and flag the missing reference.

## Contributing

Governs agent-driven GitHub contributions on the user's behalf.

- Communication style (contributions, issues, and PRs only): plain high-signal English, no emojis. Clear, brief, consistent. No filler, sycophancy, canned phrases, generic conclusions, semantic repetition, or telegraphic prose. Complete sentences by default; headings, lists, or tables when clearer; never force complex material into one paragraph. Vary rhythm with short and longer sentences. Target concise responses (<200 lines when possible); never sacrifice formatting, evidence, or material reporting to hit it. Completeness wins over brevity.
- Never create an issue or PR unless the user directly requests that specific issue/PR in this session. Inferred intent ("this is broken", "this should be a PR") is not permission. This gates `gh issue/pr create`, API, and UI paths alike.
- Issues: state the problem simply, then the suggested solution briefly if any. Omit exhaustive implementation detail unless materially relevant. Upload screenshots/evidence to GitHub.
- PRs: subject `type(scope): imperative summary`, no longer than 72 characters, short lowercase scope; state why the change matters over how. Body: problem in a sentence or two, then the fix. Compress positive checks; omit inventories already covered by the diff. Report material outcomes, decisions, failures, caveats, assumptions, limits, validation, risks, uncertainties, privacy/safety issues, and blockers. Upload all PR evidence to GitHub; never commit PR-only assets. Split PRs solving multiple independent problems. Adjacent cleanup, refactor, or second fix needs its own PR unless required for the same problem. No broad dependency bumps; bump only what a bug fix or feature requires.

## Rust

### Rust Workspace

- `todo!` and `dbg!` macros fail clippy (`todo = "deny"`, `dbg_macro = "deny"` in root `Cargo.toml`); remove them before `just lint`.
- CI reports unused deps via `cargo machete` (`.github/workflows/check-rust.yml`, non-blocking); record exceptions in `Cargo.toml` (`[package.metadata.cargo-machete]`).

Toolchain and profile values live in config; change the config, not this file.

## Formatting & Linting

- dprint is the ONE formatter (config normative). It auto delegates *.rs formatting to rustfmt.

## Known Gotchas

### PipeWire-rs Version Selection and Stability

- **Prefer 0.8.0 for Broad Compatibility:** `pipewire-rs` 0.9.x introduced `Rc` wrappers (e.g., `MainLoopRc`, `ContextRc`) that can cause compilation issues in older Linux environments (like Ubuntu 22.04) or specific CI runners due to `libspa` header differences. Version 0.8.0 uses standard non-Rc variants (`MainLoop`, `Context`, `Stream`) which are more portable.
- **API Type Shifts:** When moving between 0.8 and 0.9, notice that 0.8 often passes objects by reference (`&core`) where 0.9 expects `.clone()` (cloning the internal `Rc`). Additionally, callbacks in 0.8 might receive `&StreamRef` instead of `&Stream`.
