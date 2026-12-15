// Combat effects fragment stage, paired with the arena vertex stage in course.wgsl.
// Colours arrive in HDR: anything above 1.0 is emissive and feeds the bloom chain.
// Output is premultiplied: rgb is emitted light plus covered paint, alpha is coverage.
//
// normal.y selects the primitive:
//   -1 soft ground shadow disc   0 energy ribbon   1 round flash
//    2 scorch decal              3 laser beam      4 laser afterglow
//    2.6 to 3: a laser beam whose core runs from its own colour to white
struct In {
    @location(1) normal: vec3f,
    @location(2) color: vec3f,
    @location(3) kind: f32,
}

fn peak(c: vec3f) -> f32 {
    return max(c.r, max(c.g, c.b));
}

fn hash(p: vec2f) -> f32 {
    return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.547);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3. - 2. * f);
    return mix(mix(hash(i), hash(i + vec2f(1., 0.)), u.x),
               mix(hash(i + vec2f(0., 1.)), hash(i + vec2f(1., 1.)), u.x), u.y);
}

@fragment fn energy(i: In) -> @location(0) vec4f {
    let mode = i.normal.y;
    if mode < -.5 {
        let radius = length(vec2f(i.kind, i.normal.z));
        let opacity = (1. - smoothstep(.03, 1., radius)) * i.normal.x;
        return vec4f(i.color * opacity, opacity);
    }
    if mode > 1.5 && mode < 2.5 {
        // Burn streak: u across, v along. A ragged char ellipse with a cooling ember seam.
        let uv = vec2f(i.kind, i.normal.z);
        let ragged = .78 + .22 * noise(vec2f(uv.y * 3.1 + 7.3, uv.x * 1.7) * 2.3);
        let r = length(uv * vec2f(1., 1. + .25 * abs(uv.x)));
        let burn = 1. - smoothstep(ragged - .32, ragged, r);
        let streak = 1. - smoothstep(.10, .62, abs(uv.x) + .18 * noise(uv * vec2f(4., 9.)));
        let alpha = clamp(burn * (.55 + .40 * streak), 0., .93) * i.normal.x;
        let soot = mix(vec3f(.23, .17, .12), vec3f(.07, .055, .05), streak);
        let seam = (1. - smoothstep(.0, .30, abs(uv.x) + .12 * noise(uv * 11.)))
                 * (1. - smoothstep(.45, .95, abs(uv.y)));
        let ember = i.color * seam * (.55 + .45 * noise(uv * vec2f(6., 14.))) * i.normal.x;
        return vec4f(soot * alpha + ember, alpha);
    }
    if mode > 2.5 {
        // Beam: a white-hot core inside a coloured halo. normal.z runs along the beam in
        // metres plus a per-tick phase, which makes the halo shimmer as heat.
        let afterglow = mode > 3.5;
        let shimmer = sin(i.normal.z * 7.3) * .5 + sin(i.normal.z * 17.9 + 1.7) * .25;
        let d = abs(i.kind) * select(1. + .06 * shimmer, 1. + .22 * shimmer, afterglow);
        let halo = max(exp(-d * d * 4.) - exp(-4.), 0.) / (1. - exp(-4.));
        let fringe = (1. - smoothstep(.55, 1., d)) * .35;
        var light = i.color * halo * (1. + fringe);
        var cover = halo * .10;
        if !afterglow {
            let core = 1. - smoothstep(.05, .17, d);
            let white = vec3f(1., .97, .90) * select(1., peak(i.color) * 1.6, peak(i.color) > 1.);
            let heat = clamp((mode - 2.6) / .4, 0., 1.);
            light = mix(light, mix(i.color, white, heat), core);
            cover = max(cover, core * mix(.55, .85, heat));
        }
        return vec4f(light * i.normal.x, min(cover * i.normal.x, 1.));
    }
    let d = select(abs(i.kind), length(vec2f(i.kind, i.normal.z)), mode > .5);
    let hot = 1. - smoothstep(.08, .38, d);
    let sheath = 1. - smoothstep(.14, .90, d);
    let alpha = (.28 * pow(1. - min(d, 1.), 2.) + .72 * sheath) * i.normal.x;
    let white = vec3f(1., .995, .92) * max(peak(i.color), 1.);
    return vec4f(mix(i.color, white, hot) * alpha, alpha);
}
