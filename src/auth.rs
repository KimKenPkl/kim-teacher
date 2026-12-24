//! Xác thực và phân quyền phía server.
//!
//! Nguyên tắc: token phiên/CSRF chỉ lưu dạng băm SHA-256 trong SQLite;
//! mật khẩu khẩn cấp băm Argon2id; secret Google chỉ nằm ở biến môi trường
//! của backend, không bao giờ đưa xuống frontend WASM.

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SESSION_COOKIE: &str = "kt_session";
pub const CSRF_COOKIE: &str = "kt_csrf";
pub const SESSION_TTL_SECS: i64 = 12 * 60 * 60;
pub const MAX_LOGIN_FAILURES: i64 = 5;
pub const LOGIN_LOCK_SECS: i64 = 15 * 60;

#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: i64,
    pub email: String,
    pub role: String,
    pub student_id: Option<i64>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// Bắt buộc đăng nhập khi triển khai thật. Demo local/Pages dữ liệu giả có thể
/// để tắt; Railway đặt `AUTH_REQUIRED=1` (xem railway.toml).
pub fn auth_required() -> bool {
    env_flag("AUTH_REQUIRED")
        || std::env::var("APP_ENV")
            .map(|v| v.eq_ignore_ascii_case("production"))
            .unwrap_or(false)
}

pub fn cookie_secure() -> bool {
    env_flag("COOKIE_SECURE") || auth_required()
}

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex(&bytes)
}

pub fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    PasswordHash::new(stored_hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

fn email_list(name: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_default()
        .split(',')
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect()
}

/// Allowlist Google: `GOOGLE_ALLOWED_EMAILS` (dấu phẩy) hoặc `ADMIN_EMAIL`.
/// Danh sách rỗng = không ai đăng nhập Google được (an toàn mặc định).
pub fn google_email_allowed(email: &str) -> bool {
    let email = email.trim().to_ascii_lowercase();
    let mut allowed = email_list("GOOGLE_ALLOWED_EMAILS");
    if let Ok(admin) = std::env::var("ADMIN_EMAIL") {
        let admin = admin.trim().to_ascii_lowercase();
        if !admin.is_empty() {
            allowed.push(admin);
        }
    }
    allowed.iter().any(|e| e == &email)
}

pub fn is_admin_email(email: &str) -> bool {
    let email = email.trim().to_ascii_lowercase();
    email_list("ADMIN_EMAILS").iter().any(|e| e == &email)
        || std::env::var("ADMIN_EMAIL")
            .map(|a| a.trim().eq_ignore_ascii_case(&email))
            .unwrap_or(false)
}

/// Tạo/cập nhật tài khoản khẩn cấp của thầy từ biến môi trường.
/// Ưu tiên `ADMIN_PASSWORD_HASH` (Argon2id); `ADMIN_PASSWORD` chỉ dùng để
/// băm ngay lúc khởi động, không lưu dạng rõ vào DB/log.
pub fn bootstrap_admin(c: &Connection) -> rusqlite::Result<()> {
    let Ok(email) = std::env::var("ADMIN_EMAIL") else {
        return Ok(());
    };
    let email = email.trim().to_ascii_lowercase();
    if email.is_empty() {
        return Ok(());
    }
    let hash = match std::env::var("ADMIN_PASSWORD_HASH") {
        Ok(h) if !h.trim().is_empty() => Some(h.trim().to_string()),
        _ => std::env::var("ADMIN_PASSWORD")
            .ok()
            .filter(|p| !p.is_empty())
            .and_then(|p| hash_password(&p).ok()),
    };
    c.execute(
        "INSERT INTO users(email,display_name,role,password_hash,is_active)
         VALUES(?1,'Quản trị','admin',?2,1)
         ON CONFLICT(email) DO UPDATE SET role='admin', is_active=1,
           password_hash=COALESCE(excluded.password_hash, users.password_hash)",
        params![email, hash],
    )?;
    Ok(())
}

pub fn create_session(c: &Connection, user_id: i64) -> rusqlite::Result<(String, String)> {
    let token = random_token();
    let csrf = random_token();
    let t = now();
    c.execute(
        "INSERT INTO sessions(token_hash,user_id,csrf_hash,created_at,expires_at,last_seen_at)
         VALUES(?1,?2,?3,?4,?5,?4)",
        params![
            hash_token(&token),
            user_id,
            hash_token(&csrf),
            t,
            t + SESSION_TTL_SECS
        ],
    )?;
    Ok((token, csrf))
}

pub fn lookup_session(c: &Connection, token: &str) -> Option<(CurrentUser, String)> {
    let row = c
        .query_row(
            "SELECT u.id,u.email,u.role,u.student_id,s.csrf_hash,s.expires_at
             FROM sessions s JOIN users u ON u.id=s.user_id
             WHERE s.token_hash=?1 AND u.is_active=1",
            params![hash_token(token)],
            |r| {
                Ok((
                    CurrentUser {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        role: r.get(2)?,
                        student_id: r.get(3)?,
                    },
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()
        .ok()??;
    if row.2 <= now() {
        let _ = c.execute(
            "DELETE FROM sessions WHERE token_hash=?1",
            params![hash_token(token)],
        );
        return None;
    }
    Some((row.0, row.1))
}

pub fn delete_session(c: &Connection, token: &str) {
    let _ = c.execute(
        "DELETE FROM sessions WHERE token_hash=?1",
        params![hash_token(token)],
    );
}

pub fn session_cookie(token: &str) -> String {
    let secure = if cookie_secure() { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure}"
    )
}

pub fn csrf_cookie(csrf: &str) -> String {
    // Không HttpOnly: frontend Rust đọc cookie này gửi lại qua header
    // x-csrf-token (double-submit). Giá trị gốc không lưu ở server.
    let secure = if cookie_secure() { "; Secure" } else { "" };
    format!("{CSRF_COOKIE}={csrf}; Path=/; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure}")
}

pub fn clear_cookies() -> [String; 2] {
    [
        format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"),
        format!("{CSRF_COOKIE}=; Path=/; SameSite=Lax; Max-Age=0"),
    ]
}

pub fn cookie_value(header: Option<&str>, name: &str) -> Option<String> {
    header?.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// Giới hạn đăng nhập sai theo khóa (email + IP nếu có).
pub fn login_locked_until(c: &Connection, key: &str) -> Option<i64> {
    let locked: Option<i64> = c
        .query_row(
            "SELECT locked_until FROM login_attempts WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .ok()?;
    locked.filter(|until| *until > now())
}

pub fn record_login_failure(c: &Connection, key: &str) {
    let t = now();
    let _ = c.execute(
        "INSERT INTO login_attempts(key,failures,locked_until,updated_at) VALUES(?1,1,0,?2)
         ON CONFLICT(key) DO UPDATE SET
           failures=CASE WHEN login_attempts.locked_until>0 AND login_attempts.locked_until<=?2
                         THEN 1 ELSE login_attempts.failures+1 END,
           locked_until=CASE WHEN (CASE WHEN login_attempts.locked_until>0 AND login_attempts.locked_until<=?2
                                        THEN 1 ELSE login_attempts.failures+1 END) >= ?3
                             THEN ?2+?4 ELSE 0 END,
           updated_at=?2",
        params![key, t, MAX_LOGIN_FAILURES, LOGIN_LOCK_SECS],
    );
}

pub fn clear_login_failures(c: &Connection, key: &str) {
    let _ = c.execute("DELETE FROM login_attempts WHERE key=?1", params![key]);
}

/// RBAC: vai trò được phép vào một nhóm API. Kiểm tra theo lớp/bản ghi nằm ở
/// `can_access_class` / `can_access_student`, gọi trong handler ghi dữ liệu.
pub fn role_can_access_path(role: &str, path: &str) -> bool {
    match role {
        "admin" | "teacher" | "homeroom" => true,
        // Thủ quỹ chỉ quỹ/học phí/ngân hàng + tổng quan.
        "treasurer" => {
            path == "/api/me"
                || path == "/api/dashboard"
                || path.starts_with("/api/tuition-fees")
                || path.starts_with("/api/funds")
                || path.starts_with("/api/fund-payments")
                || path.starts_with("/api/fund-expenses")
                || path.starts_with("/api/bank-")
                || path == "/api/classes"
                || path == "/api/students"
        }
        // Học sinh/phụ huynh: cổng riêng làm giai đoạn sau; hiện chỉ /api/me
        // để không lộ dữ liệu lớp. Không ẩn nút thay cho kiểm tra server.
        "student" | "parent" => path == "/api/me",
        _ => false,
    }
}

pub fn can_access_class(c: &Connection, user: &CurrentUser, class_id: i64) -> bool {
    if user.role == "admin" {
        return true;
    }
    if !matches!(user.role.as_str(), "teacher" | "homeroom" | "treasurer") {
        return false;
    }
    c.query_row(
        "SELECT COUNT(*) FROM user_classes WHERE user_id=?1 AND class_id=?2",
        params![user.id, class_id],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

pub fn can_access_student(c: &Connection, user: &CurrentUser, student_id: i64) -> bool {
    if user.role == "admin" {
        return true;
    }
    if matches!(user.role.as_str(), "student" | "parent") {
        return user.student_id == Some(student_id);
    }
    let class_id: Option<i64> = c
        .query_row(
            "SELECT class_id FROM students WHERE id=?1",
            params![student_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    class_id
        .map(|cid| can_access_class(c, user, cid))
        .unwrap_or(false)
}

pub fn audit(
    c: &Connection,
    actor: Option<&CurrentUser>,
    action: &str,
    entity: &str,
    entity_id: Option<i64>,
    detail: &str,
) {
    let _ = c.execute(
        "INSERT INTO audit_log(actor_user_id,action,entity,entity_id,detail)
         VALUES(?1,?2,?3,?4,?5)",
        params![actor.map(|u| u.id), action, entity, entity_id, detail],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_roundtrip() {
        let hash = hash_password("mat-khau-thu-nghiem").unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("mat-khau-thu-nghiem", &hash));
        assert!(!verify_password("sai", &hash));
    }

    #[test]
    fn token_hash_khong_lo_token() {
        let token = random_token();
        assert_eq!(token.len(), 64);
        assert_ne!(hash_token(&token), token);
        assert_eq!(hash_token(&token), hash_token(&token));
    }

    #[test]
    fn rbac_theo_vai_tro() {
        assert!(role_can_access_path("teacher", "/api/report"));
        assert!(role_can_access_path("treasurer", "/api/tuition-fees"));
        assert!(!role_can_access_path("treasurer", "/api/report"));
        assert!(!role_can_access_path("student", "/api/students"));
        assert!(role_can_access_path("student", "/api/me"));
        assert!(!role_can_access_path("la", "/api/me"));
    }

    #[test]
    fn doc_cookie() {
        assert_eq!(
            cookie_value(Some("a=1; kt_session=abc; kt_csrf=xyz"), SESSION_COOKIE),
            Some("abc".into())
        );
        assert_eq!(cookie_value(None, SESSION_COOKIE), None);
    }
}
