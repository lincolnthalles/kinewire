## 1. First-Frame Gate Logic

- [x] 1.1 Add `waiting_for_valid_first_frame` state in PipeWire user data and initialize it enabled for first startup
- [x] 1.2 Set first-frame gate enabled when standby-clear transition is requested
- [x] 1.3 Update process/decode flow to suppress output while gated and only emit after first successful decode
- [x] 1.4 Ensure gate clears exactly once after first valid decode and normal output resumes

## 2. Preserve Existing Tearing Prevention

- [x] 2.1 Keep last-good-frame fallback behavior active for decode failures after gate opens
- [x] 2.2 Avoid regressions in standby buffer-clearing behavior introduced by previous fix

## 3. Atomic Ordering Optimization

- [x] 3.1 Replace transition flag `SeqCst` stores with `Release` on producer writes
- [x] 3.2 Replace transition flag `SeqCst` checks/swaps with `Acquire`/`AcqRel` on consumer side
- [x] 3.3 Validate no transition events are lost across startup/wake cycles

## 4. Verification

- [x] 4.1 Verify build succeeds with `cargo build --release`
- [x] 4.2 Verify lint passes with `cargo clippy --release`
- [x] 4.3 Verify tests pass with `cargo test`
- [ ] 4.4 Manual test: first startup with early corrupt frames does not show tearing
- [ ] 4.5 Manual test: wake from idle with early corrupt frames does not show tearing
