@group(0) @binding(0) var source:texture_2d<f32>;
@group(0) @binding(1) var linear_sampler:sampler;
struct Screen { @builtin(position) position:vec4f,@location(0) uv:vec2f }
@vertex fn vs(@builtin(vertex_index) i:u32)->Screen{
 let coords=array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.));
 let p=coords[i];var o:Screen;o.position=vec4f(p,0.,1.);o.uv=p*vec2f(.5,-.5)+.5;return o;
}
@fragment fn fs(p:Screen)->@location(0) vec4f{
 let step=3.5/vec2f(textureDimensions(source));
 let basis=array<vec2f,8>(vec2f(1.,0.),vec2f(.7,.7),vec2f(0.,1.),vec2f(-.7,.7),vec2f(-1.,0.),vec2f(-.7,-.7),vec2f(0.,-1.),vec2f(.7,-.7));
 var glow=vec3f(0.);
 for(var i=0u;i<8u;i++){let sample=textureSampleLevel(source,linear_sampler,p.uv+step*basis[i],0.).rgb;
 let peak=max(sample.r,max(sample.g,sample.b));glow+=sample*smoothstep(.82,.99,peak);}
 let base=textureSample(source,linear_sampler,p.uv).rgb;
 return vec4f(base+(1.-base)*glow*.043,1.);
}
