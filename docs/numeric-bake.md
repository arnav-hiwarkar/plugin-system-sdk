# Bake a formula with craft.rgb.2

In Studio choose **Bake numeric source…**, open [Pigment](../examples/bake/Pigment.rgb) for a Grade grid or [Spool](../examples/bake/Spool.rgb) for a 17-point path, review the source and target, then choose **Allow this computation once**. Inspect the result before opening it as an editable draft. The same examples work from the kit root with the CLI.

```sh
craft-ext bake examples/bake/Pigment.rgb --allow-generated-grid --id studio.example.pigment
craft-ext bake examples/bake/Spool.rgb --allow-generated-curve beacon --id studio.example.spool
```

Pigment rotates colors around the neutral axis. Change the five harmonics or either angle gain to alter the tint across brightness bands. Spool spirals inward. Halve its phase multiplier for a single turn. Both are original synthetic examples. Fine detail can disappear between samples.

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

## Limits and permission

Use at most 8192 ASCII bytes, 32 live names including inputs and counters, eight block levels and 64 steps per expression. The expression parser allows 16 nested descents including parentheses, function arguments, unary minus and right operands. Split complex expressions with `let`.

The review count is an upper bound of 512 scalar assignments per sample. Each literal, variable read, operator or function produces one temporary result. The last result supplies the destination. Tests count their expression plus the larger arm. Repeats count one counter assignment plus the body per iteration. Existing `craft.rgb.1` files retain their 96-assignment limit. The separate experimental tile example accepts version 1 only.

Each grant covers one source snapshot and target. The isolated worker receives only numeric source and generates its own inputs. No document, file or network operations, native loading or guest modules are available to formulas. Missing OS confinement, cancellation or exceeding the five-second parent deadline yields no draft. The package carries sampled data only.
