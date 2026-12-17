// One bounded window per active destination. The host validates the radius
// and budgets the full square even when the selection clips its edges.
fn selected_mean(at: vec2u, original_bytes: vec3u) -> vec3f {
    let radius = min(params.dims.w, 8u);
    let lo = at - min(at, vec2u(radius));
    let hi = min(params.dims.xy, at + vec2u(radius + 1u));
    var total = vec3u(0u);
    var mass = 0u;
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let j = y * params.dims.x + x;
            let coverage = weights[j] & 255u;
            if (coverage == 0u) { continue; }
            let pixel = src[j];
            let weight = ((pixel >> 24u) * coverage + 127u) / 255u;
            let rgb = vec3u(pixel, pixel >> 8u, pixel >> 16u) & vec3u(255u);
            total += rgb * weight;
            mass += weight;
        }
    }
    // At most 289 * 255 * 255 per channel. Round once after both axes.
    if (mass == 0u) { return vec3f(original_bytes); }
    return vec3f((total + vec3u(mass / 2u)) / vec3u(mass));
}
