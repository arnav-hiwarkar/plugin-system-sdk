@group(0) @binding(0) var<storage,read> src: array<u32>;
@group(0) @binding(1) var<storage,read_write> dst: array<u32>;
@group(0) @binding(2) var<uniform> extent: vec4u;
@group(0) @binding(4) var<storage,read> weights: array<u32>;
@group(0) @binding(6) var<storage,read> cube: array<vec4f>;

fn interpolate(a: vec3f, b: vec3f, t: f32) -> vec3f {
    return a + t * (b - a);
}
fn row(i: u32, t: f32) -> vec3f {
    return interpolate(cube[i].xyz, cube[i+1u].xyz, t);
}
fn plane(i: u32, t: vec2f) -> vec3f {
    return interpolate(row(i,t.x), row(i+17u,t.x), t.y);
}

@compute @workgroup_size(8,8)
fn shade(@builtin(global_invocation_id) id: vec3u) {
    if (any(id.xy >= extent.xy)) { return; }
    let i = id.y * extent.x + id.x;
    let pixel = src[i];
    let mask = ((weights[i]&255u) * ((weights[i]>>8u)&255u) + 127u) / 255u;
    if (mask == 0u || (pixel>>24u) == 0u) { dst[i] = pixel; return; }
    let rgb = vec3u(pixel, pixel>>8u, pixel>>16u) & vec3u(255u);
    let p = vec3f(rgb) * (16.0 / 255.0);
    let base = min(vec3u(p), vec3u(15u));
    let d = p - vec3f(base);
    let j = base.x + 17u*base.y + 289u*base.z;
    let value = interpolate(plane(j,d.xy), plane(j+289u,d.xy), d.z);
    let corrected = vec3u(floor(saturate(value) * 255.0 + vec3f(0.5)));
    let result = (rgb*(255u-mask) + corrected*mask + vec3u(127u)) / vec3u(255u);
    dst[i] = result.r | (result.g<<8u) | (result.b<<16u) | (pixel&0xff000000u);
}
