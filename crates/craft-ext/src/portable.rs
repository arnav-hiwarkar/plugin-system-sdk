use crate::{Result, write_recipe};
use craft_ext::bounded;
use craft_plugin_review::{Interpolation, Palette, PaletteFormat};
use std::path::Path;

const USAGE: &str = "Usage: craft-ext portable <palette.gpl|palette.pal> --id <owned-id> [--pick 1,3,5,6] [--mode smooth|linear|nearest]";

pub(super) fn run(args: &[&str]) -> Result<()> {
    let [file, rest @ ..] = args else { return Err(USAGE.into()) };
    let path = Path::new(file);
    let format = PaletteFormat::from_extension(path.extension().and_then(|s| s.to_str()).unwrap_or_default())?;
    let ["--id", id, options @ ..] = rest else { return Err(USAGE.into()) };
    let (picks, mode) = options_for(options)?;
    let palette = Palette::read(format, &bounded(path, Palette::MAX_BYTES)?)?;
    if picks.is_empty() && palette.count() > 4 {
        return Err(format!(
            "Found {} colors. Choose two to four in shadow-to-highlight order, for example --pick 1,2,{}.",
            palette.count(),
            palette.count()
        )
        .into());
    }
    let draft = palette.draft(id, &picks, mode)?;
    write_recipe(id, &draft.source()?)
}

fn options_for(mut args: &[&str]) -> Result<(Vec<usize>, Interpolation)> {
    let mut picks = Vec::new();
    let mut mode = None;
    while let [flag, value, rest @ ..] = args {
        match *flag {
            "--pick" if picks.is_empty() => {
                for token in value.split(',') {
                    if picks.len() == 4 || !token.bytes().all(|c| c.is_ascii_digit()) {
                        return Err(USAGE.into());
                    }
                    let index = token.parse::<usize>().ok().filter(|n| *n > 0).ok_or(USAGE)?;
                    picks.push(index);
                }
                if picks.len() < 2 {
                    return Err(USAGE.into());
                }
            }
            "--mode" if mode.is_none() => {
                mode = Some(match *value {
                    "linear" => Interpolation::Linear,
                    "smooth" => Interpolation::Smooth,
                    "nearest" => Interpolation::Nearest,
                    _ => return Err(USAGE.into()),
                });
            }
            _ => return Err(USAGE.into()),
        }
        args = rest;
    }
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    Ok((picks, mode.unwrap_or(Interpolation::Smooth)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_executable_names_even_without_a_file_or_id() {
        for file in ["missing.WASM", "missing.JsX", "missing.jsxbin"] {
            assert!(run(&[file]).unwrap_err().to_string().contains("cannot be loaded"));
        }
    }

    #[test]
    fn order_is_preserved_and_ambiguous_options_fail() {
        assert_eq!(options_for(&["--mode", "nearest", "--pick", "4,1,4"]).unwrap(), (vec![4, 1, 4], Interpolation::Nearest));
        for args in [&["--pick", "0,2"][..], &["--pick", "1,2,3,4,5"], &["--pick", "1,"], &["--mode", "linear", "--mode", "smooth"], &["--pick"]] {
            assert!(options_for(args).is_err());
        }
    }
}
