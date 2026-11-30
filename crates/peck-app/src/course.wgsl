struct Flash { pos:vec4f, color:vec4f };
struct Track { vp:mat4x4f, flashes:array<Flash,4>, sun:mat4x4f, eye:vec4f };
@group(0) @binding(0) var<uniform> track:Track;
@group(0) @binding(1) var sunlight:texture_depth_2d;
@group(0) @binding(2) var shadow_sampler:sampler_comparison;
@group(0) @binding(3) var surface:texture_2d<f32>;
@group(0) @binding(4) var repeating:sampler;
@group(0) @binding(5) var board_ink:texture_2d<f32>;
struct Out { @builtin(position) clip:vec4f, @location(0) world:vec3f, @location(1) normal:vec3f, @location(2) color:vec3f, @location(3) kind:f32, @location(4) sun:vec3f, @location(5) crease:vec3f, @location(6) @interpolate(flat) has_crease:u32 };
@vertex fn vs(@location(0) p:vec3f,@location(1) n:vec3f,@location(2) c:vec3f,@location(3) kind:f32,@location(4) crease:vec4f)->Out {
 var o:Out; o.clip=track.vp*vec4f(p,1.);o.world=p;o.crease=crease.xyz;o.has_crease=u32(crease.w);o.normal=n;o.color=c;o.kind=kind;
 o.sun=(track.sun*vec4f(p,1.)).xyz;return o;
}
fn line(x:f32,period:f32,width:f32)->f32 {
 let d=abs(fract(x/period+.5)-.5)*period;return 1.-smoothstep(width,width+max(.012,fwidth(x)),d);
}
fn hash(p:vec2f)->f32 {let h=fract(vec3f(p.xyx)*vec3f(.1031,.1030,.0973));return fract((h.x+h.y+dot(h,h.yzx+33.33))*(h.z+dot(h,h.yzx+33.33)));}
fn noise(p:vec2f)->f32 {
 let cell=floor(p);let k=fract(p);let f=k*k*(3.-2.*k);
 return mix(mix(hash(cell),hash(cell+vec2f(1.,0.)),f.x),mix(hash(cell+vec2f(0.,1.)),hash(cell+1.),f.x),f.y);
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
 let grain=noise(p.xz*2.1)*.04+noise(p.xz*.13)*.056;
 let material=textureSample(surface,repeating,p.xz*.13).rgb;
 let radial=length(vec2f(p.x,p.z-clamp(p.z,-43.,43.)));
 if kind>4.5 && kind<5.5 {
    if p.y>2.85 {discard;}
    let u=select(p.x,p.z,abs(n.x)>.5);
    if max(line(u,5.,.055),line(p.y,1.20,.045))<.6 {discard;}
    c=vec3f(.28,.35,.32);
 } else if kind<.5 {
    let route=abs(p.x-5.2*sin(p.z*.047));
    c=vec3f(.82,.74,.57)+(material.r-.58)*.25+grain*.6-.027;
    let road=smoothstep(9.8,10.25,route)*(1.-smoothstep(19.8,20.25,route));
    c=mix(c,asphalt+grain+(material.b-.5)*.17,road);
    let apron=smoothstep(37.,39.,radial)*(1.-smoothstep(62.,64.,radial));
    c=mix(c,oxide*.85+grain,apron);
    c=mix(c,paper,(1.-smoothstep(.06,.13,abs(route-10.65)))*.89);
    let lane=(1.-smoothstep(.065,.16,abs(route-18.9)))*(1.-smoothstep(.40,.45,fract(p.z*.11)));
    c=mix(c,paper,lane);
    c=mix(c,paper,(1.-smoothstep(.07,.16,abs(radial-40.)))*.9);
    let grid=select(0.,1.,p.z>34. && p.z<36.2 && abs(p.x+3.)<6.);
    c=mix(c,mix(asphalt,paper,step(.5,fract((floor(p.x/1.1)+floor(p.z/1.1))*.5))),grid);
 } else if kind<1.5 {
    c=mix(vec3f(.64,.62,.52),oxide,step(.5,fract((p.x+p.z)*.085)));
    c=mix(c,paper,smoothstep(.95,1.12,p.y));
 } else if kind<2.5 {
    let along=p.y*.73+abs(p.x)*.43;
    let boards=line(along,.58,.012);
    c=mix(vec3f(.67,.44,.25),vec3f(.80,.59,.35),noise(vec2f(p.z*.45,along*8.)));
    c*=1.-boards*.25;
    c=mix(c,teal,smoothstep(8.25,8.32,p.y));
    c=mix(c,paper,1.-smoothstep(.07,.12,abs(p.y-8.55)));
 } else if kind<3.5 || (kind>6.5 && kind<7.5) {
    if n.y>.7 {
        c=mix(asphalt,vec3f(.67,.62,.48),.34)+grain;
        c=mix(c,paper,line(p.z-.3,5.4,.06)*.32);
    } else {
        let u=select(p.x,p.z,abs(n.x)>.55);
        c=mix(teal,teal*.80,line(u,.39,.033)*.72);
        c=mix(c,paper,1.-smoothstep(.12,.16,abs(p.y-2.52)));
        c=mix(c,oxide,1.-smoothstep(.10,.13,abs(p.y-2.79)));
    }
 } else if kind>5.5 && kind<6.5 {
    c=mix(vec3f(.66,.32,.19),vec3f(.75,.39,.21),noise(vec2f(radial*4.,(p.x+p.z)*.023)))+grain*.34;
    for(var k=0;k<4;k++){let lane=48.+f32(k)*3.7;c=mix(c,paper,(1.-smoothstep(.055,.13,abs(radial-lane)))*.8);}
    c+=(textureSample(surface,repeating,vec2f(radial*.24,(p.x+p.z)*.068)).g-.50)*.23;
    let kerb=1.-smoothstep(.35,.52,abs(radial-46.7));
    c=mix(c,mix(paper,oxide,step(.5,fract((p.x+p.z)*.14))),kerb);
 }
 if kind>10.5 {
    let grain2=noise(p.xz*.47)+.36*noise(p.xz*2.3);
    if kind<11.5 {
        let bed=p.x-9.*sin(p.z*.052);
        let stones=noise(p.xz*1.8);
        c=mix(vec3f(.58,.44,.34),vec3f(.80,.61,.44),smoothstep(6.,16.,abs(bed)))+.07*grain2+.035*stones;
    } else if kind<12.5 {
        let path=abs(p.x-8.*sin(p.z*.057));
        let turf=noise(p.xz*.077)+.30*noise(p.xz*.31);
        let grasses=mix(vec3f(.46,.49,.26),vec3f(.72,.66,.35),smoothstep(.24,.91,turf));
        c=mix(vec3f(.68,.53,.37),grasses,smoothstep(4.,13.,path+grain2*2.))+.10*(grain2-.45)+.15*(material.r-.5);
    } else if kind<14.5 {
        let plane=select(p.zy,p.xy,abs(n.z)>.5);
        let seam=noise(vec2f((p.x+p.z)*.14,p.y*2.+noise(p.xz*.23)));
        let folds=p.y+.048*p.z+.11*p.x+.44*noise(p.xz*.086);
        let bedding=sin(folds*2.7)+.49*sin(folds*6.7)+.18*sin(folds*14.);
        let laminations=smoothstep(.64,.86,bedding);
        let weathering=textureSample(surface,repeating,plane*vec2f(.21,.34)).r-.5;
        c=i.color*(.81+.18*grain2+.10*noise(plane*.72)-.12*smoothstep(.7,.94,seam));
        c=mix(c,vec3f(.81,.58,.37),.42*laminations*(1.-.65*abs(n.y)));
        c+=vec3f(.12,.08,.045)*bedding+.20*weathering;
    } else if kind<15.5 {
        let u=select(p.x,p.z,abs(n.x)>.5);
        c=i.color*(.92+.15*noise(vec2f(u*.5,p.y*20.))-.19*line(p.y,.32,.015));
        if n.y<.7 {c=mix(c,paper,.73*(1.-smoothstep(.07,.14,abs(p.y-1.7))));}
    } else if kind<16.5 {
        c=i.color*(.79+.2*line(p.x,.27,.035)+.19*noise(p.xz*.4));
    } else if kind<17.5 {
        let row=floor(p.y/.65);let u=select(p.x,p.z,abs(n.x)>.5)+.63*row;
        c=i.color*(.86+.15*grain2-.16*max(line(u,1.24,.033),line(p.y,.65,.028)));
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
 let light=textureSampleCompareLevel(sunlight,shadow_sampler,uv,i.sun.z-.00038);
 let diffuse=max(0.,dot(n,sun_dir));
 var lit=c*(vec3f(.49,.58,.66)+vec3f(.65,.53,.37)*diffuse*light);
 for(var k=0u;k<4u;k++){let f=track.flashes[k];if f.pos.w>0. {let d=f.pos.xyz-p;let fall=max(0.,1.-length(d)/f.pos.w);
    lit+=f.color.xyz*fall*fall*(.16+.62*max(0.,dot(n,d/max(length(d),.001))));}}
 // Screen-space distance to selected physical edges, measured in pixels.
 let edge=i.crease/max(fwidth(i.crease),vec3f(.0001));
 let px=min(edge.x,min(edge.y,edge.z)); let range=distance(track.eye.xyz,p);
 let ink=(1.-smoothstep(.45,1.6,px))*(1.-smoothstep(38.,115.,range))*track.eye.w;
 if i.has_crease != 0u { lit=mix(lit,vec3f(.061,.067,.061),ink*.81); }
 let haze=smoothstep(65.,255.,distance(track.eye.xyz,p))*.27;
 return vec4f(mix(lit,vec3f(.90,.76,.60),haze),1.);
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
