fn bloom_round(x:vec3f)->vec3f{
    return bitcast<vec3f>(bitcast<vec3u>(x)^vec3u(P.u[0].z));
}

fn bloom_scalar(x:f32)->f32{
    return bitcast<f32>(bitcast<u32>(x)^P.u[0].z);
}

fn bloom_significand(bits:u32)->u32 {
    return (bits & 0x7fffffu) | 0x800000u;
}

fn bloom_unit_ratio(numerator:f32, denominator:f32)->f32 {
    if numerator<=0.0 {return 0.0;}
    if numerator>=denominator {return 1.0;}
    return bloom_ratio(numerator,denominator);
}

fn bloom_ratio(numerator:f32, denominator:f32)->f32 {
    if numerator==0.0 || denominator==1.0 {return numerator;}
    let a=bitcast<u32>(numerator);
    let b=bitcast<u32>(denominator);
    let x=bloom_significand(a);
    let y=bloom_significand(b);
    let shift=select(0u,1u,x<y);
    let exponent=i32(a>>23u)-i32(b>>23u)+127-i32(shift);
    if a<0x800000u || b<0x800000u || exponent<=0 || exponent>=255 {return bloom_scalar(numerator/denominator);}
    let scaled=x<<shift;
    var q=u32(bloom_scalar(f32(scaled)/f32(y))*8388608.0);
    for(var j=0u;j<8u;j++){
        let residual=bitcast<i32>((scaled<<23u)-q*y);
        let twice=2*residual;
        if twice>i32(y) {q+=1u;}
        else if twice< -i32(y) {q-=1u;}
        else {break;}
    }
    return bitcast<f32>((u32(exponent-1)<<23u)+q);
}

@compute @workgroup_size(16,16)
fn bloom_extract(@builtin(global_invocation_id) gid:vec3u){
    let pos=vec2i(gid.xy);
    if(any(pos>=vec2i(out_dims()))){return;}
    let p=textureLoad(src,pos,0);
    let k=P.f[0];
    let rgb=bloom_round(p.rgb*k.rgb);
    let l=bloom_scalar(bloom_scalar(rgb.x+rgb.y)+rgb.z);
    let d=bloom_scalar(l-bloom_scalar(k.w*p.a));
    let soft=bloom_scalar(P.f[1].w*p.a);
    var gate=0.0;
    if (P.u[0].y==1u) {
        if (soft>0.0 && abs(d)<soft) {
            let ratio=bloom_ratio(bloom_scalar(0.5*abs(d)),soft);
            let t=bloom_scalar(0.5+select(ratio,-ratio,d<0.0));
            gate=bloom_scalar(bloom_scalar(t*t)*bloom_scalar(3.0-2.0*t));
        } else {
            gate=select(0.0,1.0,d>=0.0);
        }
    } else if (l>0.0) {
        var excess=max(d,0.0);
        if (soft>0.0 && abs(d)<soft) {
            let a=bloom_scalar(d+soft);
            excess=bloom_ratio(bloom_scalar(a*a),bloom_scalar(4.0*soft));
        }
        gate=bloom_unit_ratio(excess,l);
    }
    let light=select(vec3f(0.0),max(p.rgb,vec3f(0.0))*gate,p.a>0.0);
    textureStore(out,pos,vec4f(light,0.0));
}

struct BloomSum {
    high:vec3f,
    low:vec3f,
    weight:f32,
}

fn bloom_filter(pos:vec2i,axis:vec2i,length:i32,center:i32)->BloomSum {
    let radius=i32(P.u[0].x);
    let lo=max(-radius,-center);
    let hi=min(radius,length-1-center);
    let tent=P.u[0].y==1u;
    var sum=vec3f(0.0);
    var tail=vec3f(0.0);
    for(var i=lo;i<=hi;i++){
        let color=textureLoad(src,pos+i*axis,0).rgb;
        // A zero highlight contributes neither a product nor a rounding
        // residual. Its weight still counts in the analytic area below.
        if all(color==vec3f(0.0)) {continue;}
        var term=color;
        var error=vec3f(0.0);
        if tent {
            let w=f32(radius+1-abs(i));
            term=bloom_round(color*w);
            let high=bitcast<vec3f>(bitcast<vec3u>(color)&vec3u(0xfffff000u));
            let low=bloom_round(color-high);
            error=bloom_round(bloom_round(bloom_round(high*w)-term)+bloom_round(low*w));
        }
        let next=bloom_round(sum+term);
        let residual=bloom_round(bloom_round(max(sum,term)-next)+min(sum,term));
        tail=bloom_round(tail+bloom_round(residual+error));
        sum=next;
    }
    let count=hi-lo+1;
    let area=count*(radius+1)-(lo*(lo-1)+hi*(hi+1))/2;
    return BloomSum(sum,tail,f32(select(count,area,tent)));
}

fn bloom_mean(light:BloomSum)->vec3f {
    // All taps are non-negative, so an empty row has no residual either.
    if all(light.high==vec3f(0.0)) {return vec3f(0.0);}
    let w=light.weight;
    let q=bloom_round(light.high/w);
    let product=bloom_round(q*w);
    let qh=bitcast<vec3f>(bitcast<vec3u>(q)&vec3u(0xfffff000u));
    let wh=bitcast<f32>(bitcast<u32>(w)&0xfffff000u);
    let ql=bloom_round(q-qh);
    let wl=bloom_scalar(w-wh);
    let e=bloom_round(bloom_round(qh*wh)-product);
    let f=bloom_round(e+bloom_round(ql*wh));
    let error=bloom_round(bloom_round(f+bloom_round(qh*wl))+bloom_round(ql*wl));
    let remainder=bloom_round(bloom_round(light.high-product)+bloom_round(light.low-error));
    return bloom_round(q+bloom_round(remainder/w));
}

@compute @workgroup_size(16,16)
fn bloom_row(@builtin(global_invocation_id) gid:vec3u){
    let pos=vec2i(gid.xy);
    let dims=vec2i(out_dims());
    if(any(pos>=dims)){return;}
    let light=bloom_filter(pos,vec2i(1,0),dims.x,pos.x);
    textureStore(out,pos,vec4f(bloom_mean(light),0.0));
}

@compute @workgroup_size(16,16)
fn bloom_column(@builtin(global_invocation_id) gid:vec3u){
    let pos=vec2i(gid.xy);
    let dims=vec2i(out_dims());
    if(any(pos>=dims)){return;}
    let light=bloom_filter(pos,vec2i(0,1),dims.y,pos.y);
    let p=textureLoad(aux,pos,0);
    if all(light.high==vec3f(0.0)) || p.a<=0.0 {
        textureStore(out,pos,select(vec4f(0.0),p,p.a>0.0));
        return;
    }
    let gain=bloom_ratio(p.a,light.weight);
    let sum=max(bloom_round(light.high+light.low),vec3f(0.0));
    let rgb=p.rgb+bloom_round(bloom_round(sum*gain)*P.f[1].rgb);
    textureStore(out,pos,select(vec4f(0.0),vec4f(rgb,p.a),p.a>0.0));
}
