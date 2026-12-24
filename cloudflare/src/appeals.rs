//! Phúc khảo học sinh trên D1, tích hợp từ module Gemini Pro bàn giao
//! 24/12/2026 (viết lại Rust, không chép TypeScript).
//!
//! Luồng trạng thái: pending -> reviewing -> accepted|rejected;
//! pending|reviewing -> cancelled. Ba trạng thái cuối không mở lại.
//! RBAC/IDOR kiểm ở Worker theo lớp (`user_classes`) hoặc quan hệ
//! (`users.student_id`); bản ghi ngoài phạm vi trả 404 để không lộ tồn tại.
//! POST/PATCH bắt buộc Idempotency-Key, PATCH bắt buộc expected_version
//! (optimistic locking). Audit và idempotency ghi cùng D1 batch với thay đổi.

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use wasm_bindgen::JsValue;
use worker::*;

pub struct Actor {
    pub email: String,
    pub user_id: i64,
    pub role: String,
    pub student_id: Option<i64>,
}

fn err(code: &str, message: &str, status: u16) -> Result<Response> {
    Ok(
        Response::from_json(&json!({"error": {"code": code, "message": message}}))?
            .with_status(status),
    )
}

fn invalid(message: &str) -> Result<Response> {
    err("INVALID_INPUT", message, 400)
}

fn not_found() -> Result<Response> {
    err(
        "NOT_FOUND",
        "Không thấy phúc khảo trong phạm vi của bạn.",
        404,
    )
}

pub fn valid_status(s: &str) -> bool {
    matches!(
        s,
        "pending" | "reviewing" | "accepted" | "rejected" | "cancelled"
    )
}

pub fn valid_transition(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("pending", "reviewing")
            | ("pending", "cancelled")
            | ("reviewing", "accepted")
            | ("reviewing", "rejected")
            | ("reviewing", "cancelled")
    )
}

fn is_staff(role: &str) -> bool {
    matches!(role, "admin" | "teacher" | "homeroom")
}

fn valid_idem_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 128
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn valid_text(v: Option<&Value>, min: usize, max: usize) -> Option<String> {
    let s = v?.as_str()?.trim();
    let n = s.chars().count();
    if n < min || n > max || s.chars().any(|c| c.is_control() && c != '\n') {
        None
    } else {
        Some(s.to_string())
    }
}

fn positive_id(v: Option<&Value>) -> Option<i64> {
    v?.as_i64().filter(|n| *n > 0)
}

fn request_hash(canonical: &str) -> String {
    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn new_transition_id() -> String {
    let ms = js_sys::Date::now() as u64;
    let r = (js_sys::Math::random() * 1e15) as u64;
    format!("appeal-{ms:x}-{r:x}")
}

fn num(n: i64) -> JsValue {
    JsValue::from_f64(n as f64)
}

fn opt_num(n: Option<i64>) -> JsValue {
    n.map(num).unwrap_or(JsValue::NULL)
}

#[derive(Deserialize, Clone)]
struct AppealRow {
    id: i64,
    class_id: Option<i64>,
    class_name: Option<String>,
    student_id: Option<i64>,
    student_code: Option<String>,
    student_name: Option<String>,
    exam_id: Option<i64>,
    exam_title: Option<String>,
    exam_code: Option<String>,
    result_id: Option<i64>,
    result_total: Option<f64>,
    content: Option<String>,
    status: String,
    resolution: String,
    version: i64,
    submitted_by_email: String,
    assigned_to_user_id: Option<i64>,
    reviewed_by_user_id: Option<i64>,
    created_at: Option<String>,
    updated_at: String,
    decided_at: Option<String>,
}

impl AppealRow {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "class_id": self.class_id,
            "class_name": self.class_name,
            "student_id": self.student_id,
            "student_code": self.student_code,
            "student_name": self.student_name,
            "exam_id": self.exam_id,
            "exam_title": self.exam_title,
            "exam_code": self.exam_code,
            "result_id": self.result_id,
            "result_total": self.result_total,
            "content": self.content,
            "status": self.status,
            "resolution": self.resolution,
            "version": self.version,
            "submitted_by_email": self.submitted_by_email,
            "assigned_to_user_id": self.assigned_to_user_id,
            "reviewed_by_user_id": self.reviewed_by_user_id,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
            "decided_at": self.decided_at,
        })
    }
}

const APPEAL_SELECT: &str = "SELECT a.id, a.class_id, c.name AS class_name, \
    a.student_id, s.code AS student_code, s.name AS student_name, \
    a.exam_id, e.title AS exam_title, e.code AS exam_code, \
    a.result_id, r.total AS result_total, a.content, a.status, a.resolution, \
    a.version, a.submitted_by_email, a.assigned_to_user_id, \
    a.reviewed_by_user_id, a.created_at, a.updated_at, a.decided_at \
    FROM appeals a \
    LEFT JOIN classes c ON c.id = a.class_id \
    LEFT JOIN students s ON s.id = a.student_id \
    LEFT JOIN exams e ON e.id = a.exam_id \
    LEFT JOIN results r ON r.id = a.result_id";

/// Điều kiện phạm vi + bind. Giáo viên chỉ lớp được phân công;
/// học sinh/phụ huynh chỉ hồ sơ gắn với users.student_id.
fn scope(actor: &Actor) -> (String, Vec<JsValue>) {
    match actor.role.as_str() {
        "admin" => ("1=1".into(), Vec::new()),
        "teacher" | "homeroom" => (
            "EXISTS (SELECT 1 FROM user_classes uc \
             WHERE uc.user_id = ? AND uc.class_id = a.class_id)"
                .into(),
            vec![num(actor.user_id)],
        ),
        "student" | "parent" => match actor.student_id {
            Some(sid) => ("a.student_id = ?".into(), vec![num(sid)]),
            None => ("1=0".into(), Vec::new()),
        },
        _ => ("1=0".into(), Vec::new()),
    }
}

async fn fetch_scoped(db: &D1Database, actor: &Actor, id: i64) -> Result<Option<AppealRow>> {
    let (cond, mut binds) = scope(actor);
    binds.push(num(id));
    // D1 dùng ?1..?n; scope dùng ? trần nên đổi sang đánh số theo thứ tự bind.
    let sql = format!("{APPEAL_SELECT} WHERE ({cond}) AND a.id = ?");
    db.prepare(number_placeholders(&sql))
        .bind(&binds)?
        .first::<AppealRow>(None)
        .await
}

async fn fetch_by_transition(db: &D1Database, transition_id: &str) -> Result<Option<AppealRow>> {
    db.prepare(format!("{APPEAL_SELECT} WHERE a.last_transition_id = ?1"))
        .bind(&[JsValue::from_str(transition_id)])?
        .first::<AppealRow>(None)
        .await
}

/// Đổi các dấu ? trần thành ?1, ?2... theo thứ tự xuất hiện.
fn number_placeholders(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 16);
    let mut n = 0;
    for ch in sql.chars() {
        if ch == '?' {
            n += 1;
            out.push('?');
            out.push_str(&n.to_string());
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Deserialize)]
struct IdemRow {
    request_hash: String,
    response_json: String,
}

async fn lookup_idem(db: &D1Database, actor: &Actor, key: &str) -> Result<Option<IdemRow>> {
    db.prepare(
        "SELECT request_hash, response_json FROM appeal_idempotency \
         WHERE actor_email = ?1 AND idem_key = ?2",
    )
    .bind(&[JsValue::from_str(&actor.email), JsValue::from_str(key)])?
    .first::<IdemRow>(None)
    .await
}

/// Replay trả nguyên response lần đầu, chỉ đổi cờ replayed.
fn replay(row: &IdemRow) -> Result<Response> {
    let mut value: Value = serde_json::from_str(&row.response_json).unwrap_or_else(|_| json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert("replayed".into(), json!(true));
    }
    Ok(Response::from_json(&value)?.with_status(200))
}

async fn check_idem(
    db: &D1Database,
    actor: &Actor,
    key: &str,
    hash: &str,
) -> Result<Option<Response>> {
    if let Some(prev) = lookup_idem(db, actor, key).await? {
        if prev.request_hash != hash {
            return Ok(Some(err(
                "IDEMPOTENCY_CONFLICT",
                "Idempotency-Key đã dùng cho nội dung khác.",
                409,
            )?));
        }
        return Ok(Some(replay(&prev)?));
    }
    Ok(None)
}

async fn class_allowed(db: &D1Database, actor: &Actor, class_id: i64) -> Result<bool> {
    match actor.role.as_str() {
        "admin" => Ok(true),
        "teacher" | "homeroom" => {
            #[derive(Deserialize)]
            struct N {
                n: i64,
            }
            let row = db
                .prepare(
                    "SELECT COUNT(*) AS n FROM user_classes \
                     WHERE user_id = ?1 AND class_id = ?2",
                )
                .bind(&[num(actor.user_id), num(class_id)])?
                .first::<N>(None)
                .await?;
            Ok(row.map(|r| r.n).unwrap_or(0) > 0)
        }
        _ => Ok(false),
    }
}

async fn exists(db: &D1Database, sql: &str, binds: &[JsValue]) -> Result<bool> {
    #[derive(Deserialize)]
    struct N {
        n: i64,
    }
    let row = db.prepare(sql).bind(binds)?.first::<N>(None).await?;
    Ok(row.map(|r| r.n).unwrap_or(0) > 0)
}

/// JSON response lưu vào idempotency ngay trong batch, lấy id vừa ghi.
fn response_json_sql(status: u16) -> String {
    format!(
        "json_object('data', json_object(\
            'id', a.id, 'class_id', a.class_id, 'class_name', c.name, \
            'student_id', a.student_id, 'student_code', s.code, \
            'student_name', s.name, 'exam_id', a.exam_id, \
            'exam_title', e.title, 'exam_code', e.code, \
            'result_id', a.result_id, 'result_total', r.total, \
            'content', a.content, 'status', a.status, \
            'resolution', a.resolution, 'version', a.version, \
            'submitted_by_email', a.submitted_by_email, \
            'assigned_to_user_id', a.assigned_to_user_id, \
            'reviewed_by_user_id', a.reviewed_by_user_id, \
            'created_at', a.created_at, 'updated_at', a.updated_at, \
            'decided_at', a.decided_at), 'replayed', json('false')) \
         FROM appeals a \
         LEFT JOIN classes c ON c.id = a.class_id \
         LEFT JOIN students s ON s.id = a.student_id \
         LEFT JOIN exams e ON e.id = a.exam_id \
         LEFT JOIN results r ON r.id = a.result_id \
         WHERE a.last_transition_id = ?4 AND {status} = {status}"
    )
}

fn audit_insert_sql() -> &'static str {
    "INSERT INTO appeal_audit(appeal_id, actor_user_id, actor_email, actor_role, \
     event, from_status, to_status, detail, version, transition_id) \
     SELECT a.id, ?1, ?2, ?3, ?4, ?5, a.status, ?6, a.version, a.last_transition_id \
     FROM appeals a WHERE a.last_transition_id = ?7"
}

fn idem_insert_sql(status: u16) -> String {
    format!(
        "INSERT INTO appeal_idempotency(actor_email, idem_key, request_hash, \
         appeal_id, response_status, response_json) \
         SELECT ?1, ?2, ?3, a.id, {status}, ({}) \
         FROM appeals a WHERE a.last_transition_id = ?4",
        response_json_sql(status)
    )
}

fn map_db_error(message: &str) -> Result<Response> {
    for (needle, code, text, status) in [
        (
            "uq_appeals_open_student_exam",
            "APPEAL_ALREADY_OPEN",
            "Học sinh đã có phúc khảo đang mở cho đề này.",
            409,
        ),
        (
            "APPEAL_STUDENT_NOT_IN_CLASS",
            "STUDENT_NOT_IN_CLASS",
            "Học sinh không thuộc lớp đã chọn.",
            422,
        ),
        (
            "APPEAL_EXAM_NOT_FOUND",
            "EXAM_NOT_FOUND",
            "Không thấy đề đã chọn.",
            422,
        ),
        (
            "APPEAL_RESULT_MISMATCH",
            "RESULT_MISMATCH",
            "Bài chấm không khớp học sinh/đề đã chọn.",
            422,
        ),
        (
            "APPEAL_INVALID_TRANSITION",
            "INVALID_TRANSITION",
            "Không chuyển trạng thái phúc khảo như vậy được.",
            409,
        ),
        (
            "APPEAL_RESOLUTION_REQUIRED",
            "RESOLUTION_REQUIRED",
            "Chấp nhận/từ chối phúc khảo phải ghi kết luận.",
            400,
        ),
    ] {
        if message.contains(needle) {
            return err(code, text, status);
        }
    }
    err(
        "TEMPORARILY_UNAVAILABLE",
        "Chưa ghi được phúc khảo; thử lại cùng Idempotency-Key.",
        503,
    )
}

async fn list_appeals(db: &D1Database, actor: &Actor, url: &Url) -> Result<Response> {
    let query: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    let (cond, mut binds) = scope(actor);
    let mut sql = format!("{APPEAL_SELECT} WHERE ({cond})");
    if let Some(status) = query.get("status") {
        if !valid_status(status) {
            return invalid("status phải là pending/reviewing/accepted/rejected/cancelled.");
        }
        sql.push_str(" AND a.status = ?");
        binds.push(JsValue::from_str(status));
    }
    for (param, column) in [
        ("class_id", "a.class_id"),
        ("student_id", "a.student_id"),
        ("exam_id", "a.exam_id"),
    ] {
        if let Some(raw) = query.get(param) {
            let Ok(id) = raw.parse::<i64>() else {
                return invalid("Bộ lọc id không hợp lệ.");
            };
            if id <= 0 {
                return invalid("Bộ lọc id không hợp lệ.");
            }
            sql.push_str(&format!(" AND {column} = ?"));
            binds.push(num(id));
        }
    }
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(100)
        .clamp(1, 200);
    sql.push_str(" ORDER BY CASE a.status WHEN 'pending' THEN 0 WHEN 'reviewing' THEN 1 ELSE 2 END, a.id DESC LIMIT ?");
    binds.push(num(limit));
    let rows = db
        .prepare(number_placeholders(&sql))
        .bind(&binds)?
        .all()
        .await?
        .results::<AppealRow>()?;
    let data: Vec<Value> = rows.iter().map(AppealRow::to_json).collect();
    Ok(Response::from_json(&json!({"data": data}))?.with_status(200))
}

/// Danh mục cho frontend chọn lớp/đề/học sinh, đã lọc theo phạm vi actor.
async fn options(db: &D1Database, actor: &Actor) -> Result<Response> {
    let (class_sql, class_binds, student_sql, student_binds): (
        &str,
        Vec<JsValue>,
        &str,
        Vec<JsValue>,
    ) = match actor.role.as_str() {
        "admin" => (
            "SELECT id, name FROM classes WHERE deleted_at IS NULL ORDER BY name LIMIT 200",
            Vec::new(),
            "SELECT s.id, s.class_id, c.name AS class_name, s.code, s.name \
             FROM students s JOIN classes c ON c.id = s.class_id \
             WHERE s.deleted_at IS NULL AND c.deleted_at IS NULL \
             ORDER BY c.name, s.code LIMIT 1000",
            Vec::new(),
        ),
        "teacher" | "homeroom" => (
            "SELECT c.id, c.name FROM classes c \
             JOIN user_classes uc ON uc.class_id = c.id \
             WHERE uc.user_id = ?1 AND c.deleted_at IS NULL ORDER BY c.name LIMIT 200",
            vec![num(actor.user_id)],
            "SELECT s.id, s.class_id, c.name AS class_name, s.code, s.name \
             FROM students s JOIN classes c ON c.id = s.class_id \
             JOIN user_classes uc ON uc.class_id = s.class_id \
             WHERE uc.user_id = ?1 AND s.deleted_at IS NULL AND c.deleted_at IS NULL \
             ORDER BY c.name, s.code LIMIT 1000",
            vec![num(actor.user_id)],
        ),
        "student" | "parent" => {
            let sid = actor.student_id.unwrap_or(-1);
            (
                "SELECT c.id, c.name FROM classes c \
                 JOIN students s ON s.class_id = c.id \
                 WHERE s.id = ?1 AND s.deleted_at IS NULL AND c.deleted_at IS NULL",
                vec![num(sid)],
                "SELECT s.id, s.class_id, c.name AS class_name, s.code, s.name \
                 FROM students s JOIN classes c ON c.id = s.class_id \
                 WHERE s.id = ?1 AND s.deleted_at IS NULL AND c.deleted_at IS NULL",
                vec![num(sid)],
            )
        }
        _ => return err("FORBIDDEN", "Vai trò không có quyền phúc khảo.", 403),
    };
    let classes = db
        .prepare(class_sql)
        .bind(&class_binds)?
        .all()
        .await?
        .results::<Value>()?;
    let students = db
        .prepare(student_sql)
        .bind(&student_binds)?
        .all()
        .await?
        .results::<Value>()?;
    let exams = db
        .prepare(
            "SELECT id, title, code FROM exams WHERE deleted_at IS NULL \
             ORDER BY id DESC LIMIT 200",
        )
        .all()
        .await?
        .results::<Value>()?;
    Ok(Response::from_json(&json!({
        "data": {"classes": classes, "students": students, "exams": exams}
    }))?
    .with_status(200))
}

async fn create_appeal(
    db: &D1Database,
    actor: &Actor,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    let (Some(class_id), Some(student_id), Some(exam_id), Some(content)) = (
        positive_id(body.get("class_id")),
        positive_id(body.get("student_id")),
        positive_id(body.get("exam_id")),
        valid_text(body.get("content"), 5, 2000),
    ) else {
        return invalid("Cần chọn lớp, học sinh, đề và nội dung phúc khảo 5-2000 kí tự.");
    };
    let result_id = match body.get("result_id") {
        None | Some(Value::Null) => None,
        Some(v) => match positive_id(Some(v)) {
            Some(id) => Some(id),
            None => return invalid("result_id không hợp lệ."),
        },
    };
    let canonical = format!(
        "appeal:create|{class_id}|{student_id}|{exam_id}|{}|{content}",
        result_id.map(|n| n.to_string()).unwrap_or_default()
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }

    // RBAC/IDOR: ngoài phạm vi trả 404 như không tồn tại.
    let in_scope = if is_staff(&actor.role) {
        class_allowed(db, actor, class_id).await?
    } else if matches!(actor.role.as_str(), "student" | "parent") {
        actor.student_id == Some(student_id)
    } else {
        false
    };
    if !in_scope {
        return not_found();
    }
    if !exists(
        db,
        "SELECT COUNT(*) AS n FROM students s JOIN classes c ON c.id = s.class_id \
         WHERE s.id = ?1 AND s.class_id = ?2 \
           AND s.deleted_at IS NULL AND c.deleted_at IS NULL",
        &[num(student_id), num(class_id)],
    )
    .await?
    {
        return err(
            "STUDENT_NOT_IN_CLASS",
            "Học sinh không thuộc lớp đã chọn.",
            422,
        );
    }
    if !exists(
        db,
        "SELECT COUNT(*) AS n FROM exams WHERE id = ?1 AND deleted_at IS NULL",
        &[num(exam_id)],
    )
    .await?
    {
        return err("EXAM_NOT_FOUND", "Không thấy đề đã chọn.", 422);
    }
    if let Some(rid) = result_id {
        if !exists(
            db,
            "SELECT COUNT(*) AS n FROM results \
             WHERE id = ?1 AND student_id = ?2 AND exam_id = ?3 AND deleted_at IS NULL",
            &[num(rid), num(student_id), num(exam_id)],
        )
        .await?
        {
            return err(
                "RESULT_MISMATCH",
                "Bài chấm không khớp học sinh/đề đã chọn.",
                422,
            );
        }
    }

    let transition_id = new_transition_id();
    let submitted_by = if actor.user_id > 0 {
        Some(actor.user_id)
    } else {
        None
    };
    let stmts = vec![
        db.prepare(
            "INSERT INTO appeals(class_id, student_id, exam_id, result_id, content, \
             status, resolution, version, submitted_by_user_id, submitted_by_email, \
             last_transition_id) \
             VALUES (?1, ?2, ?3, ?4, ?5, 'pending', '', 1, ?6, ?7, ?8)",
        )
        .bind(&[
            num(class_id),
            num(student_id),
            num(exam_id),
            opt_num(result_id),
            JsValue::from_str(&content),
            opt_num(submitted_by),
            JsValue::from_str(&actor.email),
            JsValue::from_str(&transition_id),
        ])?,
        db.prepare(audit_insert_sql()).bind(&[
            opt_num(submitted_by),
            JsValue::from_str(&actor.email),
            JsValue::from_str(&actor.role),
            JsValue::from_str("created"),
            JsValue::NULL,
            JsValue::from_str(&content),
            JsValue::from_str(&transition_id),
        ])?,
        db.prepare(idem_insert_sql(201)).bind(&[
            JsValue::from_str(&actor.email),
            JsValue::from_str(idem),
            JsValue::from_str(&hash),
            JsValue::from_str(&transition_id),
        ])?,
    ];
    match db.batch(stmts).await {
        Ok(_) => match fetch_by_transition(db, &transition_id).await? {
            Some(row) => Ok(Response::from_json(
                &json!({"data": row.to_json(), "replayed": false}),
            )?
            .with_status(201)),
            None => err(
                "TEMPORARILY_UNAVAILABLE",
                "Đã ghi nhưng chưa đọc lại được; thử lại cùng Idempotency-Key.",
                503,
            ),
        },
        Err(e) => {
            if let Ok(Some(resp)) = check_idem(db, actor, idem, &hash).await {
                return Ok(resp);
            }
            map_db_error(&e.to_string())
        }
    }
}

async fn transition_appeal(
    db: &D1Database,
    actor: &Actor,
    id: i64,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    let Some(to_status) = body.get("status").and_then(Value::as_str) else {
        return invalid("Cần status đích.");
    };
    if !valid_status(to_status) {
        return invalid("status phải là pending/reviewing/accepted/rejected/cancelled.");
    }
    let Some(expected_version) = positive_id(body.get("expected_version")) else {
        return invalid("Cần expected_version để chống ghi đè.");
    };
    let resolution = match body.get("resolution") {
        None | Some(Value::Null) => String::new(),
        Some(v) => match valid_text(Some(v), 0, 2000) {
            Some(s) => s,
            None => return invalid("resolution tối đa 2000 kí tự."),
        },
    };
    if matches!(to_status, "accepted" | "rejected") && resolution.chars().count() < 3 {
        return err(
            "RESOLUTION_REQUIRED",
            "Chấp nhận/từ chối phúc khảo phải ghi kết luận.",
            400,
        );
    }
    let assigned_to = match body.get("assigned_to_user_id") {
        None | Some(Value::Null) => None,
        Some(v) => match positive_id(Some(v)) {
            Some(n) => Some(n),
            None => return invalid("assigned_to_user_id không hợp lệ."),
        },
    };
    let canonical = format!(
        "appeal:transition|{id}|{to_status}|{expected_version}|{resolution}|{}",
        assigned_to.map(|n| n.to_string()).unwrap_or_default()
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }

    let Some(current) = fetch_scoped(db, actor, id).await? else {
        return not_found();
    };
    // Học sinh/phụ huynh chỉ huỷ đơn của mình; xử lí thuộc giáo viên.
    if !is_staff(&actor.role) && to_status != "cancelled" {
        return err(
            "FORBIDDEN",
            "Chỉ giáo viên mới chuyển phúc khảo sang trạng thái xử lí.",
            403,
        );
    }
    if current.version != expected_version {
        return Ok(Response::from_json(&json!({
            "error": {
                "code": "VERSION_CONFLICT",
                "message": "Phúc khảo đã được cập nhật ở nơi khác; tải lại trước khi xử lí.",
                "current_version": current.version,
                "current_status": current.status,
            }
        }))?
        .with_status(409));
    }
    if !valid_transition(&current.status, to_status) {
        return err(
            "INVALID_TRANSITION",
            "Không chuyển trạng thái phúc khảo như vậy được.",
            409,
        );
    }

    let transition_id = new_transition_id();
    let actor_user_id = if actor.user_id > 0 {
        Some(actor.user_id)
    } else {
        None
    };
    let reviewer = if is_staff(&actor.role) {
        actor_user_id
    } else {
        current.reviewed_by_user_id
    };
    let stmts = vec![
        db.prepare(
            "UPDATE appeals SET status = ?1, \
             resolution = CASE WHEN ?2 = '' THEN resolution ELSE ?2 END, \
             assigned_to_user_id = COALESCE(?3, assigned_to_user_id), \
             reviewed_by_user_id = ?4, version = version + 1, \
             last_transition_id = ?5, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), \
             decided_at = CASE WHEN ?1 IN ('accepted','rejected','cancelled') \
                 THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') ELSE decided_at END \
             WHERE id = ?6 AND version = ?7 AND status = ?8",
        )
        .bind(&[
            JsValue::from_str(to_status),
            JsValue::from_str(&resolution),
            opt_num(assigned_to),
            opt_num(reviewer),
            JsValue::from_str(&transition_id),
            num(id),
            num(expected_version),
            JsValue::from_str(&current.status),
        ])?,
        // Chỉ ghi audit/idempotency nếu UPDATE thật sự thắng optimistic lock:
        // last_transition_id chỉ xuất hiện khi version/status còn khớp.
        db.prepare(audit_insert_sql()).bind(&[
            opt_num(actor_user_id),
            JsValue::from_str(&actor.email),
            JsValue::from_str(&actor.role),
            JsValue::from_str("transition"),
            JsValue::from_str(&current.status),
            JsValue::from_str(&resolution),
            JsValue::from_str(&transition_id),
        ])?,
        db.prepare(idem_insert_sql(200)).bind(&[
            JsValue::from_str(&actor.email),
            JsValue::from_str(idem),
            JsValue::from_str(&hash),
            JsValue::from_str(&transition_id),
        ])?,
    ];
    match db.batch(stmts).await {
        Ok(_) => {
            if let Some(row) = fetch_by_transition(db, &transition_id).await? {
                return Ok(Response::from_json(
                    &json!({"data": row.to_json(), "replayed": false}),
                )?
                .with_status(200));
            }
            if let Ok(Some(resp)) = check_idem(db, actor, idem, &hash).await {
                return Ok(resp);
            }
            // UPDATE thua race: báo version hiện tại để client tải lại.
            match fetch_scoped(db, actor, id).await? {
                Some(now) => Ok(Response::from_json(&json!({
                    "error": {
                        "code": "VERSION_CONFLICT",
                        "message": "Phúc khảo đã được cập nhật ở nơi khác; tải lại trước khi xử lí.",
                        "current_version": now.version,
                        "current_status": now.status,
                    }
                }))?
                .with_status(409)),
                None => not_found(),
            }
        }
        Err(e) => {
            if let Ok(Some(resp)) = check_idem(db, actor, idem, &hash).await {
                return Ok(resp);
            }
            map_db_error(&e.to_string())
        }
    }
}

async fn detail(db: &D1Database, actor: &Actor, id: i64) -> Result<Response> {
    let Some(row) = fetch_scoped(db, actor, id).await? else {
        return not_found();
    };
    let audit = db
        .prepare(
            "SELECT seq, actor_email, actor_role, event, from_status, to_status, \
             detail, version, created_at FROM appeal_audit \
             WHERE appeal_id = ?1 ORDER BY seq",
        )
        .bind(&[num(id)])?
        .all()
        .await?
        .results::<Value>()?;
    let mut data = row.to_json();
    if let Some(obj) = data.as_object_mut() {
        obj.insert("audit".into(), json!(audit));
    }
    Ok(Response::from_json(&json!({"data": data}))?.with_status(200))
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    actor: Option<Actor>,
) -> Option<Result<Response>> {
    let url = req.url().ok()?;
    let path = url.path().to_string();
    if path != "/api/appeals" && !path.starts_with("/api/appeals/") {
        return None;
    }
    Some(handle_inner(req, env, actor, &url, &path).await)
}

async fn handle_inner(
    req: &mut Request,
    env: &Env,
    actor: Option<Actor>,
    url: &Url,
    path: &str,
) -> Result<Response> {
    // Phúc khảo luôn cần đăng nhập thật, kể cả khi demo tắt AUTH_REQUIRED.
    let Some(actor) = actor else {
        return err("UNAUTHENTICATED", "Cần đăng nhập để dùng phúc khảo.", 401);
    };
    if !matches!(
        actor.role.as_str(),
        "admin" | "teacher" | "homeroom" | "student" | "parent"
    ) {
        return err("FORBIDDEN", "Vai trò không có quyền phúc khảo.", 403);
    }
    let db = env.d1("DB")?;
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (req.method(), seg.as_slice()) {
        (Method::Get, ["api", "appeals"]) => list_appeals(&db, &actor, url).await,
        (Method::Get, ["api", "appeals", "options"]) => options(&db, &actor).await,
        (Method::Get, ["api", "appeals", id]) => match id.parse::<i64>() {
            Ok(id) if id > 0 => detail(&db, &actor, id).await,
            _ => not_found(),
        },
        (Method::Post, ["api", "appeals"]) | (Method::Patch, ["api", "appeals", _]) => {
            let ctype = req
                .headers()
                .get("content-type")
                .ok()
                .flatten()
                .unwrap_or_default();
            if !ctype.contains("application/json") {
                return err("UNSUPPORTED_MEDIA_TYPE", "Cần application/json.", 415);
            }
            let idem = req
                .headers()
                .get("Idempotency-Key")
                .ok()
                .flatten()
                .unwrap_or_default();
            if !valid_idem_key(&idem) {
                return invalid("Thiếu hoặc sai Idempotency-Key.");
            }
            let text = req.text().await?;
            if text.len() > 16 * 1024 {
                return err("BODY_TOO_LARGE", "JSON vượt 16 KiB.", 413);
            }
            let body: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => return invalid("JSON không hợp lệ."),
            };
            if req.method() == Method::Post {
                create_appeal(&db, &actor, &idem, &body).await
            } else {
                match seg[2].parse::<i64>() {
                    Ok(id) if id > 0 => transition_appeal(&db, &actor, id, &idem, &body).await,
                    _ => not_found(),
                }
            }
        }
        _ => err("METHOD_NOT_ALLOWED", "Chỉ GET/POST/PATCH phúc khảo.", 405),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_matrix() {
        assert!(valid_transition("pending", "reviewing"));
        assert!(valid_transition("pending", "cancelled"));
        assert!(valid_transition("reviewing", "accepted"));
        assert!(valid_transition("reviewing", "rejected"));
        assert!(valid_transition("reviewing", "cancelled"));
        for from in ["accepted", "rejected", "cancelled"] {
            for to in ["pending", "reviewing", "accepted", "rejected", "cancelled"] {
                assert!(!valid_transition(from, to));
            }
        }
        assert!(!valid_transition("pending", "accepted"));
        assert!(!valid_transition("pending", "pending"));
    }

    #[test]
    fn placeholders_numbered_in_order() {
        assert_eq!(
            number_placeholders("WHERE a=? AND b=? AND c=?"),
            "WHERE a=?1 AND b=?2 AND c=?3"
        );
    }
}
