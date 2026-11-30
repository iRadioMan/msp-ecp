-- МСП-Экспорт: начальная схема.
-- Все таблицы, помеченные (S), синхронизируются между узлами:
-- они несут created_at/updated_at/deleted_at/origin_node/rev.
-- Время в updated_at/created_at — UTC RFC3339 с миллисекундами.

CREATE TABLE organizations (                  -- (S)
  id             TEXT PRIMARY KEY,            -- UUIDv7
  name           TEXT NOT NULL,
  provider_id    TEXT NOT NULL,               -- ПоставщикИнформации, целое как текст
  ecp_onmsz_id   TEXT,                        -- long, идентификатор ОНМСЗ в ЕЦП
  inn            TEXT,
  kpp            TEXT,
  ogrn           TEXT,
  region_code    TEXT NOT NULL,               -- ССРФ
  oktmo          TEXT,
  address        TEXT,
  is_active      INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1,
  CHECK (inn IS NULL OR length(inn) IN (10,12)),
  CHECK (kpp IS NULL OR length(kpp) = 9),
  CHECK (ogrn IS NULL OR length(ogrn) IN (13,15))
);
CREATE UNIQUE INDEX ux_org_natural ON organizations(inn, kpp)
  WHERE deleted_at IS NULL AND inn IS NOT NULL AND inn <> '' AND kpp IS NOT NULL AND kpp <> '';
CREATE UNIQUE INDEX ux_org_onmsz ON organizations(ecp_onmsz_id)
  WHERE deleted_at IS NULL AND ecp_onmsz_id IS NOT NULL AND ecp_onmsz_id <> '';

CREATE TABLE measures (                       -- (S)
  id             TEXT PRIMARY KEY,            -- UUIDv7
  code           TEXT NOT NULL,               -- КодМСЗ
  name           TEXT NOT NULL,
  default_form_code           TEXT,
  default_periodicity_code    TEXT,
  default_financing_code      TEXT,
  default_basis_code          TEXT,
  default_unit_code           TEXT,
  default_amount              TEXT,           -- decimal как текст
  is_active      INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX ux_measure_code ON measures(code) WHERE deleted_at IS NULL;

CREATE TABLE profiles (                       -- (S) локальная мера + категория для ОНМСЗ
  id             TEXT PRIMARY KEY,            -- UUIDv7
  organization_id TEXT NOT NULL REFERENCES organizations(id),
  measure_id      TEXT NOT NULL REFERENCES measures(id),
  name            TEXT NOT NULL,
  local_measure_uuid   TEXT NOT NULL,         -- Решение_КодЛМСЗ (UUID)
  local_measure_code   TEXT NOT NULL,         -- СведенияОНазначении_ЛМСЗ
  local_category_uuid  TEXT NOT NULL,         -- КодЛокальнойКатегории (UUID)
  local_category_code  TEXT NOT NULL,         -- КатегорияПолучателяЛокальная
  form_code             TEXT NOT NULL,
  periodicity_code      TEXT NOT NULL,
  financing_code        TEXT NOT NULL,
  basis_code            TEXT NOT NULL,
  unit_code             TEXT NOT NULL,
  default_amount        TEXT NOT NULL DEFAULT '0',
  default_status_fact_code TEXT,
  fact_date_rule        TEXT NOT NULL DEFAULT 'last_day', -- first_day|last_day|manual
  default_delivery_json TEXT NOT NULL DEFAULT '{}',
  default_provider_json TEXT NOT NULL DEFAULT '{}',
  active_from TEXT, active_to TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX ux_profile_natural ON profiles(
  organization_id, measure_id, local_measure_uuid, local_category_uuid
) WHERE deleted_at IS NULL;

CREATE TABLE citizens (                       -- (S)
  id             TEXT PRIMARY KEY,            -- UUIDv5(NS_CITIZEN, snils)
  snils          TEXT NOT NULL,               -- 11 цифр
  last_name      TEXT NOT NULL,
  first_name     TEXT NOT NULL,
  middle_name    TEXT,
  birth_date     TEXT,                        -- YYYY-MM-DD
  birth_day      INTEGER,
  birth_month    INTEGER,
  birth_year     INTEGER,
  verification_state TEXT NOT NULL DEFAULT 'unverified'
    CHECK (verification_state IN ('unverified','accepted','failed')),
  verification_error TEXT,
  verified_at    TEXT,
  group_label    TEXT,
  notes          TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1,
  CHECK (birth_date IS NULL OR birth_year IS NULL),
  CHECK (birth_date IS NOT NULL OR birth_year IS NOT NULL)
);
CREATE UNIQUE INDEX ux_citizen_snils ON citizens(snils) WHERE deleted_at IS NULL;

CREATE TABLE decisions (                      -- (S)
  id             TEXT PRIMARY KEY,            -- UUIDv5(NS_DECISION, org|number|action)
  organization_id TEXT NOT NULL REFERENCES organizations(id),
  profile_id      TEXT NOT NULL REFERENCES profiles(id),
  recipient_id    TEXT NOT NULL REFERENCES citizens(id),
  measure_code    TEXT NOT NULL,
  local_measure_uuid  TEXT NOT NULL,
  local_measure_code  TEXT NOT NULL,
  local_category_uuid TEXT NOT NULL,
  local_category_code TEXT NOT NULL,
  region_code     TEXT NOT NULL,
  oktmo           TEXT,
  doc_type_code   TEXT NOT NULL,
  action_type_code TEXT NOT NULL,
  decision_number TEXT NOT NULL,
  decision_date   TEXT NOT NULL,              -- YYYY-MM-DD
  tech_datetime   TEXT NOT NULL,              -- локальное YYYY-MM-DDTHH:MM, без зоны
  basis_code      TEXT,
  application_ecp_number TEXT,
  form_code       TEXT,
  periodicity_code TEXT,
  financing_code  TEXT,
  external_measure_id TEXT,
  ecp_measure_id  TEXT,
  historical      INTEGER NOT NULL DEFAULT 0,
  periods_json    TEXT NOT NULL DEFAULT '[]',
  related_json    TEXT NOT NULL DEFAULT '[]',
  es_tru_json     TEXT NOT NULL DEFAULT '[]',
  extra_json      TEXT NOT NULL DEFAULT '{}',
  workflow_status TEXT NOT NULL DEFAULT 'draft'
    CHECK (workflow_status IN ('draft','ready','exported','accepted','rejected')),
  last_error      TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX ux_decision_natural
  ON decisions(organization_id, decision_number, action_type_code) WHERE deleted_at IS NULL;
CREATE INDEX ix_decision_measure_ext ON decisions(external_measure_id);
CREATE UNIQUE INDEX ux_decision_measure_ext_type3
  ON decisions(external_measure_id) WHERE deleted_at IS NULL AND doc_type_code = '3';
CREATE INDEX ix_decision_ecp_measure ON decisions(ecp_measure_id);
CREATE INDEX ix_decision_profile_status ON decisions(profile_id, workflow_status);

CREATE TABLE facts (                          -- (S), создаются только на central
  id             TEXT PRIMARY KEY,            -- UUIDv7
  organization_id TEXT NOT NULL REFERENCES organizations(id),
  decision_id     TEXT NOT NULL REFERENCES decisions(id),
  recipient_id    TEXT NOT NULL REFERENCES citizens(id),
  doc_type_code   TEXT NOT NULL CHECK (doc_type_code IN ('15','16')),
  fact_status_code TEXT,
  ecp_measure_id  TEXT NOT NULL,
  measure_code    TEXT NOT NULL,
  amount          TEXT,
  unit_code       TEXT,
  fact_date       TEXT,
  period_from     TEXT NOT NULL,
  period_to       TEXT NOT NULL,
  delivery_json   TEXT NOT NULL DEFAULT '{}',
  provider_json   TEXT NOT NULL DEFAULT '{}',
  reason_code     TEXT,
  reason_text     TEXT,
  revision        INTEGER NOT NULL DEFAULT 1,
  annulment_of_id TEXT REFERENCES facts(id),
  workflow_status TEXT NOT NULL DEFAULT 'draft'
    CHECK (workflow_status IN ('draft','ready','exported','accepted','rejected','annulled')),
  last_error      TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX ux_fact_natural
  ON facts(decision_id, period_from, period_to, doc_type_code, revision) WHERE deleted_at IS NULL;
CREATE INDEX ix_fact_org_period ON facts(organization_id, period_from, workflow_status);

CREATE TABLE classifiers (                    -- (S), глобальные справочники кодов
  kind       TEXT NOT NULL,
  code       TEXT NOT NULL,
  name       TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  is_active  INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT,
  origin_node TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (kind, code)
);

CREATE TABLE export_batches (                 -- только central, не синхронизируется
  id            TEXT PRIMARY KEY,             -- ИДПакета, UUIDv4
  kind          TEXT NOT NULL CHECK (kind IN ('decisions','facts')),
  provider_id   TEXT NOT NULL,
  scope_org_ids_json TEXT NOT NULL,
  period_from   TEXT, period_to TEXT,
  file_path     TEXT NOT NULL,
  file_name     TEXT NOT NULL,
  file_sha256   TEXT NOT NULL,
  row_count     INTEGER NOT NULL,
  workflow_status TEXT NOT NULL
    CHECK (workflow_status IN ('generated','uploaded','partially_accepted','accepted','failed')),
  created_at    TEXT NOT NULL, uploaded_at TEXT, protocol_imported_at TEXT,
  notes TEXT
);

CREATE TABLE export_items (                   -- только central
  id          TEXT PRIMARY KEY,               -- UUIDv7
  batch_id    TEXT NOT NULL REFERENCES export_batches(id),
  entity_type TEXT NOT NULL CHECK (entity_type IN ('decision','fact')),
  entity_id   TEXT NOT NULL,
  record_guid TEXT NOT NULL,
  item_status TEXT NOT NULL CHECK (item_status IN ('pending','accepted','rejected')),
  ecp_id      TEXT,
  error_text  TEXT,
  created_at  TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX ux_item_guid ON export_items(record_guid);
CREATE UNIQUE INDEX ux_item_entity ON export_items(batch_id, entity_type, entity_id);

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE sync_packages (
  id TEXT PRIMARY KEY, direction TEXT NOT NULL, peer_node TEXT NOT NULL,
  file_name TEXT NOT NULL, counts_json TEXT NOT NULL, conflicts_json TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE audit_log (
  id TEXT PRIMARY KEY,
  at TEXT NOT NULL,
  kind TEXT NOT NULL,
  entity_type TEXT,
  entity_id TEXT,
  message TEXT NOT NULL
);
