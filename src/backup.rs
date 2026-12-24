//! Sao lưu SQLite mã hoá ChaCha20-Poly1305.
//!
//! Định dạng file: `KTB1` + nonce 12 byte + ciphertext (gồm thẻ xác thực).
//! Khóa 32 byte lấy từ `BACKUP_ENCRYPTION_KEY` (base64 hoặc hex 64 ký tự),
//! để riêng ngoài server/repo. File mã hoá mới được đưa lên Google Drive;
//! khôi phục luôn kiểm tra `PRAGMA integrity_check` trước khi thay DB.

use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, OsRng},
    ChaCha20Poly1305, Key, Nonce,
};
use rand::RngCore;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"KTB1";

pub fn key_from_env() -> Result<[u8; 32], String> {
    let raw = std::env::var("BACKUP_ENCRYPTION_KEY")
        .map_err(|_| "Thiếu BACKUP_ENCRYPTION_KEY".to_string())?;
    parse_key(raw.trim())
}

pub fn parse_key(raw: &str) -> Result<[u8; 32], String> {
    if raw.len() == 64 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut key = [0u8; 32];
        for i in 0..32 {
            key[i] = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
        }
        return Ok(key);
    }
    let decoded = STANDARD
        .decode(raw)
        .map_err(|_| "BACKUP_ENCRYPTION_KEY phải là base64 hoặc hex của 32 byte".to_string())?;
    decoded
        .try_into()
        .map_err(|_| "BACKUP_ENCRYPTION_KEY phải đúng 32 byte".to_string())
}

pub fn encrypt_bytes(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let _ = OsRng; // nonce sinh bằng CSPRNG của rand, không dùng lại
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(4 + 12 + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_bytes(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 16 || &data[..4] != MAGIC {
        return Err("File sao lưu không đúng định dạng KTB1".into());
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .decrypt(Nonce::from_slice(&data[4..16]), &data[16..])
        .map_err(|_| "Giải mã thất bại: sai khóa hoặc file đã bị sửa".to_string())
}

fn temp_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "kim-teacher-{tag}-{}-{}.db",
        std::process::id(),
        crate::auth::random_token()
    ))
}

/// Chụp snapshot nhất quán bằng `VACUUM INTO` rồi mã hoá ra file đích.
pub fn backup_database(db_path: &Path, out_path: &Path, key: &[u8; 32]) -> Result<(), String> {
    let snapshot = temp_path("snapshot");
    let result = (|| {
        let conn = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
        let escaped = snapshot.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
            .map_err(|e| e.to_string())?;
        drop(conn);
        let plain = std::fs::read(&snapshot).map_err(|e| e.to_string())?;
        let encrypted = encrypt_bytes(key, &plain)?;
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        std::fs::write(out_path, encrypted).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&snapshot);
    result
}

/// Giải mã vào file tạm, kiểm tra toàn vẹn rồi mới ghi đè DB đích.
/// DB đích cũ được giữ nguyên nếu bất kỳ bước nào thất bại.
pub fn restore_database(backup_path: &Path, db_path: &Path, key: &[u8; 32]) -> Result<(), String> {
    let data = std::fs::read(backup_path).map_err(|e| e.to_string())?;
    let plain = decrypt_bytes(key, &data)?;
    let restored = temp_path("restore");
    let result = (|| {
        std::fs::write(&restored, &plain).map_err(|e| e.to_string())?;
        let conn = rusqlite::Connection::open(&restored).map_err(|e| e.to_string())?;
        let check: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if check != "ok" {
            return Err(format!("integrity_check thất bại: {check}"));
        }
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('classes','students','users')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if tables < 3 {
            return Err("File khôi phục thiếu bảng cốt lõi của KIM Teacher".into());
        }
        drop(conn);
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        std::fs::copy(&restored, db_path).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&restored);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ma_hoa_giai_ma_va_sai_khoa() {
        let key = [7u8; 32];
        let encrypted = encrypt_bytes(&key, b"du lieu mau").unwrap();
        assert_eq!(&encrypted[..4], MAGIC);
        assert_eq!(decrypt_bytes(&key, &encrypted).unwrap(), b"du lieu mau");
        assert!(decrypt_bytes(&[8u8; 32], &encrypted).is_err());
        let mut tampered = encrypted.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(decrypt_bytes(&key, &tampered).is_err());
    }

    #[test]
    fn parse_khoa_hex_va_base64() {
        assert_eq!(parse_key(&"ab".repeat(32)).unwrap(), [0xab; 32]);
        assert_eq!(parse_key(&STANDARD.encode([3u8; 32])).unwrap(), [3u8; 32]);
        assert!(parse_key("ngan").is_err());
    }

    #[test]
    fn backup_restore_sqlite_toan_ven() {
        let dir = std::env::temp_dir().join(format!(
            "kim-teacher-backup-test-{}",
            crate::auth::random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("goc.db");
        let conn = crate::db::open(db.to_str().unwrap()).unwrap();
        conn.execute(
            "INSERT INTO classes(name) VALUES('Lop kiem tra backup')",
            [],
        )
        .unwrap();
        drop(conn);

        let key = [9u8; 32];
        let backup = dir.join("sao-luu.ktb");
        backup_database(&db, &backup, &key).unwrap();
        // File mã hoá không chứa tên lớp dạng rõ.
        let raw = std::fs::read(&backup).unwrap();
        assert!(!raw
            .windows("Lop kiem tra backup".len())
            .any(|w| w == b"Lop kiem tra backup"));

        let restored = dir.join("khoi-phuc.db");
        restore_database(&backup, &restored, &key).unwrap();
        let conn = rusqlite::Connection::open(&restored).unwrap();
        let name: String = conn
            .query_row(
                "SELECT name FROM classes WHERE name='Lop kiem tra backup'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Lop kiem tra backup");
        assert!(restore_database(&backup, &restored, &[1u8; 32]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
