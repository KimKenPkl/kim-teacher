# Build online và deploy

## GitHub Actions, không tải về máy
- Push lên `main` hoặc bấm **Actions → CI build online → Run workflow**.
- Workflow build/test backend Rust, frontend Rust WASM, artifact Linux, artifact Windows, artifact frontend WASM.
- Workflow **GitHub Pages demo** build giao diện WASM và deploy Pages. Pages chỉ là demo giao diện, không có backend/SQLite nên dữ liệu thật không chạy ở đó.
- App dùng thật mở link host backend, ví dụ Render/Fly/Railway/VPS, không phải link Pages demo.

## Deploy app thật
- Render/Railway: tạo Web Service từ repo, dùng Dockerfile, gắn volume cho `/app/data`, đặt `PORT` theo nền tảng cấp nếu có.
- Fly.io: `fly launch` dùng Dockerfile, tạo volume mount `/app/data`.
- VPS: `docker compose up -d --build`, đặt Caddy/Nginx HTTPS phía trước, sao lưu thư mục `data/`.
- Biến môi trường mẫu ở `.env.example`: Google OAuth/Drive, Notion, AI. Secret thật chỉ đặt trong host/GitHub Secrets, không commit.

## Học phí
Mục **Học phí từng em** lưu tháng/kì, mức thu, giảm/miễn, đã đóng, hạn, biên nhận, trạng thái còn thiếu/quá hạn. Đối soát sao kê ở mục Sao kê ngân hàng, nhắc Zalo bằng mẫu phụ huynh, báo cáo công khai chỉ tổng hợp, không bêu tên em khó khăn. Không tự thu online khi chưa chốt cổng thanh toán.
