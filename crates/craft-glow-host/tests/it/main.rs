use craft_glow_host::{Refusal, render, render_cancellable};
use std::cell::Cell;

const WHITE: [f32; 4] = [1.0; 4];
const CLEAR: [f32; 4] = [0.0; 4];

#[test]
fn bypass_preserves_words_after_validation() {
    let p = [-0.0, -2.0, 3.0, 0.25];
    assert_eq!(render(1, 1, &[p], 0.0, false, 32).unwrap()[0].map(f32::to_bits), p.map(f32::to_bits));
    for bad in [[1.0, 0.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.1]] {
        assert_eq!(render(2, 1, &[p, bad], 0.0, false, 64), Err(Refusal::InvalidPixel));
    }
    assert_eq!(render(1, 1, &[WHITE], f32::NAN, false, 1024), Err(Refusal::Strength));
    assert_eq!(render(1, 1, &[WHITE], 1.0, true, 1024), Err(Refusal::OddHalf));
    assert_eq!(render(2, 1, &[WHITE], 1.0, false, 1024), Err(Refusal::Layout));
    assert_eq!(render(usize::MAX, 2, &[], 1.0, false, 1024), Err(Refusal::Overflow));
    assert_eq!(render(1, 1, &[[f32::MAX, 0.0, 0.0, 0.25]], 1.0, false, 1024), Err(Refusal::Arithmetic));
}

#[test]
fn half_admits_exact_budget_and_reduces_before_bright() {
    let source = [WHITE, CLEAR, CLEAR, CLEAR];
    assert_eq!(render(2, 2, &source, 0.0, true, 80).unwrap(), [[0.25; 4]]);
    assert_eq!(render(2, 2, &source, 1.0, true, 407), Err(Refusal::OverBudget { needed: 408, limit: 407 }));
    assert_eq!(render(2, 2, &source, 1.0, true, 408).unwrap()[0].map(f32::to_bits), [0x3e802463, 0x3e802463, 0x3e802463, 0x3e801b4a]);
    let black = [0.0, 0.0, 0.0, 1.0];
    assert_eq!(render(2, 2, &[WHITE, black, black, WHITE], 1.0, true, 408).unwrap(), [[0.5, 0.5, 0.5, 1.0]]);
}

#[test]
fn bright_and_halo_use_separate_strength_rules() {
    let neighbour = |p, gain| render(2, 1, &[p, CLEAR], gain, false, 680).unwrap()[1].map(f32::to_bits);
    assert_eq!(neighbour([0.8, 0.8, 0.8, 1.0], 1.0), [0x3968c1a0, 0x3968c1a0, 0x3968c1a0, 0x39917904]);
    assert_eq!(neighbour([1.0, 0.5, 0.0, 1.0], 1.0), [0; 4]);
    assert_eq!(neighbour([0.5, 1.0, 0.0, 1.0], 1.0), [0x39117904, 0x39917904, 0, 0x39917904]);
    assert_eq!(neighbour(WHITE, 0.5), [0x39117904, 0x39117904, 0x39117904, 0x39917904]);
}

#[test]
fn raw_horizontal_coverage_survives_until_vertical_completion() {
    let mut source = vec![WHITE; 145 * 145];
    let center = 72 * 145 + 72;
    let run = |s: &[[f32; 4]]| render(145, 145, s, 1.0, false, 2_000_000).unwrap()[center].map(f32::to_bits);
    assert_eq!(run(&source), [0x40000001, 0x40000001, 0x40000001, 0x3f800000]);
    source[145..].fill(CLEAR);
    assert_eq!(run(&source), [0x39421e96; 4]);
}

#[test]
fn cancellation_drops_incomplete_work() {
    let polls = Cell::new(0);
    let result = render_cancellable(32, 32, &[WHITE; 1024], 1.0, false, 100_000, || {
        polls.set(polls.get() + 1);
        polls.get() > 5
    });
    assert_eq!(result, Err(Refusal::Cancelled));
}

#[test]
fn reduction_folds_in_row_order_and_blackens_underflowed_coverage() {
    let source = [1e20, 4.0, -1e20, 8.0].map(|r| [r, 0.0, 0.0, 1.0]);
    assert_eq!(render(2, 2, &source, 0.0, true, 80).unwrap(), [[2.0, 0.0, 0.0, 1.0]]);
    let tiny = [1.0, 0.0, 0.0, f32::from_bits(1)];
    assert_eq!(render(2, 2, &[tiny; 4], 0.0, true, 80).unwrap(), [CLEAR]);
    assert_eq!(render(1, 1, &[tiny], 0.0, false, 31), Err(Refusal::OverBudget { needed: 32, limit: 31 }));
}

#[test]
fn rolling_rows_keep_only_the_current_support_and_preserve_edges() {
    for half in [false, true] {
        let stride = 3;
        let scale = if half { 2 } else { 1 };
        let rows = if half { 73 } else { 145 };
        let (width, height) = (stride * scale, (2 * rows + 1) * scale);
        let mut pixels = vec![CLEAR; width * height];
        let m = width * height / (scale * scale);
        let needed = (pixels.len() + m * (1 + usize::from(half)) + rows * stride) * 16 + (rows + 1) * 4;
        assert_eq!(render(width, height, &pixels, 1.0, half, needed - 1), Err(Refusal::OverBudget { needed, limit: needed - 1 }));
        let center = rows * scale * width;
        pixels[center..center + width * scale].fill(WHITE);
        let tall = render(width, height, &pixels, 1.0, half, needed).unwrap();
        let offset = rows - rows / 2;
        let crop = &pixels[offset * scale * width..(offset + rows) * scale * width];
        let short = render(width, rows * scale, crop, 1.0, half, needed).unwrap();
        assert_eq!(&tall[offset * stride..(offset + rows) * stride], short);
        assert!(tall[..offset * stride].iter().chain(&tall[(offset + rows) * stride..]).all(|p| *p == CLEAR));
    }
}
