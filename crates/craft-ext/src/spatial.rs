use super::{Path, Result, bounded, write_recipe};
use craft_plugin_review::SpatialPath;

pub(crate) fn run(args: &[&str]) -> Result<()> {
    let [file, "--id", id] = args else {
        return Err("Usage: craft-ext spatial <path.json> --id <owned-id>".into());
    };
    let path = SpatialPath::read(&bounded(Path::new(file), SpatialPath::MAX_BYTES)?)?;
    let draft = path.draft(id, || true)?;
    write_recipe(id, &draft.source()?)
}
