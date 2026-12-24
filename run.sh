#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p data
if command -v trunk >/dev/null 2>&1; then
  (cd frontend && trunk build --release --public-url /assets/)
elif [ ! -f frontend/dist/index.html ]; then
  echo "Thiếu Trunk để build giao diện Rust WebAssembly. Cài: cargo install trunk --locked" >&2
  exit 1
fi
cargo run --release
