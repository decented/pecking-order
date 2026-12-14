struct Flash { pos:vec4f, color:vec4f };
override CAST_RIDERS:bool=false;
struct ShadowBone { a:vec4f, b:vec4f };
struct RiderShadow { centre:vec4f, bones:array<ShadowBone,9> };
// animation: x clock, y rider shadow casters, z crowd roar, w detail tier
// (0 Ultra low, 1 Low, 2 Medium and up) for the turf and track paint.
// layout_scale: xy authored course coordinates, z backdrop calm (0 off, 1 in play),
// w the venue's air: above zero the strength of heat shimmer off the ground, below
// zero a dusk whose distance darkens to ember.
struct Track { vp:mat4x4f, flashes:array<Flash,4>, sun:mat4x4f, eye:vec4f, animation:vec4f, finish:vec4f, layout_scale:vec4f, riders:array<RiderShadow,4> };
@group(0) @binding(0) var<uniform> track:Track;
@group(0) @binding(1) var sunlight:texture_depth_2d;
@group(0) @binding(2) var shadow_sampler:sampler_comparison;
@group(0) @binding(3) var surface:texture_2d<f32>;
@group(0) @binding(4) var repeating:sampler;
@group(0) @binding(5) var board_ink:texture_2d<f32>;
struct Out { @builtin(position) clip:vec4f, @location(0) world:vec3f, @location(1) normal:vec3f, @location(2) color:vec3f, @location(3) kind:f32, @location(4) sun:vec3f, @location(5) crease:vec3f, @location(6) @interpolate(flat) has_crease:u32, @location(7) calm:f32 };
// Distant scenery fades towards a pale, quiet tone so that riders, which are drawn by
// their own renderer, stand out against it. Distances are metres from the eye and
// heights metres above the floor. Nothing is revealed: only scenery colour changes.
const CALM_NEAR = 24.;
const CALM_FAR = 46.;
const CALM_LOW = 1.2;
const CALM_HIGH = 3.;
const CALM_GREY = .38;
const CALM_WASH = .44;
const CALM_CROWD = 1.3;
const CALM_TONE = vec3f(.82,.78,.65);
@vertex fn vs(@builtin(instance_index) draw_index:u32, @location(0) p:vec3f,@location(1) n:vec3f,@location(2) c:vec3f,@location(3) kind:f32,@location(4) crease:vec4f)->Out {
 var world = p;
 var normal = n;
 var material = kind;
 var pigment = c;
 if kind == 25. {
    // Roots stay fixed. Broad gusts travel across each verge before the tips flutter.
    let tip = max(p.y - .04, 0.);
    let gust = sin(dot(p.xz,vec2f(.26,.18)) - 1.7 * track.animation.x);
    let flutter = sin(dot(p.xz,vec2f(1.3,1.6)) - 3.4 * track.animation.x);
    world.x += tip * (.19 * gust + .05 * flutter);
    world.z += tip * (.07 * gust - .04 * flutter);
    material = 4.;
 } else if kind == 26. {
    // Rotate around the pump spindle in the Thornwatch relay mesh.
    let hub = vec2f(9.8,17.2);
    let angle = .72 * track.animation.x + .08 * sin(.45 * track.animation.x);
    let r = mat2x2f(cos(angle),sin(angle),-sin(angle),cos(angle));
    let position = hub + r * (p.xy - hub);
    world = vec3f(position,p.z);
    normal = vec3f(r * n.xy,n.z);
    material = 4.;
 } else if kind == 29. {
    // Pennants and bunting. Crease x is the distance from the pole or string, 0 to 1.
    let t = track.animation.x;
    let w = crease.x;
    let gust = sin(dot(p.xz, vec2f(.45, .3)) * 1.7 - 4.2 * t + w * 5.) + .45 * sin(dot(p.xz, vec2f(1.3, -.9)) - 9. * t + w * 9.);
    world.y += w * .1 * gust;
    world.x += w * .07 * gust;
    world.z += w * .13 * sin(dot(p.xz, vec2f(.45, .3)) * 1.7 - 4.2 * t + w * 5. + 1.2);
    material = 4.;
 } else if kind == 27. || kind == 28. || kind == 30. {
    // Fans. Crease carries height above the seat, arm lift, a per-fan seed and a waving arm.
    // Kinds 28 and 30 are the quads that only Low and up, or Medium and up, draw.
    // animation.z is the crowd's roar, 1 on a frag falling to 0 over two seconds.
    let t = track.animation.x;
    let roar = smoothstep(0., .25, track.animation.z);
    let lift = crease.x; let arm = crease.y; let seed = crease.z;
    let phase = 6.2832 * seed + .17 * p.z;
    if track.finish.w > .5 {
        // Colour variation builds towards the back of the stand. Keep
        // the lower seats in a common, cooler shade behind the riders.
        let upper = smoothstep(3.6, 8.5, p.y);
        let section = floor((p.z * track.layout_scale.y + 45.) / 8.4);
        let warm = .5 + .5 * sin(section * 2.4 + sign(p.x));
        let fabric = mix(vec3f(.76,.87,.95),vec3f(1.,.87,.72),warm);
        pigment *= mix(vec3f(.79,.85,.87), fabric, upper)
            * (1. + (.07 + .14 * upper) * (seed - .5));
    }
    // A slow ripple runs along the stand while each fan rocks on their own beat.
    let ripple = sin(.31 * p.z - .9 * t) * .5 + sin(.9 * p.z + .6 * t) * .2;
    let rock = sin(t * (1.1 + .6 * seed) + phase) + ripple;
    world.z += lift * lift * (.03 * rock + .05 * roar * sin(t * 5. + phase));
    world.x += lift * lift * .02 * sin(t * .8 + phase * 1.7) * (1. - roar);
    let hop = abs(sin(t * (6.5 + 3. * seed) + phase * 3.));
    world.y += roar * hop * (.05 + .12 * lift);
    // Arms go up for the roar and pump. A fan already waving keeps swinging at rest.
    world.y += arm * roar * (.74 + .1 * sin(t * 13. + phase));
    world.z += crease.w * lift * .09 * sin(t * (2.6 + seed) + phase) * (1. + 1.4 * roar);
    material = 4.;
 }
 var o:Out;
 o.clip=track.vp*vec4f(world,1.);o.world=world;o.crease=crease.xyz;o.has_crease=select(u32(crease.w),0u,kind>26.5 && kind<30.5);
 o.normal=normal;o.color=pigment;o.kind=material;
 // Instance 0 is the fixed arena. Instance 1 is boards and per-frame pieces such as
 // targets and reins, which keep their full colour. Fans take a little more calming.
 let fan = (kind>26.5 && kind<28.5) || (kind>29.5 && kind<30.5);
 o.calm = select(0., select(1., CALM_CROWD, fan), draw_index==0u) * track.layout_scale.z;
 o.sun=(track.sun*vec4f(world,1.)).xyz;return o;
}
fn line(x:f32,period:f32,width:f32)->f32 {
 let d=abs(fract(x/period+.5)-.5)*period;return 1.-smoothstep(width,width+max(.012,fwidth(x)),d);
}
// Fraction of a pixel covered by one painted stripe, in metres across the stripe.
// A distant line loses contrast as it narrows below a pixel, retaining its painted area.
fn painted_band(offset: f32, inner: f32, outer: f32, footprint: f32) -> f32 {
 let half_width = (inner + outer) * .5;
 let span = max(max(outer - inner, footprint), .0001);
 let low = max(offset - span * .5, -half_width);
 let high = min(offset + span * .5, half_width);
 return clamp((high - low) / span, 0., 1.);
}

// Integral of a repeating unit interval with its first 'duty' fraction painted.
fn painted_length(x: f32, duty: f32) -> f32 {
 return floor(x) * duty + min(fract(x), duty);
}
fn painted_repeat(phase: f32, duty: f32, footprint: f32) -> f32 {
 let span = max(footprint, .0001);
 let low = fract(phase) - span * .5;
 return clamp((painted_length(low + span, duty) - painted_length(low, duty)) / span, 0., 1.);
}
fn hash(p:vec2f)->f32 {let h=fract(vec3f(p.xyx)*vec3f(.1031,.1030,.0973));return fract((h.x+h.y+dot(h,h.yzx+33.33))*(h.z+dot(h,h.yzx+33.33)));}
fn noise(p:vec2f)->f32 {
 let cell=floor(p);let k=fract(p);let f=k*k*(3.-2.*k);
 return mix(mix(hash(cell),hash(cell+vec2f(1.,0.)),f.x),mix(hash(cell+vec2f(0.,1.)),hash(cell+1.),f.x),f.y);
}
// Mown infield turf and the club crest painted on it.
fn sd_line(p:vec2f,a:vec2f,b:vec2f)->f32 {
 let d=b-a;return length(p-a-d*clamp(dot(p-a,d)/dot(d,d),0.,1.));
}
fn sd_oval(p:vec2f,c:vec2f,r:vec2f)->f32 {return (length((p-c)/r)-1.)*min(r.x,r.y);}
// Returns the painted colour in rgb and its coverage in a.
fn crest(q:vec2f,aa:f32)->vec4f {
 let r=length(q);
 if r>1.+aa {return vec4f(0.);}
 let teal=vec3f(.13,.41,.40);let oxide=vec3f(.73,.275,.15);let cream=vec3f(.96,.88,.68);
 // An ostrich in profile: head, neck, body, plume and two legs.
 var d=sd_oval(q,vec2f(.13,-.5),vec2f(.1,.085));
 d=min(d,sd_line(q,vec2f(.11,-.44),vec2f(-.04,.02))-.058);
 d=min(d,sd_line(q,vec2f(.19,-.53),vec2f(.34,-.49))-.028);
 d=min(d,sd_oval(q,vec2f(-.12,.2),vec2f(.3,.2)));
 d=min(d,sd_oval(q,vec2f(-.43,.1),vec2f(.14,.075)));
 d=min(d,sd_oval(q,vec2f(-.36,.24),vec2f(.1,.06)));
 d=min(d,sd_line(q,vec2f(-.1,.36),vec2f(-.1,.72))-.032);
 d=min(d,sd_line(q,vec2f(.02,.36),vec2f(.09,.72))-.032);
 d=min(d,sd_line(q,vec2f(-.1,.72),vec2f(.0,.76))-.026);
 d=min(d,sd_line(q,vec2f(.09,.72),vec2f(.2,.76))-.026);
 var col=mix(teal,vec3f(.17,.50,.47),smoothstep(.0,.8,r));
 col=mix(col,cream,1.-smoothstep(-aa,aa,d));
 let eye=1.-smoothstep(-aa,aa,length(q-vec2f(.15,-.52))-.022);
 col=mix(col,vec3f(.1,.12,.12),eye);
 col=mix(col,cream,smoothstep(.79-aa,.79+aa,r));
 col=mix(col,oxide,smoothstep(.85-aa,.85+aa,r));
 col=mix(col,cream,smoothstep(.95-aa,.95+aa,r));
 return vec4f(col,1.-smoothstep(1.-aa,1.+aa,r));
}
// Distance between the light ray and each animated limb in the plane
// perpendicular to the sun. More distant receivers have softer edges.
fn rider_shade(p:vec3f, sun:vec3f)->f32 {
 var shade = 0.;
 for(var i=0u; i<u32(track.animation.y); i++) {
    let centre=track.riders[i].centre.xyz-p;
    let height=dot(centre,sun);
    let side=centre-sun*height;
    if height < -2. || height > 13. || dot(side,side) > 5. {continue;}
    for(var j=0u;j<9u;j++) {
       let bone=track.riders[i].bones[j];
       let start=bone.a.xyz-p;
       let axis=bone.b.xyz-bone.a.xyz;
       let lateral=axis-sun*dot(axis,sun);
       let base=start-sun*dot(start,sun);
       let t=clamp(-dot(base,lateral)/max(dot(lateral,lateral),.00001),0.,1.);
       let lift=dot(start+t*axis,sun);
       let radius=bone.a.w;
       if lift>0. && radius>0. {
          let edge=.035+lift*.025;
          let opacity=1.-smoothstep(max(0.,radius-edge),radius+edge,length(base+t*lateral));
          shade=max(shade,opacity*(1.-smoothstep(7.,13.,lift)));
       }
    }
 }
 return shade;
}
@fragment fn fs(i:Out)->@location(0) vec4f {
 let stencil=i.kind==64.; let surf=i.kind>=32. && !stencil; let kind=select(select(i.kind,i.kind-32.,surf),4.,stencil);
 let p=i.world;let n=normalize(i.normal);let aim=normalize(p-track.eye.xyz);
 let sun_dir=normalize(vec3f(-.58,.68,-.52));
 if (kind>7.5 && kind<8.5) || (kind>20.5 && kind<21.5) || kind>23.5 {
    let h=clamp(aim.y,0.,1.);let high=pow(h,.56);
    var sky=mix(vec3f(.965,.817,.634),vec3f(.27,.59,.66),high);
    if kind>20.5 {sky=mix(vec3f(.94,.83,.65),vec3f(.42,.63,.73),high);}
    if kind>23.5 {sky=mix(vec3f(.98,.77,.57),vec3f(.30,.52,.63),high);}
    // A dome can carry a tint; the old ones are white.
    sky*=i.color;
    let q=aim.xz/max(.07,aim.y+.08);
    let wisps=noise(q*vec2f(1.5,6.))+noise(q*vec2f(4.,13.))*.36;
    sky=mix(sky,vec3f(.96,.88,.72),smoothstep(.86,1.14,wisps)*smoothstep(.015,.13,h)*.29);
    let disk=dot(aim,sun_dir);
    sky+=vec3f(.25,.14,.05)*pow(max(disk,0.),30.);
    return vec4f(mix(sky,vec3f(1.,.94,.72),smoothstep(.9988,.9991,disk)),1.);
 }
 if kind>22.5 {
    let across=dot(p.xz,vec2f(.684,-.730));
    let h=p.y-3.72;
    let grain=noise(vec2f(across,h)*7.5)-.5;
    let window=across+h*.68;
    let spill=1.-smoothstep(.55,3.4,abs(window-.8));
    let bars=1.-smoothstep(.024,.10,abs(fract(window*.66)-.5));
    let sky=vec3f(.69,.78,.81);
    let sun=vec3f(1.07,1.03,.88);
    let tone=i.color*mix(sky,sun,spill*(1.-.5*bars)) +.019*grain;
    return vec4f(tone,1.);
 }
 if (kind>9.5 && kind<10.5) || kind>21.5 {
    let stream=p.z*.045+2.8*noise(p.xz*.018);
    let crust=noise(p.xz*.19)*.045+noise(p.xz*.047)*.07;
    let wash=smoothstep(.75,.99,noise(vec2f(p.x*.018,stream)));
    let soil=mix(vec3f(.77,.64,.47),vec3f(.88,.77,.62),crust*5.+wash*.18);
    if kind>21.5 {return vec4f(i.color*(.9+.18*crust)+.035*wash,1.);}
    return vec4f(mix(soil,vec3f(.87,.75,.63),smoothstep(72.,350.,distance(track.eye.xyz,p))*.65),1.);
 }
 if kind>8.5 && kind<9.5 {
    let az=atan2(p.z,p.x);
    let bed=p.y+2.*sin(az*4.)+.85*noise(p.xz*.16);
    let seams=smoothstep(.73,.96,noise(vec2f(az*21.,bed*1.54)));
    let gullies=noise(vec2f(az*191.+noise(vec2f(az*24.,p.y*.075)),p.y*.041));
    let face=abs(dot(n,normalize(vec3f(.55,.62,-.71))));
    let rock=i.color*(.72+.26*face+.12*gullies+.05*noise(p.xz*.31)-.095*seams);
    return vec4f(mix(rock,vec3f(.78,.70,.63),smoothstep(90.,340.,distance(track.eye.xyz,p))*.74),1.);
 }
 let paper=vec3f(.95,.85,.64);let oxide=vec3f(.73,.275,.15);let teal=vec3f(.13,.41,.40);let asphalt=vec3f(.32,.34,.31);
 var c=i.color;
 var polish=0.;
 let grain=noise(p.xz*2.1)*.04+noise(p.xz*.13)*.056;
 let material=textureSample(surface,repeating,p.xz*.13).rgb;
 // Keep the course markings in authored coordinates and the grain in world metres.
 let layout_pos=p.xz*track.layout_scale.xy;
 let radial=length(vec2f(layout_pos.x,layout_pos.y-clamp(layout_pos.y,-43.,43.)));
 if kind>4.5 && kind<5.5 {
    if p.y>2.85 {discard;}
    let u=select(p.x,p.z,abs(n.x)>.5);
    if max(line(u,5.,.055),line(p.y,1.20,.045))<.6 {discard;}
    c=vec3f(.28,.35,.32);
 } else if kind<.5 {
    let route=abs(layout_pos.x-5.2*sin(layout_pos.y*.047));
    c=vec3f(.82,.74,.57)+(material.r-.58)*.25+grain*.6-.027;
    let road=smoothstep(9.8,10.25,route)*(1.-smoothstep(19.8,20.25,route));
    c=mix(c,asphalt+grain+(material.b-.5)*.17,road);
    let apron=smoothstep(37.,39.,radial)*(1.-smoothstep(62.,64.,radial));
    c=mix(c,oxide*.85*(1.+.34*(material.b-.49)+.22*(material.r-.62))+grain,apron);
    // The infield is mown in alternating bands, ragged where it meets the dust.
    // The ragged edge lies within 1.5 m of 36.5 m, so nothing outside 38 m is lawn.
    if radial<38. {
        let lawn=(1.-smoothstep(32.,36.5,radial+3.*(noise(p.xz*.17)-.5)))*(1.-road);
        let mow=smoothstep(.45,.55,abs(fract(p.x*.155)-.5)*2.);
        var blades=.5;
        if track.animation.w>1.5 {blades=noise(p.xz*vec2f(2.4,5.))*.5+noise(p.xz*.9)*.5;}
        let turf=mix(vec3f(.36,.48,.25),vec3f(.47,.57,.30),mow)*(.9+.2*blades)+(material.r-.58)*.18;
        c=mix(c,turf,lawn*.95);
    }
    let crest_q=(layout_pos-vec2f(0.,69.*sign(p.z)))/5.4;
    let crest_paint=crest(crest_q,max(fwidth(crest_q.x),fwidth(crest_q.y)));
    c=mix(c,crest_paint.rgb*(.96+.06*grain),crest_paint.a*.94);
    let route_span = fwidth(route);
    let ground_span = fwidth(layout_pos);
    c=mix(c,paper,painted_band(route-10.65,.085,.105,route_span)*.89);
    let lane=painted_band(route-18.9,.1025,.1225,route_span)*painted_repeat(layout_pos.y*.11,.425,ground_span.y*.11);
    c=mix(c,paper,lane);
    c=mix(c,paper,painted_band(radial-40.,.105,.125,fwidth(radial))*.9);
    let grid = painted_band(layout_pos.y-35.1,1.1,1.1,ground_span.y) * painted_band(layout_pos.x+3.,6.,6.,ground_span.x);
    if grid > 0. {
        let x_check = painted_repeat(layout_pos.x/2.2,.5,ground_span.x/2.2);
        let z_check = painted_repeat(layout_pos.y/2.2,.5,ground_span.y/2.2);
        c=mix(c,mix(asphalt,paper,x_check+z_check-2.*x_check*z_check),grid);
    }
 } else if kind<1.5 {
    c=mix(vec3f(.64,.62,.52),oxide,step(.5,fract((p.x+p.z)*.085)));
    c=mix(c,paper,smoothstep(.95,1.12,p.y));
 } else if kind<2.5 {
    // Stagger the joints of each plywood course. The grain runs along a sheet.
    let across = p.y * .73 + abs(p.x) * .43;
    let row = floor(across / .58);
    let u = select(p.z, p.x, abs(n.z) > abs(n.x));
    let run = u + row * 2.17;
    let sheet = hash(vec2f(floor(run / 4.8), row));
    let veneer = textureSample(surface, repeating, vec2f(u * .11 + sheet, across * .84)).r;
    let long_seam = line(across, .58, .012);
    let joint_gap = abs(fract(run / 4.8 + .5) - .5) * 4.8;
    let joint = 1. - smoothstep(.014, .014 + max(.012, fwidth(u)), joint_gap);
    let detail = 1. - smoothstep(.045, .30, max(fwidth(across), fwidth(u)));
    c = mix(vec3f(.62,.41,.25), vec3f(.84,.63,.40), .18 + .56 * sheet + .24 * veneer);
    c *= 1. + (veneer - .53) * .29 - detail * max(long_seam * .27, joint * .20);
    c=mix(c,teal,smoothstep(8.25,8.32,p.y));
    c=mix(c,paper,1.-smoothstep(.07,.12,abs(p.y-8.55)));
 } else if kind<3.5 || (kind>6.5 && kind<7.5) {
    if n.y>.7 {
        c=mix(asphalt,vec3f(.67,.62,.48),.34)+grain;
        c=mix(c,paper,line(p.z-.3,5.4,.06)*.32);
    } else {
        let u = select(p.x, p.z, abs(n.x) > .55);
        let wall = vec2f(u, p.y);
        let enamel = textureSample(surface, repeating, wall * vec2f(.20,.45)).rg;
        let relief = 1. - smoothstep(.035, .18, fwidth(u));
        let flute = cos(u * (6.283185 / .39));
        c = teal * (1. + relief * (.095 * flute - .14 * max(0., -flute)));
        let band = 1. - smoothstep(.12,.16,abs(p.y-2.52));
        let trim = 1. - smoothstep(.10,.13,abs(p.y-2.79));
        c = mix(mix(c, paper, band), oxide, trim);
        // Salt collects at the foot of the sheds. Scuffs break up the enamel
        // and painted stripes where the track grit meets the lower wall.
        let dust = 1. - smoothstep(.08,.90,p.y + (enamel.r - .5) * .56);
        let chip = smoothstep(.61,.76,enamel.g + .09 * flute * relief);
        c = mix(c, vec3f(.53,.42,.29), dust * (.19 + .48 * chip));
        c *= .89 + .21 * enamel.r;
    }
 } else if kind>5.5 && kind<6.5 {
    c=mix(vec3f(.66,.32,.19),vec3f(.75,.39,.21),noise(vec2f(radial*4.,(p.x+p.z)*.023)))+grain*.34;
    let across = fwidth(radial);
    var paint = 0.;
    for(var k=0;k<4;k++){
        let lane = 48. + f32(k)*3.7;
        paint += painted_band(radial-lane,.0825,.1025,across);
    }
    c=mix(c,paper,clamp(paint,0.,1.)*.8);
    c+=(textureSample(surface,repeating,vec2f(radial*.24,(p.x+p.z)*.068)).g-.50)*.15;
    // Loose grit and clods lie the same way in every direction, so the clay keeps
    // a grain at the saddle's grazing angle rather than only streaks along the lanes.
    // The mipmapped, anisotropic texture fades the grain before it can shimmer.
    let crumb=textureSample(surface,repeating,mat2x2f(.8,.6,-.6,.8)*p.xz*.31).b;
    c*=1.+.40*(material.b-.49)+.22*(material.r-.62)+.30*(crumb-.49);
    // Rubbed-in streaks follow the lanes, with hoof pits scattered where riders land.
    // Low and Ultra low leave the lanes clean. Pits fade out before they shrink below a pixel.
    if track.animation.w>1.5 {
        let streak=smoothstep(.55,.9,noise(vec2f(radial*1.6,(p.x+p.z)*.045)));
        let grid=p.xz*1.7;
        let cell=floor(grid);
        let footprint=max(fwidth(grid.x),fwidth(grid.y));
        let rim=length(fract(grid)-.5);
        let pit=step(.972,hash(cell))*(1.-smoothstep(.1,.22+footprint*.5,rim))*(1.-smoothstep(.15,.45,footprint));
        c*=1.-.09*streak-.16*pit;
        // The harrow leaves fine ridges along the lanes. Seen edge-on they keep their
        // width across the track, so they stay sharp far ahead; each wave fades out
        // before it is too fine for the pixels across it.
        let rake=radial*vec2f(7.,11.3);
        let rake_span=fwidth(rake.x);
        let tines=noise(vec2f(radial*1.3,(p.x+p.z)*.21));
        let ridge=cos(6.283185*rake.x)*(1.-smoothstep(.18,.42,rake_span))
            +.6*cos(6.283185*rake.y+2.*tines)*(1.-smoothstep(.11,.26,rake_span));
        c*=1.+.10*ridge*(.35+.65*tines);
    }
    if track.finish.x > .5 {
        // Polished lines inside the bends break up into the surrounding dust.
        let eroded = textureSample(surface,repeating,p.zx*.57).rg;
        let lane = abs(radial - 52. + .46 * (eroded.x-.5));
        let wear = (1.-smoothstep(.38,2.7,lane)) * (.56 + .44*eroded.y);
        c = mix(c,c*vec3f(.76,.79,.83),wear);
        // Only compacted clay catches the light. Keep the lane paint matte.
        polish = .11 * wear * (1.-clamp(paint,0.,1.));
    }
    let kerb=painted_band(radial-46.7,.415,.455,across);
    let kerb_phase = (p.x+p.z)*.14;
    c=mix(c,mix(oxide,paper,painted_repeat(kerb_phase,.5,fwidth(kerb_phase))),kerb);
 }
 if kind>10.5 {
    let grain2=noise(p.xz*.47)+.36*noise(p.xz*2.3);
    if kind<11.5 {
        let bed=p.x-9.*sin(p.z*.052);
        let bank=smoothstep(6.,16.,abs(bed));
        // The dry wash follows the bend. Gravel streaks collect in the channel
        // while the quieter margins expose cracked alluvial clay.
        let deposit=textureSample(surface,repeating,vec2f(p.z*.12,bed*.28)+grain2*.053).rgb;
        let clay=material.r-.62;
        let gravel=deposit.b-.49;
        let silt=deposit.g-.48;
        let wash=vec3f(.58,.44,.34)+.08*silt+.16*gravel+.18*clay;
        let floodplain=vec3f(.80,.61,.44)+.35*clay+.09*gravel;
        c=mix(wash,floodplain,bank)+.07*grain2+.017;
        // Pale salt crust on the plain and a darker, damp-stained clay in old flood pools.
        let crust=smoothstep(.66,.84,noise(p.xz*.07+5.));
        let pool=smoothstep(.58,.80,noise(p.xz*.045+11.));
        c=mix(c,vec3f(.89,.80,.67),.30*crust*bank);
        c=mix(c,c*vec3f(.80,.74,.70),.42*pool*bank);
        // Small worn stones settle in pockets of the bed. Keep each stone
        // inside its cell and fade the relief before it becomes subpixel.
        let grid=vec2f(p.z+.31*bed,bed-.24*p.z)*3.8;
        let cell=floor(grid);
        let seed=hash(cell);
        let jitter=vec2f(hash(cell+13.),hash(cell+37.))-.5;
        let stone=fract(grid)-.5-.56*jitter;
        let axis=normalize(vec2f(1.,2.7*jitter.x));
        let shape=vec2f(dot(stone,axis),dot(stone,vec2f(-axis.y,axis.x))*(1.3+.4*seed));
        let radius=.115+.14*jitter.y;
        let dist=length(shape);
        let footprint=max(fwidth(grid.x),fwidth(grid.y));
        let edge=clamp(footprint*.62,.018,.16);
        let mask=(1.-smoothstep(radius-edge,radius+edge,dist))*(1.-smoothstep(.7*radius,1.7*radius,footprint));
        let pocket=smoothstep(.42+.23*bank,.83,seed+.78*(grain2-.66));
        let facet=clamp(.5-dot(stone,vec2f(.73,.68))/(2.*radius),0.,1.);
        c+=mask*pocket*(vec3f(.27,.25,.23)*facet-.10+.075*jitter.x);
    } else if kind<12.5 {
        let path=abs(p.x-8.*sin(p.z*.057));
        let turf=noise(p.xz*.077)+.30*noise(p.xz*.31);
        let grasses=mix(vec3f(.46,.49,.26),vec3f(.72,.66,.35),smoothstep(.24,.91,turf));
        c=mix(vec3f(.68,.53,.37),grasses,smoothstep(4.,13.,path+grain2*2.))+.10*(grain2-.45)+.15*(material.r-.5);
        // Bleached grass, bare earth and darker tussock mottling vary the plain.
        let bare=smoothstep(.56,.80,noise(p.xz*.037+7.));
        let bleach=smoothstep(.45,.78,noise(p.xz*.081+3.));
        c=mix(c,vec3f(.77,.63,.44),.55*bare);
        c=mix(c,c*vec3f(1.16,1.07,.84)+.03,.45*bleach*(1.-bare));
        if track.animation.w>1.5 {
            let tussock=smoothstep(.55,.85,noise(p.xz*1.7+noise(p.xz*.4)*2.));
            let trail=1.-smoothstep(.0,.045,abs(noise(p.xz*.11)-.5));
            c=mix(c,c*vec3f(.72,.74,.55),.50*tussock*(1.-bare));
            c=mix(c,vec3f(.74,.62,.45),.55*trail);
        }
    } else if kind<14.5 {
        let plane=select(p.zy,p.xy,abs(n.z)>.5);
        let along=plane.x;
        let steep=1.-smoothstep(.55,.9,n.y);
        let tier=track.animation.w;
        if kind>13.8 {
            // Dune banks keep a soft ripple.
            let seam=noise(vec2f((p.x+p.z)*.14,p.y*2.+noise(p.xz*.23)));
            let folds=p.y+.048*p.z+.11*p.x+.44*noise(p.xz*.086);
            let bedding=sin(folds*2.7)+.49*sin(folds*6.7)+.18*sin(folds*14.);
            let laminations=smoothstep(.64,.86,bedding);
            let weathering=textureSample(surface,repeating,plane*vec2f(.21,.34)).r-.5;
            c=i.color*(.81+.18*grain2+.10*noise(plane*.72)-.12*smoothstep(.7,.94,seam));
            c=mix(c,vec3f(.81,.58,.37),.42*laminations*(1.-.65*abs(n.y)));
            c+=vec3f(.12,.08,.045)*bedding+.20*weathering;
        } else {
            // Sandstone and shale. Layers dip gently with the world, wander with noise and each
            // takes its own tint. Overlay skins (kind 13.5) carry their layers in vertex colour.
            let skin=kind>13.2;
            c=i.color*(.88+.14*grain2+.07*noise(plane*.72));
            if !skin {
                let dip=p.y-.034*p.x-.021*p.z;
                let h=dip+.30*(noise(vec2f(along*.21,dip*.5))-.5)*2.+.55*(noise(p.xz*.06)-.5);
                let layer=h/.62;
                let k=floor(layer);
                let f=fract(layer);
                let r=hash(vec2f(k,3.7));
                let q=hash(vec2f(k,19.1));
                var tint=mix(vec3f(.90,.82,.78),vec3f(1.15,.90,.74),r);
                tint=mix(tint,vec3f(.78,.70,.72),step(.86,q));
                tint=mix(tint,vec3f(1.12,1.05,.90),step(q,.14));
                let hard=smoothstep(.3,.7,hash(vec2f(k,41.3)));
                // A shadowed undercut under each hard layer, a lit lip on its top edge.
                let under=1.-.14*(1.-smoothstep(0.,.14,f))*(.5+hard)*steep;
                let lip=1.+.10*smoothstep(.88,1.,f)*hard*steep;
                c*=mix(vec3f(1.),tint,.75)*under*lip;
                c*=1.+.05*sin(h*19.+3.*noise(plane*.3));
            }
            if tier>1.5 {
                // Desert varnish runs down steep faces; hairline cracks and a dark foot.
                let streak=noise(vec2f(along*2.6+3.*noise(vec2f(along*.5,p.y*.1)),p.y*.11));
                let varnish=smoothstep(.64,.90,streak)*steep*smoothstep(.3,3.2,p.y);
                c=mix(c,c*vec3f(.62,.55,.57),.55*varnish);
                let hair=abs(noise(vec2f(along*1.7,p.y*.045+.2*noise(vec2f(along*.3,p.y*.2))))-.5);
                c*=1.-.30*(1.-smoothstep(.0,.008+fwidth(p.y)*.25,hair))*steep*smoothstep(.2,1.5,p.y);
                let weathering=textureSample(surface,repeating,plane*vec2f(.21,.34)).r-.5;
                c+=.15*weathering;
            }
            c*=.74+.26*smoothstep(-.1,1.2,p.y);
            c=mix(c,vec3f(.86,.69,.50)*(.9+.2*grain2),.5*smoothstep(.78,.96,n.y));
        }
    } else if kind<15.5 {
        let u=select(p.x,p.z,abs(n.x)>.5);
        c=i.color*(.92+.15*noise(vec2f(u*.5,p.y*20.))-.19*line(p.y,.32,.015));
        if n.y<.7 {c=mix(c,paper,.73*(1.-smoothstep(.07,.14,abs(p.y-1.7))));}
    } else if kind<16.5 {
        c=i.color*(.79+.2*line(p.x,.27,.035)+.19*noise(p.xz*.4));
    } else if kind<17.5 {
        let row=floor(p.y/.65);let u=select(p.x,p.z,abs(n.x)>.5)+.63*row;
        c=i.color*(.86+.15*grain2-.16*max(line(u,1.24,.033),line(p.y,.65,.028)));
    } else if kind>18.5 && kind<19.5 {
        // Straw bales: fibres run across the bale, with darker pressed seams.
        let top=n.y>.7;
        let u=select(dot(p.xz,vec2f(n.z,-n.x)),p.x,top);
        let w=select(p.y,p.z,top);
        let fibre=noise(vec2f(u*2.6,w*38.))*.6+noise(vec2f(u*9.,w*70.))*.4;
        c=i.color*(.76+.40*fibre);
        c=mix(c,i.color*.6,smoothstep(.55,.9,noise(vec2f(u*.9+p.y*.3,w*6.)))*.5);
    } else if kind>19.5 && kind<20.5 {
        // Flush ground detail: mud plates, pebbles, rubble and dust. Vertex colour carries the shading.
        c=i.color*(.90+.20*noise(p.xz*6.1)+.06*grain2);
        if kind>20.2 {
            // Mown turf: broad stripes one way and a mottle over them.
            let stripe=smoothstep(-.25,.25,sin((p.x+p.z)*.2));
            c=i.color*(.82+.10*stripe+.18*noise(p.xz*.8)+.08*noise(p.xz*7.));
        }
    } else {
        c=i.color*(.86+.14*grain2);
        if n.y>.7 {c=mix(c,paper,.35*line(p.x+p.z,4.5,.07));}
    }
 }
 if stencil {
    if textureSample(board_ink,repeating,i.color.xy).a<.39 {discard;}
    c=vec3f(.99,.94,.77);
 }
 if surf {
    // Survey paint follows the two useful riding heights on the actual bank face.
    let pigment=select(teal,vec3f(.42,.18,.105),kind>13.5);
    let wear=.89-.33*noise(p.zy*vec2f(3.6,7.));
    let band=1.-smoothstep(.13,.16+fwidth(p.y),abs(p.y-2.18));
    let upper=1.-smoothstep(.085,.11+fwidth(p.y),abs(p.y-4.55));
    let dash=1.-smoothstep(.31,.37,abs(fract(p.z*.16+.5)-.5));
    c=mix(c,pigment,wear*band);
    c=mix(c,paper,wear*max(upper*dash,band*line(p.z,6.25,.18)));
 }
 let uv=i.sun.xy*vec2f(.5,-.5)+.5;
 let static_light=textureSampleCompareLevel(sunlight,shadow_sampler,uv,i.sun.z-.00038);
 var light=static_light;
 if track.finish.y > .5 {
    let texel = .85 / vec2f(textureDimensions(sunlight));
    let cross = texel * vec2f(1.,-1.);
    let depth = i.sun.z-.00038;
    light = (2.*light
        + textureSampleCompareLevel(sunlight,shadow_sampler,uv+texel,depth)
        + textureSampleCompareLevel(sunlight,shadow_sampler,uv-texel,depth)
        + textureSampleCompareLevel(sunlight,shadow_sampler,uv+cross,depth)
        + textureSampleCompareLevel(sunlight,shadow_sampler,uv-cross,depth)) / 6.;
 }
 if CAST_RIDERS {light*=(1.-.88*rider_shade(p,sun_dir));}
 let diffuse=max(0.,dot(n,sun_dir));
 var lit=c*(vec3f(.49,.58,.66)+vec3f(.65,.53,.37)*diffuse*light);
 if kind>4.2 && kind<4.3 {
    // Cloth lets the sun through: either face is lit, and its own shade does not fall on it.
    lit=c*(vec3f(.49,.58,.66)+vec3f(.65,.53,.37)*(.42+.3*abs(dot(n,sun_dir))));
 }
 if track.finish.y > .5 {
    lit += c * vec3f(.096,.052,.021) * (1.-max(n.y,0.)) * (1.-.6*diffuse);
 }
 let crease_span = fwidth(i.crease);
 if track.finish.x > .5 && !stencil {
    let close = 1.-smoothstep(9.,46.,distance(track.eye.xyz,p));
    let grain_uv = p.xz + p.y * vec2f(.43,.91);
    let tooth = textureSample(surface,repeating,grain_uv*.84).r;
    let enamel = (kind>2.5 && kind<3.5) || (kind>6.5 && kind<7.5);
    if enamel {
        let view = normalize(track.eye.xyz-p);
        let gloss = pow(max(0.,dot(n,normalize(view+sun_dir))),22.);
        lit += vec3f(.23,.19,.13)*gloss*light*close*(.55+tooth);
    } else if kind > 4.125 && kind < 4.375 {
        // REIN_LEATHER (4.25): the rubbed edges move with the strap. Fade
        // them as the face narrows instead of sliding world grain over it.
        let rim = smoothstep(.48,1.,abs(2.*i.crease.x-1.));
        polish = .24 * rim * (1.-smoothstep(.12,.50,crease_span.x));
    } else if n.y > .55 {
        lit *= 1.+.15*close*(tooth-.58);
    }
    if polish > 0. {
        // A broad, warm reflection at grazing angles, muted in shade.
        let grazing = 1.-clamp(dot(n,-aim),0.,1.);
        let sun = smoothstep(.35,.95,dot(aim,reflect(sun_dir,n)));
        let sheen = (.25+.75*grazing*grazing) * (.55+.45*sun);
        lit = mix(lit,paper,polish*sheen*close*(.25+.75*light));
    }
 }
 for(var k=0u;k<4u;k++){let f=track.flashes[k];if f.pos.w>0. {let d=f.pos.xyz-p;let fall=max(0.,1.-length(d)/f.pos.w);
    lit+=f.color.xyz*fall*fall*(.16+.62*max(0.,dot(n,d/max(length(d),.001))));}}
 // Screen-space distance to selected physical edges, measured in pixels.
 let edge=i.crease/max(crease_span,vec3f(.0001));
 let px=min(edge.x,min(edge.y,edge.z)); let range=distance(track.eye.xyz,p);
 let ink=(1.-smoothstep(.45,1.6,px))*(1.-smoothstep(38.,115.,range))*track.eye.w;
 if i.has_crease != 0u { lit=mix(lit,vec3f(.061,.067,.061),ink*.81); }
 var haze=smoothstep(65.,255.,range)*.27;
 if track.finish.z > .5 {
    // Keep the riding line clear. Backlit dust separates the far stands.
    let forward = max(0.,dot(normalize(p-track.eye.xyz),sun_dir));
    let dust = (1.-smoothstep(2.,24.,p.y))*smoothstep(42.,135.,range);
    haze += dust*(.09+.11*forward*forward);
 }
 let air = track.layout_scale.w;
 let dusk = air < 0.;
 if dusk {
    // The last light comes low over the rim and catches every edge turned from the eye.
    let glance = 1.-max(0.,dot(n,normalize(track.eye.xyz-p)));
    lit += vec3f(.30,.115,.03)*glance*glance*glance*(.35+.65*smoothstep(0.,14.,p.y));
 }
 var shown = mix(lit,select(vec3f(.90,.76,.60),vec3f(.46,.24,.17),dusk),haze);
 if air > 0. {
    // Heat off the salt: far, low ground wavers, and pools like water that is not there.
    let far = smoothstep(55.,150.,range)*(1.-smoothstep(.4,5.,p.y));
    let t = track.animation.x*air;
    let wave = noise(vec2f(dot(p.xz,vec2f(.21,.13))+t*.6,p.y*2.4-t*1.7));
    shown = mix(shown,vec3f(.80,.88,.93),air*far*smoothstep(.52,.78,wave)*.34);
    shown *= 1.+air*far*(wave-.5)*.16;
 }
 // The riding surfaces and their paint keep their contrast at every distance.
 let underfoot = kind<.5 || (kind>5.5 && kind<6.5);
 let calm = i.calm * smoothstep(CALM_NEAR,CALM_FAR,range) * smoothstep(CALM_LOW,CALM_HIGH,p.y)
    * select(1.,0.,underfoot || stencil);
 let luma = dot(shown,vec3f(.299,.587,.114));
 shown = mix(shown,vec3f(luma),CALM_GREY*calm);
 shown = mix(shown,select(CALM_TONE,vec3f(.33,.27,.26),dusk),CALM_WASH*calm);
 return vec4f(shown,1.);
}

@fragment fn energy_fs(i:Out)->@location(0) vec4f {
    if i.normal.y < -.5 {
        let radius = length(vec2f(i.kind, i.normal.z));
        let opacity = (1.-smoothstep(.03,1.,radius)) * i.normal.x;
        return vec4f(i.color, opacity);
    }
    let d=select(abs(i.kind),length(vec2f(i.kind,i.normal.z)),i.normal.y>.5);
    let hot=1.-smoothstep(.08,.38,d);
    let sheath=1.-smoothstep(.14,.90,d);
    let alpha=(.28*pow(1.-min(d,1.),2.)+.72*sheath)*i.normal.x;
    return vec4f(mix(i.color,vec3f(1.,.995,.92),hot),alpha);
}
