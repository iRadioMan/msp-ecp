use std::collections::{BTreeMap, BTreeSet};

use crate::domain::csv_spec::{facts_columns, fmt_date, fmt_snils, normalize_decimal, CsvOptions};
use crate::domain::models::{Citizen, Decision, Fact, Organization};

pub struct FactExportItem<'a> {
    pub fact: &'a Fact,
    pub organization: &'a Organization,
    pub recipient: &'a Citizen,
    pub decision: &'a Decision,
    pub record_guid: &'a str,
}

struct Row {
    valid: BTreeSet<String>,
    map: BTreeMap<String, String>,
}
impl Row {
    fn new(header: &[&str]) -> Self {
        Self { valid: header.iter().map(|s| s.to_string()).collect(), map: BTreeMap::new() }
    }
    fn put(&mut self, col: &str, val: impl Into<String>) {
        if self.valid.contains(col) {
            self.map.insert(col.to_string(), val.into());
        }
    }
    fn put_opt(&mut self, col: &str, val: Option<&String>) {
        if let Some(v) = val {
            if !v.trim().is_empty() {
                self.put(col, v.trim().to_string());
            }
        }
    }
}

const P: &str = "ДанныеФактовОказанияУслуг_";

pub fn base_row(provider_id: &str, batch_id: &str, count: usize) -> BTreeMap<String, String> {
    let header = facts_columns();
    let mut r = Row::new(&header);
    r.put("ПоставщикИнформации", provider_id);
    r.put("ИДПакета", batch_id);
    r.put("КоличествоЗаписей", count.to_string());
    r.map
}

pub fn build_fact_row(item: &FactExportItem, opts: &CsvOptions, _batch_id: &str) -> BTreeMap<String, String> {
    let header = facts_columns();
    let f = item.fact;
    let org = item.organization;
    let c = item.recipient;
    let mut r = Row::new(&header);

    r.put(&format!("{P}ИДЗаписи"), item.record_guid);
    r.put(&format!("{P}ТипДокумента"), &f.doc_type_code);
    r.put_opt(&format!("{P}СтатусФакта"), f.fact_status_code.as_ref());
    r.put(&format!("{P}ИДМерыЕЦП"), &f.ecp_measure_id);
    r.put(&format!("{P}КодМСЗ"), &f.measure_code);

    r.put(&format!("{P}Получатель_СНИЛС"), fmt_snils(&c.snils));
    r.put(&format!("{P}Получатель_ФИО_Фамилия"), &c.last_name);
    r.put(&format!("{P}Получатель_ФИО_Имя"), &c.first_name);
    r.put_opt(&format!("{P}Получатель_ФИО_Отчество"), c.middle_name.as_ref());
    match &c.birth_date {
        Some(bd) => r.put(&format!("{P}Получатель_ДатаРождения"), fmt_date(bd, opts.date_fmt)),
        None => {
            if let Some(y) = c.birth_year {
                r.put(&format!("{P}Получатель_ДатаРожденияОсобая_Год"), y.to_string());
                if let Some(m) = c.birth_month { r.put(&format!("{P}Получатель_ДатаРожденияОсобая_Месяц"), m.to_string()); }
                if let Some(dd) = c.birth_day { r.put(&format!("{P}Получатель_ДатаРожденияОсобая_День"), dd.to_string()); }
            }
        }
    }

    match org.ecp_onmsz_id.as_ref().filter(|v| !v.trim().is_empty()) {
        Some(id) => r.put(&format!("{P}ОНМСЗ_ИдентификаторОНМСЗ"), id.trim().to_string()),
        None => {
            r.put_opt(&format!("{P}ОНМСЗ_РеквизитыОНМСЗ_ИНН"), org.inn.as_ref());
            r.put_opt(&format!("{P}ОНМСЗ_РеквизитыОНМСЗ_КПП"), org.kpp.as_ref());
            r.put_opt(&format!("{P}ОНМСЗ_РеквизитыОНМСЗ_ОГРН"), org.ogrn.as_ref());
        }
    }

    if let Some(am) = f.amount.as_ref().and_then(|a| normalize_decimal(a)) {
        r.put(&format!("{P}ФактОказанияУслуги_СуммаКоличество"), am);
    }
    r.put_opt(&format!("{P}ФактОказанияУслуги_ЕдИзмерения"), f.unit_code.as_ref());
    if let Some(fd) = f.fact_date.as_ref().filter(|v| !v.trim().is_empty()) {
        r.put(&format!("{P}ФактОказанияУслуги_ДатаФактаОказанияУслуги"), fmt_date(fd, opts.date_fmt));
    }
    r.put(&format!("{P}ФактОказанияУслуги_ПериодФактаОказанияУслуги_ДатаНачалаПериода"), fmt_date(&f.period_from, opts.date_fmt));
    r.put(&format!("{P}ФактОказанияУслуги_ПериодФактаОказанияУслуги_ДатаОкончанияПериода"), fmt_date(&f.period_to, opts.date_fmt));

    // Delivery block.
    let d = &f.delivery;
    r.put_opt(&format!("{P}РеквизитыВыплаты_КодСпособаДоставки"), d.method_code.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_БИК"), d.bik.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_НомерСчета"), d.account.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_КодОПС"), d.ops_code.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_КодСпособаВручения"), d.delivery_method_code.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_НомерКартыМИР"), d.mir_card.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_РеквизитыОрганизации_ИНН"), d.org_inn.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_РеквизитыОрганизации_КПП"), d.org_kpp.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_РеквизитыОрганизации_ОГРН"), d.org_ogrn.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_ТипАдреса"), d.address_type.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_GUID"), d.addr_guid.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Индекс"), d.addr_index.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Регион"), d.addr_region.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Округ"), d.addr_district.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Район"), d.addr_area.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Город"), d.addr_city.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_ВнутригородскойРайон"), d.addr_intracity.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_НаселенныйПункт"), d.addr_settlement.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Улица"), d.addr_street.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Дом"), d.addr_house.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Строение"), d.addr_building.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Владение"), d.addr_ownership.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Корпус"), d.addr_corpus.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Квартира"), d.addr_flat.as_ref());
    r.put_opt(&format!("{P}РеквизитыВыплаты_Адрес_СведенияОбАдресе_Неструктурированый"), d.addr_unstructured.as_ref());

    // ИДМеры = external measure id of the decision.
    r.put_opt(&format!("{P}ИДМеры"), item.decision.external_measure_id.as_ref());
    r.put_opt(&format!("{P}КодПричиныНеоплаты"), f.reason_code.as_ref());
    r.put_opt(&format!("{P}ПричинаНеоплаты"), f.reason_text.as_ref());
    r.put_opt(&format!("{P}РеквизитыПоставщикаУслуги_ИНН"), f.provider.inn.as_ref());
    r.put_opt(&format!("{P}РеквизитыПоставщикаУслуги_КПП"), f.provider.kpp.as_ref());
    r.put_opt(&format!("{P}РеквизитыПоставщикаУслуги_ОГРН"), f.provider.ogrn.as_ref());

    r.map
}
