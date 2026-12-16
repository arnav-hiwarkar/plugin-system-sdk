use super::{Path, Result, bounded, write_recipe};
use craft_plugin_review::{MeshPlacement, ObjMesh, recipe::Simulation};

const USAGE: &str = "Usage: craft-ext mesh <geometry.obj> --id <owned-id> [--vertices|--edges|--surface <1..31>] [--drop]";

pub(crate) fn run(args: &[&str]) -> Result<()> {
    let [file, "--id", id, options @ ..] = args else {
        return Err(USAGE.into());
    };
    let (mode, simulation) = match options {
        [mode @ .., "--drop"] => (mode, Some(Simulation::default())),
        _ => (options, None),
    };
    let placement = match mode {
        [] | ["--vertices"] => MeshPlacement::Vertices,
        ["--edges"] => MeshPlacement::Edges,
        ["--surface", n] => MeshPlacement::Surface(n.parse().map_err(|_| USAGE)?),
        _ => return Err(USAGE.into()),
    };
    let mesh = ObjMesh::read(&bounded(Path::new(file), ObjMesh::MAX_BYTES)?)?;
    let draft = mesh.draft(id, placement, simulation, || true)?;
    write_recipe(id, &draft.source()?)
}
