# Tích hợp AI, Google, Notion

## Chạy thật trong bản này
- `GET /api/integrations`: báo trạng thái cấu hình, chỉ hiện có/không có secret, không lộ giá trị.
- `GET /api/integrations/notion-preview`: preview tổng hợp ẩn danh để xem trước trang theo dõi lớp trên Notion, không có tên, số điện thoại, CCCD học sinh.
- `POST /api/integrations/ai-draft`: AI nháp local theo quy tắc từ điểm trung bình và số bài dưới 5; giáo viên sửa, duyệt trước khi dùng.
- Giao diện Rust mục **AI, Google, Notion** hiện trạng thái và link preview/xuất JSON sao lưu thủ công.

## Khung chờ thầy cấp qua secure flow
- Đăng nhập Google OAuth: cần `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, redirect URI; scope dự kiến `openid email profile drive.file`.
- Sao lưu Google Drive mã hoá: cần OAuth, `GOOGLE_DRIVE_FOLDER_ID`, `BACKUP_ENCRYPTION_KEY`; mã hoá file sao lưu trước khi tải lên, chạy thủ công và theo lịch, thử khôi phục định kỳ.
- Đồng bộ Notion thật: cần `NOTION_API_KEY`, `NOTION_DATABASE_ID` và đồng ý rõ phạm vi dữ liệu; mặc định chỉ đồng bộ tổng hợp ẩn danh.
- AI ngoài: cần `AI_API_KEY` và chọn model; chỉ gửi dữ liệu đã ẩn danh/tổng hợp khi chưa có đồng ý khác.

## Nguyên tắc dữ liệu
Không nhập secret thật vào repo, chat hay file mẫu. Không gửi dữ liệu học sinh thật cho AI/Notion khi chưa có đồng ý và cấu hình. AI chỉ nháp nhận xét, phân tích câu sai, kế hoạch phụ đạo; giáo viên chốt.

## Phản biện bảo mật đã áp dụng
- Logic chấm, điểm, học phí và phân quyền phải kiểm lại ở server, không tin dữ liệu từ WASM.
- AI chỉ nhận dữ liệu ẩn danh/tổng hợp, giáo viên duyệt trước khi dùng.
- Google Drive backup mã hoá trước khi tải lên, khoá mã hoá tách khỏi file backup, phải test khôi phục; token OAuth không để trong WASM.
- Notion chỉ preview tổng hợp không nhạy cảm.
- Học phí tách sổ, mọi sửa có lịch sử/audit ở giai đoạn phân quyền.
- GitHub Actions quyền tối thiểu, ghim Trunk v0.22.3, chạy fmt/clippy/test trước artifact.
