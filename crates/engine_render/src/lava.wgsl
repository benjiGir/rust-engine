// La lave : une croûte sombre en grandes plaques qui dérivent sur la masse fondue. Elles se
// fendent (les fissures laissent voir le feu), des remontées chaudes les dissolvent par endroits,
// et contre les berges la croûte s'épaissit autour d'un liseré brûlant.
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

// Les plaques : un pavage de Voronoï dont les centres tournent lentement, ce qui déforme les
// plaques et fait s'ouvrir et se refermer les fentes. x : la distance à la fente la plus proche
// (0 sur la fente), y : un nombre propre à la plaque, zw : le vecteur vers son centre.
fn lava_plates(p: vec2<f32>, t: f32) -> vec4<f32> {
    let cell = floor(p);
    let f = p - cell;
    var near = 8.0;
    var second = 8.0;
    var id = 0.0;
    var toward = vec2(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let o = vec2(f32(i), f32(j));
            let seed = lava_hash(cell + o);
            let other = lava_hash(cell + o + vec2(57.0, 113.0));
            let angle = 6.2831853 * other + t * (0.25 + 0.35 * seed);
            let delta = o + vec2(seed, other) * 0.7 + 0.15 + 0.14 * vec2(cos(angle), sin(angle)) - f;
            let d = dot(delta, delta);
            if d < near {
                second = near;
                near = d;
                id = seed;
                toward = delta;
            } else if d < second {
                second = d;
            }
        }
    }
    return vec4(sqrt(second) - sqrt(near), id, toward);
}

// La couleur de la matière chaude : du rouge sombre au jaune presque blanc.
fn lava_glow(heat: f32) -> vec3<f32> {
    let red = mix(vec3(0.10, 0.004, 0.0), vec3(0.72, 0.045, 0.001), smoothstep(0.0, 0.35, heat));
    let orange = mix(red, vec3(1.0, 0.27, 0.006), smoothstep(0.3, 0.65, heat));
    return mix(orange, vec3(1.0, 0.76, 0.22), smoothstep(0.62, 1.0, heat));
}

// Le bombement lent du dessus, au large : la lave est trop épaisse pour faire des vagues.
fn lava_bulge(p: vec2<f32>, t: f32) -> f32 {
    return 0.028 * sin(p.x * 0.9 + t * 0.55) * sin(p.y * 0.75 - t * 0.4)
        + 0.016 * sin((p.x + p.y) * 1.7 - t * 0.8);
}

// Des filets étirés le long de `along`, qui défilent dans ce sens.
fn lava_streaks(across: f32, along: f32, t: f32) -> f32 {
    let bend = lava_noise(vec2(across * 1.3, along * 0.9 - t * 0.5));
    let wide = lava_noise(vec2(across * 3.1 + bend * 1.4, along * 0.8 - t * 0.55));
    let thin = lava_noise(vec2(across * 7.3 + bend * 2.0, along * 1.9 - t * 1.25));
    return wide * 0.65 + thin * 0.35;
}

// Le côté d'une chute : une nappe épaisse en filets. Elle part lentement, accélère et s'étire
// (la coordonnée suit la racine de la hauteur tombée), et son pied est le plus chaud. Des
// lambeaux de croûte tombent avec elle, surtout près du sommet.
fn lava_fall(in: VertexOut, t: f32) -> vec3<f32> {
    let across = face_uv(in.tex_position, in.tex_normal).x;
    let drop = in.water_edge.y;
    let foot = in.water_edge.x;
    let along = sqrt(drop + 0.35) * 2.6;
    let rope = lava_streaks(across * 0.8, along * 0.75, t * 1.15);
    let shred = lava_noise(vec2(across * 2.2, along * 1.7 - t * 1.4))
        + 0.4 * (lava_noise(vec2(across * 6.0, along * 4.0 - t * 3.1)) - 0.5);
    // Un grain de blocs entraînés rend la nappe pâteuse plutôt que lisse comme une flamme.
    let clots = lava_noise(vec2(across * 4.5, along * 3.2 - t * 2.1));
    let heat = clamp(0.12 + 1.15 * (rope - 0.22) + foot * foot * 0.22 + 0.22 * (clots - 0.5),
        0.0, 0.88);
    let crust = smoothstep(0.52, 0.68, shred) * (1.0 - 0.45 * smoothstep(0.5, 4.0, drop))
        * (1.0 - 0.7 * foot);
    return mix(lava_glow(heat), vec3(0.035, 0.012, 0.007) + lava_glow(0.2) * clots * 0.25, crust);
}

fn lava_surface(in: VertexOut, light: vec3<f32>, footprint: f32) -> vec3<f32> {
    let t = camera.sun_color.w;
    let top = abs(in.tex_normal.y) > 0.5;
    if !top && in.water_edge.y + in.water_edge.x > 0.0 {
        return lava_fall(in, t);
    }
    var p = face_uv(in.tex_position, in.tex_normal);
    // Le bord d'une nappe s'écrase lentement ; dessus, tout le lac dérive très lentement.
    if !top {
        p = vec2(p.x * 1.4, p.y * 1.6 - t * 0.12);
    }
    p += vec2(t * 0.045, -t * 0.028);
    let warp = vec2(lava_noise(p * 0.55 + t * 0.03), lava_noise(p * 0.55 + vec2(31.0, 5.0) - t * 0.025));
    let swirl = vec2(lava_noise(p * 1.6 + vec2(5.0, 71.0)), lava_noise(p * 1.6 + vec2(43.0, 2.0)));
    let q = p + (warp - 0.5) * 1.7 + (swirl - 0.5) * 0.45;
    let plates = lava_plates(q * 0.62, t * 0.35);
    let grain = lava_noise(q * 7.0);
    let rough = lava_noise(q * 2.3 + vec2(7.0, 41.0));
    // Les remontées de chaleur : des taches qui naissent et s'éteignent en une dizaine de secondes.
    let upwell = lava_noise(q * 0.33 + vec2(t * 0.07, -t * 0.05));
    let bank = select(0.0, in.water_edge.x, top);
    let cold = smoothstep(0.25, 0.7, bank);

    // La fente entre les plaques : sa largeur respire, et se resserre près des berges.
    let breathe = lava_noise(q * 1.1 + vec2(t * 0.11, 13.0));
    let width = (0.035 + 0.13 * breathe * breathe + 0.16 * smoothstep(0.58, 0.86, upwell))
        * (1.0 - 0.55 * cold);
    let jagged = plates.x + (rough - 0.5) * 0.075 + (grain - 0.5) * 0.025;
    let blur = footprint * 0.62;
    let crack = 1.0 - smoothstep(width * 0.45 - blur, width + blur, jagged);
    // La chaleur qui rayonne à travers la croûte mince, au bord des fentes.
    let halo = 1.0 - smoothstep(width, width + 0.2, jagged);
    // Les fentes secondaires, fines et ternes, qui craquellent chaque plaque.
    let fine = 1.0 - smoothstep(0.03, 0.14, footprint);
    let small = lava_plates(q * 2.1 + vec2(3.0, 9.0), t * 0.2);
    let hairline = (1.0 - smoothstep(0.015, 0.06 + blur * 2.0, small.x))
        * smoothstep(0.45, 0.75, rough) * fine;
    // Le bain à découvert, là où la remontée a fondu la croûte.
    let molten = smoothstep(0.66, 0.84, upwell + (rough - 0.5) * 0.24) * (1.0 - cold);

    // La croûte : du basalte presque noir, chaque plaque à sa nuance, encore rouge par endroits.
    var crust = mix(vec3(0.010, 0.007, 0.006), vec3(0.052, 0.034, 0.027),
        plates.y * 0.55 + grain * 0.45 * fine + 0.22 * (1.0 - fine));
    let ember = smoothstep(0.55, 0.85, upwell + 0.2 * rough) * (1.0 - 0.8 * cold);
    // Les plis cordés de la peau qui se fige.
    let fold = sin(dot(q, vec2(4.6, 7.9)) + rough * 9.0 + plates.y * 20.0);
    crust *= 1.0 + 0.45 * fold * smoothstep(0.35, 0.75, plates.y + 0.3 * rough) * fine;
    crust += lava_glow(0.22) * (ember * 0.35 + halo * halo * 0.55) + lava_glow(0.45) * hairline * 0.55;

    let flicker = 0.93 + 0.07 * sin(t * 2.3 + plates.y * 40.0 + rough * 6.0);
    let core = 1.0 - smoothstep(0.0, width * 0.8 + blur, jagged);
    let fire = lava_glow(clamp(0.34 + 0.42 * core + 0.3 * smoothstep(0.55, 0.85, upwell)
        - 0.18 * cold + (grain - 0.5) * 0.16 * fine, 0.0, 1.0)) * flicker;
    let bath = lava_glow(clamp(0.5 + 0.55 * lava_noise(q * 1.9 - vec2(t * 0.3, t * 0.17))
        + 0.2 * (grain - 0.5) * fine, 0.0, 1.0)) * flicker;
    var color = mix(crust, fire, crack);
    color = mix(color, bath, molten);
    // La coulée : sur une pente, la croûte se déchire en filets brûlants qui filent vers le bas
    // (la normale du dessus penche dans ce sens). Les deux sens du monde sont dessinés à part et
    // dosés selon la pente : le motif reste continu d'un bloc à l'autre.
    let lean = select(vec2(0.0), in.normal.xz / max(in.normal.y, 0.2), top);
    let steep = length(lean);
    let flowing = smoothstep(0.015, 0.16, steep);
    var run = 0.0;
    if flowing > 0.0 {
        let w = lean * lean / (steep * steep);
        let at = in.tex_position.xz;
        run = w.x * lava_streaks(at.y, at.x * sign(lean.x), t * 0.9)
            + w.y * lava_streaks(at.x, at.y * sign(lean.y), t * 0.9);
        let river = lava_glow(clamp(0.14 + 1.3 * (run - 0.28) + 0.16 * smoothstep(0.05, 0.5, steep),
            0.0, 0.9));
        let raft = smoothstep(0.55, 0.72, 1.0 - run + (rough - 0.5) * 0.3);
        color = mix(color, mix(river, crust, raft * 0.85), flowing);
    }
    // Le front : mince et presque à l'arrêt, la lave se boursoufle en blocs noirs, le feu ne se
    // voit plus qu'au fond des plis.
    let front = select(0.0, in.water_depth * 0.25, top);
    let clinker = smoothstep(0.28, 0.72, front + (rough - 0.5) * 0.5 + (grain - 0.5) * 0.2);
    if clinker > 0.0 {
        let lumps = lava_plates(q * 2.1 + swirl * 1.3 + vec2(19.0, 4.0), t * 0.12);
        let crease = 1.0 - smoothstep(0.01, 0.1 + blur * 2.0, lumps.x + (grain - 0.5) * 0.09);
        // Seuls quelques plis restent rouges.
        let alive = smoothstep(0.42, 0.78, breathe * 0.5 + rough * 0.5);
        let boulder = lava_noise(q * 4.7 + vec2(3.0, 27.0));
        let slag = vec3(0.016, 0.011, 0.009) * (0.35 + 1.5 * lumps.y + 1.3 * boulder)
            * (0.75 + 0.5 * grain) + lava_glow(0.28 + 0.3 * breathe) * crease * alive;
        color = mix(color, slag, clinker);
    }
    // Le liseré brûlant au contact de la berge.
    let rim = smoothstep(0.93, 1.03, bank + (rough - 0.5) * 0.34 + (grain - 0.5) * 0.12) * f32(top);
    color = mix(color, lava_glow(0.45 + 0.4 * breathe + 0.2 * (grain - 0.5)) * flicker, rim * 0.9);

    // Le relief : les plaques sont bombées et descendent vers leurs fentes. Le soleil les rase.
    let solid = max((1.0 - crack) * (1.0 - molten) * (1.0 - rim) * (1.0 - flowing), clinker * 0.8);
    let slope = -normalize(plates.zw + vec2(0.0001)) * (1.0 - smoothstep(0.0, 0.35, plates.x)) * 0.8
        + (vec2(lava_noise(q * 5.0 + vec2(0.12, 0.0)), lava_noise(q * 5.0 + vec2(0.0, 0.12)))
            - lava_noise(q * 5.0)) * 1.6 * fine;
    var perturb = vec3(slope.x, slope.y, 0.0);
    if top { perturb = vec3(slope.x, 0.0, slope.y); }
    else if abs(in.tex_normal.x) > 0.5 { perturb = vec3(0.0, slope.y, slope.x); }
    let n = normalize(in.normal + perturb);
    let sun = normalize(camera.sun.xyz);
    let view = normalize(camera.position_fog_start.xyz - in.world_position);
    let half_direction = view + sun;
    let half_vector = half_direction / max(length(half_direction), 0.001);
    let open_sky = camera.sun.w * smoothstep(0.45, 0.95, in.light.x);
    let specular = pow(max(dot(n, half_vector), 0.0), 14.0) * open_sky * 0.11;
    let shade = 0.65 + 0.35 * min(light, vec3(1.0)) + max(dot(n, sun), 0.0) * open_sky * 0.45;
    return mix(color, color * shade + specular * camera.sun_color.rgb, solid);
}
