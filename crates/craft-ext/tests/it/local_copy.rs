use super::{fs, run, tempdir};
use serde_json::Value;

#[test]
fn confirmation_covers_the_entire_suite_operation() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let bytes = include_bytes!("../../../../examples/suites/CutRoom.craftplugin");
    fs::write(dir.join("original"), bytes).unwrap();
    let inspect =
        |action: &str, input: &str| -> Value { serde_json::from_str(&run(dir, &["local-copy", action, input, ".", "--json"], true)).unwrap() };
    let mut input = String::from("original");
    for action in ["stage", "retire", "restore"] {
        let plan = inspect(action, &input);
        assert_eq!(plan["confirmed"], false);
        let summary = &plan["summary"];
        assert_eq!(summary["entries"].as_array().unwrap().len(), 3);
        let destination = std::path::Path::new(summary["destination"].as_str().unwrap());
        assert!(!destination.exists());
        let confirm = |key: &str, ok| run(dir, &["local-copy", action, &input, ".", "--confirm", key, "--json"], ok);
        assert!(confirm(summary["digest"].as_str().unwrap(), false).contains("operation changed"));
        assert!(!destination.exists());
        let done: Value = serde_json::from_str(&confirm(plan["operation"].as_str().unwrap(), true)).unwrap();
        assert_eq!(done["confirmed"], true);
        assert_eq!(&done["summary"], summary);
        assert_eq!(fs::read(destination).unwrap().as_slice(), bytes);
        assert_eq!(dir.join(&input).exists(), action == "stage");
        input = destination.to_str().unwrap().into();
    }
    assert_eq!(fs::read(dir.join("original")).unwrap().as_slice(), bytes);
}
