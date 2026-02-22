# standards-compliance Specification

## Purpose

TBD - created by archiving change refactor-to-standards. Update Purpose after archive.

## Requirements

### Requirement: Wiring File Test Extraction

The system SHALL keep large wiring files free of inline test blocks by placing those tests in dedicated module-local test files.

#### Scenario: main wiring tests moved out of file body

- **WHEN** validating a module's pure logic
- **THEN** tests for wiring-heavy modules reside in dedicated test files (for example `mod tests;`) rather than inline in the primary source file.

### Requirement: Orchestration-Oriented Main Module

The system SHALL keep `main.rs` focused on lifecycle orchestration, with branch-heavy logic delegated to helper functions.

#### Scenario: Decompose large orchestration function

- **WHEN** refactoring a complex function with branched logic
- **THEN** top-level control flow remains in the parent function
- **AND THEN** inner branching and transformations are delegated to helper functions with explicit responsibilities.

### Requirement: Panic Avoidance In Touched Production Code

The system SHALL avoid introducing panics in touched production code and SHALL propagate recoverable failures via `Result` with context.

#### Scenario: Handling failure in non-test code

- **WHEN** a failure condition occurs in production code
- **THEN** an error is returned cleanly without calling `unwrap()` or `expect()`.

### Requirement: Behavior Preservation During Refactor

This refactor SHALL preserve externally observable daemon behavior.

#### Scenario: Internal structure changes only

- **WHEN** refactor changes are applied
- **THEN** stream lifecycle behavior, transport behavior, and advertised output format remain unchanged
- **AND THEN** quality gates (`fmt`, `clippy`, `test`) pass for the refactored code.

### Requirement: Parser Module Responsibility Split

Parser code SHALL be organized into dedicated module files by stream responsibility rather than nested modules in a single catch-all source file.

#### Scenario: Parser module layout refactor

- **WHEN** parser code is refactored for standards compliance
- **THEN** color and depth parser logic are placed in dedicated files with a narrow `mod.rs` entrypoint
- **AND THEN** parser tests remain colocated with their respective modules.
