-- KIM Teacher appeals (module Gemini Pro ban giao 24/12/2026, viet lai Rust Worker).
-- Trang thai chuan: pending -> reviewing -> accepted|rejected;
-- pending|reviewing -> cancelled. accepted/rejected/cancelled la terminal.
-- Moi lan doi trang thai tang version (optimistic locking), ghi audit bat bien
-- va idempotency theo actor trong cung D1 batch. Khong chua du lieu that.

ALTER TABLE appeals ADD COLUMN class_id INTEGER REFERENCES classes(id);
ALTER TABLE appeals ADD COLUMN result_id INTEGER REFERENCES results(id);
ALTER TABLE appeals ADD COLUMN submitted_by_user_id INTEGER REFERENCES users(id);
ALTER TABLE appeals ADD COLUMN submitted_by_email TEXT NOT NULL DEFAULT '';
ALTER TABLE appeals ADD COLUMN assigned_to_user_id INTEGER REFERENCES users(id);
ALTER TABLE appeals ADD COLUMN reviewed_by_user_id INTEGER REFERENCES users(id);
ALTER TABLE appeals ADD COLUMN resolution TEXT NOT NULL DEFAULT '';
ALTER TABLE appeals ADD COLUMN version INTEGER NOT NULL DEFAULT 1 CHECK(version >= 1);
ALTER TABLE appeals ADD COLUMN last_transition_id TEXT;
ALTER TABLE appeals ADD COLUMN updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'));
ALTER TABLE appeals ADD COLUMN decided_at TEXT;

-- Chuan hoa trang thai cu cua ban generic sang ma trang thai moi.
UPDATE appeals SET status = CASE status
  WHEN 'cho_xu_li' THEN 'pending'
  WHEN 'dang_xu_li' THEN 'reviewing'
  WHEN 'da_xu_li' THEN 'accepted'
  WHEN 'tu_choi' THEN 'rejected'
  WHEN 'da_huy' THEN 'cancelled'
  WHEN 'pending' THEN 'pending'
  WHEN 'reviewing' THEN 'reviewing'
  WHEN 'accepted' THEN 'accepted'
  WHEN 'rejected' THEN 'rejected'
  WHEN 'cancelled' THEN 'cancelled'
  ELSE 'pending'
END;

-- Dien class_id cho ban ghi cu neu xac dinh duoc tu hoc sinh.
UPDATE appeals
SET class_id = (SELECT class_id FROM students WHERE students.id = appeals.student_id)
WHERE class_id IS NULL AND student_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_appeals_class_status
  ON appeals(class_id, status, id DESC);
CREATE INDEX IF NOT EXISTS idx_appeals_student_status
  ON appeals(student_id, status, id DESC);
CREATE INDEX IF NOT EXISTS idx_appeals_exam_status
  ON appeals(exam_id, status, id DESC);

-- Mot hoc sinh chi co mot phuc khao dang mo cho cung mot de.
CREATE UNIQUE INDEX IF NOT EXISTS uq_appeals_open_student_exam
  ON appeals(student_id, exam_id)
  WHERE status IN ('pending','reviewing')
    AND student_id IS NOT NULL AND exam_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS appeal_audit (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  appeal_id INTEGER NOT NULL REFERENCES appeals(id) ON DELETE RESTRICT,
  actor_user_id INTEGER,
  actor_email TEXT NOT NULL CHECK(length(actor_email) BETWEEN 1 AND 254),
  actor_role TEXT NOT NULL CHECK(length(actor_role) BETWEEN 1 AND 64),
  event TEXT NOT NULL CHECK(event IN ('created','transition')),
  from_status TEXT CHECK(from_status IS NULL OR from_status IN ('pending','reviewing','accepted','rejected','cancelled')),
  to_status TEXT NOT NULL CHECK(to_status IN ('pending','reviewing','accepted','rejected','cancelled')),
  detail TEXT NOT NULL DEFAULT '' CHECK(length(detail) <= 2000),
  version INTEGER NOT NULL CHECK(version >= 1),
  transition_id TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX IF NOT EXISTS idx_appeal_audit_appeal_seq
  ON appeal_audit(appeal_id, seq);

CREATE TABLE IF NOT EXISTS appeal_idempotency (
  actor_email TEXT NOT NULL CHECK(length(actor_email) BETWEEN 1 AND 254),
  idem_key TEXT NOT NULL CHECK(length(idem_key) BETWEEN 1 AND 128),
  request_hash TEXT NOT NULL CHECK(length(request_hash) = 64),
  appeal_id INTEGER NOT NULL REFERENCES appeals(id) ON DELETE RESTRICT,
  response_status INTEGER NOT NULL CHECK(response_status IN (200,201)),
  response_json TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  PRIMARY KEY(actor_email, idem_key)
);

-- Guard trang thai o tang SQL, ke ca khi API bi goi sai duong.
CREATE TRIGGER IF NOT EXISTS appeals_insert_guard
BEFORE INSERT ON appeals
BEGIN
  SELECT CASE WHEN NEW.status <> 'pending'
    THEN RAISE(ABORT,'APPEAL_INVALID_INITIAL_STATUS') END;
  SELECT CASE WHEN NEW.version <> 1
    THEN RAISE(ABORT,'APPEAL_INVALID_INITIAL_VERSION') END;
  SELECT CASE WHEN NEW.class_id IS NULL OR NEW.student_id IS NULL OR NEW.exam_id IS NULL
    THEN RAISE(ABORT,'APPEAL_MISSING_SCOPE') END;
  SELECT CASE WHEN length(trim(COALESCE(NEW.content,''))) NOT BETWEEN 5 AND 2000
    THEN RAISE(ABORT,'APPEAL_INVALID_CONTENT') END;
  SELECT CASE WHEN NOT EXISTS (
      SELECT 1 FROM students s JOIN classes c ON c.id = s.class_id
      WHERE s.id = NEW.student_id AND s.class_id = NEW.class_id
        AND s.deleted_at IS NULL AND c.deleted_at IS NULL)
    THEN RAISE(ABORT,'APPEAL_STUDENT_NOT_IN_CLASS') END;
  SELECT CASE WHEN NOT EXISTS (
      SELECT 1 FROM exams e WHERE e.id = NEW.exam_id AND e.deleted_at IS NULL)
    THEN RAISE(ABORT,'APPEAL_EXAM_NOT_FOUND') END;
  SELECT CASE WHEN NEW.result_id IS NOT NULL AND NOT EXISTS (
      SELECT 1 FROM results r
      WHERE r.id = NEW.result_id AND r.student_id = NEW.student_id
        AND r.exam_id = NEW.exam_id AND r.deleted_at IS NULL)
    THEN RAISE(ABORT,'APPEAL_RESULT_MISMATCH') END;
END;

CREATE TRIGGER IF NOT EXISTS appeals_transition_guard
BEFORE UPDATE OF status, version ON appeals
BEGIN
  SELECT CASE WHEN NEW.version <> OLD.version + 1
    THEN RAISE(ABORT,'APPEAL_VERSION_MUST_INCREMENT') END;
  SELECT CASE WHEN NOT (
      (OLD.status = 'pending' AND NEW.status IN ('reviewing','cancelled'))
      OR (OLD.status = 'reviewing' AND NEW.status IN ('accepted','rejected','cancelled'))
    ) THEN RAISE(ABORT,'APPEAL_INVALID_TRANSITION') END;
  SELECT CASE WHEN NEW.status IN ('accepted','rejected')
      AND length(trim(COALESCE(NEW.resolution,''))) NOT BETWEEN 3 AND 2000
    THEN RAISE(ABORT,'APPEAL_RESOLUTION_REQUIRED') END;
END;

-- Noi dung va pham vi phuc khao khong sua sau khi gui; chi doi trang thai.
CREATE TRIGGER IF NOT EXISTS appeals_scope_immutable
BEFORE UPDATE OF class_id, student_id, exam_id, result_id, content ON appeals
BEGIN
  SELECT CASE WHEN NEW.class_id IS NOT OLD.class_id
      OR NEW.student_id IS NOT OLD.student_id
      OR NEW.exam_id IS NOT OLD.exam_id
      OR NEW.result_id IS NOT OLD.result_id
      OR NEW.content IS NOT OLD.content
    THEN RAISE(ABORT,'APPEAL_IMMUTABLE_SCOPE') END;
END;

CREATE TRIGGER IF NOT EXISTS appeals_no_delete
BEFORE DELETE ON appeals
BEGIN SELECT RAISE(ABORT,'APPEAL_IMMUTABLE'); END;

CREATE TRIGGER IF NOT EXISTS appeal_audit_no_update
BEFORE UPDATE ON appeal_audit
BEGIN SELECT RAISE(ABORT,'APPEAL_AUDIT_IMMUTABLE'); END;
CREATE TRIGGER IF NOT EXISTS appeal_audit_no_delete
BEFORE DELETE ON appeal_audit
BEGIN SELECT RAISE(ABORT,'APPEAL_AUDIT_IMMUTABLE'); END;
CREATE TRIGGER IF NOT EXISTS appeal_idem_no_update
BEFORE UPDATE ON appeal_idempotency
BEGIN SELECT RAISE(ABORT,'APPEAL_IDEMPOTENCY_IMMUTABLE'); END;
CREATE TRIGGER IF NOT EXISTS appeal_idem_no_delete
BEFORE DELETE ON appeal_idempotency
BEGIN SELECT RAISE(ABORT,'APPEAL_IDEMPOTENCY_IMMUTABLE'); END;
