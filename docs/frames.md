# Native frame effects

The adapter owns
source identity, color conversion, shot detection, time mapping and output
publication. These two CPU kernels have no implicit history or spatial halo.

Persist one of these author parameter objects under the host's effect type.
Unknown fields fail deserialization. Call `validate()` before accepting values.
Planning repeats validation and checks the actual sample.

* `Wipe` — `{"softness":0.18,"slant":0.35,"reverse":false}`
* `Restore` — `{"threshold":0.4,"tolerance":0.06,"strength":0.8}`

For preview and export, construct the same `Grid { width, height, masked }`
and plan from the same resolved sample. Compare ordered `plan.reads()` together
with native source identities and revisions. A slot identifies a role within
one call. Reusing an index on a different clip does not imply cache identity.

* `wipe.plan(grid, outgoing_index, incoming_index, progress)?` takes independent
  signed frame indices on the two handles. Normalize progress to 0 through 1.
  The incoming image advances from the left. Positive slant advances the
  bottom first. Reverse mirrors horizontally. Softness is the smoothstep
  width relative to the projected image span. Fully covered or untouched
  frames skip unused inputs. A mask can retain outgoing even at progress 1.
* `restore.plan(grid, current, first, last)?` takes signed indices in a
  single shot with inclusive bounds. Supply consecutive presentation samples
  on one grid. Split at every cut. Missing interior samples fail the request.
  The first and last frames and strength zero request current alone. Interior
  frames require current, previous and next, in that order. At each pixel all
  three alphas must match and neighbor RGB must agree within tolerance in
  every channel. Each channel at least threshold above or below both neighbors
  moves toward their mean by strength. Threshold and tolerance use associated
  linear units. A real one-frame flash can also match this rule.

Budget `plan.live_bytes()` before fetching. Both axes must be 1 through
16,384 and the product at most 8,847,360 pixels. Four RGBA32F buffers at
that limit plus a mask use 548.4375 MiB. Host caches and retained copies
require additional budget. Supply exactly one packed row-major slice per
read, each with its original `Frame { read, pixels }` tag. Check native
dimensions and alignment before flattening. RGB must be finite within
±65,504, with zero RGB at zero alpha. Alpha must be finite in [0, 1].
All sources must share linear primaries and associated alpha. An optional
full-grid u8 mask blends over outgoing or current, including alpha.

Call `plan.render(&frames, mask, &cancelled)?`. A true callback cancels
before allocation, between blocks of 1,024 pixels or before return. Discard
stale results before publication. No error returns a partial surface.
