## 1. PipeWire Provider Changes

- [x] 1.1 Add `clear_requested: AtomicBool` to `ColorSource` struct in `pw.rs`
- [x] 1.2 Add `clear_requested` reference to `UserData` struct
- [x] 1.3 Implement `clear_frame_buffer()` method on `ColorSource` that sets the flag
- [x] 1.4 Modify `process_video_frame` to check flag and clear `last_frame` to black if set

## 2. Main.rs Integration

- [x] 2.1 Add `clear_frame_buffer()` call in `execute_session_action` for `SessionAction::EnterStandby`

## 3. Verification

- [x] 3.1 Verify build succeeds with `cargo build`
- [x] 3.2 Verify lint passes with `cargo clippy`
- [x] 3.3 Verify tests pass with `cargo test`
- [ ] 3.4 Manual test: connect client, disconnect, reconnect - should see black frame initially
