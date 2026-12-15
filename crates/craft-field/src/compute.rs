//! Host-owned, one-pass RGBA8 shader for a selected rectangle. No shader text comes from packages.

use crate::{Field, MAX_NODES, Node};
use std::fmt::Write;

/// A validated graph and its separately bound numeric parameters. Reuse pipelines across parameter edits.
pub struct ComputePlan {
    code: String,
    graph: Vec<Node>,
    uniforms: [u8; 16 * (MAX_NODES + 1)],
    size: [u32; 2],
    lattice: Option<Vec<u8>>,
    reference: bool,
    second_reference: bool,
}

impl ComputePlan {
    /// Reuse shader source when only validated constants changed. Other edits require lowering again.
    pub fn rebind(&mut self, field: &Field) -> Result<bool, &'static str> {
        let [w, h] = self.size;
        field.admit(w as usize, h as usize)?;
        if self.graph.len() != field.nodes.len()
            || self.graph.iter().zip(&field.nodes).any(|(a, b)| !matches!((a, b), (Node::Constant(_), Node::Constant(_))) && a != b)
        {
            return Ok(false);
        }
        for (index, node) in field.nodes.iter().enumerate() {
            if let Node::Constant(rgb) = node {
                let offset = 16 * (index + 1);
                for (dst, value) in self.uniforms[offset..offset + 12].chunks_exact_mut(4).zip(rgb) {
                    dst.copy_from_slice(&value.to_le_bytes());
                }
            }
        }
        Ok(true)
    }
    pub fn wgsl(&self) -> &str {
        &self.code
    }
    pub fn uniforms(&self) -> &[u8] {
        &self.uniforms
    }
    pub fn size(&self) -> [u32; 2] {
        self.size
    }
    pub fn workgroups(&self) -> [u32; 2] {
        self.size.map(|n| n.div_ceil(8))
    }
    pub fn lattice(&self) -> Option<&[u8]> {
        self.lattice.as_deref()
    }
    pub fn reference(&self) -> bool {
        self.reference
    }
    pub fn second_reference(&self) -> bool {
        self.second_reference
    }
    pub fn byte_len(&self) -> usize {
        self.size[0] as usize * self.size[1] as usize * 4
    }
}

impl Field {
    /// Return None for a valid graph needing the CPU. Always validate work before lowering.
    /// Use straight RGBA8 and neutral gains. Bind selection and brush bytes together at binding 4.
    pub fn rgba8_compute(&self, width: usize, height: usize) -> Result<Option<ComputePlan>, &'static str> {
        let info = self.admitted(width, height)?;
        if width * height > Self::MAX_REFERENCE_PIXELS || self.uses_time() || self.uses_meter() || self.has_outputs() {
            return Ok(None);
        }
        let reference = self.uses_reference();
        let second_reference = self.uses_second_reference();
        let mut source = String::with_capacity(4096);
        source.push_str(include_str!("compute.wgsl"));
        if reference {
            source.push_str("@group(0) @binding(3) var<storage,read> layer:array<u32>;\n");
        }
        if second_reference {
            source.push_str("@group(0) @binding(5) var<storage,read> layer2:array<u32>;\n");
        }
        source.push_str(
            r#"
@compute @workgroup_size(8,8)
fn shade(@builtin(global_invocation_id) id: vec3u) {
    let dims = params.dims.xy;
    if (any(id.xy >= dims)) { return; }
    let i = id.y*dims.x + id.x;
    let original = rgba(src[i]);
    let selection = weights[i] & 255u;
    let brush = (weights[i] >> 8u) & 255u;
    let mask = (selection*brush + 127u) / 255u;
    if (original.a == 0.0 || mask == 0u) { dst[i] = src[i]; return; }
    let center = vec2f(id.xy)+vec2f(0.5);
    let size = vec2f(dims);
"#,
        );
        if reference {
            source.push_str("    let other = rgba(layer[i]);\n");
        }
        if second_reference {
            source.push_str("    let other2 = rgba(layer2[i]);\n");
        }
        let size = [width as u32, height as u32];
        let mut uniforms = [0; 16 * (MAX_NODES + 1)];
        uniforms[..4].copy_from_slice(&size[0].to_le_bytes());
        uniforms[4..8].copy_from_slice(&size[1].to_le_bytes());
        uniforms[8..12].copy_from_slice(&(1.0f32 / width.min(height) as f32).to_le_bytes());
        for (index, &node) in self.nodes.iter().enumerate() {
            if info.live & (1 << index) == 0 {
                continue;
            }
            use Node::*;
            let expr = match node {
                Source | Original => "original.rgb".into(),
                Coverage => "vec3f(f32(selection)/255.0,f32(brush)/255.0,original.a)".into(),
                Offset(a) => format!("displace(vec2i(id.xy),original.rgb,v{a}.xy)"),
                Slope => "gradient(vec2i(id.xy),original.rgb)".into(),
                Reference => "over(original.rgb,other)".into(),
                SecondReference => "over(original.rgb,other2)".into(),
                SecondAlpha => "vec3f(other2.a)".into(),
                RefAlpha => "vec3f(other.a)".into(),
                Position => "vec3f((2.0*center-size)*vec2f(1.0,-1.0)*bitcast<f32>(params.dims.z),0.0)".into(),
                Uv => "vec3f(center/size,0.0)".into(),
                Constant(rgb) => {
                    for (c, n) in rgb.iter().enumerate() {
                        let start = 16 * (index + 1) + c * 4;
                        uniforms[start..start + 4].copy_from_slice(&n.to_le_bytes());
                    }
                    format!("params.values[{index}].xyz")
                }
                X(a) => format!("v{a}.xxx"),
                Y(a) => format!("v{a}.yyy"),
                Z(a) => format!("v{a}.zzz"),
                Join(a, b, c) => format!("vec3f(v{a}.x,v{b}.x,v{c}.x)"),
                Add(a, b) => format!("v{a}+v{b}"),
                Sub(a, b) => format!("v{a}-v{b}"),
                Mul(a, b) => format!("v{a}*v{b}"),
                Div(a, b) => format!("safe_div(v{a},v{b})"),
                Max(a, b) => format!("max(v{a},v{b})"),
                Min(a, b) => format!("min(v{a},v{b})"),
                Cross(a, b) => format!("cross(v{a},v{b})"),
                Dot(a, b) => format!("vec3f(dot(v{a},v{b}))"),
                Mix(a, b, t) => format!("v{a}+(v{b}-v{a})*saturate(v{t})"),
                Smooth(a, b, t) => format!("ramp(v{a},v{b},v{t})"),
                Step(a, b) => format!("step(v{a},v{b})"),
                Abs(a) => format!("abs(v{a})"),
                Floor(a) => format!("floor(v{a})"),
                Fract(a) => format!("fract(v{a})"),
                Sin(a) => format!("sin(v{a})"),
                Cos(a) => format!("cos(v{a})"),
                Sqrt(a) => format!("sqrt(max(v{a},vec3f(0.0)))"),
                Length(a) => format!("vec3f(length(v{a}))"),
                Normalize(a) => format!("unit_vector(v{a})"),
                Distance(a, b) => format!("vec3f(distance(v{a},v{b}))"),
                BoxDistance(a, b) => format!("vec3f(box_range(v{a},v{b}))"),
                Segment(a, b, c) => format!("vec3f(line_range(v{a},v{b},v{c}))"),
                Diffuse(a, b) => format!("vec3f(saturate(dot(unit_vector(v{a}),unit_vector(v{b}))))"),
                Reflect(a, b) => format!("reflect(v{a},unit_vector(v{b}))"),
                Spin(a, b, c) => format!("spin(v{a},v{b},v{c}.x)"),
                Hash(a) => format!("vec3f(cell_hash(vec3i(floor(v{a}))))"),
                Polar(a) => format!("to_polar(v{a})"),
                Cartesian(a) => format!("from_polar(v{a})"),
                Fold(a) => format!("vec3f(1.0)-abs(fract(0.5*v{a})*2.0-vec3f(1.0))"),
                Median(a, b, c) => format!("max(min(v{a},v{b}),min(v{c},max(v{a},v{b})))"),
                Curve(a, b, c) => format!("cubic(saturate(v{a}),v{b},v{c})"),
                Fractal(a) => format!("vec3f(octaves(v{a}))"),
                Noise(a) => format!("vec3f(value_noise(v{a}))"),
                Rotate(a, b) => format!("turn(v{a},v{b}.x)"),
                _ => return Ok(None),
            };
            writeln!(&mut source, "    let v{index} = clamp({expr},vec3f(-65536.0),vec3f(65536.0));").map_err(|_| "Cannot lower graph.")?;
        }
        writeln!(
            &mut source,
            "    let bytes = vec3f(vec3u(src[i],src[i]>>8u,src[i]>>16u) & vec3u(255u));\n    let rgb = vec3u(floor(clamp(bytes + (saturate(v{})*255.0-bytes)*(f32(mask)/255.0),vec3f(0.0),vec3f(255.0))+vec3f(0.5)));\n    dst[i] = rgb.r | (rgb.g<<8u) | (rgb.b<<16u) | (src[i] & 0xff000000u);\n}}",
            self.nodes.len() - 1
        )
        .map_err(|_| "Cannot close shader.")?;
        Ok(Some(ComputePlan { graph: self.nodes.clone(), lattice: None, code: source, uniforms, size, reference, second_reference }))
    }
}

impl crate::grade::Grade {
    /// Upload only the baked red-fastest table, with vec4 alignment. No author shader text.
    pub fn rgba8_compute(&self, width: usize, height: usize) -> Option<ComputePlan> {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || width * height > Field::MAX_REFERENCE_PIXELS
            || self.table.len() != 17 * 17 * 17
        {
            return None;
        }
        let size = [width as u32, height as u32];
        let mut uniforms = [0; 16 * (MAX_NODES + 1)];
        uniforms[..4].copy_from_slice(&size[0].to_le_bytes());
        uniforms[4..8].copy_from_slice(&size[1].to_le_bytes());
        let mut bytes = Vec::with_capacity(self.table.len() * 16);
        for &[r, g, b] in &self.table {
            for v in [r, g, b, 0.0] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        Some(ComputePlan {
            graph: Vec::new(),
            code: include_str!("grade.wgsl").into(),
            uniforms,
            size,
            reference: false,
            second_reference: false,
            lattice: Some(bytes),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_constant_edits_can_rebind_an_existing_shader() {
        let mut f = Field { version: 1, nodes: vec![Node::Position, Node::Constant([0.5; 3]), Node::Mul(0, 1)] };
        let mut plan = f.rgba8_compute(8, 3).unwrap().unwrap();
        assert_eq!(&plan.uniforms()[8..12], &(1.0f32 / 3.0).to_le_bytes());
        f.nodes[1] = Node::Constant([0.35, 0.2, 0.82]);
        assert!(plan.rebind(&f).unwrap());
        let fresh = f.rgba8_compute(8, 3).unwrap().unwrap();
        assert_eq!(plan.uniforms(), fresh.uniforms());
        assert_eq!(plan.wgsl(), fresh.wgsl());
        f.nodes[2] = Node::Mul(1, 0);
        assert!(!plan.rebind(&f).unwrap());
        f.nodes[1] = Node::Constant([f32::NAN; 3]);
        assert!(plan.rebind(&f).is_err());
    }
}
