//! KIM Teacher API trên Cloudflare Workers (Rust/WASM) + D1.
//!
//! Đăng nhập: Cloudflare Access (Zero Trust, Google) đứng trước Worker,
//! email đã xác thực qua header `Cf-Access-Authenticated-User-Email`.
//! Argon2id không chạy nổi trong 10 ms CPU của Workers Free nên không
//! băm mật khẩu ở đây; RBAC tra vai trò trong bảng `users` của D1.
//! Bản Axum/SQLite local giữ làm dự phòng và công cụ sao lưu/khôi phục.

mod appeals;
mod billing;
mod class_session;

use serde::Deserialize;
use serde_json::{json, Value};
use wasm_bindgen::JsValue;
use worker::*;

fn json_response(value: Value, status: u16) -> Result<Response> {
    Ok(Response::from_json(&value)?.with_status(status))
}

fn auth_required(env: &Env) -> bool {
    env.var("AUTH_REQUIRED")
        .map(|v| v.to_string() == "1")
        .unwrap_or(true)
}

/// Email từ Cloudflare Access. Khi chạy `wrangler dev` local có thể đặt
/// ALLOW_DEV_AUTH=1 và gửi header x-dev-email; production không đặt biến này.
/// Kiem tra claim cua Cf-Access-Jwt-Assertion (Gemini review): Access edge
/// da xac minh chu ky RS256 truoc khi vao Worker; o day doi chieu email
/// trong JWT voi header va han exp, tranh header gia khi route bi cau hinh sai.
fn access_jwt_ok(req: &Request, email: &str) -> bool {
    let Ok(Some(jwt)) = req.headers().get("Cf-Access-Jwt-Assertion") else {
        return true; // Access co the chi gui header email tuy cau hinh
    };
    let Some(payload) = jwt.split('.').nth(1) else {
        return false;
    };
    let mut b64 = payload.replace('-', "+").replace('_', "/");
    while b64.len() % 4 != 0 {
        b64.push('=');
    }
    let Ok(bytes) = base64_decode(&b64) else {
        return false;
    };
    let Ok(claims) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let jwt_email = claims.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let exp = claims.get("exp").and_then(|v| v.as_i64()).unwrap_or(0);
    let now = (js_sys::Date::now() / 1000.0) as i64;
    jwt_email.eq_ignore_ascii_case(email) && exp > now
}

fn base64_decode(s: &str) -> std::result::Result<Vec<u8>, ()> {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        if c == b'=' {
            break;
        }
        let v = T.iter().position(|&x| x == c).ok_or(())? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn caller_email(req: &Request, env: &Env) -> Option<String> {
    if let Ok(Some(email)) = req.headers().get("Cf-Access-Authenticated-User-Email") {
        if !email.is_empty() && access_jwt_ok(req, &email) {
            return Some(email.to_ascii_lowercase());
        }
        if !email.is_empty() {
            return None;
        }
    }
    let dev = env
        .var("ALLOW_DEV_AUTH")
        .map(|v| v.to_string() == "1")
        .unwrap_or(false);
    if dev {
        if let Ok(Some(email)) = req.headers().get("x-dev-email") {
            return Some(email.to_ascii_lowercase());
        }
    }
    None
}

#[derive(Deserialize)]
struct UserRow {
    id: i64,
    role: String,
    student_id: Option<i64>,
}

async fn caller(req: &Request, env: &Env) -> Result<Option<(String, UserRow)>> {
    let Some(email) = caller_email(req, env) else {
        return Ok(None);
    };
    let db = env.d1("DB")?;
    let row = db
        .prepare("SELECT id, role, student_id FROM users WHERE email = ?1 AND is_active = 1")
        .bind(&[JsValue::from_str(&email)])?
        .first::<UserRow>(None)
        .await?;
    if let Some(user) = row {
        return Ok(Some((email, user)));
    }
    // Email quản trị cấu hình ở host được vào lần đầu với vai trò admin.
    let admin = env
        .var("ADMIN_EMAIL")
        .map(|v| v.to_string())
        .unwrap_or_default();
    if !admin.is_empty() && admin.eq_ignore_ascii_case(&email) {
        return Ok(Some((
            email,
            UserRow {
                id: 0,
                role: "admin".into(),
                student_id: None,
            },
        )));
    }
    Ok(None)
}

fn role_can(role: &str, path: &str) -> bool {
    match role {
        "admin" | "teacher" | "homeroom" => true,
        "treasurer" => {
            path == "/api/me"
                || path == "/api/dashboard"
                || path.starts_with("/api/tuition-fees")
                || path.starts_with("/api/funds")
                || path.starts_with("/api/fund-")
                || path.starts_with("/api/bank-")
                || path.starts_with("/api/billing/")
                || path.starts_with("/api/classes")
                || path.starts_with("/api/students")
        }
        "student" | "parent" => {
            path == "/api/me" || path == "/api/appeals" || path.starts_with("/api/appeals/")
        }
        _ => false,
    }
}

async fn audit(env: &Env, actor_id: i64, action: &str, entity: &str, detail: &str) {
    if let Ok(db) = env.d1("DB") {
        if let Ok(stmt) = db
            .prepare(
                "INSERT INTO audit_log(actor_user_id, action, entity, detail) VALUES (?1, ?2, ?3, ?4)",
            )
            .bind(&[
                JsValue::from_f64(actor_id as f64),
                JsValue::from_str(action),
                JsValue::from_str(entity),
                JsValue::from_str(detail),
            ])
        {
            let _ = stmt.run().await;
        }
    }
}

/// Whitelist cột cho tài nguyên generic, khớp bản Axum. Tên bảng/cột chỉ
/// lấy từ whitelist này, không bao giờ từ input người dùng.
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

fn js(v: &Value) -> JsValue {
    match v {
        Value::Number(n) => JsValue::from_f64(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => JsValue::from_f64(if *b { 1.0 } else { 0.0 }),
        Value::String(t) => JsValue::from_str(t),
        _ => JsValue::NULL,
    }
}

#[derive(Deserialize)]
struct IdRow {
    id: i64,
}

async fn insert_returning(db: &D1Database, sql: &str, binds: &[JsValue]) -> Result<i64> {
    let row = db.prepare(sql).bind(binds)?.first::<IdRow>(None).await?;
    Ok(row.map(|r| r.id).unwrap_or(0))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Chấm 40-8-6 khớp src/scoring.rs bản Axum: I thang 5, II thang 2, III thang 3.
fn grade_40_8_6(p1: u32, p2_ideas: &[u32], p3: u32) -> Value {
    let part1 = p1.min(40) as f64 * 5.0 / 40.0;
    let part2: f64 = p2_ideas
        .iter()
        .take(8)
        .map(|&n| {
            let f = match n {
                0 => 0.0,
                1 => 0.1,
                2 => 0.25,
                3 => 0.5,
                _ => 1.0,
            };
            f * 2.0 / 8.0
        })
        .sum();
    let part3 = p3.min(6) as f64 * 3.0 / 6.0;
    json!({"part1": round2(part1), "part2": round2(part2),
           "part3": round2(part3), "total": round2(part1 + part2 + part3)})
}

/// Access chi la cong dang nhap; quyen that kiem o Worker theo lop/quan he.
/// admin: tat ca. teacher/homeroom: hoc sinh thuoc lop trong user_classes.
/// treasurer: chi tai chinh (role_can da chan duong khac).
/// student/parent: chi ban ghi cua chinh minh/con minh (users.student_id).
async fn can_access_student(env: &Env, user: &UserRow, student_id: i64) -> Result<bool> {
    match user.role.as_str() {
        "admin" | "treasurer" => Ok(true),
        "student" | "parent" => Ok(user.student_id == Some(student_id)),
        "teacher" | "homeroom" => {
            let db = env.d1("DB")?;
            #[derive(Deserialize)]
            struct N {
                n: i64,
            }
            let row = db
                .prepare(
                    "SELECT COUNT(*) AS n FROM students s \
                     JOIN user_classes uc ON uc.class_id = s.class_id \
                     WHERE s.id = ?1 AND uc.user_id = ?2 AND s.deleted_at IS NULL",
                )
                .bind(&[
                    JsValue::from_f64(student_id as f64),
                    JsValue::from_f64(user.id as f64),
                ])?
                .first::<N>(None)
                .await?;
            Ok(row.map(|r| r.n).unwrap_or(0) > 0)
        }
        _ => Ok(false),
    }
}

#[event(fetch)]
async fn main(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let path = url.path().to_string();
    if path == "/healthz" {
        return json_response(
            json!({"status": "ok", "runtime": "cloudflare-workers"}),
            200,
        );
    }
    if !path.starts_with("/api/") {
        // Giao diện Yew WASM tĩnh cùng origin (Workers Static Assets/Pages).
        return env.assets("ASSETS")?.fetch_request(req).await;
    }

    let caller = caller(&req, &env).await?;
    if auth_required(&env) {
        let Some((_, user)) = &caller else {
            return json_response(json!({"error": "Cần đăng nhập qua Cloudflare Access"}), 401);
        };
        if !role_can(&user.role, &path) {
            return json_response(json!({"error": "Vai trò không có quyền"}), 403);
        }
    }
    let db = env.d1("DB")?;

    // Sổ cái học phí/quỹ/sao kê (module Dot, viết lại Rust ở billing.rs).
    if path.starts_with("/api/billing/") {
        let actor = caller.as_ref().map(|(email, user)| billing::Actor {
            email: email.clone(),
            user_id: user.id,
            role: user.role.clone(),
        });
        if let Some(resp) = billing::handle(&mut req, &env, actor).await {
            return resp;
        }
    }

    // Phúc khảo học sinh (module Gemini, viết lại Rust ở appeals.rs).
    // Chặn trước tài nguyên generic để RBAC/IDOR/audit/idempotency luôn áp dụng.
    if path == "/api/appeals" || path.starts_with("/api/appeals/") {
        let actor = caller.as_ref().map(|(email, user)| appeals::Actor {
            email: email.clone(),
            user_id: user.id,
            role: user.role.clone(),
            student_id: user.student_id,
        });
        if let Some(resp) = appeals::handle(&mut req, &env, actor).await {
            return resp;
        }
    }

    // Điểm danh theo tiết + Sổ đầu bài (module Dot, viết lại Rust ở
    // class_session.rs). Chặn trước tài nguyên generic.
    if path.starts_with("/api/class-session/") {
        let actor = caller.as_ref().map(|(email, user)| class_session::Actor {
            email: email.clone(),
            user_id: user.id,
            role: user.role.clone(),
        });
        if let Some(resp) = class_session::handle(&mut req, &env, actor).await {
            return resp;
        }
    }

    // Legacy điểm danh/sổ đầu bài generic không có phân quyền theo lớp và
    // sĩ số nhập tay: vô hiệu hoá để không dual-write với class-session.
    // Dữ liệu cũ (nếu có) chuyển bằng preview đối soát riêng, không tự động.
    if path == "/api/attendance" || path == "/api/lesson-log" {
        return json_response(
            json!({"error": {"code": "LEGACY_DISABLED",
                "message": "Dùng /api/class-session/v1/classes/{class_id}/sessions thay cho điểm danh/sổ đầu bài cũ."}}),
            410,
        );
    }

    // Đường dẫn động: xoá theo id, KGKEY1, tài nguyên generic.
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if req.method() == Method::Delete && seg.len() == 3 && seg[0] == "api" {
        let table = match seg[1] {
            "classes" => Some("classes"),
            "students" => Some("students"),
            "questions" => Some("questions"),
            _ => None,
        };
        if let (Some(table), Ok(id)) = (table, seg[2].parse::<i64>()) {
            db.prepare(format!(
                "UPDATE {table} SET deleted_at = CURRENT_TIMESTAMP WHERE id = ?1"
            ))
            .bind(&[JsValue::from_f64(id as f64)])?
            .run()
            .await?;
            if let Some((_, user)) = &caller {
                audit(
                    &env,
                    user.id,
                    &format!("{table}.delete"),
                    table,
                    &id.to_string(),
                )
                .await;
            }
            return json_response(json!({"deleted": id}), 200);
        }
    }
    if req.method() == Method::Get && seg.len() == 4 && seg[1] == "exams" && seg[3] == "kgkey" {
        if let Ok(id) = seg[2].parse::<i64>() {
            #[derive(Deserialize)]
            struct ExamRow {
                code: Option<String>,
                question_ids: Option<String>,
            }
            let exam = db
                .prepare("SELECT code, question_ids FROM exams WHERE id = ?1")
                .bind(&[JsValue::from_f64(id as f64)])?
                .first::<ExamRow>(None)
                .await?;
            let Some(exam) = exam else {
                return json_response(json!({"error": "Không thấy đề"}), 400);
            };
            let ids: Vec<i64> = serde_json::from_str(exam.question_ids.as_deref().unwrap_or("[]"))
                .unwrap_or_default();
            let mut answers = String::new();
            for qid in ids {
                #[derive(Deserialize)]
                struct A {
                    answer: Option<String>,
                }
                let a = db
                    .prepare("SELECT answer FROM questions WHERE id = ?1")
                    .bind(&[JsValue::from_f64(qid as f64)])?
                    .first::<A>(None)
                    .await?;
                answers.push_str(a.and_then(|r| r.answer).as_deref().unwrap_or(""));
            }
            let code = exam.code.unwrap_or_default();
            return json_response(
                json!({"kgkey1": format!("KGKEY1:{}", json!([[code, answers, "", ""]]))}),
                200,
            );
        }
    }
    if seg.len() == 2 && seg[0] == "api" {
        if let Some(cols) = resource_cols(seg[1]) {
            let table = seg[1].replace('-', "_");
            match req.method() {
                Method::Get => {
                    let rows = db
                        .prepare(format!(
                            "SELECT {} FROM {table} ORDER BY id DESC LIMIT 200",
                            cols.join(",")
                        ))
                        .all()
                        .await?
                        .results::<Value>()?;
                    return json_response(json!(rows), 200);
                }
                Method::Post => {
                    let body: Value = req.json().await?;
                    if auth_required(&env) {
                        if let (Some((_, user)), Some(sid)) =
                            (&caller, body.get("student_id").and_then(|v| v.as_i64()))
                        {
                            if !can_access_student(&env, user, sid).await? {
                                return json_response(
                                    json!({"error": "Không có quyền với học sinh này"}),
                                    403,
                                );
                            }
                        }
                    }
                    let fields: Vec<&str> = cols
                        .iter()
                        .skip(1)
                        .cloned()
                        .filter(|c| body.get(c).is_some())
                        .collect();
                    if fields.is_empty() {
                        return json_response(json!({"error": "thiếu dữ liệu"}), 400);
                    }
                    let placeholders: Vec<String> =
                        (1..=fields.len()).map(|i| format!("?{i}")).collect();
                    let binds: Vec<JsValue> = fields.iter().map(|f| js(&body[*f])).collect();
                    let id = insert_returning(
                        &db,
                        &format!(
                            "INSERT INTO {table}({}) VALUES({}) RETURNING id",
                            fields.join(","),
                            placeholders.join(",")
                        ),
                        &binds,
                    )
                    .await?;
                    if matches!(
                        seg[1],
                        "gradebook"
                            | "tuition-fees"
                            | "fund-payments"
                            | "fund-expenses"
                            | "bank-transactions"
                    ) {
                        if let Some((_, user)) = &caller {
                            audit(
                                &env,
                                user.id,
                                &format!("{}.create", seg[1]),
                                &table,
                                &body.to_string(),
                            )
                            .await;
                        }
                    }
                    return json_response(json!({"id": id}), 201);
                }
                _ => {}
            }
        }
    }

    match (req.method(), path.as_str()) {
        (Method::Get, "/api/me") => match caller {
            Some((email, user)) => json_response(
                json!({"email": email, "role": user.role, "student_id": user.student_id}),
                200,
            ),
            None => json_response(json!({"email": Value::Null, "role": "demo"}), 200),
        },
        (Method::Get, "/api/dashboard") => {
            #[derive(Deserialize)]
            struct Count {
                n: i64,
            }
            let mut out = serde_json::Map::new();
            out.insert("_manifest".into(), json!({
                "schema_version": 2,
                "note": "Ma hoa file nay truoc khi dua len Drive; khoa tach rieng.                          Khoi phuc vao D1 rieng, doi chieu so dong/tong tien/diem roi moi dung.",
                "money": "cot *_vnd so nguyen dong",
                "score": "cot *_centi diem phan tram nguyen",
            }));
            for table in ["classes", "students", "questions", "exams", "results"] {
                let n = db
                    .prepare(format!("SELECT COUNT(*) AS n FROM {table}"))
                    .first::<Count>(None)
                    .await?
                    .map(|c| c.n)
                    .unwrap_or(0);
                out.insert(table.into(), json!(n));
            }
            json_response(Value::Object(out), 200)
        }
        (Method::Get, "/api/classes") => {
            let rows = db
                .prepare("SELECT id, name, note FROM classes WHERE deleted_at IS NULL ORDER BY name LIMIT 200")
                .all()
                .await?
                .results::<Value>()?;
            json_response(json!(rows), 200)
        }
        (Method::Post, "/api/classes") => {
            #[derive(Deserialize)]
            struct ClassIn {
                name: String,
                #[serde(default)]
                note: String,
            }
            let body: ClassIn = req.json().await?;
            db.prepare("INSERT INTO classes(name, note) VALUES (?1, ?2)")
                .bind(&[JsValue::from_str(&body.name), JsValue::from_str(&body.note)])?
                .run()
                .await?;
            if let Some((_, user)) = &caller {
                audit(&env, user.id, "classes.create", "classes", &body.name).await;
            }
            json_response(json!({"ok": true}), 201)
        }
        (Method::Get, "/api/students") => {
            let rows = db
                .prepare(
                    "SELECT s.id, s.class_id, c.name AS class_name, s.code, s.name \
                     FROM students s JOIN classes c ON c.id = s.class_id \
                     WHERE s.deleted_at IS NULL AND c.deleted_at IS NULL ORDER BY c.name, s.code LIMIT 500",
                )
                .all()
                .await?
                .results::<Value>()?;
            json_response(json!(rows), 200)
        }
        (Method::Get, "/api/tuition-fees") => {
            let rows = db
                .prepare(
                    "SELECT id, student_id, period_label, amount_due, discount, amount_paid, \
                     due_date, status FROM tuition_fees ORDER BY id DESC LIMIT 500",
                )
                .all()
                .await?
                .results::<Value>()?;
            json_response(json!(rows), 200)
        }

        (Method::Post, "/api/students") => {
            #[derive(Deserialize)]
            struct StudentIn {
                class_id: i64,
                code: String,
                name: String,
            }
            let body: StudentIn = req.json().await?;
            let id = insert_returning(
                &db,
                "INSERT INTO students(class_id,code,name) VALUES(?1,?2,?3) RETURNING id",
                &[
                    JsValue::from_f64(body.class_id as f64),
                    JsValue::from_str(&body.code),
                    JsValue::from_str(&body.name),
                ],
            )
            .await?;
            json_response(json!({"id": id}), 201)
        }
        (Method::Get, "/api/questions") => {
            let q = url
                .query_pairs()
                .find(|(k, _)| k == "q")
                .map(|(_, v)| v.to_lowercase())
                .unwrap_or_default();
            let rows = db
                .prepare(
                    "SELECT id,subject,chapter,part,level,content,options,answer \
                 FROM questions WHERE deleted_at IS NULL ORDER BY id LIMIT 1000",
                )
                .all()
                .await?
                .results::<Value>()?;
            let rows: Vec<Value> = if q.is_empty() {
                rows
            } else {
                rows.into_iter()
                    .filter(|v| v.to_string().to_lowercase().contains(&q))
                    .collect()
            };
            json_response(json!(rows), 200)
        }
        (Method::Post, "/api/questions") => {
            #[derive(Deserialize)]
            struct QuestionIn {
                subject: String,
                chapter: String,
                part: i64,
                level: String,
                content: String,
                options: String,
                answer: String,
            }
            let body: QuestionIn = req.json().await?;
            let id = insert_returning(
                &db,
                "INSERT INTO questions(subject,chapter,part,level,content,options,answer) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7) RETURNING id",
                &[
                    JsValue::from_str(&body.subject),
                    JsValue::from_str(&body.chapter),
                    JsValue::from_f64(body.part as f64),
                    JsValue::from_str(&body.level),
                    JsValue::from_str(&body.content),
                    JsValue::from_str(&body.options),
                    JsValue::from_str(&body.answer),
                ],
            )
            .await?;
            json_response(json!({"id": id}), 201)
        }
        (Method::Get, "/api/exams") => {
            let rows = db
                .prepare("SELECT id,title,code,question_ids FROM exams WHERE deleted_at IS NULL ORDER BY id DESC LIMIT 200")
                .all()
                .await?
                .results::<Value>()?;
            json_response(json!(rows), 200)
        }
        (Method::Post, "/api/exams") => {
            #[derive(Deserialize)]
            struct ExamIn {
                title: String,
                code: String,
                question_ids: Vec<i64>,
            }
            let body: ExamIn = req.json().await?;
            let ids = serde_json::to_string(&body.question_ids).unwrap_or_default();
            let id = insert_returning(
                &db,
                "INSERT INTO exams(title,code,question_ids) VALUES(?1,?2,?3) RETURNING id",
                &[
                    JsValue::from_str(&body.title),
                    JsValue::from_str(&body.code),
                    JsValue::from_str(&ids),
                ],
            )
            .await?;
            json_response(
                json!({"id": id,
                "kgkey1_hint": "Xuất KGKEY1 tại /api/exams/{id}/kgkey"}),
                201,
            )
        }
        (Method::Post, "/api/grade") => {
            #[derive(Deserialize)]
            struct GradeIn {
                student_id: i64,
                exam_id: i64,
                part1_correct: u32,
                part2_correct_ideas: Vec<u32>,
                part3_correct: u32,
                #[serde(default)]
                wrong_questions: String,
            }
            let body: GradeIn = req.json().await?;
            if auth_required(&env) {
                if let Some((_, user)) = &caller {
                    if !can_access_student(&env, user, body.student_id).await? {
                        return json_response(
                            json!({"error": "Không có quyền với học sinh này"}),
                            403,
                        );
                    }
                }
            }
            let score = grade_40_8_6(
                body.part1_correct,
                &body.part2_correct_ideas,
                body.part3_correct,
            );
            let id = insert_returning(
                &db,
                "INSERT INTO results(student_id,exam_id,part1,part2,part3,total,wrong_questions,total_centi) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8) RETURNING id",
                &[
                    JsValue::from_f64(body.student_id as f64),
                    JsValue::from_f64(body.exam_id as f64),
                    JsValue::from_f64(score["part1"].as_f64().unwrap_or(0.0)),
                    JsValue::from_f64(score["part2"].as_f64().unwrap_or(0.0)),
                    JsValue::from_f64(score["part3"].as_f64().unwrap_or(0.0)),
                    JsValue::from_f64(score["total"].as_f64().unwrap_or(0.0)),
                    JsValue::from_str(&body.wrong_questions),
                    JsValue::from_f64(
                        (score["total"].as_f64().unwrap_or(0.0) * 100.0).round(),
                    ),
                ],
            )
            .await?;
            if let Some((_, user)) = &caller {
                audit(
                    &env,
                    user.id,
                    "grade.create",
                    "results",
                    &format!(
                        "student_id={} exam_id={} total={}",
                        body.student_id, body.exam_id, score["total"]
                    ),
                )
                .await;
            }
            json_response(json!({"id": id, "score": score}), 201)
        }
        (Method::Get, "/api/report") => {
            let results = db
                .prepare(
                    "SELECT r.id,s.code,s.name AS student,c.name AS class_name,e.title AS exam,\
                 r.part1,r.part2,r.part3,r.total,r.wrong_questions \
                 FROM results r JOIN students s ON s.id=r.student_id \
                 JOIN classes c ON c.id=s.class_id JOIN exams e ON e.id=r.exam_id \
                 WHERE r.deleted_at IS NULL ORDER BY r.total DESC LIMIT 1000",
                )
                .all()
                .await?
                .results::<Value>()?;
            let mut bands = [0i64; 5];
            let mut wrong_counts: std::collections::HashMap<String, i64> = Default::default();
            for r in &results {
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
            let mut wrong: Vec<_> = wrong_counts.into_iter().collect();
            wrong.sort_by_key(|a| std::cmp::Reverse(a.1));
            json_response(
                json!({"results": results,
                "bands": {"duoi_5":bands[0],"5_6_5":bands[1],"6_5_8":bands[2],
                          "8_9":bands[3],"9_10":bands[4]},
                "most_wrong": wrong.iter().take(10)
                    .map(|(q,n)| json!({"question":q,"count":n})).collect::<Vec<_>>()}),
                200,
            )
        }
        (Method::Get, "/api/parent-message") => {
            let name = url
                .query_pairs()
                .find(|(k, _)| k == "q")
                .map(|(_, v)| v.into_owned())
                .unwrap_or_else(|| "học sinh".into());
            json_response(
                json!({
                "template": format!("Kính gửi phụ huynh em {name},\nThầy gửi kết quả kiểm tra và nhận xét học tập tuần này. Em cần ôn lại các câu sai nhiều, thầy đã giao bài phụ đạo. Phụ huynh nhắc em hoàn thành trước buổi học tới. Trân trọng, thầy Vũ Minh Đức."),
                "note": "Chỉ soạn mẫu để thầy tự gửi qua Zalo/mail, app không tự gửi."}),
                200,
            )
        }
        (Method::Get, "/api/integrations") => {
            let has = |k: &str| {
                env.var(k)
                    .map(|v| !v.to_string().trim().is_empty())
                    .unwrap_or(false)
            };
            json_response(
                json!({
                "google_oauth": {"configured": false, "status": "cloudflare_access_google"},
                "google_drive_backup": {"configured": has("GOOGLE_DRIVE_FOLDER_ID"),
                    "status": "xuat_sao_luu_admin_ma_hoa_ngoai_cloudflare"},
                "notion_preview": {"configured": has("NOTION_API_KEY"),
                    "status": "preview_tong_hop_an_danh_chay_that"},
                "ai_assistant": {"configured": has("AI_API_KEY"),
                    "status": "nhap_local_chay_that_ai_ngoai_cho_api_key"},
                "privacy": "Khong gui du lieu hoc sinh that cho AI/Notion khi chua co dong y va cau hinh."}),
                200,
            )
        }
        (Method::Get, "/api/integrations/notion-preview") => {
            #[derive(Deserialize)]
            struct Count {
                n: i64,
            }
            #[derive(Deserialize)]
            struct Avg {
                a: Option<f64>,
            }
            let mut counts = serde_json::Map::new();
            for t in ["classes", "students", "results"] {
                let n = db
                    .prepare(format!("SELECT COUNT(*) AS n FROM {t}"))
                    .first::<Count>(None)
                    .await?
                    .map(|c| c.n)
                    .unwrap_or(0);
                counts.insert(t.into(), json!(n));
            }
            let avg = db
                .prepare("SELECT AVG(total) AS a FROM results")
                .first::<Avg>(None)
                .await?
                .and_then(|r| r.a)
                .unwrap_or(0.0);
            json_response(
                json!({
                "title": "KIM Teacher - Theo doi lop hoc (preview an danh)",
                "classes": counts["classes"], "students": counts["students"],
                "results": counts["results"], "avg_score": avg,
                "note": "Preview tong hop, khong co ten/so dien thoai/CCCD hoc sinh."}),
                200,
            )
        }
        (Method::Post, "/api/integrations/ai-draft") => {
            #[derive(Deserialize)]
            struct Avg {
                a: Option<f64>,
            }
            #[derive(Deserialize)]
            struct Count {
                n: i64,
            }
            let avg = db
                .prepare("SELECT AVG(total) AS a FROM results")
                .first::<Avg>(None)
                .await?
                .and_then(|r| r.a)
                .unwrap_or(0.0);
            let weak = db
                .prepare("SELECT COUNT(*) AS n FROM results WHERE total < 5")
                .first::<Count>(None)
                .await?
                .map(|c| c.n)
                .unwrap_or(0);
            json_response(
                json!({
                "draft": format!("Nhan xet nhap: Diem trung binh hien tai {avg:.2}. Co {weak} bai duoi 5 can phu dao. Ke hoach: chua cac cau sai nhieu, giao bai tuong tu, kiem tra lai sau 1 tuan."),
                "source": "local_rule_based",
                "rule": "AI chi viet nhap, giao vien sua va duyet truoc khi gui phu huynh."}),
                200,
            )
        }

        (Method::Post, "/api/import/preview") => {
            // Xem truoc import, khong ghi: bao trung theo source+external_id
            // va trung trong chinh file. Ghi that chi sau khi giao vien duyet.
            #[derive(Deserialize)]
            struct ImportIn {
                resource: String,
                rows: Vec<Value>,
            }
            let body: ImportIn = req.json().await?;
            let table = match body.resource.as_str() {
                "students" => "students",
                "questions" => "questions",
                "exams" => "exams",
                "results" => "results",
                "gradebook" => "gradebook",
                "tuition-fees" => "tuition_fees",
                "fund-payments" => "fund_payments",
                _ => return json_response(json!({"error": "resource import không hợp lệ"}), 400),
            };
            let mut seen = std::collections::HashSet::new();
            let mut report = Vec::new();
            for (i, row) in body.rows.iter().enumerate() {
                let source = row.get("source").and_then(|v| v.as_str()).unwrap_or("");
                let ext = row
                    .get("external_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let key = format!("{source}\u{1f}{ext}");
                let mut status = "moi";
                if source.is_empty() || ext.is_empty() {
                    status = "thieu_source_external_id";
                } else if !seen.insert(key) {
                    status = "trung_trong_file";
                } else {
                    #[derive(Deserialize)]
                    struct N {
                        n: i64,
                    }
                    let n = db
                        .prepare(format!(
                            "SELECT COUNT(*) AS n FROM {table} \
                         WHERE source = ?1 AND external_id = ?2"
                        ))
                        .bind(&[JsValue::from_str(source), JsValue::from_str(ext)])?
                        .first::<N>(None)
                        .await?
                        .map(|r| r.n)
                        .unwrap_or(0);
                    if n > 0 {
                        status = "trung_da_co";
                    }
                }
                report.push(json!({"row": i, "source": source,
                                   "external_id": ext, "status": status}));
            }
            json_response(
                json!({"resource": body.resource, "total": body.rows.len(),
                                 "rows": report, "written": 0}),
                200,
            )
        }
        (Method::Get, "/api/admin/backup/verify") => {
            // Gemini review: manifest doi chieu sau khoi phuc D1 rieng.
            let is_admin = caller
                .as_ref()
                .map(|(_, u)| u.role == "admin")
                .unwrap_or(!auth_required(&env));
            if !is_admin {
                return json_response(json!({"error": "Chi admin"}), 403);
            }
            #[derive(Deserialize)]
            struct N {
                n: i64,
            }
            let mut counts = serde_json::Map::new();
            for t in [
                "classes",
                "students",
                "questions",
                "exams",
                "results",
                "gradebook",
                "tuition_fees",
                "funds",
                "fund_payments",
                "billing_charges",
                "billing_entries",
                "billing_audit",
                "appeals",
                "appeal_audit",
                "ktcs_sessions",
                "ktcs_revisions",
                "audit_log",
            ] {
                let n = db
                    .prepare(format!("SELECT COUNT(*) AS n FROM {t}"))
                    .first::<N>(None)
                    .await?
                    .map(|r| r.n)
                    .unwrap_or(0);
                counts.insert(t.into(), json!(n));
            }
            #[derive(Deserialize)]
            struct T {
                tuition_vnd: Option<i64>,
                score_centi: Option<i64>,
            }
            let totals = db.prepare(
                "SELECT (SELECT COALESCE(SUM(amount_paid_vnd),0) FROM tuition_fees) AS tuition_vnd, \
                        (SELECT COALESCE(SUM(total_centi),0) FROM results) AS score_centi")
                .first::<T>(None).await?;
            json_response(
                json!({"counts": counts,
                "totals": {"tuition_paid_vnd": totals.as_ref().and_then(|t| t.tuition_vnd).unwrap_or(0),
                           "results_total_centi": totals.as_ref().and_then(|t| t.score_centi).unwrap_or(0)},
                "note": "Doi chieu manifest nay sau khi khoi phuc vao D1 rieng"}),
                200,
            )
        }
        (Method::Get, "/api/export/students.csv") => {
            let rows = db.prepare("SELECT id, class_id, code, name, source, external_id FROM students ORDER BY id LIMIT 10000")
                .all().await?.results::<Value>()?;
            let mut csv = String::from("id,class_id,code,name,source,external_id\n");
            for r in &rows {
                let f = |k: &str| {
                    r.get(k)
                        .map(|v| match v {
                            Value::String(s) => format!("\"{}\"", s.replace('"', "\"\"")),
                            Value::Null => String::new(),
                            other => other.to_string(),
                        })
                        .unwrap_or_default()
                };
                csv.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    f("id"),
                    f("class_id"),
                    f("code"),
                    f("name"),
                    f("source"),
                    f("external_id")
                ));
            }
            Ok(Response::from_bytes(csv.into_bytes())?.with_headers({
                let h = Headers::new();
                let _ = h.set("content-type", "text/csv; charset=utf-8");
                h
            }))
        }
        (Method::Get, "/api/admin/export") => {
            // Xuất toàn bộ để sao lưu ngoài Cloudflare; chỉ admin.
            // File xuất phải mã hoá trước khi đưa lên Drive (binary Axum backup).
            let is_admin = caller
                .as_ref()
                .map(|(_, u)| u.role == "admin")
                .unwrap_or(!auth_required(&env));
            if !is_admin {
                return json_response(json!({"error": "Chỉ admin xuất sao lưu"}), 403);
            }
            let mut out = serde_json::Map::new();
            out.insert("_manifest".into(), json!({
                "schema_version": 2,
                "note": "Ma hoa file nay truoc khi dua len Drive; khoa tach rieng.                          Khoi phuc vao D1 rieng, doi chieu so dong/tong tien/diem roi moi dung.",
                "money": "cot *_vnd so nguyen dong",
                "score": "cot *_centi diem phan tram nguyen",
            }));
            for table in [
                "classes",
                "students",
                "questions",
                "exams",
                "results",
                "gradebook",
                "tuition_fees",
                "funds",
                "fund_payments",
                "billing_charges",
                "billing_entries",
                "billing_audit",
                "appeals",
                "appeal_audit",
                "ktcs_sessions",
                "ktcs_revisions",
                "audit_log",
            ] {
                let rows = db
                    .prepare(format!("SELECT * FROM {table} LIMIT 10000"))
                    .all()
                    .await?
                    .results::<Value>()?;
                out.insert(table.into(), json!(rows));
            }
            json_response(Value::Object(out), 200)
        }
        _ => json_response(json!({"error": "Chưa có endpoint này ở bản Worker"}), 404),
    }
}
