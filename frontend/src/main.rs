use gloo_net::http::Request;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

const CSS: &str = r#"
*{box-sizing:border-box}body{margin:0;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;background:#f6f3ec;color:#1f2937}
header{background:#17365d;color:#fff;padding:18px 24px}header h1{margin:0;font-size:28px}header p{margin:6px 0 0;opacity:.88}
.layout{display:grid;grid-template-columns:250px 1fr;min-height:calc(100vh - 92px)}nav{background:#fff;border-right:1px solid #ddd6c7;padding:14px;display:flex;flex-direction:column;gap:6px}
nav button,button{background:#eef2f7;border:1px solid #cbd5e1;border-radius:10px;padding:9px 12px;cursor:pointer;text-align:left;font:inherit}
nav button.active{background:#17365d;color:#fff}button.primary{background:#b45309;color:#fff;border-color:#92400e;text-align:center}
main{padding:22px;overflow:auto}.card{background:#fff;border:1px solid #e2ddd0;border-radius:16px;padding:18px;margin-bottom:18px;box-shadow:0 2px 10px #0000000d}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:14px}.stat{font-size:34px;font-weight:800;color:#17365d}
form{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:12px;align-items:end}label{display:flex;flex-direction:column;gap:5px;font-weight:650}
input{padding:10px;border:1px solid #cbd5e1;border-radius:10px;font:inherit;background:#fff}table{width:100%;border-collapse:collapse;background:#fff}
th,td{border-bottom:1px solid #e5e7eb;padding:9px;text-align:left;vertical-align:top}th{background:#eef2f7}.status{white-space:pre-wrap;background:#fff7ed;border:1px solid #fed7aa;padding:12px;border-radius:12px;margin-bottom:16px}
.links{display:flex;gap:12px;flex-wrap:wrap}.links a{background:#17365d;color:#fff;padding:11px 16px;border-radius:10px;text-decoration:none;font-weight:700}
.small{color:#64748b}.danger{background:#fef2f2;border-color:#fecaca;color:#991b1b}@media(max-width:760px){.layout{grid-template-columns:1fr}nav{flex-direction:row;flex-wrap:wrap}main{padding:14px}}
"#;

const PAGES: &[(&str, &str, &str)] = &[
    ("dashboard", "Tổng quan", "/api/dashboard"),
    ("classes", "Lớp học", "/api/classes"),
    ("students", "Học sinh", "/api/students"),
    ("questions", "Ngân hàng câu hỏi", "/api/questions"),
    ("exams", "Đề và chấm 40-8-6", "/api/exams"),
    ("report", "Báo cáo", "/api/report"),
    ("gradebook", "Sổ điểm", "/api/gradebook"),
    ("timetable", "Thời khoá biểu", "/api/timetable"),
    ("lesson-log", "Sổ đầu bài", "/api/lesson-log"),
    ("attendance", "Điểm danh, chuyên cần", "/api/attendance"),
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
            ("student_id", "ID học sinh khi chấm"),
            ("exam_id", "ID đề khi chấm"),
            ("part1_correct", "Phần I: số câu đúng /40"),
            (
                "part2_correct_ideas",
                "Phần II: ý đúng từng câu, ví dụ 4,3,4,2,4,4,3,4",
            ),
            ("part3_correct", "Phần III: số câu đúng /6"),
            ("wrong_questions", "Câu sai, ví dụ Câu 12,Câu 31"),
        ],
        "gradebook" => &[
            ("student_id", "ID học sinh"),
            ("subject", "Môn"),
            ("column_name", "Cột điểm"),
            ("score", "Điểm"),
            ("note", "Ghi chú"),
        ],
        "timetable" => &[
            ("weekday", "Thứ 2-8"),
            ("period", "Tiết"),
            ("class_name", "Lớp"),
            ("subject", "Môn"),
            ("room", "Phòng"),
            ("note", "Ghi chú"),
        ],
        "lesson-log" => &[
            ("date", "Ngày"),
            ("period", "Tiết"),
            ("class_name", "Lớp"),
            ("subject", "Môn"),
            ("lesson", "Tên bài"),
            ("present", "Sĩ số có mặt"),
            ("absent", "Học sinh vắng"),
            ("comment", "Nhận xét tiết"),
        ],
        "attendance" => &[
            ("student_id", "ID học sinh"),
            ("date", "Ngày"),
            ("period", "Tiết"),
            ("status", "Có mặt/Vắng có phép/Vắng không phép/Đi muộn"),
            ("note", "Ghi chú"),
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
        "appeals" => &[
            ("student_id", "ID học sinh"),
            ("exam_id", "ID đề"),
            ("content", "Nội dung phúc khảo"),
            ("status", "Chờ xử lí/Đã xử lí"),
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
            | "part1_correct"
            | "part3_correct"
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
        "resolution" => "Xử lí",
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
    resp.json::<Value>().await.map_err(|e| e.to_string())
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
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

fn load(page: String, data: UseStateHandle<Value>, status: UseStateHandle<String>) {
    spawn_local(async move {
        let (_, url) = page_info(&page);
        match fetch_json(url).await {
            Ok(v) => data.set(v),
            Err(e) => status.set(format!("Không tải được dữ liệu: {e}")),
        }
    });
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
                match post_json(url, &body).await {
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
        Callback::from(move |_| {
            let v = (*values).clone();
            let body = json!({
                "student_id": v.get("student_id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                "exam_id": v.get("exam_id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
                "part1_correct": v.get("part1_correct").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0),
                "part2_correct_ideas": v.get("part2_correct_ideas").cloned().unwrap_or_default()
                    .split(',').filter_map(|s| s.trim().parse::<u32>().ok()).collect::<Vec<_>>(),
                "part3_correct": v.get("part3_correct").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0),
                "wrong_questions": v.get("wrong_questions").cloned().unwrap_or_default()
            });
            let status = status.clone();
            spawn_local(async move {
                match post_json("/api/grade", &body).await {
                    Ok(v) => status.set(format!("Kết quả chấm 40-8-6: {}", show(&v))),
                    Err(e) => status.set(format!("Không chấm được: {e}")),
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
        Callback::from(move |_| {
            let status = status.clone();
            spawn_local(async move {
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
            <header>
                <h1>{"KIM Teacher"}</h1>
                <p>{"Giao diện Rust WebAssembly · Backend Rust Axum · SQLite · Dữ liệu mẫu ẩn danh"}</p>
                <p class="small"><a href="/auth/google/start">{"Đăng nhập Google"}</a>{" · Demo dữ liệu giả, chưa đưa dữ liệu học sinh thật lên mạng"}</p>
            </header>
            <div class="layout">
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
                            })}>{*name}</button>
                        }
                    }) }
                </nav>
                <main>
                    <h2>{title}</h2>
                    if !status.is_empty() {
                        <div class="status">{(*status).clone()}</div>
                    }
                    { render_page(&current, &data, &values, submit, grade, search, parent_template, page.clone(), status.clone()) }
                    <p class="small">{format!("API đang dùng: {endpoint}. Không đưa dữ liệu học sinh thật lên mạng trước khi có đăng nhập và phân quyền.")}</p>
                </main>
            </div>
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
                <section class="grid">
                    { stat("Lớp", &d["classes"]) }
                    { stat("Học sinh", &d["students"]) }
                    { stat("Câu hỏi", &d["questions"]) }
                    { stat("Đề", &d["exams"]) }
                    { stat("Bài đã chấm", &d["results"]) }
                    { stat("Điểm trung bình", &d["avg_score"]) }
                </section>
                <section class="card">
                    <h3>{"Liên kết hệ sinh thái"}</h3>
                    <div class="links">
                        <a href="https://kimkenpkl.github.io/kim-grade/" target="_blank">{"KIM Grade: chấm phiếu, QR"}</a>
                        <a href="https://kimkenpkl.github.io/phongthi247/" target="_blank">{"phongthi247: thi thử online"}</a>
                        <a href="/api/export" target="_blank">{"Xuất JSON toàn bộ"}</a>
                    </div>
                </section>
            </>
        };
    }

    if page == "integrations" {
        return html! {
            <>
                <section class="card">
                    <h3>{"Trạng thái tích hợp"}</h3>
                    { render_value(data) }
                    <p class="small">{"Google OAuth/Drive và Notion đồng bộ thật chờ thầy cấp qua secure flow. AI ngoài chờ API key. Bản này chạy thật: trạng thái cấu hình, Notion preview tổng hợp ẩn danh, AI nháp local có giáo viên duyệt."}</p>
                    <div class="links">
                        <a href="/api/integrations/notion-preview" target="_blank">{"Xem Notion preview ẩn danh"}</a>
                        <a href="/api/export" target="_blank">{"Xuất JSON để sao lưu thủ công"}</a>
                    </div>
                </section>
            </>
        };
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
                    <h3>{if page == "exams" {"Tạo đề hoặc chấm bài"} else {"Thêm dữ liệu"}}</h3>
                    <form>
                        { for fields(page).iter().map(|(key, name)| input_field(key, name, values)) }
                        <button type="button" class="primary" onclick={submit}>
                            {if page == "exams" {"Tạo đề"} else {"Lưu"}}
                        </button>
                        if page == "exams" {
                            <button type="button" class="primary" onclick={grade}>{"Chấm 40-8-6"}</button>
                        }
                        if page == "guardians" {
                            <button type="button" onclick={parent_template}>{"Soạn mẫu tin Zalo phụ huynh"}</button>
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
                <h3>{"Danh sách"}</h3>
                { render_table(data, page, data, &page_state, &status) }
            </section>
        </>
    }
}

fn stat(name: &str, value: &Value) -> Html {
    html! {
        <section class="card">
            <div class="stat">{show(value)}</div>
            <div>{name}</div>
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
                { for map.iter().map(|(k, v)| stat(&label(k), v)) }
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
        return html! { <p>{"Chưa có dữ liệu."}</p> };
    };
    if rows.is_empty() {
        return html! { <p>{"Chưa có dữ liệu."}</p> };
    }
    let columns: Vec<String> = rows[0]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let can_delete = matches!(page, "classes" | "students" | "questions");
    html! {
        <div style="overflow:auto">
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
