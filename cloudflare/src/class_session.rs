//! Điểm danh theo tiết + Sổ đầu bài dùng chung dữ liệu, tích hợp từ module
//! ChatGPT Dot bàn giao 24/12/2026 (viết lại Rust, không chép TypeScript).
//!
//! Một session = một lớp + ngày + tiết (`UNIQUE(class_id,lesson_date,period)`).
//! Tạo tiết chụp roster hiện tại của lớp (1-100 em, chỉ id + trạng thái);
//! sĩ số/vắng suy ra từ marks, không nhập tay. Nháp -> chốt khi có tên bài
//! và mọi em đã đánh dấu; sửa/hủy/mở lại đều thêm revision bất biến kèm lý do
//! (revision chính là audit), không hard delete. POST bắt buộc
//! Idempotency-Key; sửa/chốt/hủy/mở lại bắt buộc expected_version.
//! RBAC: admin toàn bộ; teacher/homeroom chỉ lớp trong `user_classes`;
//! ngoài phạm vi trả 404. Roster lịch sử theo ngày chưa có ở lõi: tiết ngày
//! cũ chụp roster hiện tại, cần quy trình quản trị riêng nếu lớp đã đổi.

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use wasm_bindgen::JsValue;
use worker::*;

pub struct Actor {
    pub email: String,
    pub user_id: i64,
    pub role: String,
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
        "Không thấy tiết học trong phạm vi của bạn.",
        404,
    )
}

fn num(n: i64) -> JsValue {
    JsValue::from_f64(n as f64)
}

fn opt_num(n: Option<i64>) -> JsValue {
    n.map(num).unwrap_or(JsValue::NULL)
}

fn request_hash(canonical: &str) -> String {
    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn new_session_id() -> String {
    let ms = js_sys::Date::now() as u64;
    let r1 = (js_sys::Math::random() * 1e15) as u64;
    let r2 = (js_sys::Math::random() * 1e15) as u64;
    format!("cs-{ms:x}-{r1:x}-{r2:x}")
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

/// Ngày YYYY-MM-DD hợp lệ thật (kể cả năm nhuận); trả số ngày từ 1970-01-01.
pub fn parse_date(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let part = |a: usize, n: usize| -> Option<i64> {
        s.get(a..a + n)?
            .parse::<i64>()
            .ok()
            .filter(|_| s[a..a + n].bytes().all(|c| c.is_ascii_digit()))
    };
    let (y, m, d) = (part(0, 4)?, part(5, 2)?, part(8, 2)?);
    if !(1..=12).contains(&m) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > dim[(m - 1) as usize] {
        return None;
    }
    // Thuật toán days_from_civil (Howard Hinnant).
    let yy = if m <= 2 { y - 1 } else { y };
    let era = if yy >= 0 { yy } else { yy - 399 } / 400;
    let yoe = yy - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn valid_mark_status(s: &str) -> bool {
    matches!(
        s,
        "unmarked" | "present" | "late" | "excused_absent" | "unexcused_absent"
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub student_id: i64,
    pub status: String,
    pub note: String,
}

pub fn counts(marks: &[Mark]) -> Value {
    let n = |s: &str| marks.iter().filter(|m| m.status == s).count() as i64;
    let (present, late) = (n("present"), n("late"));
    let (excused, unexcused) = (n("excused_absent"), n("unexcused_absent"));
    json!({
        "roster_size": marks.len(),
        "unmarked": n("unmarked"),
        "present": present,
        "late": late,
        "excused_absent": excused,
        "unexcused_absent": unexcused,
        "attended": present + late,
        "absent": excused + unexcused,
        "marked": present + late + excused + unexcused,
    })
}

fn marks_json(marks: &[Mark]) -> String {
    let arr: Vec<Value> = marks
        .iter()
        .map(|m| json!({"student_id": m.student_id, "status": m.status, "note": m.note}))
        .collect();
    Value::Array(arr).to_string()
}

fn parse_marks_json(text: &str) -> Vec<Mark> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|v| {
            Some(Mark {
                student_id: v.get("student_id")?.as_i64()?,
                status: v.get("status")?.as_str()?.to_string(),
                note: v
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

/// Đọc marks từ body: mảng {student_id, status, note?}, không trùng id.
fn read_marks(v: Option<&Value>) -> Option<Vec<Mark>> {
    let items = v?.as_array()?;
    if items.len() > 100 {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let obj = item.as_object()?;
        if obj
            .keys()
            .any(|k| !matches!(k.as_str(), "student_id" | "status" | "note"))
        {
            return None;
        }
        let student_id = obj.get("student_id")?.as_i64().filter(|n| *n > 0)?;
        let status = obj.get("status")?.as_str()?;
        if !valid_mark_status(status) || !seen.insert(student_id) {
            return None;
        }
        let note = match obj.get("note") {
            None | Some(Value::Null) => String::new(),
            Some(n) => valid_text(Some(n), 0, 300)?,
        };
        out.push(Mark {
            student_id,
            status: status.to_string(),
            note,
        });
    }
    out.sort_by_key(|m| m.student_id);
    Some(out)
}

fn reject_unknown(body: &Value, allowed: &[&str]) -> bool {
    body.as_object()
        .map(|o| o.keys().any(|k| !allowed.contains(&k.as_str())))
        .unwrap_or(true)
}

#[derive(Deserialize, Clone)]
struct RevisionRow {
    id: String,
    class_id: i64,
    lesson_date: String,
    period: i64,
    version: i64,
    action: String,
    status: String,
    subject: String,
    lesson: String,
    comment: String,
    marks_json: String,
    reason: String,
    actor_email: String,
    actor_role: String,
    created_at: String,
}

impl RevisionRow {
    fn marks(&self) -> Vec<Mark> {
        parse_marks_json(&self.marks_json)
    }
    fn to_json(&self, with_marks: bool) -> Value {
        let marks = self.marks();
        let mut v = json!({
            "id": self.id,
            "class_id": self.class_id,
            "lesson_date": self.lesson_date,
            "period": self.period,
            "version": self.version,
            "action": self.action,
            "status": self.status,
            "subject": self.subject,
            "lesson": self.lesson,
            "comment": self.comment,
            "counts": counts(&marks),
            "reason": self.reason,
            "actor_email": self.actor_email,
            "actor_role": self.actor_role,
            "created_at": self.created_at,
        });
        if with_marks {
            v["marks"] = json!(marks
                .iter()
                .map(|m| json!({"student_id": m.student_id, "status": m.status, "note": m.note}))
                .collect::<Vec<_>>());
        }
        v
    }
}

const CURRENT_SELECT: &str = "SELECT id, class_id, lesson_date, period, version, \
    action, status, subject, lesson, comment, marks_json, reason, \
    actor_email, actor_role, created_at FROM ktcs_current";
const REVISION_SELECT: &str = "SELECT s.id, s.class_id, s.lesson_date, s.period, \
    r.version, r.action, r.status, r.subject, r.lesson, r.comment, \
    r.marks_json, r.reason, r.actor_email, r.actor_role, r.created_at \
    FROM ktcs_revisions r JOIN ktcs_sessions s ON s.id = r.session_id";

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

async fn roster(db: &D1Database, class_id: i64) -> Result<Vec<i64>> {
    #[derive(Deserialize)]
    struct R {
        id: i64,
    }
    let rows = db
        .prepare(
            "SELECT s.id FROM students s JOIN classes c ON c.id = s.class_id \
             WHERE s.class_id = ?1 AND s.deleted_at IS NULL \
               AND c.deleted_at IS NULL ORDER BY s.id LIMIT 101",
        )
        .bind(&[num(class_id)])?
        .all()
        .await?
        .results::<R>()?;
    Ok(rows.into_iter().map(|r| r.id).collect())
}

async fn fetch_current(
    db: &D1Database,
    class_id: i64,
    session_id: &str,
) -> Result<Option<RevisionRow>> {
    db.prepare(format!("{CURRENT_SELECT} WHERE class_id = ?1 AND id = ?2"))
        .bind(&[num(class_id), JsValue::from_str(session_id)])?
        .first::<RevisionRow>(None)
        .await
}

#[derive(Deserialize)]
struct IdemRow {
    request_hash: String,
    session_id: String,
    version: i64,
}

async fn lookup_idem(db: &D1Database, actor: &Actor, key: &str) -> Result<Option<IdemRow>> {
    db.prepare(
        "SELECT request_hash, session_id, version FROM ktcs_revisions \
         WHERE actor_email = ?1 AND idem_key = ?2",
    )
    .bind(&[JsValue::from_str(&actor.email), JsValue::from_str(key)])?
    .first::<IdemRow>(None)
    .await
}

/// Replay trả đúng revision ban đầu (kể cả đã có revision mới), HTTP 200.
async fn check_idem(
    db: &D1Database,
    actor: &Actor,
    key: &str,
    hash: &str,
) -> Result<Option<Response>> {
    let Some(prev) = lookup_idem(db, actor, key).await? else {
        return Ok(None);
    };
    if prev.request_hash != hash {
        return Ok(Some(err(
            "IDEMPOTENCY_CONFLICT",
            "Idempotency-Key đã dùng cho nội dung khác.",
            409,
        )?));
    }
    let row = db
        .prepare(format!(
            "{REVISION_SELECT} WHERE r.session_id = ?1 AND r.version = ?2"
        ))
        .bind(&[JsValue::from_str(&prev.session_id), num(prev.version)])?
        .first::<RevisionRow>(None)
        .await?;
    match row {
        Some(row) => Ok(Some(
            Response::from_json(&json!({"data": row.to_json(true), "replayed": true}))?
                .with_status(200),
        )),
        None => Ok(Some(err(
            "TEMPORARILY_UNAVAILABLE",
            "Chưa đọc lại được bản ghi; thử lại cùng Idempotency-Key.",
            503,
        )?)),
    }
}

fn map_db_error(message: &str) -> Result<Response> {
    for (needle, code, text, status) in [
        (
            "KTCS_STALE_VERSION",
            "STALE_VERSION",
            "Tiết đã được thay đổi. Tải lại phiên bản mới.",
            409,
        ),
        (
            "KTCS_STATE",
            "INVALID_STATE",
            "Thao tác không được phép ở trạng thái hiện tại.",
            409,
        ),
        (
            "KTCS_INCOMPLETE",
            "INCOMPLETE",
            "Chưa đủ tên bài hoặc còn học sinh chưa đánh dấu để chốt.",
            409,
        ),
        (
            "KTCS_ROSTER_CHANGED",
            "ROSTER_MISMATCH",
            "Danh sách học sinh của tiết không được thay đổi khi sửa.",
            409,
        ),
        (
            "KTCS_DUPLICATE_STUDENT",
            "ROSTER_MISMATCH",
            "Marks trùng học sinh.",
            409,
        ),
        ("KTCS_MARKS", "INVALID_INPUT", "Marks không hợp lệ.", 400),
        (
            "UNIQUE constraint failed: ktcs_sessions",
            "SLOT_EXISTS",
            "Lớp đã có tiết này trong ngày; mở tiết đã tạo để sửa.",
            409,
        ),
    ] {
        if message.contains(needle) {
            return err(code, text, status);
        }
    }
    err(
        "TEMPORARILY_UNAVAILABLE",
        "Chưa ghi được tiết học; thử lại cùng Idempotency-Key.",
        503,
    )
}

struct RevisionIn<'a> {
    session_id: &'a str,
    version: i64,
    action: &'a str,
    status: &'a str,
    subject: &'a str,
    lesson: &'a str,
    comment: &'a str,
    marks: &'a [Mark],
    reason: &'a str,
}

fn revision_stmt(
    db: &D1Database,
    actor: &Actor,
    idem: &str,
    hash: &str,
    r: &RevisionIn,
) -> Result<D1PreparedStatement> {
    db.prepare(
        "INSERT INTO ktcs_revisions(session_id, version, action, status, subject, \
         lesson, comment, marks_json, reason, actor_user_id, actor_email, \
         actor_role, idem_key, request_hash) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )
    .bind(&[
        JsValue::from_str(r.session_id),
        num(r.version),
        JsValue::from_str(r.action),
        JsValue::from_str(r.status),
        JsValue::from_str(r.subject),
        JsValue::from_str(r.lesson),
        JsValue::from_str(r.comment),
        JsValue::from_str(&marks_json(r.marks)),
        JsValue::from_str(r.reason),
        opt_num(if actor.user_id > 0 {
            Some(actor.user_id)
        } else {
            None
        }),
        JsValue::from_str(&actor.email),
        JsValue::from_str(&actor.role),
        JsValue::from_str(idem),
        JsValue::from_str(hash),
    ])
}

async fn finish_write(
    db: &D1Database,
    actor: &Actor,
    idem: &str,
    hash: &str,
    class_id: i64,
    session_id: &str,
    batch: Result<Vec<D1Result>>,
) -> Result<Response> {
    match batch {
        Ok(_) => match fetch_current(db, class_id, session_id).await? {
            Some(row) => Ok(Response::from_json(
                &json!({"data": row.to_json(true), "replayed": false}),
            )?
            .with_status(201)),
            None => err(
                "TEMPORARILY_UNAVAILABLE",
                "Đã ghi nhưng chưa đọc lại được; thử lại cùng Idempotency-Key.",
                503,
            ),
        },
        Err(e) => {
            if let Ok(Some(resp)) = check_idem(db, actor, idem, hash).await {
                return Ok(resp);
            }
            map_db_error(&e.to_string())
        }
    }
}

async fn create_session(
    db: &D1Database,
    actor: &Actor,
    class_id: i64,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    if reject_unknown(
        body,
        &[
            "lesson_date",
            "period",
            "subject",
            "lesson",
            "comment",
            "marks",
        ],
    ) {
        return invalid("Trường dữ liệu không hợp lệ.");
    }
    let lesson_date = body
        .get("lesson_date")
        .and_then(Value::as_str)
        .unwrap_or("");
    let period = body.get("period").and_then(Value::as_i64).unwrap_or(0);
    let (Some(_), Some(subject)) = (
        parse_date(lesson_date),
        valid_text(body.get("subject"), 1, 120),
    ) else {
        return invalid("Cần lesson_date YYYY-MM-DD hợp lệ và subject 1-120 kí tự.");
    };
    if !(1..=20).contains(&period) {
        return invalid("period phải là số nguyên 1-20, đánh số thống nhất cả ngày.");
    }
    let lesson = match body.get("lesson") {
        None | Some(Value::Null) => String::new(),
        Some(v) => match valid_text(Some(v), 0, 500) {
            Some(s) => s,
            None => return invalid("lesson tối đa 500 kí tự."),
        },
    };
    let comment = match body.get("comment") {
        None | Some(Value::Null) => String::new(),
        Some(v) => match valid_text(Some(v), 0, 1000) {
            Some(s) => s,
            None => return invalid("comment tối đa 1000 kí tự."),
        },
    };
    let given = match body.get("marks") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => match read_marks(Some(v)) {
            Some(m) => m,
            None => return invalid("marks không hợp lệ hoặc trùng học sinh."),
        },
    };

    let roster_ids = roster(db, class_id).await?;
    if roster_ids.is_empty() || roster_ids.len() > 100 {
        return err(
            "ROSTER_UNAVAILABLE",
            "Danh sách lớp rỗng hoặc vượt 100 học sinh; chưa tạo tiết.",
            409,
        );
    }
    let roster_set: std::collections::HashSet<i64> = roster_ids.iter().cloned().collect();
    if given.iter().any(|m| !roster_set.contains(&m.student_id)) {
        return err("ROSTER_MISMATCH", "Marks có học sinh không thuộc lớp.", 409);
    }
    // Chụp đủ roster; em chưa gửi mark là unmarked, không mặc định có mặt.
    let given_map: std::collections::HashMap<i64, &Mark> =
        given.iter().map(|m| (m.student_id, m)).collect();
    let marks: Vec<Mark> = roster_ids
        .iter()
        .map(|id| match given_map.get(id) {
            Some(m) => (*m).clone(),
            None => Mark {
                student_id: *id,
                status: "unmarked".into(),
                note: String::new(),
            },
        })
        .collect();

    let canonical = format!(
        "class-session:create|{class_id}|{lesson_date}|{period}|{subject}|{lesson}|{comment}|{}",
        marks_json(&marks)
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }

    let session_id = new_session_id();
    let stmts = vec![
        db.prepare(
            "INSERT INTO ktcs_sessions(id, class_id, lesson_date, period) \
             VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(&[
            JsValue::from_str(&session_id),
            num(class_id),
            JsValue::from_str(lesson_date),
            num(period),
        ])?,
        revision_stmt(
            db,
            actor,
            idem,
            &hash,
            &RevisionIn {
                session_id: &session_id,
                version: 1,
                action: "create",
                status: "draft",
                subject: &subject,
                lesson: &lesson,
                comment: &comment,
                marks: &marks,
                reason: "",
            },
        )?,
    ];
    finish_write(
        db,
        actor,
        idem,
        &hash,
        class_id,
        &session_id,
        db.batch(stmts).await,
    )
    .await
}

async fn mutate_session(
    db: &D1Database,
    actor: &Actor,
    class_id: i64,
    session_id: &str,
    action: &str,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    let allowed: &[&str] = if action == "edit" {
        &[
            "expected_version",
            "reason",
            "subject",
            "lesson",
            "comment",
            "marks",
        ]
    } else {
        &["expected_version", "reason"]
    };
    if reject_unknown(body, allowed) {
        return invalid("Trường dữ liệu không hợp lệ.");
    }
    let Some(expected_version) = body
        .get("expected_version")
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
    else {
        return invalid("Cần expected_version để chống ghi đè.");
    };
    let reason = match body.get("reason") {
        None | Some(Value::Null) => String::new(),
        Some(v) => match valid_text(Some(v), 0, 500) {
            Some(s) => s,
            None => return invalid("reason tối đa 500 kí tự."),
        },
    };
    if action != "finalize" && reason.is_empty() {
        return invalid("Sửa/hủy/mở lại tiết phải ghi lý do.");
    }

    let Some(current) = fetch_current(db, class_id, session_id).await? else {
        return not_found();
    };

    // Nội dung revision mới theo từng hành động; chốt/hủy/mở lại giữ nguyên
    // subject/lesson/comment/marks (trigger cũng kiểm tra điều này).
    let (status, subject, lesson, comment, marks) = match action {
        "edit" => {
            let (Some(subject), Some(lesson), Some(comment), Some(marks)) = (
                valid_text(body.get("subject"), 1, 120),
                valid_text(body.get("lesson"), 0, 500),
                valid_text(body.get("comment"), 0, 1000),
                read_marks(body.get("marks")),
            ) else {
                return invalid("Sửa tiết cần đủ subject, lesson, comment và marks đầy đủ roster.");
            };
            let old_ids: std::collections::HashSet<i64> =
                current.marks().iter().map(|m| m.student_id).collect();
            let new_ids: std::collections::HashSet<i64> =
                marks.iter().map(|m| m.student_id).collect();
            if old_ids != new_ids {
                return err(
                    "ROSTER_MISMATCH",
                    "Marks sửa phải đủ đúng roster đã chụp khi tạo tiết.",
                    409,
                );
            }
            if current.status == "finalized"
                && (lesson.is_empty() || marks.iter().any(|m| m.status == "unmarked"))
            {
                return err(
                    "INCOMPLETE",
                    "Tiết đã chốt không được để trống tên bài hoặc học sinh chưa đánh dấu.",
                    409,
                );
            }
            (current.status.clone(), subject, lesson, comment, marks)
        }
        "finalize" => {
            if current.lesson.trim().is_empty()
                || current.marks().iter().any(|m| m.status == "unmarked")
            {
                return err(
                    "INCOMPLETE",
                    "Chưa đủ tên bài hoặc còn học sinh chưa đánh dấu để chốt.",
                    409,
                );
            }
            (
                "finalized".into(),
                current.subject.clone(),
                current.lesson.clone(),
                current.comment.clone(),
                current.marks(),
            )
        }
        "cancel" => (
            "cancelled".into(),
            current.subject.clone(),
            current.lesson.clone(),
            current.comment.clone(),
            current.marks(),
        ),
        "reopen" => (
            "draft".into(),
            current.subject.clone(),
            current.lesson.clone(),
            current.comment.clone(),
            current.marks(),
        ),
        _ => return not_found(),
    };

    let canonical = format!(
        "class-session:{action}|{class_id}|{session_id}|{expected_version}|{reason}|{subject}|{lesson}|{comment}|{}",
        marks_json(&marks)
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }
    if current.version != expected_version {
        return Ok(Response::from_json(&json!({
            "error": {
                "code": "STALE_VERSION",
                "message": "Tiết đã được thay đổi. Tải lại phiên bản mới.",
                "current_version": current.version,
                "current_status": current.status,
            }
        }))?
        .with_status(409));
    }
    let transition_ok = match action {
        "edit" => matches!(current.status.as_str(), "draft" | "finalized"),
        "finalize" => current.status == "draft",
        "cancel" => matches!(current.status.as_str(), "draft" | "finalized"),
        "reopen" => current.status == "cancelled",
        _ => false,
    };
    if !transition_ok {
        return err(
            "INVALID_STATE",
            "Thao tác không được phép ở trạng thái hiện tại.",
            409,
        );
    }

    let stmts = vec![revision_stmt(
        db,
        actor,
        idem,
        &hash,
        &RevisionIn {
            session_id,
            version: expected_version + 1,
            action,
            status: &status,
            subject: &subject,
            lesson: &lesson,
            comment: &comment,
            marks: &marks,
            reason: &reason,
        },
    )?];
    finish_write(
        db,
        actor,
        idem,
        &hash,
        class_id,
        session_id,
        db.batch(stmts).await,
    )
    .await
}

fn query_map(url: &Url) -> std::collections::HashMap<String, String> {
    url.query_pairs().into_owned().collect()
}

fn date_range(q: &std::collections::HashMap<String, String>) -> Option<(String, String)> {
    let from = q.get("from")?.clone();
    let to = q.get("to")?.clone();
    let (f, t) = (parse_date(&from)?, parse_date(&to)?);
    if f > t || t - f > 370 {
        return None;
    }
    Some((from, to))
}

fn page_limit(q: &std::collections::HashMap<String, String>) -> Option<i64> {
    match q.get("limit") {
        None => Some(20),
        Some(raw) => raw.parse::<i64>().ok().filter(|n| (1..=50).contains(n)),
    }
}

async fn list_sessions(db: &D1Database, class_id: i64, url: &Url) -> Result<Response> {
    let q = query_map(url);
    if q.keys()
        .any(|k| !matches!(k.as_str(), "from" | "to" | "status" | "after" | "limit"))
    {
        return invalid("Query không hợp lệ.");
    }
    let Some((from, to)) = date_range(&q) else {
        return invalid("Cần from/to YYYY-MM-DD, from <= to, tối đa 370 ngày.");
    };
    let Some(limit) = page_limit(&q) else {
        return invalid("limit phải là 1-50.");
    };
    let mut sql =
        format!("{CURRENT_SELECT} WHERE class_id = ?1 AND lesson_date >= ?2 AND lesson_date <= ?3");
    let mut binds = vec![
        num(class_id),
        JsValue::from_str(&from),
        JsValue::from_str(&to),
    ];
    if let Some(status) = q.get("status") {
        if !matches!(status.as_str(), "draft" | "finalized" | "cancelled") {
            return invalid("status phải là draft/finalized/cancelled.");
        }
        binds.push(JsValue::from_str(status));
        sql.push_str(&format!(" AND status = ?{}", binds.len()));
    }
    if let Some(after) = q.get("after") {
        let Some((date, period_raw)) = after.split_once(':') else {
            return invalid("after phải dạng YYYY-MM-DD:period.");
        };
        let (Some(_), Ok(period)) = (parse_date(date), period_raw.parse::<i64>()) else {
            return invalid("after phải dạng YYYY-MM-DD:period.");
        };
        binds.push(JsValue::from_str(date));
        binds.push(num(period));
        sql.push_str(&format!(
            " AND (lesson_date > ?{} OR (lesson_date = ?{} AND period > ?{}))",
            binds.len() - 1,
            binds.len() - 1,
            binds.len()
        ));
    }
    binds.push(num(limit + 1));
    sql.push_str(&format!(
        " ORDER BY lesson_date, period LIMIT ?{}",
        binds.len()
    ));
    let rows = db
        .prepare(sql)
        .bind(&binds)?
        .all()
        .await?
        .results::<RevisionRow>()?;
    let has_more = rows.len() as i64 > limit;
    let page: Vec<&RevisionRow> = rows.iter().take(limit as usize).collect();
    let next_after = if has_more {
        page.last()
            .map(|r| json!(format!("{}:{}", r.lesson_date, r.period)))
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    Ok(Response::from_json(&json!({
        "data": page.iter().map(|r| r.to_json(false)).collect::<Vec<_>>(),
        "next_after": next_after,
    }))?
    .with_status(200))
}

async fn history(db: &D1Database, class_id: i64, session_id: &str, url: &Url) -> Result<Response> {
    if fetch_current(db, class_id, session_id).await?.is_none() {
        return not_found();
    }
    let q = query_map(url);
    if q.keys().any(|k| !matches!(k.as_str(), "after" | "limit")) {
        return invalid("Query không hợp lệ.");
    }
    let after = match q.get("after") {
        None => 0,
        Some(raw) => match raw.parse::<i64>() {
            Ok(n) if n >= 0 => n,
            _ => return invalid("after là số phiên bản >= 0."),
        },
    };
    let Some(limit) = page_limit(&q) else {
        return invalid("limit phải là 1-50.");
    };
    let rows = db
        .prepare(format!(
            "{REVISION_SELECT} WHERE s.class_id = ?1 AND r.session_id = ?2 \
             AND r.version > ?3 ORDER BY r.version LIMIT ?4"
        ))
        .bind(&[
            num(class_id),
            JsValue::from_str(session_id),
            num(after),
            num(limit + 1),
        ])?
        .all()
        .await?
        .results::<RevisionRow>()?;
    let has_more = rows.len() as i64 > limit;
    let page: Vec<&RevisionRow> = rows.iter().take(limit as usize).collect();
    let next_after = if has_more {
        page.last().map(|r| json!(r.version)).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    Ok(Response::from_json(&json!({
        "data": page.iter().map(|r| r.to_json(true)).collect::<Vec<_>>(),
        "next_after": next_after,
    }))?
    .with_status(200))
}

async fn summary(db: &D1Database, class_id: i64, url: &Url) -> Result<Response> {
    let q = query_map(url);
    if q.keys()
        .any(|k| !matches!(k.as_str(), "from" | "to" | "student_id"))
    {
        return invalid("Query không hợp lệ.");
    }
    let Some((from, to)) = date_range(&q) else {
        return invalid("Cần from/to YYYY-MM-DD, from <= to, tối đa 370 ngày.");
    };
    let student_id = match q.get("student_id") {
        None => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(n) if n > 0 => Some(n),
            _ => return invalid("student_id không hợp lệ."),
        },
    };
    #[derive(Deserialize)]
    struct S {
        finalized_sessions: i64,
        draft_sessions: i64,
        cancelled_sessions: i64,
        expected_marks: i64,
        present: i64,
        late: i64,
        excused_absent: i64,
        unexcused_absent: i64,
        unmarked: i64,
    }
    // Chỉ tiết finalized tính vào chuyên cần; nháp/hủy đếm riêng.
    // student_id ngoài roster khoảng ngày trả 0, không xác nhận thành viên.
    let row = db
        .prepare(
            "SELECT \
             (SELECT COUNT(*) FROM ktcs_current WHERE class_id=?1 \
                AND lesson_date BETWEEN ?2 AND ?3 AND status='finalized') \
                AS finalized_sessions, \
             (SELECT COUNT(*) FROM ktcs_current WHERE class_id=?1 \
                AND lesson_date BETWEEN ?2 AND ?3 AND status='draft') \
                AS draft_sessions, \
             (SELECT COUNT(*) FROM ktcs_current WHERE class_id=?1 \
                AND lesson_date BETWEEN ?2 AND ?3 AND status='cancelled') \
                AS cancelled_sessions, \
             COUNT(*) AS expected_marks, \
             COALESCE(SUM(attendance_status='present'),0) AS present, \
             COALESCE(SUM(attendance_status='late'),0) AS late, \
             COALESCE(SUM(attendance_status='excused_absent'),0) AS excused_absent, \
             COALESCE(SUM(attendance_status='unexcused_absent'),0) AS unexcused_absent, \
             COALESCE(SUM(attendance_status='unmarked'),0) AS unmarked \
             FROM ktcs_current_marks \
             WHERE class_id=?1 AND lesson_date BETWEEN ?2 AND ?3 \
               AND session_status='finalized' \
               AND (?4 IS NULL OR student_id=?4)",
        )
        .bind(&[
            num(class_id),
            JsValue::from_str(&from),
            JsValue::from_str(&to),
            opt_num(student_id),
        ])?
        .first::<S>(None)
        .await?;
    let Some(s) = row else {
        return err("TEMPORARILY_UNAVAILABLE", "Chưa tổng hợp được.", 503);
    };
    let attended = s.present + s.late;
    let absent = s.excused_absent + s.unexcused_absent;
    let rate = if s.expected_marks > 0 {
        json!(attended as f64 / s.expected_marks as f64)
    } else {
        Value::Null
    };
    Ok(Response::from_json(&json!({
        "data": {
            "class_id": class_id,
            "student_id": student_id,
            "from": from,
            "to": to,
            "finalized_sessions": s.finalized_sessions,
            "draft_sessions": s.draft_sessions,
            "cancelled_sessions": s.cancelled_sessions,
            "expected_marks": s.expected_marks,
            "present": s.present,
            "late": s.late,
            "excused_absent": s.excused_absent,
            "unexcused_absent": s.unexcused_absent,
            "unmarked": s.unmarked,
            "attended": attended,
            "absent": absent,
            "attendance_rate": rate,
        }
    }))?
    .with_status(200))
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    actor: Option<Actor>,
) -> Option<Result<Response>> {
    let url = req.url().ok()?;
    let path = url.path().to_string();
    if !path.starts_with("/api/class-session/") {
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
    // Điểm danh/sổ đầu bài luôn cần đăng nhập thật, kể cả khi demo tắt
    // AUTH_REQUIRED; học sinh/phụ huynh/thủ quỹ không có quyền module này.
    let Some(actor) = actor else {
        return err("UNAUTHENTICATED", "Cần đăng nhập để dùng điểm danh.", 401);
    };
    if !matches!(actor.role.as_str(), "admin" | "teacher" | "homeroom") {
        return err("FORBIDDEN", "Vai trò không có quyền điểm danh.", 403);
    }
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    // /api/class-session/v1/classes/{class_id}/...
    if seg.len() < 6
        || seg[0] != "api"
        || seg[1] != "class-session"
        || seg[2] != "v1"
        || seg[3] != "classes"
    {
        return not_found();
    }
    let Ok(class_id) = seg[4].parse::<i64>() else {
        return not_found();
    };
    if class_id <= 0 {
        return not_found();
    }
    let db = env.d1("DB")?;
    if !class_allowed(&db, &actor, class_id).await? {
        return not_found();
    }
    let rest = &seg[5..];
    match (req.method(), rest) {
        (Method::Get, ["sessions"]) => list_sessions(&db, class_id, url).await,
        (Method::Get, ["sessions", id]) => match fetch_current(&db, class_id, id).await? {
            Some(row) => {
                Ok(Response::from_json(&json!({"data": row.to_json(true)}))?.with_status(200))
            }
            None => not_found(),
        },
        (Method::Get, ["sessions", id, "history"]) => history(&db, class_id, id, url).await,
        (Method::Get, ["summary"]) => summary(&db, class_id, url).await,
        (Method::Post, ["sessions"])
        | (Method::Post, ["sessions", _, "edit"])
        | (Method::Post, ["sessions", _, "finalize"])
        | (Method::Post, ["sessions", _, "cancel"])
        | (Method::Post, ["sessions", _, "reopen"]) => {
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
            if text.len() > 128 * 1024 {
                return err("BODY_TOO_LARGE", "JSON vượt 128 KiB.", 413);
            }
            let body: Value = match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.is_object() => v,
                _ => return invalid("JSON không hợp lệ."),
            };
            if rest.len() == 1 {
                create_session(&db, &actor, class_id, &idem, &body).await
            } else {
                mutate_session(&db, &actor, class_id, rest[1], rest[2], &idem, &body).await
            }
        }
        _ => err(
            "METHOD_NOT_ALLOWED",
            "Endpoint điểm danh không hỗ trợ.",
            405,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_validated_with_leap_years() {
        assert!(parse_date("2026-12-24").is_some());
        assert!(parse_date("2024-02-29").is_some());
        assert!(parse_date("2026-02-29").is_none());
        assert!(parse_date("2026-13-01").is_none());
        assert!(parse_date("24/12/2026").is_none());
        assert_eq!(
            parse_date("2026-12-25").unwrap() - parse_date("2026-12-24").unwrap(),
            1
        );
    }

    #[test]
    fn counts_derive_attended_and_absent() {
        let marks = vec![
            Mark {
                student_id: 1,
                status: "present".into(),
                note: String::new(),
            },
            Mark {
                student_id: 2,
                status: "late".into(),
                note: String::new(),
            },
            Mark {
                student_id: 3,
                status: "excused_absent".into(),
                note: String::new(),
            },
            Mark {
                student_id: 4,
                status: "unmarked".into(),
                note: String::new(),
            },
        ];
        let c = counts(&marks);
        assert_eq!(c["roster_size"], 4);
        assert_eq!(c["attended"], 2);
        assert_eq!(c["absent"], 1);
        assert_eq!(c["unmarked"], 1);
    }

    #[test]
    fn marks_reject_duplicates_and_bad_status() {
        let dup = json!([
            {"student_id": 1, "status": "present"},
            {"student_id": 1, "status": "late"}
        ]);
        assert!(read_marks(Some(&dup)).is_none());
        let bad = json!([{"student_id": 1, "status": "co_mat"}]);
        assert!(read_marks(Some(&bad)).is_none());
        let ok = json!([{"student_id": 2, "status": "late", "note": "xe hong"}]);
        assert_eq!(read_marks(Some(&ok)).unwrap().len(), 1);
    }
}
