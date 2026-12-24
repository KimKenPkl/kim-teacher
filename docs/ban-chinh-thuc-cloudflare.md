# KIM Teacher bản chính thức

Không còn dữ liệu mẫu, dữ liệu ẩn danh, seed hoặc fallback tại chỗ trong giao diện.
GitHub Pages chỉ chứa giao diện tĩnh trống; khi chưa có backend, app báo chưa kết nối
và hiển thị trạng thái trống. Dữ liệu thật chỉ chạy trên Cloudflare Worker + D1 sau
Cloudflare Access.

## Cần thầy duyệt tài khoản Cloudflare

1. Đăng nhập/tạo Cloudflare bằng email của thầy, không thêm thẻ, không bật R2.
2. Bật Zero Trust Access, tạo ứng dụng cho Worker `kim-teacher`, allowlist đúng email thầy.
3. Tạo D1 tên `kim-teacher`, thay `database_id` placeholder trong `cloudflare/wrangler.toml`.
4. Đặt `ADMIN_EMAIL` bằng secret/vars trên Cloudflare, không ghi email vào repo.
5. Chạy migration 0001-0007 vào D1 trống, deploy Worker kèm `frontend/dist`.
6. Kiểm tra đăng nhập, RBAC, tạo lớp trống, xuất sao lưu và khôi phục thử.
7. Chỉ sau khi đạt mới nhập dữ liệu thật từng lớp; không đưa dữ liệu học sinh lên
   repo public, GitHub Pages, AI hoặc Notion.

`AUTH_REQUIRED=1` là mặc định chính thức. Không đặt `ALLOW_DEV_AUTH` trên production.
