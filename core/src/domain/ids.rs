use uuid::{uuid, Uuid};

/// Fixed namespaces. NEVER change these: existing citizen/decision IDs depend on them.
pub const NS_CITIZEN: Uuid = uuid!("742b668c-40dc-4d12-b0c8-7be108c133bc");
pub const NS_DECISION: Uuid = uuid!("2262054a-433b-4c2d-9420-96c554f7ba1d");
pub const NS_MEASURE_EXT: Uuid = uuid!("88109b7c-0e75-401e-ac20-938050b0d0a6");

/// Deterministic citizen id from an 11-digit SNILS.
pub fn citizen_id(snils: &str) -> Uuid {
    let digits: String = snils.chars().filter(|c| c.is_ascii_digit()).collect();
    Uuid::new_v5(&NS_CITIZEN, digits.as_bytes())
}

/// Deterministic decision id from org + number + action-type code.
pub fn decision_id(org: Uuid, number: &str, action: &str) -> Uuid {
    Uuid::new_v5(&NS_DECISION, format!("{}|{}|{}", org, number, action).as_bytes())
}

/// External measure id for a NEW measure (decision type 3 only).
pub fn external_measure_id(decision: Uuid) -> String {
    Uuid::new_v5(&NS_MEASURE_EXT, decision.to_string().as_bytes()).to_string()
}

/// New random UUIDv7 for entities whose id is not deterministic.
pub fn new_id() -> Uuid {
    Uuid::now_v7()
}

/// New random UUIDv4, used for batch ids and per-attempt record GUIDs.
pub fn new_guid() -> String {
    Uuid::new_v4().to_string()
}

/// Lowercase, hyphenated, no braces. Returns None if not a valid UUID.
pub fn normalize_guid(raw: &str) -> Option<String> {
    let t = raw.trim().trim_start_matches('{').trim_end_matches('}');
    Uuid::parse_str(t).ok().map(|u| u.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn citizen_id_is_deterministic_and_normalizes_separators() {
        let a = citizen_id("112-233-445 95");
        let b = citizen_id("11223344595");
        assert_eq!(a, b);
        assert_ne!(a, citizen_id("11223344596"));
    }

    #[test]
    fn decision_id_stable() {
        let org = Uuid::parse_str("11111111-1111-7111-8111-111111111111").unwrap();
        let a = decision_id(org, "12", "1");
        assert_eq!(a, decision_id(org, "12", "1"));
        assert_ne!(a, decision_id(org, "12", "2"));
    }

    #[test]
    fn measure_id_kind_is_uuid_v5_format() {
        let m = external_measure_id(Uuid::nil());
        assert_eq!(m.len(), 36);
        assert!(Uuid::parse_str(&m).is_ok());
    }
}
