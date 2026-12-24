# Runbook vận hành KIM Teacher

Thầy chốt lưu hết trên mạng bằng Cloudflare, không cắm máy local: Workers Rust/WASM + D1 + Access/Google, xem `docs/cloudflare-online.md`. Bản Axum/SQLite local giữ làm dự phòng và công cụ sao lưu/khôi phục. Railway Free chỉ demo/pilot ẩn danh, không dữ liệu thật.

## Chạy local-first

```bash
./run.sh            # mặc định nghe 127.0.0.1:3000, SQLite data/kim-teacher.db
```

SQLite bật WAL, `busy_timeout=5000`, `synchronous=NORMAL`, khóa ngoại. Chỉ một tiến trình ghi DB tại một thời điểm.

Truy cập từ xa qua Cloudflare Tunnel (không mở cổng router):

```bash
cloudflared tunnel --url http://127.0.0.1:3000
```

Khi đưa ra Internet bắt buộc `AUTH_REQUIRED=1`, `COOKIE_SECURE=1`, HTTPS ở tunnel/host.

## Đăng nhập và phân quyền

- Google OIDC: đặt `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URI`, `GOOGLE_ALLOWED_EMAILS` (chỉ email thầy). Callback kiểm `state`, `nonce`, `aud`, `iss`, hạn, `email_verified`, allowlist ở server.
- Khẩn cấp Argon2id: `NEW_PASSWORD='mat-khau-dai' ./kim-teacher hash-password`, đặt kết quả vào `ADMIN_PASSWORD_HASH` cùng `ADMIN_EMAIL`.
- Phiên: cookie `HttpOnly; Secure; SameSite=Lax`, token chỉ lưu dạng băm, hết hạn 12 giờ. Ghi dữ liệu cần header `x-csrf-token` khớp cookie `kt_csrf`.
- Đăng nhập sai 5 lần khóa 15 phút theo email + IP.
- Vai trò: `admin`, `teacher`, `homeroom`, `treasurer` (chỉ quỹ/học phí/ngân hàng), `student`/`parent` (chỉ `/api/me`, cổng riêng giai đoạn sau). Giáo viên chỉ ghi được học sinh thuộc lớp trong `user_classes`; admin toàn quyền. Gán lớp bằng SQL quản trị hoặc màn hình quản trị giai đoạn sau.
- Nhật kí `audit_log`: đăng nhập, chấm bài, sổ điểm, học phí, quỹ, sao kê ghi người thực hiện, thực thể, mã bản ghi, nội dung thay đổi.

## Sao lưu mã hoá và khôi phục

Khóa 32 byte để riêng ngoài server/repo, mất khóa là mất bản sao lưu:

```bash
export BACKUP_ENCRYPTION_KEY='<base64-hoac-hex-32-byte>'
./kim-teacher backup sao-luu-2026-12-24.ktb     # VACUUM INTO + ChaCha20-Poly1305
./kim-teacher restore sao-luu-2026-12-24.ktb data/khoi-phuc.db
```

Khôi phục giải mã vào file tạm, chạy `PRAGMA integrity_check`, kiểm bảng cốt lõi rồi mới ghi đè; sai khóa/file hỏng thì DB cũ giữ nguyên. Chỉ đưa file `.ktb` đã mã hoá lên Google Drive. Giữ 7 bản ngày + 4 bản tuần, khôi phục thử định kỳ mới coi là có sao lưu.

## Tối thiểu dữ liệu cá nhân

Chỉ thu thập trường thật sự cần cho việc lớp; CCCD/ảnh thẻ chưa upload file thật, chỉ metadata; số tài khoản chỉ lưu dạng che; AI/Notion chỉ nhận tổng hợp ẩn danh; không đưa dữ liệu thật vào repo, log, demo hay bản sao lưu chưa mã hoá. Xuất dữ liệu và xóa dữ liệu theo yêu cầu nhà trường/phụ huynh, ghi nhật kí.

## CI/CD

Actions ghim theo SHA đầy đủ, quyền tối thiểu. CI chạy fmt, clippy `-D warnings`, test, build backend/frontend/Windows, `cargo audit`, `cargo deny`. Pages chỉ bản demo dữ liệu giả, ghi rõ demo, không chứa đáp án/dữ liệu thật.

## Sự cố thường gặp

- `401 Cần đăng nhập`: chưa đăng nhập hoặc phiên hết hạn, vào `/auth/google/start`.
- `403 CSRF`: tải lại trang để nhận cookie CSRF mới sau đăng nhập.
- `403 Không có quyền với học sinh này`: giáo viên chưa được gán lớp trong `user_classes`.
- DB bị khóa: kiểm tra còn tiến trình KIM Teacher khác đang chạy cùng file DB không.
- Kiểm tra sức khỏe: `GET /healthz` trả trạng thái DB và `auth_required`.
