# R16 · Editable cubic paths between EffectCraft and PhotoCraft

This module uses the existing
crate digest helper. The [ribbon example](../examples/art/ribbon.json) is
original synthetic geometry with an open curve and a closed two-knot loop.

## Byte contract

Use `craft_plugin_review::art` in both adapters. The host owns authorized byte
transport and caps reads at `MAX_BYTES + 1` to detect overflow. Pass the entire
input to `Art::read(&bytes)`. Keep the returned `Import` with its immutable
`art()` and lowercase SHA-256 `digest()` of the exact original bytes. Even a
whitespace change gives a different identity. For export construct an `Art`
with `schema: SCHEMA_ID.into()` and call `write()` for compact JSON bytes.
Use these APIs for the size checks. Direct serde deserialization of Art also
validates the geometry. No loader, plugin, receipt, external reference, file
access, or executable content participates.

Every field in the example is required. Unknown and duplicate fields fail.
Version 1 accepts up to 512 KiB of UTF-8 JSON, 1–64 ordered subpaths with
at least two knots each and 2048 knots total. Canvas width and height are
integers from 1 through 100000. Origin is an untrusted source label,
`Origin::EffectCraft` (`effect_craft`) or `Origin::PhotoCraft` (`photo_craft`).
Neither origin nor a matching digest confers permission.

## Placement

The source canvas is the composition or document. Its upper left edge is
(0,0), x increases right, y down, in square pixels. Each subpath starts at
its first anchor. A segment uses the departing knot's absolute `out_ctrl`
and the arriving knot's absolute `in_ctrl`. A closed path adds last to first.
Keep unused open endpoint handles. Smooth is a linked-edit hint only.

`Affine([a,b,c,d,e,f])` sends (x,y) to (ax+cy+e, bx+dy+f). All coefficients,
local coordinates, transformed canvas points and final target points must be
finite and within ±1000000. Absolute determinant must be at least 1e-12.
Reflections and off-canvas controls are valid. Reject perspective, 3D and
unsupported pixel aspects before export.

`import.art().mapped(canvas_to_target)?` returns new subpaths with absolute
controls. It applies `to_canvas` once and then the explicit host mapping.
Use `Affine::IDENTITY` for pixel-preserving placement into a document with
aligned origins. For deliberate stretch use diagonals target width / source
width and target height / source height. For an EC layer compose placement
with the inverse target layer-to-comp matrix on the left. Reject a missing
inverse. Never auto-fit or clamp. The example's first anchor reaches (40,90)
on the canvas, with relative controls (-2,-6) and (2,6).

## Native bindings

**EffectCraft** · See `crates/engine/src/cmd/mask.rs` and
`crates/engine/src/interchange/vector.rs`. Resolve the chosen layer and mask
group by stable IDs, checking group identity even if a command accepts an
index. Read `g.get("path")` and match `effectcraft_keyframe::Value::Path` from
`value_at(layer.layer_time(time))`. Export a static sample at the reviewed
time. Require equal vertex and tangent counts. Zip each `ShapePath` vertex
with its in/out tangents via `Knot::from_relative`. This sets smooth false
because ShapePath has no link flag. Preserve closed. Obtain
`EvalCtx::new(project, cid, comp, time).layer_to_comp(layer).0` from
`effectcraft_render`. The affine Mat3 rows are [a,c,e], [b,d,f], [0,0,1].
Use one common source space per transfer. Nested shape groups require their
own evaluated transforms and are outside this mask binding.

For each mapped contour, collect anchors and `let [incoming, outgoing] =
knot.tangents();` into parallel `vertices`, `in_tangents`, `out_tangents`
of a new ShapePath, with `feather: Vec::new()`. Show any lost link hints.
Follow `new_mask` behind `mask.new` for `build::mask`, fresh `Ids`, mask color,
`layer.props.sub_mut("masks")` and updating `proj.next_id`. Prepare all
contours first and append in one `Session::edit`. Review mask mode explicitly.
Do not call the command once per contour or use its permissive tangent repair.

**PhotoCraft** · See `crates/doc/src/vector.rs` and
`crates/engine-core/src/cmd/vector_clipboard.rs` (`paste`, Mode::Path).
Read the chosen `doc.work_path` or `doc.paths[i].path` in document pixels
with identity to_canvas. Copy absolute anchor, in_ctrl, out_ctrl and smooth
from each `photocraft_doc::Knot`. On import use `photocraft_geom::Point::new`
for each pair, `photocraft_doc::Subpath` with `PathOp::Combine`, then
`Path::new(subpaths)`. Run `photocraft_vector::flatten::validate_path` on the
mapped result for the native tessellation budget. Reserve a fresh unique name
and append `NamedPath { name, path, psd_raw: None, symmetry: None }` in one
`Session::edit`. Leave the work path intact.

This transfers outlines only. Reject unsupported appearance requests including
compound fill operations, inversion, feather, live links and animation transfer.
A sampled curve carries no styling, timing, or binding to the source.

## Review boundary

Start Off and retire prior consent before every read, including failed reads.
Bind a local review to the import generation and digest, document/project ID
and revision, selected source and target IDs, time, canvas sizes, both transforms,
and destination operation including name or mask mode. Preview a copy and
show the geometry and any lost metadata. Require explicit approval for that
binding. On cancel, stale preview, changed selection, transform or revision,
discard the pending edit. Recheck identity, locks and native limits immediately
before one undoable apply. Consume approval and retain only native editable
paths. Adapters own these checks. The byte API has no approval state.

For publication, call `Art::save_new` with the exact preview bytes and
an absolute destination in a trusted local folder chosen by the user. The
writer validates, synchronizes and rereads a private sibling before creating
the final link. Existing destinations and filesystems without hard-link
support refuse publication. Temporary-file cleanup is best effort.
