struct Config {
    dims: vec4u,
    args: vec4f,
    tint: vec4f,
    luma: vec4f,
    weights: array<vec4f,3>,
}
@group(0) @binding(0) var<storage,read> src: array<vec4f>;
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

@compute @workgroup_size(8,8)
fn shade(@builtin(global_invocation_id) id:vec3u){
    let w=cfg.dims.x;
    let h=cfg.dims.y;
    let x=id.x;
    let y=id.y;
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
