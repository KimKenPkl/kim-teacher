# Đồng bộ KIM Grade / phongthi247

Giai đoạn 1: link trực tiếp hai app live; xuất JSON `/api/export`; xuất KGKEY1 từng đề `/api/exams/{id}/kgkey` để dán vào KIM Grade.

Giai đoạn 2: import/export CSV/Excel/JSON có mã ổn định cho lớp/học sinh/câu hỏi/đề; màn xem trước, báo trùng theo mã, lịch sử import; nhập đề JSON phongthi247 `data/tests` và ngân hàng `data/bank`; nhập kết quả CSV từ KIM Grade/phongthi247 ghép theo SBD + mã đề.

Không đồng bộ hai chiều tự động khi chưa có auth và quy tắc xung đột; mỗi lần import phải xem trước và ghi audit.
