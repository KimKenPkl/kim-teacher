# Kiến trúc KIM Teacher

Axum + SQLite (WAL) + frontend HTML/JS nhúng trong binary. Một giáo viên/vài lớp: SQLite đủ, file dữ liệu dễ sao lưu; repository tách ở `src/db.rs` để sau chuyển PostgreSQL khi nhiều giáo viên/trường.

Module hiện tại: `main.rs` API/UI route, `db.rs` schema/seed, chấm phiếu qua KIM Grade (đã bỏ 40-8-6), Worker có billing/appeals/class-session/timetable. Lộ trình tách Cargo workspace domain/application/infrastructure/api khi tính năng phình.

GitHub Pages chỉ giới thiệu/demo. App thật: Axum phục vụ frontend + API cùng domain để session/cookie và phân quyền đúng. Đăng nhập Argon2 + session hết hạn là việc giai đoạn 2 trước khi đưa dữ liệu thật lên mạng.
