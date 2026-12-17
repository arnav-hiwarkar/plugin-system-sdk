//! Editable RGB point curves. The host supplies the mask and owns the insertion target.
use serde::{Deserialize, Serialize};

pub const MAX_POINTS: usize = 16;
pub type Point = [u8; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Master,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Self; 4] = [Self::Master, Self::Red, Self::Green, Self::Blue];
}

/// Whole input/output levels in PhotoCraft's adjustment command vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curves {
    #[serde(rename = "points")]
    pub master: Vec<Point>,
    pub red: Vec<Point>,
    pub green: Vec<Point>,
    pub blue: Vec<Point>,
}

impl Default for Curves {
    fn default() -> Self {
        let line = || vec![[0, 0], [255, 255]];
        Self { master: line(), red: line(), green: line(), blue: line() }
    }
}

fn check(points: &[Point]) -> Result<(), &'static str> {
    if !(2..=MAX_POINTS).contains(&points.len()) {
        return Err("Each curve needs 2 to 16 points.");
    }
    if points.windows(2).any(|w| w[0][0] >= w[1][0]) {
        return Err("Curve inputs must be strictly increasing.");
    }
    Ok(())
}

impl Curves {
    pub fn points(&self, channel: Channel) -> &[Point] {
        match channel {
            Channel::Master => &self.master,
            Channel::Red => &self.red,
            Channel::Green => &self.green,
            Channel::Blue => &self.blue,
        }
    }

    fn edit(&mut self, channel: Channel) -> &mut Vec<Point> {
        match channel {
            Channel::Master => &mut self.master,
            Channel::Red => &mut self.red,
            Channel::Green => &mut self.green,
            Channel::Blue => &mut self.blue,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        for channel in Channel::ALL {
            check(self.points(channel))?;
        }
        Ok(())
    }

    /// Number of stored control pairs. Host mask and compositing budgets are separate.
    pub fn cost(&self) -> usize {
        Channel::ALL.iter().map(|&c| self.points(c).len()).sum()
    }

    /// Insert at the input's sorted position and return the new zero-based index.
    pub fn insert(&mut self, channel: Channel, point: Point) -> Result<usize, &'static str> {
        self.validate()?;
        let row = self.edit(channel);
        if row.len() == MAX_POINTS {
            return Err("Curve is full.");
        }
        let Err(index) = row.binary_search_by_key(&point[0], |p| p[0]) else {
            return Err("Input already exists.");
        };
        row.insert(index, point);
        Ok(index)
    }

    /// Moving a point cannot cross a neighbour or change its index.
    pub fn set_control(&mut self, channel: Channel, index: usize, point: Point) -> Result<(), &'static str> {
        self.validate()?;
        let row = self.edit(channel);
        let old = row.get(index).copied().ok_or("Unknown curve point.")?;
        row[index] = point;
        if let Err(error) = check(row) {
            row[index] = old;
            return Err(error);
        }
        Ok(())
    }

    pub fn remove(&mut self, channel: Channel, index: usize) -> Result<Point, &'static str> {
        self.validate()?;
        let row = self.edit(channel);
        if row.len() == 2 || index >= row.len() {
            return Err("Cannot remove this curve point.");
        }
        Ok(row.remove(index))
    }

    /// Native normalized storage for one row in either host.
    pub fn normalized(&self, channel: Channel) -> Result<Vec<[f32; 2]>, &'static str> {
        self.validate()?;
        Ok(self.points(channel).iter().map(|p| p.map(unit)).collect())
    }

    /// Standalone graph samples before channel composition or masking.
    pub fn photo_samples(&self, channel: Channel) -> Result<[f32; 256], &'static str> {
        let p = self.normalized(channel)?;
        Ok(natural(&p))
    }

    /// PhotoCraft RGB U8 transfer at whole input levels, before layer blending.
    pub fn photo_lut(&self) -> Result<[[f32; 256]; 3], &'static str> {
        let master = self.photo_samples(Channel::Master)?;
        let mut rows = [[0.0; 256]; 3];
        for (row, c) in rows.iter_mut().zip([Channel::Red, Channel::Green, Channel::Blue]) {
            *row = self.photo_samples(c)?.map(|v| master[level(v)]);
        }
        Ok(rows)
    }
}

fn unit(v: u8) -> f32 {
    f32::from(v) / 255.0
}
fn level(v: f32) -> usize {
    (v * 255.0 + 0.5).floor() as usize
}

// PhotoCraft compose/adjust/tone.rs curve_samples: normalized f32 knots,
// natural boundary conditions, f64 tridiagonal solve and clamped output.
fn natural(points: &[[f32; 2]]) -> [f32; 256] {
    let last = points.len() - 1;
    let mut upper = [0.0; MAX_POINTS];
    let mut second = [0.0; MAX_POINTS];
    for i in 1..last {
        let [x0, y0] = points[i - 1].map(f64::from);
        let [x, y] = points[i].map(f64::from);
        let [x1, y1] = points[i + 1].map(f64::from);
        let left = x - x0;
        let right = x1 - x;
        let lower = left / 6.0;
        let pivot = (left + right) / 3.0 - lower * upper[i - 1];
        upper[i] = (right / 6.0) / pivot;
        let difference = (y1 - y) / right - (y - y0) / left;
        second[i] = (difference - lower * second[i - 1]) / pivot;
    }
    for i in (1..last).rev() {
        second[i] -= upper[i] * second[i + 1];
    }
    std::array::from_fn(|k| {
        let x = k as f32 / 255.0;
        if x <= points[0][0] {
            return points[0][1];
        }
        if x >= points[last][0] {
            return points[last][1];
        }
        let j = points.partition_point(|p| p[0] < x);
        let [x0, y0] = points[j - 1].map(f64::from);
        let [x1, y1] = points[j].map(f64::from);
        let h = x1 - x0;
        let a = (x1 - f64::from(x)) / h;
        let b = (f64::from(x) - x0) / h;
        let correction = ((a * a * a - a) * second[j - 1] + (b * b * b - b) * second[j]) * h * h / 6.0;
        ((a * y0 + b * y1 + correction) as f32).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Channel::*;

    #[test]
    fn edits_are_atomic() {
        let mut c = Curves::default();
        assert_eq!(c.cost(), 8);
        assert_eq!(c.insert(Blue, [180, 30]), Ok(1));
        assert_eq!(c.insert(Blue, [70, 240]), Ok(1));
        let before = c.clone();
        assert!(c.insert(Blue, [70, 99]).is_err());
        assert!(c.set_control(Blue, 1, [181, 30]).is_err());
        assert!(c.set_control(Blue, usize::MAX, [0, 0]).is_err());
        assert!(c.remove(Red, 1).is_err());
        assert!(c.remove(Blue, 99).is_err());
        assert_eq!(before, c);
        c.set_control(Blue, 1, [80, 230]).unwrap();
        assert_eq!(c.remove(Blue, 1), Ok([80, 230]));
        assert_eq!(c.points(Blue), &[[0, 0], [180, 30], [255, 255]]);
    }

    #[test]
    fn reject_invalid_rows_before_sampling() {
        let mut c = Curves::default();
        for bad in [vec![], vec![[0, 1]], vec![[8, 9], [8, 1]], vec![[10, 2], [9, 2]], (0..17).map(|x| [x, x]).collect()] {
            c.green = bad;
            assert!(c.photo_samples(Master).is_err());
        }
        c.green.pop();
        assert!(c.validate().is_ok());
        assert!(c.insert(Green, [255, 255]).is_err());
    }

    #[test]
    fn native_levels_round_trip_and_ends_hold() {
        let mut c = Curves::default();
        for (i, v) in c.photo_lut().unwrap()[0].iter().enumerate() {
            assert_eq!(level(*v), i);
        }
        c.master = vec![[19, 230], [201, 17]];
        let samples = c.photo_samples(Master).unwrap();
        assert_eq!(level(samples[0]), 230);
        assert_eq!(level(samples[255]), 17);
        for v in 0..=255u8 {
            assert_eq!(level(unit(v)), usize::from(v));
        }
    }

    #[test]
    fn photo_channel_before_master() {
        // PhotoCraft curves_channel_composite_tests: measured grays.
        let c = Curves { master: vec![[0, 0], [128, 200], [255, 255]], red: vec![[0, 0], [128, 64], [255, 255]], ..Default::default() };
        let lut = c.photo_lut().unwrap();
        for (x, rgb) in [(64, [37, 114, 114]), (128, [114, 200, 200]), (192, [217, 241, 241])] {
            assert_eq!(lut.each_ref().map(|row| level(row[x])), rgb);
        }
    }
}
