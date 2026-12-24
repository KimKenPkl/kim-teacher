# Bảo mật dữ liệu

MVP chạy local, dữ liệu mẫu ẩn danh. Trước khi dùng dữ liệu học sinh thật trên mạng bắt buộc: đăng nhập Argon2, session hết hạn, phân quyền theo lớp, HTTPS, sao lưu mã hoá, nhật kí sửa điểm, giới hạn kích thước/quét file upload, không để đáp án trong frontend công khai, không tự gửi thông báo phụ huynh.

Dữ liệu học sinh là dữ liệu vị thành niên: thu thập tối thiểu, xuất file có cảnh báo, xoá/khôi phục theo yêu cầu nhà trường/phụ huynh.

Hồ sơ học sinh/ảnh thẻ/CCCD: MVP chỉ lưu metadata `student_documents` (loại, tên file, mime, dung lượng, trạng thái đủ/thiếu), chưa nhận file thật. Giai đoạn sau mới upload ảnh thẻ, CCCD trước/sau/PDF với kiểm tra định dạng/dung lượng, xem trước, tải có phân quyền, nhật kí xem/xuất, sao lưu mã hoá, che/không lưu số CCCD dạng rõ, tuyệt đối không đưa file thật vào repo/dữ liệu mẫu/log/AI. Ảnh thẻ dùng in danh sách/thẻ/hồ sơ.
