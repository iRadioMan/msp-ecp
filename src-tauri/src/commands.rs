use std::collections::BTreeMap;
use std::path::PathBuf;

use msp_core::db::Db;
use msp_core::domain::models::*;
use msp_core::error::AppResult;
use msp_core::{import, service};
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

fn exports_dir(db: &Db) -> PathBuf {
    db.data_dir.join("exports")
}

// ===================== settings =====================

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<BTreeMap<String, String>> {
    service::settings_api::get_settings(&state.db)
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: String) -> AppResult<()> {
    service::settings_api::set_setting(&state.db, &key, &value)
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppResult<service::settings_api::AppInfo> {
    service::settings_api::app_info(&state.db)
}

#[tauri::command]
pub fn open_data_folder(state: State<'_, AppState>, sub: String) -> AppResult<()> {
    let sub = match sub.as_str() {
        "backups" => "backups",
        "logs" => "logs",
        "exports" => "exports",
        _ => return Err(msp_core::error::AppError::new("E_PATH", "Недопустимая папка")),
    };
    let path = state.db.data_dir.join(sub);
    if !path.exists() {
        std::fs::create_dir_all(&path)?;
    }
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(&path).spawn()?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(&path).spawn()?;
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(&path).spawn()?;
    Ok(())
}

#[tauri::command]
pub fn setup_first_run(
    state: State<'_, AppState>,
    role: String,
    provider_id: String,
    region_code: String,
    passphrase: Option<String>,
) -> AppResult<()> {
    service::settings_api::setup(&state.db, &role, &provider_id, &region_code, passphrase)?;
    if role == "central" {
        service::dictionaries::seed_defaults(&state.db)?;
    }
    Ok(())
}

#[tauri::command]
pub fn verify_passphrase_cmd(state: State<'_, AppState>, pass: String) -> AppResult<bool> {
    service::settings_api::verify_passphrase(&state.db, &pass)
}

#[tauri::command]
pub fn backup_now(state: State<'_, AppState>) -> AppResult<String> {
    Ok(state.db.backup_now("manual")?.to_string_lossy().to_string())
}

// ===================== dictionaries =====================

#[tauri::command]
pub fn list_organizations(state: State<'_, AppState>) -> AppResult<Vec<Organization>> {
    service::dictionaries::list_organizations(&state.db)
}
#[tauri::command]
pub fn upsert_organization(state: State<'_, AppState>, input: OrganizationInput) -> AppResult<Organization> {
    service::dictionaries::upsert_organization(&state.db, input)
}
#[tauri::command]
pub fn delete_organization(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::dictionaries::delete_organization(&state.db, &id)
}
#[tauri::command]
pub fn list_measures(state: State<'_, AppState>) -> AppResult<Vec<Measure>> {
    service::dictionaries::list_measures(&state.db)
}
#[tauri::command]
pub fn upsert_measure(state: State<'_, AppState>, input: MeasureInput) -> AppResult<Measure> {
    service::dictionaries::upsert_measure(&state.db, input)
}
#[tauri::command]
pub fn delete_measure(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::dictionaries::delete_measure(&state.db, &id)
}
#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>, organization_id: Option<String>) -> AppResult<Vec<Profile>> {
    service::dictionaries::list_profiles(&state.db, organization_id.as_deref())
}
#[tauri::command]
pub fn upsert_profile(state: State<'_, AppState>, input: ProfileInput) -> AppResult<Profile> {
    service::dictionaries::upsert_profile(&state.db, input)
}
#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::dictionaries::delete_profile(&state.db, &id)
}
#[tauri::command]
pub fn list_classifiers(state: State<'_, AppState>, kind: String) -> AppResult<Vec<Classifier>> {
    service::dictionaries::list_classifiers(&state.db, &kind)
}
#[tauri::command]
pub fn all_classifiers(state: State<'_, AppState>) -> AppResult<Vec<Classifier>> {
    service::dictionaries::all_classifiers(&state.db)
}
#[tauri::command]
pub fn upsert_classifier(state: State<'_, AppState>, kind: String, code: String, name: String, sort_order: i64, is_active: bool) -> AppResult<()> {
    service::dictionaries::upsert_classifier(&state.db, &kind, &code, &name, sort_order, is_active)
}
#[tauri::command]
pub fn delete_classifier(state: State<'_, AppState>, kind: String, code: String) -> AppResult<()> {
    service::dictionaries::delete_classifier(&state.db, &kind, &code)
}
#[tauri::command]
pub fn seed_defaults_cmd(state: State<'_, AppState>) -> AppResult<()> {
    service::dictionaries::seed_defaults(&state.db)
}

#[tauri::command]
pub fn import_classifiers(state: State<'_, AppState>, path: String, kind: Option<String>) -> AppResult<service::dictionaries::ClassifierImportReport> {
    service::dictionaries::import_classifiers(&state.db, std::path::Path::new(&path), kind.as_deref())
}
#[tauri::command]
pub fn export_classifiers(state: State<'_, AppState>) -> AppResult<String> {
    let p = state.db.data_dir.join("exports").join("classifiers.csv");
    service::dictionaries::export_classifiers(&state.db, &p)
}

// ===================== citizens =====================

#[tauri::command]
pub fn list_citizens(state: State<'_, AppState>, filter: CitizenFilter) -> AppResult<Vec<Citizen>> {
    service::citizens::list_citizens(&state.db, &filter)
}
#[tauri::command]
pub fn get_citizen(state: State<'_, AppState>, id: String) -> AppResult<Citizen> {
    service::citizens::get_citizen(&state.db, &id)
}
#[tauri::command]
pub fn upsert_citizen(state: State<'_, AppState>, input: CitizenInput) -> AppResult<Citizen> {
    service::citizens::upsert_citizen(&state.db, input)
}
#[tauri::command]
pub fn delete_citizen(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::citizens::delete_citizen(&state.db, &id)
}
#[tauri::command]
pub fn reissue_snils(state: State<'_, AppState>, old_id: String, new_snils: String) -> AppResult<Citizen> {
    service::citizens::reissue_snils(&state.db, &old_id, &new_snils)
}
#[tauri::command]
pub fn preview_citizens_import(state: State<'_, AppState>, path: String) -> AppResult<import::citizens::ImportPreview> {
    import::citizens::preview(&state.db, std::path::Path::new(&path))
}
#[tauri::command]
pub fn apply_citizens_import(state: State<'_, AppState>, path: String, mode: String) -> AppResult<import::citizens::ImportResult> {
    let m = match mode.as_str() {
        "fill_empty" => import::citizens::UpdateMode::FillEmpty,
        "update_all" => import::citizens::UpdateMode::UpdateAll,
        _ => import::citizens::UpdateMode::SkipExisting,
    };
    import::citizens::apply(&state.db, std::path::Path::new(&path), m)
}

// ===================== decisions =====================

#[tauri::command]
pub fn list_decisions(state: State<'_, AppState>, filter: DecisionFilter) -> AppResult<Vec<Decision>> {
    service::decisions::list_decisions(&state.db, &filter)
}
#[tauri::command]
pub fn get_decision(state: State<'_, AppState>, id: String) -> AppResult<Decision> {
    service::decisions::get_decision(&state.db, &id)
}
#[tauri::command]
pub fn upsert_decision(state: State<'_, AppState>, input: DecisionInput) -> AppResult<Decision> {
    service::decisions::upsert_decision(&state.db, &input)
}
#[tauri::command]
pub fn delete_decision(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::decisions::delete_decision(&state.db, &id)
}
#[tauri::command]
pub fn mark_decision_ready(state: State<'_, AppState>, id: String) -> AppResult<Decision> {
    service::decisions::mark_ready(&state.db, &id)
}
#[tauri::command]
pub fn validate_decision_cmd(state: State<'_, AppState>, id: String) -> AppResult<Vec<Issue>> {
    let d = service::decisions::get_decision(&state.db, &id)?;
    let org = service::dictionaries::get_organization(&state.db, &d.organization_id)?;
    let mut issues = service::decisions::decision_errors(&state.db, &d)?;
    // add warnings
    let cit = service::citizens::get_citizen(&state.db, &d.recipient_id).ok();
    let mut all = msp_core::domain::validation::validate_decision(&d, &org);
    all.extend(msp_core::domain::validation::decision_warnings(&d, cit.as_ref()));
    let _ = &mut issues;
    Ok(all)
}
#[tauri::command]
pub fn import_template(state: State<'_, AppState>, path: String, options: import::decisions_template::ImportOptions) -> AppResult<import::decisions_template::ImportReport> {
    import::decisions_template::import(&state.db, std::path::Path::new(&path), &options)
}
#[tauri::command]
pub fn set_ecp_measure_id(state: State<'_, AppState>, id: String, ecp_id: String) -> AppResult<()> {
    service::decisions::set_ecp_measure_id(&state.db, &id, &ecp_id)
}

// ===================== facts =====================

#[tauri::command]
pub fn list_facts(state: State<'_, AppState>, filter: FactFilter) -> AppResult<Vec<Fact>> {
    service::facts::list_facts(&state.db, &filter)
}
#[tauri::command]
pub fn get_fact(state: State<'_, AppState>, id: String) -> AppResult<Fact> {
    service::facts::get_fact(&state.db, &id)
}
#[tauri::command]
pub fn upsert_fact(state: State<'_, AppState>, input: FactInput) -> AppResult<Fact> {
    service::facts::upsert_fact(&state.db, &input)
}
#[tauri::command]
pub fn delete_fact(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::facts::delete_fact(&state.db, &id)
}
#[tauri::command]
pub fn set_fact_status(state: State<'_, AppState>, id: String, status: String) -> AppResult<()> {
    service::facts::set_fact_status(&state.db, &id, &status)
}
#[tauri::command]
pub fn generate_facts(state: State<'_, AppState>, org_id: String, profile_id: Option<String>, month: String) -> AppResult<service::facts::FactGenSummary> {
    service::facts::generate_from_decisions(&state.db, &org_id, profile_id.as_deref(), &month)
}
#[tauri::command]
pub fn duplicate_month(state: State<'_, AppState>, source_month: String, target_month: String, org_id: Option<String>, profile_id: Option<String>, include_exported: bool) -> AppResult<service::facts::FactGenSummary> {
    service::facts::duplicate_month(&state.db, &source_month, &target_month, org_id.as_deref(), profile_id.as_deref(), include_exported)
}
#[tauri::command]
pub fn add_missing_facts(state: State<'_, AppState>, target_month: String, org_id: String, profile_id: Option<String>) -> AppResult<service::facts::FactGenSummary> {
    service::facts::add_missing(&state.db, &target_month, &org_id, profile_id.as_deref())
}
#[tauri::command]
pub fn create_annulment(state: State<'_, AppState>, fact_id: String) -> AppResult<Fact> {
    service::facts::create_annulment(&state.db, &fact_id)
}
#[tauri::command]
pub fn validate_fact_cmd(state: State<'_, AppState>, id: String) -> AppResult<Vec<Issue>> {
    let f = service::facts::get_fact(&state.db, &id)?;
    let d = service::decisions::get_decision(&state.db, &f.decision_id)?;
    Ok(msp_core::domain::validation::validate_fact(&f, &d))
}

// ===================== exports =====================

#[tauri::command]
pub fn export_preview(state: State<'_, AppState>, kind: String, org_ids: Vec<String>, entity_ids: Option<Vec<String>>) -> AppResult<service::exports::Preflight> {
    service::exports::export_preview(&state.db, &kind, &org_ids, entity_ids)
}
#[tauri::command]
pub fn export_create(state: State<'_, AppState>, kind: String, org_ids: Vec<String>, entity_ids: Option<Vec<String>>, out_dir: Option<String>) -> AppResult<ExportBatch> {
    let dir = out_dir.map(PathBuf::from).unwrap_or_else(|| exports_dir(&state.db));
    service::exports::export_create(&state.db, &kind, &org_ids, entity_ids, &dir)
}
#[tauri::command]
pub fn batches_list(state: State<'_, AppState>) -> AppResult<Vec<ExportBatch>> {
    service::exports::list_batches(&state.db)
}
#[tauri::command]
pub fn batch_get(state: State<'_, AppState>, id: String) -> AppResult<ExportBatch> {
    service::exports::get_batch(&state.db, &id)
}
#[tauri::command]
pub fn batch_items(state: State<'_, AppState>, id: String) -> AppResult<Vec<ExportItem>> {
    service::exports::list_batch_items(&state.db, &id)
}
#[tauri::command]
pub fn batch_mark_uploaded(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::exports::mark_uploaded(&state.db, &id)
}
#[tauri::command]
pub fn batch_mark_failed(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::exports::mark_failed(&state.db, &id)
}
#[tauri::command]
pub fn batch_mark_accepted_all(state: State<'_, AppState>, id: String) -> AppResult<()> {
    service::exports::mark_accepted_all(&state.db, &id)
}
#[tauri::command]
pub fn batch_retry_rejected(state: State<'_, AppState>, id: String, out_dir: Option<String>) -> AppResult<ExportBatch> {
    let dir = out_dir.map(PathBuf::from).unwrap_or_else(|| exports_dir(&state.db));
    service::exports::retry_rejected(&state.db, &id, &dir)
}

#[derive(Serialize)]
pub struct CsvPreview {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}
#[tauri::command]
pub fn preview_csv(path: String) -> AppResult<CsvPreview> {
    let (header, rows) = msp_core::csv::reader::read_auto(std::path::Path::new(&path))?;
    Ok(CsvPreview { header, rows: rows.into_iter().take(100).collect() })
}

// ===================== protocol =====================

#[tauri::command]
pub fn protocol_preview(state: State<'_, AppState>, batch_id: String, path: String, mode: String) -> AppResult<service::protocol::ProtocolPreview> {
    service::protocol::preview(&state.db, &batch_id, std::path::Path::new(&path), &mode)
}
#[tauri::command]
pub fn protocol_apply(state: State<'_, AppState>, batch_id: String, path: String, mode: String) -> AppResult<service::protocol::ProtocolApplyResult> {
    service::protocol::apply(&state.db, &batch_id, std::path::Path::new(&path), &mode)
}
#[tauri::command]
pub fn import_measure_ids(state: State<'_, AppState>, path: String, org_id: String) -> AppResult<usize> {
    service::protocol::import_measure_ids(&state.db, std::path::Path::new(&path), &org_id)
}

// ===================== historical import =====================

#[tauri::command]
pub fn hist_create_batch(state: State<'_, AppState>) -> AppResult<service::historical::HistBatch> {
    service::historical::create_batch(&state.db)
}
#[tauri::command]
pub fn hist_batches(state: State<'_, AppState>) -> AppResult<Vec<service::historical::HistBatch>> {
    service::historical::list_batches(&state.db)
}
#[tauri::command]
pub fn hist_delete_batch(state: State<'_, AppState>, batch_id: String) -> AppResult<()> {
    service::historical::delete_batch(&state.db, &batch_id)
}
#[tauri::command]
pub fn hist_import_file(state: State<'_, AppState>, batch_id: String, kind: String, path: String) -> AppResult<service::historical::HistImportSummary> {
    service::historical::import_file(&state.db, &batch_id, &kind, std::path::Path::new(&path))
}
#[tauri::command]
pub fn hist_enrich(state: State<'_, AppState>, batch_id: String, options: service::historical::HistEnrichOptions) -> AppResult<service::historical::HistEnrichSummary> {
    service::historical::enrich(&state.db, &batch_id, &options)
}
#[tauri::command]
pub fn hist_rows(state: State<'_, AppState>, batch_id: String, filter: service::historical::HistFilter) -> AppResult<Vec<service::historical::HistRow>> {
    service::historical::list_rows(&state.db, &batch_id, &filter)
}
#[tauri::command]
pub fn hist_update_row(state: State<'_, AppState>, input: service::historical::HistRowEdit) -> AppResult<service::historical::HistRow> {
    service::historical::update_row(&state.db, &input)
}
#[tauri::command]
pub fn hist_bulk_fill(state: State<'_, AppState>, batch_id: String, patch: service::historical::HistBulkFill) -> AppResult<usize> {
    service::historical::bulk_fill(&state.db, &batch_id, &patch)
}
#[tauri::command]
pub fn hist_export(state: State<'_, AppState>, batch_id: String, out_dir: Option<String>) -> AppResult<service::historical::HistExportResult> {
    let dir = out_dir.map(PathBuf::from).unwrap_or_else(|| exports_dir(&state.db));
    service::historical::export_batch(&state.db, &batch_id, &dir, 10000)
}
#[tauri::command]
pub fn hist_exports(state: State<'_, AppState>, batch_id: String) -> AppResult<Vec<service::historical::HistExportRecord>> {
    service::historical::list_exports(&state.db, &batch_id)
}

// ===================== sync =====================

#[tauri::command]
pub fn sync_export(state: State<'_, AppState>, out_dir: Option<String>, passphrase: String, scope_org_ids: Vec<String>) -> AppResult<msp_core::sync::package::SyncExport> {
    let dir = out_dir.map(PathBuf::from).unwrap_or_else(|| state.db.data_dir.join("sync"));
    service::sync_api::sync_export(&state.db, &dir, &passphrase, &scope_org_ids)
}
#[tauri::command]
pub fn sync_preview(state: State<'_, AppState>, path: String, passphrase: String) -> AppResult<msp_core::sync::merge::SyncPreview> {
    service::sync_api::sync_preview(&state.db, std::path::Path::new(&path), &passphrase)
}
#[tauri::command]
pub fn sync_apply(state: State<'_, AppState>, path: String, passphrase: String) -> AppResult<msp_core::sync::merge::SyncApplyResult> {
    service::sync_api::sync_apply(&state.db, std::path::Path::new(&path), &passphrase)
}
