use rusqlite::{params, Row};
use std::path::Path;

use serde::Serialize;

use crate::import::excel::{norm_header, read_table_strings};

use crate::db::{now_utc, Db};
use crate::domain::checks;
use crate::domain::models::{
    Classifier, Measure, MeasureInput, Organization, OrganizationInput, Profile, ProfileInput,
};
use crate::error::{AppError, AppResult};

use super::common::{get_bool, normalize_opt, require_central};

// ============================ Organizations ============================

fn map_org(r: &Row) -> rusqlite::Result<Organization> {
    Ok(Organization {
        id: r.get(0)?,
        name: r.get(1)?,
        provider_id: r.get(2)?,
        ecp_onmsz_id: r.get(3)?,
        inn: r.get(4)?,
        kpp: r.get(5)?,
        ogrn: r.get(6)?,
        region_code: r.get(7)?,
        oktmo: r.get(8)?,
        address: r.get(9)?,
        is_active: get_bool(r, 10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

const ORG_COLS: &str = "id,name,provider_id,ecp_onmsz_id,inn,kpp,ogrn,region_code,oktmo,address,is_active,created_at,updated_at";

pub fn list_organizations(db: &Db) -> AppResult<Vec<Organization>> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {ORG_COLS} FROM organizations WHERE deleted_at IS NULL ORDER BY name");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], map_org)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_organization(db: &Db, id: &str) -> AppResult<Organization> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {ORG_COLS} FROM organizations WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_org)
        .map_err(|_| AppError::not_found("ОНМСЗ"))
}

pub fn upsert_organization(db: &Db, input: OrganizationInput) -> AppResult<Organization> {
    require_central(db)?;
    let name = checks::norm_name(&input.name);
    if name.is_empty() {
        return Err(AppError::validation("Не заполнено наименование ОНМСЗ"));
    }
    let inn = normalize_opt(&input.inn);
    let kpp = normalize_opt(&input.kpp);
    let ogrn = normalize_opt(&input.ogrn);
    // Reject malformed requisites outright (import shows the error and blocks).
    if let Some(v) = &inn {
        if !checks::inn_valid(v) {
            return Err(AppError::new("E_INN", "Неверный ИНН (10 или 12 цифр, контрольная сумма)"));
        }
    }
    if let Some(v) = &kpp {
        if !checks::kpp_valid(v) {
            return Err(AppError::new("E_KPP", "Неверный КПП (9 символов)"));
        }
    }
    if let Some(v) = &ogrn {
        if !checks::ogrn_valid(v) {
            return Err(AppError::new("E_OGRN", "Неверный ОГРН (13 или 15 цифр)"));
        }
    }
    let ecp = normalize_opt(&input.ecp_onmsz_id);
    if ecp.is_none() && (inn.is_none() || kpp.is_none() || ogrn.is_none()) {
        // Allowed to save a draft, but export will block; here just warn via validation later.
    }
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;
    let is_active = input.is_active.unwrap_or(true) as i64;
    match input.id {
        Some(id) if !id.is_empty() => {
            conn.execute(
                "UPDATE organizations SET name=?2,provider_id=?3,ecp_onmsz_id=?4,inn=?5,kpp=?6,ogrn=?7,region_code=?8,oktmo=?9,address=?10,is_active=?11,updated_at=?12,origin_node=?13,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
                params![id, name, input.provider_id.trim(), ecp, inn, kpp, ogrn, input.region_code.trim(), normalize_opt(&input.oktmo), normalize_opt(&input.address), is_active, now, node],
            )?;
            get_organization(db, &id)
        }
        _ => {
            let id = uuid::Uuid::now_v7().to_string();
            conn.execute(
                "INSERT INTO organizations(id,name,provider_id,ecp_onmsz_id,inn,kpp,ogrn,region_code,oktmo,address,is_active,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,1)",
                params![id, name, input.provider_id.trim(), ecp, inn, kpp, ogrn, input.region_code.trim(), normalize_opt(&input.oktmo), normalize_opt(&input.address), is_active, now, now, node],
            )?;
            get_organization(db, &id)
        }
    }
}

pub fn delete_organization(db: &Db, id: &str) -> AppResult<()> {
    require_central(db)?;
    let conn = db.pool.get()?;
    let used: i64 = conn.query_row(
        "SELECT count(*) FROM profiles WHERE organization_id=?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )?;
    if used > 0 {
        return Err(AppError::conflict("Нельзя удалить ОНМСЗ: есть локальные профили"));
    }
    conn.execute(
        "UPDATE organizations SET deleted_at=?2, updated_at=?2, origin_node=?3, rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?],
    )?;
    Ok(())
}

// ============================ Measures ============================

fn map_measure(r: &Row) -> rusqlite::Result<Measure> {
    Ok(Measure {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        default_form_code: r.get(3)?,
        default_periodicity_code: r.get(4)?,
        default_financing_code: r.get(5)?,
        default_basis_code: r.get(6)?,
        default_unit_code: r.get(7)?,
        default_amount: r.get(8)?,
        is_active: get_bool(r, 9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

const MEASURE_COLS: &str = "id,code,name,default_form_code,default_periodicity_code,default_financing_code,default_basis_code,default_unit_code,default_amount,is_active,created_at,updated_at";

pub fn list_measures(db: &Db) -> AppResult<Vec<Measure>> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {MEASURE_COLS} FROM measures WHERE deleted_at IS NULL ORDER BY code");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], map_measure)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_measure(db: &Db, id: &str) -> AppResult<Measure> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {MEASURE_COLS} FROM measures WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_measure).map_err(|_| AppError::not_found("мера"))
}

pub fn upsert_measure(db: &Db, input: MeasureInput) -> AppResult<Measure> {
    require_central(db)?;
    let code = input.code.trim().to_string();
    if code.is_empty() {
        return Err(AppError::validation("Не заполнен КодМСЗ"));
    }
    let name = checks::norm_name(&input.name);
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;
    let is_active = input.is_active.unwrap_or(true) as i64;
    let amt = normalize_opt(&input.default_amount);
    match input.id {
        Some(id) if !id.is_empty() => {
            conn.execute(
                "UPDATE measures SET code=?2,name=?3,default_form_code=?4,default_periodicity_code=?5,default_financing_code=?6,default_basis_code=?7,default_unit_code=?8,default_amount=?9,is_active=?10,updated_at=?11,origin_node=?12,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
                params![id, code, name, normalize_opt(&input.default_form_code), normalize_opt(&input.default_periodicity_code), normalize_opt(&input.default_financing_code), normalize_opt(&input.default_basis_code), normalize_opt(&input.default_unit_code), amt, is_active, now, node],
            )?;
            get_measure(db, &id)
        }
        _ => {
            let id = uuid::Uuid::now_v7().to_string();
            conn.execute(
                "INSERT INTO measures(id,code,name,default_form_code,default_periodicity_code,default_financing_code,default_basis_code,default_unit_code,default_amount,is_active,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,1)",
                params![id, code, name, normalize_opt(&input.default_form_code), normalize_opt(&input.default_periodicity_code), normalize_opt(&input.default_financing_code), normalize_opt(&input.default_basis_code), normalize_opt(&input.default_unit_code), amt, is_active, now, now, node],
            )?;
            get_measure(db, &id)
        }
    }
}

pub fn delete_measure(db: &Db, id: &str) -> AppResult<()> {
    require_central(db)?;
    let conn = db.pool.get()?;
    let used: i64 = conn.query_row(
        "SELECT count(*) FROM profiles WHERE measure_id=?1 AND deleted_at IS NULL", [id], |r| r.get(0))?;
    if used > 0 {
        return Err(AppError::conflict("Нельзя удалить меру: есть локальные профили"));
    }
    conn.execute("UPDATE measures SET deleted_at=?2,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    Ok(())
}

// ============================ Profiles ============================

fn map_profile(r: &Row) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: r.get(0)?,
        organization_id: r.get(1)?,
        measure_id: r.get(2)?,
        name: r.get(3)?,
        local_measure_uuid: r.get(4)?,
        local_measure_code: r.get(5)?,
        local_category_uuid: r.get(6)?,
        local_category_code: r.get(7)?,
        form_code: r.get(8)?,
        periodicity_code: r.get(9)?,
        financing_code: r.get(10)?,
        basis_code: r.get(11)?,
        unit_code: r.get(12)?,
        default_amount: r.get(13)?,
        default_status_fact_code: r.get(14)?,
        fact_date_rule: r.get(15)?,
        default_delivery_json: r.get(16)?,
        default_provider_json: r.get(17)?,
        active_from: r.get(18)?,
        active_to: r.get(19)?,
        is_active: get_bool(r, 20)?,
        created_at: r.get(21)?,
        updated_at: r.get(22)?,
    })
}

const PROFILE_COLS: &str = "id,organization_id,measure_id,name,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,form_code,periodicity_code,financing_code,basis_code,unit_code,default_amount,default_status_fact_code,fact_date_rule,default_delivery_json,default_provider_json,active_from,active_to,is_active,created_at,updated_at";

pub fn list_profiles(db: &Db, organization_id: Option<&str>) -> AppResult<Vec<Profile>> {
    let conn = db.pool.get()?;
    let (sql, args): (String, Vec<String>) = match organization_id {
        Some(o) => (
            format!("SELECT {PROFILE_COLS} FROM profiles WHERE deleted_at IS NULL AND organization_id=?1 ORDER BY name"),
            vec![o.to_string()],
        ),
        None => (
            format!("SELECT {PROFILE_COLS} FROM profiles WHERE deleted_at IS NULL ORDER BY name"),
            vec![],
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args), map_profile)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_profile(db: &Db, id: &str) -> AppResult<Profile> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {PROFILE_COLS} FROM profiles WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_profile).map_err(|_| AppError::not_found("профиль"))
}

pub fn upsert_profile(db: &Db, input: ProfileInput) -> AppResult<Profile> {
    require_central(db)?;
    if !checks::guid_valid(&input.local_measure_uuid) {
        return Err(AppError::new("E_LOCAL_GUID", "КодЛМСЗ должен быть GUID"));
    }
    if !checks::guid_valid(&input.local_category_uuid) {
        return Err(AppError::new("E_LOCAL_GUID", "КодЛокальнойКатегории должен быть GUID"));
    }
    let name = checks::norm_name(&input.name);
    let rule = input.fact_date_rule.clone().unwrap_or_else(|| "last_day".into());
    if !matches!(rule.as_str(), "first_day" | "last_day" | "manual") {
        return Err(AppError::validation("Правило даты факта: first_day|last_day|manual"));
    }
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;
    let is_active = input.is_active.unwrap_or(true) as i64;
    let amt = input.default_amount.clone().unwrap_or_else(|| "0".into());
    let deliv = input.default_delivery_json.clone().unwrap_or_else(|| "{}".into());
    let prov = input.default_provider_json.clone().unwrap_or_else(|| "{}".into());
    match input.id {
        Some(id) if !id.is_empty() => {
            conn.execute(
                "UPDATE profiles SET organization_id=?2,measure_id=?3,name=?4,local_measure_uuid=?5,local_measure_code=?6,local_category_uuid=?7,local_category_code=?8,form_code=?9,periodicity_code=?10,financing_code=?11,basis_code=?12,unit_code=?13,default_amount=?14,default_status_fact_code=?15,fact_date_rule=?16,default_delivery_json=?17,default_provider_json=?18,active_from=?19,active_to=?20,is_active=?21,updated_at=?22,origin_node=?23,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
                params![id, input.organization_id, input.measure_id, name, input.local_measure_uuid.trim(), input.local_measure_code.trim(), input.local_category_uuid.trim(), input.local_category_code.trim(), input.form_code.trim(), input.periodicity_code.trim(), input.financing_code.trim(), input.basis_code.trim(), input.unit_code.trim(), amt, normalize_opt(&input.default_status_fact_code), rule, deliv, prov, normalize_opt(&input.active_from), normalize_opt(&input.active_to), is_active, now, node],
            )?;
            get_profile(db, &id)
        }
        _ => {
            let id = uuid::Uuid::now_v7().to_string();
            conn.execute(
                "INSERT INTO profiles(id,organization_id,measure_id,name,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,form_code,periodicity_code,financing_code,basis_code,unit_code,default_amount,default_status_fact_code,fact_date_rule,default_delivery_json,default_provider_json,active_from,active_to,is_active,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,1)",
                params![id, input.organization_id, input.measure_id, name, input.local_measure_uuid.trim(), input.local_measure_code.trim(), input.local_category_uuid.trim(), input.local_category_code.trim(), input.form_code.trim(), input.periodicity_code.trim(), input.financing_code.trim(), input.basis_code.trim(), input.unit_code.trim(), amt, normalize_opt(&input.default_status_fact_code), rule, deliv, prov, normalize_opt(&input.active_from), normalize_opt(&input.active_to), is_active, now, now, node],
            )?;
            get_profile(db, &id)
        }
    }
}

pub fn delete_profile(db: &Db, id: &str) -> AppResult<()> {
    require_central(db)?;
    let conn = db.pool.get()?;
    conn.execute("UPDATE profiles SET deleted_at=?2,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    Ok(())
}

// ============================ Classifiers ============================

fn map_classifier(r: &Row) -> rusqlite::Result<Classifier> {
    Ok(Classifier {
        kind: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        sort_order: r.get(3)?,
        is_active: get_bool(r, 4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

pub fn list_classifiers(db: &Db, kind: &str) -> AppResult<Vec<Classifier>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare(
        "SELECT kind,code,name,sort_order,is_active,created_at,updated_at FROM classifiers WHERE kind=?1 AND deleted_at IS NULL ORDER BY sort_order, code",
    )?;
    let rows = stmt.query_map([kind], map_classifier)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn all_classifiers(db: &Db) -> AppResult<Vec<Classifier>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare(
        "SELECT kind,code,name,sort_order,is_active,created_at,updated_at FROM classifiers WHERE deleted_at IS NULL ORDER BY kind, sort_order, code",
    )?;
    let rows = stmt.query_map([], map_classifier)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn upsert_classifier(db: &Db, kind: &str, code: &str, name: &str, sort_order: i64, is_active: bool) -> AppResult<()> {
    require_central(db)?;
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;
    conn.execute(
        "INSERT INTO classifiers(kind,code,name,sort_order,is_active,created_at,updated_at,origin_node,rev,deleted_at)
         VALUES(?1,?2,?3,?4,?5,?6,?6,?7,1,NULL)
         ON CONFLICT(kind,code) DO UPDATE SET name=excluded.name, sort_order=excluded.sort_order, is_active=excluded.is_active, deleted_at=NULL, updated_at=excluded.updated_at, origin_node=excluded.origin_node, rev=classifiers.rev+1",
        params![kind, code.trim(), name.trim(), sort_order, is_active as i64, now, node],
    )?;
    Ok(())
}

pub fn delete_classifier(db: &Db, kind: &str, code: &str) -> AppResult<()> {
    require_central(db)?;
    let conn = db.pool.get()?;
    conn.execute(
        "UPDATE classifiers SET deleted_at=?3, updated_at=?3, origin_node=?4, rev=rev+1 WHERE kind=?1 AND code=?2",
        params![kind, code, now_utc(), db.node_id()?],
    )?;
    Ok(())
}

/// Seed the fixed dictionaries. Central only. Uses upsert so re-running is safe
/// and never overwrites an operator's rename to an empty value.

pub fn seed_defaults(db: &Db) -> AppResult<()> {
    if !db.is_central()? {
        return Ok(()); // satellites receive dictionaries via sync
    }
    // Единый встроенный набор классификаторов (включая region, reason_status,
    // financing и др.). Данные одинаковы для всех установок, поэтому
    // поставляются вместе с программой, а не только импортируются вручную.
    const SEED: &str = include_str!("../../schema/classifiers_seed.csv");
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_reader(SEED.as_bytes());
    let _ = rdr.headers()?;
    for rec in rdr.records() {
        let rec = rec?;
        let kind = rec.get(0).unwrap_or("").trim();
        let code = rec.get(1).unwrap_or("").trim();
        let name = rec.get(2).unwrap_or("").trim();
        if kind.is_empty() || code.is_empty() || name.is_empty() {
            continue;
        }
        let sort_order = rec
            .get(3)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let active = rec
            .get(4)
            .map(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
            .unwrap_or(true);
        upsert_classifier(db, kind, code, name, sort_order, active)?;
    }
    Ok(())
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifierImportReport {
    pub imported: usize,
    pub skipped: usize,
    pub kinds: usize,
}

/// Import a classifier table (CSV or XLSX). Accepted headers: `Код`, `Наименование`,
/// optionally `Вид` (kind). If the kind column is absent, `default_kind` is used.
pub fn import_classifiers(db: &Db, path: &Path, default_kind: Option<&str>) -> AppResult<ClassifierImportReport> {
    require_central(db)?;
    let table = read_table_strings(path)?;
    if table.is_empty() {
        return Err(AppError::validation("Файл пуст"));
    }
    let headers: Vec<String> = table[0].iter().map(|s| norm_header(s)).collect();
    let find = |aliases: &[&str]| headers.iter().position(|h| aliases.iter().any(|a| h.contains(a)));
    let c_kind = find(&["вид", "kind", "справочник"]);
    let c_code = find(&["код", "code"]);
    let c_name = find(&["наимен", "name"]);
    let (c_code, c_name) = match (c_code, c_name) {
        (Some(c), Some(n)) => (c, n),
        _ => return Err(AppError::validation("Ожидаются колонки «Код» и «Наименование»")),
    };
    let mut report = ClassifierImportReport::default();
    let mut kinds = std::collections::BTreeSet::new();
    for (i, row) in table.iter().enumerate().skip(1) {
        let code = row.get(c_code).map(|s| s.trim()).unwrap_or("");
        let name = row.get(c_name).map(|s| s.trim()).unwrap_or("");
        if code.is_empty() || name.is_empty() {
            report.skipped += 1;
            continue;
        }
        let kind = c_kind
            .and_then(|k| row.get(k))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .or(default_kind)
            .unwrap_or("");
        if kind.is_empty() {
            return Err(AppError::validation(format!("Строка {}: не указан вид справочника", i + 1)));
        }
        upsert_classifier(db, kind, code, name, i as i64, true)?;
        kinds.insert(kind.to_string());
        report.imported += 1;
    }
    report.kinds = kinds.len();
    Ok(report)
}

/// Export every classifier to a UTF-8 BOM CSV with `;` (Excel-friendly).
pub fn export_classifiers(db: &Db, path: &Path) -> AppResult<String> {
    let rows = all_classifiers(db)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    use std::io::Write;
    let mut w = std::fs::File::create(path)?;
    w.write_all(&[0xEF, 0xBB, 0xBF])?;
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .terminator(csv::Terminator::CRLF)
        .from_writer(w);
    wtr.write_record(["kind", "code", "name", "sort_order", "is_active"])?;
    for c in rows {
        let sort = c.sort_order.to_string();
        let active = if c.is_active { "1" } else { "0" };
        wtr.write_record([c.kind.as_str(), c.code.as_str(), c.name.as_str(), sort.as_str(), active])?;
    }
    wtr.flush()?;
    let inner = wtr.into_inner().map_err(|e| AppError::new("E_CSV", format!("Ошибка записи CSV: {e}")))?;
    inner.sync_all()?;
    Ok(path.to_string_lossy().to_string())
}
