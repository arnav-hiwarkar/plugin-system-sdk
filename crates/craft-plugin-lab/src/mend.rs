#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    TooMuchDamage,
    NoDonor(usize),
}

pub fn repair(width: usize, scan: &[[u8; 3]], damage: &[bool], selection: &[bool]) -> Result<Vec<[u8; 3]>, Refusal> {
    if !(3..=1024).contains(&width)
        || !scan.len().is_multiple_of(width)
        || !(3..=1024).contains(&(scan.len() / width))
        || scan.len() != damage.len()
        || scan.len() != selection.len()
    {
        return Err(Refusal::Layout);
    }
    let targets = || (0..scan.len()).filter(|&i| damage[i] && selection[i]);
    if targets().take(4097).count() > 4096 {
        return Err(Refusal::TooMuchDamage);
    }
    let height = scan.len() / width;
    let mut out = scan.to_vec();
    for i in targets() {
        let (x, y) = (i % width, i / width);
        let mut context = Vec::with_capacity(8);
        for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for col in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                let j = row * width + col;
                if !damage[j] {
                    context.push(j);
                }
            }
        }
        if context.len() < 3 {
            return Err(Refusal::NoDonor(i));
        }
        let mut best = None;
        for row in y.saturating_sub(8).max(1)..=(y + 8).min(height - 2) {
            for col in x.saturating_sub(8).max(1)..=(x + 8).min(width - 2) {
                let donor = row * width + col;
                if (donor - width..=donor + width).step_by(width).any(|j| damage[j - 1..=j + 1].contains(&true)) {
                    continue;
                }
                let mut error = 0u32;
                for &j in &context {
                    let p = scan[donor + j - i];
                    for (a, b) in p.into_iter().zip(scan[j]) {
                        error += u32::from(a.abs_diff(b)).pow(2);
                    }
                }
                let score = (error, x.abs_diff(col).pow(2) + y.abs_diff(row).pow(2), donor);
                best = Some(best.map_or(score, |old| score.min(old)));
            }
        }
        let (_, _, donor) = best.ok_or(Refusal::NoDonor(i))?;
        out[i] = scan[donor];
    }
    Ok(out)
}
