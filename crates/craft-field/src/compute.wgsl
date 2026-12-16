struct Params {
    dims: vec4u,
    values: array<vec4f, 128>,
}
@group(0) @binding(0) var<storage,read> src: array<u32>;
@group(0) @binding(1) var<storage,read_write> dst: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;

fn rgba(pixel: u32) -> vec4f {
    let bytes = vec4u(pixel,pixel>>8u,pixel>>16u,pixel>>24u) & vec4u(255u);
    return vec4f(bytes) / 255.0;
}

fn over(base: vec3f, donor: vec4f) -> vec3f {
    return select(base + (donor.rgb - base)*donor.a, donor.rgb, donor.a == 1.0);
}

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

@group(0) @binding(4) var<storage,read> weights: array<u32>;

fn difference(at: vec2i, base: vec3f) -> vec3f {
    if (any(at < vec2i(0)) || any(at >= vec2i(params.dims.xy))) { return vec3f(0.0); }
    let i = u32(at.y) * params.dims.x + u32(at.x);
    let p = rgba(src[i]);
    return (p.rgb-base) * (p.a * f32(weights[i] & 255u) / 255.0);
}

fn gradient(at: vec2i, base: vec3f) -> vec3f {
    let x = vec2i(1,0);
    let y = vec2i(0,1);
    let luma = 0.5 * vec3f(0.2126,0.7152,0.0722);
    return vec3f(dot(difference(at-x,base)-difference(at+x,base),luma),
                 dot(difference(at+y,base)-difference(at-y,base),luma),1.0);
}

fn displace(at: vec2i, base: vec3f, delta: vec2f) -> vec3f {
    let d = clamp(delta,vec2f(-64.0),vec2f(64.0)) * vec2f(1.0,-1.0);
    let p = at + vec2i(floor(d));
    let f = fract(d);
    let a = mix(difference(p,base),difference(p+vec2i(1,0),base),f.x);
    let b = mix(difference(p+vec2i(0,1),base),difference(p+vec2i(1,1),base),f.x);
    return saturate(base + mix(a,b,f.y));
}

fn box_range(p: vec3f, half_size: vec3f) -> f32 {
    let d = abs(p) - abs(half_size);
    return length(max(d,vec3f(0.0))) + min(max(max(d.x,d.y),d.z),0.0);
}

fn line_range(p: vec3f, a: vec3f, b: vec3f) -> f32 {
    let v = b-a;
    let squared = dot(v,v);
    if (squared <= 1e-16) { return distance(p,a); }
    return length((p-a)-v*saturate(dot(p-a,v)/squared));
}

fn spin(p: vec3f, axis: vec3f, angle: f32) -> vec3f {
    if (length(axis) <= 1e-8) { return p; }
    let n = unit_vector(axis);
    let c = cos(angle);
    return c*p+sin(angle)*cross(n,p)+(1.0-c)*dot(n,p)*n;
}

fn cell_hash(cell: vec3i) -> f32 {
    let bits = bitcast<vec3u>(cell);
    var h = (0x811c9dc5u ^ bits.x)*0x01000193u;
    h = (h ^ bits.y)*0x01000193u;
    h = (h ^ bits.z)*0x01000193u;
    h = (h ^ (h >> 16u))*0x7feb352du;
    h = (h ^ (h >> 15u))*0x846ca68bu;
    return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0;
}

fn plane_noise(p: vec3i, t: vec2f) -> f32 {
    let a = mix(cell_hash(p),cell_hash(p+vec3i(1,0,0)),t.x);
    let b = mix(cell_hash(p+vec3i(0,1,0)),cell_hash(p+vec3i(1,1,0)),t.x);
    return mix(a,b,t.y);
}

fn value_noise(p: vec3f) -> f32 {
    let cell = vec3i(floor(p));
    let t = smoothstep(vec3f(0.0),vec3f(1.0),fract(p));
    return saturate(mix(plane_noise(cell,t.xy),plane_noise(cell+vec3i(0,0,1),t.xy),t.z));
}

fn to_polar(p: vec3f) -> vec3f {
    if (all(p.xy == vec2f(0.0))) { return vec3f(0.0,0.0,p.z); }
    return vec3f(length(p.xy),fract(atan2(p.y,p.x)/6.28318530718),p.z);
}

fn from_polar(p: vec3f) -> vec3f {
    let r = fract(p.y)*6.28318530718;
    return vec3f(p.x*cos(r),p.x*sin(r),p.z);
}

fn cubic(t: vec3f, a: vec3f, b: vec3f) -> vec3f {
    let s = vec3f(1.0)-t;
    return t*(3.0*s*(s*a+t*b)+t*t);
}

fn octaves(point: vec3f) -> f32 {
    let offset = vec3f(19.0,31.0,47.0);
    let b = 2.0*point.yzx + offset;
    let c = 2.0*b.yzx + offset;
    let d = 2.0*c.yzx + offset;
    return saturate((8.0*value_noise(point)+4.0*value_noise(b)+2.0*value_noise(c)+value_noise(d))/15.0);
}
