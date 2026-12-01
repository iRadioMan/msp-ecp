mod commands;
mod state;

use std::path::PathBuf;

use msp_core::db::Db;
use tauri::Manager;

use state::AppState;

fn resolve_data_dir(app: &tauri::App) -> PathBuf {
    if cfg!(debug_assertions) {
        if let Ok(p) = std::env::var("MSP_ECP_DATA_DIR") {
            if !p.trim().is_empty() {
                return PathBuf::from(p);
            }
        }
    }
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn init_logging(data_dir: &std::path::Path) {
    let log_dir = data_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let file_appender = tracing_appender::rolling::daily(&log_dir, "msp-ecp.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(non_blocking)
        .try_init();
    // Keep the worker alive for the process lifetime.
    Box::leak(Box::new(guard));
}

fn maybe_backup(db: &Db) {
    let dir = db.data_dir.join("backups");
    let fresh = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| e.metadata().ok().and_then(|m| m.modified().ok()))
                .any(|t| t.elapsed().map(|d| d.as_secs() < 24 * 3600).unwrap_or(false))
        })
        .unwrap_or(false);
    if !fresh {
        let _ = db.backup_now("startup");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // Tauri requires the single-instance plugin to be registered first.
    if !cfg!(debug_assertions) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
                let _ = w.unminimize();
            }
        }));
    }
    builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    builder
        .setup(|app| {
            let data_dir = resolve_data_dir(app);
            init_logging(&data_dir);
            tracing::info!("Запуск МСП-Экспорт, каталог данных: {}", data_dir.display());
            let db = Db::open(&data_dir).expect("Не удалось открыть базу данных");
            if db.get_setting("node_role").ok().flatten().as_deref() == Some("central") {
                let _ = msp_core::service::dictionaries::seed_defaults(&db);
            }
            maybe_backup(&db);
            app.manage(AppState { db });
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_title(&format!("МСП-Экспорт v{}", env!("CARGO_PKG_VERSION")));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_setting,
            commands::app_info,
            commands::open_data_folder,
            commands::setup_first_run,
            commands::verify_passphrase_cmd,
            commands::backup_now,
            commands::list_organizations,
            commands::upsert_organization,
            commands::delete_organization,
            commands::list_measures,
            commands::upsert_measure,
            commands::delete_measure,
            commands::list_profiles,
            commands::upsert_profile,
            commands::delete_profile,
            commands::list_classifiers,
            commands::all_classifiers,
            commands::upsert_classifier,
            commands::delete_classifier,
            commands::seed_defaults_cmd,
            commands::import_classifiers,
            commands::export_classifiers,
            commands::list_citizens,
            commands::get_citizen,
            commands::upsert_citizen,
            commands::delete_citizen,
            commands::reissue_snils,
            commands::preview_citizens_import,
            commands::apply_citizens_import,
            commands::list_decisions,
            commands::get_decision,
            commands::upsert_decision,
            commands::delete_decision,
            commands::mark_decision_ready,
            commands::validate_decision_cmd,
            commands::import_template,
            commands::set_ecp_measure_id,
            commands::list_facts,
            commands::get_fact,
            commands::upsert_fact,
            commands::delete_fact,
            commands::set_fact_status,
            commands::generate_facts,
            commands::duplicate_month,
            commands::add_missing_facts,
            commands::create_annulment,
            commands::validate_fact_cmd,
            commands::export_preview,
            commands::export_create,
            commands::batches_list,
            commands::batch_get,
            commands::batch_items,
            commands::batch_mark_uploaded,
            commands::batch_mark_failed,
            commands::batch_mark_accepted_all,
            commands::batch_retry_rejected,
            commands::preview_csv,
            commands::protocol_preview,
            commands::protocol_apply,
            commands::import_measure_ids,
            commands::sync_export,
            commands::sync_preview,
            commands::sync_apply,
            commands::hist_create_batch,
            commands::hist_batches,
            commands::hist_delete_batch,
            commands::hist_import_file,
            commands::hist_enrich,
            commands::hist_rows,
            commands::hist_update_row,
            commands::hist_bulk_fill,
            commands::hist_export,
            commands::hist_exports
        ])
        .run(tauri::generate_context!())
        .expect("Ошибка запуска приложения");
}
