## Why

The codebase needs to be aligned with the Rust 2024 engineering standards in `.agent/docs/STANDARDS.md`. The goal is to improve maintainability, readability, and safety practices in core modules without changing product behavior.

## What Changes

- Refactor wiring-heavy functions (primarily in `src/main.rs` and `src/pw.rs`) into clearer orchestration + helper layers using the Hourglass approach.
- Split multi-responsibility parser layout into dedicated parser modules (`src/parser/color.rs`, `src/parser/depth.rs`, `src/parser/mod.rs`) to improve module clarity.
- Remove avoidable panics in non-test code (`unwrap`/`expect`) by returning errors with context where practical.
- Reorganize tests to keep unit tests near modules but out of large wiring files (for example, move `src/main.rs` inline tests to dedicated test modules).
- Normalize naming and readability conventions for touched code (Rust `snake_case`, descriptive boolean names, clearer helper names).
- Preserve externally observable behavior: stream format, lifecycle semantics, and USB/PipeWire protocol behavior remain unchanged.

## Capabilities

### New Capabilities

- `standards-compliance`: Establishes internal refactoring constraints for this repository, including wiring-layer decomposition, panic avoidance in production code, and consistent test/module organization.

### Modified Capabilities

## Impact

- **Codebase Restructuring**: Internal refactors in `src/main.rs`, `src/pw.rs`, parser module layout, and related modules; tests moved to dedicated module files where needed.
- **Safety/Readability**: Reduced panic-prone paths and improved function boundaries in touched areas.
- **Behavior**: No product-level behavior changes; this is an internal refactor only.
