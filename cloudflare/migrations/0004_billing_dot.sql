-- KIM Teacher billing v1 (module Dot ban giao 24/12/2026, tich hop Rust Worker).
-- So cai append-only hoc phi/quy: khong UPDATE/DELETE, sua sai bang but toan dao.
-- class_id/student_id TEXT opaque (core integer id duoc cast sang text o API),
-- membership hoc sinh-lop kiem o Worker truoc khi ghi. Tien so nguyen VND.
-- Guard so du nam trong trigger, ghi bang D1 batch nguyen tu + idempotency.
CREATE TABLE billing_charges (
  id TEXT PRIMARY KEY NOT NULL,
  class_id TEXT NOT NULL CHECK(length(class_id) BETWEEN 1 AND 128),
  student_id TEXT NOT NULL CHECK(length(student_id) BETWEEN 1 AND 128),
  period TEXT NOT NULL CHECK(length(period) BETWEEN 1 AND 64),
  label TEXT NOT NULL CHECK(length(label) BETWEEN 1 AND 200),
  created_by TEXT NOT NULL,
  UNIQUE(id,class_id,student_id,period)
);
CREATE INDEX billing_charges_class_period_student ON billing_charges(class_id,period,student_id,id);

CREATE TABLE billing_entries (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  id TEXT NOT NULL UNIQUE,
  class_id TEXT NOT NULL CHECK(length(class_id) BETWEEN 1 AND 128),
  period TEXT NOT NULL CHECK(length(period) BETWEEN 1 AND 64),
  student_id TEXT CHECK(student_id IS NULL OR length(student_id) BETWEEN 1 AND 128),
  charge_id TEXT,
  kind TEXT NOT NULL CHECK(kind IN ('charge','payment','adjust_up','adjust_down','refund','fund_in','fund_out','reverse')),
  amount_vnd INTEGER NOT NULL CHECK(typeof(amount_vnd)='integer' AND amount_vnd BETWEEN 1 AND 1000000000000),
  due_delta INTEGER NOT NULL CHECK(typeof(due_delta)='integer' AND abs(due_delta)<=amount_vnd),
  paid_delta INTEGER NOT NULL CHECK(typeof(paid_delta)='integer' AND abs(paid_delta)<=amount_vnd),
  fund_delta INTEGER NOT NULL CHECK(typeof(fund_delta)='integer' AND abs(fund_delta)<=amount_vnd),
  reverses_id TEXT UNIQUE REFERENCES billing_entries(id) ON DELETE RESTRICT,
  note TEXT NOT NULL CHECK(length(note) BETWEEN 1 AND 500),
  actor_id TEXT NOT NULL CHECK(length(actor_id) BETWEEN 1 AND 128),
  actor_role TEXT NOT NULL CHECK(length(actor_role) BETWEEN 1 AND 64),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  FOREIGN KEY(charge_id,class_id,student_id,period)
    REFERENCES billing_charges(id,class_id,student_id,period) ON DELETE RESTRICT,
  CHECK(charge_id IS NULL OR student_id IS NOT NULL),
  CHECK(
    (kind IN ('charge','adjust_up','adjust_down','payment','refund') AND charge_id IS NOT NULL AND reverses_id IS NULL)
    OR (kind='fund_in' AND charge_id IS NULL AND reverses_id IS NULL)
    OR (kind='fund_out' AND charge_id IS NULL AND student_id IS NULL AND reverses_id IS NULL)
    OR (kind='reverse' AND reverses_id IS NOT NULL)
  ),
  CHECK(
    (kind IN ('charge','adjust_up') AND due_delta=amount_vnd AND paid_delta=0 AND fund_delta=0)
    OR (kind='adjust_down' AND due_delta=-amount_vnd AND paid_delta=0 AND fund_delta=0)
    OR (kind='payment' AND due_delta=0 AND paid_delta=amount_vnd AND fund_delta=0)
    OR (kind='refund' AND due_delta=0 AND paid_delta=-amount_vnd AND fund_delta=0)
    OR (kind='fund_in' AND due_delta=0 AND paid_delta=0 AND fund_delta=amount_vnd)
    OR (kind='fund_out' AND due_delta=0 AND paid_delta=0 AND fund_delta=-amount_vnd)
    OR (kind='reverse' AND abs(due_delta)+abs(paid_delta)+abs(fund_delta)=amount_vnd)
  )
);
CREATE UNIQUE INDEX billing_one_initial_charge ON billing_entries(charge_id) WHERE kind='charge';
CREATE INDEX billing_entries_charge_seq ON billing_entries(charge_id,seq);
CREATE INDEX billing_entries_class_period_seq ON billing_entries(class_id,period,seq);
CREATE INDEX billing_entries_student_seq ON billing_entries(class_id,period,student_id,seq);
CREATE INDEX billing_entries_fund ON billing_entries(class_id,period,seq) WHERE charge_id IS NULL;

CREATE TABLE billing_idempotency (
  actor_id TEXT NOT NULL,
  idem_key TEXT NOT NULL CHECK(length(idem_key) BETWEEN 1 AND 128),
  request_hash TEXT NOT NULL CHECK(length(request_hash)=64),
  entry_id TEXT NOT NULL UNIQUE REFERENCES billing_entries(id) ON DELETE RESTRICT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  PRIMARY KEY(actor_id,idem_key)
);
CREATE TABLE billing_audit (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  entry_id TEXT NOT NULL UNIQUE REFERENCES billing_entries(id) ON DELETE RESTRICT,
  class_id TEXT NOT NULL,
  actor_id TEXT NOT NULL,
  actor_role TEXT NOT NULL,
  event TEXT NOT NULL CHECK(event='posted'),
  created_at TEXT NOT NULL
);
CREATE INDEX billing_audit_class_seq ON billing_audit(class_id,seq);

-- No application-side read-then-write balance check is authoritative.
-- Triggers execute inside the same serialized D1 write as INSERT.
CREATE TRIGGER billing_guard BEFORE INSERT ON billing_entries BEGIN
  SELECT CASE WHEN NEW.kind='reverse' AND NOT EXISTS (
    SELECT 1 FROM billing_entries e WHERE e.id=NEW.reverses_id
      AND e.kind<>'reverse'
      AND e.class_id=NEW.class_id AND e.period=NEW.period
      AND e.student_id IS NEW.student_id AND e.charge_id IS NEW.charge_id
      AND e.amount_vnd=NEW.amount_vnd
      AND e.due_delta=-NEW.due_delta AND e.paid_delta=-NEW.paid_delta AND e.fund_delta=-NEW.fund_delta
  ) THEN RAISE(ABORT,'BILL_INVALID_REVERSE') END;
  SELECT CASE WHEN NEW.kind='reverse' AND EXISTS(
    SELECT 1 FROM billing_entries WHERE reverses_id=NEW.reverses_id
  ) THEN RAISE(ABORT,'BILL_ALREADY_REVERSED') END;
  SELECT CASE WHEN NEW.charge_id IS NOT NULL AND NEW.kind<>'charge' AND NOT EXISTS(
    SELECT 1 FROM billing_entries WHERE charge_id=NEW.charge_id AND kind='charge'
  ) THEN RAISE(ABORT,'BILL_NO_INITIAL_CHARGE') END;
  SELECT CASE WHEN NEW.charge_id IS NOT NULL AND EXISTS(
    SELECT 1 FROM billing_entries c JOIN billing_entries r ON r.reverses_id=c.id
      WHERE c.charge_id=NEW.charge_id AND c.kind='charge'
  ) THEN RAISE(ABORT,'BILL_CHARGE_VOIDED') END;
  -- Void charge only when no net payment and net assessed amount equals the original charge.
  SELECT CASE WHEN NEW.kind='reverse' AND EXISTS (
    SELECT 1 FROM billing_entries e WHERE e.id=NEW.reverses_id AND e.kind='charge'
  ) AND (
    (SELECT COALESCE(SUM(paid_delta),0) FROM billing_entries WHERE charge_id=NEW.charge_id)<>0
    OR (SELECT COALESCE(SUM(due_delta),0) FROM billing_entries WHERE charge_id=NEW.charge_id)<>NEW.amount_vnd
  ) THEN RAISE(ABORT,'BILL_VOID_REQUIRES_SETTLEMENT') END;
  -- Due, received and outstanding never go below zero.
  SELECT CASE WHEN NEW.charge_id IS NOT NULL AND (
    (SELECT COALESCE(SUM(paid_delta),0) FROM billing_entries WHERE charge_id=NEW.charge_id)+NEW.paid_delta<0
  ) THEN RAISE(ABORT,'BILL_REFUND_EXCEEDS_PAID') END;
  SELECT CASE WHEN NEW.charge_id IS NOT NULL AND (
    (SELECT COALESCE(SUM(due_delta),0) FROM billing_entries WHERE charge_id=NEW.charge_id)+NEW.due_delta<0
    OR (SELECT COALESCE(SUM(due_delta-paid_delta),0) FROM billing_entries WHERE charge_id=NEW.charge_id)+NEW.due_delta-NEW.paid_delta<0
  ) THEN RAISE(ABORT,'BILL_EXCEEDS_OUTSTANDING') END;
  SELECT CASE WHEN NEW.charge_id IS NULL AND (
    (SELECT COALESCE(SUM(fund_delta),0) FROM billing_entries WHERE class_id=NEW.class_id AND period=NEW.period AND charge_id IS NULL)+NEW.fund_delta<0
  ) THEN RAISE(ABORT,'BILL_INSUFFICIENT_FUND') END;
  -- Bound gross volume per class/period so all report integer sums fit JS safe integer.
  SELECT CASE WHEN
    (SELECT COALESCE(SUM(amount_vnd),0) FROM billing_entries WHERE class_id=NEW.class_id AND period=NEW.period)+NEW.amount_vnd>9000000000000000
  THEN RAISE(ABORT,'BILL_TOTAL_LIMIT') END;
END;
CREATE TRIGGER billing_post_audit AFTER INSERT ON billing_entries BEGIN
  INSERT INTO billing_audit(entry_id,class_id,actor_id,actor_role,event,created_at)
  VALUES(NEW.id,NEW.class_id,NEW.actor_id,NEW.actor_role,'posted',NEW.created_at);
END;
-- Ledger is append-only. Reversal is a new journal row.
CREATE TRIGGER billing_entries_no_update BEFORE UPDATE ON billing_entries BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_entries_no_delete BEFORE DELETE ON billing_entries BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_charges_no_update BEFORE UPDATE ON billing_charges BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_charges_no_delete BEFORE DELETE ON billing_charges BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_audit_no_update BEFORE UPDATE ON billing_audit BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_audit_no_delete BEFORE DELETE ON billing_audit BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_idem_no_update BEFORE UPDATE ON billing_idempotency BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;
CREATE TRIGGER billing_idem_no_delete BEFORE DELETE ON billing_idempotency BEGIN SELECT RAISE(ABORT,'BILL_IMMUTABLE'); END;

CREATE VIEW billing_receivables AS
 SELECT c.id,c.class_id,c.student_id,c.period,c.label,
   SUM(e.due_delta) assessed_vnd,SUM(e.paid_delta) paid_vnd,
   SUM(e.due_delta-e.paid_delta) outstanding_vnd,
   CASE WHEN EXISTS(SELECT 1 FROM billing_entries x JOIN billing_entries r ON r.reverses_id=x.id WHERE x.charge_id=c.id AND x.kind='charge') THEN 'voided'
        WHEN SUM(e.due_delta-e.paid_delta)=0 THEN 'settled' ELSE 'open' END status
 FROM billing_charges c JOIN billing_entries e ON e.charge_id=c.id GROUP BY c.id;
CREATE VIEW billing_fund_transactions AS SELECT * FROM billing_entries WHERE charge_id IS NULL;
CREATE VIEW billing_adjustments AS SELECT * FROM billing_entries WHERE kind IN ('adjust_up','adjust_down','refund','reverse');
CREATE VIEW billing_entry_status AS SELECT e.*,
 CASE WHEN e.kind='reverse' THEN 'reversal'
      WHEN EXISTS(SELECT 1 FROM billing_entries r WHERE r.reverses_id=e.id)
        THEN CASE WHEN e.kind='charge' THEN 'voided' ELSE 'reversed' END
      ELSE 'posted' END status
 FROM billing_entries e;
