//! Author-only RGB worker. Packages get a sampled table and never the source or module.
#![forbid(unsafe_code)]
#[path = "../../../../crates/craft-ext/src/bake/limits.rs"]
mod limits;
#[path = "../../../../crates/craft-ext/src/bake/process.rs"]
mod process;
#[path = "../../../../crates/craft-ext/src/bake/program.rs"]
mod program;
mod wasm;
#[path = "../../../../crates/craft-ext/src/bake/wire.rs"]
mod wire;
use wire::{Domain, bake, source};

use craft_tile_preview::Kernel;
use program::{Program, SOURCE_LIMIT};
use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    sync::mpsc,
    thread,
    time::Instant,
};
type Result<T> = std::result::Result<T, &'static str>;
fn worker(domain: Domain) -> Result<()> {
    wire::worker(
        domain,
        |program| Kernel::compile(&program.encode()?).map_err(|_| "Could not prepare the RGB function."),
        |kernel, w, h, plane, until| kernel.preview(w, h, || Instant::now() < until, || plane).map_err(|_| "RGB plane refused."),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if matches!(args.as_slice(),[arg] if arg=="--rgb-worker") {
        return worker(Domain::Grid);
    }
    if matches!(args.as_slice(),[arg] if arg=="--curve-worker") {
        return worker(Domain::Curve);
    }
    let [permission, path] = args.as_slice() else {
        return Err("Use --allow-generated-grid or --allow-generated-curve and one source.rgb");
    };
    let domain = match permission.to_str() {
        Some("--allow-generated-grid") => Domain::Grid,
        Some("--allow-generated-curve") => Domain::Curve,
        _ => return Err("Choose the 17³ color grid or the 17-point curve explicitly."),
    };
    let meta = fs::symlink_metadata(path).map_err(|_| "Cannot inspect source.")?;
    if !meta.is_file() || meta.len() > SOURCE_LIMIT as u64 {
        return Err("Select one regular RGB source up to 8192 bytes.");
    }
    let bytes = source(fs::File::open(path).map_err(|_| "Cannot open source.")?)?;
    eprintln!("{} assignments per color on {} synthetic colors. No document access.", Program::parse(&bytes)?.assignments(), domain.count());
    let interactive = io::stdin().is_terminal();
    let (tx, rx) = mpsc::channel();
    if interactive {
        eprintln!("Press Enter to cancel.");
        thread::Builder::new()
            .name("rgb-cancel".into())
            .spawn(move || {
                let _ = io::stdin().lock().read_exact(&mut [0; 1]);
                let _ = tx.send(());
            })
            .map_err(|_| "Cannot start cancellation.")?;
    }
    let table = bake(domain, &bytes, || !interactive || matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)))?;
    io::stdout().lock().write_all(table.as_bytes()).map_err(|_| "Could not deliver the RGB table.")
}
