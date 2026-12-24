use rusqlite::{params, Connection};

pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY;
         CREATE TABLE IF NOT EXISTS classes(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS students(id INTEGER PRIMARY KEY, class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE, code TEXT NOT NULL, name TEXT NOT NULL, UNIQUE(class_id,code));
         CREATE TABLE IF NOT EXISTS questions(id INTEGER PRIMARY KEY, subject TEXT, chapter TEXT, part INTEGER, level TEXT, content TEXT, options TEXT, answer TEXT);
         CREATE TABLE IF NOT EXISTS exams(id INTEGER PRIMARY KEY, title TEXT, code TEXT, question_ids TEXT);
         CREATE TABLE IF NOT EXISTS results(id INTEGER PRIMARY KEY, student_id INTEGER REFERENCES students(id), exam_id INTEGER REFERENCES exams(id), part1 REAL, part2 REAL, part3 REAL, total REAL, wrong_questions TEXT DEFAULT '', created_at TEXT DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE IF NOT EXISTS gradebook(id INTEGER PRIMARY KEY, student_id INTEGER, subject TEXT, column_name TEXT, score REAL, note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS timetable(id INTEGER PRIMARY KEY, weekday INTEGER, period INTEGER, class_name TEXT, subject TEXT, room TEXT DEFAULT '', note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS lesson_log(id INTEGER PRIMARY KEY, date TEXT, period INTEGER, class_name TEXT, subject TEXT, lesson TEXT, present INTEGER, absent TEXT DEFAULT '', comment TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS attendance(id INTEGER PRIMARY KEY, student_id INTEGER, date TEXT, period INTEGER, status TEXT, note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS violations(id INTEGER PRIMARY KEY, student_id INTEGER, date TEXT, period INTEGER, kind TEXT, level TEXT, handler TEXT DEFAULT '', resolution TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS comments(id INTEGER PRIMARY KEY, student_id INTEGER, subject TEXT, period_label TEXT, strength TEXT DEFAULT '', weakness TEXT DEFAULT '', plan TEXT DEFAULT '', teacher_final TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS guardians(id INTEGER PRIMARY KEY, student_id INTEGER, name TEXT, relation TEXT, phone TEXT DEFAULT '', zalo TEXT DEFAULT '', email TEXT DEFAULT '', is_primary INTEGER DEFAULT 0, note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS student_documents(id INTEGER PRIMARY KEY, student_id INTEGER, kind TEXT, file_name TEXT, mime TEXT, size_bytes INTEGER, status TEXT DEFAULT 'thieu', note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS funds(id INTEGER PRIMARY KEY, name TEXT, purpose TEXT DEFAULT '', amount REAL, due_date TEXT DEFAULT '', public_level TEXT DEFAULT 'tong_hop');
         CREATE TABLE IF NOT EXISTS fund_payments(id INTEGER PRIMARY KEY, fund_id INTEGER, student_id INTEGER, amount REAL, paid_date TEXT, method TEXT DEFAULT '', note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS fund_expenses(id INTEGER PRIMARY KEY, fund_id INTEGER, title TEXT, amount REAL, spent_date TEXT, receipt_note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS bank_accounts(id INTEGER PRIMARY KEY, bank_name TEXT, account_holder TEXT, account_masked TEXT, qr_note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS bank_transactions(id INTEGER PRIMARY KEY, account_id INTEGER, txn_date TEXT, amount REAL, content TEXT DEFAULT '', matched_student_id INTEGER, status TEXT DEFAULT 'chua_khop');
         CREATE TABLE IF NOT EXISTS plans(id INTEGER PRIMARY KEY, title TEXT, kind TEXT, start_date TEXT DEFAULT '', due_date TEXT DEFAULT '', class_name TEXT DEFAULT '', status TEXT DEFAULT 'chua_lam', note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS announcements(id INTEGER PRIMARY KEY, title TEXT, audience TEXT, content TEXT, send_at TEXT DEFAULT '', status TEXT DEFAULT 'nhap', approved INTEGER DEFAULT 0);
         CREATE TABLE IF NOT EXISTS appeals(id INTEGER PRIMARY KEY, student_id INTEGER, exam_id INTEGER, content TEXT, status TEXT DEFAULT 'cho_xu_li', created_at TEXT DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE IF NOT EXISTS tuition_fees(id INTEGER PRIMARY KEY, student_id INTEGER, period_label TEXT, amount_due REAL, discount REAL DEFAULT 0, amount_paid REAL DEFAULT 0, due_date TEXT DEFAULT '', paid_date TEXT DEFAULT '', method TEXT DEFAULT '', receipt_no TEXT DEFAULT '', status TEXT DEFAULT 'chua_dong', note TEXT DEFAULT '');
         CREATE TABLE IF NOT EXISTS audit_log(id INTEGER PRIMARY KEY, action TEXT, detail TEXT, created_at TEXT DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY, email TEXT UNIQUE NOT NULL, google_sub TEXT UNIQUE, display_name TEXT DEFAULT '', role TEXT NOT NULL DEFAULT 'teacher', password_hash TEXT, student_id INTEGER REFERENCES students(id), is_active INTEGER NOT NULL DEFAULT 1, created_at TEXT DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE IF NOT EXISTS user_classes(user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE, PRIMARY KEY(user_id,class_id));
         CREATE TABLE IF NOT EXISTS sessions(token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, csrf_hash TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL, last_seen_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS login_attempts(key TEXT PRIMARY KEY, failures INTEGER NOT NULL DEFAULT 0, locked_until INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS oauth_states(state_hash TEXT PRIMARY KEY, nonce TEXT NOT NULL, expires_at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
         CREATE INDEX IF NOT EXISTS idx_user_classes_class ON user_classes(class_id);
         CREATE INDEX IF NOT EXISTS idx_students_class ON students(class_id);
         CREATE INDEX IF NOT EXISTS idx_results_student ON results(student_id);
         CREATE INDEX IF NOT EXISTS idx_tuition_student ON tuition_fees(student_id);",
    )?;
    migrate_audit_log(&c)?;
    crate::auth::bootstrap_admin(&c)?;
    seed(&c)?;
    Ok(c)
}

/// Bổ sung cột nhật kí cho DB tạo từ bản cũ, không phá dữ liệu hiện có.
fn migrate_audit_log(c: &Connection) -> rusqlite::Result<()> {
    let mut stmt = c.prepare("PRAGMA table_info(audit_log)")?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .collect();
    for (name, ddl) in [
        ("actor_user_id", "INTEGER"),
        ("entity", "TEXT DEFAULT ''"),
        ("entity_id", "INTEGER"),
    ] {
        if !cols.iter().any(|col| col == name) {
            c.execute_batch(&format!("ALTER TABLE audit_log ADD COLUMN {name} {ddl}"))?;
        }
    }
    Ok(())
}

fn seed(c: &Connection) -> rusqlite::Result<()> {
    let n: i64 = c.query_row("SELECT COUNT(*) FROM classes", [], |r| r.get(0))?;
    if n > 0 {
        return Ok(());
    }
    c.execute(
        "INSERT INTO classes(name,note) VALUES('12A10 (mẫu ẩn danh)','Dữ liệu giả để thử app')",
        [],
    )?;
    let class_id = c.last_insert_rowid();
    for i in 1..=8 {
        c.execute(
            "INSERT INTO students(class_id,code,name) VALUES(?1,?2,?3)",
            params![
                class_id,
                format!("HS{i:02}"),
                format!("Học sinh mẫu {i:02}")
            ],
        )?;
    }
    let questions = [
        (
            "Hóa học",
            "Ester",
            1,
            "Nhận biết",
            "Chất nào sau đây là ester?",
            "A. CH3COOH|B. CH3COOCH3|C. C2H5OH|D. CH3CHO",
            "B",
        ),
        (
            "Hóa học",
            "Pin điện",
            1,
            "Thông hiểu",
            "Trong pin Galvani Zn-Cu, Zn đóng vai trò gì?",
            "A. Cathode|B. Anode|C. Cầu muối|D. Dây dẫn",
            "B",
        ),
        (
            "Hóa học",
            "Polymer",
            1,
            "Nhận biết",
            "Monomer của cao su thiên nhiên là chất nào?",
            "A. Ethylene|B. Isoprene|C. Styrene|D. Vinyl chloride",
            "B",
        ),
        (
            "Hóa học",
            "Điện phân",
            1,
            "Vận dụng",
            "Điện phân dung dịch NaCl có màng ngăn thu được khí nào ở cathode?",
            "A. Cl2|B. O2|C. H2|D. CO2",
            "C",
        ),
    ];
    for q in questions {
        c.execute("INSERT INTO questions(subject,chapter,part,level,content,options,answer) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![q.0,q.1,q.2,q.3,q.4,q.5,q.6])?;
    }
    c.execute("INSERT INTO exams(title,code,question_ids) VALUES('Kiểm tra mẫu 40-8-6','101','[1,2,3,4]')", [])?;
    let exam_id = c.last_insert_rowid();
    // Kết quả mẫu để báo cáo có dữ liệu
    for (sid, total, wrong) in [
        (1, 9.25, "Câu 12,Câu 31"),
        (2, 7.5, "Câu 12,Câu 18"),
        (3, 4.75, "Câu 5,Câu 12,Câu 31"),
    ] {
        c.execute("INSERT INTO results(student_id,exam_id,part1,part2,part3,total,wrong_questions) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![sid, exam_id, total*0.5, total*0.2, total*0.3, total, wrong])?;
    }
    Ok(())
}
