//! Local tile experiment. No package loader, editor, WASI or host calls.
#![forbid(unsafe_code)]

mod frame;
pub use frame::{FramePlan, Sampling};
use wasmtime::{Config, Engine, Instance, Module, Store, StoreLimitsBuilder};

const MAX_MODULE: usize = 256 * 1024;
const MAX_MEMORY: usize = 2 * 1024 * 1024;
pub use craft_tile_author::{Pixel, Window};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Module,
    Imports,
    Layout,
    Stale,
    Execution,
    Declined,
    Colour,
}

pub struct Kernel(Module);

fn admit_binary(wasm: &[u8]) -> Result<(), Refusal> {
    use wasmparser::{Encoding, Parser, Payload::*};
    if wasm.len() > MAX_MODULE {
        return Err(Refusal::Module);
    }
    let mut bodies = 0;
    let mut functions = 0;
    for event in Parser::new(0).parse_all(wasm) {
        match event.map_err(|_| Refusal::Module)? {
            Version { encoding: Encoding::Module, .. } | End(_) | CustomSection(_) => {}
            ImportSection(section) if section.count() != 0 => return Err(Refusal::Imports),
            ImportSection(_) => {}
            TypeSection(section) if section.count() <= 512 => {}
            FunctionSection(section) if section.count() <= 1024 => {
                functions = section.count();
            }
            TableSection(section) if section.count() <= 1 => {}
            MemorySection(section) if section.count() == 1 => {}
            ExportSection(section) if section.count() <= 32 => {}
            GlobalSection(section) if section.count() <= 128 => {}
            ElementSection(section) if section.count() <= 128 => {}
            DataSection(section) if section.count() <= 256 => {}
            DataCountSection { count, .. } if count <= 256 => {}
            CodeSectionStart { count, .. } if count == functions => {}
            CodeSectionEntry(body) if body.as_bytes().len() <= 64 * 1024 => {
                bodies += 1;
                let mut remaining = 4096u32;
                for local in body.get_locals_reader().map_err(|_| Refusal::Module)? {
                    let (count, _) = local.map_err(|_| Refusal::Module)?;
                    remaining = remaining.checked_sub(count).ok_or(Refusal::Module)?;
                }
            }
            _ => return Err(Refusal::Module),
        }
    }
    if functions == 0 || bodies != functions {
        return Err(Refusal::Module);
    }
    Ok(())
}

fn valid([r, g, b, a]: Pixel) -> bool {
    (0.0..=1.0).contains(&a) && [r, g, b].into_iter().all(|v| (0.0..=16.0 * a).contains(&v))
}

impl Kernel {
    /// Compile a development fixture once. No import surface is defined.
    pub fn compile(wasm: &[u8]) -> Result<Self, Refusal> {
        admit_binary(wasm)?;
        let mut config = Config::new();
        config
            .consume_fuel(true)
            .wasm_multi_memory(false)
            .wasm_memory64(false)
            .max_wasm_stack(256 * 1024)
            .memory_reservation(MAX_MEMORY as u64)
            .memory_reservation_for_growth(0)
            .memory_guard_size(64 * 1024)
            .memory_init_cow(false);
        let engine = Engine::new(&config).map_err(|_| Refusal::Module)?;
        let module = Module::from_binary(&engine, wasm).map_err(|_| Refusal::Module)?;
        if module.imports().next().is_some() {
            return Err(Refusal::Imports);
        }
        Ok(Self(module))
    }

    /// The host validates the grant before fetching pixels and again before returning a private result.
    /// One fresh instance per tile. No previous invocation can seed this one.
    pub fn preview<'a>(
        &self,
        width: usize,
        height: usize,
        current: impl Fn() -> bool,
        source: impl FnOnce() -> &'a [Pixel],
    ) -> Result<Vec<Pixel>, Refusal> {
        if !(1..=64).contains(&width) || !(1..=64).contains(&height) {
            return Err(Refusal::Layout);
        }
        self.invoke(width, height, None, current, source)
    }

    /// Window-aware guest. A v1 guest cannot silently accept the new context.
    pub fn preview_window<'a>(
        &self,
        window: Window,
        current: impl Fn() -> bool,
        source: impl FnOnce() -> &'a [Pixel],
    ) -> Result<Vec<Pixel>, Refusal> {
        if !window.valid() {
            return Err(Refusal::Layout);
        }
        self.invoke(window.extent[0] as usize, window.extent[1] as usize, Some((window, frame::Pass::Point)), current, source)
    }

    fn invoke<'a>(
        &self,
        width: usize,
        height: usize,
        window: Option<(Window, frame::Pass)>,
        current: impl Fn() -> bool,
        source: impl FnOnce() -> &'a [Pixel],
    ) -> Result<Vec<Pixel>, Refusal> {
        if !current() {
            return Err(Refusal::Stale);
        }
        let n = width * height;
        let limits = StoreLimitsBuilder::new()
            .memory_size(MAX_MEMORY)
            .memories(1)
            .tables(1)
            .table_elements(4096)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(self.0.engine(), limits);
        store.limiter(|s| s);
        store.set_fuel(50_000 + n as u64 * 1_000).map_err(|_| Refusal::Execution)?;
        let instance = Instance::new(&mut store, &self.0, &[]).map_err(|_| Refusal::Execution)?;
        let memory = instance.get_memory(&mut store, "memory").ok_or(Refusal::Layout)?;
        let ptr = instance.get_typed_func::<(), u32>(&mut store, "craft_tile_ptr_v1").map_err(|_| Refusal::Layout)?;
        type Params = (u32, u32, u32, u32, u32, u32, f32, f32, f32, f32, f32);
        enum Entry {
            Tile(wasmtime::TypedFunc<(u32, u32), u32>),
            Frame(wasmtime::TypedFunc<Params, u32>, Params),
        }
        let entry = match window {
            None => Entry::Tile(instance.get_typed_func(&mut store, "craft_tile_run_v1").map_err(|_| Refusal::Layout)?),
            Some((Window { origin: [x, y], extent: [w, h], frame: [fw, fh], phase, controls: [a, b, c, d] }, sampling)) => Entry::Frame(
                instance.get_typed_func(&mut store, sampling.entry()).map_err(|_| Refusal::Layout)?,
                (w, h, x, y, fw, fh, phase, a, b, c, d),
            ),
        };
        let offset = ptr.call(&mut store, ()).map_err(|_| Refusal::Execution)? as usize;
        let end = offset.checked_add(n * 16).ok_or(Refusal::Layout)?;
        let dst = memory.data_mut(&mut store).get_mut(offset..end).ok_or(Refusal::Layout)?;
        if !current() {
            return Err(Refusal::Stale);
        }
        let pixels = source();
        if pixels.len() != n {
            return Err(Refusal::Layout);
        }
        for (pixel, out) in pixels.iter().zip(dst.chunks_exact_mut(16)) {
            if !valid(*pixel) {
                return Err(Refusal::Colour);
            }
            for (lane, bytes) in pixel.iter().zip(out.chunks_exact_mut(4)) {
                bytes.copy_from_slice(&lane.to_le_bytes());
            }
        }
        if !current() {
            return Err(Refusal::Stale);
        }
        let result = match entry {
            Entry::Tile(run) => run.call(&mut store, (width as u32, height as u32)),
            Entry::Frame(run, params) => run.call(&mut store, params),
        }
        .map_err(|_| Refusal::Execution)?;
        if result != 1 {
            return Err(Refusal::Declined);
        }
        let bytes = memory.data(&store).get(offset..end).ok_or(Refusal::Layout)?;
        let mut output = Vec::with_capacity(n);
        for (src, original) in bytes.chunks_exact(16).zip(pixels) {
            let mut pixel = [0.0; 4];
            for (channel, word) in pixel.iter_mut().zip(src.chunks_exact(4)) {
                *channel = f32::from_le_bytes(word.try_into().map_err(|_| Refusal::Layout)?);
            }
            if !valid(pixel) || pixel[3] != original[3] {
                return Err(Refusal::Colour);
            }
            output.push(pixel);
        }
        if !current() {
            return Err(Refusal::Stale);
        }
        Ok(output)
    }
}
