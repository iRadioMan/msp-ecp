use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use msp_core::csv::reader::read_with_separator;
use msp_core::db::Db;
use msp_core::domain::csv_spec::{decisions_columns, facts_columns};
use msp_core::domain::models::*;
use msp_core::import::decisions_template::{import, ImportOptions};
use msp_core::service::*;

struct Seed {
    org_id: String,
    profile_id: String,
}

fn setup(dir: &Path) -> Db {
    let db = Db::open(dir).expect("open db");
    settings_api::setup(&db, "central", "5184", "22", Some("test-pass".into())).expect("setup");
    dictionaries::seed_defaults(&db).expect("seed");
    db
}

fn seed_reference(db: &Db) -> Seed {
    let org = dictionaries::upsert_organization(db, OrganizationInput {
        id: None,
        name: "Школа №1".into(),
        provider_id: "5184".into(),
        ecp_onmsz_id: Some("7000000001".into()),
        inn: None, kpp: None, ogrn: None,
        region_code: "22".into(),
        oktmo: Some("1646000".into()),
        address: None,
        is_active: Some(true),
    }).expect("org");
    let m = dictionaries::upsert_measure(db, MeasureInput {
        id: None,
        code: "220063".into(),
        name: "Бесплатное питание".into(),
        default_form_code: Some("2".into()),
        default_periodicity_code: Some("2".into()),
        default_financing_code: Some("5".into()),
        default_basis_code: Some("1".into()),
        default_unit_code: Some("796".into()),
        default_amount: None,
        is_active: Some(true),
    }).expect("measure");
    let p = dictionaries::upsert_profile(db, ProfileInput {
        id: None,
        organization_id: org.id.clone(),
        measure_id: m.id.clone(),
        name: "Питание школьников".into(),
        local_measure_uuid: "6529e60b-deae-4064-aaf3-8f38b69fcf1b".into(),
        local_measure_code: "2201542200072".into(),
        local_category_uuid: "fd1513e3-f8d8-4f0e-8521-989de4ba2415".into(),
        local_category_code: "2201542200072146001".into(),
        form_code: "2".into(),
        periodicity_code: "2".into(),
        financing_code: "5".into(),
        basis_code: "1".into(),
        unit_code: "796".into(),
        default_amount: Some("1".into()),
        default_status_fact_code: Some("1".into()),
        fact_date_rule: Some("last_day".into()),
        default_delivery_json: None,
        default_provider_json: None,
        active_from: None, active_to: None,
        is_active: Some(true),
    }).expect("profile");
    Seed { org_id: org.id, profile_id: p.id }
}

fn make_citizen(db: &Db, snils: &str, last: &str) -> String {
    citizens::upsert_citizen(db, CitizenInput {
        id: None,
        snils: snils.into(),
        last_name: last.into(),
        first_name: "Имя".into(),
        middle_name: Some("Отчество".into()),
        birth_date: Some("2015-06-05".into()),
        birth_day: None, birth_month: None, birth_year: None,
        group_label: Some("1А".into()),
        notes: None,
    }).expect("citizen").id
}


fn accept_decision(db: &Db, id: &str) {
    let conn = db.pool.get().unwrap();
    conn.execute("UPDATE decisions SET workflow_status='accepted' WHERE id=?1", [id]).unwrap();
}

fn make_decision(db: &Db, s: &Seed, citizen_id: &str, number: &str, ext: &str, ecp: Option<&str>) -> String {
    let d = decisions::upsert_decision(db, &DecisionInput {
        id: None,
        organization_id: s.org_id.clone(),
        profile_id: s.profile_id.clone(),
        recipient_id: citizen_id.into(),
        doc_type_code: "3".into(),
        action_type_code: "1".into(),
        decision_number: number.into(),
        decision_date: "2026-09-01".into(),
        tech_datetime: Some("2026-09-01T10:00".into()),
        basis_code: Some("1".into()),
        application_ecp_number: Some("APP-1".into()),
        form_code: Some("2".into()),
        periodicity_code: Some("2".into()),
        financing_code: Some("5".into()),
        external_measure_id: Some(ext.into()),
        source_decision_id: None,
        ecp_measure_id: None,
        historical: Some(true),
        periods: Some(vec![Period {
            v: 1,
            date_from: "2026-09-01".into(),
            date_to: Some("2027-05-31".into()),
            amount: Some("1".into()),
            unit_code: Some("796".into()),
            monetary_equivalent: Some("1530".into()),
            monetization: None,
            comment: None,
            content: None,
        }]),
        related: Some(vec![]),
        es_tru: Some(vec![]),
        extra: Some(BTreeMap::new()),
    }).expect("decision");
    if let Some(e) = ecp {
        decisions::set_ecp_measure_id(db, &d.id, e).expect("set ecp");
    }
    d.id
}

#[test]
fn csv_decisions_golden() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let s = seed_reference(&db);
    let cid = make_citizen(&db, "11223344595", "Иванова");
    make_decision(&db, &s, &cid, "12", "EXT-1", None);

    let out = tmp.path().join("exports");
    let batch = exports::export_create(&db, "decisions", &[s.org_id.clone()], None, &out).expect("export");
    assert_eq!(batch.workflow_status, "generated");
    let bytes = std::fs::read(&batch.file_path).unwrap();
    // UTF-8 BOM
    assert_eq!(&bytes[0..3], &[0xEF, 0xBB, 0xBF], "BOM expected");
    // CRLF present
    assert!(bytes.windows(2).any(|w| w == b"\r\n"), "CRLF expected");
    let (header, rows) = read_with_separator(Path::new(&batch.file_path), b',').unwrap();
    assert_eq!(header, decisions_columns().iter().map(|s| s.to_string()).collect::<Vec<_>>());
    // base + record + period
    assert_eq!(rows.len(), 3, "expected base + record + period rows");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("true"), "historical bool as true");
    assert!(text.contains("1530"), "monetary equivalent");
    assert!(text.contains("05.06.2015"), "recipient date formatted dd.MM.yyyy");
    // separator is ',' and header has no unquoted ';'
    assert!(!header.iter().any(|h| h.contains(';')));
}

#[test]
fn csv_facts_golden() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let s = seed_reference(&db);
    let cid = make_citizen(&db, "11223344595", "Иванова");
    let did = make_decision(&db, &s, &cid, "12", "EXT-1", Some("ECP-777"));
    // accept the decision so facts validate
    decisions::set_ecp_measure_id(&db, &did, "ECP-777").unwrap();
    let f = facts::upsert_fact(&db, &FactInput {
        id: None,
        organization_id: s.org_id.clone(),
        decision_id: did.clone(),
        doc_type_code: "15".into(),
        fact_status_code: Some("1".into()),
        amount: Some("1".into()),
        unit_code: Some("796".into()),
        fact_date: Some("2026-09-30".into()),
        period_from: "2026-09-01".into(),
        period_to: "2026-09-30".into(),
        delivery: None,
        provider: None,
        reason_code: None,
        reason_text: None,
    }).expect("fact");
    let _ = &f;
    let out = tmp.path().join("exports");
    let batch = exports::export_create(&db, "facts", &[s.org_id.clone()], None, &out).expect("export facts");
    let (header, rows) = read_with_separator(Path::new(&batch.file_path), b',').unwrap();
    assert_eq!(header, facts_columns().iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(header.len(), 56);
    assert_eq!(rows.len(), 2, "base + one fact row");
    let text = std::fs::read_to_string(&batch.file_path).unwrap();
    assert!(text.contains("ECP-777"), "ИДМерыЕЦП present");
    assert!(text.contains("EXT-1"), "ИДМеры present");
}

#[test]
fn template_import_anonymized() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/decisions_template_sample.xlsx");
    let rep = import(&db, &fx, &ImportOptions::default()).expect("import");
    assert!(rep.errors.is_empty(), "unexpected errors: {:?}", rep.errors);
    assert_eq!(rep.created, 2, "two decisions created");
    assert_eq!(rep.decisions.len(), 2);
    let d = decisions::get_decision(&db, &rep.decisions[0]).unwrap();
    assert_eq!(d.periods[0].date_from, "2026-09-01");
    assert_eq!(d.periods[0].date_to.as_deref(), Some("2027-05-31"));
    assert_eq!(d.periods[0].amount.as_deref(), Some("1"));
    assert_eq!(d.periods[0].unit_code.as_deref(), Some("796"));
    assert_eq!(d.periods[0].monetary_equivalent.as_deref(), Some("1530"));
    assert!(d.historical);
}

#[test]
fn template_import_invalid_snils_from_original() {
    let original = PathBuf::from(r"D:/Загрузки/Опека (1).xlsx");
    if !original.exists() {
        eprintln!("skip: original fixture not present");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let rep = import(&db, &original, &ImportOptions::default()).expect("import original");
    assert_eq!(rep.created, 0, "no decisions created from invalid SNILS");
    assert_eq!(rep.errors.len(), 2, "two SNILS errors expected, got {:?}", rep.errors);
    assert_eq!(citizens::count_citizens(&db).unwrap(), 0, "no citizens created");
}

#[test]
fn protocol_partial_and_retry() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let s = seed_reference(&db);
    let c1 = make_citizen(&db, "11223344595", "Иванова");
    let c2 = make_citizen(&db, "00123035457", "Петрова");
    let c3 = make_citizen(&db, "10000000009", "Сидорова");
    make_decision(&db, &s, &c1, "12", "E1", None);
    make_decision(&db, &s, &c2, "13", "E2", None);
    make_decision(&db, &s, &c3, "14", "E3", None);
    let out = tmp.path().join("exports");
    let batch = exports::export_create(&db, "decisions", &[s.org_id.clone()], None, &out).expect("export");
    let items = exports::list_batch_items(&db, &batch.id).unwrap();
    assert_eq!(items.len(), 3);
    // Build protocol: 1 accepted, 2 rejected.
    let csv_path = tmp.path().join("protocol_partial.csv");
    let mut content = String::from("Решение_ИДЗаписи;Статус;Ошибка\n");
    content.push_str(&format!("{};Принято;\n", items[0].record_guid));
    content.push_str(&format!("{};Отклонено;Неверный СНИЛС\n", items[1].record_guid));
    content.push_str(&format!("{};Отклонено;ФИО не совпадает\n", items[2].record_guid));
    std::fs::write(&csv_path, content.as_bytes()).unwrap();
    let res = protocol::apply(&db, &batch.id, &csv_path, "auto").expect("apply");
    assert_eq!(res.accepted, 1);
    assert_eq!(res.rejected, 2);
    assert_eq!(res.batch_status, "partially_accepted");
    let b = exports::get_batch(&db, &batch.id).unwrap();
    assert_eq!(b.workflow_status, "partially_accepted");

    // Retry only rejected → new batch with 2 items and new GUIDs.
    let old_guids: Vec<String> = items.iter().map(|i| i.record_guid.clone()).collect();
    let nb = exports::retry_rejected(&db, &batch.id, &out).expect("retry");
    let nitems = exports::list_batch_items(&db, &nb.id).unwrap();
    assert_eq!(nitems.len(), 2, "only rejected retried");
    for it in &nitems {
        assert!(!old_guids.contains(&it.record_guid), "new record guid expected");
    }
    // accepted item must not be in the retry batch
    let accepted_entity = &items[0].entity_id;
    assert!(!nitems.iter().any(|i| &i.entity_id == accepted_entity), "accepted not in retry");
}

#[test]
fn facts_duplicate_month() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let s = seed_reference(&db);
    // 3 decisions with accepted facts.
    let mut accepted_decisions = Vec::new();
    for (i, snils) in ["11223344595", "00123035457", "10000000009"].iter().enumerate() {
        let cid = make_citizen(&db, snils, &format!("Фамилия{i}"));
        let did = make_decision(&db, &s, &cid, &format!("{}", 20 + i), &format!("E{i}"), Some(&format!("ECP-{i}")));
        accept_decision(&db, &did);
        let f = facts::upsert_fact(&db, &FactInput {
            id: None, organization_id: s.org_id.clone(), decision_id: did.clone(), doc_type_code: "15".into(),
            fact_status_code: Some("1".into()), amount: Some("1".into()), unit_code: Some("796".into()),
            fact_date: Some("2026-09-30".into()), period_from: "2026-09-01".into(), period_to: "2026-09-30".into(),
            delivery: None, provider: None, reason_code: None, reason_text: None,
        }).unwrap();
        facts::set_fact_status(&db, &f.id, "accepted").unwrap();
        accepted_decisions.push(did);
    }
    // 1 rejected fact.
    {
        let cid = make_citizen(&db, "20000000018", "Отклонённая");
        let did = make_decision(&db, &s, &cid, "30", "REJ", Some("ECP-REJ"));
        let f = facts::upsert_fact(&db, &FactInput {
            id: None, organization_id: s.org_id.clone(), decision_id: did, doc_type_code: "15".into(),
            fact_status_code: Some("1".into()), amount: Some("1".into()), unit_code: Some("796".into()),
            fact_date: Some("2026-09-30".into()), period_from: "2026-09-01".into(), period_to: "2026-09-30".into(),
            delivery: None, provider: None, reason_code: None, reason_text: None,
        }).unwrap();
        facts::set_fact_status(&db, &f.id, "rejected").unwrap();
    }
    // 1 decision without ecp id + accepted fact.
    {
        let cid = make_citizen(&db, "30000000027", "БезИд");
        let did = make_decision(&db, &s, &cid, "31", "NOECP", None);
        // accepted fact requires ecp when creating via upsert; craft directly is blocked,
        // so we skip fact and just ensure the decision is skipped by duplicate.
        let _ = did;
    }
    let summary = facts::duplicate_month(&db, "2026-09", "2026-10", None, None, false).expect("dup");
    assert_eq!(summary.created, 3, "three drafts created: {:?}", summary.messages);
    // verify periods of created drafts
    let oct = facts::list_facts(&db, &FactFilter { month: Some("2026-10".into()), workflow_status: Some("draft".into()), ..Default::default() }).unwrap();
    assert_eq!(oct.len(), 3);
    for f in &oct {
        assert_eq!(f.period_from, "2026-10-01");
        assert_eq!(f.period_to, "2026-10-31");
    }
    // idempotent
    let again = facts::duplicate_month(&db, "2026-09", "2026-10", None, None, false).expect("dup2");
    assert_eq!(again.created, 0);
}

#[test]
fn sync_two_nodes_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let dir_a = tmp.path().join("a");
    let dir_b = tmp.path().join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let a = setup(&dir_a);
    let b = setup(&dir_b);
    // Same citizen on both → same deterministic id.
    let ca = make_citizen(&a, "11223344595", "Иванов");
    let cb = make_citizen(&b, "11223344595", "Иванов");
    assert_eq!(ca, cb, "deterministic citizen id");
    // Change name on A (newer).
    std::thread::sleep(std::time::Duration::from_millis(20));
    citizens::upsert_citizen(&a, CitizenInput {
        id: Some(ca.clone()), snils: "11223344595".into(), last_name: "Иванов-Новый".into(),
        first_name: "Имя".into(), middle_name: Some("Отчество".into()), birth_date: Some("2015-06-05".into()),
        birth_day: None, birth_month: None, birth_year: None, group_label: Some("1А".into()), notes: None,
    }).unwrap();
    let export = sync_api::sync_export(&a, &dir_a, "test-pass", &[]).expect("export");
    let pkg_path = PathBuf::from(&export.path);
    let preview = sync_api::sync_preview(&b, &pkg_path, "test-pass").expect("preview");
    assert!(preview.updated >= 1);
    let res = sync_api::sync_apply(&b, &pkg_path, "test-pass").expect("apply");
    assert!(res.new + res.updated >= 1);
    let merged = citizens::get_citizen(&b, &cb).unwrap();
    assert_eq!(merged.last_name, "Иванов-Новый", "newer name wins");
}

#[test]
fn authoritative_classifiers_and_import() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());

    let docs = dictionaries::list_classifiers(&db, "doc_type").unwrap();
    let name = |c: &str| docs.iter().find(|x| x.code == c).map(|x| x.name.clone()).unwrap_or_default();
    assert_eq!(name("5"), "Решение о прекращении");
    assert_eq!(name("6"), "Решение о приостановлении");
    assert_eq!(name("13"), "Решение об обнаружении ошибки");
    assert_eq!(name("14"), "Решение о перерасчёте");
    assert_eq!(docs.len(), 13);

    assert_eq!(dictionaries::list_classifiers(&db, "es_type").unwrap().len(), 4);
    assert_eq!(dictionaries::list_classifiers(&db, "es_block_reason").unwrap().len(), 7);
    assert_eq!(dictionaries::list_classifiers(&db, "action_type").unwrap().len(), 11);
    let forms = dictionaries::list_classifiers(&db, "form").unwrap();
    assert_eq!(forms.len(), 6);
    assert!(forms.iter().any(|c| c.code == "7" && c.name == "Электронный сертификат"));
    assert_eq!(dictionaries::list_classifiers(&db, "periodicity").unwrap().len(), 8);
    assert_eq!(dictionaries::list_classifiers(&db, "basis").unwrap().len(), 3);
    let sf = dictionaries::list_classifiers(&db, "status_fact").unwrap();
    assert_eq!(sf.len(), 2);
    assert!(sf.iter().any(|c| c.code == "5" && c.name == "Доставлено"));
    assert_eq!(dictionaries::list_classifiers(&db, "delivery_method").unwrap().len(), 7);
    assert_eq!(dictionaries::list_classifiers(&db, "okei").unwrap().len(), 4);

    // Import a single-kind classifier file (Код;Наименование).
    let p = tmp.path().join("period.csv");
    std::fs::write(&p, "Код;Наименование\n01;Причина А\n02;Причина Б\n").unwrap();
    let rep = dictionaries::import_classifiers(&db, &p, Some("reason_status")).unwrap();
    assert_eq!(rep.imported, 2);
    assert_eq!(dictionaries::list_classifiers(&db, "reason_status").unwrap().len(), 2);

    // Import a multi-kind file (Вид;Код;Наименование).
    let p2 = tmp.path().join("multi.csv");
    std::fs::write(&p2, "Вид;Код;Наименование\nform;2;Натуральная\nfinancing;5;Бюджет\n").unwrap();
    let rep2 = dictionaries::import_classifiers(&db, &p2, None).unwrap();
    assert_eq!(rep2.imported, 2);
    assert_eq!(rep2.kinds, 2);

    // Export round-trip.
    let out = tmp.path().join("classifiers.csv");
    dictionaries::export_classifiers(&db, &out).unwrap();
    let txt = std::fs::read_to_string(&out).unwrap();
    assert!(txt.contains("kind;code;name"));
    assert!(txt.contains("reason_status;01;Причина А"));
}

#[test]
fn app_info_includes_version() {
    let tmp = tempfile::tempdir().unwrap();
    let db = setup(tmp.path());
    let info = settings_api::app_info(&db).unwrap();
    assert_eq!(info.app_version, env!("CARGO_PKG_VERSION"));
    assert!(!info.app_version.is_empty());
    assert_eq!(info.node_role, "central");
}

#[test]
fn satellite_can_create_facts_and_return_them() {
    let tmp = tempfile::tempdir().unwrap();
    let central_dir = tmp.path().join("central");
    let sat_dir = tmp.path().join("satellite");
    std::fs::create_dir_all(&central_dir).unwrap();
    std::fs::create_dir_all(&sat_dir).unwrap();

    // Central: references + accepted decision with ECP measure id.
    let central = setup(&central_dir);
    let s = seed_reference(&central);
    let cid = make_citizen(&central, "11223344595", "Иванова");
    let did = make_decision(&central, &s, &cid, "12", "EXT-1", Some("ECP-777"));
    accept_decision(&central, &did);
    let pkg = sync_api::sync_export(&central, &central_dir, "test-pass", &[]).unwrap();

    // Satellite: empty, imports the reference package.
    let sat = Db::open(&sat_dir).unwrap();
    settings_api::setup(&sat, "satellite", "5184", "22", Some("test-pass".into())).unwrap();
    let pkg_path = PathBuf::from(&pkg.path);
    assert!(sync_api::sync_preview(&sat, &pkg_path, "test-pass").unwrap().new > 0);
    sync_api::sync_apply(&sat, &pkg_path, "test-pass").unwrap();
    let d = decisions::get_decision(&sat, &did).unwrap();
    assert_eq!(d.ecp_measure_id.as_deref(), Some("ECP-777"));
    assert_eq!(d.workflow_status, "accepted");

    // Satellite can enter a fact (it must NOT be central-only).
    let f = facts::upsert_fact(&sat, &FactInput {
        id: None,
        organization_id: s.org_id.clone(),
        decision_id: did.clone(),
        doc_type_code: "15".into(),
        fact_status_code: Some("5".into()),
        amount: Some("1".into()),
        unit_code: Some("796".into()),
        fact_date: Some("2026-09-30".into()),
        period_from: "2026-09-01".into(),
        period_to: "2026-09-30".into(),
        delivery: None,
        provider: None,
        reason_code: None,
        reason_text: None,
    }).expect("satellite must be able to create facts");
    assert_eq!(f.workflow_status, "draft");

    // But export to ECP stays central-only.
    let err = exports::export_create(&sat, "facts", &[s.org_id.clone()], None, &tmp.path().join("sat-exp")).unwrap_err();
    assert_eq!(err.code, "E_FORBIDDEN");

    // Send facts back to central.
    let back = sync_api::sync_export(&sat, &sat_dir, "test-pass", &[]).unwrap();
    sync_api::sync_apply(&central, Path::new(&back.path), "test-pass").unwrap();
    let central_facts = facts::list_facts(&central, &FactFilter {
        organization_id: Some(s.org_id.clone()),
        ..Default::default()
    }).unwrap();
    assert!(central_facts.iter().any(|x| x.decision_id == did && x.period_from == "2026-09-01"));
}
