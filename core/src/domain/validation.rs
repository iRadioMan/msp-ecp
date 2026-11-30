use chrono::NaiveDate;

use super::checks;
use super::csv_spec::normalize_decimal;
use super::models::*;

fn blank(s: &Option<String>) -> bool {
    s.as_ref().map(|v| v.trim().is_empty()).unwrap_or(true)
}
fn blank_s(s: &str) -> bool {
    s.trim().is_empty()
}

fn blank_val(v: Option<&String>) -> bool {
    v.map(|s| s.trim().is_empty()).unwrap_or(true)
}

/// Decision types that reference an existing measure (must carry external id).
pub fn is_reference_type(doc_type: &str) -> bool {
    matches!(doc_type, "5" | "6" | "7" | "8" | "9" | "10" | "11" | "12")
}

/// Types that may create a new measure / carry no measure id.
pub fn is_new_measure_type(doc_type: &str) -> bool {
    doc_type == "3"
}

/// Validate an ОНМСЗ (organization) record. Returns issues; none are blocking
/// for saving a draft, but `E_ORG_REQ` blocks export of its decisions.
pub fn validate_organization(org: &Organization) -> Vec<Issue> {
    let mut out = Vec::new();
    let id = &org.id;
    let has_ecp = !blank(&org.ecp_onmsz_id);
    let has_reqs = !blank(&org.inn) && !blank(&org.kpp) && !blank(&org.ogrn);
    if !has_ecp && !has_reqs {
        out.push(Issue::error("organization", id, "E_ORG_REQ",
            "У ОНМСЗ не заполнен ИдентификаторОНМСЗ и не заполнены ИНН+КПП+ОГРН"));
    }
    if let Some(inn) = org.inn.as_ref().filter(|v| !v.trim().is_empty()) {
        if !checks::inn_valid(inn) {
            out.push(Issue::error("organization", id, "E_INN", "Неверный ИНН ОНМСЗ").field("inn"));
        }
    }
    if let Some(kpp) = org.kpp.as_ref().filter(|v| !v.trim().is_empty()) {
        if !checks::kpp_valid(kpp) {
            out.push(Issue::error("organization", id, "E_KPP", "Неверный КПП ОНМСЗ").field("kpp"));
        }
    }
    if let Some(ogrn) = org.ogrn.as_ref().filter(|v| !v.trim().is_empty()) {
        if !checks::ogrn_valid(ogrn) {
            out.push(Issue::error("organization", id, "E_OGRN", "Неверный ОГРН ОНМСЗ").field("ogrn"));
        }
    }
    out
}

fn validate_periods(doc_type: &str, d: &Decision, out: &mut Vec<Issue>) {
    for (i, p) in d.periods.iter().enumerate() {
        let fid = &d.id;
        if blank_s(&p.date_from) {
            out.push(Issue::error("decision", fid, "E_PERIOD_EMPTY",
                format!("Период {}: не заполнена дата начала", i + 1)).field("periods"));
            continue;
        }
        if let Some(to) = p.date_to.as_ref().filter(|v| !v.trim().is_empty()) {
            if let (Ok(a), Ok(b)) = (checks::parse_date(&p.date_from), checks::parse_date(to)) {
                if a > b {
                    out.push(Issue::error("decision", fid, "E_PERIOD_ORDER",
                        format!("Период {}: дата начала позже даты окончания", i + 1)).field("periods"));
                }
            }
        }
        let needs_amount = matches!(doc_type, "3" | "8" | "9" | "10" | "11");
        if needs_amount && blank(&p.amount) {
            out.push(Issue::error("decision", fid, "E_PERIOD_SUM",
                format!("Период {}: не заполнена сумма/количество", i + 1)).field("periods"));
        }
        if matches!(doc_type, "3" | "8" | "9" | "10" | "11") && blank(&p.unit_code) {
            out.push(Issue::error("decision", fid, "E_PERIOD_REQ",
                format!("Период {}: не заполнена единица измерения (ОКЕИ)", i + 1)).field("periods"));
        }
        if let Some(am) = p.amount.as_ref().filter(|v| !v.trim().is_empty()) {
            if normalize_decimal(am).is_none() {
                out.push(Issue::error("decision", fid, "E_DECIMAL",
                    format!("Период {}: сумма не является числом", i + 1)).field("periods"));
            }
        }
        if let Some(me) = p.monetary_equivalent.as_ref().filter(|v| !v.trim().is_empty()) {
            if normalize_decimal(me).is_none() {
                out.push(Issue::error("decision", fid, "E_DECIMAL",
                    format!("Период {}: денежный эквивалент не является числом", i + 1)).field("periods"));
            }
        }
    }
}

fn has_es_operation(extra: &std::collections::BTreeMap<String, String>, needle: &str) -> bool {
    extra.iter().any(|(k, v)| {
        k.starts_with("Решение_СведенияОбЭлектронныхСертификатах_")
            && k.contains(needle)
            && !v.trim().is_empty()
    })
}

/// Full decision validation. Errors block export; warnings require confirmation.
pub fn validate_decision(d: &Decision, org: &Organization) -> Vec<Issue> {
    let mut out = Vec::new();
    let id = d.id.clone();
    let dt = d.doc_type_code.as_str();

    // Core required fields for every decision.
    if blank_s(&d.decision_number) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнен номер решения").field("decisionNumber"));
    }
    if blank_s(&d.decision_date) || !checks::date_valid(&d.decision_date) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнена или неверна дата решения").field("decisionDate"));
    }
    if blank_s(&d.recipient_id) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не выбран получатель").field("recipientId"));
    }
    if blank_s(&d.organization_id) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не выбран ОНМСЗ").field("organizationId"));
    }
    if blank_s(&d.measure_code) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнен КодМСЗ").field("measureCode"));
    }
    if blank_s(&d.action_type_code) {
        out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнен тип действия").field("actionTypeCode"));
    }

    // Organization-level requirement.
    out.extend(validate_organization(org));

    if !checks::guid_valid(&d.local_measure_uuid) {
        out.push(Issue::error("decision", &id, "E_LOCAL_GUID", "КодЛМСЗ должен быть GUID").field("localMeasureUuid"));
    }
    if !checks::guid_valid(&d.local_category_uuid) {
        out.push(Issue::error("decision", &id, "E_LOCAL_GUID", "КодЛокальнойКатегории должен быть GUID").field("localCategoryUuid"));
    }

    if dt == "3" {
        if blank(&d.basis_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнено основание решения").field("basisCode")); }
        if blank(&d.form_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнена форма предоставления").field("formCode")); }
        if blank(&d.periodicity_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнена периодичность").field("periodicityCode")); }
        if blank(&d.financing_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнен источник финансирования").field("financingCode")); }
        if blank_s(&d.region_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнен регион").field("regionCode")); }
        if blank_s(&d.local_measure_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнена ЛМСЗ").field("localMeasureCode")); }
        if blank_s(&d.local_category_code) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не заполнена категория получателя").field("localCategoryCode")); }
        if blank(&d.external_measure_id) { out.push(Issue::error("decision", &id, "E_DEC_REQ", "Не сформирован ИД меры (внешний)").field("externalMeasureId")); }
        if d.periods.is_empty() {
            out.push(Issue::error("decision", &id, "E_DEC_REQ", "Нет ни одного периода назначения").field("periods"));
        }
        // Application number required for non-historical decisions based on an application.
        if d.basis_code.as_deref() == Some("1") && !d.historical && blank(&d.application_ecp_number) {
            out.push(Issue::error("decision", &id, "E_DEC_APP",
                "Для основания «по заявлению» (код 1) и неисторической записи номер заявления в ЕЦП обязателен").field("applicationEcpNumber"));
        }
    }

    // Non-monetary form requires monetary equivalent on every period.
    if d.form_code.as_deref().map(|f| f != "1").unwrap_or(false) {
        for (i, p) in d.periods.iter().enumerate() {
            if blank(&p.monetary_equivalent) {
                out.push(Issue::error("decision", &id, "E_DEC_NONMONETARY",
                    format!("Период {}: для неденежной формы обязателен денежный эквивалент", i + 1)).field("periods"));
            }
        }
    }

    // Reference types must carry the external measure id from a source decision.
    if is_reference_type(dt) && blank(&d.external_measure_id) {
        out.push(Issue::error("decision", &id, "E_DEC_MEASURE_ID",
            "Не выбран исходный ИД меры (типы 5–12 должны ссылаться на решение типа 3)").field("externalMeasureId"));
    }

    match dt {
        "5" | "6" => {
            if !has_es_operation(&d.extra, "ПриостПрекращ") {
                // the presence of the block is optional; date required if block present is checked below
            }
            if blank_val(d.extra.get("Решение_СведенияОПриостПрекращ_ДатаПриостПрекращ")) {
                out.push(Issue::error("decision", &id, "E_DEC_SUSP",
                    "Для приостановки/прекращения не заполнена дата приостановления/прекращения"));
            }
            if blank_val(d.extra.get("Решение_СведенияОПриостПрекращ_ПричинаПрекращПриост")) {
                out.push(Issue::error("decision", &id, "E_DEC_SUSP", "Для приостановки/прекращения не заполнена причина"));
            }
        }
        "7" => {
            if blank_val(d.extra.get("Решение_СведенияОбАннулировании_ПричинаОтмены")) {
                out.push(Issue::error("decision", &id, "E_DEC_ANNUL", "Для аннулирования не заполнена причина отмены"));
            }
        }
        "8" | "9" => {
            if blank_val(d.extra.get("Решение_СведенияОВозобновлении_ДатаВозобновления")) {
                out.push(Issue::error("decision", &id, "E_DEC_SUSP", "Для возобновления/восстановления не заполнена дата возобновления"));
            }
        }
        "10" => {
            if d.periods.is_empty() {
                out.push(Issue::error("decision", &id, "E_DEC_CHANGE", "Для индексации нужны периоды и размеры"));
            }
        }
        "11" => {
            if d.periods.is_empty() {
                out.push(Issue::error("decision", &id, "E_DEC_CHANGE", "Для изменения нужны периоды и размеры"));
            }
        }
        "12" => {
            let date_to = d.extra.get("Решение_СведенияОПродлении_ДатаПо");
            let indefinite = d.extra.get("Решение_СведенияОПродлении_ПризнакБессрочногоПериода");
            let has_date = date_to.map(|v| !v.trim().is_empty()).unwrap_or(false);
            let has_indef = indefinite.map(|v| matches!(v.trim(), "true" | "1" | "ИСТИНА")).unwrap_or(false);
            if has_date == has_indef {
                out.push(Issue::error("decision", &id, "E_DEC_CHANGE",
                    "Для продления укажите ровно одно: дату по или признак бессрочного периода"));
            }
        }
        _ => {}
    }

    // Decision date must not be in the future.
    if let Ok(dd) = checks::parse_date(&d.decision_date) {
        let today = chrono::Local::now().date_naive();
        if dd > today {
            out.push(Issue::error("decision", &id, "E_DEC_DATE_FUTURE",
                format!("Дата решения ({}) позже сегодняшней", dd)).field("decisionDate"));
        }
    }

    validate_periods(dt, d, &mut out);

    // One ES operation per record.
    let ops = ["ВыпускСертификата", "БлокировкаСертификата", "ИзменениеСертификата"]
        .iter()
        .filter(|op| has_es_operation(&d.extra, op))
        .count();
    if ops > 1 {
        out.push(Issue::error("decision", &id, "E_DEC_ES",
            "Для одной записи допускается только одна операция с электронным сертификатом"));
    }

    out
}

/// Warnings that require UI acknowledgment but do not block export.
pub fn decision_warnings(d: &Decision, citizen: Option<&Citizen>) -> Vec<Issue> {
    let mut out = Vec::new();
    if let Some(c) = citizen {
        if c.verification_state != "accepted" {
            out.push(Issue::warning("decision", &d.id, "W_CITIZEN_UNVERIFIED",
                "ФИО/дата рождения получателя ещё не подтверждены ЕЦП"));
        }
    }
    out
}

/// Fact validation. `decision` is the referenced decision (must be type 3).
pub fn validate_fact(f: &Fact, decision: &Decision) -> Vec<Issue> {
    let mut out = Vec::new();
    let id = f.id.clone();
    if decision.doc_type_code != "3" {
        out.push(Issue::error("fact", &id, "E_FACT_DECISION_TYPE",
            "Факт может ссылаться только на решение типа 3 (назначение)"));
    }
    if blank(&decision.ecp_measure_id) {
        out.push(Issue::error("fact", &id, "E_FACT_ECP_ID",
            "У решения не заполнен ИД меры ЕЦП — сначала загрузите решение и импортируйте протокол"));
    }
    if f.ecp_measure_id != decision.ecp_measure_id.clone().unwrap_or_default() {
        out.push(Issue::error("fact", &id, "E_FACT_MEASURE_MISMATCH",
            "ИД меры ЕЦП факта не совпадает с решением"));
    }
    if f.measure_code != decision.measure_code {
        out.push(Issue::error("fact", &id, "E_FACT_MEASURE_MISMATCH",
            "Код МСЗ факта не совпадает с решением"));
    }
    if blank_s(&f.period_from) || blank_s(&f.period_to) {
        out.push(Issue::error("fact", &id, "E_PERIOD_EMPTY", "Не заполнен период факта"));
    }
    if blank_s(&f.measure_code) {
        out.push(Issue::error("fact", &id, "E_FACT_MEASURE_MISMATCH", "Не заполнен КодМСЗ факта"));
    }
    if let Some(fd) = f.fact_date.as_ref().filter(|v| !v.trim().is_empty()) {
        if let Ok(dd) = checks::parse_date(fd) {
            if dd > chrono::Local::now().date_naive() {
                out.push(Issue::error("fact", &id, "E_FACT_DATE_FUTURE", "Дата факта в будущем"));
            }
        }
    }
    // Delivery block: if any field set, method code required.
    let del = &f.delivery;
    let any_del = del.method_code.is_some() || del.bik.is_some() || del.account.is_some()
        || del.mir_card.is_some() || del.org_inn.is_some() || del.address_type.is_some()
        || del.addr_unstructured.is_some();
    if any_del && blank(&del.method_code) {
        out.push(Issue::error("fact", &id, "E_FACT_DELIVERY", "Заполнен блок выплаты, но не указан КодСпособаДоставки"));
    }
    if del.org_inn.is_some() || del.org_kpp.is_some() || del.org_ogrn.is_some() {
        if blank(&del.org_inn) || blank(&del.org_kpp) || blank(&del.org_ogrn) {
            out.push(Issue::error("fact", &id, "E_FACT_DELIVERY", "В блоке организации выплаты нужны ИНН+КПП+ОГРН"));
        }
    }
    if del.address_type.is_some() || del.addr_unstructured.is_some() {
        if blank(&del.address_type) || (blank(&del.addr_unstructured) && blank(&del.addr_guid)) {
            out.push(Issue::error("fact", &id, "E_FACT_DELIVERY", "В блоке адреса нужен тип адреса и адрес (структурированный или неструктурированный)"));
        }
    }
    let prov = &f.provider;
    if prov.inn.is_some() || prov.kpp.is_some() || prov.ogrn.is_some() {
        if blank(&prov.inn) || blank(&prov.kpp) || blank(&prov.ogrn) {
            out.push(Issue::error("fact", &id, "E_FACT_PROVIDER", "В блоке поставщика услуги нужны ИНН+КПП+ОГРН"));
        }
    }
    out
}

/// Batch-level checks (provider consistency, count, size).
pub fn validate_batch(org_provider_ids: &std::collections::BTreeSet<String>, count: usize, estimated_bytes: u64) -> Vec<Issue> {
    let mut out = Vec::new();
    if org_provider_ids.len() > 1 {
        out.push(Issue::error("batch", "", "E_PACKAGE_PROVIDER",
            "В пакет входят ОНМСЗ с разными ПоставщикИнформации — это недопустимо"));
    }
    if count == 0 {
        out.push(Issue::error("batch", "", "E_PACKAGE_COUNT", "Пакет пуст"));
    }
    const LIMIT: u64 = 20 * 1024 * 1024;
    if estimated_bytes > LIMIT {
        out.push(Issue::error("batch", "", "E_PACKAGE_SIZE",
            "Оценка размера пакета превышает 20 МБ — разбейте по ОНМСЗ"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::*;

    fn base_org() -> Organization {
        Organization {
            id: "org-1".into(),
            name: "Школа".into(),
            provider_id: "5184".into(),
            ecp_onmsz_id: Some("123".into()),
            region_code: "22".into(),
            ..Default::default()
        }
    }

    fn type3_decision() -> Decision {
        Decision {
            id: "dec-1".into(),
            organization_id: "org-1".into(),
            recipient_id: "cit-1".into(),
            measure_code: "220063".into(),
            local_measure_uuid: "6529e60b-deae-4064-aaf3-8f38b69fcf1b".into(),
            local_measure_code: "2201542200072".into(),
            local_category_uuid: "fd1513e3-f8d8-4f0e-8521-989de4ba2415".into(),
            local_category_code: "2201542200072146001".into(),
            region_code: "22".into(),
            doc_type_code: "3".into(),
            action_type_code: "1".into(),
            decision_number: "12".into(),
            decision_date: "2026-09-01".into(),
            tech_datetime: "2026-09-01T10:00".into(),
            basis_code: Some("1".into()),
            form_code: Some("2".into()),
            periodicity_code: Some("2".into()),
            financing_code: Some("5".into()),
            external_measure_id: Some("m-1".into()),
            historical: true,
            periods: vec![Period {
                v: 1,
                date_from: "2026-09-01".into(),
                date_to: Some("2027-05-31".into()),
                amount: Some("1".into()),
                unit_code: Some("796".into()),
                monetary_equivalent: Some("1530".into()),
                monetization: None,
                comment: None,
                content: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn full_type3_has_no_errors() {
        let d = type3_decision();
        let issues = validate_decision(&d, &base_org());
        let errs: Vec<_> = issues.iter().filter(|i| i.severity == Severity::Error).collect();
        assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    }

    #[test]
    fn non_monetary_requires_equivalent() {
        let mut d = type3_decision();
        d.periods[0].monetary_equivalent = None;
        let issues = validate_decision(&d, &base_org());
        assert!(issues.iter().any(|i| i.code == "E_DEC_NONMONETARY"));
    }

    #[test]
    fn reference_type_requires_measure_id() {
        let mut d = type3_decision();
        d.doc_type_code = "7".into();
        d.external_measure_id = None;
        let issues = validate_decision(&d, &base_org());
        assert!(issues.iter().any(|i| i.code == "E_DEC_MEASURE_ID"));
    }
}
