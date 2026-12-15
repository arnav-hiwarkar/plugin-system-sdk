//! Private CPU arithmetic harness for CLI checks. No editor admission or presentation authority.

use std::fmt;
mod kernels;

type Pixel = [f32; 4];

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    OddHalf,
    Strength,
    InvalidPixel,
    Arithmetic,
    Overflow,
    OverBudget { needed: usize, limit: usize },
    Allocation,
    Cancelled,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Layout => "Expected a nonempty, tightly packed Glow source.",
            Self::OddHalf => "Half resolution requires even width and height.",
            Self::Strength => "Expected finite strength in [0,1].",
            Self::InvalidPixel => "Invalid associated Glow pixel.",
            Self::Arithmetic => "Glow arithmetic exceeded its valid range.",
            Self::Overflow => "Glow resource count overflowed.",
            Self::OverBudget { needed, limit } => return write!(f, "Glow needs {needed} bytes, limit {limit} bytes."),
            Self::Allocation => "Could not reserve Glow storage.",
            Self::Cancelled => "Glow cancelled.",
        })
    }
}
impl std::error::Error for Refusal {}

fn reserve<T>(count: usize) -> Result<Vec<T>, Refusal> {
    let mut v = Vec::new();
    v.try_reserve_exact(count).map_err(|_| Refusal::Allocation)?;
    Ok(v)
}

fn validate(p: Pixel) -> Result<(), Refusal> {
    let [r, g, b, a] = p;
    if !p.into_iter().all(f32::is_finite) || !(0.0..=1.0).contains(&a) || (a == 0.0 && [r, g, b] != [0.0; 3]) {
        return Err(Refusal::InvalidPixel);
    }
    Ok(())
}

fn check(cancel: &impl Fn() -> bool) -> Result<(), Refusal> {
    if cancel() { Err(Refusal::Cancelled) } else { Ok(()) }
}

/// Returns the complete canonical pre-finish grid. The byte offer includes the borrowed source.
/// The horizontal pass holds at most 145 full or 73 reduced rows.
/// Half requires even stored dimensions. A zero gain reserves only source and output.
/// For the fixed Gaussian arguments in [0, 4.5], the positive exponential series through
/// degree 48 has a tail below 1e-29. Fewer than 150 binary64 operations on positive terms
/// incur less than 2e-14 relative error. Both reciprocal bounds with 1e-13 margin must
/// round to the same binary32 weight.
pub fn render(width: usize, height: usize, source: &[Pixel], strength: f32, half: bool, budget_bytes: usize) -> Result<Vec<Pixel>, Refusal> {
    render_cancellable(width, height, source, strength, half, budget_bytes, || false)
}

/// Polls the caller during validation, reduction and filtering. A refusal drops all partial results.
pub fn render_cancellable(
    width: usize,
    height: usize,
    source: &[Pixel],
    strength: f32,
    half: bool,
    budget_bytes: usize,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<Pixel>, Refusal> {
    if !(0.0..=1.0).contains(&strength) {
        return Err(Refusal::Strength);
    }
    let n = width.checked_mul(height).ok_or(Refusal::Overflow)?;
    if n == 0 || source.len() != n {
        return Err(Refusal::Layout);
    }
    if half && (!width.is_multiple_of(2) || !height.is_multiple_of(2)) {
        return Err(Refusal::OddHalf);
    }
    let m = if half { n / 4 } else { n };
    let radius = if half { 36 } else { 72 };
    let stride = if half { width / 2 } else { width };
    let (extra, weights) = if strength == 0.0 {
        (0, 0)
    } else {
        let rows = (m / stride).min(2 * radius + 1);
        let ring = rows * stride;
        let extra = ring.checked_add(if half { m } else { 0 }).ok_or(Refusal::Overflow)?;
        (extra, (2 * radius + 2) * size_of::<f32>())
    };
    let needed = m
        .checked_add(extra)
        .and_then(|v| v.checked_add(n))
        .and_then(|v| v.checked_mul(size_of::<Pixel>()))
        .and_then(|v| v.checked_add(weights))
        .ok_or(Refusal::Overflow)?;
    if needed > budget_bytes {
        return Err(Refusal::OverBudget { needed, limit: budget_bytes });
    }
    for block in source.chunks(1024) {
        check(&cancelled)?;
        block.iter().copied().try_for_each(validate)?;
    }
    let mut reduced = Vec::new();
    let input = if half {
        reduced = kernels::reduce(source, width, &cancelled)?;
        reduced.as_slice()
    } else {
        source
    };
    let output = if strength > 0.0 {
        kernels::filter(input, stride, half, strength, &cancelled)?
    } else if half {
        reduced
    } else {
        let mut copy = reserve(n)?;
        for block in source.chunks(1024) {
            check(&cancelled)?;
            copy.extend_from_slice(block);
        }
        copy
    };
    for block in output.chunks(1024) {
        check(&cancelled)?;
        block.iter().copied().try_for_each(validate)?;
    }
    check(&cancelled)?;
    Ok(output)
}
