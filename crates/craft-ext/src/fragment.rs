use super::{Draft, MAX_PACKAGE_BYTES, Path, Result, bounded, display, line, publish, write_recipe};
use craft_plugin_review::Fragment;

pub(super) fn list() -> Result<()> {
    for (name, bytes) in Fragment::EXAMPLES {
        let item = Fragment::read(bytes)?;
        line(&format!("@{name} · {} · {} blocks", item.inputs().join(", "), item.cost()))?;
    }
    Ok(())
}

pub(super) fn save(path: &str, output: &str, inputs: &str, name: &str) -> Result<()> {
    let path = Path::new(path);
    let draft = Draft::read(&bounded(path, MAX_PACKAGE_BYTES)?)?;
    let ports: Vec<_> = inputs.split(',').take(Fragment::MAX_INPUTS + 1).collect();
    let fragment = Fragment::extract(&draft, name, output, &ports)?;
    let file = path.with_extension(format!("{output}.fragment.json"));
    let label = display(&file)?;
    publish(&file, &fragment.source()?, false)?;
    line(label)
}

pub(super) fn insert(path: &str, after: &str, file: &str, id: &str, bindings: &[&str], iteration: Option<(&str, usize)>) -> Result<()> {
    let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
    if draft.id == id {
        return Err("Choose a new ID for the connected program.".into());
    }
    let fragment = if let Some(name) = file.strip_prefix('@') {
        Fragment::example(name)?
    } else {
        Fragment::read(&bounded(Path::new(file), Fragment::MAX_BYTES)?)?
    };
    if bindings.len() != fragment.inputs().len() {
        return Err(format!("Connect each input as input=block. Expected {}.", fragment.inputs().join(", ")).into());
    }
    let connections =
        bindings.iter().map(|arg| arg.split_once('=').ok_or("Use input=block for each connection.")).collect::<std::result::Result<Vec<_>, _>>()?;
    draft.id = id.to_string();
    draft.version = [1, 0, 0];
    let next = match iteration {
        Some((input, count)) => fragment.iterate(&draft, after, &connections, input, count)?,
        None => fragment.insert(&draft, after, &connections)?,
    };
    write_recipe(id, &next.source()?)
}
