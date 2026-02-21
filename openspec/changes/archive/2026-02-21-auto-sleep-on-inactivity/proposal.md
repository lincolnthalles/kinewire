## Why

The daemon keeps the Kinect streaming even when no application is consuming the PipeWire node, which wastes CPU and USB/device resources. We need automatic idle standby so long-running systems stay efficient without manual restarts.

## What Changes

- Detect when the PipeWire source has no active clients.
- Start an inactivity timer and, after 10 seconds with no clients, stop Kinect streaming and transition to a standby state.
- In standby, keep only lightweight monitoring active so CPU usage is minimized.
- Automatically re-initialize and resume Kinect streaming when a new client starts consuming the stream.
- Add observability logs/metrics around state transitions (active -> idle -> standby -> wake).

## Capabilities

### New Capabilities

- `idle-power-management`: Automatically transition the daemon between active streaming and low-CPU standby based on PipeWire client activity, with a 10-second idle threshold and automatic wake on new demand.

### Modified Capabilities

- `pipewire-provider`: Extend provider lifecycle requirements to expose/track client activity signals used by idle power management.

## Impact

- Affected code: `src/pw.rs`, `src/main.rs`, and `src/usb.rs` lifecycle/orchestration paths.
- Behavior: Kinect hardware is powered down when idle and brought back when clients reconnect.
- Runtime: Lower CPU and USB workload during idle periods.
- Ops/debugging: Additional lifecycle logs for idle timeout and wake events.
