//! Checked, editable exports shared by Studio and the CLI. No install or grant.
use crate::{Result, bounded, publish};
use craft_plugin_review::{Capabilities, Destination, Review, Status, glow::MAX_PACKAGE_BYTES, recipe::Recipe};
use std::{fs, io, path::Path};

pub struct CheckedPair {
    pub status: Status,
    pub destination: Destination,
}

pub fn destination<'a>(choices: &'a [Destination], editor: &str) -> Result<&'a Destination> {
    let target = choices.iter().find(|d| d.editor.eq_ignore_ascii_case(editor)).ok_or_else(|| {
        let editors = choices.iter().map(|d| d.editor).collect::<Vec<_>>().join(" or ");
        format!("Unsupported editor. Choose {editors}.")
    })?;
    if let Err(e) = &target.compatible {
        return Err(format!("{} cannot import this package. {e}", target.editor).into());
    }
    Ok(target)
}

/// Rebuild from the actual editable bytes. A package hash on its own says
/// nothing about the accompanying JSON or the current editor's capabilities.
pub fn review(source: &[u8], package: &[u8]) -> Result<(Review, craft_plugin_review::Offer, [u16; 2])> {
    let recipe = Recipe::from_source(source)?;
    if recipe.pack()? != package {
        return Err("This source builds a different package. Repack the edited JSON or choose its matching revision.".into());
    }
    let mut review = Review::default();
    review.import(package)?;
    let offer = review.offer_with(recipe.settings.operation(), Capabilities::ALL)?;
    Ok((review, offer, recipe.api))
}

pub fn check(source: &[u8], package: &[u8], editor: &str) -> Result<CheckedPair> {
    let (review, offer, _) = self::review(source, package)?;
    let destination = destination(&offer.destinations(), editor)?.clone();
    review.offer_for(destination.adapter)?;
    Ok(CheckedPair { status: offer.status, destination })
}

pub fn verify(source: &Path, package: &Path, editor: &str) -> Result<CheckedPair> {
    check(&bounded(source, MAX_PACKAGE_BYTES)?, &bounded(package, MAX_PACKAGE_BYTES)?, editor)
}

fn available(path: &Path, bytes: &[u8]) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(meta) if meta.is_file() && bounded(path, bytes.len()).is_ok_and(|data| data == bytes) => Ok(()),
        Ok(_) => Err(format!("{} already exists and differs. Choose another folder or ID.", path.display()).into()),
    }
}

/// Refuse conflicts at either path before writing. Individual files are
/// no-clobber. If interrupted between files, the editable source survives
/// and the same operation can safely finish the pair.
pub fn save(folder: &Path, source: &[u8], package: &[u8], editor: &str, revision: bool) -> Result<String> {
    let pair = check(source, package, editor)?;
    let name = if revision { format!("{}-{}", pair.status.id, &pair.status.digest[..12]) } else { pair.status.id };
    let paths = publish_pair(folder, &name, source, package)?;
    let d = pair.destination;
    Ok(format!("{paths}\n{} · {} · Off\n{}\nSHA-256  {}", d.editor, d.menu, d.selection, pair.status.digest))
}

/// The caller must validate the ID and verify the package against its source first.
pub(crate) fn publish_pair(folder: &Path, name: &str, source: &[u8], package: &[u8]) -> Result<String> {
    let json = folder.join(format!("{name}.json"));
    let binary = folder.join(format!("{name}.craftplugin"));
    available(&json, source)?;
    available(&binary, package)?;
    publish(&json, source, false)?;
    publish(&binary, package, false)?;
    if bounded(&json, source.len())? != source || bounded(&binary, package.len())? != package {
        return Err("A saved file changed. Check the destination before importing.".into());
    }
    Ok(format!("Saved {} and {}", json.display(), binary.display()))
}

pub(crate) fn read(path: &Path) -> std::result::Result<Vec<u8>, String> {
    bounded(path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> std::result::Result<(), String> {
    publish(path, bytes, false).map_err(|e| format!("{}: {e}", path.display()))?;
    if read(path)? != bytes {
        return Err(format!("{} changed during export. Check the destination.", path.display()));
    }
    Ok(())
}
