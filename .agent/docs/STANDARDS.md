# Engineering Standards (Rust 2024)

This document defines the standards AI agents must enforce in Rust codebases. Keep output clean, practical, and aligned with these rules.

## Core Principles

- Correctness and safety first; optimize after measuring.
- Prefer simple designs with clear module boundaries.
- Add the minimum code needed; avoid speculative abstractions.

## Rust Baseline

- Edition: Rust 2024.
- Toolchain quality gates must pass before handoff:
  - `cargo fmt --all --check`
  - `cargo clippy --all-targets --all-features -- -D warnings`
  - `cargo test --all-features`
- Keep crate and module layout straightforward; avoid catch-all modules.

## Architecture & Modules

- Each module should have one clear responsibility.
- Keep `main.rs` and `lib.rs` focused on wiring, exports, and startup flow.
- Separate pure domain logic from I/O and platform integration.
- Make dependencies explicit through function signatures and trait bounds.
- Prefer functions with "Hourglass" shape - simple signature, meaty logic, simple return.
- Centralize control flow in parent functions.
- Push logic to pure leaf helper functions ("Push `if`s up and `for`s down").

## API & Error Handling

- Avoid `unwrap()` and `expect()` in non-test code unless failure is a proven invariant.
- Prefer typed errors (`thiserror` or dedicated enums) at boundaries.
- Add context when propagating errors (`map_err`, `with_context`, etc.).
- Model absence and optional behavior with `Option`/`Result`, not sentinel values.
- Use the unicode ellipsis in debug or status output when applicable: `...` -> `…`.

## State, Concurrency, and Performance

- Prefer immutable bindings; scope mutability narrowly.
- Use ownership and borrowing to express lifetimes clearly; avoid unnecessary cloning.
- Keep async boundaries explicit; do not block inside async paths.
- For shared state, choose the simplest safe primitive (`Arc`, channels, locks) and document invariants when non-obvious.

## Naming and Readability

- Follow Rust conventions:
  - files/modules/functions/variables: `snake_case`
  - types/traits/enums: `PascalCase`
  - constants/statics: `SCREAMING_SNAKE_CASE`
- Prefer descriptive names over abbreviations, especially for exported items.
- Use abbreviations for short-lived variables in small scopes (<=5 lines). Single-letter variables are preferred in this case.
- Prefer functional style for logic that can be expressed in a small elegant operation, especially with iterators: `map`, `filter`, `fold`, etc. Fallback to imperative style when it improves readability or performance on hot paths.
- When naming things, sort by most significant word (big endian naming): `latency_ms_max` is much better than `max_latency_ms`. Also apply this to file naming.
- Boolean: `isEnabled`, `hasAccess`, `shouldRetry`.
- Infuse names with meaning: `fetcher: Fetcher` -> `api: Fetcher`.
- Keep functions focused and readable; split when responsibilities diverge.
- When some return value must be read, but ignored, prefer using `method().ok()` instead of `let _ = method()` to signal intentional discard.

## Testing Standards

- Test behavior and public contracts, not private implementation details.
- Use unit tests close to code and integration tests under `tests/`.
- When writing tests for a module, prefer a single, standard `tests.rs` file, unless the complexity is too high.
- Include success, failure, and edge-case coverage for new behavior.
- Prefer deterministic tests (no wall-clock, network, or environment coupling unless explicitly required).

## Dependencies and Unsafe Code

- Add dependencies only with clear benefit; prefer mature, maintained crates.
- Keep `Cargo.toml` features intentional and minimal.
- `unsafe` requires a short `SAFETY:` comment explaining the invariant being upheld.
- Do not widen unsafe scope when a safe alternative is practical.
- When writing module tests, prefer a single `tests.rs` file, with multiple `mod` blocks, like `mod color_tests` for testing `color.rs`, until complexity demands otherwise.

## Comments & Documentation

- **The "Why", not the "What"**: Comments must explain _intent_ and _reasons_. Code explains _what_ is happening.
- **No LLM Monologue**: Do not leave thoughts, plans, or "Here is the code" comments in the file.
- **Structure**: Inline comments only for complex/non-obvious logic.

## Git

- If a task is done and working, suggest the user to call `/commit`.
- Do not proactively commit.

---

Follow these standards unless a human instruction explicitly overrides them, and if this happens, warn the human pair
that an override has occurred, pinpointing it.
