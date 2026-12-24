use gloo_net::http::Request;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

const CSS: &str = r#"
:root{--bg:#f5f4f0;--card:#fff;--ink:#1d1d1f;--muted:#6e6e73;--line:#e8e5de;--accent:#0071e3;--green:#248a3d;--amber:#b25e09;--red:#d70015;--radius:20px}
*{box-sizing:border-box}html{scroll-behavior:smooth}body{margin:0;font-family:-apple-system,BlinkMacSystemFont,'SF Pro Text','Segoe UI',Roboto,'Helvetica Neue',Arial,sans-serif;background:var(--bg);color:var(--ink);-webkit-font-smoothing:antialiased}
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}
.app{display:grid;grid-template-columns:268px minmax(0,1fr);min-height:100vh}
aside{position:sticky;top:0;height:100vh;overflow:auto;background:rgba(251,250,247,.92);backdrop-filter:blur(18px);border-right:1px solid var(--line);padding:22px 16px}
.brand{display:flex;gap:12px;align-items:center;padding:4px 8px 18px}.logo{width:44px;height:44px;border-radius:13px;background:linear-gradient(145deg,#1d1d1f,#3a3a3c);color:#fff;display:grid;place-items:center;font-weight:800;letter-spacing:.5px}
.brand h1{font-size:19px;margin:0;letter-spacing:-.02em}.brand p{margin:2px 0 0;color:var(--muted);font-size:12.5px}
.badge{display:inline-flex;align-items:center;gap:6px;background:#eaf6ee;color:var(--green);border:1px solid #cde9d5;padding:5px 10px;border-radius:999px;font-size:12px;font-weight:650}
.navlabel{color:#98989d;font-size:11px;font-weight:700;letter-spacing:.12em;text-transform:uppercase;margin:18px 10px 8px}
nav{display:flex;flex-direction:column;gap:3px}
nav button{appearance:none;border:0;background:transparent;color:#3a3a3c;border-radius:12px;padding:10px 12px;cursor:pointer;text-align:left;font:inherit;font-size:14.5px;display:flex;gap:11px;align-items:center;transition:.15s}
nav button:hover{background:#efede7}nav button.active{background:#1d1d1f;color:#fff;font-weight:650;box-shadow:0 6px 16px rgba(0,0,0,.14)}
nav .ic{width:22px;text-align:center;font-size:16px;flex:none}
.sidefoot{margin-top:22px;background:#fff;border:1px solid var(--line);border-radius:16px;padding:14px;font-size:13px;color:var(--muted);line-height:1.5}
main{padding:30px 34px 48px;max-width:1240px;width:100%;margin:0 auto}
.topbar{display:flex;justify-content:space-between;gap:16px;align-items:flex-start;margin-bottom:22px}
.eyebrow{color:var(--muted);font-size:13px;font-weight:650;letter-spacing:.04em;text-transform:uppercase}
h2{font-size:34px;letter-spacing:-.03em;margin:4px 0 6px}.subtitle{color:var(--muted);margin:0;font-size:15.5px;line-height:1.55}
.actions{display:flex;gap:10px;flex-wrap:wrap;justify-content:flex-end}
button{appearance:none;border:1px solid var(--line);background:#fff;color:var(--ink);border-radius:999px;padding:10px 18px;cursor:pointer;font:inherit;font-size:14.5px;font-weight:600;transition:.15s}
button:hover{transform:translateY(-1px);box-shadow:0 6px 18px rgba(0,0,0,.08)}
button.primary{background:var(--accent);border-color:var(--accent);color:#fff;text-align:center}
button.dark{background:#1d1d1f;border-color:#1d1d1f;color:#fff}
button.danger{background:#fff5f5;border-color:#ffd7d7;color:var(--red);padding:7px 13px}
.card{background:var(--card);border:1px solid rgba(0,0,0,.045);border-radius:var(--radius);padding:22px;margin-bottom:18px;box-shadow:0 10px 30px rgba(60,50,30,.055)}
.card h3{margin:0 0 6px;font-size:18px;letter-spacing:-.015em}.card .hint{color:var(--muted);font-size:13.5px;margin:0 0 16px;line-height:1.55}
.hero{background:linear-gradient(120deg,#fff 0%,#f3efe6 58%,#e9f2ec 100%);border:1px solid var(--line);border-radius:26px;padding:28px;margin-bottom:18px;display:grid;grid-template-columns:1.5fr 1fr;gap:24px;align-items:center}
.hero h3{font-size:27px;letter-spacing:-.025em;margin:8px 0}.hero p{color:#515154;line-height:1.65;margin:0}
.hero .links{margin-top:18px}.today{background:rgba(255,255,255,.78);border:1px solid rgba(0,0,0,.05);border-radius:20px;padding:18px}
.today h4{margin:0 0 12px;font-size:14px}.today li{margin:10px 0;color:#3a3a3c;font-size:14px;line-height:1.45}.today ul{margin:0;padding-left:18px}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(168px,1fr));gap:14px;margin-bottom:18px}
.statcard{background:#fff;border:1px solid rgba(0,0,0,.045);border-radius:20px;padding:19px;box-shadow:0 10px 30px rgba(60,50,30,.05)}
.statcard .ic{width:38px;height:38px;border-radius:12px;background:#f5f4f0;display:grid;place-items:center;font-size:19px;margin-bottom:14px}
.stat{font-size:32px;font-weight:750;letter-spacing:-.03em;line-height:1}.statlabel{color:var(--muted);font-size:13.5px;margin-top:7px}.delta{font-size:12.5px;color:var(--green);font-weight:650;margin-top:8px}
.two{display:grid;grid-template-columns:1.35fr 1fr;gap:18px}.two .card{margin-bottom:18px}
form{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:14px;align-items:end}
label{display:flex;flex-direction:column;gap:7px;font-weight:600;font-size:13.5px;color:#3a3a3c}
input,select,textarea{padding:12px 14px;border:1px solid #d9d6ce;border-radius:13px;font:inherit;background:#fbfaf8;color:var(--ink);outline:none;transition:.15s}
select,textarea{width:100%}textarea{min-height:96px;resize:vertical;font:inherit}input:focus,select:focus,textarea:focus{border-color:var(--accent);background:#fff;box-shadow:0 0 0 4px rgba(0,113,227,.13)}
.tablewrap{overflow:auto;border:1px solid var(--line);border-radius:16px}
table{width:100%;border-collapse:collapse;background:#fff;font-size:14.5px}
th,td{border-bottom:1px solid #efede7;padding:13px 15px;text-align:left;vertical-align:top;white-space:nowrap}
th{background:#faf9f6;color:var(--muted);font-size:12px;letter-spacing:.06em;text-transform:uppercase}
tbody tr:hover{background:#fbfaf7}tbody tr:last-child td{border-bottom:0}
.status{white-space:pre-wrap;background:#fff8ec;border:1px solid #f3dfba;color:#6b4a12;padding:14px 16px;border-radius:16px;margin-bottom:18px;line-height:1.55;font-size:14.5px}
.links{display:flex;gap:10px;flex-wrap:wrap}.links a{background:#1d1d1f;color:#fff;padding:11px 17px;border-radius:999px;text-decoration:none;font-weight:650;font-size:14.5px}
.links a.secondary{background:#fff;color:var(--ink);border:1px solid var(--line)}
.small{color:var(--muted);font-size:13px;line-height:1.6}.empty{text-align:center;color:var(--muted);padding:28px 12px}
.progress{height:8px;background:#efede7;border-radius:99px;overflow:hidden;margin-top:8px}.progress i{display:block;height:100%;background:linear-gradient(90deg,#34c759,#0071e3);border-radius:99px}
@media(max-width:900px){.app{grid-template-columns:1fr}aside{position:static;height:auto;padding:16px;border-right:0;border-bottom:1px solid var(--line)}
.brand{padding-bottom:10px}.sidefoot,.navlabel{display:none}nav{flex-direction:row;overflow-x:auto;padding-bottom:4px;-webkit-overflow-scrolling:touch}
nav button{white-space:nowrap;padding:9px 13px}nav .ic{display:none}main{padding:22px 16px 40px}h2{font-size:29px}
.topbar{flex-direction:column}.actions{justify-content:flex-start}.hero,.two{grid-template-columns:1fr}.grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:430px){.grid{grid-template-columns:1fr 1fr}.stat{font-size:27px}.card,.hero{padding:18px}}
"#;

const PAGES: &[(&str, &str, &str)] = &[
    ("dashboard", "Tổng quan", "/api/dashboard"),
    ("classes", "Lớp học", "/api/classes"),
    ("students", "Học sinh", "/api/students"),
    ("questions", "Ngân hàng câu hỏi", "/api/questions"),
    ("exams", "Đề kiểm tra", "/api/exams"),
    ("report", "Báo cáo", "/api/report"),
    ("gradebook", "Sổ điểm", "/api/gradebook"),
    ("timetable", "Thời khoá biểu, học bù", "/api/classes"),
    ("lesson-log", "Sổ đầu bài", "/api/classes"),
    ("attendance", "Điểm danh, chuyên cần", "/api/classes"),
    ("violations", "Vi phạm", "/api/violations"),
    ("comments", "Nhận xét học tập", "/api/comments"),
    ("guardians", "Phụ huynh, Zalo", "/api/guardians"),
    (
        "student-documents",
        "Hồ sơ, ảnh thẻ, CCCD",
        "/api/student-documents",
    ),
    ("funds", "Quỹ lớp", "/api/funds"),
    ("fund-payments", "Thu quỹ", "/api/fund-payments"),
    ("fund-expenses", "Chi quỹ", "/api/fund-expenses"),
    ("tuition-fees", "Học phí từng em", "/api/tuition-fees"),
    ("bank-accounts", "Tài khoản ngân hàng", "/api/bank-accounts"),
    (
        "bank-transactions",
        "Sao kê ngân hàng",
        "/api/bank-transactions",
    ),
    ("plans", "Kế hoạch, lịch nghỉ", "/api/plans"),
    ("announcements", "Thông báo", "/api/announcements"),
    ("appeals", "Phúc khảo học sinh", "/api/appeals"),
    ("integrations", "AI, Google, Notion", "/api/integrations"),
];

fn page_info(id: &str) -> (&'static str, &'static str) {
    PAGES
        .iter()
        .find(|p| p.0 == id)
        .map(|p| (p.1, p.2))
        .unwrap_or(("Tổng quan", "/api/dashboard"))
}

fn icon(id: &str) -> &'static str {
    match id {
        "dashboard" => "⌂",
        "classes" => "▦",
        "students" => "◎",
        "questions" => "?",
        "exams" => "✎",
        "report" => "◔",
        "gradebook" => "▤",
        "timetable" => "◷",
        "lesson-log" => "☰",
        "attendance" => "✓",
        "violations" => "!",
        "comments" => "✦",
        "guardians" => "♡",
        "student-documents" => "▣",
        "funds" => "₫",
        "fund-payments" => "↓",
        "fund-expenses" => "↑",
        "tuition-fees" => "₫",
        "bank-accounts" => "▭",
        "bank-transactions" => "⇄",
        "plans" => "▦",
        "announcements" => "♪",
        "appeals" => "↺",
        "integrations" => "✧",
        _ => "•",
    }
}

fn subtitle(page: &str) -> &'static str {
    match page {
        "dashboard" => "Việc hôm nay, lớp học và những điểm cần thầy để ý, gom trong một màn hình.",
        "classes" => "Quản lí lớp, sĩ số và ghi chú chủ nhiệm.",
        "students" => "Danh sách học sinh, mã số và lớp đang học.",
        "questions" => "Ngân hàng câu hỏi theo môn, chương, phần và mức độ.",
        "exams" => "Tạo đề và xuất KGKEY1 cho KIM Grade chấm phiếu.",
        "report" => "Phổ điểm, câu sai nhiều và học sinh cần hỗ trợ.",
        "gradebook" => "Điểm từng cột, tự tính trung bình và cảnh báo điểm thấp.",
        "attendance" => "Có mặt, vắng có phép, vắng không phép và đi muộn.",
        "timetable" => "Tiết cố định theo thứ, học bù, nghỉ, đổi tiết và đối soát chuyên cần.",
        "tuition-fees" => "Học phí từng em: đã đóng, còn thiếu, quá hạn và biên nhận.",
        "guardians" => "Liên hệ phụ huynh, Zalo và mẫu tin nhắn thầy duyệt trước khi gửi.",
        "plans" => "Lịch nghỉ lễ, Tết, học bù, kiểm tra và họp phụ huynh.",
        "appeals" => "Học sinh gửi phúc khảo, thầy xem xét và chốt kết luận theo từng đề.",
        _ => "Dữ liệu thật từ máy chủ, hiển thị theo quyền đăng nhập của thầy.",
    }
}

fn empty_data(page: &str) -> Value {
    match page {
        "dashboard" => {
            json!({"classes": 0, "students": 0, "questions": 0, "exams": 0, "results": 0, "avg_score": Value::Null})
        }
        "appeals" => {
            json!({"options": {"classes": [], "students": [], "exams": []}, "appeals": []})
        }
        "report" => json!({"bands": {}, "most_wrong": [], "results": []}),
        _ => json!([]),
    }
}

fn api_error_message(error: &str) -> String {
    if error.contains("401") || error.to_lowercase().contains("unauthorized") {
        "Chưa đăng nhập hoặc phiên đã hết hạn. Thầy đăng nhập Google qua Cloudflare Access để dùng bản chính thức.".into()
    } else {
        "Chưa kết nối được máy chủ dữ liệu. Bản chính thức không hiển thị dữ liệu mẫu; thầy kiểm tra Worker/D1/Access đã deploy chưa.".into()
    }
}

fn fields(page: &str) -> &'static [(&'static str, &'static str)] {
    match page {
        "classes" => &[("name", "Tên lớp"), ("note", "Ghi chú")],
        "students" => &[
            ("class_id", "ID lớp"),
            ("code", "Mã học sinh"),
            ("name", "Họ tên"),
        ],
        "questions" => &[
            ("subject", "Môn"),
            ("chapter", "Chương"),
            ("part", "Phần 1/2/3"),
            ("level", "Mức độ"),
            ("content", "Nội dung câu hỏi"),
            ("options", "Phương án, ngăn bằng |"),
            ("answer", "Đáp án"),
        ],
        "exams" => &[
            ("title", "Tên đề"),
            ("code", "Mã đề 3 số"),
            ("question_ids", "ID câu hỏi, ngăn bằng dấu phẩy"),
        ],
        "gradebook" => &[
            ("student_id", "ID học sinh"),
            ("subject", "Môn"),
            ("column_name", "Cột điểm"),
            ("score", "Điểm"),
            ("note", "Ghi chú"),
        ],
        "timetable" => &[
            ("class_id", "ID lớp (xem danh sách bên dưới)"),
            ("weekday", "Thứ 2-8 (8 = Chủ nhật)"),
            ("period", "Tiết 1-20"),
            ("subject", "Môn"),
            ("room", "Phòng"),
            ("teacher_name", "Giáo viên"),
            ("effective_from", "Hiệu lực từ YYYY-MM-DD"),
            ("effective_to", "Hiệu lực đến (để trống = chưa kết thúc)"),
            ("lesson_date", "Ngày học bù/nghỉ/đổi YYYY-MM-DD"),
            ("kind", "Loại: makeup/extra/reschedule/holiday/exam"),
            ("replaces_date", "Ngày tiết gốc khi đổi tiết"),
            ("replaces_period", "Tiết gốc khi đổi tiết"),
            ("note", "Ghi chú"),
        ],
        "lesson-log" | "attendance" => &[
            ("class_id", "ID lớp (xem danh sách bên dưới)"),
            ("lesson_date", "Ngày YYYY-MM-DD"),
            ("period", "Tiết 1-20"),
            ("subject", "Môn"),
            ("lesson", "Tên bài"),
            ("comment", "Nhận xét tiết"),
        ],
        "violations" => &[
            ("student_id", "ID học sinh"),
            ("date", "Ngày"),
            ("period", "Tiết"),
            ("kind", "Loại lỗi"),
            ("level", "Mức độ"),
            ("handler", "Người ghi"),
            ("resolution", "Hướng xử lí"),
        ],
        "comments" => &[
            ("student_id", "ID học sinh"),
            ("subject", "Môn"),
            ("period_label", "Giai đoạn"),
            ("strength", "Điểm mạnh"),
            ("weakness", "Điểm yếu"),
            ("plan", "Kế hoạch hỗ trợ"),
            ("teacher_final", "Nhận xét thầy chốt"),
        ],
        "guardians" => &[
            ("student_id", "ID học sinh"),
            ("name", "Tên phụ huynh"),
            ("relation", "Quan hệ"),
            ("phone", "Số điện thoại"),
            ("zalo", "Zalo"),
            ("email", "Email"),
            ("is_primary", "Liên hệ chính 1/0"),
            ("note", "Ghi chú"),
        ],
        "student-documents" => &[
            ("student_id", "ID học sinh"),
            ("kind", "Ảnh thẻ/CCCD trước/CCCD sau"),
            ("file_name", "Tên file"),
            ("mime", "Định dạng"),
            ("size_bytes", "Dung lượng byte"),
            ("status", "Đủ/Thiếu"),
            ("note", "Ghi chú"),
        ],
        "funds" => &[
            ("name", "Tên quỹ"),
            ("purpose", "Mục đích"),
            ("amount", "Số tiền mỗi em"),
            ("due_date", "Hạn đóng"),
            ("public_level", "Mức công khai"),
        ],
        "fund-payments" => &[
            ("fund_id", "ID quỹ"),
            ("student_id", "ID học sinh"),
            ("amount", "Số tiền"),
            ("paid_date", "Ngày đóng"),
            ("method", "Hình thức"),
            ("note", "Ghi chú"),
        ],
        "tuition-fees" => &[
            ("student_id", "ID học sinh"),
            ("period_label", "Tháng/kì"),
            ("amount_due", "Mức thu"),
            ("discount", "Giảm/miễn"),
            ("amount_paid", "Đã đóng"),
            ("due_date", "Hạn đóng"),
            ("paid_date", "Ngày đóng"),
            ("method", "Hình thức"),
            ("receipt_no", "Số biên nhận"),
            ("status", "Đã đóng/Còn thiếu/Quá hạn/Miễn"),
            ("note", "Ghi chú"),
        ],
        "fund-expenses" => &[
            ("fund_id", "ID quỹ"),
            ("title", "Nội dung chi"),
            ("amount", "Số tiền"),
            ("spent_date", "Ngày chi"),
            ("receipt_note", "Chứng từ"),
        ],
        "bank-accounts" => &[
            ("bank_name", "Ngân hàng"),
            ("account_holder", "Chủ tài khoản"),
            ("account_masked", "Số tài khoản đã che"),
            ("qr_note", "Ghi chú QR chuyển khoản"),
        ],
        "bank-transactions" => &[
            ("account_id", "ID tài khoản"),
            ("txn_date", "Ngày giao dịch"),
            ("amount", "Số tiền"),
            ("content", "Nội dung sao kê"),
            ("matched_student_id", "ID học sinh đã khớp"),
            ("status", "Đã khớp/Chưa khớp"),
        ],
        "plans" => &[
            ("title", "Kế hoạch"),
            ("kind", "Nghỉ lễ/Tết/Học bù/Thi/Họp phụ huynh"),
            ("start_date", "Ngày bắt đầu"),
            ("due_date", "Ngày kết thúc/hạn"),
            ("class_name", "Lớp"),
            ("status", "Trạng thái"),
            ("note", "Ghi chú"),
        ],
        "announcements" => &[
            ("title", "Tiêu đề"),
            ("audience", "Học sinh/Phụ huynh/Lớp"),
            ("content", "Nội dung"),
            ("send_at", "Thời gian gửi"),
            ("status", "Nháp/Đã gửi"),
            ("approved", "Thầy duyệt 1/0"),
        ],
        _ => &[],
    }
}

fn is_number(key: &str) -> bool {
    matches!(
        key,
        "class_id"
            | "part"
            | "student_id"
            | "exam_id"
            | "replaces_period"
            | "score"
            | "weekday"
            | "period"
            | "present"
            | "is_primary"
            | "size_bytes"
            | "amount_due"
            | "discount"
            | "amount_paid"
            | "amount"
            | "fund_id"
            | "account_id"
            | "matched_student_id"
            | "approved"
    )
}

fn label(key: &str) -> String {
    match key {
        "id" => "ID",
        "name" => "Tên",
        "note" => "Ghi chú",
        "code" => "Mã",
        "class_name" => "Lớp",
        "subject" => "Môn",
        "chapter" => "Chương",
        "part" => "Phần",
        "level" => "Mức độ",
        "content" => "Nội dung",
        "options" => "Phương án",
        "answer" => "Đáp án",
        "title" => "Tiêu đề",
        "question_ids" => "ID câu hỏi",
        "student" => "Học sinh",
        "exam" => "Đề",
        "total" => "Tổng điểm",
        "wrong_questions" => "Câu sai",
        "student_id" => "ID học sinh",
        "exam_id" => "ID đề",
        "score" => "Điểm",
        "column_name" => "Cột điểm",
        "weekday" => "Thứ",
        "teacher_name" => "Giáo viên",
        "effective_from" => "Hiệu lực từ",
        "effective_to" => "Hiệu lực đến",
        "lesson_date" => "Ngày học",
        "replaces_date" => "Ngày tiết gốc",
        "replaces_period" => "Tiết gốc",
        "period" => "Tiết",
        "room" => "Phòng",
        "date" => "Ngày",
        "lesson" => "Bài dạy",
        "present" => "Có mặt",
        "absent" => "Vắng",
        "comment" => "Nhận xét",
        "status" => "Trạng thái",
        "kind" => "Loại",
        "handler" => "Người ghi",
        "resolution" => "Kết luận",
        "period_label" => "Giai đoạn",
        "strength" => "Điểm mạnh",
        "weakness" => "Điểm yếu",
        "plan" => "Kế hoạch",
        "teacher_final" => "Nhận xét chốt",
        "relation" => "Quan hệ",
        "phone" => "Điện thoại",
        "zalo" => "Zalo",
        "email" => "Email",
        "is_primary" => "Liên hệ chính",
        "file_name" => "Tên file",
        "mime" => "Định dạng",
        "size_bytes" => "Dung lượng",
        "purpose" => "Mục đích",
        "amount" => "Số tiền",
        "amount_due" => "Mức thu",
        "discount" => "Giảm/miễn",
        "amount_paid" => "Đã đóng",
        "receipt_no" => "Biên nhận",
        "due_date" => "Hạn",
        "public_level" => "Công khai",
        "fund_id" => "ID quỹ",
        "paid_date" => "Ngày đóng",
        "method" => "Hình thức",
        "spent_date" => "Ngày chi",
        "receipt_note" => "Chứng từ",
        "bank_name" => "Ngân hàng",
        "account_holder" => "Chủ tài khoản",
        "account_masked" => "Tài khoản đã che",
        "qr_note" => "QR",
        "account_id" => "ID tài khoản",
        "txn_date" => "Ngày giao dịch",
        "matched_student_id" => "Học sinh đã khớp",
        "start_date" => "Bắt đầu",
        "audience" => "Người nhận",
        "send_at" => "Thời gian gửi",
        "approved" => "Đã duyệt",
        "created_at" => "Tạo lúc",
        "class_id" => "Lớp",
        "student_code" => "Mã học sinh",
        "student_name" => "Học sinh",
        "exam_title" => "Đề",
        "exam_code" => "Mã đề",
        "version" => "Phiên bản",
        other => other,
    }
    .to_string()
}

fn show(v: &Value) -> String {
    match v {
        Value::Null => "".into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => {
            if *b {
                "Có".into()
            } else {
                "Không".into()
            }
        }
        Value::Number(n) => n.to_string().replace('.', ","),
        other => other.to_string(),
    }
}

async fn fetch_json(url: &str) -> Result<Value, String> {
    let resp = Request::get(url).send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let value = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    if (200..300).contains(&status) {
        Ok(value)
    } else {
        Err(format!(
            "HTTP {status}: {}",
            value["error"]["message"]
                .as_str()
                .unwrap_or("Máy chủ từ chối yêu cầu.")
        ))
    }
}

fn csrf_token() -> String {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlDocument>(d).ok())
        .and_then(|d| d.cookie().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|part| {
                let (k, v) = part.trim().split_once('=')?;
                (k == "kt_csrf").then(|| v.to_string())
            })
        })
        .unwrap_or_default()
}

async fn post_json(url: &str, payload: &Value) -> Result<Value, String> {
    let resp = Request::post(url)
        .header("x-csrf-token", &csrf_token())
        .json(payload)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let value = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    if (200..300).contains(&status) {
        Ok(value)
    } else {
        Err(format!(
            "HTTP {status}: {}",
            value["error"]["message"]
                .as_str()
                .unwrap_or("Máy chủ từ chối yêu cầu.")
        ))
    }
}

fn load(page: String, data: UseStateHandle<Value>, status: UseStateHandle<String>) {
    spawn_local(async move {
        if page == "appeals" {
            let list = fetch_json("/api/appeals").await;
            let options = fetch_json("/api/appeals/options").await;
            if let (Ok(list), Ok(options)) = (list, options) {
                if list["data"].is_array() && options["data"].is_object() {
                    data.set(json!({"options": options["data"], "appeals": list["data"]}));
                    return;
                }
            }
            data.set(empty_data(&page));
            status.set(api_error_message("appeals"));
            return;
        }
        let (_, url) = page_info(&page);
        match fetch_json(url).await {
            Ok(v) => data.set(v),
            Err(e) => {
                data.set(empty_data(&page));
                status.set(api_error_message(&e));
            }
        }
    });
}

fn idempotency_key(prefix: &str) -> String {
    let ms = js_sys::Date::now() as u64;
    let r = (js_sys::Math::random() * 1e15) as u64;
    format!("{prefix}-{ms:x}-{r:x}")
}

async fn send_json_idem(url: &str, payload: &Value, patch: bool) -> Result<Value, String> {
    let builder = if patch {
        Request::patch(url)
    } else {
        Request::post(url)
    };
    let resp = builder
        .header("x-csrf-token", &csrf_token())
        .header("Idempotency-Key", &idempotency_key("appeal"))
        .json(payload)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let ok = resp.ok();
    let value = resp.json::<Value>().await.map_err(|e| e.to_string())?;
    if ok {
        Ok(value)
    } else {
        Err(value["error"]["message"]
            .as_str()
            .unwrap_or("Máy chủ chưa xử lí được phúc khảo.")
            .to_string())
    }
}

fn appeal_status_label(status: &str) -> &'static str {
    match status {
        "pending" => "Chờ xử lí",
        "reviewing" => "Đang xem xét",
        "accepted" => "Chấp nhận",
        "rejected" => "Từ chối",
        "cancelled" => "Đã huỷ",
        _ => "Không rõ",
    }
}

fn payload(page: &str, values: &HashMap<String, String>) -> Value {
    if page == "exams" {
        return json!({
            "title": values.get("title").cloned().unwrap_or_default(),
            "code": values.get("code").cloned().unwrap_or_default(),
            "question_ids": values.get("question_ids").cloned().unwrap_or_default()
                .split(',').filter_map(|s| s.trim().parse::<i64>().ok()).collect::<Vec<_>>()
        });
    }
    let mut map = Map::new();
    for (key, _) in fields(page) {
        if let Some(raw) = values.get(*key) {
            if raw.trim().is_empty() {
                continue;
            }
            if is_number(key) {
                if let Ok(n) = raw.trim().replace(',', ".").parse::<f64>() {
                    map.insert((*key).into(), json!(n));
                    continue;
                }
            }
            map.insert((*key).into(), json!(raw.trim()));
        }
    }
    Value::Object(map)
}

#[function_component(App)]
fn app() -> Html {
    let page = use_state(|| "dashboard".to_string());
    let data = use_state(|| Value::Null);
    let status = use_state(String::new);
    let values = use_state(HashMap::<String, String>::new);

    {
        let data = data.clone();
        let status = status.clone();
        use_effect_with((*page).clone(), move |p| {
            load(p.clone(), data, status);
            || ()
        });
    }

    let current = (*page).clone();
    let (title, endpoint) = page_info(&current);

    let submit = {
        let page = page.clone();
        let data = data.clone();
        let status = status.clone();
        let values = values.clone();
        Callback::from(move |_| {
            let p = (*page).clone();
            let body = payload(&p, &values);
            let (_, url) = page_info(&p);
            let data = data.clone();
            let status = status.clone();
            spawn_local(async move {
                let result = if p == "timetable" {
                    let class_id = body["class_id"].as_f64().unwrap_or(0.0) as i64;
                    let mut slot = body.clone();
                    if let Some(obj) = slot.as_object_mut() {
                        for k in [
                            "class_id",
                            "lesson_date",
                            "kind",
                            "replaces_date",
                            "replaces_period",
                        ] {
                            obj.remove(k);
                        }
                    }
                    send_json_idem(
                        &format!("/api/timetable/v1/classes/{class_id}/slots"),
                        &slot,
                        false,
                    )
                    .await
                } else if matches!(p.as_str(), "attendance" | "lesson-log") {
                    let class_id = body["class_id"].as_f64().unwrap_or(0.0) as i64;
                    send_json_idem(
                        &format!("/api/class-session/v1/classes/{class_id}/sessions"),
                        &body,
                        false,
                    )
                    .await
                } else {
                    post_json(url, &body).await
                };
                match result {
                    Ok(v) => {
                        status.set(format!("Đã lưu: {}", show(&v)));
                        load(p, data, status);
                    }
                    Err(e) => status.set(format!("Không lưu được: {e}")),
                }
            });
        })
    };

    let grade = {
        let values = values.clone();
        let status = status.clone();
        let data = data.clone();
        Callback::from(move |_| {
            let v = (*values).clone();
            let class_id = v
                .get("class_id")
                .and_then(|x| x.trim().parse::<i64>().ok())
                .unwrap_or(0);
            let mut body = json!({
                "lesson_date": v.get("lesson_date").cloned().unwrap_or_default(),
                "period": v.get("period").and_then(|x| x.trim().parse::<i64>().ok()).unwrap_or(0),
                "kind": v.get("kind").cloned().unwrap_or_default(),
                "subject": v.get("subject").cloned().unwrap_or_default(),
                "room": v.get("room").cloned().unwrap_or_default(),
                "teacher_name": v.get("teacher_name").cloned().unwrap_or_default(),
                "note": v.get("note").cloned().unwrap_or_default(),
            });
            if body["kind"] == "reschedule" {
                body["replaces_date"] = json!(v.get("replaces_date").cloned().unwrap_or_default());
                body["replaces_period"] = json!(v
                    .get("replaces_period")
                    .and_then(|x| x.trim().parse::<i64>().ok())
                    .unwrap_or(0));
            }
            let status = status.clone();
            let data = data.clone();
            spawn_local(async move {
                match send_json_idem(
                    &format!("/api/timetable/v1/classes/{class_id}/occurrences"),
                    &body,
                    false,
                )
                .await
                {
                    Ok(v) => {
                        status.set(format!("Đã lưu học bù/nghỉ/đổi tiết: {}", show(&v)));
                        load("timetable".into(), data, status);
                    }
                    Err(e) => status.set(format!("Không lưu được: {e}")),
                }
            });
        })
    };

    let search = {
        let values = values.clone();
        let data = data.clone();
        let status = status.clone();
        Callback::from(move |_| {
            let q = values
                .get("q")
                .cloned()
                .unwrap_or_default()
                .replace(' ', "%20")
                .replace('&', "%26");
            let data = data.clone();
            let status = status.clone();
            spawn_local(async move {
                match fetch_json(&format!("/api/questions?q={q}")).await {
                    Ok(v) => data.set(v),
                    Err(e) => status.set(format!("Không tìm được: {e}")),
                }
            });
        })
    };

    let parent_template = {
        let status = status.clone();
        let values = values.clone();
        Callback::from(move |_| {
            let status = status.clone();
            let v = (*values).clone();
            spawn_local(async move {
                // Trang thời khoá biểu: nút này chạy đối soát chuyên cần
                // theo khoảng hiệu lực từ/đến đã điền.
                if let (Some(class_id), Some(from), Some(to)) = (
                    v.get("class_id").filter(|x| !x.trim().is_empty()),
                    v.get("effective_from").filter(|x| !x.trim().is_empty()),
                    v.get("effective_to").filter(|x| !x.trim().is_empty()),
                ) {
                    let url = format!(
                        "/api/timetable/v1/classes/{}/reconciliation?from={}&to={}",
                        class_id.trim(),
                        from.trim(),
                        to.trim()
                    );
                    match fetch_json(&url).await {
                        Ok(v) => status.set(format!(
                            "Đối soát chuyên cần: {}",
                            show(&v["data"]["summary"])
                        )),
                        Err(e) => status.set(format!("Không đối soát được: {e}")),
                    }
                    return;
                }
                match fetch_json("/api/parent-message").await {
                    Ok(v) => status.set(format!(
                        "{}\n\n{}",
                        v["template"].as_str().unwrap_or_default(),
                        v["note"].as_str().unwrap_or_default()
                    )),
                    Err(e) => status.set(format!("Không soạn được mẫu: {e}")),
                }
            });
        })
    };

    html! {
        <>
            <style>{CSS}</style>
            <div class="app">
                <aside>
                    <div class="brand">
                        <div class="logo">{"K"}</div>
                        <div>
                            <h1>{"KIM Teacher"}</h1>
                            <p>{"App giáo viên · Rust"}</p>
                        </div>
                    </div>
                    <span class="badge">{"● Bản chính thức"}</span>
                    <div class="navlabel">{"Quản lí lớp"}</div>
                    <nav>
                        { for PAGES.iter().map(|(id, name, _)| {
                            let page = page.clone();
                            let values = values.clone();
                            let status = status.clone();
                            let id_owned = (*id).to_string();
                            let active = current == *id;
                            html! {
                                <button class={if active {"active"} else {""}} onclick={Callback::from(move |_| {
                                    values.set(HashMap::new());
                                    status.set(String::new());
                                    page.set(id_owned.clone());
                                })}>
                                    <span class="ic">{icon(id)}</span><span>{*name}</span>
                                </button>
                            }
                        }) }
                    </nav>
                    <div class="sidefoot">
                        {"Dữ liệu thật chỉ hiển thị sau khi đăng nhập và đúng phân quyền."}
                        <br/><a href="/auth/google/start">{"Đăng nhập Google"}</a>
                    </div>
                </aside>
                <main>
                    <div class="topbar">
                        <div>
                            <div class="eyebrow">{"KIM Teacher"}</div>
                            <h2>{title}</h2>
                            <p class="subtitle">{subtitle(&current)}</p>
                        </div>
                        <div class="actions">
                            <a href="https://kimkenpkl.github.io/kim-grade/" target="_blank"><button class="dark">{"Mở KIM Grade"}</button></a>
                            <a href="/api/export" target="_blank"><button>{"Xuất dữ liệu"}</button></a>
                        </div>
                    </div>
                    if !status.is_empty() {
                        <div class="status">{(*status).clone()}</div>
                    }
                    { render_page(&current, &data, &values, submit, grade, search, parent_template, page.clone(), status.clone()) }
                    <p class="small">{format!("API: {endpoint} · Giao diện Rust WebAssembly · Dữ liệu thật từ Worker/D1 sau đăng nhập.")}</p>
                </main>
            </div>
        </>
    }
}

fn select_field(
    key: &'static str,
    name: &'static str,
    selected: &str,
    options: &[(String, String)],
    values: &UseStateHandle<HashMap<String, String>>,
) -> Html {
    let values = values.clone();
    html! {
        <label>{name}
            <select onchange={Callback::from(move |e: Event| {
                let input: web_sys::HtmlSelectElement = e.target_unchecked_into();
                let mut next = (*values).clone();
                next.insert(key.to_string(), input.value());
                if key == "appeal_class_id" {
                    next.remove("appeal_student_id");
                }
                values.set(next);
            })}>
                { for options.iter().map(|(value, label)| html! {
                    <option value={value.clone()} selected={value == selected}>{label}</option>
                }) }
            </select>
        </label>
    }
}

fn render_appeals(
    data: &UseStateHandle<Value>,
    values: &UseStateHandle<HashMap<String, String>>,
    status: &UseStateHandle<String>,
) -> Html {
    let root = (**data).clone();
    let classes = root["options"]["classes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let students_all = root["options"]["students"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let exams = root["options"]["exams"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let appeals = root["appeals"].as_array().cloned().unwrap_or_default();

    let class_options: Vec<(String, String)> = classes
        .iter()
        .map(|c| (show(&c["id"]), show(&c["name"])))
        .collect();
    let selected_class = values
        .get("appeal_class_id")
        .cloned()
        .filter(|id| class_options.iter().any(|(v, _)| v == id))
        .or_else(|| class_options.first().map(|(v, _)| v.clone()))
        .unwrap_or_default();
    let students: Vec<Value> = students_all
        .iter()
        .filter(|s| show(&s["class_id"]) == selected_class)
        .cloned()
        .collect();
    let student_options: Vec<(String, String)> = students
        .iter()
        .map(|s| {
            (
                show(&s["id"]),
                format!("{} · {}", show(&s["code"]), show(&s["name"])),
            )
        })
        .collect();
    let selected_student = values
        .get("appeal_student_id")
        .cloned()
        .filter(|id| student_options.iter().any(|(v, _)| v == id))
        .or_else(|| student_options.first().map(|(v, _)| v.clone()))
        .unwrap_or_default();
    let exam_options: Vec<(String, String)> = exams
        .iter()
        .map(|e| {
            (
                show(&e["id"]),
                format!("{} · mã {}", show(&e["title"]), show(&e["code"])),
            )
        })
        .collect();
    let selected_exam = values
        .get("appeal_exam_id")
        .cloned()
        .filter(|id| exam_options.iter().any(|(v, _)| v == id))
        .or_else(|| exam_options.first().map(|(v, _)| v.clone()))
        .unwrap_or_default();

    let submit = {
        let data = data.clone();
        let status = status.clone();
        let values = values.clone();
        let class_id = selected_class.clone();
        let student_id = selected_student.clone();
        let exam_id = selected_exam.clone();
        Callback::from(move |_| {
            let content = values
                .get("appeal_content")
                .cloned()
                .unwrap_or_default()
                .trim()
                .to_string();
            if content.chars().count() < 5 {
                status.set("Nội dung phúc khảo cần ít nhất 5 kí tự.".into());
                return;
            }
            let body = json!({
                "class_id": class_id.parse::<i64>().unwrap_or(0),
                "student_id": student_id.parse::<i64>().unwrap_or(0),
                "exam_id": exam_id.parse::<i64>().unwrap_or(0),
                "content": content,
            });
            let data = data.clone();
            let status = status.clone();
            spawn_local(async move {
                match send_json_idem("/api/appeals", &body, false).await {
                    Ok(_) => {
                        status.set("Đã gửi phúc khảo, trạng thái Chờ xử lí.".into());
                        load("appeals".into(), data, status);
                    }
                    Err(e) => status.set(api_error_message(&e)),
                }
            });
        })
    };

    html! {
        <>
            <section class="card">
                <h3>{"Gửi phúc khảo"}</h3>
                <p class="hint">{"Chọn lớp, học sinh và đề; không cần nhập ID. Mỗi học sinh chỉ có một phúc khảo đang mở cho cùng một đề."}</p>
                <form>
                    { select_field("appeal_class_id", "Lớp", &selected_class, &class_options, values) }
                    { select_field("appeal_student_id", "Học sinh", &selected_student, &student_options, values) }
                    { select_field("appeal_exam_id", "Đề kiểm tra", &selected_exam, &exam_options, values) }
                    <label>{"Nội dung phúc khảo"}
                        <textarea
                            value={values.get("appeal_content").cloned().unwrap_or_default()}
                            placeholder="Ví dụ: Câu 12 em tô B nhưng phiếu ghi sai, nhờ thầy rà lại."
                            oninput={{
                                let values = values.clone();
                                Callback::from(move |e: InputEvent| {
                                    let input: web_sys::HtmlTextAreaElement = e.target_unchecked_into();
                                    let mut next = (*values).clone();
                                    next.insert("appeal_content".into(), input.value());
                                    values.set(next);
                                })
                            }}
                        />
                    </label>
                    <button type="button" class="primary" onclick={submit}>{"Gửi phúc khảo"}</button>
                </form>
            </section>
            <section class="card">
                <h3>{"Xử lí phúc khảo"}</h3>
                <p class="hint">{"Chờ xử lí → Đang xem xét → Chấp nhận/Từ chối. Chấp nhận hoặc từ chối phải ghi kết luận; huỷ được khi đang chờ hoặc đang xem xét."}</p>
                <form>
                    { input_field("appeal_resolution", "Kết luận của thầy", values) }
                </form>
                if appeals.is_empty() {
                    <div class="empty">{"Chưa có phúc khảo nào."}</div>
                } else {
                    <div class="tablewrap"><table>
                        <thead><tr>
                            <th>{"Học sinh"}</th><th>{"Lớp"}</th><th>{"Đề"}</th>
                            <th>{"Nội dung"}</th><th>{"Trạng thái"}</th>
                            <th>{"Kết luận"}</th><th>{"Thao tác"}</th>
                        </tr></thead>
                        <tbody>
                        { for appeals.iter().map(|row| {
                            let row = row.clone();
                            let row_status = row["status"].as_str().unwrap_or_default().to_string();
                            let actions: Vec<(&'static str, &'static str)> = match row_status.as_str() {
                                "pending" => vec![("reviewing", "Đang xem xét"), ("cancelled", "Huỷ")],
                                "reviewing" => vec![("accepted", "Chấp nhận"), ("rejected", "Từ chối"), ("cancelled", "Huỷ")],
                                _ => Vec::new(),
                            };
                            html! {
                                <tr>
                                    <td>{format!("{} · {}", show(&row["student_code"]), show(&row["student_name"]))}</td>
                                    <td>{show(&row["class_name"])}</td>
                                    <td>{format!("{} · mã {}", show(&row["exam_title"]), show(&row["exam_code"]))}</td>
                                    <td style="white-space:normal;min-width:220px">{show(&row["content"])}</td>
                                    <td><span class="badge">{appeal_status_label(&row_status)}</span></td>
                                    <td style="white-space:normal;min-width:160px">{show(&row["resolution"])}</td>
                                    <td><div class="links">
                                        { for actions.into_iter().map(|(to_status, label)| {
                                            let data = data.clone();
                                            let status = status.clone();
                                            let values = values.clone();
                                            let row = row.clone();
                                            html! {
                                                <button type="button" onclick={Callback::from(move |_| {
                                                    let resolution = values.get("appeal_resolution").cloned().unwrap_or_default().trim().to_string();
                                                    if matches!(to_status, "accepted" | "rejected") && resolution.chars().count() < 3 {
                                                        status.set("Chấp nhận/từ chối phải ghi kết luận trước.".into());
                                                        return;
                                                    }
                                                    let id = row["id"].as_i64().unwrap_or(0);
                                                    let version = row["version"].as_i64().unwrap_or(1);
                                                    let body = json!({
                                                        "status": to_status,
                                                        "expected_version": version,
                                                        "resolution": resolution,
                                                    });
                                                    let data = data.clone();
                                                    let status = status.clone();
                                                    spawn_local(async move {
                                                        match send_json_idem(&format!("/api/appeals/{id}"), &body, true).await {
                                                            Ok(_) => {
                                                                status.set(format!("Đã chuyển phúc khảo sang {}.", appeal_status_label(to_status)));
                                                                load("appeals".into(), data, status);
                                                            }
                                                            Err(e) => status.set(api_error_message(&e)),
                                                        }
                                                    });
                                                })}>{label}</button>
                                            }
                                        }) }
                                    </div></td>
                                </tr>
                            }
                        }) }
                        </tbody>
                    </table></div>
                }
            </section>
        </>
    }
}

#[allow(clippy::too_many_arguments)]
fn render_page(
    page: &str,
    data: &UseStateHandle<Value>,
    values: &UseStateHandle<HashMap<String, String>>,
    submit: Callback<MouseEvent>,
    grade: Callback<MouseEvent>,
    search: Callback<MouseEvent>,
    parent_template: Callback<MouseEvent>,
    page_state: UseStateHandle<String>,
    status: UseStateHandle<String>,
) -> Html {
    if page == "dashboard" {
        let d = &**data;
        return html! {
            <>
                <section class="hero">
                    <div>
                        <span class="badge">{"Hôm nay"}</span>
                        <h3>{"Chào thầy."}</h3>
                        <p>{"Xem nhanh điểm danh, bài đã chấm, học phí còn thiếu và câu học sinh hay sai. Mọi thứ gom lại để thầy xử lí trong vài phút."}</p>
                        <div class="links">
                            <a href="https://kimkenpkl.github.io/kim-grade/" target="_blank">{"Chấm phiếu KIM Grade"}</a>
                            <a class="secondary" href="https://kimkenpkl.github.io/phongthi247/" target="_blank">{"Thi thử phongthi247"}</a>
                        </div>
                    </div>
                    <div class="today">
                        <h4>{"Cần để ý"}</h4>
                        <ul>
                            <li>{"Nhập lớp và học sinh để bắt đầu."}</li>
                            <li>{"Kiểm tra phân quyền trước khi nhập dữ liệu thật."}</li>
                            <li>{"Sao lưu và thử khôi phục trước khi dùng chính thức."}</li>
                        </ul>
                    </div>
                </section>
                <section class="grid">
                    { stat("▦", "Lớp học", &d["classes"], "Đang quản lí") }
                    { stat("◎", "Học sinh", &d["students"], "Theo quyền truy cập") }
                    { stat("?", "Câu hỏi", &d["questions"], "Ngân hàng đề") }
                    { stat("✎", "Đề kiểm tra", &d["exams"], "Đã tạo") }
                    { stat("✓", "Bài đã chấm", &d["results"], "Kết quả đã nhập") }
                    { stat("◔", "Điểm trung bình", &d["avg_score"], "Thang 10") }
                </section>
                <div class="two">
                    <section class="card">
                        <h3>{"Tiến độ ôn tập"}</h3>
                        <p class="hint">{"Chưa có dữ liệu tiến độ từ máy chủ."}</p>
                        <p>{"Chưa có lớp nào được cấp quyền hoặc chưa nhập dữ liệu."}</p>
                    </section>
                    <section class="card">
                        <h3>{"Hệ sinh thái KIM"}</h3>
                        <p class="hint">{"Chấm phiếu, thi thử và quản lí lớp nối với nhau."}</p>
                        <div class="links">
                            <a href="https://kimkenpkl.github.io/kim-grade/" target="_blank">{"KIM Grade"}</a>
                            <a class="secondary" href="https://kimkenpkl.github.io/phongthi247/" target="_blank">{"phongthi247"}</a>
                            <a class="secondary" href="/api/export" target="_blank">{"Xuất JSON"}</a>
                        </div>
                    </section>
                </div>
            </>
        };
    }

    if page == "integrations" {
        return html! {
            <>
                <section class="card">
                    <h3>{"Trạng thái tích hợp"}</h3>
                    { render_value(data) }
                    <p class="small">{"Google OAuth/Drive và Notion đồng bộ thật chờ thầy cấp qua secure flow. AI ngoài chờ API key. Bản này chạy thật: trạng thái cấu hình, Notion preview tổng hợp, AI nháp local có giáo viên duyệt."}</p>
                    <div class="links">
                        <a href="/api/integrations/notion-preview" target="_blank">{"Xem Notion preview"}</a>
                        <a href="/api/export" target="_blank">{"Xuất JSON để sao lưu thủ công"}</a>
                    </div>
                </section>
            </>
        };
    }
    if page == "appeals" {
        return render_appeals(data, values, &status);
    }
    if page == "report" {
        let d = &**data;
        return html! {
            <>
                <section class="card"><h3>{"Phổ điểm"}</h3>{ render_value(&d["bands"]) }</section>
                <section class="card"><h3>{"Câu sai nhiều"}</h3>{ render_table(&d["most_wrong"], page, data, &page_state, &status) }</section>
                <section class="card"><h3>{"Bảng điểm"}</h3>{ render_table(&d["results"], page, data, &page_state, &status) }</section>
            </>
        };
    }

    html! {
        <>
            if page == "questions" {
                <section class="card">
                    <form>
                        { input_field("q", "Tìm theo môn, chương, nội dung", values) }
                        <button type="button" class="primary" onclick={search}>{"Tìm câu hỏi"}</button>
                    </form>
                </section>
            }
            if !fields(page).is_empty() {
                <section class="card">
                    <h3>{if page == "exams" {"Tạo đề"} else if page == "timetable" {"Thêm tiết cố định hoặc học bù"} else {"Thêm dữ liệu"}}</h3><p class="hint">{"Điền thông tin rồi bấm lưu vào máy chủ."}</p>
                    <form>
                        { for fields(page).iter().map(|(key, name)| input_field(key, name, values)) }
                        <button type="button" class="primary" onclick={submit}>
                            {if page == "exams" {"Tạo đề"} else if page == "timetable" {"Lưu tiết cố định"} else {"Lưu"}}
                        </button>
                        if page == "timetable" {
                            <button type="button" class="primary" onclick={grade}>{"Lưu học bù/nghỉ/đổi tiết"}</button>
                        }
                        if page == "guardians" {
                            <button type="button" onclick={parent_template.clone()}>{"Soạn mẫu tin Zalo phụ huynh"}</button>
                        }
                        if page == "timetable" {
                            <button type="button" onclick={parent_template}>{"Đối soát chuyên cần (điền ID lớp + hiệu lực từ/đến)"}</button>
                        }
                    </form>
                    if page == "student-documents" {
                        <p class="small">{"Bản này lưu metadata hồ sơ. Upload file ảnh thẻ/CCCD thật để giai đoạn sau, kèm phân quyền và sao lưu mã hoá."}</p>
                    }
                    if page == "bank-accounts" {
                        <p class="small">{"Chỉ lưu số tài khoản đã che. App không lưu mật khẩu và không tự đăng nhập ngân hàng."}</p>
                    }
                </section>
            }
            <section class="card">
                <h3>{"Danh sách"}</h3><p class="hint">{"Dữ liệu thật theo quyền đăng nhập."}</p>
                { render_table(data, page, data, &page_state, &status) }
            </section>
        </>
    }
}

fn stat(icon_text: &str, name: &str, value: &Value, sub: &str) -> Html {
    html! {
        <section class="statcard">
            <div class="ic">{icon_text}</div>
            <div class="stat">{show(value)}</div>
            <div class="statlabel">{name}</div>
            <div class="delta">{sub}</div>
        </section>
    }
}

fn input_field(
    key: &'static str,
    name: &'static str,
    values: &UseStateHandle<HashMap<String, String>>,
) -> Html {
    let value = values.get(key).cloned().unwrap_or_default();
    let values = values.clone();
    html! {
        <label>{name}
            <input value={value} oninput={Callback::from(move |e: InputEvent| {
                let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                let mut next = (*values).clone();
                next.insert(key.to_string(), input.value());
                values.set(next);
            })} />
        </label>
    }
}

fn render_value(value: &Value) -> Html {
    match value {
        Value::Object(map) => html! {
            <div class="grid">
                { for map.iter().map(|(k, v)| stat("•", &label(k), v, "")) }
            </div>
        },
        _ => html! { <p>{show(value)}</p> },
    }
}

fn render_table(
    value: &Value,
    page: &str,
    data: &UseStateHandle<Value>,
    page_state: &UseStateHandle<String>,
    status: &UseStateHandle<String>,
) -> Html {
    let Some(rows) = value.as_array() else {
        return html! { <div class="empty">{"Chưa có dữ liệu."}</div> };
    };
    if rows.is_empty() {
        return html! { <div class="empty">{"Chưa có dữ liệu."}</div> };
    }
    let columns: Vec<String> = rows[0]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let can_delete = matches!(page, "classes" | "students" | "questions");
    html! {
        <div class="tablewrap">
        <table>
            <thead><tr>
                { for columns.iter().map(|c| html! { <th>{label(c)}</th> }) }
                if can_delete { <th>{"Thao tác"}</th> }
            </tr></thead>
            <tbody>
            { for rows.iter().map(|row| {
                let id = row["id"].as_i64().unwrap_or(0);
                let data = data.clone();
                let status = status.clone();
                let page_owned = page.to_string();
                let _ = page_state;
                html! {
                    <tr>
                        { for columns.iter().map(|c| html! { <td>{show(&row[c])}</td> }) }
                        if can_delete {
                            <td><button class="danger" onclick={Callback::from(move |_| {
                                let url = format!("/api/{page_owned}/{id}");
                                let data = data.clone();
                                let status = status.clone();
                                let p = page_owned.clone();
                                spawn_local(async move {
                                    match Request::delete(&url).header("x-csrf-token", &csrf_token()).send().await {
                                        Ok(_) => load(p, data, status),
                                        Err(e) => status.set(format!("Không xoá được: {e}")),
                                    }
                                });
                            })}>{"Xoá"}</button></td>
                        }
                    </tr>
                }
            }) }
            </tbody>
        </table>
        </div>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
