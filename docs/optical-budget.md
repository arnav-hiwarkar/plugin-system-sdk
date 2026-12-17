# Optical GPU buffer budget

Every plugin optical submission has a 144 MiB ceiling on logical GPU buffers. This covers up to four 32 MiB planes at the existing pixel limit and 16 MiB of headroom for tables and dispatch records. The separate 48 MiB reservation pool limits retained buffers across paths. Existing `Gpu::comparison()` and `PixelAccelerator for Gpu` use the shared ceiling. A caller may lower it. The estimator can report a larger requirement so an editor can explain a refusal.

## Choosing a route

* For a checked preview, create `let report = Gpu::comparison_with_budget::<{ 80 * 1024 * 1024 }>();` and pass `Some(&report)` to the same `Stack::render_checked` call. This preserves adjusted passes, scale, Aperture verification and CPU comparison before Strength. The existing scaled callback is a function pointer, so this route takes a constant ceiling. Select among presets at the call site if needed.
* For a scale-one portrait adapter, use `Gpu::optics_with_budget(passes, luma, width, linear, stop, limit_bytes)` in its optics callback. The limit is a runtime u64. Keep the source immutable and return the Option directly to the field renderer. As in the original direct path, Aperture declines. A zero budget forces CPU fallback. Keep cancellation visible to the CPU through the same stop predicate.
* For an optional estimate, call `Gpu::optical_working_set(passes, [width, height])` with the same already adjusted pass list. It may open the device. None covers unsupported work and unavailable or busy devices. The estimate includes the current optical cache. It grants no reservation and does not imply direct-route eligibility. Dispatch recalculates under the renderer lock before shader preparation, scratch checkout, buffer creation or encoding. Refusal leaves the cache intact.

## Cancellation

Dropping a mapped upload can leave a pending staging copy on a discrete GPU. When encoding exits early, the renderer submits any pending copies after the private buffers drop. The same completion flag protects raster and optical dispatch. While a submission is pending, a new request polls once and declines the GPU route if it is still busy. The caller can then use CPU processing. This avoids blocking the editor on a cancelled upload.

## Accounting

P is 16 × width × height. The upload always costs P. A pointwise stack keeps existing scratch and needs a separate 16-byte binding. Other stacks charge the larger of P and the retained allocation, even when only a prefix is bound. A smaller old plane is dropped before replacement. Readback costs P unless mappable primary buffers are enabled and the final result lives in the upload. This requires in-place execution or an even physical dispatch count.

Each physical dispatch uses a 176-byte uniform record rounded up to the device offset alignment. The planner replays the encoder's grouped records. It charges each distinct table key once. Raster costs 4h, CRT costs 12w + 4h and Contour costs 12 times the selected axis length. Aperture reserves 4 × (1 + 3 × (2r + 1)) bytes even if some rows are empty. Include the 4-byte empty binding and 65,544-byte perceptual response whenever needed or resident. On devices without primary mapping, reserve a second copy of upload, uniforms and mapped tables for staging, including a potentially pending response upload after cancellation.

The estimate covers logical optical buffers. Driver padding, backend pools, pipeline state, unrelated raster allocations and CPU memory (source, decoded output, table generation and canonical fallback) are outside this ceiling. Allocation or device errors can still decline. Original shape, tap, line, pass and radius limits remain in force. Planning visits at most four passes and eight records without scanning pixels. Upload, table filling, submission polling and decoding retain cancellation checks.

## Worked examples

Calculated for 1920 × 1080, P = 33,177,600 bytes, empty cache and 256-byte uniform alignment. These are static estimates.

| Stack | Primary mapping | Bytes |
| --- | --- | ---: |
| Two folded grains | yes | 33,177,876 |
| Lens with bend followed by folded grain | yes | 99,533,060 |
| Two lenses with bend | yes | 66,355,716 |
| One lens with bend | no | 132,710,916 |

An 80 MiB ceiling admits the first and third examples. A later 640 × 360 mapped single lens reusing the 1080p scratch costs 33,177,600 + 2 × 3,686,400 + 260 = 40,550,660 bytes. A 32 MiB cap declines even though a fresh device would fit. A 3840 × 2160 image exceeds the original GPU pixel gate regardless of budget.

The regression sources in `gpu/src/optics/budget.rs` exercise inclusive limits, staging, retained capacity, table sharing, arithmetic overflow, device limits and CPU fallback. The existing ignored adapter checks in `gpu/src/optics.rs` cover real proposals, bit comparisons, cancellation and scratch clearing. No hardware measurements are implied.
