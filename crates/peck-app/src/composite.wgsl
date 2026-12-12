@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
// x: bit 0 edge smoothing, bit 1 nearest upscale; y: legacy highlight sheen;
// z: brightness bits; w: bloom strength bits.
@group(0) @binding(2) var<uniform> options: vec4u;
@group(0) @binding(3) var glow: texture_2d<f32>;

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

fn luma(rgb: vec3f) -> f32 {
    return dot(rgb, vec3f(.2126, .7152, .0722));
}

// The world buffer holds display-referred colour, so the flat comic palette must pass
// through untouched: identity on [0, 1]. Above white, emissive light rolls off towards
// white in proportion to its luminance. Saturated beams keep their hue while very hot
// cores and blast flashes burn out to white.
fn tonemap(hdr: vec3f) -> vec3f {
    let c = max(hdr, vec3f(0.));
    let clipped = min(c, vec3f(1.));
    let excess = max(luma(c) - 1., 0.);
    let burn = excess / (excess + 2.);
    return mix(clipped, vec3f(1.), burn);
}

fn colour(uv: vec2f) -> vec3f {
    return tonemap(textureSampleLevel(source, linear_sampler, bounded(uv,vec2f(textureDimensions(source))), 0.).rgb);
}

// Without any filtering pass the old path blitted the scaled arena with nearest sampling.
fn nearest(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(source));
    return colour((floor(uv * size) + .5) / size);
}

fn smooth_edge(uv: vec2f, texel: vec2f, centre: vec3f) -> vec3f {
    let nw = luma(colour(uv + texel * vec2f(-1., -1.)));
    let ne = luma(colour(uv + texel * vec2f(1., -1.)));
    let sw = luma(colour(uv + texel * vec2f(-1., 1.)));
    let se = luma(colour(uv + texel * vec2f(1., 1.)));
    let middle = luma(centre);
    let low = min(middle, min(min(nw, ne), min(sw, se)));
    let high = max(middle, max(max(nw, ne), max(sw, se)));
    if high - low < max(.045, high * .16) {
        return centre;
    }

    // Follow the diagonal contrast gradient so flat areas and fine detail stay sharp.
    let edge = vec2f(sw + se - nw - ne, nw + sw - ne - se);
    let limiter = max((nw + ne + sw + se) * .028, .009);
    let span = clamp(edge / (min(abs(edge.x), abs(edge.y)) + limiter), vec2f(-6.), vec2f(6.));
    let tap = span * texel;
    let inner = (colour(uv - tap / 6.) + colour(uv + tap / 6.)) * .5;
    let outer = inner * .5 + (colour(uv - tap * .5) + colour(uv + tap * .5)) * .25;
    let light = luma(outer);
    return select(inner, outer, light >= low && light <= high);
}

// The original High-effects highlight sheen around near-white paint, kept so that
// non-combat frames look exactly as they did before the HDR chain.
fn sheen(uv: vec2f, texel: vec2f) -> vec3f {
    let directions = array(vec2f(1., 0.), vec2f(.7, .7), vec2f(0., 1.), vec2f(-.7, .7),
                           vec2f(-1., 0.), vec2f(-.7, -.7), vec2f(0., -1.), vec2f(.7, -.7));
    var light = vec3f(0.);
    for (var index = 0u; index < 8u; index++) {
        let sample = colour(uv + texel * 3.5 * directions[index]);
        let peak = max(sample.r, max(sample.g, sample.b));
        light += sample * smoothstep(.82, .99, peak);
    }
    return light * .043;
}

// Bloom lives at half resolution; four diagonal taps hide its texel grid.
fn bloom(uv: vec2f) -> vec3f {
    let t = .5 / vec2f(textureDimensions(glow));
    var sum = textureSampleLevel(glow, linear_sampler, bounded(uv + vec2f(-t.x, -t.y),vec2f(textureDimensions(glow))), 0.).rgb;
    sum += textureSampleLevel(glow, linear_sampler, bounded(uv + vec2f(t.x, -t.y),vec2f(textureDimensions(glow))), 0.).rgb;
    sum += textureSampleLevel(glow, linear_sampler, bounded(uv + vec2f(-t.x, t.y),vec2f(textureDimensions(glow))), 0.).rgb;
    sum += textureSampleLevel(glow, linear_sampler, bounded(uv + vec2f(t.x, t.y),vec2f(textureDimensions(glow))), 0.).rgb;
    return sum * .25;
}

@fragment fn fs(screen: Screen) -> @location(0) vec4f {
    seat(screen);
    let texel = 1. / vec2f(textureDimensions(source));
    // A branch, not select(): select would sample and tonemap both ways on every pixel.
    var base: vec3f;
    if (options.x & 2u) != 0u {
        base = nearest(screen.uv);
    } else {
        base = colour(screen.uv);
    }
    if (options.x & 1u) != 0u {
        base = smooth_edge(screen.uv, texel, base);
    }
    if options.y != 0u {
        base += (1. - base) * sheen(screen.uv, texel);
    }
    let strength = bitcast<f32>(options.w);
    if strength > 0. {
        // Screen-blend the exposed glow so it brightens without clipping the palette.
        let light = 1. - exp(-bloom(screen.uv) * strength);
        base = 1. - (1. - base) * (1. - light);
    }
    let brightness = bitcast<f32>(options.z);
    if brightness != 1. {
        base = pow(max(base, vec3f(0.)), vec3f(1. / brightness));
    }
    return vec4f(base, 1.);
}
