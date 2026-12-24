# KIM Teacher (Rust)

App giáo viên viết toàn bộ bằng Rust: backend Axum, giao diện Yew WebAssembly, ngân hàng đề, quản lí lớp/học sinh, tạo đề, chấm phiếu qua KIM Grade, báo cáo phổ điểm/câu sai nhiều, mẫu thông báo phụ huynh, liên kết thi thử phongthi247 và chấm phiếu KIM Grade.

Tên project đề xuất: **KIM Teacher**, repo đề xuất `KimKenPkl/kim-teacher`. Dự án cộng đồng không kinh phí: bản chính thức online Cloudflare Workers + D1 + Access; GitHub Pages chỉ là bản giao diện trống chờ backend, không dữ liệu mẫu, bản Axum local làm dự phòng, dữ liệu thật không đưa lên Railway Free.

## Chạy một lệnh

```bash
./run.sh
```

Mở http://localhost:3000. `run.sh` build giao diện Yew bằng Trunk rồi chạy backend Axum. Lần đầu tự tạo SQLite `data/kim-teacher.db` trống, không seed dữ liệu mẫu.

Chạy thủ công: `cargo run --release`. Đổi cổng: `PORT=8080 cargo run --release`.

## Tính năng MVP giai đoạn 1

- Dashboard tổng quan, link KIM Grade + phongthi247.
- Lớp/học sinh: thêm, xoá, danh sách theo lớp/SBD.
- Ngân hàng câu hỏi: thêm, xoá, tìm kiếm theo chương/nội dung, gắn môn/chương/phần/mức độ/đáp án.
- Tạo đề từ ngân hàng, mã đề 3 số, xuất chuỗi KGKEY1 từng đề.
- Chấm phiếu bằng KIM Grade (đã bỏ chấm 40-8-6 trong app theo yêu cầu thầy 24/12/2026); điểm nhập sổ điểm/báo cáo.
- Thời khoá biểu + học bù + đối soát chuyên cần trên Worker/D1: `/api/timetable/v1/classes/{class_id}/slots|occurrences|reconciliation`.
- Báo cáo: phổ điểm 5 khoảng, câu sai nhiều, bảng điểm, xuất JSON toàn bộ.
- Phụ huynh: soạn mẫu thông báo, sao chép gửi Zalo/mail; app không tự gửi.
- Thi thử: link phongthi247; chấm phiếu/QR: link KIM Grade.

## Kiểm kê app cũ

- KIM Grade `KimKenPkl/kim-grade`: JS tĩnh, IndexedDB, OMR phiếu, QR/KGKEY1, thống kê, xuất CSV/Excel/ZIP SHA-256, live https://kimkenpkl.github.io/kim-grade/
- phongthi247 `KimKenPkl/phongthi247`: GitHub Pages + Apps Script/Google Sheet, phòng thi online, ngân hàng `data/bank`, đề `data/tests`, trộn đề/QR, báo cáo, live https://kimkenpkl.github.io/phongthi247/

KIM Teacher không thay hai app đó ngay; nó là lõi quản lí Rust, link qua và đồng bộ dần bằng JSON/CSV/KGKEY1. Xem `docs/kien-truc.md`, `docs/nhu-cau-giao-vien.md`, `docs/dong-bo.md`, `docs/bao-mat.md`.

## Deploy

- Backend: `docker compose up --build` hoặc binary Rust trên VPS/Fly.io/Render; SQLite file trong volume `data/`.
- GitHub Pages: chỉ host giao diện tĩnh trống; bản chính thức chạy Cloudflare Worker phục vụ frontend + API cùng origin sau Access. Không đưa dữ liệu học sinh lên Pages công khai.

## Kiểm tra

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

Giấy phép MIT, xem LICENSE.

Module sổ lớp chạy thật qua API: sổ điểm, thời khoá biểu/học bù/đối soát (`/api/timetable/v1/...`), sổ đầu bài + điểm danh (`/api/class-session/v1/...`), vi phạm, nhận xét, phụ huynh/Zalo. Legacy `/api/timetable`, `/api/attendance`, `/api/lesson-log`, `/api/grade` đã vô hiệu hoá (410).


## Giao diện Rust WebAssembly

- Frontend: Yew CSR trong `frontend/src/main.rs`, build bằng Trunk, phục vụ tại `/assets/`.
- Không có HTML/JavaScript viết tay cho tính năng. File `frontend/index.html` chỉ là khung khởi động tối thiểu bắt buộc của Trunk/WebAssembly; JavaScript nạp WASM do Trunk/wasm-bindgen sinh tự động.
- CSS nằm trong mã Rust. Mọi màn hình, form, bảng và gọi API viết bằng Rust.
- Cài công cụ một lần: `rustup target add wasm32-unknown-unknown && cargo install trunk --locked`.

## Đăng nhập, phân quyền, sao lưu

Google OIDC allowlist + Argon2id khẩn cấp, phiên cookie bảo mật, CSRF, khóa đăng nhập sai, RBAC theo lớp/bản ghi, nhật kí sửa điểm/học phí, sao lưu SQLite mã hoá có khôi phục kiểm chứng. Vận hành: `docs/runbook-van-hanh.md`.
