use std::collections::{BTreeMap, BTreeSet};

use crate::domain::csv_spec::{fmt_bool, fmt_date, fmt_guid, fmt_snils, normalize_decimal, CsvOptions};
use crate::domain::models::{Citizen, Decision, Organization};

use crate::domain::csv_spec::decisions_columns;

/// Everything needed to render one decision into CSV rows.
pub struct DecisionExportItem<'a> {
    pub decision: &'a Decision,
    pub organization: &'a Organization,
    pub recipient: &'a Citizen,
    pub record_guid: &'a str,
}

struct Row {
    valid: BTreeSet<String>,
    map: BTreeMap<String, String>,
}

impl Row {
    fn new(header: &[&str]) -> Self {
        Self {
            valid: header.iter().map(|s| s.to_string()).collect(),
            map: BTreeMap::new(),
        }
    }
    fn put(&mut self, col: &str, val: impl Into<String>) {
        let v = val.into();
        if self.valid.contains(col) {
            self.map.insert(col.to_string(), v);
        }
    }
    fn put_opt(&mut self, col: &str, val: Option<&String>) {
        if let Some(v) = val {
            if !v.trim().is_empty() {
                self.put(col, v.trim().to_string());
            }
        }
    }
    fn into_map(self) -> BTreeMap<String, String> {
        self.map
    }
}

pub fn base_row(provider_id: &str, batch_id: &str, count: usize) -> BTreeMap<String, String> {
    let header = decisions_columns();
    let mut r = Row::new(&header);
    r.put("ПоставщикИнформации", provider_id);
    r.put("ИДПакета", batch_id);
    r.put("КоличествоЗаписей", count.to_string());
    r.into_map()
}

fn period_prefix(doc_type: &str) -> Option<&'static str> {
    Some(match doc_type {
        "3" => "Решение_СведенияОНазначении_ПериодыНазначения_",
        "8" | "9" => "Решение_СведенияОВозобновлении_ПериодыРазмерНазначения_",
        "10" => "Решение_СведенияОбИндексации_ПериодыИРазмер_",
        "11" => "Решение_СведенияОбИзменении_ПериодыРазмерНазначения_",
        _ => return None,
    })
}

fn block_measure_col(doc_type: &str) -> Option<&'static str> {
    Some(match doc_type {
        "3" => "Решение_СведенияОНазначении_ИДМеры",
        "5" | "6" => "Решение_СведенияОПриостПрекращ_ИДМеры",
        "7" => "Решение_СведенияОбАннулировании_ИДМеры",
        "8" | "9" => "Решение_СведенияОВозобновлении_ИДМеры",
        "10" => "Решение_СведенияОбИндексации_ИДМеры",
        "11" => "Решение_СведенияОбИзменении_ИДМеры",
        "12" => "Решение_СведенияОПродлении_ИДМеры",
        _ => return None,
    })
}

/// Build all CSV rows for a single decision (record row, then period rows,
/// then related persons, then TRU). Caller prepends the base row.
pub fn build_decision_rows(item: &DecisionExportItem, opts: &CsvOptions) -> Vec<BTreeMap<String, String>> {
    let header = decisions_columns();
    let d = item.decision;
    let dt = d.doc_type_code.as_str();

    let mut out: Vec<BTreeMap<String, String>> = Vec::new();

    // --- record row ---
    let mut r = Row::new(&header);
    r.put("Решение_ИДЗаписи", item.record_guid);
    r.put("Решение_ТипДокумента", &d.doc_type_code);
    r.put("Решение_Получатель_СНИЛС", fmt_snils(&item.recipient.snils));
    r.put("Решение_Получатель_ФИО_Фамилия", &item.recipient.last_name);
    r.put("Решение_Получатель_ФИО_Имя", &item.recipient.first_name);
    r.put_opt("Решение_Получатель_ФИО_Отчество", item.recipient.middle_name.as_ref());
    match &item.recipient.birth_date {
        Some(bd) => r.put("Решение_Получатель_ДатаРождения", fmt_date(bd, opts.date_fmt)),
        None => {
            if let Some(y) = item.recipient.birth_year {
                r.put("Решение_Получатель_ДатаРожденияОсобая_Год", y.to_string());
                if let Some(m) = item.recipient.birth_month { r.put("Решение_Получатель_ДатаРожденияОсобая_Месяц", m.to_string()); }
                if let Some(dd) = item.recipient.birth_day { r.put("Решение_Получатель_ДатаРожденияОсобая_День", dd.to_string()); }
            }
        }
    }
    r.put("Решение_РеквизитыРешения_НомерРешения", &d.decision_number);
    r.put("Решение_РеквизитыРешения_ДатаРешения", fmt_date(&d.decision_date, opts.date_fmt));
    r.put("Решение_РеквизитыРешения_ТехническиеДатаВремя", crate::domain::csv_spec::fmt_datetime(&d.tech_datetime, opts.date_fmt));
    // ОНМСЗ: id wins; otherwise requisites.
    let org = item.organization;
    match org.ecp_onmsz_id.as_ref().filter(|v| !v.trim().is_empty()) {
        Some(id) => r.put("Решение_ОНМСЗ_ИдентификаторОНМСЗ", id.trim().to_string()),
        None => {
            r.put_opt("Решение_ОНМСЗ_РеквизитыОНМСЗ_ИНН", org.inn.as_ref());
            r.put_opt("Решение_ОНМСЗ_РеквизитыОНМСЗ_КПП", org.kpp.as_ref());
            r.put_opt("Решение_ОНМСЗ_РеквизитыОНМСЗ_ОГРН", org.ogrn.as_ref());
        }
    }
    r.put("Решение_КодМСЗ", &d.measure_code);
    r.put("Решение_КодЛМСЗ", fmt_guid(&d.local_measure_uuid));
    r.put("Решение_ТипДействия", &d.action_type_code);
    r.put_opt("Решение_ИДМерыЕЦП", d.ecp_measure_id.as_ref());
    if let (Some(col), Some(ext)) = (block_measure_col(dt), d.external_measure_id.as_ref()) {
        r.put(col, ext.clone());
    }

    if dt == "3" {
        r.put_opt("Решение_СведенияОНазначении_ОснованиеРешения", d.basis_code.as_ref());
        r.put_opt("Решение_СведенияОНазначении_ИДЗаявления", d.application_ecp_number.as_ref());
        r.put_opt("Решение_СведенияОНазначении_ФормаПредоставления", d.form_code.as_ref());
        r.put_opt("Решение_СведенияОНазначении_ПериодичностьПредоставления", d.periodicity_code.as_ref());
        r.put_opt("Решение_СведенияОНазначении_ИсточникФинансирования", d.financing_code.as_ref());
        r.put("Решение_СведенияОНазначении_КодРегиона", &d.region_code);
        r.put_opt("Решение_СведенияОНазначении_ОКТМО", d.oktmo.as_ref());
        r.put("Решение_СведенияОНазначении_ЛМСЗ", &d.local_measure_code);
        r.put("Решение_СведенияОНазначении_КатегорияПолучателяЛокальная", &d.local_category_code);
        r.put("Решение_СведенияОНазначении_КодЛокальнойКатегории", fmt_guid(&d.local_category_uuid));
        r.put("Решение_СведенияОНазначении_ПризнакИсторическихДанных", fmt_bool(d.historical));
    }

    // extra_json: exact column names win over computed defaults.
    for (k, v) in &d.extra {
        if !v.trim().is_empty() {
            r.put(k, v.clone());
        }
    }

    out.push(r.into_map());

    // --- period rows ---
    if let Some(prefix) = period_prefix(dt) {
        for p in &d.periods {
            let mut pr = Row::new(&header);
            if let Some(am) = p.amount.as_ref().and_then(|a| normalize_decimal(a)) {
                pr.put(&format!("{prefix}СуммаКоличество"), am);
            }
            pr.put_opt(&format!("{prefix}ЕдИзмерения"), p.unit_code.as_ref());
            pr.put(&format!("{prefix}ДатаС"), fmt_date(&p.date_from, opts.date_fmt));
            if let Some(t) = p.date_to.as_ref().filter(|v| !v.trim().is_empty()) {
                pr.put(&format!("{prefix}ДатаПо"), fmt_date(t, opts.date_fmt));
            }
            if let Some(me) = p.monetary_equivalent.as_ref().and_then(|a| normalize_decimal(a)) {
                pr.put(&format!("{prefix}ДенежныйЭквивалент"), me);
            }
            if let Some(m) = p.monetization {
                pr.put(&format!("{prefix}ПризнакМонетизации"), fmt_bool(m));
            }
            pr.put_opt(&format!("{prefix}Комментарий"), p.comment.as_ref());
            pr.put_opt(&format!("{prefix}Содержание"), p.content.as_ref());
            let m = pr.into_map();
            if !m.is_empty() {
                out.push(m);
            }
        }
    }

    // --- related persons (type 3) ---
    if dt == "3" {
        let prefix = "Решение_СведенияОНазначении_СвязанноеЛицо_";
        for rp in &d.related {
            let mut rr = Row::new(&header);
            rr.put(&format!("{prefix}СНИЛС"), fmt_snils(&rp.snils));
            rr.put(&format!("{prefix}ФИО_Фамилия"), &rp.last_name);
            rr.put(&format!("{prefix}ФИО_Имя"), &rp.first_name);
            rr.put_opt(&format!("{prefix}ФИО_Отчество"), rp.middle_name.as_ref());
            if let Some(bd) = rp.birth_date.as_ref() {
                rr.put(&format!("{prefix}ДатаРождения"), fmt_date(bd, opts.date_fmt));
            } else {
                if let Some(y) = rp.birth_year { rr.put(&format!("{prefix}ДатаРожденияОсобая_Год"), y.to_string()); }
                if let Some(m) = rp.birth_month { rr.put(&format!("{prefix}ДатаРожденияОсобая_Месяц"), m.to_string()); }
                if let Some(dd) = rp.birth_day { rr.put(&format!("{prefix}ДатаРожденияОсобая_День"), dd.to_string()); }
            }
            out.push(rr.into_map());
        }
    }

    // --- TRU (type 3, ES release) ---
    if dt == "3" {
        let prefix = "Решение_СведенияОбЭлектронныхСертификатах_ВыпускСертификата_ПереченьТРУ_";
        for t in &d.es_tru {
            let mut tr = Row::new(&header);
            tr.put(&format!("{prefix}КодТРУ"), &t.code_tru);
            if let Some(p) = t.max_unit_price { tr.put(&format!("{prefix}ПредельнаяСтоимостьЕдТРУ"), p.to_string()); }
            if let Some(q) = t.quantity { tr.put(&format!("{prefix}КоличествоЕдТРУ"), q.to_string()); }
            out.push(tr.into_map());
        }
    }

    out
}
