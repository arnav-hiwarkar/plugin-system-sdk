struct Params {
    dims: vec4u,
    values: array<vec4f, 32>,
}
@group(0) @binding(0) var<storage,read> src: array<u32>;
@group(0) @binding(1) var<storage,read_write> dst: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;

fn safe_div(a: vec3f, b: vec3f) -> vec3f {
    let small = abs(b) < vec3f(1e-8);
    return select(a / select(b,vec3f(1.0),small),vec3f(0.0),small);
}

fn ramp(a: vec3f, b: vec3f, x: vec3f) -> vec3f {
    let same = a == b;
    let t = saturate((x-a) / select(b-a,vec3f(1.0),same));
    return select(t*t*(vec3f(3.0)-2.0*t),step(a,x),same);
}

fn unit_vector(p: vec3f) -> vec3f {
    let n = length(p);
    if (n <= 1e-8) { return vec3f(0.0); }
    return p / n;
}

fn turn(p: vec3f, r: f32) -> vec3f {
    let c = cos(r);
    let s = sin(r);
    return vec3f(p.x*c-p.y*s,p.x*s+p.y*c,p.z);
}
