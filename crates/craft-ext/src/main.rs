use craft_ext::{bounded, publish, sync_dir};
use craft_plugin_review::glow::{MAX_PACKAGE_BYTES, Package, SCHEMA_ID};
use craft_plugin_review::{
    Combine, Cubic, Draft, Gradient, GradientInput, MAX_CUBE_BYTES, Review, SDK_PIN as SDK, SampledCurve, Template, Transition, recipe::Recipe,
    reference::Reference,
};
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

mod audio;
mod audit;
mod compare;
mod compatibility;
mod cpp;
mod fragment;
mod library;
mod live;
mod local_copy;
mod mesh;
mod oracle;
mod portable;
mod project;
mod recipe;
mod spatial;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "Usage: craft-ext library <folder> [--json] | audit <folder> [--for <editor>] [--json] | regions <recipe.json|package.craftplugin> <width> <height> <x> <y> <w> <h> <scale> | profile <recipe.json|package.craftplugin> <width> <height> --allow-synthetic | live <formula.live> --id <owned-id> | audio <chain.json> --input <take.wav> --output <new.wav> | mesh <file.obj> --id <owned-id> [--edges | --surface N] [--drop] | spatial <path.json> --id <owned-id> | portable <palette.gpl|palette.pal> --id <owned-id> [--pick 1,3,5,6] [--mode smooth|linear|nearest] | create <template> --id <owned-id> --for <editor> | verify <recipe.json> <package.craftplugin> --for <editor> | bake <source.rgb> <--allow-generated-grid|--allow-generated-curve operation|--allow-generated-kernel|--allow-generated-kernel-stack 2..4> --id <owned-id> | learn <swatches.json> <portrait|grade> --id <owned-id> | cpp <template> --id <owned-id> | templates [--showcase] [--for <editor>] [--find <words>] | from <template> --id <owned-id> | new <drift|beacon|portrait|dialogue|grade|mend|formation|pulse|motion|timing> --id <owned-id> [--controls|--curve|--gradient] | fork <package> --id <new-id> | pack <recipe.json> [--revision] [--for <effectcraft|filmcraft|photocraft>] | transition <base.json> --from <name> --to <name> <--slider|--linear|--smooth> --id <new-id> | variations <base.json> --add <name> [defaults.json] | variations <base.json> <--use|--remove|--update> <name> | brushes <pack.json|recipe.json|package.craftplugin> [--pressure <0..1>] | brushes <recipe.json> <--attach|--append> <pack.json|package.craftplugin> | gradient <recipe.json|package.craftplugin> | gradient <base.json> --apply <gradient.json> <auto|across|down|radius|detail> --id <new-id> | fragments | fragment <source.json> --output <block> --inputs <a,b> --name <name> | insert <source.json> --after <block> --fragment <file|@example> --id <new-id> <input=block>... | iterate <source.json> --after <block> --fragment <file|@example> --feed <input> --passes <1..8> --id <new-id> <input=block>... | stack <base.json> --then <other.json|package.craftplugin> --id <new-id> | panel <optics.json> --id <new-id> | focus <portrait.json> --id <new-id> | duck <dialogue.json> --id <new-id> | orbit <formation.json> --id <new-id> | compact <source.json> --id <new-id> | extract <source.json> --output <block> --id <new-id> | combine <base.json> <--then|--blend|--replace|--appearance> <source.json|package.craftplugin> --id <new-id> | from-samples <curve.json|look.cube> <operation> --id <owned-id> | from-cube <look.cube> --id <owned-id> | lut <grade.json> <--attach look.cube|--detach> | cube <grade.json> | guide | new glow --id <owned-id> | build | test --expect glow-a | pack | reference <drift|beacon|dialogue|portrait|grade|mend|formation|pulse|motion|timing> | fit <portrait.json|package.craftplugin> <width> <height> | inspect <artifact>";

fn main() -> ExitCode {
    if let Some(ok) = craft_ext::bake::worker_entry() {
        return if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is::<local_copy::ReportFailed>() => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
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
        ["--help" | "-h"] => {
            line(USAGE)?;
            line(craft_ext::card::USAGE)?;
            line(craft_ext::tool::USAGE)?;
            line(craft_ext::tool::compose::USAGE)?;
            line(craft_ext::suite::USAGE)?;
            line(compatibility::CAPABILITIES_USAGE)?;
            line(compatibility::USAGE)?;
            line(compare::USAGE)?;
            line(local_copy::USAGE)?;
            line("Append --for <editor> [--revision] to live, mesh, portable or spatial to verify and save both editable source and the Off package.")
        }
        ["library", args @ ..] => library::run(args),
        ["audit", args @ ..] => audit::run(args),
        ["capabilities", args @ ..] => compatibility::capabilities(args),
        ["compatibility", args @ ..] => compatibility::run(args),
        ["compare", args @ ..] => compare::run(args),
        ["local-copy", args @ ..] => local_copy::run(args),
        ["portable", rest @ ..] => import_recipe(rest, portable::draft),
        ["audio", args @ ..] => audio::run(args),
        ["live", args @ ..] => import_recipe(args, live::draft),
        ["mesh", args @ ..] => import_recipe(args, mesh::draft),
        ["spatial", rest @ ..] => import_recipe(rest, spatial::draft),
        ["bake", rest @ ..] => craft_ext::bake::command(rest, operation, bake),
        ["cpp", template, "--id", id] => cpp::export(template, id),
        ["learn", file, op, "--id", id] => {
            use craft_plugin_review::Swatches;
            let input = bounded(Path::new(file), Swatches::MAX_BYTES)?;
            let model = Swatches::read(&input)?.fit(|| true)?;
            let draft = model.draft(id, operation(op)?)?;
            write_recipe(id, &draft.source()?)
        }
        ["suite", args @ ..] => line(&craft_ext::suite::command(args)?),
        ["compose", args @ ..] => line(&craft_ext::tool::compose::command(args)?),
        ["tool", args @ ..] => line(&craft_ext::tool::command(args)?),
        ["card", args @ ..] => line(&craft_ext::card::command(args)?),
        ["guide"] => line(include_str!("../../../docs/plugin-author-path.md")),
        ["regions", path, width, height, x, y, w, h, scale] => {
            let data = bounded(Path::new(path), MAX_PACKAGE_BYTES)?;
            let bytes = if data.starts_with(b"PK") { data } else { Draft::read(&data)?.recipe()?.pack()? };
            let report = craft_ext::profile::regions(
                &bytes,
                [width.parse()?, height.parse()?],
                [x.parse()?, y.parse()?],
                [w.parse()?, h.parse()?],
                scale.parse()?,
            )?;
            line(&serde_json::to_string_pretty(&report)?)
        }
        ["profile", path, width, height, "--allow-synthetic"] => {
            let data = bounded(Path::new(path), MAX_PACKAGE_BYTES)?;
            let bytes = if data.starts_with(b"PK") { data } else { Draft::read(&data)?.recipe()?.pack()? };
            let report = craft_ext::profile::synthetic(&bytes, [width.parse()?, height.parse()?], || false)?;
            line(&serde_json::to_string_pretty(&report)?)
        }
        ["fit", path, width, height] => {
            let data = bounded(Path::new(path), MAX_PACKAGE_BYTES)?;
            let budget = if data.starts_with(b"PK") {
                let mut review = Review::default();
                review.import(&data)?;
                review.offer_for(craft_plugin_review::Adapter::CURRENT_PHOTO)?.portrait_budget().ok_or("Choose a Portrait package.")?
            } else {
                Draft::read(&data)?.recipe()?.portrait_budget()?
            };
            let fit = budget.estimate([width.parse()?, height.parse()?])?;
            if !fit.fits() {
                return Err(fit.to_string().into());
            }
            line(&fit.to_string())
        }
        ["fragments"] => fragment::list(),
        ["fragment", path, "--output", output, "--inputs", inputs, "--name", name] => fragment::save(path, output, inputs, name),
        ["insert", path, "--after", after, "--fragment", file, "--id", id, connections @ ..] => {
            fragment::insert(path, after, file, id, connections, None)
        }
        ["iterate", path, "--after", after, "--fragment", file, "--feed", input, "--passes", count, "--id", id, connections @ ..] => {
            let passes = count.parse::<usize>().map_err(|_| "Use a whole number of passes.")?;
            fragment::insert(path, after, file, id, connections, Some((input, passes)))
        }
        ["templates", args @ ..] => templates(args),
        ["create", name, "--id", id, "--for", editor] => {
            let (source, recipe) = Template::named(name)?.create(id)?.prepare()?;
            line(&craft_ext::pair::save(Path::new("."), &source, &recipe.pack()?, editor, false)?)
        }
        ["verify", json, file, "--for", editor] => {
            let pair = craft_ext::pair::verify(Path::new(json), Path::new(file), editor)?;
            line(&format!("Matching source · {} · SHA-256 {} · Off", pair.status.id, pair.status.digest))?;
            describe_destinations(&[pair.destination])
        }
        ["from", name, "--id", id] => {
            let source = Template::named(name)?.create(id)?;
            write_recipe(id, &source.source()?)
        }
        ["fork", path, "--id", id] => {
            let bytes = bounded(Path::new(path), MAX_PACKAGE_BYTES)?;
            let copy = Recipe::fork(&bytes, id)?;
            write_recipe(id, &Draft::from(copy).source()?)
        }
        ["new", name, "--id", id, "--gradient"] => {
            let entry = operation(name)?;
            let base = if matches!(entry, Reference::Formation | Reference::Beacon) {
                Draft::starter(entry, id)?
            } else {
                Recipe::new(id, [1, 0, 0], entry.defaults())?.into()
            };
            let next = Gradient::starter()?.apply(&base, GradientInput::Automatic)?;
            write_recipe(id, &next.source()?)
        }
        ["gradient", path] => {
            let path = Path::new(path);
            let (gradient, _) = Gradient::extract(&bounded(path, MAX_PACKAGE_BYTES)?)?;
            let file = path.with_extension("gradient.json");
            publish(&file, &gradient.source()?, false)?;
            line(display(&file)?)
        }
        ["gradient", path, "--apply", palette, coordinate, "--id", id] => {
            let input = match *coordinate {
                "auto" => GradientInput::Automatic,
                "across" => GradientInput::Across,
                "down" => GradientInput::Down,
                "radius" => GradientInput::Radius,
                "detail" => GradientInput::Detail,
                _ => return Err(USAGE.into()),
            };
            let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the gradient program.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let gradient = Gradient::read(&bounded(Path::new(palette), Gradient::MAX_BYTES)?)?;
            write_recipe(id, &gradient.apply(&draft, input)?.source()?)
        }
        ["new", name, "--id", id, "--curve"] => {
            let entry = operation(name)?;
            let base = Recipe::new(id, [1, 0, 0], entry.defaults())?;
            let curve = Cubic::starter(entry).ok_or("Choose beacon, formation, drift, grade, portrait or mend for a cubic.")?;
            let draft = curve.apply(&base.into())?;
            write_recipe(id, &draft.source()?)
        }
        ["new", name, "--id", id, "--controls"] => {
            let entry = operation(name)?;
            let source = Draft::starter(entry, id)?;
            write_recipe(id, &source.source()?)
        }
        ["new", "glow", "--id", id] => project::new(id),
        ["new", name, "--id", id] => {
            let entry = operation(name)?;
            let recipe = Recipe::new(id, [1, 0, 0], entry.defaults())?;
            write_recipe(id, &serde_json::to_vec_pretty(&recipe)?)
        }
        ["pack", path] | ["pack", path, "--revision"] | ["pack", path, "--for", _] | ["pack", path, "--revision", "--for", _] => {
            let recipe = Recipe::from_source(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            let bytes = recipe.pack()?;
            let mut review = Review::default();
            let status = review.import(&bytes)?;
            let offer = review.offer_with(recipe.settings.operation(), craft_plugin_review::Capabilities::ALL)?;
            let destinations = offer.destinations();
            let revision = args.get(2) == Some(&"--revision");
            if let ["pack", _, "--for", target] | ["pack", _, "--revision", "--for", target] = args.as_slice() {
                craft_ext::pair::destination(&destinations, target)?;
            }
            let file = if revision {
                Path::new(path).with_file_name(format!("{}-{}.craftplugin", status.id, &status.digest[..12]))
            } else {
                Path::new(path).with_extension("craftplugin")
            };
            publish(&file, &bytes, false)?;
            line(&format!("{} · {} · digest {} · Off", display(&file)?, status.id, status.digest))?;
            describe_destinations(&destinations)
        }
        ["transition", path, "--from", from, "--to", to, mode, "--id", id] => {
            let mode = match *mode {
                "--slider" => Transition::Slider,
                "--linear" => Transition::Linear,
                "--smooth" => Transition::Smooth,
                _ => return Err(USAGE.into()),
            };
            let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the transition.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let next = draft.transition(from, to, mode)?;
            write_recipe(id, &next.source()?)?;
            line("Saved one editable program. The original choices remain in the input file.")
        }
        ["variations", path, action, name] | ["variations", path, action @ "--add", name, _] => {
            let path = Path::new(path);
            let base = Draft::read(&bounded(path, MAX_PACKAGE_BYTES)?)?;
            let next = match *action {
                "--add" => {
                    if let Some(source) = args.get(4) {
                        let source = Draft::read(&bounded(Path::new(source), MAX_PACKAGE_BYTES)?)?;
                        base.with_variation(name, &source)?
                    } else {
                        base.with_variation(name, &base)?
                    }
                }
                "--use" => base.use_variation(name)?,
                "--remove" => base.without_variation(name)?,
                "--update" => base.update_variation(name)?,
                _ => return Err(USAGE.into()),
            };
            let file = path.with_extension("variations.json");
            publish(&file, &next.source()?, false)?;
            line(display(&file)?)
        }
        ["brushes", path, action @ ("--attach" | "--append"), pack] => {
            let path = Path::new(path);
            let mut draft = Draft::read(&bounded(path, MAX_PACKAGE_BYTES)?)?;
            draft.api = craft_plugin_review::recipe::API;
            let incoming = Recipe::brush_source(&bounded(Path::new(pack), MAX_PACKAGE_BYTES)?)?;
            draft.brushes = Some(if *action == "--append" {
                let existing = draft.brushes.as_ref().ok_or("Use --attach for the first brush pack.")?;
                existing.combined(&incoming).map_err(|e| format!("Cannot append these brushes. {e:?}"))?
            } else {
                incoming
            });
            let file = path.with_extension("with-brushes.json");
            publish(&file, &draft.source()?, false)?;
            line(display(&file)?)
        }
        ["brushes", path] | ["brushes", path, "--pressure", _] => {
            let path = Path::new(path);
            let bytes = bounded(path, MAX_PACKAGE_BYTES)?;
            let mut pack = Recipe::brush_source(&bytes)?;
            let file = if let Some(value) = args.get(3) {
                pack = pack.fixed_pressure(value.parse()?).map_err(|e| format!("Cannot bake this pressure. {e:?}"))?;
                path.with_extension("fixed.brushes.json")
            } else {
                path.with_extension("brushes.json")
            };
            let data = pack.source().map_err(|e| format!("Invalid brush pack. {e:?}"))?;
            publish(&file, &data, false)?;
            line(display(&file)?)
        }
        [command @ ("orbit" | "focus" | "duck" | "panel"), path, "--id", id] => {
            let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the edited copy.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let next = match *command {
                "panel" => draft.with_optical_panel()?,
                "focus" => draft.with_focus()?,
                "duck" => draft.with_ducking()?,
                _ => draft.with_orbit()?,
            };
            write_recipe(id, &next.source()?)
        }
        ["compact", path, "--id", id] => {
            let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the compact program.".into());
            }
            let before = draft.blocks()?.len();
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let next = draft.compact()?;
            let after = next.blocks()?.len();
            write_recipe(id, &next.source()?)?;
            line(&format!("{before} blocks → {after} blocks. Check shared constants before editing."))
        }
        ["extract", path, "--output", name, "--id", id] => {
            let mut draft = Draft::read(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the extracted branch.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let next = draft.branch(name)?;
            write_recipe(id, &next.source()?)
        }
        ["stack", base, "--then", donor, "--id", id] => {
            let mut draft = Draft::read(&bounded(Path::new(base), MAX_PACKAGE_BYTES)?)?;
            let other = Draft::donor(&bounded(Path::new(donor), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id || other.id == *id {
                return Err("Choose a new ID different from both optical sources.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let next = draft.append_optics(&other)?;
            write_recipe(id, &next.source()?)?;
            line("Created independent controls for the combined passes. The first grade controls the whole stack.")
        }
        ["combine", base, flag, donor, "--id", id] => {
            let mode = match *flag {
                "--then" => Combine::Then,
                "--blend" => Combine::Blend,
                "--appearance" => Combine::Appearance,
                "--replace" => Combine::Replace,
                _ => return Err(USAGE.into()),
            };
            let mut draft = Draft::read(&bounded(Path::new(base), MAX_PACKAGE_BYTES)?)?;
            if draft.id == *id {
                return Err("Choose a new ID for the combined draft.".into());
            }
            draft.id = id.to_string();
            draft.version = [1, 0, 0];
            let other = bounded(Path::new(donor), MAX_PACKAGE_BYTES)?;
            let next = draft.combine_bytes(&other, mode)?;
            write_recipe(id, &next.source()?)?;
            line("Copied only the program and controls. Native settings, brushes and any embedded look come from the base.")
        }
        ["from-samples", path, op, "--id", id] => {
            let operation = operation(op)?;
            let path = Path::new(path);
            let curve = if path.extension().and_then(|v| v.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cube")) {
                SampledCurve::from_cube(&bounded(path, MAX_CUBE_BYTES)?)?
            } else {
                SampledCurve::read(&bounded(path, SampledCurve::MAX_BYTES)?)?
            };
            let draft = curve.draft(id, operation)?;
            write_recipe(id, &draft.source()?)?;
            line("Created an editable curve. Each triple drives the selected operation. A cube contributes its neutral diagonal only.")
        }
        ["from-cube", path, "--id", id] => {
            let draft = Draft::from_cube(id, &bounded(Path::new(path), MAX_CUBE_BYTES)?)?;
            write_recipe(id, &draft.source()?)?;
            line("Embedded 17³ RGB table with 16-bit channels. Resampling can change the look.")
        }
        ["lut", path, "--attach", _] | ["lut", path, "--detach"] => {
            let path = Path::new(path);
            let mut draft = Draft::read(&bounded(path, MAX_PACKAGE_BYTES)?)?;
            let file = if let Some(input) = args.get(3) {
                draft = draft.with_cube(&bounded(Path::new(input), MAX_CUBE_BYTES)?)?;
                path.with_extension("with-lut.json")
            } else {
                draft.lut.take().ok_or("This recipe has no embedded color table.")?;
                path.with_extension("without-lut.json")
            };
            publish(&file, &draft.source()?, false)?;
            if draft.lut.is_some() {
                line("Embedded 17³ RGB table with 16-bit channels. Resampling can change the look.")?;
            }
            line(display(&file)?)
        }
        ["cube", path] => {
            let recipe = Recipe::from_source(&bounded(Path::new(path), MAX_PACKAGE_BYTES)?)?;
            let table = recipe.grade()?;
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

fn bake(file: &str, id: &str, target: craft_ext::bake::Target) -> Result<()> {
    use std::io::{IsTerminal, Read};
    let input = craft_ext::bake::Source::read(Path::new(file))?;
    eprintln!("{} assignments per sample on {} synthetic inputs. No document access.", input.assignments(), target.count());
    let interactive = io::stdin().is_terminal();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if interactive {
        eprintln!("Press Enter to cancel.");
        std::thread::Builder::new().name("bake-cancel".into()).spawn(move || {
            let _ = io::stdin().lock().read_exact(&mut [0; 1]);
            let _ = tx.send(());
        })?;
    }
    let current = || !interactive || matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    let draft = input.bake(target, id, current)?;
    let source = draft.source()?;
    if !current() {
        return Err("Cancelled before writing the recipe.".into());
    }
    write_recipe(id, &source)
}

fn templates(mut args: &[&str]) -> Result<()> {
    let (mut query, mut editor, mut showcase) = (None, None, false);
    while !args.is_empty() {
        args = match args {
            ["--showcase", rest @ ..] if !showcase => {
                showcase = true;
                rest
            }
            ["--for", name, rest @ ..] if editor.is_none() => {
                editor = Some(*name);
                rest
            }
            ["--find", terms, rest @ ..] if query.is_none() => {
                query = Some(*terms);
                rest
            }
            _ => return Err("Use templates [--showcase] [--for <editor>] [--find <words>] once per filter.".into()),
        };
    }
    let mut found = 0;
    for info in Template::search(query.unwrap_or_default(), editor).filter(|info| !showcase || info.template.featured_for(editor)) {
        let t = info.template;
        let hosts = info.destinations.iter().filter(|d| d.compatible.is_ok()).map(|d| d.editor).collect::<Vec<_>>().join(", ");
        let section = t.showcase.filter(|_| showcase).map(|name| format!(" · {name} showcase")).unwrap_or_default();
        line(&format!("{} · {}{section} · {hosts} · {}", t.name, t.operation.name(), t.description))?;
        found += 1;
    }
    if let Some(error) = Template::index().iter().find_map(|item| item.as_ref().err()) {
        return Err(format!("Some templates are unavailable. {error}").into());
    }
    if found == 0 {
        return Err("No matching templates. Try fewer words or use EffectCraft, FilmCraft or PhotoCraft.".into());
    }
    Ok(())
}

// All portable inputs share one destination gate and conflict policy.
fn import_recipe(args: &[&str], load: fn(&[&str]) -> Result<Draft>) -> Result<()> {
    let (args, target) = match args {
        [rest @ .., "--for", editor, "--revision"] => (rest, Some((*editor, true))),
        [rest @ .., "--for", editor] => (rest, Some((*editor, false))),
        rest => (rest, None),
    };
    let draft = load(args)?;
    if let Some((editor, revision)) = target {
        let (source, recipe) = draft.prepare()?;
        return line(&craft_ext::pair::save(Path::new("."), &source, &recipe.pack()?, editor, revision)?);
    }
    write_recipe(&draft.id, &draft.source()?)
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

fn operation(name: &str) -> Result<Reference> {
    Reference::ALL.iter().find(|op| op.name().eq_ignore_ascii_case(name)).copied().ok_or_else(|| USAGE.into())
}

fn reference(name: &str) -> Result<()> {
    let entry = operation(name)?;
    let file = format!("{}.craftplugin", entry.name());
    let bytes = entry.bytes();
    let mut review = Review::default();
    let status = review.import(&bytes)?;
    publish(Path::new(&file), &bytes, false)?;
    line(&format!("{file} · {} · digest {} · Off", status.id, status.digest))
}

fn describe_destinations(destinations: &[craft_plugin_review::Destination]) -> Result<()> {
    for d in destinations {
        match &d.compatible {
            Ok(()) => line(&format!("{} · {} · {}", d.editor, d.menu, d.selection))?,
            Err(e) => line(&format!("{} · Unsupported package. {e}", d.editor))?,
        }
    }
    Ok(())
}

fn inspect(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        return Err("Artifact is missing. Check the printed path and inspect the existing file.".into());
    }
    let invalid = "Artifact is invalid. Choose an intact package and inspect it again.";
    let bytes = bounded(path, MAX_PACKAGE_BYTES).map_err(|_| invalid)?;
    let mut review = Review::default();
    let status = review.import(&bytes)?;
    if matches!(status.schema, craft_plugin_review::card::SCHEMA_ID | craft_plugin_review::tool::SCHEMA_ID) {
        return library::describe(&review.descriptor()?);
    }
    if let Some(entry) = review.operation() {
        let offer = review.offer_with(entry, craft_plugin_review::Capabilities::ALL)?;
        let [major, minor, patch] = status.version;
        let mut controls = String::new();
        if let Some(summary) = offer.field_summary() {
            controls.push('\n');
            controls.push_str(summary);
        }
        for choice in &offer.variations {
            use std::fmt::Write;
            write!(controls, "\n  Variation · {}", choice.name)?;
        }
        for control in &offer.controls {
            use craft_plugin_review::ControlKind;
            use std::fmt::Write;
            write!(controls, "\n  {} = {}", control.label, control.default)?;
            match &control.kind {
                ControlKind::Choice(names) => {
                    for (index, name) in names.iter().enumerate() {
                        write!(controls, " · {index} {name}")?;
                    }
                }
                ControlKind::Toggle => controls.push_str(" (0 off, 1 on)"),
                ControlKind::Integer => write!(controls, " (whole numbers {} to {})", control.min, control.max)?,
                ControlKind::Continuous => write!(controls, " ({} to {})", control.min, control.max)?,
            }
        }
        for color in &offer.colors {
            use std::fmt::Write;
            let [r, g, b] = color.default;
            write!(controls, "\n  {} = RGB({r}, {g}, {b})", color.label)?;
        }
        line(&format!(
            "OFF — {} · {}\nID {} · version {major}.{minor}.{patch} · digest {}\nSchema {} · no guest code or extra grants\n{}\n{:?}\nRequires {:?}{controls}",
            entry.host(),
            entry.name(),
            status.id,
            status.digest,
            status.schema,
            offer.permission,
            offer.settings,
            offer.required
        ))?;
        return describe_destinations(&offer.destinations());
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
