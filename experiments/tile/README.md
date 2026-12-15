# Write one tile function

A local experiment for approved, developer-built fixtures. The ordinary Glow package remains data only.
The [example](example/src/lib.rs) takes a mutable row-major slice and its width. Return true to propose
the whole result or false to discard it. The SDK macro owns the guest storage and ABI. The guest receives
linear Rec.709, premultiplied RGBA floats, RGB bounded to 16 times alpha, and must preserve alpha.
It receives no host pointers, project objects, file names, clocks or network interfaces.

Run here with Rust 1.97 and the wasm32-unknown-unknown target already installed. This nested workspace
keeps Wasmtime out of the base kit, the editor review dependency and the Rust 1.90 SDK build.

```sh
cargo build --locked -p craft-tile-example --target wasm32-unknown-unknown --release
cargo test --locked -p craft-tile-preview --test it
cargo run --locked --example compare
cargo run --locked --release --example timing
```

The comparison uses the same colour kernel compiled as native Rust and as guest Rust across three shapes.
The timing example alternates order, warms both paths, then measures 200 calls each for a 64 × 64 tile.
Both allocate a fresh output. The guest includes instance creation, two tile transfers, finite-value and
alpha checks. Compilation, editor work, device transfers, and presentation are excluded. Timings do not
establish end-to-end speed. For independent effects, edit the function and replace the native reference
and defining tests to match the new purpose.

## What the experiment enforces

The host accepts binary modules up to 256 KiB with no imports. It compiles once and creates a fresh
instance for each tile. The single memory is capped at 2 MiB, one table at 4096 elements, and execution
gets 50,000 fuel plus 1,000 per pixel. The host copies at most 64 KiB each way, including smaller edge tiles.
Tests cover denied work before fetch, memory refusal, required termination, stale work, fresh state, bad
alpha, non-finite pixels, guest refusal and successful custom arithmetic. A trap produces no output.

## What an editor would still have to prove

The caller supplies a freshness check. The demo always permits its own synthetic data. There is no actual
grant issuer, package signature, live revocation service, compilation budget, worker isolation or native
presentation in this experiment. Fuel limits computation, not wall time or compiler memory. No editor
accepts this executable. Keep it separate from Glow1. Before connecting any new format, establish host
consent for the exact build, protect the compiler path, account for peak memory, and make the last check
atomic with any real presentation. See [Wasmtime isolation](https://docs.wasmtime.dev/security.html)
and [store limits](https://docs.rs/wasmtime/51.0.0/wasmtime/struct.StoreLimitsBuilder.html).
