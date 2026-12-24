#!/usr/bin/env bash
# Đóng gói local-first: binary + giao diện đã build + tài liệu vận hành.
# Không đóng gói data/, .env hay bất kỳ dữ liệu/secret nào.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
if command -v trunk >/dev/null 2>&1; then
  (cd frontend && trunk build --release --public-url /assets/)
fi
cargo build --release
rm -rf dist-local
mkdir -p dist-local/frontend
cp target/release/kim-teacher dist-local/
cp -r frontend/dist dist-local/frontend/dist
cp README.md SECURITY.md LICENSE .env.example dist-local/
cp -r docs dist-local/docs
cat > dist-local/CHAY.txt <<'TXT'
1. Đặt biến môi trường theo .env.example (AUTH_REQUIRED=1 khi dùng dữ liệu thật).
2. Chạy ./kim-teacher rồi mở http://127.0.0.1:3000
3. Sao lưu: BACKUP_ENCRYPTION_KEY=... ./kim-teacher backup sao-luu.ktb
TXT
echo "Đã đóng gói tại dist-local/ (không chứa dữ liệu hay secret)"
