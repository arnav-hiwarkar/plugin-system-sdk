use craft_plugin_review::glow::{MAX_PACKAGE_BYTES, Package, SCHEMA_ID};
use craft_plugin_review::{Review, SDK_PIN as SDK, recipe::Recipe, reference::Reference};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

mod oracle;
mod project;
mod recipe;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "Usage: craft-ext new <beacon|portrait|dialogue|grade|mend> --id <owned-id> [--controls] | fork <package> --id <new-id> | pack <recipe.json> [--revision] | cube <grade.json> | guide | new glow --id <owned-id> | build | test --expect glow-a | pack | reference <beacon|dialogue|portrait|grade> | inspect <artifact>";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("BLOCKED — {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| "Expected UTF-8 arguments. Check the path."))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] => line(USAGE),
        ["guide"] => line(include_str!("../../../docs/plugin-author-path.md")),
        ["fork", path, "--id", id] => {
            let bytes = bounded(Path::new(path), MAX_PACKAGE_BYTES)?;
            let copy = Recipe::fork(&bytes, id)?;
            write_recipe(id, &serde_json::to_vec_pretty(&copy)?)
        }
        ["new", name, "--id", id, "--controls"] => {
            let (entry, _) = operation(name)?;
            let template = match entry {
                Reference::Mend => include_str!("../../../examples/recipes/Dust.json"),
                Reference::Grade => include_str!("../../../examples/recipes/Harbor.json"),
                Reference::Beacon => include_str!("../../../examples/recipes/Pendulum.json"),
                Reference::Dialogue => include_str!("../../../examples/recipes/Crosstalk.json"),
                Reference::Portrait => include_str!("../../../examples/recipes/Prism.json"),
            };
            let mut source: serde_json::Value = serde_json::from_str(template)?;
            source["id"] = serde_json::Value::String((*id).to_owned());
            write_recipe(id, &serde_json::to_vec_pretty(&source)?)
        }
        ["new", "glow", "--id", id] => project::new(id),
        ["new", name, "--id", id] => {
            let (entry, _) = operation(name)?;
            let recipe = Recipe::new(id, [1, 0, 0], entry.defaults())?;
            write_recipe(id, &serde_json::to_vec_pretty(&recipe)?)
        }
        ["pack", path] | ["pack", path, "--revision"] => {
            let recipe = Recipe::from_source(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            let bytes = recipe.pack()?;
            let status = Review::default().import(&bytes)?;
            let file = if args.len() == 3 {
                Path::new(path).with_file_name(format!("{}-{}.craftplugin", status.id, &status.digest[..12]))
            } else {
                Path::new(path).with_extension("craftplugin")
            };
            publish(&file, &bytes, false)?;
            line(&format!("{} · {} · digest {} · Off", display(&file)?, status.id, status.digest))
        }
        ["cube", path] => {
            let recipe = Recipe::from_source(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            let craft_plugin_review::Settings::Grade { contrast, saturation, strength } = recipe.settings else {
                return Err("Choose a grade source JSON file.".into());
            };
            let table = craft_plugin_review::recipe::Grade::bake(recipe.field.as_ref(), contrast, saturation, strength)?;
            let file = Path::new(path).with_extension("cube");
            publish(&file, table.cube().as_bytes(), false)?;
            line(display(&file)?)
        }
        ["build"] => project::command(project::Command::Build),
        ["test", "--expect", "glow-a"] => project::command(project::Command::Test),
        ["pack"] => project::command(project::Command::Pack),
        ["reference", name] => reference(name),
        ["inspect", path] => inspect(Path::new(path)),
        _ => Err(USAGE.into()),
    }
}

fn write_recipe(id: &str, source: &[u8]) -> Result<()> {
    let recipe = Recipe::from_source(source)?;
    if recipe.id.as_str() != id {
        return Err("Source ID changed.".into());
    }
    let file = format!("{id}.json");
    publish(Path::new(&file), source, false)?;
    line(&format!("Edit {file}, then run craft-ext pack {file} --revision"))
}

fn line(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}")?;
    Ok(out.flush()?)
}

fn display(path: &Path) -> Result<&str> {
    path.to_str().filter(|p| !p.contains(['\n', '\r'])).ok_or_else(|| "Path cannot be printed on one line. Choose a different directory.".into())
}

fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let info = fs::symlink_metadata(path).map_err(|e| format!("Cannot read {}. Check the path. {e}", path.display()))?;
    if !info.is_file() || info.len() > limit as u64 {
        return Err(format!("Expected a regular file of at most {limit} bytes. Check {}.", path.display()).into());
    }
    let file = File::open(path)?;
    let mut data = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut data)?;
    if data.len() != info.len() as usize {
        return Err("File changed during read. Retry with a stable file.".into());
    }
    Ok(data)
}

fn publish(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if bounded(temp.path(), bytes.len())? != bytes {
        return Err("Copy verification failed. Check the destination.".into());
    }
    if replace {
        temp.persist(path)?;
    } else if let Err(e) = temp.persist_noclobber(path)
        && (e.error.kind() != io::ErrorKind::AlreadyExists || bounded(path, bytes.len())? != bytes)
    {
        return Err("Output unavailable or different. Choose a clean destination.".into());
    }
    sync_dir(dir)
}

fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn operation(name: &str) -> Result<(Reference, &'static str)> {
    Ok(match name {
        "mend" => (Reference::Mend, "Mend.craftplugin"),
        "grade" => (Reference::Grade, "Grade.craftplugin"),
        "beacon" => (Reference::Beacon, "Beacon.craftplugin"),
        "dialogue" => (Reference::Dialogue, "Dialogue.craftplugin"),
        "portrait" => (Reference::Portrait, "Portrait.craftplugin"),
        _ => return Err(USAGE.into()),
    })
}

fn reference(name: &str) -> Result<()> {
    let (entry, file) = operation(name)?;
    let bytes = entry.bytes();
    let mut review = Review::default();
    let status = review.import(&bytes)?;
    publish(Path::new(file), &bytes, false)?;
    line(&format!("{file} · {} · digest {} · Off", status.id, status.digest))
}

fn inspect(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        return Err("Artifact is missing. Check the printed path and inspect the existing file.".into());
    }
    let invalid = "Artifact is invalid. Choose an intact package and inspect it again.";
    let bytes = bounded(path, MAX_PACKAGE_BYTES).map_err(|_| invalid)?;
    let mut review = Review::default();
    let status = review.import(&bytes)?;
    if let Some(entry) = review.operation() {
        let offer = review.offer_with(entry, craft_plugin_review::Capabilities::ALL)?;
        let [major, minor, patch] = status.version;
        let mut controls = String::new();
        for control in &offer.controls {
            use std::fmt::Write;
            write!(controls, "\n  {} = {} ({} to {})", control.label, control.default, control.min, control.max)?;
        }
        return line(&format!(
            "OFF — {} · {}\nID {} · version {major}.{minor}.{patch} · digest {}\nSchema {} · no guest code or extra grants\n{}\n{:?}\nRequires {:?}{controls}",
            entry.host(),
            entry.name(),
            status.id,
            status.digest,
            status.schema,
            offer.permission,
            offer.settings,
            offer.required
        ));
    }
    let p = Package::read(&bytes, SDK).map_err(|_| invalid)?;
    let [major, minor, patch] = p.version();
    line(&format!(
        "UNBOUND — Open this package Off in Plug-ins for review. Use your successful test line.\nID {} · version {major}.{minor}.{patch} · entry glow · digest {} · SDK pin {}\nSchema {SCHEMA_ID} · Strength f32 = 1 [0,1] · threshold 0.8 white · fixed sigma 24 px · cropped Halo\nRecipe finish: {} · Current source only · no extra grants · no guest calls",
        p.id(),
        p.digest(),
        p.sdk_pin(),
        p.finishes().join(", ")
    ))
}
