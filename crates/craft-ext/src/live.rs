use super::{Draft, Path, Result, bounded};

pub(crate) fn draft(args: &[&str]) -> Result<super::Draft> {
    let [file, "--id", id] = args else { return Err("Usage: craft-ext live <formula.live> --id <owned-id>".into()) };
    let draft = Draft::from_live(id, &bounded(Path::new(file), Draft::MAX_LIVE_BYTES)?)?;
    Ok(draft)
}
