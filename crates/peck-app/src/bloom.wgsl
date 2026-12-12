// HDR bloom chain: bright-pass prefilter, dual-filter downsample, tent upsample.
// The world buffer is display-referred. Only values above 1.0 (emissive combat light) bloom.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct Screen {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) split: u32,
}

@vertex fn vs(@builtin(vertex_index) index: u32, @builtin(instance_index) split: u32) -> Screen {
    let triangle = array(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
    let point = triangle[index];
    return Screen(vec4f(point, 0., 1.), point * vec2f(.5, -.5) + .5, split);
}

// Each invocation clamps every filter tap to its own seat, including the
// bilinear footprint. Odd dimensions give the centre pixel to the first seat.
var<private> cell: vec2f;
fn seat(screen: Screen) {
    let divided = vec2<bool>((screen.split & 2u) != 0u, (screen.split & 1u) != 0u);
    cell = select(vec2f(0.),select(vec2f(-1.),vec2f(1.),screen.uv > vec2f(.500001)),divided);
}
fn bounded(uv: vec2f, size: vec2f) -> vec2f {
    let seam = ceil(size * .5);
    let lo = select(vec2f(0.),seam,cell > vec2f(0.));
    let hi = select(size,seam,cell < vec2f(0.));
    return clamp(uv,(lo+.5)/size,(hi-.5)/size);
}

fn tap(uv: vec2f) -> vec3f {
    return textureSampleLevel(source, linear_sampler, bounded(uv,vec2f(textureDimensions(source))), 0.).rgb;
}

// Quadratic soft knee above the display white point. Everything at or below
// THRESHOLD contributes exactly nothing, so the flat palette never glows. Sunlit paint
// and character highlights reach about 1.3 in the HDR buffer; emissive combat light
// starts near 2.
const THRESHOLD: f32 = 1.4;
const KNEE: f32 = .5;
fn bright(rgb: vec3f) -> vec3f {
    let c = min(max(rgb, vec3f(0.)), vec3f(64.));
    let peak = max(c.r, max(c.g, c.b));
    let over = max(peak - THRESHOLD, 0.);
    let weight = over * over / (over + KNEE) / max(peak, 1e-4);
    return c * weight;
}

// Dual-filter downsample: one centre and four diagonal bilinear taps cover a 4x4 footprint.
fn down(uv: vec2f, texel: vec2f) -> vec3f {
    var sum = tap(uv) * 4.;
    sum += tap(uv + texel * vec2f(-1., -1.));
    sum += tap(uv + texel * vec2f(1., -1.));
    sum += tap(uv + texel * vec2f(-1., 1.));
    sum += tap(uv + texel * vec2f(1., 1.));
    return sum * .125;
}

// Four bilinear taps one source texel off the centre: a 4x4 box at quarter resolution
// and a slightly wider tent at half resolution. Reads each source texel about once.
@fragment fn prefilter(screen: Screen) -> @location(0) vec4f {
    seat(screen);
    let texel = 1. / vec2f(textureDimensions(source));
    var sum = bright(tap(screen.uv + texel * vec2f(-1., -1.)));
    sum += bright(tap(screen.uv + texel * vec2f(1., -1.)));
    sum += bright(tap(screen.uv + texel * vec2f(-1., 1.)));
    sum += bright(tap(screen.uv + texel * vec2f(1., 1.)));
    return vec4f(sum * .25, 1.);
}

@fragment fn downsample(screen: Screen) -> @location(0) vec4f {
    seat(screen);
    let texel = 1. / vec2f(textureDimensions(source));
    return vec4f(down(screen.uv, texel), 1.);
}

// 3x3 tent, added onto the next larger level with additive blending.
@fragment fn upsample(screen: Screen) -> @location(0) vec4f {
    seat(screen);
    let t = 1. / vec2f(textureDimensions(source));
    var sum = tap(screen.uv) * 4.;
    sum += (tap(screen.uv + vec2f(t.x, 0.)) + tap(screen.uv - vec2f(t.x, 0.))
          + tap(screen.uv + vec2f(0., t.y)) + tap(screen.uv - vec2f(0., t.y))) * 2.;
    sum += tap(screen.uv + t) + tap(screen.uv - t)
         + tap(screen.uv + vec2f(t.x, -t.y)) + tap(screen.uv + vec2f(-t.x, t.y));
    return vec4f(sum * .0625, 1.);
}
