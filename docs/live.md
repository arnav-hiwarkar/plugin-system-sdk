# From a formula to a plugin

Open [Ripples.live](../examples/live/Ripples.live) in Studio or drop it on the workspace. Try the pad, change the wave strength and drag the center. Use Design controls to add help or regroup controls. Give the recipe an ID you own. Save the editable JSON and pack a new file. The original formula stays untouched. Reimporting a formula creates a new draft.

For a standalone command line workflow, start in an empty directory. Substitute your own reverse-domain ID and a real input path.

```sh
craft-ext live /path/to/Ripples.live --id org.example.ripples --for photocraft
craft-ext verify org.example.ripples.json org.example.ripples.craftplugin --for photocraft
```

With --for, the live, mesh, spatial and portable commands validate the destination before saving both files. Append --revision to name each pair by digest. Omit --for for just the editable JSON.

In PhotoCraft select pixels on an unlocked RGB8 layer. Open **Filter → Plugins → Plugin Package…**, choose the file and check the request before enabling. Preview, then Cancel or Apply. Undo removes the applied edit. Import starts Off each time.

## Write a formula

```text
craft.live.1 Grade
param mixin = slider 0.5 0 1 Strength
view mixin dial | Look | Blend with the original.
c = source()
repeat 2
    c = smooth(0, 1, c)
end
return mix(source(), c, mixin)
```

* Choose an operation on the first line. Try [Indigo](../examples/live/Indigo.live) for a color transform in all three hosts, [Coil](../examples/live/Coil.live) for animated placements in EffectCraft, or [Stabilize](../examples/live/Stabilize.live) for shot-local corrections in FilmCraft.
* Each value has three channels. Numbers fill all three. Use decimal numbers, parentheses, unary minus, multiplication, division, addition and subtraction. Call named block operations with parentheses and comma-separated inputs. For example, use `join(x(c), y(c), 0)`, `mix(a,b,step(edge,c))` or `median(previous(),meter(),next())`. Near-zero division yields zero. The SDK's `Op::ALL` lists the operations, inputs and meanings.
* Define or update variables with `name = expression`. Use letters, digits and underscores, starting with a letter, up to 32 ASCII characters. Repetition updates those same variables. Use # for a line comment. The last line returns the result.
* Declare a parameter once outside repeat. Use `slider default min max Label`, `integer default min max Label`, `toggle 0 Label`, `choice 0 Mode | First | Second` or `color r g b Label`. Colors use 0–1. Controls remain independent even at equal defaults.
* Optionally use `view variable widget | Tab | Hint` after a scalar parameter. Tab and hint are optional. Widgets are auto, dial, pad, curve, meter, button and segments. Give an XY pad two adjacent 0–1 sliders labeled with the same stem and X and Y. Put pad on X and auto on Y on the same tab. Use Studio to edit richer conditions and layout. Dialogue has its own form and rejects incompatible widgets.
* Rust authors can call `craft_plugin::author::Draft::from_live(id, bytes)` with the recipes feature. Continue with ordinary draft methods. The compiler trims unused wires and shares identical expressions. For addition and multiplication, a reversed pair also reuses the first result. The compiler preserves grouping and intermediate rounding. Independent controls keep distinct identities even when their values match. A saved JSON recipe is an editable expanded graph. Studio edits are not written back into the formula.

The author compiler accepts 16 KiB, 24 expression levels, four nested repeat blocks of 1–32 iterations, 256 expanded statements and 128 blocks before pruning. Normal input, permission, control and work budgets still apply. Lowering happens once at author time. Editors receive an API 1.36 data package with validated native operations. No loop interpreter, scripts, device code or file access enter the editor. The isolated [numeric baker](numeric-bake.md) is a separate option for algorithms evaluated offline on generated samples.

## Reuse a calculation

Define functions immediately after the header. Each takes explicit inputs and returns one expression. Calls can reference other functions declared later. A function cannot capture a slider or read the document. Pass the color, position or signal as an argument.

```text
craft.live.1 Grade
fn peak(c) = max(x(c), max(y(c), z(c)))
fn warm(c, amount) = c + join(amount, 0, 0) * (1 - peak(c))
param mixin = slider 0.15 0 1 Warmth
view mixin dial | Light
return warm(source(), mixin)
```

Declare up to 32 functions with up to eight arguments each. The compiler rejects recursive definitions, duplicate names and unused invalid definitions. The combined limit is 4096 expanded calls or 256 KiB of expanded function bodies, whichever comes first. Expression depth and block limits still apply. The package contains only the resulting operations. Keep the .live file to edit the functions again.

## Accumulate indexed samples and make decisions

This four-level posterizer counts the thresholds reached by each channel. Pass the iteration number to a function just like a control or a color.

```text
craft.live.1 Grade
fn level(c, i) = ge(c, (i + 1) / 4)
c = source()
hits = 0
repeat 3 as i
    hits = hits + level(c, i)
end
return select(all(eq(hits, 0)), c, hits / 3)
```

If all three channels fall below the first threshold, the original color survives. Otherwise each channel becomes one of four levels.

* `repeat N as i` uses a literal count of 1–32. The read-only index runs from 0 through N−1 across all three channels. Choose a fresh variable name. Nested loops can read outer indices. After `end` the index disappears and its name is available again. Other assignments persist just as in `repeat N`. Both forms share the same budgets.
* `lt(a,b)`, `le(a,b)`, `gt(a,b)`, `ge(a,b)`, `eq(a,b)` and `ne(a,b)` compare corresponding channels using <, ≤, >, ≥, = and ≠. Each result is 0 or 1. Equality is exact. For a tolerance use `le(abs(a-b), tolerance)`.
* `select(mask, yes, no)` takes the yes channel when the mask channel is at least 0.5. Both arms are evaluated and subject to host input restrictions. Use `mix` for a gradual blend.
* `all(mask)`, `any(mask)` and `count_true(mask)` use the same threshold and repeat the result across all channels. The count ranges from 0 to 3. `sum_channels(v)` adds the three values directly and repeats their sum.

These helpers follow the same expansion limits and user-definition precedence as the helpers below.

## Map a range or isolate a shape

These four helpers expand to ordinary blocks. You can call them inside your own functions. They count toward the same call, body, depth and block limits. They take no slots from the 32 user definitions. If a file already defines a function with one of these names, its definition wins.

* `remap(v, a, b, lo, hi)` expands to `mix(lo, hi, (v - a) / (b - a))`. Each channel stops at the endpoints. Swap a and b to reverse the ramp. A span smaller than 0.00000001 in magnitude gives the low output through the usual division rule.
* `rotate_about(p, center, angle)` expands to `rotate(p - center, angle) + center`. The first angle channel gives counterclockwise radians in XY. Use zero for the center’s Z component to avoid subtracting and adding a Z offset.
* `capsule(p, a, b, radius)` expands to `segment(p, a, b) - radius`. Use a scalar radius. Values are negative inside the rounded tube between a and b.
* `band(v, center, inner, outer)` expands to `1 - smooth(inner, outer, abs(v - center))`. Choose 0 ≤ inner < outer for full coverage near the center and a soft falloff to zero.

Try these original Grade examples in EffectCraft, PhotoCraft or FilmCraft. [ToneWindow](../examples/live/ToneWindow.live) maps brightness to ink and paper colors. Move Black point past White point to reverse the print. [ColorRibbon](../examples/live/ColorRibbon.live) treats RGB as a point in space. Rotate the color selection with Angle and adjust Radius to move the tinted edge. To fill the tube instead, replace `band(d, 0, 0.015, 0.1)` with `(1 - smooth(0, 0.1, d))`.

## Draw a path or polygon

The final field of `view name auto | tab | hint | group` is optional. Place adjacent normalized X and Y pairs in the same group. Start its name with Path for an open line or Shape for a closed polygon. Use two or more points for a line and at least three for a polygon. The visual connections follow declaration order. Your formula decides what the points mean.

[SplitWash](../examples/live/SplitWash.live) maps a line onto a blend between two explicitly chosen reference layers. [OrbitPath](../examples/live/OrbitPath.live) uses a triangle to move a formation through three corners. Select a point and drag, or focus the plot, press Space to cycle and use arrow keys. Hold Shift for fine movements. Reset point restores just the selected pair. The individual numbers remain editable.
