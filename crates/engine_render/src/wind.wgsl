// Le champ de rafales, partagé par la végétation, l'eau et (en Rust, `wind.rs`) les particules.
// Les deux formules doivent rester identiques : un test sur GPU les compare. Des fonctions pures,
// sans accès à la caméra, pour pouvoir les essayer à part.

// Tous les bruits se répètent à cette distance : `travel` peut revenir à zéro sans à-coup.
const WIND_PERIOD: f32 = 4096.0;

fn wind_hash(cell: vec2<i32>) -> f32 {
    let p = bitcast<vec2<u32>>(cell);
    var bits = (p.x * 0x8da6b343u) ^ (p.y * 0xd8163841u);
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return f32((bits ^ (bits >> 16u)) >> 8u) * (1.0 / 16777216.0);
}

// Bruit de valeurs de maille `size` blocs (une puissance de deux), dans x, et sa pente par maille
// dans yz.
fn wind_noise(p: vec2<f32>, size: f32) -> vec3<f32> {
    let q = p / size;
    let base = floor(q);
    let f = q - base;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let du = 6.0 * f * (vec2<f32>(1.0) - f);
    let mask = vec2<i32>(i32(WIND_PERIOD / size) - 1);
    let i = vec2<i32>(base);
    let a = wind_hash(i & mask);
    let b = wind_hash((i + vec2<i32>(1, 0)) & mask);
    let c = wind_hash((i + vec2<i32>(0, 1)) & mask);
    let d = wind_hash((i + vec2<i32>(1, 1)) & mask);
    let value = mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
    let slope = du * vec2<f32>(mix(b - a, d - c, u.y), mix(c - a, d - b, u.x));
    return vec3<f32>(value, slope);
}

// La rafale au point `p` (x, z du monde), de 0 (accalmie) à 1 (plein souffle). `travel` : le
// chemin parcouru par l'air. De grands fronts avancent avec lui, des remous plus petits vont deux
// fois plus vite : les rafales se déforment en route au lieu de glisser d'un bloc.
fn wind_gust(p: vec2<f32>, travel: vec2<f32>) -> f32 {
    let front = wind_noise(p - travel, 64.0).x;
    let eddy = wind_noise(p - travel * 2.0 + vec2<f32>(23.0, 51.0), 16.0).x;
    return smoothstep(0.28, 0.76, 0.65 * front + 0.35 * eddy);
}
