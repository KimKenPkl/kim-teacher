# Bản đồ nhu cầu giáo viên

| Vòng việc | Nhu cầu | MVP | Link app cũ | Giai đoạn sau |
|---|---|---|---|---|
| Ngày | Lịch dạy, điểm danh, giao bài, chữa câu sai | Dashboard, câu sai nhiều | phongthi247 giao/thi thử | Lịch dạy, điểm danh, hạn nộp |
| Tuần | Ngân hàng đề, soạn/trộn đề, kiểm tra định kì, sổ điểm, phụ đạo | Ngân hàng, tạo đề, chấm phiếu qua KIM Grade, báo cáo | KIM Grade trộn/chấm phiếu/QR; phongthi247 trộn đề | Ma trận, trộn nhiều mã PDF, nhóm phụ đạo tự đề xuất |
| Kì | Tổng kết điểm, phụ huynh, hồ sơ/học bạ, báo cáo trường | Mẫu phụ huynh, xuất JSON | KIM Grade bảng điểm/Excel | Học bạ, mẫu báo cáo Sở/trường, cổng phụ huynh |
| Luôn luôn | Sao lưu, bảo mật, khôi phục | SQLite WAL, xuất JSON | KIM Vault ZIP SHA-256 | Sao lưu mã hoá tự động, audit sửa điểm, phân quyền lớp |

Luồng cốt lõi: Ngân hàng đề → soạn/trộn → in/giao → thi thử/chấm phiếu → sổ điểm → phân tích câu sai → phụ đạo/ôn tập → báo cáo phụ huynh.

## Bổ sung thầy chốt 24/12/2026

Chạy thật trong MVP (API + bảng SQLite, dữ liệu mẫu ẩn danh): sổ điểm `gradebook`, thời khoá biểu `timetable`, sổ đầu bài `lesson-log`, điểm danh/chuyên cần `attendance` (có mặt/vắng có phép/vắng không phép/đi muộn), vi phạm `violations`, nhận xét học tập `comments`, phụ huynh/Zalo `guardians`. Endpoint chung `GET/POST /api/{resource}`.

Khung giai đoạn sau: nhập/xuất CSV-Excel có xem trước/báo trùng, trung bình môn/học kì cấu hình, nhắc tiết, cảnh báo vắng/vi phạm nhiều, tổng hợp nhận xét tự động để giáo viên sửa duyệt (AI chỉ nháp), hàng chờ Zalo đánh dấu đã gửi thủ công, link web lập biên bản vi phạm, che số điện thoại + nhật kí xem/xuất. Không tự gửi Zalo hàng loạt, không scraping/tự đăng nhập, không công khai xếp hạng vi phạm.

Thu chi quỹ: bảng `funds`, `fund-payments`, `fund-expenses` chạy thật qua API; công khai thu chi giai đoạn sau bằng link/token hết hạn, mức hiện danh sách do thầy chọn, chứng từ che nhạy cảm, xuất PDF công khai. Ngân hàng/sao kê: `bank-accounts` chỉ lưu số che một phần + QR note, `bank-transactions` đối soát thủ công/gợi ý khớp; không lưu mật khẩu, không tự đăng nhập ngân hàng, không tự thu tiền online khi chưa chốt cổng thanh toán. Phân quyền thủ quỹ/chủ nhiệm và nhật kí sửa/xoá/xem/xuất là giai đoạn sau trước dữ liệu thật.

Kế hoạch/thông báo: bảng `plans` (tuần/tháng/học kì, họp/kiểm tra/phụ đạo/sự kiện, việc cần làm/hạn chót) và `announcements` (lớp/trường/phụ huynh/học sinh, mẫu, lịch gửi, trạng thái nháp/đã duyệt/đã xem) chạy thật qua API. Nhắc việc tự động trong app, liên kết thời khoá biểu/sổ đầu bài/Zalo và xác nhận đã xem là giai đoạn sau; thầy duyệt trước khi gửi ra ngoài.

Cổng học sinh xem điểm/rà soát phiếu: bảng `appeals` (báo sai sót/phúc khảo) chạy thật qua API. Cổng đăng nhập mã học sinh/mật khẩu hoặc link token hết hạn, chỉ xem điểm/ảnh phiếu/đáp án đã tô của mình, đáp án đúng chỉ hiện sau khi thầy mở, câu đúng/sai, điểm từng phần, lịch sử điểm/nhận xét là giai đoạn sau cùng auth/phân quyền; không xem điểm bạn, nhật kí truy cập, che nhạy cảm.

Lịch nghỉ lễ/Tết, nghỉ học, học bù, thi, họp phụ huynh, sự kiện trường/lớp nằm trong `plans` loại `nghi_le/nghi_hoc/hoc_bu/thi/hop_phu_huynh/su_kien`, thông báo qua `announcements` + mẫu Zalo, xác nhận đã xem/nhắc trước hạn giai đoạn sau; đồng bộ thời khoá biểu/điểm danh để ngày nghỉ không tính vắng.
