struct Config {
    dims: vec4u,
    args: vec4f,
    tint: vec4f,
    luma: vec4f,
    weights: array<vec4f,3>,
    grains: array<vec4u,4>,
}
@group(0) @binding(0) var<storage,read_write> src: array<vec4f>;
@group(0) @binding(1) var<storage,read_write> dst: array<vec4f>;
@group(0) @binding(2) var<uniform> cfg: Config;
@group(0) @binding(3) var<storage,read> pattern: array<f32>;

fn luminance(rgb:vec3f)->f32{
    return rgb.r*cfg.luma.r+rgb.g*cfg.luma.g+rgb.b*cfg.luma.b;
}

// cfg.luma.w is a host-supplied zero bit mask. Observing intermediate
// f32 bits prevents contraction across the CPU's separate rounding steps.
// A plain let binding can still become a fused multiply-add on Metal.
fn rounded(v:f32)->f32 {
    return bitcast<f32>(bitcast<u32>(v)^bitcast<u32>(cfg.luma.w));
}
fn rounded3(v:vec3f)->vec3f {
    return bitcast<vec3f>(bitcast<vec3u>(v)^vec3u(bitcast<u32>(cfg.luma.w)));
}
fn rounded4(v:vec4f)->vec4f {
    return bitcast<vec4f>(bitcast<vec4u>(v)^vec4u(bitcast<u32>(cfg.luma.w)));
}

fn significand(bits:u32)->u32 {
    return (bits & 0x7fffffu) | 0x800000u;
}

fn unit_ratio(numerator:f32, denominator:f32)->f32 {
    if numerator<=0.0 {return 0.0;}
    if numerator>=denominator {return 1.0;}
    return positive_ratio(numerator,denominator);
}

// Diffusion also divides by alpha and by the edge normalization term.
// These quotients need the same residual correction without clamping to one.
fn positive_ratio(numerator:f32, denominator:f32)->f32 {
    if numerator==0.0 || denominator==1.0 {return numerator;}
    let a=bitcast<u32>(numerator);
    let b=bitcast<u32>(denominator);
    let x=significand(a);
    let y=significand(b);
    let shift=select(0u,1u,x<y);
    let exponent=i32(a>>23u)-i32(b>>23u)+127-i32(shift);
    if a<0x800000u || b<0x800000u || exponent<=0 || exponent>=255 {return rounded(numerator/denominator);}
    let scaled=x<<shift;
    var q=u32(rounded(f32(scaled)/f32(y))*8388608.0);
    for(var j=0u;j<8u;j++){
        let residual=bitcast<i32>((scaled<<23u)-q*y);
        let twice=2*residual;
        if twice>i32(y) {q+=1u;}
        else if twice< -i32(y) {q-=1u;}
        else {break;}
    }
    return bitcast<f32>((u32(exponent-1)<<23u)+q);
}

fn gradient_root(square:f32)->f32 {
    let bits=bitcast<u32>(square);
    if bits<0x800000u || bits>=0x7f800000u {return rounded(sqrt(square));}
    let exponent=i32(bits>>23u)-127;
    let scaled=significand(bits)<<(u32(exponent)&1u);
    var root=u32(rounded(sqrt(f32(scaled)*8388608.0)));
    for(var j=0u;j<8u;j++){
        let residual=bitcast<i32>((scaled<<23u)-root*root);
        if residual>i32(root) {root+=1u;}
        else if residual<= -i32(root) {root-=1u;}
        else {break;}
    }
    return bitcast<f32>((u32((exponent>>1u)+126)<<23u)+root);
}

fn intensity(x:u32,y:u32)->f32{
    let pixel=src[y*cfg.dims.x+x];
    if cfg.dims.z==12u && (cfg.dims.w & 2u)!=0u { return pixel.a; }
    if cfg.dims.z==12u {
        let terms=rounded3(pixel.rgb*cfg.luma.rgb);
        return rounded(rounded(terms.r+terms.g)+terms.b);
    }
    return luminance(pixel.rgb);
}

// Match the signed CPU luma before clipping the emitted RGB. A reassociated
// sum at the inclusive threshold can turn a single source on or off.
fn light(p:vec4f)->vec3f{
    if p.a==0.0 {return vec3f(0.0);}
    let terms=rounded3(p.rgb*cfg.luma.rgb);
    let level=rounded(rounded(terms.r+terms.g)+terms.b);
    let delta=rounded(level-rounded(cfg.args.x*p.a));
    let knee=rounded(cfg.args.y*p.a);
    if cfg.dims.z==6u {
        var gate=step(0.0,delta);
        if knee>0.0 && abs(delta)<knee {
            let ratio=positive_ratio(rounded(0.5*abs(delta)),knee);
            let t=rounded(0.5+select(ratio,-ratio,delta<0.0));
            gate=rounded(rounded(t*t)*rounded(3.0-2.0*t));
        }
        return rounded3(max(p.rgb,vec3f(0.0))*gate);
    }
    if level<=0.0{return vec3f(0.0);}
    var excess=max(delta,0.0);
    if knee>0.0 && abs(delta)<knee{
        let t=rounded(delta+knee);
        excess=positive_ratio(rounded(t*t),rounded(4.0*knee));
    }
    return rounded3(max(p.rgb,vec3f(0.0))*unit_ratio(excess,level));
}

fn curve(t:f32,offset:u32)->f32{
    let i=u32(t);
    let a=pattern[i+offset];
    let delta=rounded(pattern[i+offset+1u]-a);
    return rounded(a+rounded(delta*rounded(t-f32(i))));
}

fn compress(x:f32)->f32{
    if x<1.0{return curve(x*8192.0,0u);}
    if x==1.0{return 1.0;}
    return 1.055*pow(x,1.0/2.4)-0.055;
}
fn expand_channel(x:f32)->f32{
    if x<4.0{return curve(x*2048.0,8193u);}
    return pow((x+0.055)/1.055,2.4);
}
fn tone(x:vec3f)->vec3f{
    return vec3f(compress(x.r),compress(x.g),compress(x.b));
}
fn untone(x:vec3f)->vec3f{
    return vec3f(expand_channel(x.r),expand_channel(x.g),expand_channel(x.b));
}

fn divide_rgb(v:vec3f,d:f32)->vec3f {
    if d==1.0 {return v;}
    return vec3f(positive_ratio(v.r,d),positive_ratio(v.g,d),positive_ratio(v.b,d));
}

// Match Diffusion::extract, including the CPU's left-to-right luma sum.
// Keep the opaque path free of three alpha divisions per transfer.
fn diffusion_light(p:vec4f,perceptual:bool)->vec3f {
    if p.a==0.0 {return vec3f(0.0);}
    var color=max(p.rgb,vec3f(0.0));
    if perceptual {
        color=rounded3(tone(min(divide_rgb(color,p.a),vec3f(65504.0)))*p.a);
    }
    let terms=rounded3(color*cfg.luma.rgb);
    let level=rounded(rounded(terms.r+terms.g)+terms.b);
    if level<=0.0 {return vec3f(0.0);}
    let delta=rounded(level-rounded(cfg.args.x*p.a));
    let soft=rounded(cfg.args.y*p.a);
    var excess=max(delta,0.0);
    if soft>0.0 && abs(delta)<soft {
        let t=rounded(delta+soft);
        excess=positive_ratio(rounded(t*t),rounded(4.0*soft));
    }
    return rounded3(color*unit_ratio(excess,level));
}

fn diffusion_scan(v:vec3f,prior:vec3f,feed:f32,q:f32)->vec3f {
    return rounded3(rounded3(feed*v)+rounded3(q*prior));
}

// Each invocation owns an entire row or column. Only private work buffers
// are writable. The caller orders the two directions in separate passes.
fn diffuse(index:u32, horizontal:bool){
    let w=cfg.dims.x;
    let h=cfg.dims.y;
    let count=select(h,w,horizontal);
    let baseIndex=select(index,index*w,horizontal);
    let stride=select(w,1u,horizontal);
    let q=cfg.args.z;
    let feed=rounded(1.0-q);
    let perceptual=cfg.dims.w==1u;
    var state=vec3f(0.0);
    for(var j=0u;j<count;j++){
        let i=baseIndex+j*stride;
        let p=src[i];
        if horizontal{
            state=diffusion_scan(diffusion_light(p,perceptual),state,feed,q);
            dst[i]=vec4f(state,p.a);
        }else{
            state=diffusion_scan(p.rgb,state,feed,q);
            src[i]=vec4f(state,p.a);
        }
    }
    state=divide_rgb(state,rounded(1.0+q));
    for(var j=count;j>0u;j--){
        let i=baseIndex+(j-1u)*stride;
        if horizontal{
            if j!=count {state=diffusion_scan(dst[i].rgb,state,feed,q);}
            dst[i]=vec4f(state,dst[i].a);
        }else{
            if j!=count {state=diffusion_scan(src[i].rgb,state,feed,q);}
            let base=dst[i];
            if base.a>0.0 {
                var extra=rounded3(state*cfg.tint.rgb);
                let lit=extra>vec3f(1.0e-30);
                if any(lit){
                    if perceptual{
                        let x=min(divide_rgb(max(base.rgb,vec3f(0.0)),base.a),vec3f(65504.0));
                        let encoded=tone(x);
                        let raised=rounded3(encoded+extra);
                        extra=select(vec3f(0.0),max(rounded3(untone(raised)-x),vec3f(0.0)),raised!=encoded);
                    }
                    dst[i]=vec4f(select(base.rgb,rounded3(base.rgb+rounded3(base.a*extra)),lit),base.a);
                }
            }
        }
    }
}

// The CPU and shader share Q12 radial factors and Q13 texel positions.
// Each channel reads at most four admitted pixels. Missing taps are black.
fn read_lens(pos:vec2i)->vec4f {
    if any(pos<vec2i(0)) || any(pos>=vec2i(cfg.dims.xy)){return vec4f(0.0);}
    return src[u32(pos.y)*cfg.dims.x+u32(pos.x)];
}
fn barrel(x:u32,y:u32,p:vec4f)->vec4f {
    if p.a==0.0{return p;}
    let xy=vec2i(vec2u(x,y));
    let delta=xy*2+vec2i(1)-vec2i(cfg.dims.xy);
    let norm=(abs(delta)*4096)/vec2i(cfg.dims.xy);
    let r2=(norm.x*norm.x+norm.y*norm.y+4096)>>13u;
    let gain=rounded(1.0-rounded(cfg.args.z*(f32(r2)*(1.0/4096.0))));
    var color=p.rgb;
    var previous=0;
    var tap=p;
    for(var c=0u;c<3u;c++){
        let k=((i32(cfg.args.x)+i32(c)*i32(cfg.args.y))*r2+2048)>>12u;
        if k!=previous {
            previous=k;
            let pos=xy*8192+delta*k;
            let base=pos>>vec2u(13u);
            let uv=vec2f(pos&vec2i(8191))*(1.0/8192.0);
            let top=rounded4(rounded4(read_lens(base)*(1.0-uv.x))+rounded4(read_lens(base+vec2i(1,0))*uv.x));
            let bottom=rounded4(rounded4(read_lens(base+vec2i(0,1))*(1.0-uv.x))+rounded4(read_lens(base+vec2i(1,1))*uv.x));
            tap=rounded4(rounded4(top*(1.0-uv.y))+rounded4(bottom*uv.y));
        }
        color[c]=tap[c];
        if tap.a>p.a {color[c]=rounded(color[c]*unit_ratio(p.a,tap.a));}
    }
    return vec4f(color*gain,p.a);
}
fn grain_noise(key:u32)->f32 {
    var n=key;
    n=(n^(n>>16u))*0x7feb352du;
    n=(n^(n>>15u))*0x846ca68bu;
    n=n^(n>>16u);
    return (f32(n>>16u)-32767.5)*(1.0/32768.0);
}
fn speckle(x:u32,y:u32,p:vec4f,g:vec4u)->vec4f {
    let key=g.x^((x/g.y)*0x9e3779b9u)^((y/g.y)*0x85ebca6bu);
    let amount=bitcast<f32>(g.z);
    let chroma=bitcast<f32>(g.w);
    let mono=grain_noise(key);
    var noise=vec3f(mono);
    if chroma!=0.0 {
        for(var c=0u;c<3u;c++){
            let separate=grain_noise(key^((c+1u)*0xc2b2ae35u));
            noise[c]=rounded(mono+rounded((separate-mono)*chroma));
        }
    }
    let delta=rounded3(noise*amount);
    return vec4f(rounded3(p.rgb+rounded3(p.a*delta)),p.a);
}

// Grain is local to the completed pixel. No neighboring invocation can
// observe these changes before the next dispatch. Cell zero ends the list.
fn finish_pixel(x:u32,y:u32,p:vec4f) {
    var result=p;
    for(var j=0u;j<4u;j++){
        let g=cfg.grains[j];
        if g.y==0u {break;}
        result=speckle(x,y,vec4f(rounded3(result.rgb),result.a),g);
    }
    let i=y*cfg.dims.x+x;
    if cfg.args.w!=0.0 {src[i]=result;}
    else {dst[i]=result;}
}

fn aperture_factor(p:vec4f)->f32 {
    if p.a<=0.0 {return 0.0;}
    let terms=rounded3(p.rgb*cfg.luma.rgb);
    let level=rounded(rounded(terms.r+terms.g)+terms.b);
    if level<=0.0 {return 0.0;}
    let delta=rounded(level-rounded(cfg.args.x*p.a));
    let span=rounded(cfg.args.y*p.a);
    var excess=max(delta,0.0);
    if span>0.0 && abs(delta)<span {
        let t=rounded(delta+span);
        excess=positive_ratio(rounded(t*t),rounded(4.0*span));
    }
    return unit_ratio(excess,level);
}

fn product_error(a:vec3f,b:f32,product:vec3f)->vec3f {
    let ah=bitcast<vec3f>(bitcast<vec3u>(a)&vec3u(0xfffff000u));
    let bh=bitcast<f32>(bitcast<u32>(b)&0xfffff000u);
    let al=rounded3(a-ah);
    let bl=rounded(b-bh);
    let e=rounded3(rounded3(ah*bh)-product);
    let f=rounded3(e+rounded3(al*bh));
    return rounded3(rounded3(f+rounded3(ah*bl))+rounded3(al*bl));
}

fn aperture(x:u32,y:u32,p:vec4f)->vec4f {
    if p.a==0.0 {return p;}
    let w=i32(cfg.dims.x);
    let h=i32(cfg.dims.y);
    var sum=vec3f(0.0);
    var tail=vec3f(0.0);
    let end=min(arrayLength(&pattern),1u+3u*(2u*cfg.dims.w+1u));
    for(var j=1u;j+2u<end;j+=3u){
        let sy=i32(y)-i32(pattern[j]);
        if sy<0 || sy>=h {continue;}
        let first=max(0,i32(x)+i32(pattern[j+1u]));
        let last=min(w,i32(x)+i32(pattern[j+2u]));
        for(var sx=first;sx<last;sx++){
            let sample_pixel=src[u32(sy*w+sx)];
            let factor=aperture_factor(sample_pixel);
            if factor==0.0 {continue;}
            let color=max(sample_pixel.rgb,vec3f(0.0));
            let term=rounded3(color*factor);
            let next=rounded3(sum+term);
            let big=max(sum,term);
            let small=min(sum,term);
            let residual=rounded3(rounded3(big-next)+small);
            tail=rounded3(tail+rounded3(residual+product_error(color,factor,term)));
            sum=next;
        }
    }
    let area=pattern[0];
    let q=rounded3(sum/area);
    let product=rounded3(q*area);
    let remainder=rounded3(rounded3(sum-product)+rounded3(tail-product_error(q,area,product)));
    let mean=rounded3(q+rounded3(remainder/area));
    let added=rounded3(rounded3(p.a*cfg.tint.rgb)*mean);
    return vec4f(rounded3(p.rgb+added),p.a);
}

@compute @workgroup_size(8,8)
fn shade(@builtin(global_invocation_id) id:vec3u){
    let w=cfg.dims.x;
    let h=cfg.dims.y;
    let x=id.x;
    let y=id.y;
    if cfg.dims.z==8u || cfg.dims.z==9u {
        let horizontal=cfg.dims.z==8u;
        let line=x+y*8u;
        if line<select(w,h,horizontal) {diffuse(line,horizontal);}
        return;
    }
    if x>=w || y>=h{return;}
    let i=y*w+x;
    let op=cfg.dims.z;
    let radius=cfg.dims.w;
    let l=max(x,1u)-1u;
    let r=min(w-1u,x+1u);
    let t=max(y,1u)-1u;
    let b=min(h-1u,y+1u);
    if op==13u {
        finish_pixel(x,y,aperture(x,y,src[i]));
        return;
    }
    if op==0u || op==6u{
        let lo=max(radius,x)-radius;
        let hi=min(w,x+radius+1u);
        var sum=vec3f(0.0);
        var norm=0.0;
        for(var j=lo;j<hi;j++){
            let weight=select(1.0,f32(radius+1u-(max(x,j)-min(x,j))),op==6u);
            sum=rounded3(sum+rounded3(weight*light(src[y*w+j])));
            norm+=weight;
        }
        dst[i]=vec4f(divide_rgb(sum,norm),0.0);
        return;
    }else if op==1u || op==7u{
        let base=dst[i];
        let lo=max(radius,y)-radius;
        let hi=min(h,y+radius+1u);
        var sum=vec3f(0.0);
        var norm=0.0;
        for(var j=lo;j<hi;j++){
            let weight=select(1.0,f32(radius+1u-(max(y,j)-min(y,j))),op==7u);
            sum=rounded3(sum+rounded3(weight*src[j*w+x].rgb));
            norm+=weight;
        }
        let gain=positive_ratio(base.a,norm);
        let extra=rounded3(rounded3(sum*gain)*cfg.tint.rgb);
        finish_pixel(x,y,vec4f(rounded3(base.rgb+extra),base.a));
        return;
    }
    let p=src[i];
    if op==2u || op==12u{
        let tl=intensity(l,t);
        let tr=intensity(r,t);
        let bl=intensity(l,b);
        let br=intensity(r,b);
        let mx=intensity(r,y)-intensity(l,y);
        let my=intensity(x,b)-intensity(x,t);
        if op==12u {
            let dx=rounded(rounded(rounded(tr-tl)+2.0*rounded(mx))+rounded(br-bl));
            let dy=rounded(rounded(rounded(bl-tl)+2.0*rounded(my))+rounded(br-tr));
            let magnitude=gradient_root(rounded(rounded(dx*dx)+rounded(dy*dy)));
            let edge=unit_ratio(rounded(magnitude*0.25-cfg.args.x),cfg.args.y);
            let amount=rounded(rounded(rounded(edge*edge)*rounded(3.0-2.0*edge))*p.a);
            let axis=3u*select(x,y,(radius & 1u)!=0u);
            let tint=vec3f(pattern[axis],pattern[axis+1u],pattern[axis+2u]);
            finish_pixel(x,y,vec4f(rounded3(p.rgb*cfg.args.z)+rounded3(amount*tint),p.a));
        }else{
            let dx=(tr-tl)+2.0*mx+(br-bl);
            let dy=(bl-tl)+2.0*my+(br-tr);
            let edge=saturate((sqrt(dx*dx+dy*dy)*0.25-cfg.args.x)/cfg.args.y);
            finish_pixel(x,y,vec4f(p.rgb+(edge*edge*(3.0-2.0*edge)*p.a)*cfg.tint.rgb,p.a));
        }
    }else if op==10u{
        finish_pixel(x,y,barrel(x,y,p));
    }else if op==11u{
        finish_pixel(x,y,p);
    }else if op==5u{
        finish_pixel(x,y,vec4f(p.rgb*pattern[y],p.a));
    }else if op==4u{
        if p.a==0.0 || cfg.args.x==0.0 { finish_pixel(x,y,p); return; }
        let xx=vec3u(l,x,r);
        let yy=vec3u(t,y,b);
        var sum=vec3f(0.0);
        for(var j=0u;j<3u;j++){
            for(var k=0u;k<3u;k++){
                let weight=cfg.weights[j][k];
                if weight==0.0 {continue;}
                let q=src[yy[j]*w+xx[k]];
                var sample_rgb=q.rgb;
                if q.a>p.a {sample_rgb=rounded3(q.rgb*unit_ratio(p.a,q.a));}
                if q.a<p.a {
                    let fill=rounded(1.0-unit_ratio(q.a,p.a));
                    sample_rgb=rounded3(q.rgb+rounded3(p.rgb*fill));
                }
                sum=rounded3(sum+rounded3(weight*sample_rgb));
            }
        }
        let filtered=rounded3(rounded3(sum*cfg.args.y)+vec3f(rounded(cfg.args.z*p.a)));
        finish_pixel(x,y,vec4f(rounded3(p.rgb+rounded3(cfg.args.x*rounded3(filtered-p.rgb))),p.a));
    }else{
        let split=u32(cfg.args.z);
        let gain=pattern[3u*w+y];
        let mask=vec3f(pattern[3u*x],pattern[3u*x+1u],pattern[3u*x+2u]);
        var rgb=p.rgb;
        if split>0u{
            let a=src[y*w+max(x,split)-split];
            let c=src[y*w+min(x+split,w-1u)];
            rgb.r=a.r*min(p.a,a.a)/max(a.a,1e-8);
            rgb.b=c.b*min(p.a,c.a)/max(c.a,1e-8);
        }
        let attenuation=clamp(gain*mask,vec3f(0.0),vec3f(1.0));
        finish_pixel(x,y,vec4f(rgb*attenuation,p.a));
    }
}
