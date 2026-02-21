## Context

The current codebase has large wiring functions and some avoidable panic-style conversions in production paths. To align with `.agent/docs/STANDARDS.md`, this change refactors internal structure for maintainability and safety while preserving runtime behavior.

## Goals / Non-Goals

**Goals:**

- Keep `main.rs` focused on orchestration and startup/lifecycle wiring.
- Decompose large control-path functions (especially `run_device_session` and `run_pw_thread`) into helpers with explicit responsibilities.
- Remove avoidable `unwrap()`/`expect()` in non-test code for touched modules, replacing with contextual error handling.
- Keep unit tests close to code but move large inline test blocks from wiring files into dedicated test modules.
- Preserve external behavior and interfaces.

**Non-Goals:**

- Any behavioral changes to streaming, format negotiation, reconnect policy, or USB/PipeWire protocol handling.
- Introducing new product capabilities or configuration surfaces.

## Decisions

- **Scope-first refactor**: Restrict edits to a defined set of modules (`src/main.rs`, `src/pw.rs`, `src/parser/*`, and supporting files only when required by safety/readability fixes).
- **Wiring vs logic split**: Keep parent functions as state/control orchestrators and push deterministic transformations/branch-heavy chunks to helper functions.
- **Error handling policy**: For touched non-test code, avoid introducing panics and replace avoidable `unwrap/expect` with contextual errors where failure is not a proven invariant.
- **Test organization**: Prefer dedicated test modules (`mod tests;`) for large test blocks in wiring files while retaining unit-test locality.
- **Behavior lock**: Every refactor slice must preserve existing semantics, verified by quality gates.

## Risks / Trade-offs

- **Silent behavior drift during decomposition** -> Mitigation: perform small refactor slices and run tests after each slice.
- **Over-broad cleanup in one change** -> Mitigation: pre-scope target modules and defer incidental cleanups outside scope.
- **Test coupling exposed by extraction** -> Mitigation: prefer module-local test files over integration tests for private behavior.

## Migration Plan

1. Establish baseline checks and identify target functions/panic sites in scoped modules.
2. Move large inline tests in wiring files into dedicated test modules.
3. Refactor `src/main.rs` orchestration path into smaller helpers with unchanged behavior.
4. Refactor `src/pw.rs` processing path into helper units where it improves readability without semantic change.
5. Split parser module boundaries into dedicated files (`mod.rs`, `color.rs`, `depth.rs`) and keep parser tests colocated by module.
6. Resolve remaining scoped naming/error-handling issues introduced or touched by refactor.
7. Run full quality gates (`fmt --check`, `clippy -D warnings`, `test --all-features`).

## Open Questions

- Should unavoidable `unwrap` at protocol parsing boundaries be documented as invariants in this change, or deferred to a focused safety pass?
- Do we want to split this change into two commits (structure-only then cleanup), or keep as one tightly scoped refactor commit?
