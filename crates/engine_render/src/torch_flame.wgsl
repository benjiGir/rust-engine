const SURFACE_TORCH_FLAME: u32 = 2u;
const SURFACE_TORCH_WOOD: u32 = 3u;

// La flamme s'évase au niveau de la braise, puis ses pointes se déforment en montant.
fn torch_flame(uv: vec2<f32>, time: f32, phase: f32) -> vec4<f32> {
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) { return vec4(0.0); }

    let grid = vec2(18.0, 24.0);
    let p = (floor(uv * grid) + 0.5) / grid;
    let h = 1.0 - p.y;
    let t = time + phase;
    let height = 0.79 + 0.09 * sin(t * 7.1) + 0.04 * sin(t * 12.7);
    let y = h / height;
    let lean = y * y * (0.20 * sin(t * 5.3) + 0.08 * sin(y * 9.0 - t * 8.0));
    let x = p.x - 0.5 - lean;
    let width = (0.17 + 0.37 * y) * max(1.0 - y, 0.0);
    let rim = abs(x) / max(width, 0.001);
    let side_height = 0.49 + 0.09 * sin(t * 9.2 + 1.7);
    let side_x = x + 0.19 + y * 0.09 * sin(t * 6.2);
    let side = length(vec2(side_x / 0.10, (y - 0.31) / side_height));
    if y >= 0.0 && y < 1.0 && (rim < 1.0 || side < 1.0) {
        let edge = mix(vec3(1.0, 0.21, 0.012), vec3(0.91, 0.055, 0.006), y);
        let middle = mix(vec3(1.0, 0.66, 0.055), vec3(1.0, 0.26, 0.012), y);
        let hot = vec3(1.0, 0.93, 0.44);
        let glow = 1.0 - smoothstep(0.44, 0.95, rim);
        let core = (1.0 - smoothstep(0.15, 0.52, rim)) * (1.0 - smoothstep(0.26, 0.72, y));
        return vec4(mix(mix(edge, middle, glow), hot, core), 1.0);
    }

    // Petites braises indépendantes qui ralentissent en s'éloignant du foyer.
    for (var i = 0; i < 2; i++) {
        let cycle = t * 1.25 + f32(i) * 0.5;
        let age = fract(cycle);
        let drift = sin(floor(cycle) * 4.1 + f32(i) * 2.7 + phase);
        let spark = vec2(0.5 + drift * (0.12 + age * 0.25), 0.43 + 0.51 * age * (2.0 - age));
        if all(floor(vec2(p.x, h) * grid) == floor(spark * grid)) {
            return vec4(mix(vec3(1.0, 0.41, 0.045), vec3(0.64, 0.078, 0.009), age), 1.0);
        }
    }
    return vec4(0.0);
}

fn fire_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

fn fire_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(fire_hash(i), fire_hash(i + vec2(1.0, 0.0)), s.x),
               mix(fire_hash(i + vec2(0.0, 1.0)), fire_hash(i + vec2(1.0, 1.0)), s.x), s.y);
}

// Foyer du pack 128 : langues continues, braises et cœur incandescent dans la bouche du four.
fn furnace_fire(uv: vec2<f32>, time: f32, phase: f32) -> vec4<f32> {
    let local = (uv - vec2(0.25, 0.4375)) / vec2(0.5, 0.4375);
    if any(local < vec2(0.0)) || any(local >= vec2(1.0)) { return vec4(0.0); }
    let p = (floor(local * vec2(64.0, 56.0)) + 0.5) / vec2(64.0, 56.0);
    let h = 1.0 - p.y;
    let t = time + phase;
    let sway = (fire_noise(vec2(h * 4.0 - t * 1.4, phase)) - 0.5) * h * 0.15;
    let x = p.x + sway;
    let rising = fire_noise(vec2(x * 7.0 + phase, h * 4.0 - t * 2.8));
    let fine = fire_noise(vec2(x * 19.0 - phase, h * 11.0 - t * 5.2));
    let tongues = 0.5 + 0.5 * sin(x * 31.0 + sin(t * 3.2 + x * 8.0) * 1.3);
    let heat = 0.53 + rising * 0.33 + fine * 0.13 + tongues * 0.18
        - h * 1.15 - pow(abs(p.x - 0.5) * 2.0, 6.0) * 0.23;
    // La voûte, le cadre et les rivets restent à l'extérieur du foyer.
    let opening = abs(p.x - 0.5) < min(0.49, 0.14 + p.y * 1.15);
    if opening && heat > 0.12 {
        var color = mix(vec3(0.45, 0.025, 0.003), vec3(1.0, 0.23, 0.009),
            smoothstep(0.12, 0.33, heat));
        color = mix(color, vec3(1.0, 0.66, 0.055), smoothstep(0.34, 0.63, heat));
        color = mix(color, vec3(1.0, 0.95, 0.57), smoothstep(0.64, 0.93, heat));
        return vec4(color, smoothstep(0.12, 0.17, heat));
    }
    return vec4(0.0);
}

// Le brasier d'un bloc en feu : un bruit qui monte, d'autant plus rare qu'on s'élève. Les langues
// se détachent d'elles-mêmes, sans image à faire défiler.
fn block_fire(uv: vec2<f32>, time: f32, phase: f32) -> vec4<f32> {
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) { return vec4(0.0); }
    // Les mêmes gros pixels que les textures des blocs.
    let grid = vec2(18.0, 26.0);
    let p = (floor(uv * grid) + 0.5) / grid;
    let h = 1.0 - p.y;
    let t = time + phase;
    let sway = (fire_noise(vec2(h * 3.0 - t * 2.2, phase)) - 0.5) * h * 0.35;
    let x = p.x + sway;
    let broad = fire_noise(vec2(x * 4.0 + phase * 3.0, h * 2.6 - t * 2.4));
    let fine = fire_noise(vec2(x * 9.0 - phase, h * 6.0 - t * 4.6));
    let side = abs(p.x - 0.5) * 2.0;
    let heat = broad * 0.95 + fine * 0.55 - h * 1.25 - pow(side, 4.0) * 0.55 + 0.12;
    if heat > 0.16 {
        let red = vec3(0.62, 0.045, 0.004);
        let orange = vec3(1.0, 0.30, 0.012);
        let yellow = vec3(1.0, 0.68, 0.07);
        let pale = vec3(1.0, 0.94, 0.52);
        var color = mix(red, orange, smoothstep(0.18, 0.34, heat));
        color = mix(color, yellow, smoothstep(0.42, 0.62, heat));
        color = mix(color, pale, smoothstep(0.74, 0.98, heat));
        return vec4(color, 1.0);
    }
    // Des escarbilles qui montent au-dessus des langues.
    for (var i = 0; i < 3; i++) {
        let cycle = t * 0.9 + f32(i) * 0.37;
        let age = fract(cycle);
        let drift = fire_hash(vec2(floor(cycle), f32(i) + phase));
        let spark = vec2(0.15 + drift * 0.7 + sin(age * 7.0 + phase) * 0.06, 0.35 + age * 0.62);
        if all(floor(vec2(p.x, h) * grid) == floor(spark * grid)) {
            return vec4(mix(vec3(1.0, 0.55, 0.06), vec3(0.55, 0.06, 0.006), age), 1.0);
        }
    }
    return vec4(0.0);
}

// Les texels orange vif du bois représentent les fissures incandescentes.
fn torch_embers(albedo: vec3<f32>, time: f32, phase: f32) -> vec3<f32> {
    let mask = smoothstep(0.33, 0.66, albedo.r) * smoothstep(0.20, 0.55, albedo.r - albedo.g);
    let heat = 0.64 + 0.12 * sin(time * 7.1 + phase);
    return vec3(0.76, 0.13, 0.012) * mask * heat;
}
