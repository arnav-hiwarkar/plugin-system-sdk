#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    Radius,
    Gain,
    Mask,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Retouch {
    width: usize,
    low: Vec<[u8; 3]>,
    original: Vec<[u8; 3]>,
    mask: Vec<u8>,
    detail_gain: f32,
    tone_gain: f32,
}

fn bands<E>(
    width: usize,
    height: usize,
    radius: usize,
    read: impl Fn(usize) -> [u8; 4],
    mut emit: impl FnMut(usize, &[[u8; 3]]) -> Result<(), E>,
) -> Result<(), E> {
    let mut low = Vec::with_capacity(width);
    let mut columns = vec![[0u32; 4]; width];
    let weighted = |i: usize| {
        let [r, g, b, weight] = read(i).map(u32::from);
        [r * weight, g * weight, b * weight, weight]
    };
    let mut bottom = 0;
    for y in 0..height {
        let top = y.saturating_sub(radius);
        if top > 0 {
            for (x, sum) in columns.iter_mut().enumerate() {
                let pixel = weighted((top - 1) * width + x);
                for c in 0..4 {
                    sum[c] -= pixel[c];
                }
            }
        }
        while bottom < (y + radius + 1).min(height) {
            for (x, sum) in columns.iter_mut().enumerate() {
                let pixel = weighted(bottom * width + x);
                for c in 0..4 {
                    sum[c] += pixel[c];
                }
            }
            bottom += 1;
        }
        let mut row = [0u32; 4];
        let mut right = 0;
        for x in 0..width {
            let left = x.saturating_sub(radius);
            if left > 0 {
                for c in 0..4 {
                    row[c] -= columns[left - 1][c];
                }
            }
            while right < (x + radius + 1).min(width) {
                for c in 0..4 {
                    row[c] += columns[right][c];
                }
                right += 1;
            }
            let weight = row[3];
            low.push(if weight == 0 {
                std::array::from_fn(|c| read(y * width + x)[c])
            } else {
                std::array::from_fn(|c| ((row[c] + weight / 2) / weight) as u8)
            });
        }
        emit(y, &low)?;
        low.clear();
    }
    Ok(())
}

fn blend(original: [u8; 3], low: [u8; 3], m: u8, detail_gain: f32, tone_gain: f32) -> [u8; 3] {
    let w = f32::from(m) / 255.0;
    let detail = 1.0 + (detail_gain - 1.0) * w;
    let tone = 1.0 + (tone_gain - 1.0) * w;
    std::array::from_fn(|c| {
        let mean = f32::from(low[c]);
        (mean * tone + (f32::from(original[c]) - mean) * detail).round().clamp(0.0, 255.0) as u8
    })
}

/// A single-use render from straight RGBA8. The result contains only RGB. The editor retains alpha.
#[derive(Debug)]
pub struct Pass {
    pub radius: usize,
    pub detail_gain: f32,
    pub tone_gain: f32,
    pub field: Option<craft_field::Field>,
}

/// The editor can display the small preview and adopt the exact retained output on Apply.
pub struct Output {
    /// True only when this retained image came from a successful accelerated dispatch.
    pub accelerated: bool,
    pub rgb: Vec<[u8; 3]>,
    pub touched: usize,
    pub changed: usize,
    pub peak: Option<[usize; 2]>,
    spans: Vec<[u16; 2]>,
    pub size: [usize; 2],
    pub thumbnail: Vec<u8>,
    pub before: Vec<u8>,
}

impl Output {
    /// Smallest half-open column range containing edits in this group of rows.
    pub fn changed_columns(&self, rows: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
        let mut left = u16::MAX;
        let mut right = 0;
        for &[a, b] in self.spans.get(rows)? {
            left = left.min(a);
            right = right.max(b);
        }
        (left < right).then_some(usize::from(left)..usize::from(right))
    }
}

/// Immutable input for one held native target. Moving it to a worker prevents concurrent edits.
/// Small selections retain up to 32 MiB across previews, including the last separated low band, plus at most 16 MiB of read-only donors.
pub struct Selection {
    width: usize,
    pixels: Vec<[u8; 4]>,
    coverage: Vec<u8>,
    low: LowBand,
    backend: PixelWorkspace,
    reference: Option<Vec<[u8; 4]>>,
    second_reference: Option<Vec<[u8; 4]>>,
}

#[derive(Default)]
struct LowBand {
    selected_only: bool,
    radius: usize,
    pixels: Vec<[u8; 3]>,
}

/// Borrowed native inputs for one admitted request. No handles or document access.
pub struct PixelInputs<'a> {
    pub source: &'a [[u8; 4]],
    pub selection: &'a [u8],
    pub brush: Option<&'a [u8]>,
    pub reference: Option<&'a [[u8; 4]]>,
    pub second_reference: Option<&'a [[u8; 4]]>,
}

/// Private to one immutable selection and donor set. Paint, field constants and grade may change.
pub struct PixelWorkspace {
    plan: Option<craft_field::ComputePlan>,
    cpu: craft_field::PortraitPlan,
    row: Vec<[f32; 3]>,
    slot: Option<Box<dyn std::any::Any + Send + Sync>>,
}
impl PixelWorkspace {
    fn empty() -> Self {
        Self { plan: None, slot: None, cpu: Default::default(), row: Vec::new() }
    }

    /// One backend allocation. Changing backend type drops the previous resources.
    pub fn storage<T: Default + Send + Sync + 'static>(&mut self) -> Option<&mut T> {
        if self.slot.as_ref().is_none_or(|v| !v.is::<T>()) {
            self.slot = Some(Box::<T>::default());
        }
        self.slot.as_mut().and_then(|v| v.downcast_mut::<T>())
    }
}

/// A trusted host backend. Return masked straight RGBA8 or None to defer to the CPU.
pub trait PixelAccelerator {
    fn optics(
        &self,
        _passes: &[craft_field::optics::Pass],
        _luma: [f32; 3],
        _width: usize,
        _linear: &[[f32; 4]],
        _stop: &dyn Fn() -> bool,
    ) -> Option<Vec<[f32; 4]>> {
        None
    }

    fn preview(&self, plan: &craft_field::ComputePlan, pixels: PixelInputs<'_>, cancelled: &dyn Fn() -> bool) -> Option<Vec<u8>>;

    fn preview_held(
        &self,
        plan: &craft_field::ComputePlan,
        pixels: PixelInputs<'_>,
        _workspace: &mut PixelWorkspace,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Vec<u8>> {
        self.preview(plan, pixels, cancelled)
    }
}

struct Input<'a> {
    accelerator: Option<&'a dyn PixelAccelerator>,
    width: usize,
    source: &'a [[u8; 4]],
    mask: &'a [u8],
    low: Option<&'a mut LowBand>,
    workspace: Option<&'a mut PixelWorkspace>,
    reference: Option<&'a [[u8; 4]]>,
    second_reference: Option<&'a [[u8; 4]]>,
}

impl Selection {
    pub fn from_rgba8(width: usize, pixels: Vec<[u8; 4]>, coverage: Vec<u8>) -> Result<Self, &'static str> {
        if width == 0 || !pixels.len().is_multiple_of(width) || pixels.len() != coverage.len() {
            return Err("Source and selection must have the same extent.");
        }
        Ok(Self { width, pixels, coverage, low: LowBand::default(), backend: PixelWorkspace::empty(), second_reference: None, reference: None })
    }

    /// Consume the exact reviewed layer crop. It never participates in mask, mean or offset reads.
    pub fn with_reference(mut self, pixels: Vec<[u8; 4]>) -> Result<Self, &'static str> {
        if self.reference.is_some()
            || pixels.len() != self.pixels.len()
            || pixels.is_empty()
            || pixels.capacity() > craft_field::Field::MAX_REFERENCE_PIXELS
        {
            return Err("Choose matching target and reference crops of at most 4194304 pixels.");
        }
        self.backend = PixelWorkspace::empty();
        self.reference = Some(pixels);
        Ok(self)
    }

    /// The two read-only inputs share the same 16 MiB donor allowance.
    pub fn with_second_reference(mut self, pixels: Vec<[u8; 4]>) -> Result<Self, &'static str> {
        let limit = craft_field::Field::MAX_TWO_REFERENCES;
        if self.reference.as_ref().is_none_or(|p| p.capacity() > limit)
            || self.second_reference.is_some()
            || pixels.len() != self.pixels.len()
            || pixels.capacity() > limit
        {
            return Err("Choose two matching reference crops of at most 2097152 pixels each.");
        }
        self.backend = PixelWorkspace::empty();
        self.second_reference = Some(pixels);
        Ok(self)
    }

    /// A small original/result pair around the largest opacity-weighted channel change.
    /// Unselected and transparent pixels stay blank. Both sides preserve source alpha.
    pub fn comparison(&self, output: &Output, side: usize) -> Option<([usize; 2], Vec<u8>)> {
        let [x, y] = output.peak?;
        let width = self.width;
        let height = self.pixels.len() / width;
        if x >= width || y >= height || output.rgb.len() != self.pixels.len() || !(1..=128).contains(&side) {
            return None;
        }
        let (w, h) = (width.min(side), height.min(side));
        let left = x.saturating_sub(w / 2).min(width - w);
        let top = y.saturating_sub(h / 2).min(height - h);
        let mut image = vec![0; w * h * 8];
        for row in 0..h {
            let start = (top + row) * width + left;
            for col in 0..w {
                let i = start + col;
                let alpha = self.pixels[i][3];
                if alpha == 0 || self.coverage[i] == 0 {
                    continue;
                }
                let before = (row * 2 * w + col) * 4;
                let after = before + w * 4;
                image[before..before + 4].copy_from_slice(&self.pixels[i]);
                image[after..after + 3].copy_from_slice(&output.rgb[i]);
                image[after + 3] = alpha;
            }
        }
        Some(([2 * w, h], image))
    }

    pub fn reusable(&self) -> bool {
        [self.pixels.capacity(), self.coverage.capacity(), self.low.pixels.capacity()].into_iter().all(|n| n <= 4 * 1024 * 1024)
    }

    pub fn render(
        &mut self,
        pass: &Pass,
        paint: Option<&craft_brush_pack::Mask>,
        grade: Option<&craft_field::grade::Grade>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        self.render_using(pass, paint, grade, None, cancelled)
    }

    /// Mask before every neighborhood read. Use sRGB transfer and linear Rec.709 primaries.
    pub fn render_optics(&self, stack: &craft_field::optics::Stack, cancelled: impl Fn() -> bool) -> Result<Output, &'static str> {
        self.render_optics_masked(stack, None, craft_field::optics::Primaries::Rec709, cancelled)
    }

    /// Accept only primaries with the sRGB transfer curve and an optional native painted selection.
    pub fn render_optics_masked(
        &self,
        stack: &craft_field::optics::Stack,
        paint: Option<&craft_brush_pack::Mask>,
        space: craft_field::optics::Primaries,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        self.render_optics_using(stack, paint, space, None, cancelled)
    }

    /// An accelerated draft must be verified against a CPU pass before adoption.
    pub fn render_optics_using(
        &self,
        stack: &craft_field::optics::Stack,
        paint: Option<&craft_brush_pack::Mask>,
        space: craft_field::optics::Primaries,
        accelerator: Option<&dyn PixelAccelerator>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        if !matches!(space, craft_field::optics::Primaries::Rec709 | craft_field::optics::Primaries::DisplayP3) {
            return Err("Use sRGB or Display P3 for RGB8 optics.");
        }
        if paint.is_some_and(|m| m.width() != self.width || m.data().len() != self.pixels.len()) {
            return Err("Check the painted selection dimensions.");
        }
        if self.reference.is_some() || self.second_reference.is_some() {
            return Err("Optics uses the selected target only.");
        }
        let width = self.width;
        craft_field::optics::Stack::admit(width, self.pixels.len() / width)?;
        let decode = std::array::from_fn::<_, 256, _>(|i| {
            let v = i as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        let (frame, accelerated) = stack.draft_indexed_using(
            [width, self.pixels.len() / width],
            1.0,
            space,
            |i| {
                if self.coverage[i] == 0 || paint.is_some_and(|m| u16::from(m.data()[i]) * u16::from(self.coverage[i]) < 128) {
                    return [0.0; 4];
                }
                let [r, g, b, a] = self.pixels[i];
                let a = f32::from(a) / 255.0;
                [decode[r as usize] * a, decode[g as usize] * a, decode[b as usize] * a, a]
            },
            &cancelled,
            |passes, luma, linear| accelerator?.optics(passes, luma, width, linear, &cancelled),
        )?;
        let mut output = Pass { radius: 1, detail_gain: 1.0, tone_gain: 1.0, field: None }.evaluate(
            Input {
                accelerator: None,
                width,
                source: &self.pixels,
                mask: &self.coverage,
                reference: None,
                second_reference: None,
                low: None,
                workspace: None,
            },
            paint,
            None,
            Some((&frame, &decode)),
            cancelled,
        )?;
        output.accelerated = accelerated;
        Ok(output)
    }

    /// Opt into a host backend for this preview only. Apply uses the retained RGB from either path.
    pub fn render_using(
        &mut self,
        pass: &Pass,
        paint: Option<&craft_brush_pack::Mask>,
        grade: Option<&craft_field::grade::Grade>,
        accelerator: Option<&dyn PixelAccelerator>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        let reuse = self.reusable();
        pass.evaluate(
            Input {
                accelerator,
                width: self.width,
                source: &self.pixels,
                mask: &self.coverage,
                reference: self.reference.as_deref(),
                second_reference: self.second_reference.as_deref(),
                low: reuse.then_some(&mut self.low),
                workspace: reuse.then_some(&mut self.backend),
            },
            paint,
            grade,
            None,
            cancelled,
        )
    }
}

impl Pass {
    /// Run before reading pixels, and again when consuming the actual buffers.
    pub fn admit(&self, width: usize, height: usize) -> Result<(), &'static str> {
        self.check_extent(width, height)?;
        if let Some(field) = &self.field {
            field.admit(width, height)?;
        }
        Ok(())
    }

    fn check_extent(&self, width: usize, height: usize) -> Result<(), &'static str> {
        use craft_brush_pack::{MAX_MASK_PIXELS, MAX_MASK_SIDE};
        if !(2..=MAX_MASK_SIDE).contains(&width) || !(2..=MAX_MASK_SIDE).contains(&height) || width * height > MAX_MASK_PIXELS {
            return Err("Choose a smaller selection with at least two pixels per side.");
        }
        if !(1..=8).contains(&self.radius) || ![self.detail_gain, self.tone_gain].into_iter().all(|v| (0.0..=2.0).contains(&v)) {
            return Err("Use a radius of 1–8 pixels and gains of 0–200%.");
        }
        if self.field.as_ref().is_some_and(craft_field::Field::has_outputs) {
            return Err("Portrait requires a single RGB result.");
        }
        Ok(())
    }

    /// One moving window, one output, row-sized scratch. Interrupted work never produces an Output.
    pub fn render(&self, width: usize, source: &[[u8; 4]], mask: &[u8], cancelled: impl Fn() -> bool) -> Result<Output, &'static str> {
        self.render_masked(width, source, mask, None, cancelled)
    }

    /// Intersect optional paint with selection coverage in the output loop.
    pub fn render_masked(
        &self,
        width: usize,
        source: &[[u8; 4]],
        mask: &[u8],
        paint: Option<&craft_brush_pack::Mask>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        self.render_color(width, source, mask, paint, None, cancelled)
    }

    /// A portable grade replaces the portrait bands. Both modes share coverage and thumbnail output.
    pub fn render_color(
        &self,
        width: usize,
        source: &[[u8; 4]],
        mask: &[u8],
        paint: Option<&craft_brush_pack::Mask>,
        grade: Option<&craft_field::grade::Grade>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        self.evaluate(
            Input { accelerator: None, width, source, mask, second_reference: None, reference: None, low: None, workspace: None },
            paint,
            grade,
            None,
            cancelled,
        )
    }

    fn evaluate(
        &self,
        input: Input<'_>,
        paint: Option<&craft_brush_pack::Mask>,
        grade: Option<&craft_field::grade::Grade>,
        optical: Option<(&[[f32; 4]], &[f32; 256])>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Output, &'static str> {
        let Input { accelerator, width, source, mask, reference, second_reference, low: cache, mut workspace } = input;
        if second_reference.is_some() != self.field.as_ref().is_some_and(craft_field::Field::uses_second_reference)
            || reference.is_some() != self.field.as_ref().is_some_and(craft_field::Field::uses_reference)
        {
            return Err("Supply the reference layer requested at review.");
        }
        if grade.is_some() && (self.field.is_some() || self.detail_gain != 1.0 || self.tone_gain != 1.0) {
            return Err("Use either a grade or a portrait pass.");
        }
        if width == 0
            || !source.len().is_multiple_of(width)
            || mask.len() != source.len()
            || paint.is_some_and(|m| m.width() != width || m.data().len() != source.len())
        {
            return Err("Source and coverage must have the same extent.");
        }
        let height = source.len() / width;
        self.check_extent(width, height)?;
        if cancelled() {
            return Err("Preview cancelled.");
        }
        let plan = match (accelerator, grade, &self.field) {
            (Some(_), Some(grade), None) => grade.rgba8_compute(width, height),
            (Some(_), None, Some(field)) if self.detail_gain == 1.0 && self.tone_gain == 1.0 => {
                let mut old = workspace.as_deref_mut().and_then(|w| w.plan.take());
                if let Some(plan) = old.as_mut()
                    && plan.rebind_portrait(field, self.radius)?
                {
                    old
                } else {
                    field.portrait_compute(width, height, self.radius)?
                }
            }
            _ => None,
        };
        let result = if let (Some(backend), Some(plan)) = (accelerator, plan) {
            let pixels = PixelInputs { source, selection: mask, brush: paint.map(|m| m.data()), reference, second_reference };
            let bytes = plan.byte_len();
            let result = if let Some(workspace) = workspace.as_deref_mut() {
                let output = backend.preview_held(&plan, pixels, workspace, &cancelled);
                if grade.is_none() {
                    workspace.plan = Some(plan);
                }
                output
            } else {
                backend.preview(&plan, pixels, &cancelled)
            };
            result.filter(|b| b.len() == bytes)
        } else {
            None
        };
        if cancelled() {
            return Err("Preview cancelled.");
        }
        let accelerated = result.is_some();
        let mut kernel = match self.field.as_ref().filter(|_| !accelerated) {
            None => None,
            Some(field) => Some(match workspace.as_deref_mut() {
                Some(w) => w.cpu.bind(field, width, height)?,
                None => field.prepare_portrait(width, height)?,
            }),
        };
        let source_needed = optical.is_none() && grade.is_none() && !accelerated && kernel.as_ref().is_none_or(|k| k.needs_source());
        let low_needed = (self.detail_gain != self.tone_gain && source_needed) || kernel.as_ref().is_some_and(|k| k.needs_mean());
        let selected_only = self.field.as_ref().is_some_and(craft_field::Field::uses_raster);
        let read = |i: usize| {
            let mut p = source[i];
            if selected_only {
                p[3] = ((u16::from(p[3]) * u16::from(mask[i]) + 127) / 255) as u8;
            }
            p
        };
        let step = width.max(height).div_ceil(384);
        let size = [width.div_ceil(step), height.div_ceil(step)];
        let mut thumbnail = Vec::with_capacity(size[0] * size[1] * 4);
        let mut before = Vec::with_capacity(size[0] * size[1] * 4);
        let mut rgb = Vec::new();
        rgb.try_reserve_exact(source.len()).map_err(|_| "Not enough memory for a preview. Choose a smaller area.")?;
        let mut touched = 0;
        let mut changed = 0;
        let mut peak = None;
        let mut largest = 0u16;
        let mut spans = Vec::with_capacity(height);
        let mut row = if kernel.is_some() {
            let mut row = workspace.as_deref_mut().map(|w| std::mem::take(&mut w.row)).unwrap_or_default();
            row.resize(width, [0.0; 3]);
            row
        } else {
            Vec::new()
        };
        let mut emit = |y: usize, low: &[[u8; 3]]| -> Result<(), &'static str> {
            if cancelled() {
                return Err("Preview cancelled.");
            }
            let start = y * width;
            let input = &source[start..start + width];
            let coverage = &mask[start..start + width];
            let brush = paint.map(|m| &m.data()[start..start + width]);
            let active = match paint {
                Some(p) => p.painted_span(y).unwrap_or(0..0),
                None => 0..width,
            };
            if active.is_empty() || coverage[active.clone()].iter().all(|&m| m == 0) {
                rgb.extend(input.iter().map(|&[r, g, b, _]| [r, g, b]));
                if y.is_multiple_of(step) {
                    for (p, &m) in input.iter().zip(coverage).step_by(step) {
                        let pixel = if m == 0 || p[3] == 0 { [0; 4] } else { *p };
                        before.extend_from_slice(&pixel);
                        thumbnail.extend_from_slice(&pixel);
                    }
                }
                spans.push([u16::MAX, 0]);
                return Ok(());
            }
            if source_needed && kernel.is_some() {
                for x in active {
                    let dst = &mut row[x];
                    let original = input[x];
                    *dst = std::array::from_fn(|c| {
                        let value = f32::from(original[c]);
                        let mean = if low.is_empty() { value } else { f32::from(low[x][c]) };
                        ((mean * self.tone_gain + (value - mean) * self.detail_gain) / 255.0).clamp(0.0, 1.0)
                    });
                }
            }
            if let Some(k) = &mut kernel {
                k.portrait_selected(
                    y,
                    &mut row,
                    craft_field::RasterRow { source, selection: mask, mean: low, brush },
                    [reference, second_reference],
                )?;
            }
            let mut span = [u16::MAX, 0];
            for (x, (&[r, g, b, a], &m)) in input.iter().zip(coverage).enumerate() {
                let original = [r, g, b];
                let m = brush.map_or(m, |b| ((u16::from(m) * u16::from(b[x]) + 127) / 255) as u8);
                let pixel = if a == 0 || m == 0 {
                    original
                } else {
                    touched += 1;
                    if let Some(bytes) = &result {
                        let i = 4 * (start + x);
                        [bytes[i], bytes[i + 1], bytes[i + 2]]
                    } else if let Some((frame, decode)) = optical {
                        let p = frame[start + x];
                        std::array::from_fn(|i| {
                            let from = decode[original[i] as usize];
                            let to = p[i] / p[3];
                            let v = if m == 255 { to } else { from + (to - from) * (f32::from(m) / 255.0) }.clamp(0.0, 1.0);
                            let encoded = if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                            (encoded * 255.0).round() as u8
                        })
                    } else if let Some(grade) = grade {
                        let color = grade.rgb8(original);
                        if m == 255 {
                            color
                        } else {
                            let weight = u16::from(m);
                            std::array::from_fn(|c| ((u16::from(original[c]) * (255 - weight) + u16::from(color[c]) * weight + 127) / 255) as u8)
                        }
                    } else if kernel.is_some() {
                        std::array::from_fn(|c| {
                            let value = f32::from(original[c]);
                            (value + (row[x][c] * 255.0 - value) * (f32::from(m) / 255.0)).round() as u8
                        })
                    } else {
                        blend(original, low.get(x).copied().unwrap_or(original), m, self.detail_gain, self.tone_gain)
                    }
                };
                if pixel != original {
                    changed += 1;
                    span[0] = span[0].min(x as u16);
                    span[1] = (x + 1) as u16;
                    let delta = r.abs_diff(pixel[0]).max(g.abs_diff(pixel[1])).max(b.abs_diff(pixel[2]));
                    let score = u16::from(delta) * u16::from(a);
                    if score > largest {
                        largest = score;
                        peak = Some([x, y]);
                    }
                }
                rgb.push(pixel);
                if y.is_multiple_of(step) && x.is_multiple_of(step) {
                    if coverage[x] == 0 || a == 0 {
                        before.extend_from_slice(&[0; 4]);
                        thumbnail.extend_from_slice(&[0; 4]);
                    } else {
                        before.extend_from_slice(&[r, g, b, a]);
                        thumbnail.extend_from_slice(&pixel);
                        thumbnail.push(a);
                    }
                }
            }
            spans.push(span);
            Ok(())
        };
        if !low_needed {
            for y in 0..height {
                emit(y, &[])?;
            }
        } else if let Some(cache) = cache {
            if cache.radius == self.radius && cache.selected_only == selected_only && cache.pixels.len() == source.len() {
                for (y, low) in cache.pixels.chunks_exact(width).enumerate() {
                    emit(y, low)?;
                }
            } else {
                cache.radius = 0;
                cache.selected_only = selected_only;
                cache.pixels.clear();
                if cache.pixels.try_reserve_exact(source.len()).is_ok() {
                    bands(width, height, self.radius, read, |y, low| {
                        emit(y, low)?;
                        cache.pixels.extend_from_slice(low);
                        Ok::<(), &'static str>(())
                    })?;
                    cache.radius = self.radius;
                } else {
                    bands(width, height, self.radius, read, emit)?;
                }
            }
        } else {
            bands(width, height, self.radius, read, emit)?;
        }
        if let (Some(w), Some(k)) = (workspace, kernel) {
            w.cpu.recycle(k);
            w.row = row;
        }
        if touched == 0 {
            return Err("The mask covers no visible pixels.");
        }
        if cancelled() {
            return Err("Preview cancelled.");
        }
        Ok(Output { accelerated, rgb, touched, changed, peak, spans, size, thumbnail, before })
    }
}

impl Retouch {
    /// Compute the low band once. Changing a gain or mask reuses it at full resolution.
    pub fn separate(width: usize, image: &[[u8; 3]], radius: usize) -> Result<Retouch, Refusal> {
        Self::separate_with_alpha(width, image, None, radius)
    }

    /// Weight the neighbourhood by opacity so hidden RGB cannot colour visible edges.
    /// The caller owns alpha and supplies straight RGB. Coverage remains independent.
    pub fn separate_with_alpha(width: usize, image: &[[u8; 3]], alpha: Option<&[u8]>, radius: usize) -> Result<Retouch, Refusal> {
        use craft_brush_pack::{MAX_MASK_PIXELS, MAX_MASK_SIDE};
        if !(2..=MAX_MASK_SIDE).contains(&width)
            || image.len() > MAX_MASK_PIXELS
            || alpha.is_some_and(|a| a.len() != image.len())
            || !image.len().is_multiple_of(width)
            || !(2..=MAX_MASK_SIDE).contains(&(image.len() / width))
        {
            return Err(Refusal::Layout);
        }
        if !(1..=8).contains(&radius) {
            return Err(Refusal::Radius);
        }
        let mut low = Vec::with_capacity(image.len());
        bands(
            width,
            image.len() / width,
            radius,
            |i| {
                let [r, g, b] = image[i];
                [r, g, b, alpha.map_or(1, |a| a[i])]
            },
            |_, row| {
                low.extend_from_slice(row);
                Ok::<_, Refusal>(())
            },
        )?;
        Ok(Retouch { width, low, original: image.to_vec(), mask: vec![0; image.len()], detail_gain: 1.0, tone_gain: 1.0 })
    }

    pub fn set_mask(&mut self, mask: &[u8]) -> Result<(), Refusal> {
        if mask.len() != self.low.len() {
            return Err(Refusal::Mask);
        }
        self.mask.copy_from_slice(mask);
        Ok(())
    }

    pub fn set_gains(&mut self, detail_gain: f32, tone_gain: f32) -> Result<(), Refusal> {
        let ok = |g: f32| g.is_finite() && (0.0..=2.0).contains(&g);
        if !ok(detail_gain) || !ok(tone_gain) {
            return Err(Refusal::Gain);
        }
        self.detail_gain = detail_gain;
        self.tone_gain = tone_gain;
        Ok(())
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn recompose(&self) -> Vec<[u8; 3]> {
        if self.detail_gain == 1.0 && self.tone_gain == 1.0 {
            return self.original.clone();
        }
        self.low
            .iter()
            .zip(&self.original)
            .zip(&self.mask)
            .map(|((low, original), &m)| {
                if m == 0 {
                    return *original;
                }
                blend(*original, *low, m, self.detail_gain, self.tone_gain)
            })
            .collect()
    }
}

fn sample(width: usize, height: usize) -> Vec<[u8; 3]> {
    let mut seed = 0x2545_f491_u32;
    (0..width * height)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let (x, y) = ((i % width) as i32, (i / width) as i32);
            let shade = 170 - ((x - 8).pow(2) + (y - 8).pow(2)) / 2;
            let grain = (seed % 25) as i32 - 12;
            let v = |base: i32| (base + shade / 3 + grain).clamp(0, 255) as u8;
            [v(150), v(110), v(95)]
        })
        .collect()
}

fn roughness(width: usize, image: &[[u8; 3]], mask: &[u8]) -> u32 {
    (1..image.len())
        .filter(|&i| i % width != 0 && mask[i] > 0 && mask[i - 1] > 0)
        .map(|i| (0..3).map(|c| u32::from(image[i][c].abs_diff(image[i - 1][c]))).sum::<u32>())
        .sum()
}

pub fn demo() -> String {
    let (w, h) = (16, 16);
    let image = sample(w, h);
    let mask: Vec<u8> = (0..w * h).map(|i| if (4..12).contains(&(i % w)) && (4..12).contains(&(i / w)) { 255 } else { 0 }).collect();
    let run = || -> Result<String, Refusal> {
        let mut edit = Retouch::separate(w, &image, 2)?;
        let identity = edit.recompose() == image;
        edit.set_mask(&mask)?;
        edit.set_gains(0.3, 1.05)?;
        let smoothed = edit.recompose();
        let outside = (0..w * h).filter(|&i| mask[i] == 0).all(|i| smoothed[i] == image[i]);
        edit.set_gains(1.0, 1.0)?;
        let restored = edit.recompose() == image;
        Ok(format!(
            "portrait {w}x{h}: identity {identity}, masked roughness {} -> {}, outside unchanged {outside}, back to identity {restored}",
            roughness(w, &image, &mask),
            roughness(w, &smoothed, &mask)
        ))
    };
    run().unwrap_or_else(|e| format!("portrait refused: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(w: usize, h: usize) -> Vec<u8> {
        (0..w * h).map(|i| if i % w >= w / 2 { 255 } else { 0 }).collect()
    }

    #[test]
    fn a_declined_mean_draft_uses_the_current_cpu_radius() {
        use craft_field::{ComputePlan, Field, Node};
        struct Decline(std::cell::Cell<usize>);
        impl PixelAccelerator for Decline {
            fn preview(&self, plan: &ComputePlan, _: PixelInputs<'_>, _: &dyn Fn() -> bool) -> Option<Vec<u8>> {
                assert_eq!(&plan.uniforms()[12..16], &(self.0.get() as u32).to_le_bytes());
                self.0.set(0);
                None
            }
        }
        let mut pixels = vec![[0, 0, 0, 255]; 45];
        pixels[0] = [255, 128, 96, 255];
        let mask = vec![255; pixels.len()];
        let mut selection = Selection::from_rgba8(9, pixels.clone(), mask.clone()).unwrap();
        let mut pass = Pass { radius: 1, detail_gain: 1.0, tone_gain: 1.0, field: Some(Field { version: 5, nodes: vec![Node::Mean] }) };
        for radius in [1, 8, 2] {
            pass.radius = radius;
            let backend = Decline(std::cell::Cell::new(radius));
            let output = selection.render_using(&pass, None, None, Some(&backend), || false).unwrap();
            assert_eq!(backend.0.get(), 0);
            assert!(!output.accelerated);
            assert_eq!(output.rgb, pass.render(9, &pixels, &mask, || false).unwrap().rgb);
        }
    }

    #[test]
    fn separation_recomposes_exactly() {
        for radius in [1, 3, 8] {
            let image = sample(20, 12);
            assert_eq!(Retouch::separate(20, &image, radius).unwrap().recompose(), image);
        }
    }

    #[test]
    fn lowered_detail_smooths_only_inside_the_mask() {
        let image = sample(16, 16);
        let m = mask(16, 16);
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        edit.set_mask(&m).unwrap();
        edit.set_gains(0.2, 1.0).unwrap();
        let out = edit.recompose();
        assert!(roughness(16, &out, &m) < roughness(16, &image, &m));
        assert!((0..out.len()).filter(|&i| m[i] == 0).all(|i| out[i] == image[i]));
    }

    #[test]
    fn edits_stay_reversible() {
        let image = sample(16, 16);
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        edit.set_mask(&mask(16, 16)).unwrap();
        edit.set_gains(1.8, 0.6).unwrap();
        assert_ne!(edit.recompose(), image);
        edit.set_gains(1.0, 1.0).unwrap();
        assert_eq!(edit.recompose(), image);
    }

    #[test]
    fn hostile_inputs_are_refused() {
        let image = sample(16, 16);
        assert_eq!(Retouch::separate(15, &image, 2), Err(Refusal::Layout));
        assert_eq!(Retouch::separate(1, &image[..4], 2), Err(Refusal::Layout));
        assert_eq!(Retouch::separate(16, &image, 0), Err(Refusal::Radius));
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        assert_eq!(edit.set_mask(&[0; 3]), Err(Refusal::Mask));
        assert_eq!(edit.set_gains(f32::NAN, 1.0), Err(Refusal::Gain));
        assert_eq!(edit.set_gains(1.0, 3.0), Err(Refusal::Gain));
    }

    #[test]
    fn demo_reports_identity_and_smoothing() {
        let text = demo();
        assert!(text.contains("identity true") && text.contains("back to identity true"), "{text}");
    }
}
