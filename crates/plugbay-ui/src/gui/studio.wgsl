// Rigid body transforms in camera space. The same sampler composites the
// resolved linear-light samples and reads the two static dial textures.
struct Uniforms { part: array<mat4x4f, 4>, strap: vec4f, opacity: vec4f };
@group(0) @binding(0) var<uniform> scene: Uniforms;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var bitmap: texture_2d<f32>;
struct Surface {
    @builtin(position) screen: vec4f,
    @location(0) n: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) mat: i32,
    @location(3) position: vec3f,
    @location(4) @interpolate(flat) opacity: f32,
};
@vertex fn mesh(@location(0) point: vec4i, @location(1) normal: vec4i, @location(2) uv: vec2f) -> Surface {
    let m = scene.part[point.w];
    let pos = m * vec4f(vec3f(point.xyz) / 256., 1.);
    let n = normalize((m * vec4f(vec3f(normal.xyz), 0.)).xyz);
    let clip = vec4f(pos.xy, .5 - pos.z * .26, 1. - pos.z * .09);
    return Surface(clip,n,uv,normal.w,pos.xyz,scene.opacity[point.w]);
}
fn softbox(r: vec3f, direction: vec3f, axis: vec3f, size: vec2f, blur: f32) -> f32 {
    let l = normalize(direction);
    let tangent = normalize(cross(l,axis));
    let facing = dot(r,l);
    let st = vec2f(dot(r,tangent), dot(r,cross(tangent,l))) / max(.001, facing);
    let dist = abs(st) - size;
    return 1. - smoothstep(-blur,blur,max(dist.x,dist.y));
}
fn fade(rgb: vec3f, opacity: f32) -> vec4f {
    return vec4f(rgb * opacity, opacity);
}
@fragment fn studio(s: Surface) -> @location(0) vec4f {
    if s.opacity <= 0. { discard; }
    let n = normalize(s.n);
    let v = normalize(vec3f(0.,0.,6.)-s.position);
    let r = reflect(-v,n);
    let uv = vec2f(s.uv.x, (s.uv.y+select(0.,1.,s.mat==14))*.5);
    let dial = textureSampleLevel(bitmap,linear_sampler,uv,0.).rgb;
    // Base reflectance (sRGB), then surface smoothness.
    var coat = vec4f(.105,.105,.12,.24);
    let silver = scene.strap.w;
    switch s.mat {
        case 0: { coat=vec4f(.305,.32,.35,.36); }
        case 1: { coat=vec4f(.145,.156,.18,.37); }
        case 2: { coat=vec4f(.126,.14,.165,.88); }
        case 3: { coat=vec4f(.86,.85,.83,.58); }
        case 4: { coat=vec4f(.35,.365,.39,.85); }
        case 5: { coat=vec4f(.92,.69,.27,.8); }
        case 6: { return fade(vec3f(.34,1.,.55),s.opacity); }
        case 7: { coat=vec4f(.19,.195,.215,.22); }
        case 8: { coat=vec4f(.055,.065,.08,.75); }
        case 10,11,14: { coat=vec4f(mix(vec3f(.285,.29,.31),vec3f(.80,.80,.785),silver),.61); }
        case 12: { coat=vec4f(scene.strap.rgb,.23); }
        case 13: { return fade(dial*1.32+vec3f(.008,.01,.014)*max(.0,n.y+.5),s.opacity); }
        case 15: { coat=vec4f(1.,.355,.075,.53); }
        case 16: { coat=vec4f(1.,.323,.155,.36); }
        case 17: { coat=vec4f(.76,.17,.097,.3); }
        case 18: { coat=vec4f(.96,.28,.125,.17); }
        case 29: { coat=vec4f(.94,.296,.151,.27); }
        case 30: { coat=vec4f(.67,.675,.675,.59); }
        case 31: { coat=vec4f(1.,.595,.48,.26); }
        case 32: { coat=vec4f(.38,.36,.52,.56); }
        case 33: { coat=vec4f(.19,.47,.89,.5); }
        case 20: { coat=vec4f(.21,.22,.235,.18); }
        case 21: { coat=vec4f(.36,.37,.39,.72); }
        case 22: { coat=vec4f(.28,.295,.317,.28); }
        case 23: { coat=vec4f(.92,.73,.50,.42); }
        case 24: { coat=vec4f(.91,.915,.92,.58); }
        case 25: { coat=vec4f(1.,.84,.04,.46); }
        case 26: { coat=vec4f(1.,.08,.08,.16); }
        case 27: { coat=vec4f(.15,.15,.16,.72); }
        case 28: { coat=vec4f(.53,.55,.57,.94); }
        case 34: { coat=vec4f(scene.strap.rgb,.45); }
        case 35: { coat=vec4f(scene.strap.rgb*.78,.24); }
        case 36: { coat=vec4f(scene.strap.rgb*.56,.76); }
        case 37: {
            let band = smoothstep(-.95,.18,r.x) * (1. - smoothstep(.35,1.,r.x));
            return fade((.018 + .86*band*band)*(.5+scene.strap.rgb*.61),s.opacity);
        }
        case 38: { coat=vec4f(scene.strap.rgb*.88,.13); }
        case 39: { coat=vec4f(.06,.08,.10,.15); }
        case 40,41: { return fade(vec3f(1.),s.opacity); }
        case 42: { coat=vec4f(.055,.068,.083,.68); }
        default: {}
    }
    let key = max(dot(n,normalize(vec3f(-.72,1.,.65))),0.);
    let fill = max(dot(n,normalize(vec3f(1.,.1,.45))),0.);
    var ao = select(1.,.47+.53*smoothstep(-.38,.52,n.y),s.mat==1);
    if s.mat==35 { ao = .42 + .58*smoothstep(-.75,.88,n.y); }
    let light = .25 + key * .93 + fill * .42 + .17*n.y;
    let base = pow(coat.rgb,vec3f(2.2))*light*ao;
    let gloss=coat.w;
    let blur = pow(1.-gloss,2.)*1.3+.025;
    let up = vec3f(.22,1.,0.);
    let strips = softbox(r,vec3f(-.8,.45,.5),up,vec2f(.145,.93),blur) * .58
               + softbox(r,vec3f(.7,.36,-.52),up,vec2f(.38,.83),blur)*.82
               + softbox(r,vec3f(.25,1.,.21),up,vec2f(.84,.13),blur)*.45;
    let rim = pow(1.-clamp(dot(n,v),0.,1.),3.);
    let specular = (gloss*gloss+.027)*strips + rim*(.06+.36*max(.0,n.y)) + .03*gloss*max(r.y,0.);
    var rgb = base + vec3f(.92,.96,1.)*specular*ao;
    if s.mat==34 {
        let sweep = smoothstep(-.72,.2,r.x)*(1.-smoothstep(.18,.92,r.x));
        rgb = base * (.70+.62*sweep) + vec3f(.85,.95,1.)*(specular+.22*rim+.14*sweep);
        rgb = min(rgb,vec3f(.86)) + .15*max(rgb-.86,vec3f(0.));
    }
    if s.mat==14 { rgb = mix(rgb,vec3f(.67),dial.r); }
    return fade(rgb,s.opacity);
}
struct Quad { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn quad(@builtin(vertex_index) i:u32)->Quad {
    let uv=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Quad(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
@fragment fn compose(q: Quad)->@location(0) vec4f {
    return textureSample(bitmap,linear_sampler,q.uv);
}
