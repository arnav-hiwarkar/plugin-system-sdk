use sha2::{Digest, Sha256};
use std::fmt::Write;

const BUDGET: usize = 16 * 1024 * 1024;
const WHITE: [f32; 4] = [1.; 4];
const CLEAR: [f32; 4] = [0.; 4];

pub(crate) fn verify() -> Result<(), String> {
    let mut expected = include_str!("glow-a.sha256").split_inclusive('\n');
    let mut check = |id: &str, n: usize, source: &[[f32; 4]], strength: f32, half: bool| -> Result<(), String> {
        let pixels = craft_glow_host::render(n, n, source, strength, half, BUDGET).map_err(|_| format!("Glow refused {id}"))?;
        let side = if half { n / 2 } else { n };
        if pixels.len() != side * side {
            return Err(format!("Wrong Glow output size for {id}"));
        }
        let mut hash = Sha256::new();
        for pixel in pixels {
            for lane in pixel {
                hash.update(lane.to_le_bytes());
            }
        }
        let mut line = String::new();
        for byte in hash.finalize() {
            write!(line, "{byte:02x}").map_err(|_| "Cannot encode Glow digest")?;
        }
        if expected.next() != Some(format!("{line}  {id}\n").as_str()) {
            return Err(format!("Glow output mismatch for {id}"));
        }
        Ok(())
    };
    let mut frame = vec![CLEAR; 161 * 161];
    let center = 80 * 161 + 80;
    frame[center] = WHITE;
    frame[center + 1] = [0.5, 0., 0., 1.];
    check("ZF", 161, &frame, 0., false)?;
    frame[center + 1][3] = 0.;
    if craft_glow_host::render(161, 161, &frame, 0., false, BUDGET).is_ok() {
        return Err("Glow accepted invalid clear input at zero strength".into());
    }
    let mut parent = vec![CLEAR; 162 * 162];
    parent[80 * 162 + 80] = WHITE;
    check("ZH", 162, &parent, 0., true)?;
    let checker: Vec<_> = (0..64).map(|i| if (i / 8 + i % 8) % 2 == 0 { WHITE } else { [0., 0., 0., 1.] }).collect();
    check("CH", 8, &checker, 1., true)?;
    frame[center + 1] = CLEAR;
    for (id, v) in [("T", 0.8), ("T-low", 0.5)] {
        frame[center] = [v, v, v, 1.];
        check(id, 161, &frame, 1., false)?;
    }
    frame[center] = CLEAR;
    for (id, pixel, gain) in [("IF", WHITE, 1.), ("IF-half-gain", WHITE, 0.5), ("IF-R", [1., 0.5, 0., 1.], 1.), ("IF-G", [0.5, 1., 0., 1.], 1.)] {
        frame[center - 1] = pixel;
        check(id, 161, &frame, gain, false)?;
    }
    check("IH", 162, &parent, 1., true)?;
    frame.fill(WHITE);
    check("W", 161, &frame, 1., false)?;
    frame[161..].fill(CLEAR);
    check("S", 161, &frame, 1., false)?;
    if expected.next().is_some() {
        return Err("Unexpected Glow oracle data".into());
    }
    Ok(())
}
