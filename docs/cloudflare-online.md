# KIM Teacher online trên Cloudflare (0 đồng)

Thầy chốt lưu hết trên mạng, không cắm máy local. Kiến trúc:

```text
Trình duyệt
  -> Cloudflare Access (Zero Trust + Google, allowlist email thầy)
  -> Worker Rust/WASM: /api/* + giao diện Yew tĩnh cùng origin
  -> D1 (SQLite) thay SQLite file
Bản Axum/SQLite local giữ làm dự phòng + công cụ sao lưu/khôi phục.
```

Dùng Workers Static Assets thay Pages riêng để cùng origin trên `workers.dev`, không cần domain. Nếu sau này có domain, có thể tách Pages cho frontend và gắn route `/api/*` cho Worker.

## Giới hạn miễn phí kiểm tra 24/12/2026

| Hạng mục | Free | Ý nghĩa với KIM Teacher |
|---|---|---|
| Static assets/Pages | băng thông không giới hạn, 500 build/tháng, file tối đa 25 MiB | giao diện Yew khoảng vài trăm KB, dư |
| Workers | 100.000 request/ngày, 10 ms CPU/request, 128 MB | đủ vài lớp; API phải nhẹ, phân trang, tránh báo cáo toàn trường |
| D1 | 5 GB, 5 triệu dòng đọc/ngày, 100.000 dòng ghi/ngày, DB tối đa 500 MB | đủ dữ liệu lớp nhiều năm nếu truy vấn có chỉ mục |
| KV | 1 GB, 100.000 đọc/ngày, 1.000 ghi/ngày | chỉ dùng cấu hình/cache nhỏ, không làm DB chính |
| R2 | 10 GB-tháng, 1 triệu Class A, 10 triệu Class B | **không dùng**: kích hoạt cần phương thức thanh toán, vượt hạn mức bị tính tiền |
| Zero Trust Access | gói free cho nhóm nhỏ | đăng nhập Google + allowlist, không cần tự băm mật khẩu |

Vượt hạn mức Workers/D1 thì lỗi tới 00:00 UTC, không tự trừ tiền vì không gắn thẻ. Argon2id không chạy trong 10 ms CPU nên bản online dùng Access/Google; Argon2id giữ ở bản Axum dự phòng.

## Code đã có

- `cloudflare/src/lib.rs`: Worker Rust, `/healthz`, `/api/me`, dashboard, lớp, học sinh, học phí, xuất sao lưu admin, RBAC theo vai trò, audit log, email từ Access.
- `cloudflare/migrations/0001_init.sql`: toàn bộ schema D1 sinh từ schema SQLite Axum, không dữ liệu thật.
- `cloudflare/wrangler.toml`: assets, binding D1, `AUTH_REQUIRED=1`. `database_id` là placeholder, điền khi tạo D1 thật.
- File đính kèm/CCCD: chưa dùng R2. Giai đoạn đầu chỉ metadata trong D1; file thật chờ phương án không thẻ hoặc thầy duyệt R2.

## Sao lưu

`GET /api/admin/export` (chỉ admin) xuất JSON các bảng cốt lõi. Định kỳ tải bản xuất, mã hoá bằng khóa riêng trước khi đưa lên Google Drive; khôi phục thử vào D1/SQLite dự phòng. Không để bản xuất dạng rõ trên mạng.

## Việc cần thầy duyệt trước khi deploy

1. Tạo tài khoản Cloudflare, bật Zero Trust Access, allowlist đúng email thầy.
2. Tạo D1 `kim-teacher`, điền `database_id`, chạy migration.
3. Đặt biến `ADMIN_EMAIL` trên host, không ghi vào repo.
4. Deploy với D1 trống, kiểm tra đăng nhập, phân quyền, xuất sao lưu/khôi phục, rồi mới nhập dữ liệu thật từng lớp.

Chưa đăng ký, chưa deploy, chưa thêm thẻ trong giai đoạn viết code này.

## Phản biện kimken áp dụng 24/12/2026

Suy luận của kimken, không phải lời Sarah. Đã áp vào code:

- Migration `cloudflare/migrations/0002_kimken_review.sql`: `source` + `external_id`
  (unique từng bảng) cho import, `deleted_at` xoá mềm, cột tiền `*_vnd` số nguyên
  đồng, cột điểm `*_centi` phần trăm nguyên. Id nội bộ giữ ổn định, không tái dùng.
- Không xoá cứng điểm/học phí/bài nộp; DELETE lớp/học sinh/câu hỏi là xoá mềm,
  danh sách lọc `deleted_at IS NULL`.
- `POST /api/import/preview`: xem trước, không ghi, báo `moi` / `trung_da_co` /
  `trung_trong_file` / `thieu_source_external_id`. Ghi thật chỉ sau khi giáo viên duyệt.
- Cloudflare Access chỉ là cổng đăng nhập; RBAC kiểm ở Worker theo lớp
  (`user_classes`) và quan hệ (`users.student_id`) khi ghi bản ghi gắn học sinh/chấm bài.
- Xuất sao lưu admin kèm manifest schema 2: mã hoá trước khi lên Drive, khoá tách
  riêng, khôi phục vào D1 riêng và đối chiếu số dòng/tổng tiền/điểm rồi mới dùng.

## Sổ cái học phí/quỹ/sao kê (module Dot, tích hợp Rust 24/12/2026)

- Migration `cloudflare/migrations/0004_billing_dot.sql`, code `cloudflare/src/billing.rs`.
- API: `/api/billing/v1/classes/{class_id}/charges`, `.../charges/{id}/payments|refunds|adjustments|void`,
  `.../fund/receipts|expenses`, `.../entries/{id}/reverse`,
  GET `.../receivables`, `.../statement` (JSON/CSV), `.../fund/summary`.
- Append-only: không sửa/xoá bút toán, sai thì đảo; tiền số nguyên VND;
  guard số dư trong trigger; ghi nguyên tử D1 batch; POST bắt buộc
  `Idempotency-Key`. Học phí tách quỹ lớp. Chỉ admin/teacher/homeroom/
  treasurer, giáo viên chỉ lớp trong `user_classes`, học sinh phải thuộc lớp.
- Chưa nối ngân hàng/cổng thanh toán, chưa đối soát sao kê ngân hàng tự động
  (vẫn `bank_transactions` làm tay), chưa deploy Cloudflare, dữ liệu thật
  chờ phê duyệt riêng.

## Phúc khảo học sinh (module Gemini, tích hợp Rust 24/12/2026)

- Migration `cloudflare/migrations/0005_appeals_gemini.sql`, code `cloudflare/src/appeals.rs`.
- API: `GET /api/appeals`, `GET /api/appeals/options`, `POST /api/appeals`,
  `GET /api/appeals/{id}` (kèm audit), `PATCH /api/appeals/{id}`.
- Trạng thái: `pending -> reviewing -> accepted|rejected`;
  `pending|reviewing -> cancelled`. Ba trạng thái cuối không mở lại.
  Chấp nhận/từ chối bắt buộc ghi kết luận.
- RBAC/IDOR: admin toàn bộ; giáo viên/chủ nhiệm chỉ lớp trong `user_classes`;
  học sinh/phụ huynh chỉ hồ sơ gắn `users.student_id`, chỉ huỷ đơn của mình.
  Ngoài phạm vi trả 404. Thủ quỹ không có quyền phúc khảo.
- POST/PATCH bắt buộc `Idempotency-Key`; PATCH bắt buộc `expected_version`
  (optimistic locking, thua race trả 409 kèm version hiện tại).
  Audit bất biến và idempotency ghi cùng D1 batch với thay đổi trạng thái.
  Một học sinh chỉ có một phúc khảo đang mở cho cùng một đề.
- Frontend chọn lớp/học sinh/đề từ `/api/appeals/options`, không nhập ID thô.
  Frontend bản chính thức không có dữ liệu mẫu/fallback tại chỗ; chưa có backend thì trạng thái trống và báo chưa kết nối;
  chưa deploy Cloudflare, chưa nhập dữ liệu thật.

## Điểm danh theo tiết + Sổ đầu bài (module Dot, tích hợp Rust 24/12/2026)

- Migration `cloudflare/migrations/0006_class_session_dot.sql`, code
  `cloudflare/src/class_session.rs`.
- API (9 route): prefix `/api/class-session/v1/classes/{class_id}` gồm
  POST/GET `sessions`, GET `sessions/{id}`, POST
  `sessions/{id}/edit|finalize|cancel|reopen`, GET `sessions/{id}/history`,
  GET `summary?from&to&student_id?`.
- Một session = một lớp + ngày + tiết (tiết 1-20, đánh số thống nhất cả
  ngày). Tạo tiết chụp roster hiện tại của lớp (1-100 em); em chưa gửi mark
  là `unmarked`, không mặc định có mặt. Sĩ số/có mặt/vắng suy ra từ marks,
  không nhập tay. Chốt (`finalized`) khi có tên bài và mọi em đã đánh dấu;
  sửa tiết đã chốt giữ trạng thái chốt và không được để unmarked. Hủy không
  xóa dữ liệu, không tính báo cáo, không giải phóng slot; mở lại về nháp,
  phải chốt lại. Không đổi lớp/ngày/tiết/roster sau khi tạo.
- Mỗi thay đổi là một revision bất biến chụp đầy đủ marks, kèm actor, thời
  gian, lý do (revision chính là audit; view `ktcs_audit`, `ktcs_current`,
  `ktcs_current_marks`). Trigger chặn sai thứ tự version, chuyển trạng thái
  sai, roster đổi, chốt thiếu mark, sửa/xóa cứng. POST bắt buộc
  `Idempotency-Key` (replay trả revision ban đầu, khác nội dung trả 409);
  sửa/chốt/hủy/mở lại bắt buộc `expected_version` (thua race trả 409
  `STALE_VERSION` kèm version hiện tại).
- Phân quyền: luôn cần đăng nhập thật; admin toàn bộ, teacher/homeroom chỉ
  lớp trong `user_classes`, ngoài phạm vi trả 404; học sinh/phụ huynh/thủ
  quỹ không có quyền module này. Summary chỉ tính tiết finalized theo lượt
  học sinh-tiết, đi muộn tính dự tiết nhưng tách riêng, nháp/hủy đếm riêng,
  mẫu số 0 trả tỷ lệ null.
- Legacy `/api/attendance` và `/api/lesson-log` generic bị vô hiệu hoá
  (410) để không dual-write; dữ liệu cũ chuyển bằng preview đối soát riêng
  có giáo viên xác nhận, chưa có import tự động. Hai màn hình frontend cũ
  cần nối sang API mới ở vòng UI.
- Giới hạn đã biết: lõi chưa có lịch sử chuyển lớp theo ngày nên tiết ngày
  cũ chụp roster hiện tại; chưa phân công theo từng tiết/môn, chưa khóa
  tuần/kỳ, chưa gửi phụ huynh. Chưa deploy Cloudflare, chưa nhập dữ liệu
  thật; bảng `ktcs_sessions`/`ktcs_revisions` đã đưa vào export/backup
  verify của admin.

## Thời khoá biểu + học bù + đối soát chuyên cần (hướng Dot, tích hợp Rust 24/12/2026)

- Thầy bỏ 40-8-6: Worker `/api/grade` trả 410, frontend/Axum gỡ chấm
  40-8-6, chấm phiếu dùng KIM Grade, điểm nhập sổ điểm.
- Migration `cloudflare/migrations/0007_timetable_dot.sql`, code
  `cloudflare/src/timetable.rs`. Không có file bàn giao Dot mới trong
  `browser_downloads` lúc tích hợp (mới nhất vẫn Class Session), nên
  triển khai theo đúng đề xuất vòng trước của Dot: thời khoá biểu, tiết
  học bù, báo cáo chuyên cần.
- API: prefix `/api/timetable/v1/classes/{class_id}` gồm GET/POST
  `slots`, GET `slots/{id}`, POST `slots/{id}/edit|cancel|reopen`, GET
  `slots/{id}/history`, tương tự `occurrences`, GET
  `reconciliation?from&to` (tối đa 92 ngày).
- slot = tiết cố định thứ 2-8 (8 = Chủ nhật) + tiết 1-20, hiệu lực
  effective_from..effective_to, chồng lấn hiệu lực cùng thứ/tiết bị chặn
  409. occurrence theo ngày: makeup/extra/exam thêm tiết, holiday xoá
  tiết thường ngày đó, reschedule dời tiết kèm replaces_date/period.
- Revision bất biến + lý do + Idempotency-Key + expected_version như
  class-session; huỷ không xoá, mở lại về active. RBAC: luôn đăng nhập
  thật, admin toàn bộ, teacher/homeroom chỉ lớp trong `user_classes`,
  ngoài phạm vi 404. Legacy `/api/timetable` generic trả 410.
- Đối soát sinh tiết dự kiến từ TKB + occurrence, khớp `ktcs_current`:
  finalized/draft/cancelled/missing, tiết ngoài TKB, chuyên cần từng em
  chỉ tính tiết finalized thuộc dự kiến (đi muộn tính dự tiết tách
  riêng, mẫu số 0 trả null). Frontend trang Thời khoá biểu lưu tiết cố
  định/học bù và chạy đối soát qua API thật, không dữ liệu mẫu.
- Bảng `kttt_items`/`kttt_revisions` đã đưa vào export/backup verify
  admin. Chưa deploy Cloudflare, chưa nhập dữ liệu thật.
