## 1. Baseline and Scope Lock

- [x] 1.1 Inventory scoped issues in target files (`src/main.rs`, `src/pw.rs`, and direct support files only): large wiring functions, inline tests, avoidable panics, naming cleanup opportunities.
- [x] 1.2 Record explicit non-goals in the PR/change notes: no stream behavior change, no protocol change, no output format change.
- [x] 1.3 Capture baseline quality state with `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test --all-features`.

## 2. Test Organization Cleanup

- [x] 2.1 Add dedicated module-local test files for wiring-heavy modules that currently host large inline tests.
- [x] 2.2 Move existing inline tests from wiring file bodies into those dedicated test modules without changing assertions/coverage intent.
- [x] 2.3 Run `cargo test --all-features` after test relocation.

## 3. main.rs Refactor Slice

- [x] 3.1 Decompose `run_device_session` and neighboring control-path blocks into helpers with explicit responsibilities.
- [x] 3.2 Replace avoidable panic-style conversions in touched `main.rs` code with contextual error propagation.
- [x] 3.3 Keep naming in touched `main.rs` code consistent with Rust conventions (`snake_case`, descriptive booleans) and rerun tests.

## 4. pw.rs Refactor Slice

- [x] 4.1 Decompose `run_pw_thread` processing path into helper units while preserving control flow behavior.
- [x] 4.2 Replace avoidable panic-style conversions in touched `pw.rs` code with contextual error propagation where practical.
- [x] 4.3 Normalize naming/readability for touched `pw.rs` helpers and rerun tests.

## 5. Final Verification and Reviewability

- [x] 5.1 Run `cargo fmt --all --check`.
- [x] 5.2 Run `cargo clippy --all-targets --all-features -- -D warnings`.
- [x] 5.3 Run `cargo test --all-features`.
- [x] 5.4 Confirm externally observable behavior is unchanged and document this explicitly in the handoff summary.

## 6. Parser Module Layout Cleanup

- [x] 6.1 Split `src/parser.rs` into `src/parser/mod.rs`, `src/parser/color.rs`, and `src/parser/depth.rs`.
- [x] 6.2 Move parser tests to module-local test blocks in `color.rs` and `depth.rs`.
- [x] 6.3 Re-run quality gates after parser layout changes.
