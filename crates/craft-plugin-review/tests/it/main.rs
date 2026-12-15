use craft_plugin_review::{
    Review, SDK_PIN,
    glow::{Package, ReceiptComparison, SCHEMA_ID},
};

fn fixture(id: &str) -> (Vec<u8>, String) {
    let p = Package::encode(id, [0, 1, 0], SDK_PIN, &["exact", "EC255", "PC255"]).unwrap();
    (p.bytes().to_vec(), format!("{} {SCHEMA_ID}\n", p.digest()))
}

#[test]
fn retained_bytes_are_session_local_and_reimport_always_starts_off() {
    let (mut bytes, line) = fixture("org.example.glow");
    let mut first = Review::default();
    let mut second = Review::default();
    assert!(first.compare(&line).is_err());
    let initial = first.import(&bytes).unwrap();
    assert!(!initial.enabled);
    assert_eq!(initial.comparison, None);
    second.import(&bytes).unwrap();
    let original = bytes.clone();
    bytes.fill(0);
    let status = first.compare(&line).unwrap();
    assert_eq!(status.comparison, Some(ReceiptComparison::Match));
    assert!(!status.enabled);
    assert_eq!(second.status(), Some(initial.clone()));
    assert_eq!(first.import(&original).unwrap(), initial);
    assert!(first.import(&bytes).is_err());
    assert!(first.status().is_none());
    assert!(first.compare(&line).is_err());
}

#[test]
fn changing_the_line_or_package_retires_the_previous_match() {
    let (bytes, line) = fixture("org.example.glow");
    let (replacement, _) = fixture("org.example.other");
    let mut session = Review::default();
    session.import(&bytes).unwrap();
    assert_eq!(session.compare(&line).unwrap().comparison, Some(ReceiptComparison::Match));
    assert_eq!(session.compare("").unwrap().comparison, Some(ReceiptComparison::Invalid));
    assert!(!session.status().unwrap().enabled);
    session.import(&replacement).unwrap();
    let status = session.compare(&line).unwrap();
    assert_eq!(status.comparison, Some(ReceiptComparison::Mismatch));
    assert!(!status.enabled);
    session.clear();
    assert!(session.status().is_none());
}
