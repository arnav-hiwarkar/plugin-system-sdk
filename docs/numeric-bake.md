# Bake a formula with craft.rgb.2

In Studio choose **Bake numeric source…**, open [Pigment](../examples/bake/Pigment.rgb) for a Grade grid or [Spool](../examples/bake/Spool.rgb) for a 17-point path, review the source and target, then choose **Allow this computation once**. Inspect the result before opening it as an editable draft. The same examples work from the kit root with the CLI.

```sh
craft-ext bake examples/bake/Pigment.rgb --allow-generated-grid --id studio.example.pigment
craft-ext bake examples/bake/Spool.rgb --allow-generated-curve beacon --id studio.example.spool
```

Pigment rotates colors around the neutral axis. Change the five harmonics or either angle gain to alter the tint across brightness bands. Spool spirals inward. Halve its phase multiplier for a single turn. Both are original synthetic examples. Fine detail can disappear between samples.

## Bake a custom 3×3 filter

Review the formula first. In the CLI, grant one computation with `--allow-generated-kernel`. Press Enter in an interactive terminal to cancel. Each command writes an editable Grade recipe with Amount, Gain and Lift controls. Review the recipe before packing it. Baking alone installs nothing.

```sh
craft-ext bake examples/bake/Feather.rgb --allow-generated-kernel --id studio.example.feather
craft-ext bake examples/bake/Chisel.rgb --allow-generated-kernel --id studio.example.chisel
```

The worker generates nine positions in row order. Input `r` runs from left to right and `g` from top to bottom, each taking 0, 0.5 and 1. Input `b` starts at zero. The center is (0.5, 0.5). Save the coordinates in local names before overwriting them.

Each output triple encodes one signed weight as `(r - g) * (1 + 15 * b)`. Leave blue at zero for weights between −1 and 1. For example, a center output of (1, 0, 1/15) doubles the center pixel. Every channel must stay in [0, 1]. The sum of absolute weights must be positive and at most 16. There is no automatic normalization. Make the signed weights sum to one to preserve uniform colors at the default controls.

[Feather](../examples/bake/Feather.rgb) softens detail with a separable tent. [Chisel](../examples/bake/Chisel.rgb) subtracts half of each horizontal neighbor from twice the center. Change the two coordinate tests in Chisel to sharpen vertically. Both formulas are original examples. Only the nine weights and ordinary Grade settings and controls enter the recipe. The editor applies the filter to RGB with repeated edge pixels and preserves alpha.

## Bake two to four filters from one formula

Review the source, then grant the exact stage count in the CLI. These original examples use two different ways to vary a kernel. [CrossGrain](../examples/bake/CrossGrain.rgb) branches to smooth vertically and then sharpen horizontally. [TurningBlur](../examples/bake/TurningBlur.rgb) rotates the sampling direction by 45° per stage with four stages. Try three stages to change the spacing.

```sh
craft-ext bake examples/bake/CrossGrain.rgb --allow-generated-kernel-stack 2 --id studio.example.crossgrain
craft-ext bake examples/bake/TurningBlur.rgb --allow-generated-kernel-stack 4 --id studio.example.turning
# Inspect the JSON before packaging.
craft-ext pack studio.example.crossgrain.json
craft-ext pack studio.example.turning.json
```

Each stage receives the same nine positions. Input `b` is the zero-based stage index divided by the final index, so three stages receive 0, 0.5 and 1. Save it before setting output `b`, which still controls weight scale. The formula runs afresh for each tap. In the editor the filters run in order, each reading the previous image with repeated edges. Each stage has its own Amount, Gain and Lift. The resulting `.craftplugin` contains the sampled kernels and ordinary recipe controls.

One snapshot, worker, cancellation and deadline cover the whole stack. The per-sample assignment bound times the stage count must fit 512, allowing at most 256, 170 or 128 assignments respectively. Each stage must pass the single-kernel checks. At the authored defaults, take the sum of absolute weights for each stage. Both the running sum and running product of these norms must stay at or below 16. A failed stage discards the whole result. Press Enter in an interactive terminal to cancel.

## Write a program

```text
craft.rgb.2
# Lift the shadows with two successive adjustments.
let light = (r + g + b) / 3
if light < 0.5
    repeat 2 i
        let gain = 0.15 / (i + 1)
        r = r + gain * (1 - r)
        g = g + gain * (1 - g)
    end
else
    b = sqrt(b)
end
```

Each sample starts fresh. Grid inputs are normalized red, green and blue on a 17 × 17 × 17 lattice. Curve inputs all start at the same time from 0 through 1 in steps of 1/16. The final `r`, `g`, `b` supply the three outputs. Every output must be in [0, 1]. A nonfinite intermediate or invalid sample rejects the entire bake.

- Use one statement per line, spaces after keywords and `#` for comments. Declare with `let`, then assign by name. Names begin with a letter and contain up to 32 ASCII letters, digits or underscores. Names are case sensitive. Blocks can update outer names. Local declarations disappear at block exit and cannot shadow existing names.
- `repeat N i` runs a nonempty body a literal 1–64 times. Each iteration sets the local counter to 0, 1, …, N−1. Assigning to the counter cannot change the trip count. `if` runs its body for nonzero values, with an optional `else` for zero. Only the selected arm runs. Close each block with `end`.
- Use decimal literals up to 64 in magnitude and parentheses. From highest to lowest precedence use unary minus, then `* / %`, then `+ -`, then `< <= > >= == !=`. Binary operators associate left. Comparisons return 1 or 0. Arithmetic uses single precision. Transcendental functions may vary slightly across systems.
- One argument functions are `abs floor ceil round sqrt sin cos exp log fract sat`. Angles use radians, log is natural, rounding ties go to even, fract subtracts the floor and sat clamps to [0, 1]. Two argument functions are `min max pow hypot atan2`, as in `atan2(y, x)`.

## Reuse values in a local array

[MidTone](../examples/bake/MidTone.rgb) copies the three channels into an array and swaps adjacent values in two passes. It pulls each original channel halfway toward the middle value. For example, (1, 0, 0.25) becomes (0.625, 0.125, 0.25). Set `mix` to 1 for grayscale based on the median, or 0 to recover the input.

```sh
craft-ext bake examples/bake/MidTone.rgb --allow-generated-grid --id studio.example.midtone
```

Declare a fixed length with a positive integer literal. Each declaration starts every element at zero, including on each loop iteration. Declare the array outside a loop to retain writes across iterations. Here the counter chooses a different element on each pass.

```text
craft.rgb.2
let taps[3]
repeat 3 i
    taps[i] = r * (i + 1) / 3
end
r = taps[round(g * 2)]
```

Read or write one element at a time. The index expression must evaluate to a finite whole number from zero through length minus one. An executed invalid access rejects the entire bake. There is no implicit rounding or wrapping. Guard optional accesses with `if`. Each sample has its own storage.

## Limits and permission

Use at most 8192 ASCII bytes, 32 live scalar slots including inputs, counters and one slot per array element (at most 29 elements after the three inputs), eight block levels and 64 steps per expression. The expression parser allows 16 nested descents including parentheses, function arguments, unary minus and right operands. Split complex expressions with `let`.

The review count is an upper bound of 512 scalar assignments per sample. Each literal, variable read, operator or function produces one temporary result. The last result supplies the destination. An array declaration costs its length. A read costs the index expression plus one step. A write costs the index and value expressions plus one step. MidTone costs at most 123 steps per sample. Tests count their expression plus the larger arm. Repeats count one counter assignment plus the body per iteration. Existing `craft.rgb.1` files retain their 96-assignment limit. The separate experimental tile example accepts version 1 only.

Each grant covers one source snapshot and target. The isolated worker receives only numeric source and generates its own inputs. No document, file or network operations, native loading or guest modules are available to formulas. Missing OS confinement, cancellation or exceeding the five-second parent deadline yields no draft. The package carries sampled data only.
