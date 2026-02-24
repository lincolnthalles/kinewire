## 1. Dependencies

- [x] 1.1 Add `pico-args` dependency to `Cargo.toml`

## 2. Implementation

- [x] 2.1 Add version constant using `env!("CARGO_PKG_VERSION")` in `main.rs`
- [x] 2.2 Add git hash constant using `option_env!("GIT_HASH").unwrap_or("unknown")` in `main.rs`
- [x] 2.3 Create `handle_version_flag()` function that parses args and returns true if version flag present
- [x] 2.4 Call `handle_version_flag()` at start of `main()`, print version and exit if true
- [x] 2.5 Format version output as `kinewire <version> (<git-hash>)`

## 3. Verification

- [x] 3.1 Test `kinewire --version` outputs correct format and exits
- [x] 3.2 Test `kinewire -v` outputs correct format and exits
- [x] 3.3 Test `kinewire` (no args) starts daemon normally
- [x] 3.4 Verify build succeeds with `cargo build`
- [x] 3.5 Verify lint passes with `cargo clippy`
