# Auth, RBAC, sao lưu

Xem quy trình vận hành đầy đủ ở `docs/runbook-van-hanh.md`. Tóm tắt kỹ thuật:

- `src/auth.rs`: Argon2id, phiên băm SHA-256, cookie bảo mật, CSRF double-submit, khóa đăng nhập sai, allowlist Google, RBAC theo vai trò/lớp/bản ghi, audit log.
- `src/backup.rs`: snapshot `VACUUM INTO`, mã hoá AEAD ChaCha20-Poly1305 (tương đương mục tiêu age/AES-GCM: mã hoá kèm xác thực), khôi phục có `integrity_check`.
- Bảng mới: `users`, `user_classes`, `sessions`, `login_attempts`, `oauth_states`; `audit_log` bổ sung người thực hiện/thực thể/mã bản ghi.
- `AUTH_REQUIRED=1` mới khóa `/api/*`; demo dữ liệu giả tắt để xem giao diện. Host thật luôn bật.
