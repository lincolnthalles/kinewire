## ADDED Requirements

### Requirement: PW-8 First Visible Frame MUST Be Valid After Startup or Wake

The PipeWire provider MUST suppress frame output after initial startup and after standby wake until at least one frame decodes successfully.

#### Scenario: Initial startup with early corrupt frames

- **WHEN** the daemon starts and initial JPEG frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted frame is a successfully decoded frame

#### Scenario: Wake from standby with early corrupt frames

- **WHEN** the daemon wakes from standby and early frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted frame after wake is a successfully decoded frame

### Requirement: PW-9 In-Stream Tearing Prevention Remains Active

After first-frame gating completes, the provider MUST continue using last-good-frame fallback for transient decode failures during active streaming.

#### Scenario: Corrupt frame during active stream

- **WHEN** streaming is already active and a frame decode fails
- **THEN** the provider falls back to the last successfully decoded frame
- **AND** stream continuity is preserved without visible tearing spikes
