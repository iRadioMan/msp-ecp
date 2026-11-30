use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// JSON contracts stored inside TEXT columns. Every payload carries a version.
// ---------------------------------------------------------------------------

fn v1() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    #[serde(default = "v1")]
    pub v: u32,
    pub date_from: String,
    #[serde(default)]
    pub date_to: Option<String>,
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub unit_code: Option<String>,
    #[serde(default)]
    pub monetary_equivalent: Option<String>,
    #[serde(default)]
    pub monetization: Option<bool>,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RelatedPerson {
    #[serde(default = "v1")]
    pub v: u32,
    pub snils: String,
    pub last_name: String,
    pub first_name: String,
    #[serde(default)]
    pub middle_name: Option<String>,
    #[serde(default)]
    pub birth_date: Option<String>,
    #[serde(default)]
    pub birth_day: Option<u8>,
    #[serde(default)]
    pub birth_month: Option<u8>,
    #[serde(default)]
    pub birth_year: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EsTru {
    #[serde(default = "v1")]
    pub v: u32,
    pub code_tru: String,
    pub max_unit_price: Option<i64>,
    pub quantity: Option<i64>,
}

/// Реквизиты выплаты (блок 3.9 методических рекомендаций).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Delivery {
    pub v: u32,
    pub method_code: Option<String>,
    pub bik: Option<String>,
    pub account: Option<String>,
    pub ops_code: Option<String>,
    pub delivery_method_code: Option<String>,
    pub mir_card: Option<String>,
    pub org_inn: Option<String>,
    pub org_kpp: Option<String>,
    pub org_ogrn: Option<String>,
    pub address_type: Option<String>,
    pub addr_guid: Option<String>,
    pub addr_index: Option<String>,
    pub addr_region: Option<String>,
    pub addr_district: Option<String>,
    pub addr_area: Option<String>,
    pub addr_city: Option<String>,
    pub addr_intracity: Option<String>,
    pub addr_settlement: Option<String>,
    pub addr_street: Option<String>,
    pub addr_house: Option<String>,
    pub addr_building: Option<String>,
    pub addr_ownership: Option<String>,
    pub addr_corpus: Option<String>,
    pub addr_flat: Option<String>,
    pub addr_unstructured: Option<String>,
}

/// Реквизиты поставщика услуги (блок 3.13).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Provider {
    pub v: u32,
    pub inn: Option<String>,
    pub kpp: Option<String>,
    pub ogrn: Option<String>,
}

// ---------------------------------------------------------------------------
// Entities (returned to the UI).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Organization {
    pub id: String,
    pub name: String,
    pub provider_id: String,
    pub ecp_onmsz_id: Option<String>,
    pub inn: Option<String>,
    pub kpp: Option<String>,
    pub ogrn: Option<String>,
    pub region_code: String,
    pub oktmo: Option<String>,
    pub address: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Measure {
    pub id: String,
    pub code: String,
    pub name: String,
    pub default_form_code: Option<String>,
    pub default_periodicity_code: Option<String>,
    pub default_financing_code: Option<String>,
    pub default_basis_code: Option<String>,
    pub default_unit_code: Option<String>,
    pub default_amount: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub organization_id: String,
    pub measure_id: String,
    pub name: String,
    pub local_measure_uuid: String,
    pub local_measure_code: String,
    pub local_category_uuid: String,
    pub local_category_code: String,
    pub form_code: String,
    pub periodicity_code: String,
    pub financing_code: String,
    pub basis_code: String,
    pub unit_code: String,
    pub default_amount: String,
    pub default_status_fact_code: Option<String>,
    pub fact_date_rule: String,
    pub default_delivery_json: String,
    pub default_provider_json: String,
    pub active_from: Option<String>,
    pub active_to: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Citizen {
    pub id: String,
    pub snils: String,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub birth_date: Option<String>,
    pub birth_day: Option<i64>,
    pub birth_month: Option<i64>,
    pub birth_year: Option<i64>,
    pub verification_state: String,
    pub verification_error: Option<String>,
    pub verified_at: Option<String>,
    pub group_label: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    pub organization_id: String,
    pub profile_id: String,
    pub recipient_id: String,
    pub measure_code: String,
    pub local_measure_uuid: String,
    pub local_measure_code: String,
    pub local_category_uuid: String,
    pub local_category_code: String,
    pub region_code: String,
    pub oktmo: Option<String>,
    pub doc_type_code: String,
    pub action_type_code: String,
    pub decision_number: String,
    pub decision_date: String,
    pub tech_datetime: String,
    pub basis_code: Option<String>,
    pub application_ecp_number: Option<String>,
    pub form_code: Option<String>,
    pub periodicity_code: Option<String>,
    pub financing_code: Option<String>,
    pub external_measure_id: Option<String>,
    pub ecp_measure_id: Option<String>,
    pub historical: bool,
    pub periods: Vec<Period>,
    pub related: Vec<RelatedPerson>,
    pub es_tru: Vec<EsTru>,
    pub extra: BTreeMap<String, String>,
    pub workflow_status: String,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub id: String,
    pub organization_id: String,
    pub decision_id: String,
    pub recipient_id: String,
    pub doc_type_code: String,
    pub fact_status_code: Option<String>,
    pub ecp_measure_id: String,
    pub measure_code: String,
    pub amount: Option<String>,
    pub unit_code: Option<String>,
    pub fact_date: Option<String>,
    pub period_from: String,
    pub period_to: String,
    pub delivery: Delivery,
    pub provider: Provider,
    pub reason_code: Option<String>,
    pub reason_text: Option<String>,
    pub revision: i64,
    pub annulment_of_id: Option<String>,
    pub workflow_status: String,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Classifier {
    pub kind: String,
    pub code: String,
    pub name: String,
    pub sort_order: i64,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

// ---------------------------------------------------------------------------
// Input DTOs (from the UI).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OrganizationInput {
    pub id: Option<String>,
    pub name: String,
    pub provider_id: String,
    pub ecp_onmsz_id: Option<String>,
    pub inn: Option<String>,
    pub kpp: Option<String>,
    pub ogrn: Option<String>,
    pub region_code: String,
    pub oktmo: Option<String>,
    pub address: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MeasureInput {
    pub id: Option<String>,
    pub code: String,
    pub name: String,
    pub default_form_code: Option<String>,
    pub default_periodicity_code: Option<String>,
    pub default_financing_code: Option<String>,
    pub default_basis_code: Option<String>,
    pub default_unit_code: Option<String>,
    pub default_amount: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileInput {
    pub id: Option<String>,
    pub organization_id: String,
    pub measure_id: String,
    pub name: String,
    pub local_measure_uuid: String,
    pub local_measure_code: String,
    pub local_category_uuid: String,
    pub local_category_code: String,
    pub form_code: String,
    pub periodicity_code: String,
    pub financing_code: String,
    pub basis_code: String,
    pub unit_code: String,
    pub default_amount: Option<String>,
    pub default_status_fact_code: Option<String>,
    pub fact_date_rule: Option<String>,
    pub default_delivery_json: Option<String>,
    pub default_provider_json: Option<String>,
    pub active_from: Option<String>,
    pub active_to: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CitizenInput {
    pub id: Option<String>,
    pub snils: String,
    pub last_name: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub birth_date: Option<String>,
    pub birth_day: Option<i64>,
    pub birth_month: Option<i64>,
    pub birth_year: Option<i64>,
    pub group_label: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionInput {
    pub id: Option<String>,
    pub organization_id: String,
    pub profile_id: String,
    pub recipient_id: String,
    pub doc_type_code: String,
    pub action_type_code: String,
    pub decision_number: String,
    pub decision_date: String,
    pub tech_datetime: Option<String>,
    pub basis_code: Option<String>,
    pub application_ecp_number: Option<String>,
    pub form_code: Option<String>,
    pub periodicity_code: Option<String>,
    pub financing_code: Option<String>,
    pub external_measure_id: Option<String>,
    pub source_decision_id: Option<String>,
    pub ecp_measure_id: Option<String>,
    pub historical: Option<bool>,
    pub periods: Option<Vec<Period>>,
    pub related: Option<Vec<RelatedPerson>>,
    pub es_tru: Option<Vec<EsTru>>,
    pub extra: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FactInput {
    pub id: Option<String>,
    pub organization_id: String,
    pub decision_id: String,
    pub doc_type_code: String,
    pub fact_status_code: Option<String>,
    pub amount: Option<String>,
    pub unit_code: Option<String>,
    pub fact_date: Option<String>,
    pub period_from: String,
    pub period_to: String,
    pub delivery: Option<Delivery>,
    pub provider: Option<Provider>,
    pub reason_code: Option<String>,
    pub reason_text: Option<String>,
}

// ---------------------------------------------------------------------------
// Validation issues
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub severity: Severity,
    pub entity_type: String,
    pub entity_id: String,
    pub field: Option<String>,
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

impl Issue {
    pub fn error(entity_type: &str, entity_id: &str, code: &str, message: impl Into<String>) -> Self {
        Issue {
            severity: Severity::Error,
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            field: None,
            code: code.into(),
            message: message.into(),
            hint: None,
        }
    }
    pub fn warning(entity_type: &str, entity_id: &str, code: &str, message: impl Into<String>) -> Self {
        Issue { severity: Severity::Warning, ..Self::error(entity_type, entity_id, code, message) }
    }
    pub fn info(entity_type: &str, entity_id: &str, code: &str, message: impl Into<String>) -> Self {
        Issue { severity: Severity::Info, ..Self::error(entity_type, entity_id, code, message) }
    }
    pub fn field(mut self, f: impl Into<String>) -> Self {
        self.field = Some(f.into());
        self
    }
    pub fn hint(mut self, h: impl Into<String>) -> Self {
        self.hint = Some(h.into());
        self
    }
}

// ---------------------------------------------------------------------------
// Search filters
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CitizenFilter {
    pub query: Option<String>,
    pub group_label: Option<String>,
    pub verification_state: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionFilter {
    pub organization_id: Option<String>,
    pub profile_id: Option<String>,
    pub doc_type_code: Option<String>,
    pub workflow_status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub query: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FactFilter {
    pub organization_id: Option<String>,
    pub profile_id: Option<String>,
    pub month: Option<String>,
    pub workflow_status: Option<String>,
    pub query: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportBatch {
    pub id: String,
    pub kind: String,
    pub provider_id: String,
    pub scope_org_ids: Vec<String>,
    pub period_from: Option<String>,
    pub period_to: Option<String>,
    pub file_path: String,
    pub file_name: String,
    pub file_sha256: String,
    pub row_count: i64,
    pub workflow_status: String,
    pub created_at: String,
    pub uploaded_at: Option<String>,
    pub protocol_imported_at: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportItem {
    pub id: String,
    pub batch_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub record_guid: String,
    pub item_status: String,
    pub ecp_id: Option<String>,
    pub error_text: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}
