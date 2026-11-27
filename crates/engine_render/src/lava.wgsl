// Lave cordée : convection, plis visqueux et croûtes irrégulières dans une masse fondue.
// Même champ CPU dans tools/assetgen/src/lava_material.rs pour les aperçus.
fn lava_hash(p: vec2<f32>) -> f32 {
    let cell = bitcast<vec2<u32>>(vec2<i32>(p));
    var h = cell.x * 0x8da6b343u ^ cell.y * 0xd8163841u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h & 65535u) / 65535.0;
}

fn lava_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(lava_hash(i), lava_hash(i + vec2(1.0, 0.0)), u.x),
               mix(lava_hash(i + vec2(0.0, 1.0)), lava_hash(i + 1.0), u.x), u.y);
}

fn lava_fbm(p: vec2<f32>) -> f32 {
    return 0.57 * lava_noise(p) + 0.28 * lava_noise(p * 2.0 + vec2(17.0, 9.0))
        + 0.15 * lava_noise(p * 4.0 + vec2(37.0, 13.0));
}

fn lava_surface(in: VertexOut, light: vec3<f32>, footprint: f32) -> vec3<f32> {
    let t = camera.sun_color.w;
    let top = abs(in.tex_normal.y) > 0.5;
    var p = face_uv(in.tex_position, in.tex_normal) * 1.60;
    // Le lac se convecte lentement, les coulées s'étirent en descendant.
    p += select(vec2(0.0, -t * 0.18), vec2(0.0), top);
    p += vec2(t * 0.026, -t * 0.018);
    let slow = p * 0.5;
    let warp = vec2(lava_fbm(slow), lava_fbm(slow + vec2(19.0, 7.0)));
    let q = p + (warp - 0.5) * 3.4;
    let broad = lava_fbm(q * 0.5);
    let eddy = vec2(lava_fbm(q * 1.5), lava_fbm(q * 1.5 + vec2(11.0, 3.0)));
    let r = q + (eddy - 0.5) * 1.3;
    let detail = lava_fbm(r * 4.0);
    let phase = 6.28318530718 * (r.y * 0.75 + r.x * 0.25) + broad * 5.0 + (detail - 0.5) * 2.0;
    let fold = 0.5 + 0.5 * sin(phase);
    let fine = 1.0 - smoothstep(0.025, 0.16, footprint);
    let skin = eddy.x * 0.58 + detail * 0.42 + (1.0 - fold) * 0.08;
    let crust = smoothstep(0.49, 0.62, skin);
    let heat = clamp(0.30 + 0.35 * fold + 0.40 * (1.0 - eddy.x) + 0.12 * detail, 0.0, 1.0);
    let hot = mix(mix(vec3(0.42, 0.018, 0.001), vec3(1.0, 0.13, 0.004), smoothstep(0.35, 0.72, heat)),
        vec3(1.0, 0.52, 0.055), smoothstep(0.77, 0.98, heat));
    let grain = lava_noise(r * 19.0);
    let cooled = mix(vec3(0.016, 0.017, 0.018), vec3(0.072, 0.047, 0.032), detail);
    let pulse = 0.96 + 0.04 * sin(t * 0.55 + broad * 8.0);
    var color = mix(hot, cooled, crust * 0.98)
        * pulse * (0.88 + 0.18 * detail + 0.12 * (grain - 0.5) * fine);
    // Le relief est calculé dans le repère de la matière et suit sa convection.
    let slope = vec2(lava_noise(q * 5.0 + vec2(0.08, 0.0)) - lava_noise(q * 5.0 - vec2(0.08, 0.0)),
        lava_noise(q * 5.0 + vec2(0.0, 0.08)) - lava_noise(q * 5.0 - vec2(0.0, 0.08))) * 0.65
        + vec2(0.0, cos(phase) * 0.12);
    var perturb = vec3(slope.x, slope.y, 0.0);
    if top { perturb = vec3(slope.x, 0.0, slope.y); }
    else if abs(in.tex_normal.x) > 0.5 { perturb = vec3(0.0, slope.y, slope.x); }
    let n = normalize(in.normal + perturb);
    let view = normalize(camera.position_fog_start.xyz - in.world_position);
    let half_direction = view + normalize(camera.sun.xyz);
    let half_vector = half_direction / max(length(half_direction), 0.001);
    let specular = pow(max(dot(n, half_vector), 0.0), 18.0) * camera.sun.w
        * smoothstep(0.45, 0.95, in.light.x) * (0.025 + crust * 0.055);
    color *= mix(vec3(1.0), 0.75 + 0.25 * min(light, vec3(1.0)), crust);
    return color + specular;
}
