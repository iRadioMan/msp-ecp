-- Исторический импорт: отдельный staging, не смешивается с обычными решениями/фактами.

CREATE TABLE hist_batches (
  id           TEXT PRIMARY KEY,
  created_at   TEXT NOT NULL,
  facts_file   TEXT,
  registry_file TEXT,
  stats_file   TEXT,
  status       TEXT NOT NULL DEFAULT 'loaded',
  notes        TEXT
);

CREATE TABLE hist_registry (
  id             TEXT PRIMARY KEY,
  batch_id       TEXT NOT NULL REFERENCES hist_batches(id),
  lmsz_uuid      TEXT,
  lmsz_code      TEXT,
  lmsz_name      TEXT,
  kbk            TEXT,
  category_uuid  TEXT,
  category_code  TEXT,
  category_name  TEXT,
  previous_ids   TEXT,
  active_from    TEXT,
  active_to      TEXT
);
CREATE INDEX ix_hist_registry_batch ON hist_registry(batch_id);

CREATE TABLE hist_rows (
  id                 TEXT PRIMARY KEY,
  batch_id           TEXT NOT NULL REFERENCES hist_batches(id),
  group_key          TEXT NOT NULL,
  seq                INTEGER NOT NULL DEFAULT 0,
  source             TEXT,
  snils              TEXT,
  last_name          TEXT,
  first_name         TEXT,
  middle_name        TEXT,
  fio_raw            TEXT,
  birth_date         TEXT,
  lmsz_code          TEXT,
  lmsz_name          TEXT,
  local_measure_uuid TEXT,
  local_measure_code TEXT,
  local_category_uuid TEXT,
  local_category_code TEXT,
  kmsz_code          TEXT,
  onmsz_code         TEXT,
  organization_id    TEXT,
  form_code          TEXT,
  periodicity_code   TEXT,
  financing_code     TEXT,
  basis_code         TEXT,
  unit_code          TEXT,
  decision_number    TEXT,
  decision_date      TEXT,
  doc_type_code      TEXT NOT NULL DEFAULT '3',
  action_type_code   TEXT NOT NULL DEFAULT '1',
  external_measure_id TEXT,
  periods_json       TEXT NOT NULL DEFAULT '[]',
  related_json       TEXT NOT NULL DEFAULT '[]',
  extra_json         TEXT NOT NULL DEFAULT '{}',
  amount_equiv       TEXT,
  source_fact_uuid   TEXT,
  source_package_uuid TEXT,
  status             TEXT NOT NULL DEFAULT 'needs_data'
    CHECK (status IN ('needs_data','ready','exported','error')),
  missing_json       TEXT NOT NULL DEFAULT '[]',
  error_text         TEXT,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);
CREATE INDEX ix_hist_rows_batch ON hist_rows(batch_id, status);
CREATE INDEX ix_hist_rows_group ON hist_rows(batch_id, group_key);

CREATE TABLE hist_exports (
  id             TEXT PRIMARY KEY,
  batch_id       TEXT NOT NULL REFERENCES hist_batches(id),
  created_at     TEXT NOT NULL,
  files_json     TEXT NOT NULL,
  decision_count INTEGER NOT NULL
);
