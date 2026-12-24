# Bảo mật KIM Teacher

KIM Teacher là dự án cộng đồng không kinh phí, xử lí dữ liệu học sinh vị thành niên nên nguyên tắc mặc định là tối thiểu dữ liệu và local-first.

## Phạm vi an toàn hiện tại

- GitHub Pages/Actions: chỉ demo dữ liệu giả và build/test. Không commit secret, file `.db`, dữ liệu học sinh/phụ huynh/học phí thật.
- Railway Free: chỉ demo hoặc API pilot ẩn danh, không dữ liệu thật.
- App thật: một binary Axum + SQLite trên máy giáo viên/máy trường, mặc định nghe `127.0.0.1`; truy cập từ xa qua Cloudflare Tunnel kèm HTTPS.
- Đăng nhập MVP offline bằng Argon2id; Google OIDC allowlist là lớp bổ sung khi có cấu hình. Bật `AUTH_REQUIRED=1` trước mọi dữ liệu thật.
- Phân quyền kiểm tra ở server theo vai trò, lớp và bản ghi. Ẩn nút ở giao diện không phải bảo mật.
- Sao lưu mã hoá AEAD, khóa để riêng ngoài server/repo; khôi phục phải qua `integrity_check`. Có thể dùng thêm age/restic cho bản sao lưu ngoài máy, vẫn phải khôi phục thử độc lập.
- CI ghim action theo SHA, chạy `cargo audit`, `cargo deny`, quét secret bằng gitleaks.

## Báo lỗ hổng

Không mở issue công khai chứa dữ liệu học sinh, secret hoặc cách khai thác chi tiết. Liên hệ riêng chủ repo qua GitHub, mô tả phiên bản, ảnh hưởng và bước tái hiện bằng dữ liệu giả. Chỉ công bố sau khi có bản sửa.

## Không bao giờ đưa vào repo

Mật khẩu, token Google/Notion/AI, khóa sao lưu, file cơ sở dữ liệu, ảnh thẻ/CCCD, số điện thoại phụ huynh, sao kê ngân hàng và mọi dữ liệu học sinh thật.
