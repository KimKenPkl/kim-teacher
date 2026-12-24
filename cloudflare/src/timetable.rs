//! Thời khoá biểu + học bù + đối soát chuyên cần, theo hướng ChatGPT Dot
//! đề xuất vòng trước (viết lại Rust, không chép TypeScript). Thầy bỏ
//! 40-8-6 nên module này không chấm điểm.
//!
//! slot = tiết cố định theo thứ (2-8, 8 = Chủ nhật) + tiết (1-20), hiệu
//! lực effective_from..effective_to. occurrence = tiết theo ngày cụ thể:
//! makeup/extra/exam thêm tiết, holiday xoá tiết thường ngày đó,
//! reschedule dời tiết (replaces_date/replaces_period chỉ tiết gốc).
//! Mỗi thay đổi là revision bất biến kèm lý do (revision là audit), POST
//! bắt buộc Idempotency-Key, sửa/huỷ/mở lại bắt buộc expected_version.
//! Đối soát: sinh tiết dự kiến từ TKB + occurrence trong khoảng ngày
//! (tối đa 92 ngày), khớp với ktcs_current (điểm danh/sổ đầu bài) để ra
//! tiết thiếu/nháp/đã chốt/huỷ, tiết ngoài TKB và chuyên cần từng em
//! (chỉ tính tiết finalized thuộc dự kiến). RBAC như class-session:
//! admin toàn bộ, teacher/homeroom chỉ lớp trong user_classes, ngoài
//! phạm vi trả 404; luôn cần đăng nhập thật, không dữ liệu mẫu.

use crate::class_session::parse_date;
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
        "Không thấy thời khoá biểu trong phạm vi của bạn.",
        404,
    )
}

fn num(n: i64) -> JsValue {
    JsValue::from_f64(n as f64)
}

fn opt_num(n: Option<i64>) -> JsValue {
    n.map(num).unwrap_or(JsValue::NULL)
}

fn opt_text(s: &Option<String>) -> JsValue {
    s.as_deref().map(JsValue::from_str).unwrap_or(JsValue::NULL)
}

fn request_hash(canonical: &str) -> String {
    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn new_id(prefix: &str) -> String {
    let ms = js_sys::Date::now() as u64;
    let r1 = (js_sys::Math::random() * 1e15) as u64;
    let r2 = (js_sys::Math::random() * 1e15) as u64;
    format!("{prefix}-{ms:x}-{r1:x}-{r2:x}")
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

fn opt_text_field(body: &Value, key: &str, max: usize) -> Option<Option<String>> {
    match body.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(v) => {
            let s = valid_text(Some(v), 0, max)?;
            Some(if s.is_empty() { None } else { Some(s) })
        }
    }
}

fn opt_date_field(body: &Value, key: &str) -> Option<Option<String>> {
    match opt_text_field(body, key, 10)? {
        None => Some(None),
        Some(s) => parse_date(&s).map(|_| Some(s)),
    }
}

fn reject_unknown(body: &Value, allowed: &[&str]) -> bool {
    body.as_object()
        .map(|o| o.keys().any(|k| !allowed.contains(&k.as_str())))
        .unwrap_or(true)
}

/// Thứ kiểu Việt Nam: 2 = Thứ hai ... 7 = Thứ bảy, 8 = Chủ nhật.
/// days = số ngày từ 1970-01-01 (thứ Năm).
pub fn weekday_vn(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 2
}

/// Ngày YYYY-MM-DD từ số ngày kể từ 1970-01-01 (civil_from_days, Hinnant).
pub fn format_date(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[derive(Deserialize, Clone)]
struct ItemRow {
    id: String,
    class_id: i64,
    item_kind: String,
    weekday: Option<i64>,
    period: i64,
    lesson_date: Option<String>,
    effective_from: Option<String>,
    version: i64,
    action: String,
    status: String,
    kind: String,
    subject: String,
    room: String,
    teacher_name: String,
    effective_to: Option<String>,
    replaces_date: Option<String>,
    replaces_period: Option<i64>,
    note: String,
    reason: String,
    actor_email: String,
    actor_role: String,
    created_at: String,
}

impl ItemRow {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id, "class_id": self.class_id,
            "item_kind": self.item_kind, "weekday": self.weekday,
            "period": self.period, "lesson_date": self.lesson_date,
            "effective_from": self.effective_from,
            "effective_to": self.effective_to,
            "version": self.version, "action": self.action,
            "status": self.status, "kind": self.kind,
            "subject": self.subject, "room": self.room,
            "teacher_name": self.teacher_name,
            "replaces_date": self.replaces_date,
            "replaces_period": self.replaces_period,
            "note": self.note, "reason": self.reason,
            "actor_email": self.actor_email, "actor_role": self.actor_role,
            "created_at": self.created_at,
        })
    }
}

const CURRENT_SELECT: &str = "SELECT id, class_id, item_kind, weekday, period, \
    lesson_date, effective_from, version, action, status, kind, subject, \
    room, teacher_name, effective_to, replaces_date, replaces_period, \
    note, reason, actor_email, actor_role, created_at FROM kttt_current";
const REVISION_SELECT: &str = "SELECT i.id, i.class_id, i.item_kind, i.weekday, \
    i.period, i.lesson_date, i.effective_from, r.version, r.action, \
    r.status, r.kind, r.subject, r.room, r.teacher_name, r.effective_to, \
    r.replaces_date, r.replaces_period, r.note, r.reason, r.actor_email, \
    r.actor_role, r.created_at \
    FROM kttt_revisions r JOIN kttt_items i ON i.id = r.item_id";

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

async fn fetch_current(db: &D1Database, class_id: i64, id: &str) -> Result<Option<ItemRow>> {
    db.prepare(format!("{CURRENT_SELECT} WHERE class_id = ?1 AND id = ?2"))
        .bind(&[num(class_id), JsValue::from_str(id)])?
        .first::<ItemRow>(None)
        .await
}

async fn fetch_items(db: &D1Database, class_id: i64, item_kind: &str) -> Result<Vec<ItemRow>> {
    db.prepare(format!(
        "{CURRENT_SELECT} WHERE class_id = ?1 AND item_kind = ?2 \
         ORDER BY period, weekday, lesson_date, effective_from LIMIT 1000"
    ))
    .bind(&[num(class_id), JsValue::from_str(item_kind)])?
    .all()
    .await?
    .results::<ItemRow>()
}

#[derive(Deserialize)]
struct IdemRow {
    request_hash: String,
    item_id: String,
    version: i64,
}

/// Replay trả đúng revision ban đầu, HTTP 200; khác nội dung trả 409.
async fn check_idem(
    db: &D1Database,
    actor: &Actor,
    key: &str,
    hash: &str,
) -> Result<Option<Response>> {
    let prev = db
        .prepare(
            "SELECT request_hash, item_id, version FROM kttt_revisions \
             WHERE actor_email = ?1 AND idem_key = ?2",
        )
        .bind(&[JsValue::from_str(&actor.email), JsValue::from_str(key)])?
        .first::<IdemRow>(None)
        .await?;
    let Some(prev) = prev else {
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
            "{REVISION_SELECT} WHERE r.item_id = ?1 AND r.version = ?2"
        ))
        .bind(&[JsValue::from_str(&prev.item_id), num(prev.version)])?
        .first::<ItemRow>(None)
        .await?;
    match row {
        Some(row) => Ok(Some(
            Response::from_json(&json!({"data": row.to_json(), "replayed": true}))?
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
            "KTTT_STALE_VERSION",
            "STALE_VERSION",
            "Tiết đã được thay đổi. Tải lại phiên bản mới.",
            409,
        ),
        (
            "KTTT_STATE",
            "INVALID_STATE",
            "Thao tác không được phép ở trạng thái hiện tại.",
            409,
        ),
        (
            "kttt_items.class_id, kttt_items.weekday",
            "SLOT_EXISTS",
            "Lớp đã có tiết cố định này từ ngày hiệu lực đó; mở tiết đã tạo để sửa.",
            409,
        ),
        (
            "kttt_items.class_id, kttt_items.lesson_date",
            "SLOT_EXISTS",
            "Ngày này đã có tiết học bù/nghỉ/đổi tiết; mở bản ghi đã tạo để sửa.",
            409,
        ),
    ] {
        if message.contains(needle) {
            return err(code, text, status);
        }
    }
    err(
        "TEMPORARILY_UNAVAILABLE",
        "Chưa ghi được thời khoá biểu; thử lại cùng Idempotency-Key.",
        503,
    )
}

struct RevisionIn<'a> {
    item_id: &'a str,
    version: i64,
    action: &'a str,
    status: &'a str,
    kind: &'a str,
    subject: &'a str,
    room: &'a str,
    teacher_name: &'a str,
    effective_to: &'a Option<String>,
    replaces_date: &'a Option<String>,
    replaces_period: Option<i64>,
    note: &'a str,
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
        "INSERT INTO kttt_revisions(item_id, version, action, status, kind, \
         subject, room, teacher_name, effective_to, replaces_date, \
         replaces_period, note, reason, actor_user_id, actor_email, \
         actor_role, idem_key, request_hash) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, \
         ?14, ?15, ?16, ?17, ?18)",
    )
    .bind(&[
        JsValue::from_str(r.item_id),
        num(r.version),
        JsValue::from_str(r.action),
        JsValue::from_str(r.status),
        JsValue::from_str(r.kind),
        JsValue::from_str(r.subject),
        JsValue::from_str(r.room),
        JsValue::from_str(r.teacher_name),
        opt_text(r.effective_to),
        opt_text(r.replaces_date),
        opt_num(r.replaces_period),
        JsValue::from_str(r.note),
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
    item_id: &str,
    batch: Result<Vec<D1Result>>,
) -> Result<Response> {
    match batch {
        Ok(_) => match fetch_current(db, class_id, item_id).await? {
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
            if let Ok(Some(resp)) = check_idem(db, actor, idem, hash).await {
                return Ok(resp);
            }
            map_db_error(&e.to_string())
        }
    }
}

struct Fields {
    kind: String,
    subject: String,
    room: String,
    teacher_name: String,
    effective_to: Option<String>,
    replaces_date: Option<String>,
    replaces_period: Option<i64>,
    note: String,
}

fn read_fields(body: &Value, item_kind: &str) -> Option<Fields> {
    let kind = body
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or(if item_kind == "slot" { "regular" } else { "" });
    let kind_ok = if item_kind == "slot" {
        kind == "regular"
    } else {
        matches!(kind, "makeup" | "extra" | "reschedule" | "holiday" | "exam")
    };
    if !kind_ok {
        return None;
    }
    let subject_min = if kind == "holiday" { 0 } else { 1 };
    let subject = valid_text(body.get("subject"), subject_min, 120).or_else(|| {
        if subject_min == 0 {
            Some(String::new())
        } else {
            None
        }
    })?;
    let room = opt_text_field(body, "room", 60)?.unwrap_or_default();
    let teacher_name = opt_text_field(body, "teacher_name", 120)?.unwrap_or_default();
    let note = opt_text_field(body, "note", 500)?.unwrap_or_default();
    let effective_to = if item_kind == "slot" {
        opt_date_field(body, "effective_to")?
    } else {
        None
    };
    let (replaces_date, replaces_period) = if kind == "reschedule" {
        let d = opt_date_field(body, "replaces_date")??;
        let p = body
            .get("replaces_period")
            .and_then(Value::as_i64)
            .filter(|n| (1..=20).contains(n))?;
        (Some(d), Some(p))
    } else {
        (None, None)
    };
    Some(Fields {
        kind: kind.to_string(),
        subject,
        room,
        teacher_name,
        effective_to,
        replaces_date,
        replaces_period,
        note,
    })
}

fn fields_canonical(f: &Fields) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        f.kind,
        f.subject,
        f.room,
        f.teacher_name,
        f.effective_to.as_deref().unwrap_or(""),
        f.replaces_date.as_deref().unwrap_or(""),
        f.replaces_period.unwrap_or(0),
        f.note
    )
}

/// Chồng lấn hiệu lực của hai tiết cố định cùng thứ + tiết.
pub fn ranges_overlap(a_from: i64, a_to: Option<i64>, b_from: i64, b_to: Option<i64>) -> bool {
    let a_end = a_to.unwrap_or(i64::MAX);
    let b_end = b_to.unwrap_or(i64::MAX);
    a_from <= b_end && b_from <= a_end
}

async fn create_item(
    db: &D1Database,
    actor: &Actor,
    class_id: i64,
    item_kind: &str,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    let allowed: &[&str] = if item_kind == "slot" {
        &[
            "weekday",
            "period",
            "effective_from",
            "effective_to",
            "kind",
            "subject",
            "room",
            "teacher_name",
            "note",
        ]
    } else {
        &[
            "lesson_date",
            "period",
            "kind",
            "subject",
            "room",
            "teacher_name",
            "replaces_date",
            "replaces_period",
            "note",
        ]
    };
    if reject_unknown(body, allowed) {
        return invalid("Trường dữ liệu không hợp lệ.");
    }
    let period = body.get("period").and_then(Value::as_i64).unwrap_or(0);
    if !(1..=20).contains(&period) {
        return invalid("period phải là số nguyên 1-20, đánh số thống nhất cả ngày.");
    }
    let Some(f) = read_fields(body, item_kind) else {
        return invalid("kind/subject/room/teacher_name/note hoặc replaces_* không hợp lệ.");
    };
    let (weekday, lesson_date, effective_from) = if item_kind == "slot" {
        let weekday = body.get("weekday").and_then(Value::as_i64).unwrap_or(0);
        let from = body
            .get("effective_from")
            .and_then(Value::as_str)
            .unwrap_or("");
        let (Some(from_days), true) = (parse_date(from), (2..=8).contains(&weekday)) else {
            return invalid("Cần weekday 2-8 (8 = Chủ nhật) và effective_from YYYY-MM-DD.");
        };
        if let Some(to) = &f.effective_to {
            if parse_date(to).map(|t| t < from_days).unwrap_or(true) {
                return invalid("effective_to phải từ effective_from trở đi.");
            }
        }
        // Chặn chồng lấn với tiết cố định đang active cùng thứ + tiết.
        for s in fetch_items(db, class_id, "slot").await? {
            if s.status == "active" && s.weekday == Some(weekday) && s.period == period {
                let s_from = s
                    .effective_from
                    .as_deref()
                    .and_then(parse_date)
                    .unwrap_or(i64::MIN);
                let s_to = s.effective_to.as_deref().and_then(parse_date);
                let to_days = f.effective_to.as_deref().and_then(parse_date);
                if ranges_overlap(from_days, to_days, s_from, s_to) {
                    return err(
                        "SLOT_OVERLAP",
                        "Tiết cố định này chồng lấn thời gian hiệu lực với tiết đã có; sửa/huỷ tiết cũ hoặc chọn khoảng hiệu lực khác.",
                        409,
                    );
                }
            }
        }
        (Some(weekday), None, Some(from.to_string()))
    } else {
        let date = body
            .get("lesson_date")
            .and_then(Value::as_str)
            .unwrap_or("");
        if parse_date(date).is_none() {
            return invalid("Cần lesson_date YYYY-MM-DD hợp lệ.");
        }
        if f.kind == "reschedule"
            && f.replaces_date.as_deref() == Some(date)
            && f.replaces_period == Some(period)
        {
            return invalid("Tiết đổi không được trùng chính tiết gốc.");
        }
        (None, Some(date.to_string()), None)
    };

    let canonical = format!(
        "timetable:create|{class_id}|{item_kind}|{}|{period}|{}|{}|{}",
        weekday.unwrap_or(0),
        lesson_date.as_deref().unwrap_or(""),
        effective_from.as_deref().unwrap_or(""),
        fields_canonical(&f)
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }
    let item_id = new_id(if item_kind == "slot" { "tt" } else { "oc" });
    let stmts = vec![
        db.prepare(
            "INSERT INTO kttt_items(id, class_id, item_kind, weekday, period, \
             lesson_date, effective_from) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&[
            JsValue::from_str(&item_id),
            num(class_id),
            JsValue::from_str(item_kind),
            opt_num(weekday),
            num(period),
            opt_text(&lesson_date),
            opt_text(&effective_from),
        ])?,
        revision_stmt(
            db,
            actor,
            idem,
            &hash,
            &RevisionIn {
                item_id: &item_id,
                version: 1,
                action: "create",
                status: "active",
                kind: &f.kind,
                subject: &f.subject,
                room: &f.room,
                teacher_name: &f.teacher_name,
                effective_to: &f.effective_to,
                replaces_date: &f.replaces_date,
                replaces_period: f.replaces_period,
                note: &f.note,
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
        &item_id,
        db.batch(stmts).await,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn mutate_item(
    db: &D1Database,
    actor: &Actor,
    class_id: i64,
    item_kind: &str,
    item_id: &str,
    action: &str,
    idem: &str,
    body: &Value,
) -> Result<Response> {
    let allowed: &[&str] = if action == "edit" {
        &[
            "expected_version",
            "reason",
            "kind",
            "subject",
            "room",
            "teacher_name",
            "effective_to",
            "replaces_date",
            "replaces_period",
            "note",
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
    let reason = match opt_text_field(body, "reason", 500) {
        Some(r) => r.unwrap_or_default(),
        None => return invalid("reason tối đa 500 kí tự."),
    };
    if reason.is_empty() {
        return invalid("Sửa/huỷ/mở lại tiết phải ghi lý do.");
    }
    let Some(current) = fetch_current(db, class_id, item_id).await? else {
        return not_found();
    };
    if current.item_kind != item_kind {
        return not_found();
    }
    let f = if action == "edit" {
        // kind giữ nguyên; body thiếu kind thì lấy kind hiện tại.
        let mut merged = body.clone();
        if merged.get("kind").is_none() {
            merged["kind"] = json!(current.kind);
        }
        match read_fields(&merged, item_kind) {
            Some(f) if f.kind == current.kind => f,
            _ => return invalid("Nội dung sửa không hợp lệ hoặc đổi loại tiết."),
        }
    } else {
        Fields {
            kind: current.kind.clone(),
            subject: current.subject.clone(),
            room: current.room.clone(),
            teacher_name: current.teacher_name.clone(),
            effective_to: current.effective_to.clone(),
            replaces_date: current.replaces_date.clone(),
            replaces_period: current.replaces_period,
            note: current.note.clone(),
        }
    };
    if item_kind == "slot" {
        if let (Some(from), Some(to)) = (
            current.effective_from.as_deref().and_then(parse_date),
            f.effective_to.as_deref().and_then(parse_date),
        ) {
            if to < from {
                return invalid("effective_to phải từ effective_from trở đi.");
            }
        }
    }
    let status = if action == "cancel" {
        "cancelled"
    } else {
        "active"
    };
    let canonical = format!(
        "timetable:{action}|{class_id}|{item_id}|{expected_version}|{reason}|{}",
        fields_canonical(&f)
    );
    let hash = request_hash(&canonical);
    if let Some(resp) = check_idem(db, actor, idem, &hash).await? {
        return Ok(resp);
    }
    if current.version != expected_version {
        return err(
            "STALE_VERSION",
            "Tiết đã được thay đổi. Tải lại phiên bản mới.",
            409,
        );
    }
    let stmt = revision_stmt(
        db,
        actor,
        idem,
        &hash,
        &RevisionIn {
            item_id,
            version: expected_version + 1,
            action,
            status,
            kind: &f.kind,
            subject: &f.subject,
            room: &f.room,
            teacher_name: &f.teacher_name,
            effective_to: &f.effective_to,
            replaces_date: &f.replaces_date,
            replaces_period: f.replaces_period,
            note: &f.note,
            reason: &reason,
        },
    )?;
    finish_write(
        db,
        actor,
        idem,
        &hash,
        class_id,
        item_id,
        db.batch(vec![stmt]).await,
    )
    .await
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    pub date: String,
    pub period: i64,
    pub subject: String,
    pub source: String,
}

/// Sinh tiết dự kiến: TKB cố định theo thứ/hiệu lực, trừ holiday và tiết
/// gốc bị reschedule thay, cộng makeup/extra/exam/reschedule.
fn expected_sessions(
    slots: &[ItemRow],
    occurrences: &[ItemRow],
    from_days: i64,
    to_days: i64,
) -> Vec<Expected> {
    let mut map: std::collections::BTreeMap<(String, i64), Expected> = Default::default();
    for days in from_days..=to_days {
        let date = format_date(days);
        let wd = weekday_vn(days);
        for s in slots {
            if s.status != "active" || s.weekday != Some(wd) {
                continue;
            }
            let from = s
                .effective_from
                .as_deref()
                .and_then(parse_date)
                .unwrap_or(i64::MIN);
            let to = s
                .effective_to
                .as_deref()
                .and_then(parse_date)
                .unwrap_or(i64::MAX);
            if days < from || days > to {
                continue;
            }
            map.insert(
                (date.clone(), s.period),
                Expected {
                    date: date.clone(),
                    period: s.period,
                    subject: s.subject.clone(),
                    source: "regular".into(),
                },
            );
        }
    }
    for o in occurrences {
        if o.status != "active" {
            continue;
        }
        let Some(date) = o.lesson_date.clone() else {
            continue;
        };
        match o.kind.as_str() {
            "holiday" => {
                map.remove(&(date, o.period));
            }
            "reschedule" => {
                if let (Some(rd), Some(rp)) = (&o.replaces_date, o.replaces_period) {
                    map.remove(&(rd.clone(), rp));
                }
                if parse_date(&date).map(|d| (from_days..=to_days).contains(&d)) == Some(true) {
                    map.insert(
                        (date.clone(), o.period),
                        Expected {
                            date,
                            period: o.period,
                            subject: o.subject.clone(),
                            source: "reschedule".into(),
                        },
                    );
                }
            }
            "makeup" | "extra" | "exam"
                if parse_date(&date).map(|d| (from_days..=to_days).contains(&d)) == Some(true) =>
            {
                map.insert(
                    (date.clone(), o.period),
                    Expected {
                        date,
                        period: o.period,
                        subject: o.subject.clone(),
                        source: o.kind.clone(),
                    },
                );
            }
            _ => {}
        }
    }
    map.into_values().collect()
}

#[derive(Deserialize)]
struct SessionRow {
    id: String,
    lesson_date: String,
    period: i64,
    status: String,
    subject: String,
    marks_json: String,
}

fn mark_counts(marks_json: &str) -> (std::collections::HashMap<i64, String>, Value) {
    let mut by_student = std::collections::HashMap::new();
    let mut n = std::collections::HashMap::<&str, i64>::new();
    if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(marks_json) {
        for m in &items {
            if let (Some(sid), Some(st)) = (
                m.get("student_id").and_then(Value::as_i64),
                m.get("status").and_then(Value::as_str),
            ) {
                by_student.insert(sid, st.to_string());
                *n.entry(match st {
                    "present" => "present",
                    "late" => "late",
                    "excused_absent" => "excused_absent",
                    "unexcused_absent" => "unexcused_absent",
                    _ => "unmarked",
                })
                .or_default() += 1;
            }
        }
    }
    let get = |k: &str| *n.get(k).unwrap_or(&0);
    let counts = json!({
        "roster_size": by_student.len(),
        "present": get("present"), "late": get("late"),
        "excused_absent": get("excused_absent"),
        "unexcused_absent": get("unexcused_absent"),
        "unmarked": get("unmarked"),
        "attended": get("present") + get("late"),
        "absent": get("excused_absent") + get("unexcused_absent"),
    });
    (by_student, counts)
}

async fn reconciliation(db: &D1Database, class_id: i64, url: &Url) -> Result<Response> {
    let q = |k: &str| {
        url.query_pairs()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    let (from, to) = (q("from"), q("to"));
    let (Some(from_days), Some(to_days)) = (parse_date(&from), parse_date(&to)) else {
        return invalid("Cần from và to dạng YYYY-MM-DD.");
    };
    if to_days < from_days || to_days - from_days > 91 {
        return invalid("Khoảng đối soát tối đa 92 ngày và from phải trước to.");
    }
    let slots = fetch_items(db, class_id, "slot").await?;
    let occurrences = fetch_items(db, class_id, "occurrence").await?;
    let expected = expected_sessions(&slots, &occurrences, from_days, to_days);
    let sessions = db
        .prepare(
            "SELECT id, lesson_date, period, status, subject, marks_json \
             FROM ktcs_current WHERE class_id = ?1 AND lesson_date BETWEEN ?2 AND ?3 \
             ORDER BY lesson_date, period LIMIT 2000",
        )
        .bind(&[
            num(class_id),
            JsValue::from_str(&from),
            JsValue::from_str(&to),
        ])?
        .all()
        .await?
        .results::<SessionRow>()?;
    let by_slot: std::collections::HashMap<(String, i64), &SessionRow> = sessions
        .iter()
        .map(|s| ((s.lesson_date.clone(), s.period), s))
        .collect();
    let expected_keys: std::collections::HashSet<(String, i64)> = expected
        .iter()
        .map(|e| (e.date.clone(), e.period))
        .collect();

    let mut rows = Vec::new();
    let mut missing = Vec::new();
    let (mut finalized, mut draft, mut cancelled) = (0i64, 0i64, 0i64);
    let mut student_totals: std::collections::BTreeMap<i64, [i64; 5]> = Default::default();
    for e in &expected {
        let session = by_slot.get(&(e.date.clone(), e.period));
        let (state, counts) = match session {
            None => ("missing", Value::Null),
            Some(s) => {
                let (by_student, counts) = mark_counts(&s.marks_json);
                match s.status.as_str() {
                    "finalized" => {
                        finalized += 1;
                        for (sid, st) in by_student {
                            let t = student_totals.entry(sid).or_default();
                            t[0] += 1;
                            match st.as_str() {
                                "present" => t[1] += 1,
                                "late" => t[2] += 1,
                                "excused_absent" => t[3] += 1,
                                "unexcused_absent" => t[4] += 1,
                                _ => {}
                            }
                        }
                        ("finalized", counts)
                    }
                    "draft" => {
                        draft += 1;
                        ("draft", counts)
                    }
                    _ => {
                        cancelled += 1;
                        ("cancelled", counts)
                    }
                }
            }
        };
        let row = json!({
            "lesson_date": e.date, "weekday": parse_date(&e.date).map(weekday_vn),
            "period": e.period, "subject": e.subject, "source": e.source,
            "state": state,
            "session_id": session.map(|s| s.id.clone()),
            "session_subject": session.map(|s| s.subject.clone()),
            "counts": counts,
        });
        if state == "missing" {
            missing.push(row.clone());
        }
        rows.push(row);
    }
    let extra: Vec<Value> = sessions
        .iter()
        .filter(|s| !expected_keys.contains(&(s.lesson_date.clone(), s.period)))
        .map(|s| {
            let (_, counts) = mark_counts(&s.marks_json);
            json!({
                "lesson_date": s.lesson_date, "period": s.period,
                "subject": s.subject, "status": s.status,
                "session_id": s.id, "counts": counts,
            })
        })
        .collect();
    let students: Vec<Value> = student_totals
        .iter()
        .map(|(sid, t)| {
            let attended = t[1] + t[2];
            json!({
                "student_id": sid, "finalized_sessions": t[0],
                "present": t[1], "late": t[2],
                "excused_absent": t[3], "unexcused_absent": t[4],
                "attended": attended,
                "attendance_rate": if t[0] > 0 {
                    json!((attended as f64 * 10000.0 / t[0] as f64).round() / 10000.0)
                } else { Value::Null },
            })
        })
        .collect();
    let expected_n = expected.len() as i64;
    Ok(Response::from_json(&json!({
        "data": {
            "class_id": class_id, "from": from, "to": to,
            "summary": {
                "expected": expected_n, "finalized": finalized,
                "draft": draft, "cancelled_session": cancelled,
                "missing": missing.len(), "extra_sessions": extra.len(),
                "finalized_rate": if expected_n > 0 {
                    json!((finalized as f64 * 10000.0 / expected_n as f64).round() / 10000.0)
                } else { Value::Null },
            },
            "expected_sessions": rows, "missing_sessions": missing,
            "extra_sessions": extra, "students": students,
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
    if !path.starts_with("/api/timetable/") {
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
    let Some(actor) = actor else {
        return err(
            "UNAUTHENTICATED",
            "Cần đăng nhập để dùng thời khoá biểu.",
            401,
        );
    };
    if !matches!(actor.role.as_str(), "admin" | "teacher" | "homeroom") {
        return err("FORBIDDEN", "Vai trò không có quyền thời khoá biểu.", 403);
    }
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    // /api/timetable/v1/classes/{class_id}/...
    if seg.len() < 6
        || seg[0] != "api"
        || seg[1] != "timetable"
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
    let item_kind = match rest.first() {
        Some(&"slots") => "slot",
        Some(&"occurrences") => "occurrence",
        _ => "",
    };
    match (req.method(), rest) {
        (Method::Get, ["slots"]) | (Method::Get, ["occurrences"]) => {
            let rows = fetch_items(&db, class_id, item_kind).await?;
            Ok(Response::from_json(&json!({
                "data": rows.iter().map(|r| r.to_json()).collect::<Vec<_>>()
            }))?
            .with_status(200))
        }
        (Method::Get, ["slots", id]) | (Method::Get, ["occurrences", id]) => {
            match fetch_current(&db, class_id, id).await? {
                Some(row) if row.item_kind == item_kind => {
                    Ok(Response::from_json(&json!({"data": row.to_json()}))?.with_status(200))
                }
                _ => not_found(),
            }
        }
        (Method::Get, ["slots", id, "history"]) | (Method::Get, ["occurrences", id, "history"]) => {
            let rows = db
                .prepare(format!(
                    "{REVISION_SELECT} WHERE i.class_id = ?1 AND i.id = ?2 \
                     AND i.item_kind = ?3 ORDER BY r.version LIMIT 500"
                ))
                .bind(&[
                    num(class_id),
                    JsValue::from_str(id),
                    JsValue::from_str(item_kind),
                ])?
                .all()
                .await?
                .results::<ItemRow>()?;
            if rows.is_empty() {
                return not_found();
            }
            Ok(Response::from_json(&json!({
                "data": rows.iter().map(|r| r.to_json()).collect::<Vec<_>>()
            }))?
            .with_status(200))
        }
        (Method::Get, ["reconciliation"]) => reconciliation(&db, class_id, url).await,
        (Method::Post, ["slots"])
        | (Method::Post, ["occurrences"])
        | (Method::Post, ["slots", _, "edit"])
        | (Method::Post, ["slots", _, "cancel"])
        | (Method::Post, ["slots", _, "reopen"])
        | (Method::Post, ["occurrences", _, "edit"])
        | (Method::Post, ["occurrences", _, "cancel"])
        | (Method::Post, ["occurrences", _, "reopen"]) => {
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
            let body: Value = match req.json().await {
                Ok(v) => v,
                Err(_) => return invalid("Body phải là JSON object."),
            };
            if !body.is_object() {
                return invalid("Body phải là JSON object.");
            }
            match rest {
                ["slots"] | ["occurrences"] => {
                    create_item(&db, &actor, class_id, item_kind, &idem, &body).await
                }
                [_, id, action] => {
                    mutate_item(&db, &actor, class_id, item_kind, id, action, &idem, &body).await
                }
                _ => not_found(),
            }
        }
        _ => err(
            "METHOD_NOT_ALLOWED",
            "Endpoint thời khoá biểu không hỗ trợ.",
            405,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        item_kind: &str,
        weekday: Option<i64>,
        period: i64,
        lesson_date: Option<&str>,
        kind: &str,
        subject: &str,
    ) -> ItemRow {
        ItemRow {
            id: "x".into(),
            class_id: 1,
            item_kind: item_kind.into(),
            weekday,
            period,
            lesson_date: lesson_date.map(str::to_string),
            effective_from: Some("2026-12-01".into()),
            version: 1,
            action: "create".into(),
            status: "active".into(),
            kind: kind.into(),
            subject: subject.into(),
            room: String::new(),
            teacher_name: String::new(),
            effective_to: None,
            replaces_date: None,
            replaces_period: None,
            note: String::new(),
            reason: String::new(),
            actor_email: "a@b.c".into(),
            actor_role: "admin".into(),
            created_at: String::new(),
        }
    }

    #[test]
    fn weekday_and_date_roundtrip() {
        // 2026-12-24 là thứ Năm (5), 2026-12-27 Chủ nhật (8), 28 Thứ hai (2).
        assert_eq!(weekday_vn(parse_date("2026-12-24").unwrap()), 5);
        assert_eq!(weekday_vn(parse_date("2026-12-27").unwrap()), 8);
        assert_eq!(weekday_vn(parse_date("2026-12-28").unwrap()), 2);
        for d in ["2026-12-24", "2024-02-29", "2027-01-01", "1998-09-22"] {
            assert_eq!(format_date(parse_date(d).unwrap()), d);
        }
    }

    #[test]
    fn expected_applies_holiday_makeup_reschedule() {
        // Tiết cố định thứ Năm tiết 1 từ 01/12/2026.
        let slots = vec![item("slot", Some(5), 1, None, "regular", "Hoá")];
        let mut holiday = item("occurrence", None, 1, Some("2026-12-24"), "holiday", "");
        holiday.effective_from = None;
        let mut makeup = item(
            "occurrence",
            None,
            3,
            Some("2026-12-26"),
            "makeup",
            "Hoá bù",
        );
        makeup.effective_from = None;
        let mut resched = item(
            "occurrence",
            None,
            2,
            Some("2026-12-30"),
            "reschedule",
            "Hoá",
        );
        resched.effective_from = None;
        resched.replaces_date = Some("2026-12-31".into());
        resched.replaces_period = Some(1);
        let from = parse_date("2026-12-21").unwrap();
        let to = parse_date("2027-01-03").unwrap();
        let got = expected_sessions(&slots, &[holiday, makeup, resched], from, to);
        let keys: Vec<(&str, i64, &str)> = got
            .iter()
            .map(|e| (e.date.as_str(), e.period, e.source.as_str()))
            .collect();
        // 24/12 nghỉ, 26/12 bù tiết 3, 31/12 dời sang 30/12 tiết 2.
        assert_eq!(
            keys,
            vec![("2026-12-26", 3, "makeup"), ("2026-12-30", 2, "reschedule")]
        );
    }

    #[test]
    fn overlap_ranges() {
        assert!(ranges_overlap(10, None, 20, Some(30)));
        assert!(ranges_overlap(10, Some(20), 20, None));
        assert!(!ranges_overlap(10, Some(19), 20, None));
        assert!(!ranges_overlap(30, None, 10, Some(29)));
    }
}
