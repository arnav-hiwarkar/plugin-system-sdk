use crate::{bounded, publish};
use craft_plugin_review::{
    Review,
    card::{Card, CardOffer},
    glow::MAX_PACKAGE_BYTES,
};
use std::{fs, io, path::Path};

pub const USAGE: &str = "craft-ext card new --id <owned-id> | card pack <card.json> [--output <new.craftplugin>] | card verify <card.json> <package.craftplugin> | card inspect <package.craftplugin>";

fn read(path: &Path) -> Result<Vec<u8>, String> {
    bounded(path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())
}

fn source(card: &Card) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(card).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if Card::read(&bytes)? != *card {
        return Err("The editable card did not round-trip.".into());
    }
    Ok(bytes)
}

fn inspect(package: &[u8]) -> Result<CardOffer, String> {
    let mut review = Review::default();
    review.import(package)?;
    review.card_offer()
}

fn check(card: &Card, package: &[u8]) -> Result<CardOffer, String> {
    let offer = inspect(package)?;
    if offer.card != *card || card.pack()? != package {
        return Err("This JSON builds a different card. Repack it or choose its matching package.".into());
    }
    Ok(offer)
}

pub fn verify(json: &Path, package: &Path) -> Result<CardOffer, String> {
    check(&Card::read(&read(json)?)?, &read(package)?)
}

fn summary(offer: &CardOffer) -> String {
    let card = &offer.card;
    let [major, minor, patch] = card.version;
    let text = &card.headline;
    let badge = &card.badge;
    format!(
        "{:?} · {} {major}.{minor}.{patch} · {} · Off\nHeadline [{}] {:?} · up to {} UTF-8 bytes · default {:?}\nBadge [{}] {:?} · visibility · default {}\nMap both properties in the editor and review the change before applying.\nSHA-256  {}",
        card.title,
        card.id,
        card.schema,
        text.id,
        text.label,
        text.max_bytes,
        text.default,
        badge.id,
        badge.label,
        badge.default,
        offer.status.digest
    )
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    publish(path, bytes, false).map_err(|e| format!("{}: {e}", path.display()))?;
    if read(path)? != bytes {
        return Err(format!("{} changed during export. Check the destination.", path.display()));
    }
    Ok(())
}

fn available(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
        Ok(m) if m.is_file() && read(path)? == bytes => Ok(()),
        Ok(_) => Err(format!("{} already exists. Choose another folder or ID.", path.display())),
    }
}

fn finish(json: &Path, binary: &Path, card: &Card, package: &[u8]) -> Result<String, String> {
    write(binary, package)?;
    let offer = verify(json, binary)?;
    if offer.card != *card {
        return Err("The exported card changed. Check the destination.".into());
    }
    Ok(summary(&offer))
}

/// Export a validated editable card and its matching package without replacing either file.
pub fn save(folder: &Path, card: &Card) -> Result<String, String> {
    let bytes = source(card)?;
    let package = card.pack()?;
    check(card, &package)?;
    let json = folder.join(format!("{}.json", card.id));
    let binary = folder.join(format!("{}.craftplugin", card.id));
    available(&json, &bytes)?;
    available(&binary, &package)?;
    write(&json, &bytes)?;
    let report = finish(&json, &binary, card, &package)?;
    Ok(format!("Saved {} and {}\n{report}", json.display(), binary.display()))
}

fn pack(json: &Path, output: Option<&Path>) -> Result<String, String> {
    let card = Card::read(&read(json)?)?;
    let package = card.pack()?;
    check(&card, &package)?;
    let name = format!("{}.craftplugin", card.id);
    let binary = output.unwrap_or_else(|| Path::new(&name));
    let report = finish(json, binary, &card, &package)?;
    Ok(format!("Saved {}\n{report}", binary.display()))
}

pub fn command(args: &[&str]) -> Result<String, String> {
    match args {
        ["--help" | "-h"] => Ok(USAGE.into()),
        ["new", "--id", id] => {
            let card = Card { id: (*id).into(), ..Card::guest() };
            let bytes = source(&card)?;
            let file = format!("{id}.json");
            write(Path::new(&file), &bytes)?;
            Ok(format!("Edit {file}, then run craft-ext card pack {file}"))
        }
        ["pack", json] => pack(Path::new(json), None),
        ["pack", json, "--output", output] => pack(Path::new(json), Some(Path::new(output))),
        ["verify", json, package] => Ok(format!("Verified\n{}", summary(&verify(Path::new(json), Path::new(package))?))),
        ["inspect", package] => Ok(summary(&inspect(&read(Path::new(package))?)?)),
        _ => Err(USAGE.into()),
    }
}
