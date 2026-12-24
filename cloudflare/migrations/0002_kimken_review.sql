-- Phan bien kimken 24/12/2026 (suy luan kimken, khong phai loi Sarah):
-- id on dinh, tien so nguyen dong, diem phan tram nguyen (centi),
-- khong xoa cung diem/hoc phi/bai nop, import bao trung source+external_id.
-- Cot REAL cu giu de tuong thich hien thi; cot *_vnd / *_centi la chuan ghi moi.

ALTER TABLE classes ADD COLUMN deleted_at TEXT;
ALTER TABLE students ADD COLUMN source TEXT;
ALTER TABLE students ADD COLUMN external_id TEXT;
ALTER TABLE students ADD COLUMN deleted_at TEXT;
ALTER TABLE questions ADD COLUMN source TEXT;
ALTER TABLE questions ADD COLUMN external_id TEXT;
ALTER TABLE questions ADD COLUMN deleted_at TEXT;
ALTER TABLE exams ADD COLUMN source TEXT;
ALTER TABLE exams ADD COLUMN external_id TEXT;
ALTER TABLE exams ADD COLUMN deleted_at TEXT;
ALTER TABLE results ADD COLUMN source TEXT;
ALTER TABLE results ADD COLUMN external_id TEXT;
ALTER TABLE results ADD COLUMN deleted_at TEXT;
ALTER TABLE results ADD COLUMN total_centi INTEGER;
ALTER TABLE gradebook ADD COLUMN source TEXT;
ALTER TABLE gradebook ADD COLUMN external_id TEXT;
ALTER TABLE gradebook ADD COLUMN deleted_at TEXT;
ALTER TABLE gradebook ADD COLUMN score_centi INTEGER;
ALTER TABLE tuition_fees ADD COLUMN source TEXT;
ALTER TABLE tuition_fees ADD COLUMN external_id TEXT;
ALTER TABLE tuition_fees ADD COLUMN deleted_at TEXT;
ALTER TABLE tuition_fees ADD COLUMN amount_due_vnd INTEGER;
ALTER TABLE tuition_fees ADD COLUMN discount_vnd INTEGER DEFAULT 0;
ALTER TABLE tuition_fees ADD COLUMN amount_paid_vnd INTEGER DEFAULT 0;
ALTER TABLE funds ADD COLUMN amount_vnd INTEGER;
ALTER TABLE funds ADD COLUMN deleted_at TEXT;
ALTER TABLE fund_payments ADD COLUMN source TEXT;
ALTER TABLE fund_payments ADD COLUMN external_id TEXT;
ALTER TABLE fund_payments ADD COLUMN deleted_at TEXT;
ALTER TABLE fund_payments ADD COLUMN amount_vnd INTEGER;
ALTER TABLE fund_expenses ADD COLUMN amount_vnd INTEGER;
ALTER TABLE fund_expenses ADD COLUMN deleted_at TEXT;
ALTER TABLE bank_transactions ADD COLUMN amount_vnd INTEGER;
ALTER TABLE bank_transactions ADD COLUMN deleted_at TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS uq_students_source_ext
  ON students(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_questions_source_ext
  ON questions(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_exams_source_ext
  ON exams(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_results_source_ext
  ON results(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_gradebook_source_ext
  ON gradebook(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_tuition_source_ext
  ON tuition_fees(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_fund_payments_source_ext
  ON fund_payments(source, external_id) WHERE source IS NOT NULL AND external_id IS NOT NULL;
