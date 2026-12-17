//! Additive layout guides in native document pixels. The host owns target selection.
use serde::{Deserialize, Serialize};

pub const MAX_EXISTING: usize = 16_000;
pub const MAX_CANDIDATES: usize = 16_000;
const MAX_SIDE: u32 = 300_000;
const EPS: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guides {
    pub columns: u16,
    pub rows: u16,
    pub column_gutter_px: f64,
    pub row_gutter_px: f64,
    pub margins_px: Margins,
    pub baseline: Option<Baseline>,
    /// Inset on each side as a percentage of the full target extent on that axis.
    pub action_safe_percent: Option<f64>,
    pub title_safe_percent: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Margins {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    /// Distance below the top margin.
    pub offset_px: f64,
    pub step_px: f64,
}

/// Document-space edges, before margins. Right and bottom can equal the canvas extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Positions {
    pub vertical: Vec<f64>,
    pub horizontal: Vec<f64>,
}

impl Guides {
    pub fn validate(&self) -> Result<(), &'static str> {
        let range = 0.0..=f64::from(MAX_SIDE);
        let m = self.margins_px;
        if ![m.left, m.right, m.top, m.bottom].iter().all(|x| range.contains(x)) {
            return Err("Margins must be finite and within 0 to 300000 px.");
        }
        for (count, gap) in [(self.columns, self.column_gutter_px), (self.rows, self.row_gutter_px)] {
            if count > 1000 {
                return Err("Use at most 1000 rows or columns.");
            }
            if !range.contains(&gap) || (gap != 0.0 && count < 2) {
                return Err("A gutter requires at least two tracks and a width within 0 to 300000 px.");
            }
        }
        if let Some(b) = self.baseline {
            if !range.contains(&b.offset_px) || !(EPS..=f64::from(MAX_SIDE)).contains(&b.step_px) {
                return Err("Use a baseline offset of 0 to 300000 px and step of 0.01 to 300000 px.");
            }
        }
        for inset in [self.action_safe_percent, self.title_safe_percent].into_iter().flatten() {
            if !(0.0..50.0).contains(&inset) {
                return Err("Safe insets must be at least zero and below 50 percent.");
            }
        }
        if matches!((self.action_safe_percent,self.title_safe_percent),(Some(a),Some(t)) if t < a) {
            return Err("Keep the title safe zone inside the action safe zone.");
        }
        if self.columns == 0
            && self.rows == 0
            && m == Margins::default()
            && self.baseline.is_none()
            && self.action_safe_percent.is_none()
            && self.title_safe_percent.is_none()
        {
            return Err("Choose a grid, margins, baseline or safe zone.");
        }
        Ok(())
    }

    /// Return sorted additions only. An empty result means the layout is already present.
    pub fn plan(
        &self,
        width: u32,
        height: u32,
        selection: Option<Bounds>,
        existing: &Positions,
        mut stopped: impl FnMut() -> bool,
    ) -> Result<Positions, &'static str> {
        check(&mut stopped)?;
        self.validate()?;
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err("Canvas dimensions must be within 1 to 300000 px.");
        }
        if existing.vertical.len().saturating_add(existing.horizontal.len()) > MAX_EXISTING {
            return Err("Too many existing guides to compare.");
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let r = selection.unwrap_or(Bounds { left: 0.0, top: 0.0, right: w, bottom: h });
        if !(0.0 <= r.left && r.left < r.right && r.right <= w && 0.0 <= r.top && r.top < r.bottom && r.bottom <= h) {
            return Err("Selection must have positive area inside the canvas.");
        }
        let m = self.margins_px;
        let (x0, x1, y0, y1) = (r.left + m.left, r.right - m.right, r.top + m.top, r.bottom - m.bottom);
        if x0 >= x1 || y0 >= y1 {
            return Err("Margins leave no space inside the target.");
        }
        let mut out = Positions::default();
        let x = &mut out.vertical;
        let y = &mut out.horizontal;
        if m != Margins::default() {
            x.extend([x0, x1]);
            y.extend([y0, y1]);
        }
        for inset in [self.action_safe_percent, self.title_safe_percent].into_iter().flatten() {
            let dx = (r.right - r.left) * inset / 100.0;
            let dy = (r.bottom - r.top) * inset / 100.0;
            x.extend([r.left + dx, r.right - dx]);
            y.extend([r.top + dy, r.bottom - dy]);
        }
        tracks(x, x0, x1, self.columns, self.column_gutter_px, &mut stopped)?;
        tracks(y, y0, y1, self.rows, self.row_gutter_px, &mut stopped)?;
        if let Some(b) = self.baseline {
            let first = y0 + b.offset_px;
            if first > y1 {
                return Err("First baseline falls below the bottom margin.");
            }
            // Index from the origin to avoid accumulated rounding and non-progress.
            for i in 0..=MAX_CANDIDATES {
                check(&mut stopped)?;
                let at = first + i as f64 * b.step_px;
                if at > y1 {
                    break;
                }
                if x.len() + y.len() >= MAX_CANDIDATES {
                    return Err("Layout exceeds 16000 candidate edges. Increase the baseline step.");
                }
                y.push(at);
            }
        }
        additions(x, &existing.vertical, &mut stopped)?;
        additions(y, &existing.horizontal, &mut stopped)?;
        check(&mut stopped)?;
        Ok(out)
    }
}

fn check(stopped: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if stopped() { Err("Guide layout cancelled.") } else { Ok(()) }
}

fn tracks(out: &mut Vec<f64>, start: f64, end: f64, count: u16, gap: f64, stopped: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if count == 0 {
        return Ok(());
    }
    let size = (end - start - gap * f64::from(count - 1)) / f64::from(count);
    if size <= 0.0 {
        return Err("Gutters leave no room for tracks.");
    }
    for i in 0..count {
        check(stopped)?;
        let a = start + f64::from(i) * (size + gap);
        out.extend([a, if i + 1 == count { end } else { a + size }]);
    }
    Ok(())
}

// Compare against all originals before coalescing new edges. An edge suppressed by
// an original must not suppress another edge outside that original's tolerance.
fn additions(edges: &mut Vec<f64>, existing: &[f64], stopped: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    check(stopped)?;
    if existing.iter().any(|v| !v.is_finite()) {
        return Err("Existing guide position must be finite.");
    }
    let mut old = existing.to_vec();
    old.sort_unstable_by(f64::total_cmp);
    edges.sort_unstable_by(f64::total_cmp);
    let mut cursor = 0;
    let mut kept = 0;
    for i in 0..edges.len() {
        check(stopped)?;
        let value = edges[i];
        while cursor < old.len() && value - old[cursor] >= EPS {
            cursor += 1;
        }
        if old.get(cursor).is_some_and(|v| (value - v).abs() < EPS) || (kept > 0 && value - edges[kept - 1] < EPS) {
            continue;
        }
        edges[kept] = value;
        kept += 1;
    }
    edges.truncate(kept);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Guides {
        Guides {
            columns: 2,
            rows: 2,
            column_gutter_px: 0.0,
            row_gutter_px: 0.0,
            margins_px: Margins::default(),
            baseline: None,
            action_safe_percent: None,
            title_safe_percent: None,
        }
    }

    #[test]
    fn selection_grid_gaps_baselines_and_safe_zones_share_edges() {
        let layout = Guides {
            column_gutter_px: 10.0,
            row_gutter_px: 4.0,
            margins_px: Margins { left: 10.0, right: 10.0, top: 5.0, bottom: 5.0 },
            baseline: Some(Baseline { offset_px: 0.0, step_px: 20.0 }),
            action_safe_percent: Some(5.0),
            title_safe_percent: Some(10.0),
            ..grid()
        };
        let target = Some(Bounds { left: 20.0, top: 10.0, right: 120.0, bottom: 60.0 });
        let p = layout.plan(150, 80, target, &Positions::default(), || false).unwrap();
        assert_eq!(p.vertical, [25., 30., 65., 75., 110., 115.]);
        assert_eq!(p.horizontal, [12.5, 15., 33., 35., 37., 55., 57.5]);
        assert_eq!(layout.plan(150, 80, target, &p, || false).unwrap(), Positions::default());
    }

    #[test]
    fn native_positions_win_only_on_their_axis() {
        let old = Positions { vertical: vec![50.009, -2., 0.01, 50.009], horizontal: vec![100.] };
        let p = grid().plan(100, 100, None, &old, || false).unwrap();
        assert_eq!(p.vertical, [0., 100.]);
        assert_eq!(p.horizontal, [0., 50.]);
        assert_eq!(old.vertical, [50.009, -2., 0.01, 50.009]);
        let mut edges = vec![0.015, 0.009];
        additions(&mut edges, &[0.0], &mut || false).unwrap();
        assert_eq!(edges, [0.015]);
    }

    #[test]
    fn malformed_or_unusable_inputs_fail() {
        let old = Positions::default();
        let run = |g: Guides| g.plan(100, 80, None, &old, || false);
        assert!(run(Guides { rows: 1001, ..grid() }).is_err());
        assert!(run(Guides { column_gutter_px: 100., ..grid() }).is_err());
        assert!(run(Guides { action_safe_percent: Some(f64::NAN), ..grid() }).is_err());
        assert!(run(Guides { margins_px: Margins { top: 80., ..Margins::default() }, ..grid() }).is_err());
        assert!(run(Guides { baseline: Some(Baseline { offset_px: 0., step_px: 0. }), ..grid() }).is_err());
        let outside = Bounds { left: 0., top: 0., right: 101., bottom: 50. };
        assert!(grid().plan(100, 80, Some(outside), &old, || false).is_err());
        for vertical in [vec![f64::INFINITY], vec![0.; MAX_EXISTING + 1]] {
            assert!(grid().plan(100, 80, None, &Positions { vertical, horizontal: vec![] }, || false).is_err());
        }
    }

    #[test]
    fn budget_includes_duplicates_and_final_handoff_can_cancel() {
        let g = Guides { columns: 0, rows: 0, baseline: Some(Baseline { offset_px: 0., step_px: 1. }), ..grid() };
        let old = Positions::default();
        assert_eq!(g.plan(1, 15999, None, &old, || false).unwrap().horizontal.len(), MAX_CANDIDATES);
        assert!(g.plan(1, 16000, None, &old, || false).is_err());
        assert!(Guides { columns: 2, ..g.clone() }.plan(1, 15996, None, &old, || false).is_err());
        let mut calls = 0;
        g.plan(1, 100, None, &old, || {
            calls += 1;
            false
        })
        .unwrap();
        for at in [1, 50, calls] {
            let mut i = 0;
            assert_eq!(
                g.plan(1, 100, None, &old, || {
                    i += 1;
                    i == at
                }),
                Err("Guide layout cancelled.")
            );
        }
    }
}
