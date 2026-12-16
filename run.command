#!/bin/zsh
# Double-click in Finder (or run ./run.command) to build and start PicCraft.
cd "$(dirname "$0")" || exit 1
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
cargo run --release --manifest-path app/Cargo.toml
