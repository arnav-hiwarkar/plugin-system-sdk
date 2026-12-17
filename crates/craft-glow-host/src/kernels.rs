use super::{Pixel, Refusal, check, reserve, validate};

fn logical(mut p: Pixel) -> Pixel {
    if p[3] == 0.0 {
        return [0.0; 4];
    }
    for v in &mut p {
        if *v == 0.0 {
            *v = 0.0;
        }
    }
    p
}

fn add(sum: &mut Pixel, p: Pixel, weight: f32) {
    for (lane, sample) in sum.iter_mut().zip(p) {
        *lane += weight * sample;
    }
}

pub(super) fn reduce(source: &[Pixel], width: usize, cancel: &impl Fn() -> bool) -> Result<Vec<Pixel>, Refusal> {
    let mut out = reserve(source.len() / 4)?;
    for pair in source.chunks_exact(2 * width) {
        let (top, bottom) = pair.split_at(width);
        for (a, b) in top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0) {
            if out.len().is_multiple_of(1024) {
                check(cancel)?;
            }
            let mut sum = [0.0; 4];
            for &p in a.iter().chain(b) {
                add(&mut sum, p, 0.25);
            }
            if !sum.into_iter().all(f32::is_finite) {
                return Err(Refusal::Arithmetic);
            }
            let p = logical(sum);
            validate(p)?;
            out.push(p);
        }
    }
    Ok(out)
}

fn bright([r, g, b, a]: Pixel) -> Result<Pixel, Refusal> {
    if a == 0.0 {
        return Ok([0.0; 4]);
    }
    let y = 0.0 + 0.2126 * (r / a) + 0.7152 * (g / a) + 0.0722 * (b / a);
    if !y.is_finite() {
        return Err(Refusal::Arithmetic);
    }
    Ok(if y >= 0.8 { logical([r, g, b, a]) } else { [0.0; 4] })
}

fn exp_negative(x: f32) -> Result<f32, Refusal> {
    let mut term = 1.0;
    let mut sum = 1.0;
    for i in 1..=48 {
        term = term * f64::from(x) / f64::from(i);
        sum += term;
    }
    let low = ((1.0_f64 - 1e-13) / sum) as f32;
    let high = ((1.0_f64 + 1e-13) / sum) as f32;
    if low != high {
        return Err(Refusal::Arithmetic);
    }
    Ok(low)
}

struct Kernel<const N: usize> {
    weights: [f32; N],
    horizontal: f32,
    vertical: f32,
}

fn taps<const N: usize>() -> Result<Kernel<N>, Refusal> {
    let radius = N / 2;
    let sigma = (radius / 3) as f32;
    let mut weights = [0.0; N];
    let mut denominator = 0.0;
    for (i, slot) in weights.iter_mut().enumerate() {
        let d = i.abs_diff(radius);
        let w = exp_negative((d * d) as f32 / ((2.0 * sigma) * sigma))?;
        denominator += w;
        *slot = w;
    }
    for w in &mut weights {
        *w /= denominator;
    }
    let horizontal = weights.iter().fold(0.0, |s, w| s + w);
    let vertical = weights.iter().fold(0.0, |s, w| s + w * horizontal);
    Ok(Kernel { weights, horizontal, vertical })
}

fn checked(sum: Pixel, ceiling: f32) -> Result<Pixel, Refusal> {
    if !sum.into_iter().all(f32::is_finite) || !(0.0..=ceiling).contains(&sum[3]) {
        return Err(Refusal::Arithmetic);
    }
    Ok(sum)
}

pub(super) fn filter(input: &[Pixel], width: usize, half: bool, gain: f32, cancel: &impl Fn() -> bool) -> Result<Vec<Pixel>, Refusal> {
    use std::sync::OnceLock;
    static FULL: OnceLock<Result<Kernel<145>, Refusal>> = OnceLock::new();
    static HALF: OnceLock<Result<Kernel<73>, Refusal>> = OnceLock::new();
    let (weights, hmax, vmax) = if half {
        let k = HALF.get_or_init(taps).as_ref().map_err(|_| Refusal::Arithmetic)?;
        (k.weights.as_slice(), k.horizontal, k.vertical)
    } else {
        let k = FULL.get_or_init(taps).as_ref().map_err(|_| Refusal::Arithmetic)?;
        (k.weights.as_slice(), k.horizontal, k.vertical)
    };
    let radius = weights.len() / 2;
    let height = input.len() / width;
    let rows = height.min(weights.len());
    let mut output = reserve(input.len())?;
    let mut horizontal = reserve(rows * width)?;
    let mut next = 0;
    for y in 0..height {
        let bottom = height.min(y + radius + 1);
        while next < bottom {
            let base = next * width;
            for block in input[base..base + width].chunks(1024) {
                check(cancel)?;
                for &p in block {
                    output.push(bright(p)?);
                }
            }
            let row = &output[base..base + width];
            let slot = (next % rows) * width;
            for x in 0..width {
                if x.is_multiple_of(256) {
                    check(cancel)?;
                }
                let mut sum = [0.0; 4];
                let start = x.saturating_sub(radius);
                let taps = &weights[radius.saturating_sub(x)..];
                for (&p, &w) in row[start..].iter().zip(taps) {
                    add(&mut sum, p, w);
                }
                let pixel = checked(sum, hmax)?;
                if next < rows {
                    horizontal.push(pixel);
                } else {
                    horizontal[slot + x] = pixel;
                }
            }
            next += 1;
        }
        let top = y.saturating_sub(radius);
        let taps = &weights[radius.saturating_sub(y)..];
        let base = y * width;
        for (block, strip) in output[base..base + width].chunks_mut(256).enumerate() {
            check(cancel)?;
            let x = block * 256;
            strip.fill([0.0; 4]);
            for (row, &w) in (top..bottom).zip(taps) {
                let slot = (row % rows) * width + x;
                let count = strip.len();
                for (sum, &p) in strip.iter_mut().zip(&horizontal[slot..slot + count]) {
                    add(sum, p, w);
                }
            }
            for (dest, src) in strip.iter_mut().zip(&input[base + x..]) {
                let mut blur = checked(*dest, vmax)?;
                blur[3] = blur[3].min(1.0);
                let [r, g, b, a] = logical(blur);
                *dest = logical([src[0] + gain * r, src[1] + gain * g, src[2] + gain * b, src[3] + (1.0 - src[3]) * a]);
            }
        }
    }
    Ok(output)
}
