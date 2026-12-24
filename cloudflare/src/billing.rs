//! Sổ cái học phí/quỹ/sao kê trên D1, tích hợp từ module billing của
//! ChatGPT Dot bàn giao 24/12/2026 (viết lại Rust, không chép TypeScript).
//!
//! Nguyên tắc giữ nguyên từ Dot: append-only (không UPDATE/DELETE, sửa sai
//! bằng bút toán đảo), tiền số nguyên VND, guard số dư trong trigger SQL
//! (migration 0004), ghi nguyên tử bằng D1 batch, mọi POST bắt buộc
//! Idempotency-Key. Học phí và quỹ lớp tách biệt: thu học phí không tự
//! tăng quỹ. Không kết nối ngân hàng/cổng thanh toán, không nhận tiền thật;
//! sao kê ở đây là sao kê sổ cái nội bộ, đối soát sao kê ngân hàng vẫn ở
//! bảng bank_transactions và làm tay giai đoạn sau.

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

/// Tiền VND: số nguyên JSON 1..=1_000_000_000_000, không float/chuỗi/âm/0.
pub fn valid_amount(v: Option<&Value>) -> Option<i64> {
    let n = v?.as_i64()?;
    if (1..=1_000_000_000_000).contains(&n) {
        Some(n)
    } else {
        None
    }
}

pub fn valid_idem_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 128
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn valid_text(v: Option<&Value>, max: usize) -> Option<String> {
    let s = v?.as_str()?;
    if s.is_empty() || s.chars().count() > max || s.chars().any(|c| c.is_control()) {
        None
    } else {
        Some(s.to_string())
    }
}

/// ID học sinh nhận số nguyên (core) hoặc chuỗi giữ số 0 đầu.
fn student_id_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(n) => n.as_i64().filter(|i| *i > 0).map(|i| i.to_string()),
        Value::String(s) if !s.is_empty() && s.len() <= 128 => Some(s.clone()),
        _ => None,
    }
}

pub fn request_hash(canonical: &str) -> String {
    let digest = Sha256::digest(canonical.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_id(prefix: &str) -> String {
    let ms = js_sys::Date::now() as u64;
    let r = (js_sys::Math::random() * 1e15) as u64;
    format!("{prefix}-{ms:x}-{r:x}")
}

/// Escape ô CSV chống spreadsheet hiểu là công thức (ý từ Dot csv.ts).
pub fn csv_cell(s: &str) -> String {
    let t = s.trim_start_matches(|c: char| c.is_whitespace() || c.is_control());
    let dangerous = t.starts_with(['=', '+', '-', '@', '|', '%'])
        || t.starts_with(['\u{ff1d}', '\u{ff0b}', '\u{ff0d}', '\u{ff20}']);
    let body = if dangerous {
        format!("'{s}")
    } else {
        s.to_string()
    };
    format!("\"{}\"", body.replace('"', "\"\""))
}

#[derive(Deserialize, Clone)]
struct EntryRow {
    seq: i64,
    id: String,
    class_id: String,
    period: String,
    student_id: Option<String>,
    charge_id: Option<String>,
    kind: String,
    amount_vnd: i64,
    due_delta: i64,
    paid_delta: i64,
    fund_delta: i64,
    reverses_id: Option<String>,
    note: String,
    actor_id: String,
    actor_role: String,
    created_at: String,
}

impl EntryRow {
    fn to_json(&self) -> Value {
        json!({
            "seq": self.seq, "id": self.id, "class_id": self.class_id,
            "period": self.period, "student_id": self.student_id,
            "charge_id": self.charge_id, "kind": self.kind,
            "amount_vnd": self.amount_vnd, "due_delta": self.due_delta,
            "paid_delta": self.paid_delta, "fund_delta": self.fund_delta,
            "reverses_id": self.reverses_id, "note": self.note,
            "actor_id": self.actor_id, "actor_role": self.actor_role,
            "created_at": self.created_at,
        })
    }
}

const ENTRY_COLS: &str = "seq,id,class_id,period,student_id,charge_id,kind,amount_vnd,\
    due_delta,paid_delta,fund_delta,reverses_id,note,actor_id,actor_role,created_at";

async fn fetch_entry(db: &D1Database, id: &str) -> Result<Option<EntryRow>> {
    db.prepare(format!(
        "SELECT {ENTRY_COLS} FROM billing_entries WHERE id = ?1"
    ))
    .bind(&[JsValue::from_str(id)])?
    .first::<EntryRow>(None)
    .await
}

async fn class_allowed(env: &Env, actor: &Actor, class_id: i64) -> Result<bool> {
    match actor.role.as_str() {
        "admin" | "treasurer" => Ok(true),
        "teacher" | "homeroom" => {
            #[derive(Deserialize)]
            struct N {
                n: i64,
            }
            let db = env.d1("DB")?;
            let row = db
                .prepare(
                    "SELECT COUNT(*) AS n FROM user_classes \
                     WHERE user_id = ?1 AND class_id = ?2",
                )
                .bind(&[
                    JsValue::from_f64(actor.user_id as f64),
                    JsValue::from_f64(class_id as f64),
                ])?
                .first::<N>(None)
                .await?;
            Ok(row.map(|r| r.n).unwrap_or(0) > 0)
        }
        _ => Ok(false),
    }
}

async fn student_in_class(db: &D1Database, student_id: &str, class_id: i64) -> Result<bool> {
    #[derive(Deserialize)]
    struct N {
        n: i64,
    }
    let Ok(sid) = student_id.parse::<i64>() else {
        return Ok(false);
    };
    let row = db
        .prepare(
            "SELECT COUNT(*) AS n FROM students \
             WHERE id = ?1 AND class_id = ?2 AND deleted_at IS NULL",
        )
        .bind(&[
            JsValue::from_f64(sid as f64),
            JsValue::from_f64(class_id as f64),
        ])?
        .first::<N>(None)
        .await?;
    Ok(row.map(|r| r.n).unwrap_or(0) > 0)
}

struct Posting {
    entry_id: String,
    charge_id: Option<String>,
    student_id: Option<String>,
    period: String,
    kind: &'static str,
    amount: i64,
    due: i64,
    paid: i64,
    fund: i64,
    reverses_id: Option<String>,
    note: String,
    /// INSERT billing_charges chạy trước entry trong cùng batch (tạo khoản).
    new_charge: Option<(String, String)>, // (label, student_id)
}

#[derive(Deserialize)]
struct IdemRow {
    request_hash: String,
    entry_id: String,
}

async fn lookup_idem(db: &D1Database, actor_id: &str, key: &str) -> Result<Option<IdemRow>> {
    db.prepare(
        "SELECT request_hash, entry_id FROM billing_idempotency \
         WHERE actor_id = ?1 AND idem_key = ?2",
    )
    .bind(&[JsValue::from_str(actor_id), JsValue::from_str(key)])?
    .first::<IdemRow>(None)
    .await
}

/// Ghi một bút toán nguyên tử: [charge?] + entry + idempotency trong D1 batch.
/// Replay cùng key/payload trả entry cũ; cùng key khác payload 409.
async fn post_entry(
    db: &D1Database,
    actor: &Actor,
    class_id: &str,
    idem_key: &str,
    canonical: &str,
    p: Posting,
) -> Result<Response> {
    let hash = request_hash(canonical);
    if let Some(prev) = lookup_idem(db, &actor.email, idem_key).await? {
        if prev.request_hash != hash {
            return err(
                "IDEMPOTENCY_CONFLICT",
                "Idempotency-Key đã dùng cho nội dung khác.",
                409,
            );
        }
        if let Some(entry) = fetch_entry(db, &prev.entry_id).await? {
            return Ok(
                Response::from_json(&json!({"data": entry.to_json(), "replayed": true}))?
                    .with_status(200),
            );
        }
    }

    let mut stmts: Vec<D1PreparedStatement> = Vec::new();
    if let Some((label, sid)) = &p.new_charge {
        stmts.push(
            db.prepare(
                "INSERT INTO billing_charges(id,class_id,student_id,period,label,created_by) \
                 VALUES(?1,?2,?3,?4,?5,?6)",
            )
            .bind(&[
                JsValue::from_str(p.charge_id.as_deref().unwrap_or_default()),
                JsValue::from_str(class_id),
                JsValue::from_str(sid),
                JsValue::from_str(&p.period),
                JsValue::from_str(label),
                JsValue::from_str(&actor.email),
            ])?,
        );
    }
    let opt = |v: &Option<String>| match v {
        Some(s) => JsValue::from_str(s),
        None => JsValue::NULL,
    };
    stmts.push(
        db.prepare(
            "INSERT INTO billing_entries(id,class_id,period,student_id,charge_id,kind,\
             amount_vnd,due_delta,paid_delta,fund_delta,reverses_id,note,actor_id,actor_role) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        )
        .bind(&[
            JsValue::from_str(&p.entry_id),
            JsValue::from_str(class_id),
            JsValue::from_str(&p.period),
            opt(&p.student_id),
            opt(&p.charge_id),
            JsValue::from_str(p.kind),
            JsValue::from_f64(p.amount as f64),
            JsValue::from_f64(p.due as f64),
            JsValue::from_f64(p.paid as f64),
            JsValue::from_f64(p.fund as f64),
            opt(&p.reverses_id),
            JsValue::from_str(&p.note),
            JsValue::from_str(&actor.email),
            JsValue::from_str(&actor.role),
        ])?,
    );
    stmts.push(
        db.prepare(
            "INSERT INTO billing_idempotency(actor_id,idem_key,request_hash,entry_id) \
             VALUES(?1,?2,?3,?4)",
        )
        .bind(&[
            JsValue::from_str(&actor.email),
            JsValue::from_str(idem_key),
            JsValue::from_str(&hash),
            JsValue::from_str(&p.entry_id),
        ])?,
    );

    match db.batch(stmts).await {
        Ok(_) => {
            let entry = fetch_entry(db, &p.entry_id).await?;
            match entry {
                Some(e) => Ok(Response::from_json(
                    &json!({"data": e.to_json(), "replayed": false}),
                )?
                .with_status(201)),
                None => err(
                    "TEMPORARILY_UNAVAILABLE",
                    "Đã ghi nhưng chưa đọc lại được; retry cùng Idempotency-Key.",
                    503,
                ),
            }
        }
        Err(e) => {
            // Race: request trùng có thể đã commit trước.
            if let Ok(Some(prev)) = lookup_idem(db, &actor.email, idem_key).await {
                if prev.request_hash == hash {
                    if let Ok(Some(entry)) = fetch_entry(db, &prev.entry_id).await {
                        return Ok(Response::from_json(
                            &json!({"data": entry.to_json(), "replayed": true}),
                        )?
                        .with_status(200));
                    }
                } else {
                    return err(
                        "IDEMPOTENCY_CONFLICT",
                        "Idempotency-Key đã dùng cho nội dung khác.",
                        409,
                    );
                }
            }
            let msg = e.to_string();
            for (needle, code, text) in [
                (
                    "BILL_EXCEEDS_OUTSTANDING",
                    "EXCEEDS_OUTSTANDING",
                    "Khoản thu/điều chỉnh vượt công nợ hoặc làm số phải thu âm.",
                ),
                (
                    "BILL_REFUND_EXCEEDS_PAID",
                    "REFUND_EXCEEDS_PAID",
                    "Hoàn/đảo vượt số đã thu ròng.",
                ),
                (
                    "BILL_INSUFFICIENT_FUND",
                    "INSUFFICIENT_FUND",
                    "Quỹ kỳ này không đủ.",
                ),
                (
                    "BILL_ALREADY_REVERSED",
                    "ALREADY_REVERSED",
                    "Bút toán đã đảo.",
                ),
                (
                    "BILL_INVALID_REVERSE",
                    "INVALID_REVERSE",
                    "Bút toán không thể đảo.",
                ),
                ("BILL_CHARGE_VOIDED", "CHARGE_VOIDED", "Khoản thu đã hủy."),
                (
                    "BILL_NO_INITIAL_CHARGE",
                    "INVALID_CHARGE",
                    "Khoản thu chưa có bút toán gốc.",
                ),
                (
                    "BILL_VOID_REQUIRES_SETTLEMENT",
                    "VOID_REQUIRES_SETTLEMENT",
                    "Hoàn/đảo số đã thu và đưa điều chỉnh về 0 trước khi hủy.",
                ),
                (
                    "BILL_TOTAL_LIMIT",
                    "TOTAL_LIMIT",
                    "Vượt giới hạn tổng VND an toàn.",
                ),
            ] {
                if msg.contains(needle) {
                    return err(code, text, 409);
                }
            }
            err("INTERNAL_ERROR", "Không ghi được bút toán.", 500)
        }
    }
}

#[derive(Deserialize)]
struct ChargeRow {
    id: String,
    student_id: String,
    period: String,
}

async fn fetch_charge(
    db: &D1Database,
    charge_id: &str,
    class_id: &str,
) -> Result<Option<ChargeRow>> {
    db.prepare(
        "SELECT id, student_id, period FROM billing_charges \
         WHERE id = ?1 AND class_id = ?2",
    )
    .bind(&[JsValue::from_str(charge_id), JsValue::from_str(class_id)])?
    .first::<ChargeRow>(None)
    .await
}

fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

async fn snapshot_seq(db: &D1Database, url: &Url) -> Result<i64> {
    if let Some(s) = query_param(url, "snapshot") {
        if let Ok(n) = s.parse::<i64>() {
            return Ok(n);
        }
    }
    #[derive(Deserialize)]
    struct N {
        n: i64,
    }
    let row = db
        .prepare("SELECT COALESCE(MAX(seq),0) AS n FROM billing_entries")
        .first::<N>(None)
        .await?;
    Ok(row.map(|r| r.n).unwrap_or(0))
}

/// Điểm vào: /api/billing/v1/classes/{class_id}/...
/// Trả None nếu không phải đường billing.
pub async fn handle(
    req: &mut Request,
    env: &Env,
    actor: Option<Actor>,
) -> Option<Result<Response>> {
    let url = req.url().ok()?;
    let path = url.path().to_string();
    let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if seg.len() < 6
        || seg[0] != "api"
        || seg[1] != "billing"
        || seg[2] != "v1"
        || seg[3] != "classes"
    {
        return None;
    }
    Some(handle_inner(req, env, actor, &url, &seg).await)
}

async fn handle_inner(
    req: &mut Request,
    env: &Env,
    actor: Option<Actor>,
    url: &Url,
    seg: &[&str],
) -> Result<Response> {
    // Sổ tài chính luôn cần đăng nhập thật, kể cả khi demo tắt AUTH_REQUIRED.
    let Some(actor) = actor else {
        return err(
            "UNAUTHENTICATED",
            "Cần đăng nhập để xem sổ học phí/quỹ.",
            401,
        );
    };
    if !matches!(
        actor.role.as_str(),
        "admin" | "teacher" | "homeroom" | "treasurer"
    ) {
        return err("FORBIDDEN", "Vai trò không có quyền tài chính.", 403);
    }
    let Ok(class_num) = seg[4].parse::<i64>() else {
        return invalid("class_id không hợp lệ.");
    };
    if !class_allowed(env, &actor, class_num).await? {
        return err("FORBIDDEN", "Không có quyền với lớp này.", 403);
    }
    let class_id = class_num.to_string();
    let db = env.d1("DB")?;
    let rest = &seg[5..];
    let method = req.method();

    if method == Method::Get {
        return get_routes(&db, url, &class_id, rest).await;
    }
    if method != Method::Post {
        return err("METHOD_NOT_ALLOWED", "Chỉ GET/POST.", 405);
    }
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
    let amount = valid_amount(body.get("amount_vnd"));

    match rest {
        ["charges"] => {
            let (Some(period), Some(sid), Some(label), Some(amount)) = (
                valid_text(body.get("period"), 64),
                student_id_text(body.get("student_id")),
                valid_text(body.get("label"), 200),
                amount,
            ) else {
                return invalid("Thiếu period/student_id/label/amount_vnd hợp lệ.");
            };
            if !student_in_class(&db, &sid, class_num).await? {
                return err("STUDENT_NOT_IN_CLASS", "Học sinh không thuộc lớp này.", 422);
            }
            let charge_id = new_id("charge");
            let canonical = format!("charge|{class_id}|{period}|{sid}|{label}|{amount}");
            post_entry(
                &db,
                &actor,
                &class_id,
                &idem,
                &canonical,
                Posting {
                    entry_id: new_id("entry"),
                    charge_id: Some(charge_id),
                    student_id: Some(sid.clone()),
                    period,
                    kind: "charge",
                    amount,
                    due: amount,
                    paid: 0,
                    fund: 0,
                    reverses_id: None,
                    note: label.clone(),
                    new_charge: Some((label, sid)),
                },
            )
            .await
        }
        ["charges", charge_id, action] => {
            let Some(charge) = fetch_charge(&db, charge_id, &class_id).await? else {
                return err("NOT_FOUND", "Không thấy khoản thu trong lớp này.", 404);
            };
            if *action == "void" {
                let Some(reason) = valid_text(body.get("reason"), 500) else {
                    return invalid("Thiếu reason.");
                };
                #[derive(Deserialize)]
                struct IdOnly {
                    id: String,
                }
                let initial = db
                    .prepare(
                        "SELECT id FROM billing_entries \
                         WHERE charge_id = ?1 AND kind = 'charge'",
                    )
                    .bind(&[JsValue::from_str(charge_id)])?
                    .first::<IdOnly>(None)
                    .await?;
                let Some(initial) = initial else {
                    return err("INVALID_CHARGE", "Khoản thu chưa có bút toán gốc.", 409);
                };
                let Some(orig) = fetch_entry(&db, &initial.id).await? else {
                    return err("NOT_FOUND", "Không thấy bút toán gốc.", 404);
                };
                let canonical = format!("void|{class_id}|{charge_id}|{reason}");
                return post_entry(
                    &db,
                    &actor,
                    &class_id,
                    &idem,
                    &canonical,
                    Posting {
                        entry_id: new_id("entry"),
                        charge_id: Some(charge.id.clone()),
                        student_id: Some(charge.student_id.clone()),
                        period: charge.period.clone(),
                        kind: "reverse",
                        amount: orig.amount_vnd,
                        due: -orig.due_delta,
                        paid: -orig.paid_delta,
                        fund: -orig.fund_delta,
                        reverses_id: Some(orig.id.clone()),
                        note: reason,
                        new_charge: None,
                    },
                )
                .await;
            }
            let (Some(amount), Some(note)) = (amount, valid_text(body.get("note"), 500)) else {
                return invalid("Thiếu amount_vnd/note hợp lệ.");
            };
            let (kind, due, paid) = match *action {
                "payments" => ("payment", 0, amount),
                "refunds" => ("refund", 0, -amount),
                "adjustments" => match body.get("direction").and_then(|v| v.as_str()) {
                    Some("up") => ("adjust_up", amount, 0),
                    Some("down") => ("adjust_down", -amount, 0),
                    _ => return invalid("direction phải là up hoặc down."),
                },
                _ => return err("NOT_FOUND", "Không có thao tác này.", 404),
            };
            let canonical = format!("{kind}|{class_id}|{charge_id}|{amount}|{note}");
            post_entry(
                &db,
                &actor,
                &class_id,
                &idem,
                &canonical,
                Posting {
                    entry_id: new_id("entry"),
                    charge_id: Some(charge.id.clone()),
                    student_id: Some(charge.student_id.clone()),
                    period: charge.period.clone(),
                    kind,
                    amount,
                    due,
                    paid,
                    fund: 0,
                    reverses_id: None,
                    note,
                    new_charge: None,
                },
            )
            .await
        }
        ["fund", action] => {
            let (Some(period), Some(amount), Some(note)) = (
                valid_text(body.get("period"), 64),
                amount,
                valid_text(body.get("note"), 500),
            ) else {
                return invalid("Thiếu period/amount_vnd/note hợp lệ.");
            };
            let sid = match *action {
                "receipts" => match body.get("student_id") {
                    None | Some(Value::Null) => None,
                    v => match student_id_text(v) {
                        Some(s) => {
                            if !student_in_class(&db, &s, class_num).await? {
                                return err(
                                    "STUDENT_NOT_IN_CLASS",
                                    "Học sinh không thuộc lớp này.",
                                    422,
                                );
                            }
                            Some(s)
                        }
                        None => return invalid("student_id không hợp lệ."),
                    },
                },
                "expenses" => None,
                _ => return err("NOT_FOUND", "Không có thao tác này.", 404),
            };
            let (kind, fund) = if *action == "receipts" {
                ("fund_in", amount)
            } else {
                ("fund_out", -amount)
            };
            let canonical = format!(
                "{kind}|{class_id}|{period}|{}|{amount}|{note}",
                sid.as_deref().unwrap_or("")
            );
            post_entry(
                &db,
                &actor,
                &class_id,
                &idem,
                &canonical,
                Posting {
                    entry_id: new_id("entry"),
                    charge_id: None,
                    student_id: sid,
                    period,
                    kind,
                    amount,
                    due: 0,
                    paid: 0,
                    fund,
                    reverses_id: None,
                    note,
                    new_charge: None,
                },
            )
            .await
        }
        ["entries", entry_id, "reverse"] => {
            let Some(reason) = valid_text(body.get("reason"), 500) else {
                return invalid("Thiếu reason.");
            };
            let Some(orig) = fetch_entry(&db, entry_id).await? else {
                return err("NOT_FOUND", "Không thấy bút toán.", 404);
            };
            if orig.class_id != class_id {
                return err("NOT_FOUND", "Không thấy bút toán trong lớp này.", 404);
            }
            if orig.kind == "reverse" {
                return err("INVALID_REVERSE", "Không đảo bút toán đảo.", 409);
            }
            let canonical = format!("reverse|{class_id}|{entry_id}|{reason}");
            post_entry(
                &db,
                &actor,
                &class_id,
                &idem,
                &canonical,
                Posting {
                    entry_id: new_id("entry"),
                    charge_id: orig.charge_id.clone(),
                    student_id: orig.student_id.clone(),
                    period: orig.period.clone(),
                    kind: "reverse",
                    amount: orig.amount_vnd,
                    due: -orig.due_delta,
                    paid: -orig.paid_delta,
                    fund: -orig.fund_delta,
                    reverses_id: Some(orig.id.clone()),
                    note: reason,
                    new_charge: None,
                },
            )
            .await
        }
        _ => err("NOT_FOUND", "Không có đường billing này.", 404),
    }
}

async fn get_routes(db: &D1Database, url: &Url, class_id: &str, rest: &[&str]) -> Result<Response> {
    let Some(period) = query_param(url, "period").filter(|p| !p.is_empty() && p.len() <= 64) else {
        return invalid("Thiếu period.");
    };
    let snapshot = snapshot_seq(db, url).await?;
    let limit: i64 = query_param(url, "limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(50)
        .clamp(1, 100);
    let after: i64 = query_param(url, "after")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .max(0);
    let student = query_param(url, "student_id");

    match rest {
        ["receivables"] => {
            let rows = db
                .prepare(
                    "SELECT c.id, c.class_id, c.student_id, c.period, c.label, \
                     MIN(e.seq) AS cursor, SUM(e.due_delta) AS assessed_vnd, \
                     SUM(e.paid_delta) AS paid_vnd, \
                     SUM(e.due_delta - e.paid_delta) AS outstanding_vnd, \
                     CASE WHEN EXISTS(SELECT 1 FROM billing_entries x \
                       JOIN billing_entries r ON r.reverses_id = x.id \
                       WHERE x.charge_id = c.id AND x.kind = 'charge') THEN 'voided' \
                       WHEN SUM(e.due_delta - e.paid_delta) = 0 THEN 'settled' \
                       ELSE 'open' END AS status \
                     FROM billing_charges c JOIN billing_entries e ON e.charge_id = c.id \
                     WHERE c.class_id = ?1 AND c.period = ?2 AND e.seq <= ?3 \
                       AND (?4 IS NULL OR c.student_id = ?4) \
                     GROUP BY c.id HAVING cursor > ?5 ORDER BY cursor LIMIT ?6",
                )
                .bind(&[
                    JsValue::from_str(class_id),
                    JsValue::from_str(&period),
                    JsValue::from_f64(snapshot as f64),
                    match &student {
                        Some(s) => JsValue::from_str(s),
                        None => JsValue::NULL,
                    },
                    JsValue::from_f64(after as f64),
                    JsValue::from_f64(limit as f64),
                ])?
                .all()
                .await?
                .results::<Value>()?;
            let next_after = if rows.len() as i64 == limit {
                rows.last()
                    .and_then(|r| r.get("cursor"))
                    .cloned()
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            Ok(Response::from_json(&json!({
                "data": {"rows": rows, "snapshot": snapshot, "next_after": next_after}
            }))?
            .with_status(200))
        }
        ["statement"] => {
            let rows = db
                .prepare(format!(
                    "SELECT {ENTRY_COLS}, \
                     CASE WHEN kind = 'reverse' THEN 'reversal' \
                       WHEN EXISTS(SELECT 1 FROM billing_entries r \
                         WHERE r.reverses_id = billing_entries.id AND r.seq <= ?4) \
                       THEN CASE WHEN kind = 'charge' THEN 'voided' ELSE 'reversed' END \
                       ELSE 'posted' END AS status \
                     FROM billing_entries \
                     WHERE class_id = ?1 AND period = ?2 AND seq > ?3 AND seq <= ?4 \
                       AND (?5 IS NULL OR student_id = ?5) \
                     ORDER BY seq LIMIT ?6"
                ))
                .bind(&[
                    JsValue::from_str(class_id),
                    JsValue::from_str(&period),
                    JsValue::from_f64(after as f64),
                    JsValue::from_f64(snapshot as f64),
                    match &student {
                        Some(s) => JsValue::from_str(s),
                        None => JsValue::NULL,
                    },
                    JsValue::from_f64(limit as f64),
                ])?
                .all()
                .await?
                .results::<Value>()?;
            if query_param(url, "format").as_deref() == Some("csv") {
                let mut csv = String::from(
                    "\u{feff}seq,id,period,student_id,charge_id,kind,amount_vnd,\
                     due_delta,paid_delta,fund_delta,status,note,actor_id,created_at\n",
                );
                for r in &rows {
                    let f = |k: &str| match r.get(k) {
                        Some(Value::String(s)) => csv_cell(s),
                        Some(Value::Null) | None => String::new(),
                        Some(other) => other.to_string(),
                    };
                    csv.push_str(&format!(
                        "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                        f("seq"),
                        f("id"),
                        f("period"),
                        f("student_id"),
                        f("charge_id"),
                        f("kind"),
                        f("amount_vnd"),
                        f("due_delta"),
                        f("paid_delta"),
                        f("fund_delta"),
                        f("status"),
                        f("note"),
                        f("actor_id"),
                        f("created_at"),
                    ));
                }
                let headers = Headers::new();
                let _ = headers.set("content-type", "text/csv; charset=utf-8");
                let _ = headers.set("cache-control", "no-store");
                let _ = headers.set("x-billing-snapshot", &snapshot.to_string());
                return Ok(Response::from_bytes(csv.into_bytes())?.with_headers(headers));
            }
            #[derive(Deserialize)]
            struct Totals {
                assessed_vnd: Option<i64>,
                paid_vnd: Option<i64>,
                fund_net_vnd: Option<i64>,
            }
            let totals = db
                .prepare(
                    "SELECT SUM(due_delta) AS assessed_vnd, SUM(paid_delta) AS paid_vnd, \
                     SUM(fund_delta) AS fund_net_vnd FROM billing_entries \
                     WHERE class_id = ?1 AND period = ?2 AND seq <= ?3 \
                       AND (?4 IS NULL OR student_id = ?4)",
                )
                .bind(&[
                    JsValue::from_str(class_id),
                    JsValue::from_str(&period),
                    JsValue::from_f64(snapshot as f64),
                    match &student {
                        Some(s) => JsValue::from_str(s),
                        None => JsValue::NULL,
                    },
                ])?
                .first::<Totals>(None)
                .await?;
            let next_after = if rows.len() as i64 == limit {
                rows.last()
                    .and_then(|r| r.get("seq"))
                    .cloned()
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            Ok(Response::from_json(&json!({
                "data": {
                    "rows": rows, "snapshot": snapshot, "next_after": next_after,
                    "totals": {
                        "assessed_vnd": totals.as_ref().and_then(|t| t.assessed_vnd).unwrap_or(0),
                        "paid_vnd": totals.as_ref().and_then(|t| t.paid_vnd).unwrap_or(0),
                        "fund_net_vnd": totals.as_ref().and_then(|t| t.fund_net_vnd).unwrap_or(0),
                    }
                }
            }))?
            .with_status(200))
        }
        ["fund", "summary"] => {
            #[derive(Deserialize)]
            struct Fund {
                gross_receipts_vnd: Option<i64>,
                gross_expenses_vnd: Option<i64>,
                reversal_net_vnd: Option<i64>,
                balance_vnd: Option<i64>,
            }
            let row = db
                .prepare(
                    "SELECT \
                     SUM(CASE WHEN kind = 'fund_in' THEN amount_vnd ELSE 0 END) AS gross_receipts_vnd, \
                     SUM(CASE WHEN kind = 'fund_out' THEN amount_vnd ELSE 0 END) AS gross_expenses_vnd, \
                     SUM(CASE WHEN kind = 'reverse' THEN fund_delta ELSE 0 END) AS reversal_net_vnd, \
                     SUM(fund_delta) AS balance_vnd \
                     FROM billing_entries \
                     WHERE class_id = ?1 AND period = ?2 AND charge_id IS NULL AND seq <= ?3",
                )
                .bind(&[
                    JsValue::from_str(class_id),
                    JsValue::from_str(&period),
                    JsValue::from_f64(snapshot as f64),
                ])?
                .first::<Fund>(None)
                .await?;
            Ok(Response::from_json(&json!({
                "data": {
                    "snapshot": snapshot,
                    "gross_receipts_vnd": row.as_ref().and_then(|r| r.gross_receipts_vnd).unwrap_or(0),
                    "gross_expenses_vnd": row.as_ref().and_then(|r| r.gross_expenses_vnd).unwrap_or(0),
                    "reversal_net_vnd": row.as_ref().and_then(|r| r.reversal_net_vnd).unwrap_or(0),
                    "balance_vnd": row.as_ref().and_then(|r| r.balance_vnd).unwrap_or(0),
                }
            }))?
            .with_status(200))
        }
        _ => err("NOT_FOUND", "Không có đường billing này.", 404),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_must_be_positive_integer_vnd() {
        assert_eq!(valid_amount(Some(&json!(100000))), Some(100000));
        assert_eq!(valid_amount(Some(&json!(0))), None);
        assert_eq!(valid_amount(Some(&json!(-5))), None);
        assert_eq!(valid_amount(Some(&json!(1.5))), None);
        assert_eq!(valid_amount(Some(&json!("100000"))), None);
        assert_eq!(valid_amount(None), None);
    }

    #[test]
    fn idem_key_charset() {
        assert!(valid_idem_key("fixture-001:a_b.c"));
        assert!(!valid_idem_key(""));
        assert!(!valid_idem_key("có dấu"));
        assert!(!valid_idem_key("a b"));
    }

    #[test]
    fn hash_is_stable_and_sensitive() {
        assert_eq!(request_hash("charge|1|100"), request_hash("charge|1|100"));
        assert_ne!(request_hash("charge|1|100"), request_hash("charge|1|101"));
        assert_eq!(request_hash("x").len(), 64);
    }

    #[test]
    fn csv_formula_injection_escaped() {
        assert_eq!(csv_cell("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(csv_cell("  +cmd"), "\"'  +cmd\"");
        assert_eq!(csv_cell("Thu học phí"), "\"Thu học phí\"");
        assert_eq!(csv_cell("a\"b"), "\"a\"\"b\"");
    }
}
