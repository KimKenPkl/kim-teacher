-- KIM Teacher D1 schema, sinh tu schema SQLite cua ban Axum.
-- Khong chua du lieu that. Seed demo de rieng neu can.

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
CREATE INDEX IF NOT EXISTS idx_tuition_student ON tuition_fees(student_id);
ALTER TABLE audit_log ADD COLUMN actor_user_id INTEGER;
ALTER TABLE audit_log ADD COLUMN entity TEXT DEFAULT '';
ALTER TABLE audit_log ADD COLUMN entity_id INTEGER;
