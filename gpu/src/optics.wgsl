struct Config {
    dims: vec4u,
    args: vec4f,
    tint: vec4f,
    luma: vec4f,
    weights: array<vec4f,3>,
}
@group(0) @binding(0) var<storage,read_write> src: array<vec4f>;
@group(0) @binding(1) var<storage,read_write> dst: array<vec4f>;
@group(0) @binding(2) var<uniform> cfg: Config;
@group(0) @binding(3) var<storage,read> pattern: array<f32>;

fn intensity(x:u32,y:u32)->f32{
    return dot(src[y*cfg.dims.x+x].rgb,cfg.luma.rgb);
}

fn light(p:vec4f)->vec3f{
    let level=dot(p.rgb,cfg.luma.rgb);
    let delta=level-cfg.args.x*p.a;
    let knee=cfg.args.y*p.a;
    if cfg.dims.z==6u {
        var gate=step(0.0,delta);
        if knee>0.0 {
            let t=saturate(0.5+0.5*delta/knee);
            gate=t*t*(3.0-2.0*t);
        }
        return max(p.rgb,vec3f(0.0))*gate;
    }
    var excess=max(delta,0.0);
    if knee>0.0 && abs(delta)<knee{
        excess=(delta+knee)*(delta+knee)/(4.0*knee);
    }
    if level<=0.0{return vec3f(0.0);}
    return max(p.rgb,vec3f(0.0))*min(1.0,excess/level);
}

fn curve(t:f32,offset:u32)->f32{
    let i=u32(t);
    let a=pattern[i+offset];
    return a+(pattern[i+offset+1u]-a)*(t-f32(i));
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

// Each invocation owns an entire row or column. Only private work buffers
// are writable. The caller orders the two directions in separate passes.
fn diffuse(index:u32, horizontal:bool){
    let w=cfg.dims.x;
    let h=cfg.dims.y;
    let count=select(h,w,horizontal);
    let baseIndex=select(index,index*w,horizontal);
    let stride=select(w,1u,horizontal);
    let q=cfg.args.z;
    let perceptual=cfg.dims.w==1u;
    var state=vec3f(0.0);
    for(var j=0u;j<count;j++){
        let i=baseIndex+j*stride;
        let p=src[i];
        if horizontal{
            var glow=vec3f(0.0);
            if p.a>0.0 {
                var positive=max(p.rgb,vec3f(0.0));
                if perceptual { positive=tone(min(positive/p.a,vec3f(65504.0)))*p.a; }
                glow=light(vec4f(positive,p.a));
            }
            state=(1.0-q)*glow+q*state;
            dst[i]=vec4f(state,p.a);
        }else{
            state=(1.0-q)*p.rgb+q*state;
            src[i]=vec4f(state,p.a);
        }
    }
    state=state/(1.0+q);
    for(var j=count;j>0u;j--){
        let i=baseIndex+(j-1u)*stride;
        if horizontal{
            if j!=count {state=(1.0-q)*dst[i].rgb+q*state;}
            dst[i]=vec4f(state,dst[i].a);
        }else{
            if j!=count {state=(1.0-q)*src[i].rgb+q*state;}
            let base=dst[i];
            if base.a>0.0 {
                var extra=state*cfg.tint.rgb;
                if perceptual{
                    let x=clamp(base.rgb/base.a,vec3f(0.0),vec3f(65504.0));
                    extra=select(vec3f(0.0),max(untone(tone(x)+extra)-x,vec3f(0.0)),extra>vec3f(0.0));
                }
                dst[i]=vec4f(base.rgb+base.a*extra,base.a);
            }
        }
    }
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
    let p=src[i];
    let l=max(x,1u)-1u;
    let r=min(w-1u,x+1u);
    let t=max(y,1u)-1u;
    let b=min(h-1u,y+1u);
    if op==0u || op==6u{
        let lo=max(radius,x)-radius;
        let hi=min(w,x+radius+1u);
        var sum=vec3f(0.0);
        var norm=0.0;
        for(var j=lo;j<hi;j++){
            let weight=select(1.0,f32(radius+1u-(max(x,j)-min(x,j))),op==6u);
            sum+=weight*light(src[y*w+j]);
            norm+=weight;
        }
        dst[i]=vec4f(sum/norm,p.a);
    }else if op==1u || op==7u{
        let lo=max(radius,y)-radius;
        let hi=min(h,y+radius+1u);
        var sum=vec3f(0.0);
        var norm=0.0;
        for(var j=lo;j<hi;j++){
            let weight=select(1.0,f32(radius+1u-(max(y,j)-min(y,j))),op==7u);
            sum+=weight*src[j*w+x].rgb;
            norm+=weight;
        }
        let base=dst[i];
        dst[i]=vec4f(base.rgb+sum*(base.a/norm)*cfg.tint.rgb,base.a);
    }else if op==2u{
        let dx=(intensity(r,t)-intensity(l,t))+2.0*(intensity(r,y)-intensity(l,y))+(intensity(r,b)-intensity(l,b));
        let dy=(intensity(l,b)-intensity(l,t))+2.0*(intensity(x,b)-intensity(x,t))+(intensity(r,b)-intensity(r,t));
        let edge=saturate((length(vec2f(dx,dy))*0.25-cfg.args.x)/cfg.args.y);
        dst[i]=vec4f(p.rgb+(edge*edge*(3.0-2.0*edge)*p.a)*cfg.tint.rgb,p.a);
    }else if op==5u{
        dst[i]=vec4f(p.rgb*pattern[y],p.a);
    }else if op==4u{
        if p.a==0.0 || cfg.args.x==0.0 { dst[i]=p; return; }
        let xx=vec3u(l,x,r);
        let yy=vec3u(t,y,b);
        var sum=vec3f(0.0);
        for(var j=0u;j<3u;j++){
            for(var k=0u;k<3u;k++){
                let weight=cfg.weights[j][k];
                if weight==0.0 {continue;}
                let q=src[yy[j]*w+xx[k]];
                var sample_rgb=q.rgb;
                if q.a>p.a {sample_rgb=q.rgb*(p.a/q.a);}
                if q.a<p.a {sample_rgb=q.rgb+p.rgb*(1.0-q.a/p.a);}
                sum+=weight*sample_rgb;
            }
        }
        let filtered=sum*cfg.args.y+vec3f(cfg.args.z*p.a);
        dst[i]=vec4f(p.rgb+cfg.args.x*(filtered-p.rgb),p.a);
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
        dst[i]=vec4f(rgb*attenuation,p.a);
    }
}
