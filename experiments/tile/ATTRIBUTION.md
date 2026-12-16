# Tile experiment dependencies

This local Rust experiment uses [Wasmtime 51.0.0](https://crates.io/crates/wasmtime/51.0.0)
from the Bytecode Alliance under Apache-2.0 WITH LLVM-exception. It uses
[wat 1.263.0](https://crates.io/crates/wat/1.263.0) under the same option in tests only.
The [notice](NOTICE) includes the license and exception. The guest and synthetic test
fixtures are original to the kit. All versions are pinned in the local Cargo.lock.
The experiment is unpublished. Collect all transitive notices for the exact shipping
target before considering distribution.

Trail v1, the diamond and stripe generator and the two-pass test fixtures are original kit
contributor work under MIT OR Apache-2.0. See `example/src/lib.rs`, `examples/isolated/main.rs`
and `tests/it/main.rs`. The examples and tests generate all pixels and test modules from
arithmetic, literal colors and inline WAT. No external media or guest binaries are distributed.
