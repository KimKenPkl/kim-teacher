mod auth;
mod backup;
mod db;
mod scoring;

use axum::{
    extract::{ConnectInfo, Path, Query, Request, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{delete, get, post},
    Extension, Json, Router,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tower_http::{cors::CorsLayer, services::ServeDir};

type Db = Arc<Mutex<Connection>>;
type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn err(msg: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg})))
}

#[derive(Serialize, Deserialize)]
struct ClassIn {
    name: String,
    #[serde(default)]
    note: String,
}
#[derive(Serialize, Deserialize)]
struct StudentIn {
    class_id: i64,
    code: String,
    name: String,
}
#[derive(Serialize, Deserialize)]
struct QuestionIn {
    subject: String,
    chapter: String,
    part: i64,
    level: String,
    content: String,
    options: String,
    answer: String,
}
#[derive(Serialize, Deserialize)]
struct ExamIn {
    title: String,
    code: String,
    question_ids: Vec<i64>,
}
#[derive(Serialize, Deserialize)]
struct GradeIn {
    student_id: i64,
    exam_id: i64,
    part1_correct: u32,
    part2_correct_ideas: Vec<u32>,
    part3_correct: u32,
    #[serde(default)]
    wrong_questions: String,
}
#[derive(Deserialize)]
struct Search {
    q: Option<String>,
}

async fn dashboard(State(db): State<Db>) -> ApiResult {
    let c = db.lock().unwrap();
    let count = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    Ok(Json(json!({
        "classes": count("SELECT COUNT(*) FROM classes"),
        "students": count("SELECT COUNT(*) FROM students"),
        "questions": count("SELECT COUNT(*) FROM questions"),
        "exams": count("SELECT COUNT(*) FROM exams"),
        "results": count("SELECT COUNT(*) FROM results"),
        "avg_score": c.query_row("SELECT COALESCE(AVG(total),0) FROM results", [], |r| r.get::<_,f64>(0)).unwrap_or(0.0),
        "links": {
            "kim_grade": "https://kimkenpkl.github.io/kim-grade/",
            "phongthi247": "https://kimkenpkl.github.io/phongthi247/"
        }
    })))
}

fn rows(db: &Db, sql: &str, cols: &[&str]) -> Value {
    let c = db.lock().unwrap();
    let mut stmt = c.prepare(sql).unwrap();
    let mapped = stmt
        .query_map([], |row| {
            let mut obj = serde_json::Map::new();
            for (i, col) in cols.iter().enumerate() {
                let v: rusqlite::types::Value = row.get(i)?;
                obj.insert(
                    col.to_string(),
                    match v {
                        rusqlite::types::Value::Integer(n) => json!(n),
                        rusqlite::types::Value::Real(f) => json!(f),
                        rusqlite::types::Value::Text(s) => json!(s),
                        _ => Value::Null,
                    },
                );
            }
            Ok(Value::Object(obj))
        })
        .unwrap();
    json!(mapped.filter_map(|r| r.ok()).collect::<Vec<_>>())
}

async fn list_classes(State(db): State<Db>) -> Json<Value> {
    Json(rows(
        &db,
        "SELECT id,name,note FROM classes ORDER BY name",
        &["id", "name", "note"],
    ))
}
async fn create_class(State(db): State<Db>, Json(b): Json<ClassIn>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute(
        "INSERT INTO classes(name,note) VALUES(?1,?2)",
        params![b.name, b.note],
    )
    .map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"id": c.last_insert_rowid()})))
}
async fn delete_class(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute("DELETE FROM classes WHERE id=?1", params![id])
        .map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"deleted": id})))
}
async fn list_students(State(db): State<Db>) -> Json<Value> {
    Json(rows(&db, "SELECT s.id,s.class_id,c.name,s.code,s.name FROM students s JOIN classes c ON c.id=s.class_id ORDER BY c.name,s.code",
        &["id","class_id","class_name","code","name"]))
}
async fn create_student(State(db): State<Db>, Json(b): Json<StudentIn>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute(
        "INSERT INTO students(class_id,code,name) VALUES(?1,?2,?3)",
        params![b.class_id, b.code, b.name],
    )
    .map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"id": c.last_insert_rowid()})))
}
async fn delete_student(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute("DELETE FROM students WHERE id=?1", params![id])
        .map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"deleted": id})))
}
async fn list_questions(State(db): State<Db>, Query(s): Query<Search>) -> Json<Value> {
    let all = rows(
        &db,
        "SELECT id,subject,chapter,part,level,content,options,answer FROM questions ORDER BY id",
        &[
            "id", "subject", "chapter", "part", "level", "content", "options", "answer",
        ],
    );
    let q = s.q.unwrap_or_default().to_lowercase();
    if q.is_empty() {
        return Json(all);
    }
    let filtered: Vec<Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v.to_string().to_lowercase().contains(&q))
        .cloned()
        .collect();
    Json(json!(filtered))
}
async fn create_question(State(db): State<Db>, Json(b): Json<QuestionIn>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute("INSERT INTO questions(subject,chapter,part,level,content,options,answer) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![b.subject, b.chapter, b.part, b.level, b.content, b.options, b.answer]).map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"id": c.last_insert_rowid()})))
}
async fn delete_question(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult {
    let c = db.lock().unwrap();
    c.execute("DELETE FROM questions WHERE id=?1", params![id])
        .map_err(|e| err(&e.to_string()))?;
    Ok(Json(json!({"deleted": id})))
}
async fn list_exams(State(db): State<Db>) -> Json<Value> {
    Json(rows(
        &db,
        "SELECT id,title,code,question_ids FROM exams ORDER BY id DESC",
        &["id", "title", "code", "question_ids"],
    ))
}
async fn create_exam(State(db): State<Db>, Json(b): Json<ExamIn>) -> ApiResult {
    let c = db.lock().unwrap();
    let ids = serde_json::to_string(&b.question_ids).unwrap();
    c.execute(
        "INSERT INTO exams(title,code,question_ids) VALUES(?1,?2,?3)",
        params![b.title, b.code, ids],
    )
    .map_err(|e| err(&e.to_string()))?;
    Ok(Json(
        json!({"id": c.last_insert_rowid(), "kgkey1_hint": "Xuất KGKEY1 tại /api/exams/{id}/kgkey"}),
    ))
}
async fn grade(
    State(db): State<Db>,
    user: Option<Extension<auth::CurrentUser>>,
    Json(b): Json<GradeIn>,
) -> ApiResult {
    let r = scoring::grade_40_8_6(&scoring::GradeInput {
        part1_correct: b.part1_correct,
        part2_correct_ideas: b.part2_correct_ideas.clone(),
        part3_correct: b.part3_correct,
    });
    let c = db.lock().unwrap();
    if let Some(Extension(u)) = &user {
        if auth::auth_required() && !auth::can_access_student(&c, u, b.student_id) {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({"error": "Không có quyền với học sinh này"})),
            ));
        }
    }
    c.execute("INSERT INTO results(student_id,exam_id,part1,part2,part3,total,wrong_questions) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![b.student_id, b.exam_id, r.part1, r.part2, r.part3, r.total, b.wrong_questions]).map_err(|e| err(&e.to_string()))?;
    let id = c.last_insert_rowid();
    auth::audit(
        &c,
        user.as_ref().map(|Extension(u)| u),
        "grade.create",
        "results",
        Some(id),
        &format!(
            "student_id={} exam_id={} total={:.2}",
            b.student_id, b.exam_id, r.total
        ),
    );
    Ok(Json(json!({"id": id, "score": r})))
}
async fn report(State(db): State<Db>) -> Json<Value> {
    let results = rows(&db,
        "SELECT r.id,s.code,s.name,c.name,e.title,r.part1,r.part2,r.part3,r.total,r.wrong_questions \
         FROM results r JOIN students s ON s.id=r.student_id JOIN classes c ON c.id=s.class_id \
         JOIN exams e ON e.id=r.exam_id ORDER BY r.total DESC",
        &["id","code","student","class_name","exam","part1","part2","part3","total","wrong_questions"]);
    let mut bands = [0i64; 5]; // <5, 5-6.5, 6.5-8, 8-9, 9-10
    let mut wrong_counts: std::collections::HashMap<String, i64> = Default::default();
    if let Some(arr) = results.as_array() {
        for r in arr {
            let t = r["total"].as_f64().unwrap_or(0.0);
            let i = if t < 5.0 {
                0
            } else if t < 6.5 {
                1
            } else if t < 8.0 {
                2
            } else if t < 9.0 {
                3
            } else {
                4
            };
            bands[i] += 1;
            for w in r["wrong_questions"].as_str().unwrap_or("").split(',') {
                let w = w.trim();
                if !w.is_empty() {
                    *wrong_counts.entry(w.to_string()).or_default() += 1;
                }
            }
        }
    }
    let mut wrong: Vec<_> = wrong_counts.into_iter().collect();
    wrong.sort_by_key(|a| std::cmp::Reverse(a.1));
    Json(
        json!({"results": results, "bands": {"duoi_5":bands[0],"5_6_5":bands[1],"6_5_8":bands[2],"8_9":bands[3],"9_10":bands[4]},
        "most_wrong": wrong.iter().take(10).map(|(q,n)| json!({"question":q,"count":n})).collect::<Vec<_>>()}),
    )
}
async fn parent_message(Query(s): Query<Search>) -> Json<Value> {
    let name = s.q.unwrap_or_else(|| "học sinh".into());
    Json(json!({
        "template": format!("Kính gửi phụ huynh em {name},\nThầy gửi kết quả kiểm tra và nhận xét học tập tuần này. Em cần ôn lại các câu sai nhiều, thầy đã giao bài phụ đạo. Phụ huynh nhắc em hoàn thành trước buổi học tới. Trân trọng, thầy Vũ Minh Đức."),
        "note": "Chỉ soạn mẫu để thầy tự gửi qua Zalo/mail, app không tự gửi."
    }))
}
async fn export_all(State(db): State<Db>) -> Json<Value> {
    Json(json!({
        "classes": rows(&db, "SELECT id,name,note FROM classes", &["id","name","note"]),
        "students": rows(&db, "SELECT id,class_id,code,name FROM students", &["id","class_id","code","name"]),
        "questions": rows(&db, "SELECT id,subject,chapter,part,level,content,options,answer FROM questions", &["id","subject","chapter","part","level","content","options","answer"]),
        "exams": rows(&db, "SELECT id,title,code,question_ids FROM exams", &["id","title","code","question_ids"]),
        "results": rows(&db, "SELECT id,student_id,exam_id,part1,part2,part3,total,wrong_questions FROM results", &["id","student_id","exam_id","part1","part2","part3","total","wrong_questions"]),
    }))
}
async fn kgkey(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult {
    let c = db.lock().unwrap();
    let (code, qids): (String, String) = c
        .query_row(
            "SELECT code,question_ids FROM exams WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| err("Không thấy đề"))?;
    let ids: Vec<i64> = serde_json::from_str(&qids).unwrap_or_default();
    let mut answers = Vec::new();
    for qid in ids {
        let a: String = c
            .query_row(
                "SELECT answer FROM questions WHERE id=?1",
                params![qid],
                |r| r.get(0),
            )
            .unwrap_or_default();
        answers.push(a);
    }
    // KGKEY1: [[code, part1, part2, part3]] - MVP gom đáp án Phần I; xem docs/dong-bo.md
    Ok(Json(
        json!({"kgkey1": format!("KGKEY1:{}", json!([[code, answers.join(""), "", ""]]))}),
    ))
}
fn resource_cols(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "gradebook" => Some(&[
            "id",
            "student_id",
            "subject",
            "column_name",
            "score",
            "note",
        ]),
        "timetable" => Some(&[
            "id",
            "weekday",
            "period",
            "class_name",
            "subject",
            "room",
            "note",
        ]),
        "lesson-log" => Some(&[
            "id",
            "date",
            "period",
            "class_name",
            "subject",
            "lesson",
            "present",
            "absent",
            "comment",
        ]),
        "attendance" => Some(&["id", "student_id", "date", "period", "status", "note"]),
        "violations" => Some(&[
            "id",
            "student_id",
            "date",
            "period",
            "kind",
            "level",
            "handler",
            "resolution",
        ]),
        "comments" => Some(&[
            "id",
            "student_id",
            "subject",
            "period_label",
            "strength",
            "weakness",
            "plan",
            "teacher_final",
        ]),
        "appeals" => Some(&[
            "id",
            "student_id",
            "exam_id",
            "content",
            "status",
            "created_at",
        ]),
        "plans" => Some(&[
            "id",
            "title",
            "kind",
            "start_date",
            "due_date",
            "class_name",
            "status",
            "note",
        ]),
        "announcements" => Some(&[
            "id", "title", "audience", "content", "send_at", "status", "approved",
        ]),
        "student-documents" => Some(&[
            "id",
            "student_id",
            "kind",
            "file_name",
            "mime",
            "size_bytes",
            "status",
            "note",
        ]),
        "funds" => Some(&[
            "id",
            "name",
            "purpose",
            "amount",
            "due_date",
            "public_level",
        ]),
        "fund-payments" => Some(&[
            "id",
            "fund_id",
            "student_id",
            "amount",
            "paid_date",
            "method",
            "note",
        ]),
        "fund-expenses" => Some(&[
            "id",
            "fund_id",
            "title",
            "amount",
            "spent_date",
            "receipt_note",
        ]),
        "bank-accounts" => Some(&[
            "id",
            "bank_name",
            "account_holder",
            "account_masked",
            "qr_note",
        ]),
        "bank-transactions" => Some(&[
            "id",
            "account_id",
            "txn_date",
            "amount",
            "content",
            "matched_student_id",
            "status",
        ]),
        "tuition-fees" => Some(&[
            "id",
            "student_id",
            "period_label",
            "amount_due",
            "discount",
            "amount_paid",
            "due_date",
            "paid_date",
            "method",
            "receipt_no",
            "status",
            "note",
        ]),
        "guardians" => Some(&[
            "id",
            "student_id",
            "name",
            "relation",
            "phone",
            "zalo",
            "email",
            "is_primary",
            "note",
        ]),
        _ => None,
    }
}
async fn list_resource(State(db): State<Db>, Path(name): Path<String>) -> ApiResult {
    let cols = resource_cols(&name).ok_or_else(|| err("resource không hợp lệ"))?;
    let table = name.replace('-', "_");
    Ok(Json(rows(
        &db,
        &format!(
            "SELECT {} FROM {} ORDER BY id DESC LIMIT 200",
            cols.join(","),
            table
        ),
        cols,
    )))
}
async fn create_resource(
    State(db): State<Db>,
    user: Option<Extension<auth::CurrentUser>>,
    Path(name): Path<String>,
    Json(b): Json<Value>,
) -> ApiResult {
    let cols = resource_cols(&name).ok_or_else(|| err("resource không hợp lệ"))?;
    let table = name.replace('-', "_");
    let fields: Vec<&str> = cols
        .iter()
        .skip(1)
        .cloned()
        .filter(|c| b.get(c).is_some())
        .collect();
    if fields.is_empty() {
        return Err(err("thiếu dữ liệu"));
    }
    let placeholders: Vec<String> = (1..=fields.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO {}({}) VALUES({})",
        table,
        fields.join(","),
        placeholders.join(",")
    );
    let c = db.lock().unwrap();
    let values: Vec<rusqlite::types::Value> = fields
        .iter()
        .map(|f| match &b[*f] {
            Value::Number(n) => n
                .as_i64()
                .map(rusqlite::types::Value::Integer)
                .unwrap_or_else(|| rusqlite::types::Value::Real(n.as_f64().unwrap_or(0.0))),
            Value::Bool(v) => rusqlite::types::Value::Integer(if *v { 1 } else { 0 }),
            Value::String(s) => rusqlite::types::Value::Text(s.clone()),
            _ => rusqlite::types::Value::Null,
        })
        .collect();
    // RBAC theo bản ghi: tài nguyên gắn student_id phải thuộc lớp được giao.
    if auth::auth_required() {
        if let (Some(Extension(u)), Some(student_id)) =
            (&user, b.get("student_id").and_then(|v| v.as_i64()))
        {
            if !auth::can_access_student(&c, u, student_id) {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(json!({"error": "Không có quyền với học sinh này"})),
                ));
            }
        }
    }
    c.execute(&sql, rusqlite::params_from_iter(values.iter()))
        .map_err(|e| err(&e.to_string()))?;
    let id = c.last_insert_rowid();
    if matches!(
        name.as_str(),
        "gradebook" | "tuition-fees" | "fund-payments" | "fund-expenses" | "bank-transactions"
    ) {
        auth::audit(
            &c,
            user.as_ref().map(|Extension(u)| u),
            &format!("{name}.create"),
            &table,
            Some(id),
            &b.to_string(),
        );
    }
    Ok(Json(json!({"id": id})))
}
async fn index() -> impl IntoResponse {
    match tokio::fs::read_to_string("frontend/dist/index.html").await {
        Ok(html) => Html(html),
        Err(_) => Html(
            "<h1>KIM Teacher</h1><p>Chưa build giao diện Rust WebAssembly. Chạy ./run.sh để build bằng Trunk.</p>"
                .to_string(),
        ),
    }
}
async fn integrations_status() -> Json<Value> {
    let has = |k: &str| {
        std::env::var(k)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    };
    Json(json!({
        "google_oauth": {"configured": has("GOOGLE_CLIENT_ID") && has("GOOGLE_CLIENT_SECRET"), "status": "khung_cho_oauth", "scope": "openid email profile drive.file"},
        "google_drive_backup": {"configured": has("GOOGLE_DRIVE_FOLDER_ID") && has("BACKUP_ENCRYPTION_KEY"), "status": "khung_cho_oauth_va_khoa_ma_hoa", "mode": "thu_cong_va_theo_lich", "encryption": "ma_hoa_truoc_khi_tai_len"},
        "notion_preview": {"configured": has("NOTION_API_KEY") && has("NOTION_DATABASE_ID"), "status": "preview_tong_hop_an_danh_chay_that", "sync": "cho_api_key_va_dong_y"},
        "ai_assistant": {"configured": has("AI_API_KEY"), "status": "nhap_local_chay_that_ai_ngoai_cho_api_key", "rule": "giao_vien_duyet_truoc_khi_dung"},
        "privacy": "Khong gui du lieu hoc sinh that cho AI/Notion khi chua co dong y va cau hinh. Secret chi qua bien moi truong/secure flow, khong ghi vao repo."
    }))
}
async fn notion_preview(State(db): State<Db>) -> Json<Value> {
    let c = db.lock().unwrap();
    let count = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    Json(json!({
        "title": "KIM Teacher - Theo doi lop hoc (preview an danh)",
        "classes": count("SELECT COUNT(*) FROM classes"),
        "students": count("SELECT COUNT(*) FROM students"),
        "results": count("SELECT COUNT(*) FROM results"),
        "avg_score": c.query_row("SELECT COALESCE(AVG(total),0) FROM results", [], |r| r.get::<_,f64>(0)).unwrap_or(0.0),
        "note": "Preview tong hop, khong co ten/so dien thoai/CCCD hoc sinh. Dong bo Notion that can NOTION_API_KEY, NOTION_DATABASE_ID va dong y cua thay."
    }))
}
async fn ai_draft(State(db): State<Db>) -> Json<Value> {
    let c = db.lock().unwrap();
    let avg: f64 = c
        .query_row("SELECT COALESCE(AVG(total),0) FROM results", [], |r| {
            r.get(0)
        })
        .unwrap_or(0.0);
    let weak: i64 = c
        .query_row("SELECT COUNT(*) FROM results WHERE total < 5", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    Json(json!({
        "draft": format!("Nhan xet nhap: Diem trung binh hien tai {:.2}. Co {} bai duoi 5 can phu dao. Ke hoach: chua cac cau sai nhieu, giao bai tuong tu, kiem tra lai sau 1 tuan.", avg, weak),
        "source": "local_rule_based",
        "rule": "AI chi viet nhap, giao vien sua va duyet truoc khi gui phu huynh. Khong gui du lieu hoc sinh that ra ngoai khi chua cau hinh va dong y."
    }))
}
async fn sitemap() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/xml")],
        tokio::fs::read_to_string("frontend/dist/sitemap.xml")
            .await
            .unwrap_or_default(),
    )
}
async fn robots() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "text/plain")],
        tokio::fs::read_to_string("frontend/dist/robots.txt")
            .await
            .unwrap_or_default(),
    )
}

// ---------- Xác thực: Google OIDC + Argon2id khẩn cấp ----------

#[derive(Deserialize)]
struct LoginIn {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct GoogleCallback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn set_session_cookies(resp: &mut Response, token: &str, csrf: &str) {
    let headers = resp.headers_mut();
    if let Ok(v) = auth::session_cookie(token).parse() {
        headers.append(header::SET_COOKIE, v);
    }
    if let Ok(v) = auth::csrf_cookie(csrf).parse() {
        headers.append(header::SET_COOKIE, v);
    }
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn me(user: Option<Extension<auth::CurrentUser>>) -> ApiResult {
    match user {
        Some(Extension(u)) => Ok(Json(json!({
            "id": u.id, "email": u.email, "role": u.role,
            "student_id": u.student_id, "auth_required": auth::auth_required()
        }))),
        None => Ok(Json(json!({
            "email": Value::Null, "role": "unauthenticated",
            "auth_required": auth::auth_required()
        }))),
    }
}

/// Đăng nhập khẩn cấp bằng mật khẩu Argon2id (tài khoản thầy/học sinh/
/// phụ huynh không có Google). Có khóa tạm sau nhiều lần sai.
async fn login(
    State(db): State<Db>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(b): Json<LoginIn>,
) -> Response {
    let email = b.email.trim().to_ascii_lowercase();
    let key = format!("{email}|{}", addr.ip());
    let c = db.lock().unwrap();
    if let Some(until) = auth::login_locked_until(&c, &key) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error": "Đăng nhập sai nhiều lần, thử lại sau", "locked_until": until})),
        )
            .into_response();
    }
    let row: Option<(i64, Option<String>)> = c
        .query_row(
            "SELECT id,password_hash FROM users WHERE email=?1 AND is_active=1",
            params![email],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let ok = row
        .as_ref()
        .and_then(|(_, hash)| hash.as_deref())
        .map(|hash| auth::verify_password(&b.password, hash))
        .unwrap_or(false);
    if !ok {
        auth::record_login_failure(&c, &key);
        auth::audit(&c, None, "auth.login_failed", "users", None, &email);
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Email hoặc mật khẩu không đúng"})),
        )
            .into_response();
    }
    let user_id = row.unwrap().0;
    auth::clear_login_failures(&c, &key);
    match auth::create_session(&c, user_id) {
        Ok((token, csrf)) => {
            auth::audit(&c, None, "auth.login", "users", Some(user_id), &email);
            let mut resp = Json(json!({"ok": true, "email": email})).into_response();
            set_session_cookies(&mut resp, &token, &csrf);
            resp
        }
        Err(e) => err(&e.to_string()).into_response(),
    }
}

async fn logout(State(db): State<Db>, headers: HeaderMap) -> Response {
    if let Some(token) = auth::cookie_value(
        headers.get(header::COOKIE).and_then(|v| v.to_str().ok()),
        auth::SESSION_COOKIE,
    ) {
        let c = db.lock().unwrap();
        auth::delete_session(&c, &token);
    }
    let mut resp = Json(json!({"ok": true})).into_response();
    for cookie in auth::clear_cookies() {
        if let Ok(v) = cookie.parse() {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

/// Bắt đầu Google OIDC (Authorization Code). state/nonce lưu dạng băm,
/// hết hạn 10 phút; chỉ email trong allowlist mới qua được callback.
async fn google_start(State(db): State<Db>) -> Response {
    let (Ok(client_id), Ok(redirect_uri)) = (
        std::env::var("GOOGLE_CLIENT_ID"),
        std::env::var("GOOGLE_REDIRECT_URI"),
    ) else {
        return err("Chưa cấu hình GOOGLE_CLIENT_ID/GOOGLE_REDIRECT_URI").into_response();
    };
    let state = auth::random_token();
    let nonce = auth::random_token();
    {
        let c = db.lock().unwrap();
        let _ = c.execute(
            "DELETE FROM oauth_states WHERE expires_at<=?1",
            params![auth::now()],
        );
        if let Err(e) = c.execute(
            "INSERT INTO oauth_states(state_hash,nonce,expires_at) VALUES(?1,?2,?3)",
            params![auth::hash_token(&state), nonce, auth::now() + 600],
        ) {
            return err(&e.to_string()).into_response();
        }
    }
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&nonce={}&prompt=select_account",
        percent_encode(&client_id),
        percent_encode(&redirect_uri),
        percent_encode("openid email profile"),
        percent_encode(&state),
        percent_encode(&nonce),
    );
    Redirect::to(&url).into_response()
}

async fn google_callback(State(db): State<Db>, Query(q): Query<GoogleCallback>) -> Response {
    if q.error.is_some() {
        return err("Google từ chối đăng nhập").into_response();
    }
    let (Some(code), Some(state)) = (q.code, q.state) else {
        return err("Thiếu code/state từ Google").into_response();
    };
    let nonce: Option<String> = {
        let c = db.lock().unwrap();
        let found = c
            .query_row(
                "SELECT nonce FROM oauth_states WHERE state_hash=?1 AND expires_at>?2",
                params![auth::hash_token(&state), auth::now()],
                |r| r.get(0),
            )
            .ok();
        let _ = c.execute(
            "DELETE FROM oauth_states WHERE state_hash=?1",
            params![auth::hash_token(&state)],
        );
        found
    };
    let Some(nonce) = nonce else {
        return err("state không hợp lệ hoặc đã hết hạn").into_response();
    };
    let (Ok(client_id), Ok(client_secret), Ok(redirect_uri)) = (
        std::env::var("GOOGLE_CLIENT_ID"),
        std::env::var("GOOGLE_CLIENT_SECRET"),
        std::env::var("GOOGLE_REDIRECT_URI"),
    ) else {
        return err("Chưa cấu hình Google OAuth ở backend").into_response();
    };
    let client = reqwest::Client::new();
    let token_resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code.as_str()),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await;
    let token_json: Value = match token_resp {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => return err("Không đổi được code với Google").into_response(),
    };
    let Some(id_token) = token_json["id_token"].as_str() else {
        return err("Google không trả id_token").into_response();
    };
    // Kiểm chứng chữ ký/hạn qua endpoint tokeninfo của Google, rồi tự kiểm
    // aud/iss/nonce/email_verified/allowlist ở server.
    let info: Value = match client
        .get("https://oauth2.googleapis.com/tokeninfo")
        .query(&[("id_token", id_token)])
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => return err("Không kiểm chứng được id_token").into_response(),
    };
    let email = info["email"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let valid = info["aud"].as_str() == Some(client_id.as_str())
        && matches!(
            info["iss"].as_str(),
            Some("https://accounts.google.com") | Some("accounts.google.com")
        )
        && info["nonce"].as_str() == Some(nonce.as_str())
        && info["email_verified"].as_str() == Some("true")
        && info["exp"]
            .as_str()
            .and_then(|e| e.parse::<i64>().ok())
            .map(|exp| exp > auth::now())
            .unwrap_or(false)
        && !email.is_empty();
    if !valid {
        return err("id_token không hợp lệ").into_response();
    }
    if !auth::google_email_allowed(&email) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "Email chưa được cấp quyền vào KIM Teacher"})),
        )
            .into_response();
    }
    let sub = info["sub"].as_str().unwrap_or_default().to_string();
    let name = info["name"].as_str().unwrap_or_default().to_string();
    let role = if auth::is_admin_email(&email) {
        "admin"
    } else {
        "teacher"
    };
    let c = db.lock().unwrap();
    if let Err(e) = c.execute(
        "INSERT INTO users(email,google_sub,display_name,role,is_active) VALUES(?1,?2,?3,?4,1)
         ON CONFLICT(email) DO UPDATE SET google_sub=excluded.google_sub,
           display_name=excluded.display_name, is_active=1",
        params![email, sub, name, role],
    ) {
        return err(&e.to_string()).into_response();
    }
    let user_id: i64 =
        match c.query_row("SELECT id FROM users WHERE email=?1", params![email], |r| {
            r.get(0)
        }) {
            Ok(id) => id,
            Err(e) => return err(&e.to_string()).into_response(),
        };
    match auth::create_session(&c, user_id) {
        Ok((token, csrf)) => {
            auth::audit(
                &c,
                None,
                "auth.google_login",
                "users",
                Some(user_id),
                &email,
            );
            let mut resp = Redirect::to("/").into_response();
            set_session_cookies(&mut resp, &token, &csrf);
            resp
        }
        Err(e) => err(&e.to_string()).into_response(),
    }
}

/// Middleware bảo vệ /api/* khi AUTH_REQUIRED bật: phiên đăng nhập, RBAC theo
/// vai trò, CSRF double-submit cho mọi thao tác ghi. Demo dữ liệu giả tắt
/// AUTH_REQUIRED thì vẫn nhận diện phiên nếu có để ghi nhật kí.
async fn auth_middleware(State(db): State<Db>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    if !path.starts_with("/api/") {
        return next.run(req).await;
    }
    let cookie_header = req
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let session =
        auth::cookie_value(cookie_header.as_deref(), auth::SESSION_COOKIE).and_then(|token| {
            let c = db.lock().unwrap();
            auth::lookup_session(&c, &token)
        });
    if auth::auth_required() {
        let Some((user, csrf_hash)) = session else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": "Cần đăng nhập", "login": "/auth/google/start"})),
            )
                .into_response();
        };
        if !auth::role_can_access_path(&user.role, &path) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"error": "Vai trò không có quyền vào mục này"})),
            )
                .into_response();
        }
        if !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
            let header_token = req
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            let cookie_token =
                auth::cookie_value(cookie_header.as_deref(), auth::CSRF_COOKIE).unwrap_or_default();
            if header_token.is_empty()
                || header_token != cookie_token
                || auth::hash_token(header_token) != csrf_hash
            {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({"error": "CSRF token không hợp lệ"})),
                )
                    .into_response();
            }
        }
        req.extensions_mut().insert(user);
    } else if let Some((user, _)) = session {
        req.extensions_mut().insert(user);
    }
    next.run(req).await
}

async fn health() -> Json<Value> {
    Json(json!({"status":"ok","app":"kim-teacher","version":env!("CARGO_PKG_VERSION")}))
}
async fn healthz(State(db): State<Db>) -> Response {
    let ok = {
        let c = db.lock().unwrap();
        c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0)).is_ok()
    };
    if ok {
        Json(json!({"status":"ok","db":"ok","auth_required":auth::auth_required()})).into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status":"db_error"})),
        )
            .into_response()
    }
}

/// Lệnh vận hành: `backup <file.ktb>`, `restore <file.ktb> [db]`,
/// `hash-password` (đọc NEW_PASSWORD, in băm Argon2id để đặt ADMIN_PASSWORD_HASH).
fn run_cli(args: &[String], db_path: &str) -> Option<i32> {
    match args.get(1).map(|a| a.as_str()) {
        Some("backup") => {
            let Some(out) = args.get(2) else {
                eprintln!("Dùng: kim-teacher backup <file.ktb>");
                return Some(2);
            };
            let result = backup::key_from_env().and_then(|key| {
                backup::backup_database(
                    std::path::Path::new(db_path),
                    std::path::Path::new(out),
                    &key,
                )
            });
            match result {
                Ok(()) => {
                    println!("Đã sao lưu mã hoá: {out}");
                    Some(0)
                }
                Err(e) => {
                    eprintln!("Sao lưu thất bại: {e}");
                    Some(1)
                }
            }
        }
        Some("restore") => {
            let Some(input) = args.get(2) else {
                eprintln!("Dùng: kim-teacher restore <file.ktb> [db-dich]");
                return Some(2);
            };
            let target = args.get(3).map(|a| a.as_str()).unwrap_or(db_path);
            let result = backup::key_from_env().and_then(|key| {
                backup::restore_database(
                    std::path::Path::new(input),
                    std::path::Path::new(target),
                    &key,
                )
            });
            match result {
                Ok(()) => {
                    println!("Đã khôi phục và kiểm tra toàn vẹn: {target}");
                    Some(0)
                }
                Err(e) => {
                    eprintln!("Khôi phục thất bại, DB cũ giữ nguyên: {e}");
                    Some(1)
                }
            }
        }
        Some("hash-password") => match std::env::var("NEW_PASSWORD") {
            Ok(pw) if pw.len() >= 12 => match auth::hash_password(&pw) {
                Ok(hash) => {
                    println!("{hash}");
                    Some(0)
                }
                Err(e) => {
                    eprintln!("{e}");
                    Some(1)
                }
            },
            _ => {
                eprintln!("Đặt NEW_PASSWORD tối thiểu 12 ký tự rồi chạy lại");
                Some(2)
            }
        },
        _ => None,
    }
}

#[tokio::main]
async fn main() {
    let path = std::env::var("DATABASE_URL").unwrap_or_else(|_| "data/kim-teacher.db".into());
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = run_cli(&args, &path) {
        std::process::exit(code);
    }
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = db::open(&path).expect("mở SQLite");
    let state: Db = Arc::new(Mutex::new(conn));
    let app = Router::new()
        .route("/", get(index))
        .nest_service("/assets", ServeDir::new("frontend/dist"))
        .route("/health", get(health))
        .route("/healthz", get(healthz))
        .route("/api/me", get(me))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/google/start", get(google_start))
        .route("/auth/google/callback", get(google_callback))
        .route("/sitemap.xml", get(sitemap))
        .route("/robots.txt", get(robots))
        .route("/api/dashboard", get(dashboard))
        .route("/api/classes", get(list_classes).post(create_class))
        .route("/api/classes/{id}", delete(delete_class))
        .route("/api/students", get(list_students).post(create_student))
        .route("/api/students/{id}", delete(delete_student))
        .route("/api/questions", get(list_questions).post(create_question))
        .route("/api/questions/{id}", delete(delete_question))
        .route("/api/exams", get(list_exams).post(create_exam))
        .route("/api/exams/{id}/kgkey", get(kgkey))
        .route("/api/grade", post(grade))
        .route("/api/report", get(report))
        .route("/api/parent-message", get(parent_message))
        .route("/api/export", get(export_all))
        .route("/api/integrations", get(integrations_status))
        .route("/api/integrations/notion-preview", get(notion_preview))
        .route("/api/integrations/ai-draft", post(ai_draft))
        .route("/api/{resource}", get(list_resource).post(create_resource))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(CorsLayer::permissive())
        .with_state(state);
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    // Local-first: mặc định chỉ nghe 127.0.0.1 (máy thầy/máy trường +
    // Cloudflare Tunnel). Host online đặt HOST=0.0.0.0 trong cấu hình.
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .unwrap();
    println!("KIM Teacher chạy tại http://localhost:{port}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .unwrap();
}
