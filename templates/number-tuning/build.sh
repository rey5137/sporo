#!/bin/sh
set -eu
out=${1:-"$(dirname "$0")/number-tuning.wasm"}
mkdir -p "$(dirname "$out")"
out="$(cd "$(dirname "$out")" && pwd)/$(basename "$out")"
cd "$(dirname "$0")"
root=$(cd ../.. && pwd -P)
target=${CARGO_TARGET_DIR:-"$PWD/target"}
export CARGO_TARGET_DIR="$target"
export CARGO_NET_OFFLINE=true
RUSTFLAGS="--remap-path-prefix=$root=/src --remap-path-prefix=$HOME=/home -Cdebuginfo=0 -Clink-arg=--initial-memory=4194304" \
    cargo +1.100.1 build --offline --locked --release --target wasm32-unknown-unknown -p number-tuning
cargo +1.100.1 run --offline --locked -p componentize -- \
    "$target/wasm32-unknown-unknown/release/number_tuning.wasm" "$out"
