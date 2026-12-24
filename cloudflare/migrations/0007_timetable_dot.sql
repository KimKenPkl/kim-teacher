-- Thoi khoa bieu + hoc bu + doi soat chuyen can (huong Dot de xuat vong
-- truoc, viet lai Rust cho schema loi INTEGER id cua KIM Teacher, 24/12/2026).
-- Bo 40-8-6 theo yeu cau thay: module nay khong cham diem.
-- slot = tiet co dinh theo thu (2-8, 8=Chu nhat) + tiet (1-20), hieu luc
-- tu effective_from den effective_to (NULL = chua ket thuc).
-- occurrence = tiet theo ngay cu the: makeup/extra/exam them tiet,
-- holiday xoa tiet thuong ngay do, reschedule doi tiet sang ngay khac
-- (replaces_date/replaces_period chi tiet goc bi thay).
-- Moi thay doi la mot revision bat bien kem actor/time/reason/idempotency;
-- revision chinh la audit. Khong hard delete, ke ca huy.
CREATE TABLE IF NOT EXISTS kttt_items (
  id TEXT PRIMARY KEY NOT NULL CHECK(length(id) BETWEEN 1 AND 128),
  class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE RESTRICT,
  item_kind TEXT NOT NULL CHECK(item_kind IN ('slot','occurrence')),
  weekday INTEGER CHECK(weekday IS NULL OR weekday BETWEEN 2 AND 8),
  period INTEGER NOT NULL CHECK(typeof(period)='integer' AND period BETWEEN 1 AND 20),
  lesson_date TEXT CHECK(lesson_date IS NULL OR (length(lesson_date)=10
    AND lesson_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
    AND date(lesson_date,'+0 days') IS lesson_date)),
  effective_from TEXT CHECK(effective_from IS NULL OR (length(effective_from)=10
    AND effective_from GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
    AND date(effective_from,'+0 days') IS effective_from)),
  CHECK((item_kind='slot' AND weekday IS NOT NULL AND effective_from IS NOT NULL
         AND lesson_date IS NULL)
     OR (item_kind='occurrence' AND lesson_date IS NOT NULL
         AND weekday IS NULL AND effective_from IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS kttt_slot_unique
  ON kttt_items(class_id, weekday, period, effective_from)
  WHERE item_kind='slot';
CREATE UNIQUE INDEX IF NOT EXISTS kttt_occurrence_unique
  ON kttt_items(class_id, lesson_date, period)
  WHERE item_kind='occurrence';
CREATE TABLE IF NOT EXISTS kttt_revisions (
  item_id TEXT NOT NULL REFERENCES kttt_items(id) ON DELETE RESTRICT,
  version INTEGER NOT NULL CHECK(typeof(version)='integer' AND version BETWEEN 1 AND 2147483647),
  action TEXT NOT NULL CHECK(action IN ('create','edit','cancel','reopen')),
  status TEXT NOT NULL CHECK(status IN ('active','cancelled')),
  kind TEXT NOT NULL CHECK(kind IN ('regular','makeup','extra','reschedule','holiday','exam')),
  subject TEXT NOT NULL CHECK(length(subject) <= 120),
  room TEXT NOT NULL CHECK(length(room) <= 60),
  teacher_name TEXT NOT NULL CHECK(length(teacher_name) <= 120),
  effective_to TEXT CHECK(effective_to IS NULL OR (length(effective_to)=10
    AND effective_to GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
    AND date(effective_to,'+0 days') IS effective_to)),
  replaces_date TEXT CHECK(replaces_date IS NULL OR (length(replaces_date)=10
    AND replaces_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
    AND date(replaces_date,'+0 days') IS replaces_date)),
  replaces_period INTEGER CHECK(replaces_period IS NULL
    OR replaces_period BETWEEN 1 AND 20),
  note TEXT NOT NULL CHECK(length(note) <= 500),
  reason TEXT NOT NULL CHECK(length(reason) <= 500),
  actor_user_id INTEGER,
  actor_email TEXT NOT NULL CHECK(length(actor_email) BETWEEN 1 AND 254),
  actor_role TEXT NOT NULL CHECK(length(actor_role) BETWEEN 1 AND 64),
  idem_key TEXT NOT NULL CHECK(length(idem_key) BETWEEN 1 AND 128),
  request_hash TEXT NOT NULL CHECK(length(request_hash)=64
    AND request_hash NOT GLOB '*[^0-9a-f]*'),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  PRIMARY KEY(item_id, version),
  UNIQUE(actor_email, idem_key),
  CHECK(action='create' OR length(trim(reason)) > 0),
  CHECK(kind='holiday' OR length(trim(subject)) > 0),
  CHECK(kind <> 'reschedule' OR (replaces_date IS NOT NULL AND replaces_period IS NOT NULL)),
  CHECK(kind = 'reschedule' OR (replaces_date IS NULL AND replaces_period IS NULL))
);
CREATE TRIGGER IF NOT EXISTS kttt_revision_guard BEFORE INSERT ON kttt_revisions BEGIN
  SELECT CASE WHEN NEW.version <> COALESCE(
    (SELECT MAX(version) FROM kttt_revisions WHERE item_id=NEW.item_id),0)+1
    THEN RAISE(ABORT,'KTTT_STALE_VERSION') END;
  SELECT CASE WHEN NOT (
    (NEW.version=1 AND NEW.action='create' AND NEW.status='active')
    OR (NEW.version>1 AND EXISTS (
      SELECT 1 FROM kttt_revisions p
      WHERE p.item_id=NEW.item_id AND p.version=NEW.version-1 AND (
        (NEW.action='edit' AND p.status='active' AND NEW.status='active')
        OR (NEW.action='cancel' AND p.status='active' AND NEW.status='cancelled')
        OR (NEW.action='reopen' AND p.status='cancelled' AND NEW.status='active')
      )
    ))
  ) THEN RAISE(ABORT,'KTTT_STATE') END;
  -- Loai tiet khong doi sau khi tao (regular/makeup/... giu nguyen).
  SELECT CASE WHEN NEW.version>1 AND EXISTS (
    SELECT 1 FROM kttt_revisions p
    WHERE p.item_id=NEW.item_id AND p.version=NEW.version-1 AND p.kind <> NEW.kind
  ) THEN RAISE(ABORT,'KTTT_STATE') END;
  -- Huy/mo lai khong sua noi dung, chi doi trang thai kem ly do.
  SELECT CASE WHEN NEW.action IN ('cancel','reopen') AND EXISTS (
    SELECT 1 FROM kttt_revisions p
    WHERE p.item_id=NEW.item_id AND p.version=NEW.version-1 AND (
      p.subject <> NEW.subject OR p.room <> NEW.room
      OR p.teacher_name <> NEW.teacher_name
      OR p.effective_to IS NOT NEW.effective_to
      OR p.replaces_date IS NOT NEW.replaces_date
      OR p.replaces_period IS NOT NEW.replaces_period
      OR p.note <> NEW.note)
  ) THEN RAISE(ABORT,'KTTT_STATE') END;
END;
CREATE TRIGGER IF NOT EXISTS kttt_item_no_update BEFORE UPDATE ON kttt_items BEGIN
  SELECT RAISE(ABORT,'KTTT_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS kttt_item_no_delete BEFORE DELETE ON kttt_items BEGIN
  SELECT RAISE(ABORT,'KTTT_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS kttt_revision_no_update BEFORE UPDATE ON kttt_revisions BEGIN
  SELECT RAISE(ABORT,'KTTT_IMMUTABLE');
END;
CREATE TRIGGER IF NOT EXISTS kttt_revision_no_delete BEFORE DELETE ON kttt_revisions BEGIN
  SELECT RAISE(ABORT,'KTTT_IMMUTABLE');
END;
CREATE VIEW IF NOT EXISTS kttt_audit AS
  SELECT i.class_id, i.item_kind, i.weekday, i.period, i.lesson_date,
    i.effective_from, r.*
  FROM kttt_revisions r JOIN kttt_items i ON i.id = r.item_id;
CREATE VIEW IF NOT EXISTS kttt_current AS
  SELECT i.id, i.class_id, i.item_kind, i.weekday, i.period, i.lesson_date,
    i.effective_from, r.version, r.action, r.status, r.kind, r.subject,
    r.room, r.teacher_name, r.effective_to, r.replaces_date,
    r.replaces_period, r.note, r.reason, r.actor_user_id, r.actor_email,
    r.actor_role, r.created_at
  FROM kttt_items i JOIN kttt_revisions r ON r.item_id = i.id
  WHERE r.version = (SELECT MAX(p.version) FROM kttt_revisions p
                     WHERE p.item_id = i.id);
