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

The host accepts binary modules up to 256 KiB with no imports or start function. A structural pass caps declarations before compilation, including 1024 functions, 64 KiB per body, 4096 locals per function and one memory. Wasmtime then validates and compiles the binary. It compiles once and creates a fresh
instance for each tile. The single memory is capped at 2 MiB, one table at 4096 elements, and execution
gets 50,000 fuel plus 1,000 per pixel. The host copies at most 64 KiB each way, including smaller edge tiles.
Tests cover denied work before fetch, memory refusal, required termination, stale work, fresh state, bad
alpha, non-finite pixels, guest refusal and successful custom arithmetic. A trap produces no output.

## A separate frame worker

The opt-in isolated example embeds one developer-built module with Iris, Relief and Trail in the executable. Each render accepts five numbers and no guest path. The parent sends only one generated RGBA frame and parameters over private pipes. The child receives an empty environment, compiles once, runs fresh instances for each tile, and returns one proposal. The parent checks framing, size, color and original alpha again. Cancellation, worker failure or a five-second deadline drops the entire frame and kills and reaps the worker. The I/O thread runs separately so a blocked transfer does not hold the cancellation path. A terminal user can press Enter to cancel.

After authorization to build, use an isolated local checkout and the nested workspace's default target directory. Build the example guest with the iris feature immediately before embedding it. Keep the build directory under trusted developer control. The isolated example also requires a separately reviewed copy at `target/reviewed-iris.wasm` before building the host. See below.

```sh
cargo build --locked -p craft-tile-example --target wasm32-unknown-unknown --release --features iris
cargo run --locked -p craft-tile-preview --features embedded-iris --example isolated -- --preview-iris 0.7 0.4 0.5 0.6 0.9 > iris.ppm
```

The arguments are progress, center X and Y, opening and depth. Each is a number from zero to one. The synthetic 251 × 159 frame deliberately has partial edge tiles. The display uses a square-root transfer. No file is read from the editor. Rebuild the original guest without iris before using compare or timing.

For another local algorithm, use `tile!(window, process)` and accept `(&mut [Pixel], Window) -> bool`. Window gives the tile origin and extent, the full frame size, phase and four unit controls. Its position method returns normalized pixel centers in the full frame. The worker caps both sides at 256 pixels. A full message has a 36-byte header and at most 1 MiB of RGBA data. No project IDs, raw pointers or paths cross the pipes.

The isolated example lowers its own hard and soft limits before compilation on Linux and macOS. It allows four CPU seconds, 32 open descriptors and zero regular-file growth or core dumps, subject to tighter inherited limits. Linux also caps virtual address space at 512 MiB. Guest reservation is 2 MiB with a 64 KiB guard and no extra growth reservation. Other platforms decline this example. The parent waits for readiness before calling the pixel provider. Transfer scratch space is one row plus a header.

The native worker requires the OS launcher below. Build authentication, confinement verification and a macOS compiler memory ceiling remain open. The guest still has no WASI, imports, network or host calls. The time limit relies on native process termination. Inspect and verify these properties and cancellation before considering editor integration. No editor or package accepts this format.

## Neighborhood processing

With the same developer-built fixture, choose `--preview-relief 0.15 0.45 0.9 0.8 0.35` for phase, direction in turns, contrast, depth and retained color. Relief takes horizontal and vertical differences from an immutable luminance tile. The host sends a one-pixel border around each interior region, keeps only the center, and clips only at real frame edges. Iris still gets point samples.

`tile!(window, process, stencil, neighborhood)` exports two typed entry points sharing the guest storage. The host plan chooses one and accounts for all duplicated border work before the pixel callback. `Sampling::Stencil` supports a declared radius of 1–8 pixels. The plan limits a frame to 36 tiles and 81,920 input samples including overlap. A 256-square frame with radius eight exceeds this limit. At most 83,720,000 fuel units are available across all tiles. Input and output each use at most 1 MiB, with two more tile buffers of at most 64 KiB each, separate from the Wasmtime limits. One parent process admits a single active request. The worker checks its own four-second elapsed budget between tiles and the parent still enforces the overall deadline. No arbitrary module, export name, path or model is accepted at runtime.

## What an editor would still have to prove

The caller supplies a freshness check. The demo always permits its own synthetic data. There is no actual
grant issuer, package signature, live revocation service, portable compiler memory budget, verified OS confinement or native
presentation in this experiment. Fuel limits computation, not wall time or compiler memory. No editor
accepts this executable. Keep it separate from Glow1. Before connecting any new format, establish host
consent for the exact build, protect the compiler path, account for peak memory, and make the last check
atomic with any real presentation. See [Wasmtime isolation](https://docs.wasmtime.dev/security.html)
and [store limits](https://docs.rs/wasmtime/51.0.0/wasmtime/struct.StoreLimitsBuilder.html).

## Bake a custom color algorithm offline

The separate `bake` example is an experimental author tool on Linux and macOS. It accepts a selected numeric source file and explicit permission to evaluate synthetic colors. It accepts no document, guest binary, WAT, shader, import or arbitrary host function. The parent parses the selected bytes once, sends the same bounded copy to a separate process with an empty environment and reviews the whole response before writing a table. The child parses again, emits the fixed tile ABI using only typed operands and known operations, then runs the generated arithmetic with Wasmtime. No editor runs that executable.

After the build hold, from this directory, use a fresh output name. Continue only on a successful exit.

```sh
cargo run --locked --release --example bake -- --allow-generated-grid examples/bake/Tide.rgb > Tide.cube &&
craft-ext from-cube Tide.cube --id studio.example.tide &&
craft-ext pack studio.example.tide.json
```

Open the resulting Grade package under the normal per-target permission in any of the three editors. Studio also accepts the table through Attach .cube on a non-optical Grade. The table is an SDR approximation at 17³ nodes with interpolation between nodes. Narrow transitions and discontinuities can soften. Keep the RGB source for revisions. The package contains only the quantized table and recipe.

The two original examples are [Tide](examples/bake/Tide.rgb) for iterative channel curves and [Ember](examples/bake/Ember.rgb) for branching. Start with `craft.rgb.1` and `repeat N`, then one assignment per line. Empty lines and text following # are ignored.

* v0, v1 and v2 start with red, green and blue and supply the final RGB. v3 through v15 start at zero for each color. All registers carry across repetitions for that color.
* Use `v3 = value 0.5` for a finite constant in −64 to 64. Unary operations are abs, neg, floor, ceil, sqrt and round to nearest even. Binary operations are add, sub, mul, div, min and max. `v4 = pick v0 v3 v1 v2` chooses green if red is below v3 and blue otherwise.
* Up to 8192 ASCII bytes, 1–32 repetitions, 96 total assignments per color including repeats. Only finite RGB in [0,1] is accepted. The module has one 64 KiB memory and no imports. Each of 17 fresh planes gets 339,000 fuel. Only 58,956 bytes of floats plus an eight-byte marker can be returned.
* Press Enter in an interactive terminal to revoke. A trap, malformed return, worker failure or five-second deadline discards the proposal. The child has the same process limits as Iris. A new request starts clean. Shell redirection may leave an empty file on failure.
* Wasmtime isolates guest arithmetic. The worker requires the OS launcher below. Its macOS compiler still has no hard memory ceiling. The source and worker have not been qualified at runtime. Leave arbitrary guest execution disabled.

## Mandatory local worker launch

Both parent paths use the same fixed launcher. A missing executable, rejected profile or missing ready message ends the request. There is no direct fallback. The parent passes an empty environment, changes directory to the filesystem root, connects private pipes and passes only the selected internal operation. Never invoke the internal worker modes as standalone tools. They depend on the parent to apply the OS policy.

* On the Archbox layout, the parent uses the system Bubblewrap executable. It requests private network, user, process, host and IPC namespaces, disables nested user namespaces and exposes only the executable and system library tree read-only. Other Linux layouts may decline. No editor, author directory or home directory is mounted.
* The Mac development path uses the installed sandbox-exec utility with [a deny-by-default profile](../../crates/craft-ext/src/bake/worker.sb). The profile names the worker by parameter, imports the operating system dyld bootstrap profile for its system cache and Cryptex paths, limits additional reads to that executable and system library trees, and omits network access. This utility is deprecated. Do not depend on it for distribution.
* The policies and both startup handshakes are unverified. Before any live data work, exercise startup failure, read and network denial, timeout during compile and transfer, memory pressure, cancellation and process-tree teardown on each supported system. Retain the separate import-free module boundary. Host-generated arithmetic and developer-built Iris, Relief and Trail are the only proposed inputs.

## Bake a portable path

The separate curve permission sends the same bounded numeric language to a fresh worker for just 17 equally spaced samples. Each sample starts with v0, v1 and v2 set to its fraction along the path. One 17 by 1 tile gets 67,000 fuel. A separate ready message and response tag distinguish this operation. The worker returns 204 bytes of floats after the tag. The parent accepts only a complete normalized result and writes a craft.samples.1 document.

After qualification, from this experiment directory with craft-ext available, an author could use the following sequence in a clean folder.

```sh
cargo run --locked --release --example bake -- --allow-generated-curve examples/bake/Arc.rgb > Arc.json &&
craft-ext from-samples Arc.json beacon --id studio.example.arc &&
craft-ext pack studio.example.arc.json --for effectcraft
```

[Arc](examples/bake/Arc.rgb) moves a light along a parabola. [Ease](examples/bake/Ease.rgb) supplies eased XY progress and a faster fade for Motion. The [author guide](../../docs/plugin-author-path.md) covers all nine mappings. Intermediate values use piecewise linear interpolation. A narrow peak or abrupt step may need a different program. Keep the numeric source separately. Only ordinary field instructions and constants reach an editor.

## Two-pass neighborhood preview

Trail spreads bright edges into differently colored echoes. Rows read the original image, then
columns read the completed row result. The example generates diagonal lines and a diamond on a
181 × 157 background. No file or editor supplies pixels. Use the explicit synthetic preview
permission with phase, horizontal reach, vertical reach, color separation and mix, all in [0, 1].
Each reach rounds to one, two or three pixels. Phase swaps red and blue emphasis across the
two sides. Zero mix keeps the input. Alpha stays fixed, including at transparent edges.

For **all isolated modes**, review the local guest source and locked build inputs first.
Retain the wasm from that trusted iris-feature build separately as `target/reviewed-iris.wasm`
in the nested workspace before compiling the host. Rebuild the candidate from the same reviewed
inputs. Never automatically refresh the reviewed copy from the candidate. A missing reference
stops host compilation. Both parent and worker check exact byte equality before worker compilation
or pixel transfer. Rebuild the host after changing either embedded file. This assumes a trusted
developer and build directory. It provides no signing or provenance service. The low-level
`Kernel::compile` API and standalone compare and timing tools remain trusted test harnesses only.

With both files staged and authorization to test locally, use the nested workspace.

```sh
cargo test --offline --locked -p craft-tile-preview --test it
cargo test --offline --locked -p craft-tile-preview --features embedded-iris --example isolated
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-trail 0.9 1 0.5 1 0.8 > trail.ppm
```

The example test checks the reviewed guest in a test process against a whole-image calculation,
including narrow images and partial tiles. It does not qualify the OS sandbox. The preview uses
the existing confined neighborhood worker. One byte before readiness selects Relief (1),
Trail (2), Iris then Relief (3), Relief then Iris (4), or a sequence (5) with the fixed payload below. Each has a distinct response tag. No new worker command or host import is available.
Press Enter on a terminal to cancel. The parent discards the proposal and reaps the worker on
cancellation, failed transfer or timeout. Retry with a fresh invocation. An empty redirected file
can remain after failure.

For a standalone pair use `tile!(separable, rows, columns)` with two functions of type
`fn(&mut [Pixel], Window) -> bool` and choose `Sampling::Separable { radius: 3 }` in the trusted
host. The combined form in [the example](example/src/lib.rs) keeps both single-pass exports too.
Read an immutable copy while writing each tile. Sample along the active axis only, at most the
planned radius (1–8), and clamp at the window boundary. Only the interior survives. The radius
is an author contract for seam-free results. The guest can see its entire supplied window.
Each axis gets up to 64 pixels across and 64 minus twice the radius along the active axis
before adding overlap. Both passes together must fit the same 36 tiles, 81,920 samples and
83,720,000 fuel. Trail uses 21 tiles, 61,832 samples and at most 62,882,000 fuel.
A 200 × 200 request at radius three is refused before reading pixels. The worker retains at
most three 1 MiB frame buffers and two 64 KiB transfer tiles. The guest scanline snapshot uses 1 KiB
inside the existing 2 MiB guest memory. Compiler and process overhead remain separate.

## Compose a synthetic light study

Use the same reviewed iris-feature build and reference described above. These two recipes reuse
the original built-in functions on the same generated 181 × 157 diagonal chart as Trail.
Try both orders with identical settings in a fresh output directory.

```sh
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-iris-relief 0.125 0.28 1 0.7 0.8 > rim.ppm
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-relief-iris 0.125 0.28 1 0.7 0.8 > pool.ppm
```

The five numbers in order are light direction in turns, opening, shadow depth, edge contrast
and relief depth. Keep each in [0, 1]. Iris is centered with phase one. Relief retains 65% of
the tint. With Iris first, Relief can pick up the boundary of the light. With Iris last, the
shadow darkens the finished relief. Set shadow depth to zero to compare against Relief alone
on this chart. Set both depths to zero to recover the chart. Change direction to 0.625 to
reverse the light. Keep the command and its numbers to reproduce a study.

The [recipe module](examples/isolated/reviewed.rs) binds each selection to its handshake,
built-in guest and frame plan. The parent and confined worker independently check the embedded
bytes against the reviewed copy. Neither accepts a recipe file, code, export name or media path.
To change the order or set each operation independently, use the sequence mode below.
Leave the guest and reviewed copy alone.

`FramePlan::then` accepts two single passes of identical dimensions. The second reads the
complete first result, including across tile seams. The combined plan counts both passes and
all border samples before source access. Each example uses 18 tiles, 58,202 samples and at most
59,102,000 fuel in one worker with one deadline. No intermediate image leaves the worker.

The isolated example tests revoke at the start of the second pass and compare a clean retry
with separate renders in each order. To exercise the actual OS launcher after staging the
reviewed build, run this additional check.

```sh
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --check-synthetic-recovery
```

It cancels after readiness during synthetic source acquisition, then requests a fresh worker
in the same parent and requires a changed, validated frame. It emits no image. A failed startup
does not count as cancellation. This check does not exercise a blocked pipe or prove sandbox
coverage. The example remains separate from editors and packages.

## Author a synthetic sequence

After the reviewed build steps above, give `--allow-synthetic-sequence` one or two
space-separated passes in processing order. Each pass has its own phase and controls.
The four operations allow 16 ordered pairs, including repeats. Save the command to
repeat a result. All sequences use the same 181 × 157 diagonal chart, so changing
the number of passes keeps the source fixed.

| Pass argument | How to adjust it |
| --- | --- |
| `iris:phase:x:y:opening:depth` | Move the center from top left to bottom right with x and y. Phase scales the opening. Depth sets the shadow. |
| `relief:phase:turn:contrast:depth:retain` | Add phase and turn for the light direction in turns. Retain controls how much source tint survives. |
| `rows:phase:reach:split:mix` | Spread highlights horizontally. Reach 0, 0.5 and 1 select offsets of one, two and three pixels. |
| `columns:phase:reach:split:mix` | Spread vertically. Both directions use split for color separation, phase to bias the sides and mix for strength. |

Keep each argument within 128 bytes and each number finite in [0, 1].
Try a vertical spread followed by a horizontal spread with the opposite color bias.
Then isolate a single pass or swap the arguments to see how order affects the result.

```sh
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-sequence columns:1:0.5:1:1 rows:0:1:1:0.5 > cross.ppm
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-sequence columns:1:0.5:1:1 > vertical.ppm
cargo run --offline --locked -p craft-tile-preview --features embedded-iris --example isolated -- --allow-synthetic-sequence iris:1:0.3:0.6:0.24:0.9 relief:0.125:0:0.7:0.8:0.65 > edge.ppm
```

This composes the reviewed functions only. No guest path, media input, custom export,
radius or extra permission is accepted. The parent and worker check the same embedded
module and build one shared plan with the existing 36-tile, 81,920-sample and
83,720,000-fuel ceilings. The worker uses four seconds and the parent five across the
whole request. Enter cancels an interactive run. A failed second pass discards both.

The existing neighborhood pipe carries tag 5 and two 21-byte slots. Each contains
an operation byte (1 through 4 in table order), then phase and four little-endian
binary32 controls. Rows leave vertical reach at positive zero and columns leave
horizontal reach at positive zero. Only an absent second slot is entirely zero.
The worker checks both slots and returns `SEQUok01` and the exact 42 bytes before
the parent supplies pixels. The frame header must match the chart size and first pass.
The example tests cover malformed slots, mismatched echoes, combined fuel, cancellation
and a whole-image calculation for the first command with varying alpha.
