mod audit;
mod card;
mod compare;
mod compatibility;
mod golden;
mod library;
mod local_copy;
mod suite;
mod tool;
use craft_plugin_review::{Review, glow::ReceiptComparison};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::tempdir;

const TEST: &[&str] = &["test", "--expect", "glow-a"];
const NEW: &[&str] = &["new", "glow", "--id", "org.example.glow"];
const EXAMPLE: &str = include_str!("../../../craft-plugin/tests/fixtures/dependent/src/lib.rs");

fn run(dir: &Path, args: &[&str], ok: bool) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_craft-ext")).args(args).current_dir(dir).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.success(), ok, "{args:?} {stdout:?} {stderr:?}");
    if ok {
        assert!(stderr.is_empty(), "{stderr}");
        stdout
    } else {
        assert_eq!(stdout, "");
        assert!(stderr.starts_with("BLOCKED — "), "{stderr}");
        stderr
    }
}
fn project(base: &Path) -> PathBuf {
    let text = run(base, NEW, true);
    let path = PathBuf::from(text.strip_suffix('\n').unwrap());
    assert!(path.is_absolute());
    assert_eq!(fs::read_to_string(path.join("src/lib.rs")).unwrap(), EXAMPLE);
    path
}

#[test]
fn first_walk_freezes_input_and_inspects_outside_project() {
    let root = tempfile::Builder::new().prefix("kit space ").tempdir().unwrap();
    let dir = project(root.path());
    run(&dir, &["pack"], false);
    assert_eq!(run(&dir, &["build"], true), "");
    run(&dir, &["pack"], false);
    fs::write(dir.join("src/lib.rs"), EXAMPLE.replace("0.8", "0.9")).unwrap();
    let receipt = run(&dir, TEST, true);
    fs::remove_file(dir.join("Craft.toml")).unwrap();
    let export = run(&dir, &["pack"], true);
    let path = export.trim_end_matches('\n');
    let bytes = fs::read(path).unwrap();
    let hash = Sha256::digest(&bytes).iter().map(|x| format!("{x:02x}")).collect::<String>();
    assert_eq!(receipt, format!("{hash} craft.glow.strength.1\n"));
    let mut retained = Review::default();
    let imported = retained.import(&bytes).unwrap();
    assert_eq!(imported.digest, hash);
    assert!(!imported.enabled);
    let checked = retained.compare(&receipt).unwrap();
    assert_eq!(checked.comparison, Some(ReceiptComparison::Match));
    assert!(!checked.enabled);
    let text = run(root.path(), &["inspect", path], true);
    assert_eq!(retained.compare(&text).unwrap().comparison, Some(ReceiptComparison::Invalid));
    assert_eq!(text.lines().count(), 4);
    assert!(text.starts_with("UNBOUND"));
    assert!(text.contains(&format!("ID org.example.glow · version 0.1.0 · entry glow · digest {hash}")));
    assert!(text.contains("exact, EC255, PC255"));
    assert_eq!(run(&dir, &["pack"], true), export);
    run(&dir, &["build"], false);
    run(&dir, &["pack"], false);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn new_preserves_existing_projects_and_refuses_reserved_ids() {
    let root = tempdir().unwrap();
    let dir = project(root.path());
    fs::write(dir.join("src/lib.rs"), "my edits").unwrap();
    run(root.path(), NEW, false);
    assert_eq!(fs::read_to_string(dir.join("src/lib.rs")).unwrap(), "my edits");
    for id in ["com.artcraft.test", "undotted", "a..b"] {
        run(root.path(), &["new", "glow", "--id", id], false);
    }
}

#[test]
fn build_checks_literal_spelling_wiring_and_the_last_token_without_execution() {
    let root = tempdir().unwrap();
    let dir = project(root.path());
    let src = dir.join("src/lib.rs");
    let spaced = EXAMPLE.replace("let bright", "let /* split */ bright").replace("::", " :: ");
    fs::write(&src, spaced).unwrap();
    run(&dir, &["build"], true);
    for invalid in [
        EXAMPLE.replace("0.8", "0.9"),
        EXAMPLE.replace("=>", "= >"),
        EXAMPLE.replace("..=", ".. ="),
        EXAMPLE.replace("glow(", "glo w("),
        EXAMPLE.replace("source.light", "bright.light"),
        EXAMPLE.replace("p.strength", "1.0"),
        EXAMPLE.replace("24.0", "24.00"),
        format!("{EXAMPLE}\n#[cfg(any())] fn unused() {{}}"),
        format!("{EXAMPLE}\ninclude!(\"other.rs\");"),
    ] {
        fs::write(&src, &invalid).unwrap();
        let why = run(&dir, &["build"], false);
        assert!(why.contains("src/lib.rs:"), "{why}");
        if invalid.contains("0.9") {
            assert!(why.contains("Expected bright threshold 0.8."));
        }
        run(&dir, TEST, false);
    }
}

#[test]
fn replaced_package_never_inherits_a_pass() {
    let root = tempdir().unwrap();
    let dir = project(root.path());
    let other = PathBuf::from(run(root.path(), &["new", "glow", "--id", "org.example.other"], true).trim_end());
    for d in [&dir, &other] {
        run(d, &["build"], true);
    }
    let staged = dir.join(".craft/candidate");
    let a = fs::read(&staged).unwrap();
    let b = fs::read(other.join(".craft/candidate")).unwrap();
    assert_ne!(a, b);
    run(&dir, TEST, true);
    fs::write(&staged, b).unwrap();
    run(&dir, &["pack"], false);
    run(&dir, TEST, false);
    fs::write(&staged, a).unwrap();
    run(&dir, &["pack"], false);
    run(&dir, TEST, true);
    let path = run(&dir, &["pack"], true);
    let path = path.trim_end();
    fs::write(path, b"unrelated file").unwrap();
    run(&dir, &["pack"], false);
    assert_eq!(fs::read(path).unwrap(), b"unrelated file");
    run(&dir, &["inspect", path], false);
    fs::write(dir.join(".craft/state"), b"partial").unwrap();
    run(&dir, &["pack"], false);
}

#[test]
fn exclusion_and_harness_integrity() {
    let root = tempdir().unwrap();
    let dir = project(root.path());
    let lock = fs::OpenOptions::new().read(true).write(true).open(dir.join(".craft/lock")).unwrap();
    lock.try_lock().unwrap();
    run(&dir, &["build"], false);
    drop(lock);
    fs::write(dir.join("glow-a.sha256"), "changed").unwrap();
    run(&dir, &["build"], false);
    run(&dir, TEST, false);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_confined_bake_requires_opt_in_and_writes_only_editable_samples() {
    use craft_plugin_review::{Draft, SampledCurve, reference::Reference};
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("Arc.rgb"), include_bytes!("../../../../experiments/tile/examples/bake/Arc.rgb")).unwrap();
    let bake = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_craft-ext"))
            .current_dir(dir)
            .args(["bake", "Arc.rgb"])
            .args(args)
            .args(["--id", "org.example.arc"])
            .output()
            .unwrap()
    };
    let source = dir.join("org.example.arc.json");
    assert!(!bake(&[]).status.success());
    assert!(!source.exists());
    let result = bake(&["--allow-generated-curve", "beacon"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let draft = Draft::read(&fs::read(source).unwrap()).unwrap();
    let (curve, _, _) = SampledCurve::from_blocks(Reference::Beacon, &draft.blocks().unwrap()).unwrap();
    assert_eq!(curve.values().len(), 17);
    assert_eq!(curve.values()[8], [0.5, 0.25, 0.5_f32.sqrt()]);
    assert!(!dir.join("org.example.arc.craftplugin").exists());
    let mut review = Review::default();
    assert!(!review.import(&draft.recipe().unwrap().pack().unwrap()).unwrap().enabled);
}

#[test]
fn create_and_verify_require_matching_source_and_an_explicit_destination() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let create = ["create", "RippleTime", "--id", "studio.example.delay", "--for", "EffectCraft"];
    let verify = ["verify", "studio.example.delay.json", "studio.example.delay.craftplugin", "--for", "effectcraft"];
    let mut wrong = create;
    wrong[5] = "filmcraft";
    assert!(run(root, &wrong, false).contains("EffectCraft"));
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    let package = root.join(verify[2]);
    fs::write(&package, b"unrelated").unwrap();
    run(root, &create, false);
    assert!(!root.join(verify[1]).exists());
    assert_eq!(fs::read(&package).unwrap(), b"unrelated");
    fs::remove_file(&package).unwrap();
    let summary = run(root, &create, true);
    assert!(summary.contains("Off") && summary.contains("Plugin Package"));
    assert_eq!(summary, run(root, &create, true));
    assert!(run(root, &verify, true).contains("Matching source"));
    let mut other = verify;
    other[4] = "photocraft";
    run(root, &other, false);
    fs::remove_file(&package).unwrap();
    assert_eq!(summary, run(root, &create, true));
    let json = root.join(verify[1]);
    let source = fs::read_to_string(&json).unwrap().replace("studio.example.delay", "studio.example.variant");
    fs::write(&json, &source).unwrap();
    assert!(run(root, &verify, false).contains("different package"));
    run(root, &create, false);
    assert_eq!(fs::read_to_string(json).unwrap(), source);
}

#[test]
fn imported_sources_use_the_same_off_and_destination_checks() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for (cmd, source, editor) in [
        ("live", "live/Ripples.live", "PhotoCraft"),
        ("mesh", "mesh/lantern.obj", "EffectCraft"),
        ("spatial", "spatial/swing.json", "EffectCraft"),
        ("portable", "portable/Embers.gpl", "FilmCraft"),
    ] {
        let id = format!("org.example.{cmd}");
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(source);
        let args = [cmd, path.to_str().unwrap(), "--id", &id, "--for", editor];
        if cmd == "live" {
            let mut wrong = args;
            wrong[5] = "FilmCraft";
            run(root, &wrong, false);
            assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        }
        let output = run(root, &args, true);
        assert!(output.contains("Off"));
        assert_eq!(run(root, &args, true), output);
        let package = format!("{id}.craftplugin");
        assert!(run(root, &["verify", &format!("{id}.json"), &package, "--for", editor], true).contains("Matching source"));
        let mut revision = args.to_vec();
        revision.push("--revision");
        assert!(run(root, &revision, true).contains(&format!("{id}-")));
    }
}

#[test]
fn showcase_filters_by_featured_editor_without_hiding_portable_grades() {
    let dir = tempdir().unwrap();
    let all = run(dir.path(), &["templates", "--showcase"], true);
    assert_eq!(all.lines().count(), 30);
    for editor in ["effectcraft", "filmcraft", "photocraft"] {
        let listing = run(dir.path(), &["templates", "--for", editor, "--showcase"], true);
        assert_eq!(listing.lines().count(), 10);
        assert!(listing.lines().all(|l| l.to_ascii_lowercase().contains(&format!("{editor} showcase"))));
    }
    let one = run(dir.path(), &["templates", "--showcase", "--find", "HoneyAnamorph", "--for", "EffectCraft"], true);
    assert_eq!(one.lines().count(), 1);
    run(dir.path(), &["templates", "--find", "HoneyAnamorph", "--for", "filmcraft"], true);
    run(dir.path(), &["templates", "--showcase", "--for", "filmcraft", "--find", "HoneyAnamorph"], false);
    run(dir.path(), &["templates", "--showcase", "--showcase"], false);
}
