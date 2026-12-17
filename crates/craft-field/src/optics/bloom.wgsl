fn bloom_round(x:vec3f)->vec3f{
    return bitcast<vec3f>(bitcast<vec3u>(x)^vec3u(P.u[0].z));
}

fn bloom_scalar(x:f32)->f32{
    return bitcast<f32>(bitcast<u32>(x)^P.u[0].z);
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
        if (soft>0.0) {
            let t=clamp(bloom_scalar(0.5+bloom_scalar((0.5*d)/soft)),0.0,1.0);
            gate=bloom_scalar(bloom_scalar(t*t)*bloom_scalar(3.0-2.0*t));
        } else {
            gate=select(0.0,1.0,d>=0.0);
        }
    } else if (l>0.0) {
        var excess=max(d,0.0);
        if (soft>0.0 && abs(d)<soft) {
            let a=bloom_scalar(d+soft);
            excess=bloom_scalar(bloom_scalar(a*a)/(4.0*soft));
        }
        gate=min(bloom_scalar(excess/l),1.0);
    }
    let light=select(vec3f(0.0),max(p.rgb,vec3f(0.0))*gate,p.a>0.0);
    textureStore(out,pos,vec4f(light,0.0));
}

fn bloom_filter(pos:vec2i,axis:vec2i,length:i32,center:i32)->vec4f {
    let radius=i32(P.u[0].x);
    let lo=max(-radius,-center);
    let hi=min(radius,length-1-center);
    var sum=vec3f(0.0);
    var correction=vec3f(0.0);
    var weight=0.0;
    for(var i=lo;i<=hi;i++){
        let w=select(1.0,f32(radius+1-abs(i)),P.u[0].y==1u);
        let sample=bloom_round(textureLoad(src,pos+i*axis,0).rgb*w);
        let adjusted=bloom_round(sample-correction);
        let next=bloom_round(sum+adjusted);
        correction=bloom_round(bloom_round(next-sum)-adjusted);
        sum=next;
        weight+=w;
    }
    return vec4f(sum,weight);
}

@compute @workgroup_size(16,16)
fn bloom_row(@builtin(global_invocation_id) gid:vec3u){
    let pos=vec2i(gid.xy);
    let dims=vec2i(out_dims());
    if(any(pos>=dims)){return;}
    let light=bloom_filter(pos,vec2i(1,0),dims.x,pos.x);
    textureStore(out,pos,vec4f(light.rgb/light.a,0.0));
}

@compute @workgroup_size(16,16)
fn bloom_column(@builtin(global_invocation_id) gid:vec3u){
    let pos=vec2i(gid.xy);
    let dims=vec2i(out_dims());
    if(any(pos>=dims)){return;}
    let light=bloom_filter(pos,vec2i(0,1),dims.y,pos.y);
    let p=textureLoad(aux,pos,0);
    let gain=bloom_scalar(p.a/light.a);
    let rgb=p.rgb+bloom_round(bloom_round(light.rgb*gain)*P.f[1].rgb);
    textureStore(out,pos,select(vec4f(0.0),vec4f(rgb,p.a),p.a>0.0));
}
