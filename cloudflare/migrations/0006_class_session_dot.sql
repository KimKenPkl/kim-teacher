-- Diem danh theo tiet + So dau bai dung chung du lieu (module Dot, viet lai
-- cho schema loi INTEGER id cua KIM Teacher, 24/12/2026).
-- Mot session = mot lop + ngay + tiet. Moi thay doi la mot revision bat bien
-- chup day du marks; revision chinh la audit (actor/time/reason) va giu
-- idempotency key + hash. Khong hard delete, ke ca huy tiet.
-- marks_json: [{"student_id":<int>,"status":"present|late|excused_absent|
-- unexcused_absent|unmarked","note":"..."}] chup tu roster lop luc tao tiet.
CREATE TABLE IF NOT EXISTS ktcs_sessions (
  id TEXT PRIMARY KEY NOT NULL CHECK(length(id) BETWEEN 1 AND 128),
  class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  lesson_date TEXT NOT NULL CHECK(length(lesson_date)=10
    AND lesson_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
    AND date(lesson_date,'+0 days') IS lesson_date),
  period INTEGER NOT NULL CHECK(typeof(period)='integer' AND period BETWEEN 1 AND 20),
  UNIQUE(class_id, lesson_date, period)
);
CREATE TABLE IF NOT EXISTS ktcs_revisions (
  session_id TEXT NOT NULL REFERENCES ktcs_sessions(id) ON DELETE RESTRICT,
  version INTEGER NOT NULL CHECK(typeof(version)='integer' AND version BETWEEN 1 AND 2147483647),
  action TEXT NOT NULL CHECK(action IN ('create','edit','finalize','cancel','reopen')),
  status TEXT NOT NULL CHECK(status IN ('draft','finalized','cancelled')),
  subject TEXT NOT NULL CHECK(length(trim(subject)) BETWEEN 1 AND 120),
  lesson TEXT NOT NULL CHECK(length(lesson) <= 500),
  comment TEXT NOT NULL CHECK(length(comment) <= 1000),
  marks_json TEXT NOT NULL CHECK(json_valid(marks_json) AND length(marks_json) <= 100000),
  reason TEXT NOT NULL CHECK(length(reason) <= 500),
  actor_user_id INTEGER,
  actor_email TEXT NOT NULL CHECK(length(actor_email) BETWEEN 1 AND 254),
  actor_role TEXT NOT NULL CHECK(length(actor_role) BETWEEN 1 AND 64),
  idem_key TEXT NOT NULL CHECK(length(idem_key) BETWEEN 1 AND 128),
  request_hash TEXT NOT NULL CHECK(length(request_hash)=64
    AND request_hash NOT GLOB '*[^0-9a-f]*'),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  PRIMARY KEY(session_id, version),
  UNIQUE(actor_email, idem_key),
  CHECK(action NOT IN ('edit','cancel','reopen') OR length(trim(reason)) > 0),
  CHECK(status <> 'finalized' OR length(trim(lesson)) > 0)
);
CREATE TRIGGER IF NOT EXISTS ktcs_revision_guard BEFORE INSERT ON ktcs_revisions BEGIN
  SELECT CASE WHEN NEW.version <> COALESCE(
    (SELECT MAX(version) FROM ktcs_revisions WHERE session_id=NEW.session_id),0)+1
    THEN RAISE(ABORT,'KTCS_STALE_VERSION') END;
  SELECT CASE WHEN NOT (
    (NEW.version=1 AND NEW.action='create' AND NEW.status='draft')
    OR (NEW.version>1 AND EXISTS (
      SELECT 1 FROM ktcs_revisions p
      WHERE p.session_id=NEW.session_id AND p.version=NEW.version-1 AND (
        (NEW.action='edit' AND p.status IN ('draft','finalized') AND NEW.status=p.status)
        OR (NEW.action='finalize' AND p.status='draft' AND NEW.status='finalized')
        OR (NEW.action='cancel' AND p.status IN ('draft','finalized') AND NEW.status='cancelled')
        OR (NEW.action='reopen' AND p.status='cancelled' AND NEW.status='draft')
      )
    ))
  ) THEN RAISE(ABORT,'KTCS_STATE') END;
  SELECT CASE WHEN json_type(NEW.marks_json) IS NOT 'array'
    OR json_array_length(NEW.marks_json) NOT BETWEEN 1 AND 100
    THEN RAISE(ABORT,'KTCS_MARKS') END;
  SELECT CASE WHEN EXISTS (
    SELECT 1 FROM json_each(NEW.marks_json) j WHERE
      j.type <> 'object'
      OR json_type(j.value,'$.student_id') IS NOT 'integer'
      OR json_extract(j.value,'$.student_id') <= 0
      OR json_type(j.value,'$.status') IS NOT 'text'
      OR json_extract(j.value,'$.status') NOT IN
        ('unmarked','present','late','excused_absent','unexcused_absent')
      OR json_type(j.value,'$.note') IS NOT 'text'
      OR length(json_extract(j.value,'$.note')) > 300
  ) THEN RAISE(ABORT,'KTCS_MARKS') END;
  SELECT CASE WHEN (SELECT COUNT(DISTINCT json_extract(value,'$.student_id'))
      FROM json_each(NEW.marks_json)) <> json_array_length(NEW.marks_json)
    THEN RAISE(ABORT,'KTCS_DUPLICATE_STUDENT') END;
  -- Roster chup luc tao giu nguyen ke ca khi hoc sinh chuyen lop sau nay.
  SELECT CASE WHEN NEW.version>1 AND EXISTS (
    SELECT 1 FROM ktcs_revisions p
    WHERE p.session_id=NEW.session_id AND p.version=NEW.version-1
    AND (json_array_length(p.marks_json) <> json_array_length(NEW.marks_json)
      OR EXISTS (SELECT 1 FROM json_each(p.marks_json) old
        WHERE NOT EXISTS (SELECT 1 FROM json_each(NEW.marks_json) new
          WHERE json_extract(new.value,'$.student_id')
              = json_extract(old.value,'$.student_id'))))
  ) THEN RAISE(ABORT,'KTCS_ROSTER_CHANGED') END;
  SELECT CASE WHEN NEW.status='finalized' AND EXISTS (
    SELECT 1 FROM json_each(NEW.marks_json)
    WHERE json_extract(value,'$.status')='unmarked'
  ) THEN RAISE(ABORT,'KTCS_INCOMPLETE') END;
  SELECT CASE WHEN NEW.action IN ('finalize','cancel','reopen') AND EXISTS (
    SELECT 1 FROM ktcs_revisions p
    WHERE p.session_id=NEW.session_id AND p.version=NEW.version-1
    AND (p.marks_json <> NEW.marks_json OR p.subject <> NEW.subject
      OR p.lesson <> NEW.lesson OR p.comment <> NEW.comment)
  ) THEN RAISE(ABORT,'KTCS_STATE') END;
END;
CREATE TRIGGER IF NOT EXISTS ktcs_session_no_update BEFORE UPDATE ON ktcs_sessions BEGIN
  SELECT RAISE(ABORT,'KTCS_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS ktcs_session_no_delete BEFORE DELETE ON ktcs_sessions BEGIN
  SELECT RAISE(ABORT,'KTCS_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS ktcs_revision_no_update BEFORE UPDATE ON ktcs_revisions BEGIN
  SELECT RAISE(ABORT,'KTCS_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS ktcs_revision_no_delete BEFORE DELETE ON ktcs_revisions BEGIN
  SELECT RAISE(ABORT,'KTCS_IMMUTABLE');
END;
-- Moi revision la mot su kien audit gom noi dung goc, actor, thoi gian, ly do.
CREATE VIEW IF NOT EXISTS ktcs_audit AS
  SELECT s.class_id, s.lesson_date, s.period, r.*
  FROM ktcs_revisions r JOIN ktcs_sessions s ON s.id = r.session_id;
CREATE VIEW IF NOT EXISTS ktcs_current AS
  SELECT s.id, s.class_id, s.lesson_date, s.period, r.version, r.action,
    r.status, r.subject, r.lesson, r.comment, r.marks_json, r.reason,
    r.actor_user_id, r.actor_email, r.actor_role, r.created_at
  FROM ktcs_sessions s JOIN ktcs_revisions r ON r.session_id = s.id
  WHERE r.version = (SELECT MAX(p.version) FROM ktcs_revisions p
                     WHERE p.session_id = s.id);
CREATE VIEW IF NOT EXISTS ktcs_current_marks AS
  SELECT c.id AS session_id, c.class_id, c.lesson_date, c.period,
    c.status AS session_status,
    json_extract(m.value,'$.student_id') AS student_id,
    json_extract(m.value,'$.status') AS attendance_status,
    json_extract(m.value,'$.note') AS note
  FROM ktcs_current c JOIN json_each(c.marks_json) m;
