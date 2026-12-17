use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

const GLOW: &str = include_str!("../fixtures/dependent/src/lib.rs");

#[test]
fn glow_from_a_separate_crate() {
    assert_eq!(GLOW.len(), 343);
    assert_eq!(GLOW.lines().count(), 13);
    assert_eq!(
        Sha256::digest(GLOW).iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
        "b54007423f80b67c81af820ddcd66c54400ce2bffa7a587f71a0a178bd32ca24"
    );
    check(Case::Signed);
    check(Case::PrivatePath);
    check(Case::Metadata);
}

#[derive(Debug)]
enum Case {
    Signed,
    PrivatePath,
    Metadata,
}

fn check(case: Case) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let copy = tempfile::tempdir().unwrap();
    for file in [
        "Cargo.toml",
        "crates/craft-plugin-derive/Cargo.toml",
        "crates/craft-plugin-derive/src/lib.rs",
        "crates/craft-plugin/Cargo.toml",
        "crates/craft-plugin/examples/halo.rs",
        "crates/craft-plugin/src/lib.rs",
        "crates/craft-plugin/src/recipe.rs",
        "crates/craft-plugin/tests/fixtures/dependent/Cargo.toml",
    ] {
        let destination = copy.path().join(file);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(root.join(file), destination).unwrap();
    }

    let sdk = copy.path().join("crates/craft-plugin");
    let consumer = sdk.join("tests/fixtures/dependent");
    fs::copy(root.join("Cargo.lock"), consumer.join("Cargo.lock")).unwrap();
    let source = consumer.join("src/lib.rs");
    fs::create_dir(consumer.join("src")).unwrap();
    fs::write(&source, GLOW).unwrap();
    match case {
        Case::Signed => {}
        Case::PrivatePath => {
            let facade = sdk.join("src/lib.rs");
            let text = fs::read_to_string(&facade).unwrap();
            let parameter = "$crate::prelude::Image,";
            assert_eq!(text.matches(parameter).count(), 1);
            fs::write(facade, text.replace(parameter, "$crate::recipe::Image,")).unwrap();
        }
        Case::Metadata => {
            let probe = r#"
const _: () = {
    let (key, default, min, max) = Glow::__STRENGTH;
    assert!(matches!(key.as_bytes(), b"strength"));
    assert!(default == 1.0 && min == 0.0 && max == 1.0);
};
"#;
            fs::write(source, format!("{GLOW}{probe}")).unwrap();
        }
    }

    let output = Command::new(env!("CARGO"))
        .current_dir(&consumer)
        .args(["check", "--offline", "--lib", "--color", "never", "--message-format", "short"])
        .arg("--target-dir")
        .arg(copy.path().join("target"))
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&output.stderr);
    if matches!(case, Case::PrivatePath) {
        assert!(!output.status.success());
        let errors: Vec<_> = messages
            .lines()
            .filter(|line| line.contains(": error") || line.starts_with("error") && !line.starts_with("error: could not compile"))
            .collect();
        assert_eq!(errors.len(), 1, "{messages}");
        let path = Path::new("src").join("lib.rs");
        let diagnostic = format!("{}:11:1: error[E0603]: module `recipe` is private", path.display());
        assert!(errors[0].contains(&diagnostic), "{messages}");
    } else {
        assert!(output.status.success(), "{case:?}: {messages}");
    }
}
