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
        for (a, b) in top.chunks_exact(2).zip(bottom.chunks_exact(2)) {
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

fn taps(radius: usize) -> Result<Vec<f32>, Refusal> {
    let sigma = (radius / 3) as f32;
    let mut weights = reserve(2 * radius + 1)?;
    let mut denominator = 0.0;
    for i in 0..=2 * radius {
        let d = i.abs_diff(radius);
        let w = exp_negative((d * d) as f32 / ((2.0 * sigma) * sigma))?;
        denominator += w;
        weights.push(w);
    }
    for w in &mut weights {
        *w /= denominator;
    }
    Ok(weights)
}

fn convolve(line: &[Pixel], pos: usize, stride: usize, weights: &[f32], ceiling: f32) -> Result<Pixel, Refusal> {
    let mut sum = [0.0; 4];
    let radius = weights.len() / 2;
    let start = radius.saturating_sub(pos);
    let mut index = pos.saturating_sub(radius) * stride;
    for &weight in &weights[start..] {
        let Some(&p) = line.get(index) else { break };
        add(&mut sum, p, weight);
        index += stride;
    }
    if !sum.into_iter().all(f32::is_finite) || !(0.0..=ceiling).contains(&sum[3]) {
        return Err(Refusal::Arithmetic);
    }
    Ok(sum)
}

pub(super) fn filter(input: &[Pixel], width: usize, radius: usize, gain: f32, cancel: &impl Fn() -> bool) -> Result<Vec<Pixel>, Refusal> {
    let weights = taps(radius)?;
    let hmax = weights.iter().fold(0.0, |s, w| s + w);
    let vmax = weights.iter().fold(0.0, |s, w| s + w * hmax);
    let mut output = reserve(input.len())?;
    let mut horizontal = reserve(input.len())?;
    for block in input.chunks(1024) {
        check(cancel)?;
        for &p in block {
            output.push(bright(p)?);
        }
    }
    for row in output.chunks_exact(width) {
        for x in 0..width {
            if x.is_multiple_of(256) {
                check(cancel)?;
            }
            horizontal.push(convolve(row, x, 1, &weights, hmax)?);
        }
    }
    for (i, (dest, &src)) in output.iter_mut().zip(input).enumerate() {
        if i.is_multiple_of(256) {
            check(cancel)?;
        }
        let mut blur = convolve(&horizontal[i % width..], i / width, width, &weights, vmax)?;
        blur[3] = blur[3].min(1.0);
        let [r, g, b, a] = logical(blur);
        *dest = logical([src[0] + gain * r, src[1] + gain * g, src[2] + gain * b, src[3] + (1.0 - src[3]) * a]);
    }
    Ok(output)
}
