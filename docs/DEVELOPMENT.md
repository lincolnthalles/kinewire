# Development Setup

This guide covers how to set up a working environment.

## Development

The recommended code editors are [Zed](https://zed.dev) and [Visual Studio Code](https://code.visualstudio.com/).

The project has a pre-configured workspace, which will prompt you to install the recommended extensions.

## Requirements

- [`just`](https://github.com/casey/just) for workflow commands.
- [`openspec`](https://github.com/Fission-AI/OpenSpec/) for tracking agent-driven changes in user-observable behavior.
- [`rust`](https://rust-lang.org/tools/install/)

If [Homebrew](https://brew.sh/) is available in your system:

```bash
brew install just openspec
```

## Repository Setup

```bash
git clone https://github.com/lincolnthalles/kinewire.git
cd kinewire
git checkout -b my-branch
just        # print available project commands
```

## Flamegraphs

The project is configured to build for `x86-64-v3` by default (via `.cargo/config.toml`).

```bash
cargo build --release

timeout 15s flamegraph -- target/release/kinewire

flamegraph --perfdata perf.data -o flamegraph.svg
```
