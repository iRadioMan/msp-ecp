use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use calamine::Data;
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::domain::models::{DecisionInput, EsTru, MeasureInput, OrganizationInput, Period, ProfileInput, RelatedPerson};
use crate::error::{AppError, AppResult};
use crate::service::citizens::{find_by_snils, upsert_citizen};
use crate::service::decisions::upsert_decision;
use crate::service::dictionaries::{list_measures, list_profiles, list_organizations, upsert_measure, upsert_organization, upsert_profile};
use crate::domain::models::CitizenInput;

use super::excel::{data_to_date, data_to_string, parse_bool, parse_number_string, read_rows_data};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    pub mark_as_exported: bool,
    pub update_citizens: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportError {
    pub row: usize,
    pub message: String,
    pub snils: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
    pub errors: Vec<ImportError>,
    pub created_orgs: usize,
    pub created_measures: usize,
    pub created_profiles: usize,
    pub decisions: Vec<String>,
    pub batch_id: Option<String>,
}

fn s(row: &[Data], idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| row.get(i)).map(|d| data_to_string(d)).filter(|x| !x.is_empty())
}
fn d(row: &[Data], idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| row.get(i)).and_then(|c| data_to_date(c))
}
fn b(row: &[Data], idx: Option<usize>) -> Option<bool> {
    idx.and_then(|i| row.get(i)).and_then(|c| parse_bool(c))
}
fn num(row: &[Data], idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| row.get(i)).and_then(|c| parse_number_string(c))
}

struct Parsed {
    record_row: usize,
    doc_type: String,
    number: String,
    date: String,
    tech: String,
    snils: String,
    last: String,
    first: String,
    middle: Option<String>,
    birth_date: Option<String>,
    bday: Option<u8>,
    bmonth: Option<u8>,
    byear: Option<i32>,
    ecp_onmsz_id: Option<String>,
    inn: Option<String>,
    kpp: Option<String>,
    ogrn: Option<String>,
    measure_code: String,
    local_measure_uuid: String,
    local_measure_code: String,
    local_category_uuid: String,
    local_category_code: String,
    action: String,
    basis: Option<String>,
    application: Option<String>,
    form: Option<String>,
    periodicity: Option<String>,
    financing: Option<String>,
    region: String,
    oktmo: Option<String>,
    external_measure_id: Option<String>,
    historical: bool,
    periods: Vec<Period>,
    related: Vec<RelatedPerson>,
    tru: Vec<EsTru>,
    extra: BTreeMap<String, String>,
}

fn extract_period(row: &[Data], idx: &HashMap<String, usize>) -> Option<Period> {
    let from = d(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_ДатаС").copied())?;
    Some(Period {
        v: 1,
        date_from: from,
        date_to: d(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_ДатаПо").copied()),
        amount: num(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_СуммаКоличество").copied()),
        unit_code: s(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_ЕдИзмерения").copied()),
        monetary_equivalent: num(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_ДенежныйЭквивалент").copied()),
        monetization: b(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_ПризнакМонетизации").copied()),
        comment: s(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_Комментарий").copied()),
        content: s(row, idx.get("Решение_СведенияОНазначении_ПериодыНазначения_Содержание").copied()),
    })
}

fn extract_related(row: &[Data], idx: &HashMap<String, usize>) -> Option<RelatedPerson> {
    let snils = s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_СНИЛС").copied())?;
    Some(RelatedPerson {
        v: 1,
        snils,
        last_name: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ФИО_Фамилия").copied()).unwrap_or_default(),
        first_name: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ФИО_Имя").copied()).unwrap_or_default(),
        middle_name: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ФИО_Отчество").copied()),
        birth_date: d(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ДатаРождения").copied()),
        birth_day: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ДатаРожденияОсобая_День").copied()).and_then(|v| v.parse().ok()),
        birth_month: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ДатаРожденияОсобая_Месяц").copied()).and_then(|v| v.parse().ok()),
        birth_year: s(row, idx.get("Решение_СведенияОНазначении_СвязанноеЛицо_ДатаРожденияОсобая_Год").copied()).and_then(|v| v.parse().ok()),
    })
}

pub fn import(db: &Db, path: &Path, opts: &ImportOptions) -> AppResult<ImportReport> {
    let rows = read_rows_data(path)?;
    if rows.is_empty() {
        return Err(AppError::new("E_TEMPLATE", "Файл пуст"));
    }
    // Find header row (first 5 rows).
    let mut header_row = None;
    for (i, row) in rows.iter().take(5).enumerate() {
        let cells: Vec<String> = row.iter().map(data_to_string).collect();
        if cells.iter().any(|c| c == "ПоставщикИнформации")
            && cells.iter().any(|c| c == "Решение_ИДЗаписи")
            && cells.iter().any(|c| c == "Решение_ТипДокумента") {
            header_row = Some(i);
            break;
        }
    }
    let hi = header_row.ok_or_else(|| AppError::new("E_TEMPLATE", "Не найдена строка заголовка (нужны 107 колонок официального шаблона)"))?;
    let header: Vec<String> = rows[hi].iter().map(data_to_string).collect();
    let non_empty = header.iter().filter(|c| !c.is_empty()).count();
    if non_empty != 107 {
        return Err(AppError::new("E_TEMPLATE", format!("Ожидалось 107 колонок, найдено {non_empty}")));
    }
    let mut idx: HashMap<String, usize> = HashMap::new();
    for (i, name) in header.iter().enumerate() {
        if !name.is_empty() { idx.insert(name.clone(), i); }
    }

    let mut report = ImportReport::default();
    let mut provider_id = String::new();
    let mut batch_number = String::new();
    let mut current: Option<Parsed> = None;
    let mut parsed_list: Vec<Parsed> = Vec::new();

    let extra_prefixes = [
        "Решение_СведенияОбОтказе_", "Решение_СведенияОПриостПрекращ_", "Решение_СведенияОбАннулировании_",
        "Решение_СведенияОВозобновлении_", "Решение_СведенияОбИндексации_", "Решение_СведенияОбИзменении_",
        "Решение_СведенияОПродлении_", "Решение_СведенияОбОтсутствииРешения_",
    ];

    for (ri, row) in rows.iter().enumerate().skip(hi + 1) {
        let rec_guid = s(row, idx.get("Решение_ИДЗаписи").copied());
        let doc_type = s(row, idx.get("Решение_ТипДокумента").copied());
        let base_provider = s(row, idx.get("ПоставщикИнформации").copied());
        let base_batch = s(row, idx.get("ИДПакета").copied());
        let base_count = s(row, idx.get("КоличествоЗаписей").copied());

        // Base row.
        if rec_guid.is_none() && doc_type.is_none() && base_provider.is_some() {
            provider_id = base_provider.unwrap_or_default();
            batch_number = base_batch.unwrap_or_default();
            let _ = base_count;
            continue;
        }

        // Record row.
        if rec_guid.is_some() && doc_type.is_some() {
            if let Some(prev) = current.take() { parsed_list.push(prev); }
            let dt = doc_type.clone().unwrap();
            let mut p = Parsed {
                record_row: ri + 1,
                doc_type: dt.clone(),
                number: s(row, idx.get("Решение_РеквизитыРешения_НомерРешения").copied()).unwrap_or_default(),
                date: d(row, idx.get("Решение_РеквизитыРешения_ДатаРешения").copied()).unwrap_or_default(),
                tech: d_time(row, idx.get("Решение_РеквизитыРешения_ТехническиеДатаВремя").copied()),
                snils: s(row, idx.get("Решение_Получатель_СНИЛС").copied()).unwrap_or_default(),
                last: s(row, idx.get("Решение_Получатель_ФИО_Фамилия").copied()).unwrap_or_default(),
                first: s(row, idx.get("Решение_Получатель_ФИО_Имя").copied()).unwrap_or_default(),
                middle: s(row, idx.get("Решение_Получатель_ФИО_Отчество").copied()),
                birth_date: d(row, idx.get("Решение_Получатель_ДатаРождения").copied()),
                bday: s(row, idx.get("Решение_Получатель_ДатаРожденияОсобая_День").copied()).and_then(|v| v.parse().ok()),
                bmonth: s(row, idx.get("Решение_Получатель_ДатаРожденияОсобая_Месяц").copied()).and_then(|v| v.parse().ok()),
                byear: s(row, idx.get("Решение_Получатель_ДатаРожденияОсобая_Год").copied()).and_then(|v| v.parse().ok()),
                ecp_onmsz_id: s(row, idx.get("Решение_ОНМСЗ_ИдентификаторОНМСЗ").copied()),
                inn: s(row, idx.get("Решение_ОНМСЗ_РеквизитыОНМСЗ_ИНН").copied()),
                kpp: s(row, idx.get("Решение_ОНМСЗ_РеквизитыОНМСЗ_КПП").copied()),
                ogrn: s(row, idx.get("Решение_ОНМСЗ_РеквизитыОНМСЗ_ОГРН").copied()),
                measure_code: s(row, idx.get("Решение_КодМСЗ").copied()).unwrap_or_default(),
                local_measure_uuid: s(row, idx.get("Решение_КодЛМСЗ").copied()).unwrap_or_default(),
                local_measure_code: s(row, idx.get("Решение_СведенияОНазначении_ЛМСЗ").copied())
                    .or_else(|| s(row, idx.get("Решение_СведенияОНазначении_КатегорияПолучателяЛокальная").copied())).unwrap_or_default(),
                local_category_uuid: s(row, idx.get("Решение_СведенияОНазначении_КодЛокальнойКатегории").copied()).unwrap_or_default(),
                local_category_code: s(row, idx.get("Решение_СведенияОНазначении_КатегорияПолучателяЛокальная").copied()).unwrap_or_default(),
                action: s(row, idx.get("Решение_ТипДействия").copied()).unwrap_or_default(),
                basis: s(row, idx.get("Решение_СведенияОНазначении_ОснованиеРешения").copied()),
                application: s(row, idx.get("Решение_СведенияОНазначении_ИДЗаявления").copied()),
                form: s(row, idx.get("Решение_СведенияОНазначении_ФормаПредоставления").copied()),
                periodicity: s(row, idx.get("Решение_СведенияОНазначении_ПериодичностьПредоставления").copied()),
                financing: s(row, idx.get("Решение_СведенияОНазначении_ИсточникФинансирования").copied()),
                region: s(row, idx.get("Решение_СведенияОНазначении_КодРегиона").copied()).unwrap_or_default(),
                oktmo: s(row, idx.get("Решение_СведенияОНазначении_ОКТМО").copied()),
                external_measure_id: s(row, idx.get("Решение_СведенияОНазначении_ИДМеры").copied()),
                historical: b(row, idx.get("Решение_СведенияОНазначении_ПризнакИсторическихДанных").copied()).unwrap_or(false),
                periods: Vec::new(),
                related: Vec::new(),
                tru: Vec::new(),
                extra: BTreeMap::new(),
            };
            if dt == "3" {
                if let Some(pd) = extract_period(row, &idx) { p.periods.push(pd); }
            }
            // Capture block fields (non-period) into extra.
            for (name, &i) in idx.iter() {
                if extra_prefixes.iter().any(|pfx| name.starts_with(pfx))
                    && !name.contains("Периоды")
                    && !name.contains("ПериодыИ")
                    && !name.contains("ПериодыРазмер")
                    && name != "Решение_СведенияОбОтсутствииРешения_БезРешения"
                {
                    if let Some(v) = s(row, Some(i)) {
                        p.extra.insert(name.clone(), v);
                    }
                }
            }
            if let Some(flag) = b(row, idx.get("Решение_СведенияОбОтсутствииРешения_БезРешения").copied()) {
                if flag { p.extra.insert("Решение_СведенияОбОтсутствииРешения_БезРешения".into(), "true".into()); }
            }
            current = Some(p);
            continue;
        }

        // Continuation rows belong to the current decision.
        if let Some(p) = current.as_mut() {
            if p.doc_type == "3" {
                if let Some(pd) = extract_period(row, &idx) { p.periods.push(pd); continue; }
                if let Some(rp) = extract_related(row, &idx) { p.related.push(rp); continue; }
                let tru_code = s(row, idx.get("Решение_СведенияОбЭлектронныхСертификатах_ВыпускСертификата_ПереченьТРУ_КодТРУ").copied());
                if let Some(code) = tru_code {
                    p.tru.push(EsTru {
                        v: 1,
                        code_tru: code,
                        max_unit_price: s(row, idx.get("Решение_СведенияОбЭлектронныхСертификатах_ВыпускСертификата_ПереченьТРУ_ПредельнаяСтоимостьЕдТРУ").copied()).and_then(|v| v.parse().ok()),
                        quantity: s(row, idx.get("Решение_СведенияОбЭлектронныхСертификатах_ВыпускСертификата_ПереченьТРУ_КоличествоЕдТРУ").copied()).and_then(|v| v.parse().ok()),
                    });
                }
            }
        }
    }
    if let Some(prev) = current.take() { parsed_list.push(prev); }

    // Apply every parsed decision.
    for p in parsed_list {
        if !crate::domain::checks::snils_valid(&p.snils) {
            report.errors.push(ImportError { row: p.record_row, message: format!("Неверный СНИЛС: {}", p.snils), snils: Some(p.snils.clone()) });
            continue;
        }
        match apply_one(db, &p, &provider_id, opts, &mut report) {
            Ok(_) => {}
            Err(e) => report.errors.push(ImportError { row: p.record_row, message: e.message.clone(), snils: Some(p.snils.clone()) }),
        }
    }
    // Optional: mark imported decisions as previously exported under the file batch.
    if opts.mark_as_exported && !report.decisions.is_empty() && !batch_number.is_empty() {
        report.batch_id = Some(mark_exported(db, &batch_number, &provider_id, &report.decisions)?);
    }
    Ok(report)
}

fn d_time(row: &[Data], idx: Option<usize>) -> String {
    match idx.and_then(|i| row.get(i)) {
        Some(Data::DateTime(dt)) => dt.as_datetime().map(|n| n.format("%Y-%m-%dT%H:%M").to_string()).unwrap_or_default(),
        Some(cell) => {
            let s = data_to_string(cell);
            if s.len() >= 16 { s } else if let Some(dd) = data_to_date(cell) { format!("{dd}T00:00") } else { s }
        }
        None => String::new(),
    }
}

fn apply_one(db: &Db, p: &Parsed, provider_id: &str, opts: &ImportOptions, report: &mut ImportReport) -> AppResult<()> {
    // Organization: find by ecp id, else by inn+kpp+ogrn, else create.
    let orgs = list_organizations(db)?;
    let mut org = None;
    if let Some(ecp) = p.ecp_onmsz_id.as_ref().filter(|s| !s.is_empty()) {
        org = orgs.iter().find(|o| o.ecp_onmsz_id.as_deref() == Some(ecp.as_str())).cloned();
    }
    if org.is_none() {
        if let (Some(inn), Some(kpp)) = (p.inn.as_ref(), p.kpp.as_ref()) {
            org = orgs.iter().find(|o| o.inn.as_deref() == Some(inn.as_str()) && o.kpp.as_deref() == Some(kpp.as_str())).cloned();
        }
    }
    let org = match org {
        Some(o) => o,
        None => {
            let name = match p.inn.as_ref() {
                Some(inn) => format!("Импорт ОНМСЗ {inn}"),
                None => "Импорт ОНМСЗ".to_string(),
            };
            let input = OrganizationInput {
                id: None,
                name,
                provider_id: if provider_id.is_empty() { "0".into() } else { provider_id.to_string() },
                ecp_onmsz_id: p.ecp_onmsz_id.clone(),
                inn: p.inn.clone(),
                kpp: p.kpp.clone(),
                ogrn: p.ogrn.clone(),
                region_code: if p.region.is_empty() { "0".into() } else { p.region.clone() },
                oktmo: p.oktmo.clone(),
                address: None,
                is_active: Some(true),
            };
            let created = upsert_organization(db, input)?;
            report.created_orgs += 1;
            created
        }
    };

    // Measure.
    let measures = list_measures(db)?;
    let measure = match measures.iter().find(|m| m.code == p.measure_code).cloned() {
        Some(m) => m,
        None => {
            let created = upsert_measure(db, MeasureInput {
                id: None,
                code: p.measure_code.clone(),
                name: p.measure_code.clone(),
                default_form_code: p.form.clone(),
                default_periodicity_code: p.periodicity.clone(),
                default_financing_code: p.financing.clone(),
                default_basis_code: p.basis.clone(),
                default_unit_code: p.periods.first().and_then(|x| x.unit_code.clone()),
                default_amount: None,
                is_active: Some(true),
            })?;
            report.created_measures += 1;
            created
        }
    };

    // Profile.
    let profiles = list_profiles(db, Some(&org.id))?;
    let profile = match profiles.iter().find(|pr| {
        pr.measure_id == measure.id
            && pr.local_measure_uuid.eq_ignore_ascii_case(&p.local_measure_uuid)
            && pr.local_category_uuid.eq_ignore_ascii_case(&p.local_category_uuid)
    }).cloned() {
        Some(pr) => pr,
        None => {
            let created = upsert_profile(db, ProfileInput {
                id: None,
                organization_id: org.id.clone(),
                measure_id: measure.id.clone(),
                name: format!("{} / {}", measure.code, p.local_category_code),
                local_measure_uuid: if p.local_measure_uuid.is_empty() { uuid::Uuid::new_v4().to_string() } else { p.local_measure_uuid.clone() },
                local_measure_code: if p.local_measure_code.is_empty() { p.local_category_code.clone() } else { p.local_measure_code.clone() },
                local_category_uuid: if p.local_category_uuid.is_empty() { uuid::Uuid::new_v4().to_string() } else { p.local_category_uuid.clone() },
                local_category_code: p.local_category_code.clone(),
                form_code: p.form.clone().unwrap_or_else(|| "1".into()),
                periodicity_code: p.periodicity.clone().unwrap_or_else(|| "1".into()),
                financing_code: p.financing.clone().unwrap_or_else(|| "1".into()),
                basis_code: p.basis.clone().unwrap_or_else(|| "1".into()),
                unit_code: p.periods.first().and_then(|x| x.unit_code.clone()).unwrap_or_else(|| "796".into()),
                default_amount: p.periods.first().and_then(|x| x.amount.clone()),
                default_status_fact_code: None,
                fact_date_rule: Some("last_day".into()),
                default_delivery_json: None,
                default_provider_json: None,
                active_from: None,
                active_to: None,
                is_active: Some(true),
            })?;
            report.created_profiles += 1;
            created
        }
    };

    // Citizen.
    let digits: String = p.snils.chars().filter(|c| c.is_ascii_digit()).collect();
    let citizen = find_by_snils(db, &digits)?;
    let citizen = match citizen {
        Some(c) => {
            if opts.update_citizens
                && (c.last_name != p.last || c.first_name != p.first)
            {
                upsert_citizen(db, CitizenInput {
                    id: Some(c.id.clone()),
                    snils: c.snils.clone(),
                    last_name: p.last.clone(),
                    first_name: p.first.clone(),
                    middle_name: p.middle.clone(),
                    birth_date: p.birth_date.clone().or(c.birth_date.clone()),
                    birth_day: p.bday.map(|x| x as i64).or(c.birth_day),
                    birth_month: p.bmonth.map(|x| x as i64).or(c.birth_month),
                    birth_year: p.byear.map(|x| x as i64).or(c.birth_year),
                    group_label: c.group_label.clone(),
                    notes: c.notes.clone(),
                })?
            } else {
                c
            }
        }
        None => upsert_citizen(db, CitizenInput {
            id: None,
            snils: digits.clone(),
            last_name: p.last.clone(),
            first_name: p.first.clone(),
            middle_name: p.middle.clone(),
            birth_date: p.birth_date.clone(),
            birth_day: p.bday.map(|x| x as i64),
            birth_month: p.bmonth.map(|x| x as i64),
            birth_year: p.byear.map(|x| x as i64),
            group_label: None,
            notes: None,
        })?,
    };

    // Existing decision?
    let existing_id = crate::domain::ids::decision_id(uuid::Uuid::parse_str(&org.id)?, &p.number, &p.action).to_string();
    let conn = db.pool.get()?;
    let existing_status: Option<String> = conn.query_row(
        "SELECT workflow_status FROM decisions WHERE id=?1 AND deleted_at IS NULL", [&existing_id], |r| r.get(0)).ok();
    drop(conn);
    if let Some(st) = existing_status.as_deref() {
        if matches!(st, "exported" | "accepted") {
            report.skipped += 1;
            return Ok(());
        }
    }

    let input = DecisionInput {
        id: if existing_status.is_some() { Some(existing_id.clone()) } else { None },
        organization_id: org.id.clone(),
        profile_id: profile.id.clone(),
        recipient_id: citizen.id.clone(),
        doc_type_code: p.doc_type.clone(),
        action_type_code: p.action.clone(),
        decision_number: p.number.clone(),
        decision_date: p.date.clone(),
        tech_datetime: if p.tech.is_empty() { None } else { Some(p.tech.clone()) },
        basis_code: p.basis.clone(),
        application_ecp_number: p.application.clone(),
        form_code: p.form.clone(),
        periodicity_code: p.periodicity.clone(),
        financing_code: p.financing.clone(),
        external_measure_id: p.external_measure_id.clone(),
        source_decision_id: None,
        ecp_measure_id: None,
        historical: Some(p.historical),
        periods: Some(p.periods.clone()),
        related: Some(p.related.clone()),
        es_tru: Some(p.tru.clone()),
        extra: Some(p.extra.clone()),
    };
    let dec = upsert_decision(db, &input)?;
    if existing_status.is_some() { report.updated += 1; } else { report.created += 1; }
    report.decisions.push(dec.id);
    Ok(())
}

fn mark_exported(db: &Db, batch_number: &str, provider_id: &str, decision_ids: &[String]) -> AppResult<String> {
    let batch_id = if uuid::Uuid::parse_str(batch_number).is_ok() { batch_number.to_string() } else { uuid::Uuid::new_v4().to_string() };
    let now = crate::db::now_utc();
    let mut conn = db.pool.get()?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO export_batches(id,kind,provider_id,scope_org_ids_json,file_path,file_name,file_sha256,row_count,workflow_status,created_at,uploaded_at) VALUES(?1,'decisions',?2,'[]','','',?3,?4,'uploaded',?5,?5)",
        rusqlite::params![batch_id, provider_id, "", decision_ids.len() as i64, now],
    )?;
    for did in decision_ids {
        let iid = uuid::Uuid::new_v4().to_string();
        let guid = uuid::Uuid::new_v4().to_string();
        tx.execute("INSERT INTO export_items(id,batch_id,entity_type,entity_id,record_guid,item_status,created_at,updated_at) VALUES(?1,?2,'decision',?3,?4,'accepted',?5,?5)",
            rusqlite::params![iid, batch_id, did, guid, now])?;
        tx.execute("UPDATE decisions SET workflow_status='exported' WHERE id=?1", rusqlite::params![did])?;
    }
    tx.commit()?;
    Ok(batch_id)
}
