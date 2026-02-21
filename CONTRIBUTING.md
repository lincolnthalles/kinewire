# Contributing

## Getting a flamegraph

The project is configured to build for `x86-64-v3` by default (via `.cargo/config.toml`).

```bash
cargo build --release

timeout 15s flamegraph -- target/release/kinewire

flamegraph --perfdata perf.data -o flamegraph.svg
```
