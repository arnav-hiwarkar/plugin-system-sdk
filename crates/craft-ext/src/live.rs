use super::{Draft, Path, Result, bounded, write_recipe};

pub(crate) fn run(args: &[&str]) -> Result<()> {
    let [file, "--id", id] = args else { return Err("Usage: craft-ext live <formula.live> --id <owned-id>".into()) };
    let draft = Draft::from_live(id, &bounded(Path::new(file), Draft::MAX_LIVE_BYTES)?)?;
    write_recipe(id, &draft.source()?)
}
