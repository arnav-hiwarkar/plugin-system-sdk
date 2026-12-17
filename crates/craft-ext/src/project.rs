use crate::{
    MAX_PACKAGE_BYTES, Package, Result, SCHEMA_ID, SDK, bounded, display, line, oracle, publish,
    recipe::{HARNESS, Inputs, SOURCE, manifest},
    sync_dir,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    path::Path,
};

const STATE: &str = ".craft/state";
const CANDIDATE: &str = ".craft/candidate";
const REBUILD: &str = "No intact candidate. Run build and test again.";
const UNTESTED: &str = "No passing test for this build. Run craft-ext test --expect glow-a.";

pub fn new(id: &str) -> Result<()> {
    let config = manifest(id)?;
    let parent = env::current_dir()?;
    let root = parent.join(id);
    let path = display(&root)?;
    if root.try_exists()? {
        return Err("Destination exists. Choose a new project ID or directory.".into());
    }
    let tmp = tempfile::Builder::new().prefix(".new-").tempdir_in(&parent)?;
    let stage = tmp.path();
    fs::create_dir(stage.join("src"))?;
    fs::create_dir(stage.join(".craft"))?;
    for (name, data) in [("Craft.toml", config.as_str()), ("src/lib.rs", SOURCE), ("glow-a.sha256", HARNESS), (".craft/lock", "")] {
        publish(&stage.join(name), data.as_bytes(), false)?;
    }
    sync_dir(stage)?;
    fs::rename(stage, &root)?;
    let _ = tmp.keep();
    sync_dir(&parent)?;
    line(path)
}

pub enum Command {
    Build,
    Test,
    Pack,
}

pub fn command(cmd: Command) -> Result<()> {
    let directory = Path::new(".craft");
    if !directory.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("No local kit state. Run from the generated project root.".into());
    }
    let lock = directory.join("lock");
    if !lock.symlink_metadata()?.is_file() {
        return Err("Missing project lock. Restore the scaffold.".into());
    }
    let lock = File::options().read(true).write(true).open(lock)?;
    lock.try_lock().map_err(|_| "Project busy. Retry after the other command finishes.")?;
    match cmd {
        Command::Build => build(),
        Command::Test => test(),
        Command::Pack => pack(),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    input: Inputs,
    digest: String,
    schema: String,
    tested: bool,
}

pub(super) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Snapshot {
    fn save(&self) -> Result<()> {
        let mut body = serde_json::to_vec(self)?;
        body.extend_from_slice(hash(&body).as_bytes());
        publish(Path::new(STATE), &body, true)
    }
    fn load() -> Result<Self> {
        let data = bounded(Path::new(STATE), 160 * 1024).map_err(|_| REBUILD)?;
        let (body, check) = data.split_at(data.len().checked_sub(64).ok_or(REBUILD)?);
        if hash(body).as_bytes() != check {
            return Err(REBUILD.into());
        }
        Ok(serde_json::from_slice(body).map_err(|_| REBUILD)?)
    }
    fn verify(&self) -> Result<Package> {
        let bytes = bounded(Path::new(CANDIDATE), MAX_PACKAGE_BYTES)?;
        let package = Package::read(&bytes, SDK)?;
        if self.digest != package.digest() || self.schema != SCHEMA_ID || self.input.lower()?.bytes() != package.bytes() {
            return Err("Candidate differs from its frozen Build input. Rebuild and test again.".into());
        }
        Ok(package)
    }
}

fn build() -> Result<()> {
    publish(Path::new(STATE), b"retired", true)?;
    let input = Inputs::capture()?;
    let package = input.lower()?;
    if input != Inputs::capture()? {
        return Err("Project changed while building. Save and retry.".into());
    }
    publish(Path::new(CANDIDATE), package.bytes(), true)?;
    Snapshot { input, digest: package.digest().into(), schema: SCHEMA_ID.into(), tested: false }.save()
}

fn test() -> Result<()> {
    let mut state = Snapshot::load()?;
    state.tested = false;
    state.save()?;
    let package = state.verify()?;
    oracle::verify()?;
    state.tested = true;
    state.save()?;
    line(&format!("{} {SCHEMA_ID}", package.digest()))
}

fn pack() -> Result<()> {
    let state = Snapshot::load()?;
    if !state.tested {
        return Err(UNTESTED.into());
    }
    let package = state.verify()?;
    let output = env::current_dir()?.join(format!("{}-{}.craftplugin", package.id(), package.digest()));
    let path = display(&output)?;
    publish(&output, package.bytes(), false)?;
    line(path)
}
