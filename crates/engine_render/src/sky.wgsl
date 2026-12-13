struct SkyUniform {
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    horizon: vec4<f32>,
    zenith: vec4<f32>, // teinte du lieu (rgb) et sa force
    weather: vec3<f32>, // couverture, éclair, secondes
    seed: u32,
    drift: vec4<f32>, // le chemin des nuages, en blocs : xy maintenant, zw à l'image d'avant
    // La caméra de l'image précédente, pour retrouver chaque nuage dans l'historique.
    previous_right: vec4<f32>,
    previous_up: vec4<f32>,
    previous_forward: vec4<f32>,
    previous_eye: vec4<f32>, // w : part gardée de l'historique (0 : aucun)
};

@group(0) @binding(0) var<uniform> sky: SkyUniform;
@group(1) @binding(0) var cloud_image: texture_2d<f32>;
@group(1) @binding(1) var cloud_sampler: sampler;
// La passe des nuages seulement : les volumes de bruit et l'image précédente.
@group(1) @binding(2) var shape_noise: texture_3d<f32>;
@group(1) @binding(3) var detail_noise: texture_3d<f32>;
@group(1) @binding(4) var noise_sampler: sampler;
@group(1) @binding(5) var cloud_history: texture_2d<f32>;

struct SkyVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) ray: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyVertex {
    let corner = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[index];
    let ray = sky.forward.xyz + sky.right.xyz * corner.x + sky.up.xyz * corner.y;
    return SkyVertex(vec4(corner, 0.0, 1.0), ray, corner * vec2(0.5, -0.5) + 0.5);
}

fn hash_bits(key: u32) -> f32 {
    var bits = key;
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return f32((bits ^ (bits >> 16u)) >> 8u) * (1.0 / 16777216.0);
}

fn hash(cell: vec2<i32>, salt: u32) -> f32 {
    let p = bitcast<vec2<u32>>(cell);
    return hash_bits((p.x * 0x8da6b343u) ^ (p.y * 0xd8163841u) ^ (salt * 0xcb1ab31fu));
}

fn noise(p: vec2<f32>, salt: u32) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(cell, salt), hash(cell + vec2(1, 0), salt), u.x),
        mix(hash(cell + vec2(0, 1), salt), hash(cell + vec2(1, 1), salt), u.x),
        u.y,
    );
}

fn volume_noise(p: vec3<f32>, salt: u32) -> f32 {
    let cell = bitcast<vec3<u32>>(vec3<i32>(floor(p)));
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    let x0 = cell.x * 0x8da6b343u;
    let x1 = x0 + 0x8da6b343u;
    let y0 = cell.y * 0xd8163841u;
    let y1 = y0 + 0xd8163841u;
    let z0 = (cell.z * 0xcb1ab31fu) ^ salt;
    let z1 = ((cell.z + 1u) * 0xcb1ab31fu) ^ salt;
    let low = mix(mix(hash_bits(x0 ^ y0 ^ z0), hash_bits(x1 ^ y0 ^ z0), t.x),
        mix(hash_bits(x0 ^ y1 ^ z0), hash_bits(x1 ^ y1 ^ z0), t.x), t.y);
    let high = mix(mix(hash_bits(x0 ^ y0 ^ z1), hash_bits(x1 ^ y0 ^ z1), t.x),
        mix(hash_bits(x0 ^ y1 ^ z1), hash_bits(x1 ^ y1 ^ z1), t.x), t.y);
    return mix(low, high, t.z);
}

fn stars(ray: vec3<f32>) -> vec3<f32> {
    // Projection de l'hémisphère sur une grille fixe. Taille filtrée par pixel.
    let p = 135.0 * ray.xz / (1.0 + abs(ray.y));
    let cell = vec2<i32>(floor(p));
    let chance = hash(cell, 6143u);
    let magnitude = hash(cell, 7963u);
    let galactic_latitude = dot(ray, vec3(0.45, 0.55, 0.704));
    let band = exp(-26.0 * galactic_latitude * galactic_latitude);
    let offset = vec2(hash(cell, 827u), hash(cell, 1031u)) * 0.58 + 0.21;
    let radius = mix(0.060, 0.143, pow(magnitude, 3.5));
    let footprint = clamp(max(length(dpdx(p)), length(dpdy(p))) * 0.6, 0.012, 0.26);
    let spot = 1.0 - smoothstep(max(radius - footprint, 0.0), radius + footprint, length(fract(p) - offset));
    let strength = spot * step(mix(0.976, 0.955, band), chance)
        * radius / (radius + footprint) * (0.46 + 0.54 * magnitude);
    let star_color = mix(vec3(0.77, 0.86, 1.0), vec3(1.0, 0.84, 0.68), hash(cell, 3761u));
    let dust = 0.26 + 0.74 * noise(p * 0.082 + 23.0, 1769u);
    return star_color * strength + vec3(0.0045, 0.0050, 0.0086) * band * dust;
}

// Des cratères posés sur la sphère (et non sur le disque) : ils s'écrasent vers le bord.
fn craters(sphere: vec3<f32>, frequency: f32, salt: u32, lit: vec3<f32>) -> f32 {
    let p = sphere * frequency;
    let base = vec3<i32>(floor(p - 0.5));
    var shade = 0.0;
    for (var i = 0u; i < 8u; i += 1u) {
        let cell = base + vec3<i32>(vec3(i & 1u, (i >> 1u) & 1u, i >> 2u));
        let key = bitcast<vec3<u32>>(cell);
        let bits = (key.x * 0x8da6b343u) ^ (key.y * 0xd8163841u) ^ (key.z * 0xcb1ab31fu) ^ salt;
        if hash_bits(bits) < 0.45 {
            continue;
        }
        let center = vec3<f32>(cell) + 0.25
            + 0.5 * vec3(hash_bits(bits ^ 1u), hash_bits(bits ^ 2u), hash_bits(bits ^ 3u));
        let size = hash_bits(bits ^ 4u);
        let delta = (p - center) / mix(0.24, 0.62, size * size);
        let r = length(delta);
        if r < 1.35 {
            let floor_shade = 1.0 - smoothstep(0.55, 0.95, r);
            let rim = smoothstep(0.62, 0.95, r) * (1.0 - smoothstep(0.95, 1.35, r));
            // La paroi face à la lumière s'éclaire, celle qui lui tourne le dos s'assombrit.
            let slope = dot(delta / max(r, 0.001), lit);
            shade += rim * (0.10 + 0.24 * slope) - floor_shade * (0.10 + 0.16 * slope);
        }
    }
    return shade;
}

fn moon_surface(uv: vec2<f32>) -> vec3<f32> {
    let sphere = vec3(uv, sqrt(max(1.0 - dot(uv, uv), 0.0)));
    let lit = normalize(vec3(-0.45, 0.28, 0.85));
    // Les mers : de grandes plaines de basalte, aux côtes découpées.
    let broad = volume_noise(sphere * 1.7 + vec3(4.1, 9.3, 2.7), 17u) * 0.66
        + volume_noise(sphere * 3.9 + 11.0, 41u) * 0.24
        + volume_noise(sphere * 9.0, 67u) * 0.10;
    let mare = smoothstep(0.47, 0.60, broad);
    let grain = volume_noise(sphere * 23.0, 101u) - 0.5;
    var albedo = mix(0.80, 0.38, mare) + grain * 0.17;
    albedo += craters(sphere, 3.1, 291u, lit) * (1.0 - 0.45 * mare);
    albedo += craters(sphere, 7.3, 117u, lit) * 0.62;
    albedo += craters(sphere, 15.0, 733u, lit) * 0.34;
    // Un jeune cratère clair et ses rayons, au sud.
    let young = normalize(vec3(-0.16, -0.66, 0.73));
    let offset = sphere - young;
    let reach = length(offset);
    let around = atan2(dot(offset, vec3(0.0, 0.74, 0.67)), offset.x);
    let rays = smoothstep(0.52, 0.82, noise(vec2(around * 7.0, reach * 1.3), 557u));
    albedo += rays * 0.17 * exp(-2.3 * reach) * smoothstep(0.07, 0.16, reach);
    albedo += 0.30 * (1.0 - smoothstep(0.035, 0.075, reach));
    let light = 0.30 + 0.70 * pow(max(dot(sphere, lit), 0.0), 0.45);
    let tint = mix(vec3(0.99, 0.97, 0.93), vec3(0.85, 0.90, 1.0), mare);
    return tint * max(albedo, 0.1) * light * 0.95;
}

const CLOUD_BOTTOM: f32 = 202.0;
const CLOUD_TOP: f32 = 300.0;
const CLOUD_STEPS: u32 = 26u;
const CIRRUS_HEIGHT: f32 = 620.0;

fn remap(value: f32, low: f32, high: f32) -> f32 {
    return clamp((value - low) / (high - low), 0.0, 1.0);
}

// La météo à grande échelle : la formule que reprennent les reflets de l'eau.
fn cloud_weather(p: vec2<f32>) -> f32 {
    return 0.72 * noise(p * 0.0048, sky.seed) + 0.28 * noise(p * 0.011 + 41.3, sky.seed + 5u);
}

// `q` suit le nuage (dérive retirée), `h` va de 0 (la base) à 1 (le plafond).
fn cloud_density(q: vec3<f32>, h: f32, weather: f32, overcast: f32, detail: f32) -> f32 {
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let coverage = smoothstep(0.34, 0.74, weather + overcast * 0.42);
    if coverage <= 0.0 {
        return 0.0;
    }
    // Base plate, sommet d'autant plus haut que la météo est chargée.
    let ceiling = mix(0.34, 1.0, smoothstep(0.42, 0.80, weather + overcast * 0.15));
    let profile = smoothstep(0.0, 0.09, h) * (1.0 - smoothstep(ceiling * 0.45, ceiling, h));
    if profile <= 0.0 {
        return 0.0;
    }
    let body = textureSampleLevel(shape_noise, noise_sampler, q / 270.0, 0.0).r;
    let filled = coverage * mix(0.42, 1.0, profile);
    var density = remap(body, 1.0 - filled * mix(0.80, 1.0, overcast), 1.0) * profile;
    if density > 0.0 && detail > 0.0 {
        let grain = textureSampleLevel(detail_noise, noise_sampler, q / 58.0, 0.0).r;
        // Filaments en bas, choux-fleurs en haut ; seuls les bords sont rongés.
        let eroding = mix(1.0 - grain, grain, smoothstep(0.08, 0.34, h));
        density = remap(density, (1.0 - eroding) * 0.52 * detail * (1.0 - density), 1.0);
    }
    return clamp(density * 3.0, 0.0, 1.0);
}

fn phase(cosine: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / pow(1.0 + g2 - 2.0 * g * cosine, 1.5);
}

// Le point du ciel vu à l'image précédente : on mélange avec ce qu'on y avait calculé.
fn accumulate(current: vec4<f32>, point: vec3<f32>) -> vec4<f32> {
    let keep = sky.previous_eye.w;
    if keep <= 0.0 {
        return current;
    }
    let moved = point - vec3(sky.drift.x - sky.drift.z, 0.0, sky.drift.y - sky.drift.w);
    let d = moved - sky.previous_eye.xyz;
    let depth = dot(d, sky.previous_forward.xyz);
    if depth <= 0.0 {
        return current;
    }
    let right = sky.previous_right.xyz;
    let up = sky.previous_up.xyz;
    let ndc = vec2(dot(d, right) / dot(right, right), dot(d, up) / dot(up, up)) / depth;
    let uv = ndc * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return current;
    }
    return mix(current, textureSampleLevel(cloud_history, cloud_sampler, uv, 0.0), keep);
}

@fragment
fn fs_clouds(in: SkyVertex) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    let sun = normalize(sky.sun.xyz);
    let overcast = clamp(sky.weather.x, 0.0, 1.0);
    let eye = sky.eye.xyz;
    let slope = select(-max(abs(ray.y), 0.0001), max(abs(ray.y), 0.0001), ray.y >= 0.0);
    let lower = (CLOUD_BOTTOM - eye.y) / slope;
    let upper = (CLOUD_TOP - eye.y) / slope;
    let start = max(0.0, min(lower, upper));
    // Les couches s'effacent dans la brume avant l'horizon. Ce plafond borne
    // la longueur à échantillonner même si le rayon frôle le volume.
    let end = min(min(max(lower, upper), 1900.0), start + 620.0);

    // Décalage des échantillons, différent d'un pixel et d'une image à l'autre : l'accumulation
    // moyenne ces positions, ce qui remplit les trous entre deux pas.
    let frame = sky.right.w;
    let jitter = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715)))
        + frame * 0.61803399);

    // Le soleil le jour, la lune la nuit (les deux sont éteints au moment du relais).
    let lunar = sun.y < -0.13;
    let source = select(sun, -sun, lunar);
    let light_dir = normalize(vec3(source.x, max(source.y, 0.08), source.z));
    let day = smoothstep(-0.16, 0.18, sun.y);
    let dusk = exp(-30.0 * sun.y * sun.y);
    var direct = mix(vec3(1.0, 0.95, 0.86), vec3(1.10, 0.52, 0.26), dusk * 0.95)
        * smoothstep(-0.13, 0.04, sun.y) * 0.84;
    if lunar {
        direct = vec3(0.10, 0.14, 0.24) * smoothstep(0.13, 0.34, -sun.y);
    }
    let through_weather = 1.0 - smoothstep(0.50, 0.96, overcast) * 0.92;
    direct *= through_weather;
    var sky_light = mix(vec3(0.014, 0.022, 0.048), vec3(0.50, 0.62, 0.82), day);
    sky_light = mix(sky_light, vec3(0.32, 0.25, 0.46), dusk * 0.65);
    let base_light = mix(sky_light * 0.62, sky.horizon.rgb * 0.62, 0.35);
    let cosine = dot(ray, source);
    // Lobe avant (le liseré à contre-jour) et un peu de retour vers l'observateur.
    let forward = min(mix(phase(cosine, 0.55), phase(cosine, -0.22), 0.42), 3.2);

    var transmission = 1.0;
    var scatter = vec3(0.0);
    var weighted_t = 0.0;
    var weight = 0.0;
    if end > start {
        let step_size = max((end - start) / f32(CLOUD_STEPS), 3.0);
        var t = start + step_size * jitter;
        for (var i = 0u; i < CLOUD_STEPS; i += 1u) {
            if t >= end {
                break;
            }
            let p = eye + ray * t;
            let q = vec3(p.x - sky.drift.x, p.y - CLOUD_BOTTOM, p.z - sky.drift.y);
            let h = q.y / (CLOUD_TOP - CLOUD_BOTTOM);
            let weather = cloud_weather(q.xz);
            let detail = 1.0 - smoothstep(700.0, 1200.0, t);
            let density = cloud_density(q, h, weather, overcast, detail);
            if density > 0.002 {
                // Ce que les nuages entre ce point et l'astre laissent passer.
                var depth = 0.0;
                var reach = 0.0;
                var span = 9.0;
                for (var j = 0u; j < 3u; j += 1u) {
                    let at = q + light_dir * (reach + span * 0.5);
                    let height = at.y / (CLOUD_TOP - CLOUD_BOTTOM);
                    depth += cloud_density(at, height, weather, overcast, 0.0) * span;
                    reach += span;
                    span *= 2.1;
                }
                let tau = depth * 0.075;
                // La diffusion multiple garde un peu de lumière au cœur des gros nuages.
                let sunlight = max(exp(-tau), 0.42 * exp(-tau * 0.22));
                let powder = 1.0 - 0.45 * exp(-density * 5.0) * (1.0 - smoothstep(0.2, 0.9, cosine));
                var light = mix(base_light, sky_light, smoothstep(0.0, 0.75, h))
                    * (1.0 - 0.28 * density)
                    + direct * sunlight * powder * (0.62 + 0.38 * forward);
                light *= 1.0 - 0.45 * overcast;
                if overcast > 0.0 {
                    // Sous la pluie le plafond est continu : de larges masses sombres le modèlent.
                    let mass = textureSampleLevel(shape_noise, noise_sampler, q / 760.0, 0.0).r;
                    let heavy = 0.6 * smoothstep(0.40, 0.75, mass) + 0.4 * smoothstep(0.35, 0.70, weather);
                    light *= 1.0 + overcast * (0.55 - heavy) * 0.95;
                }
                light = mix(light, vec3(0.80, 0.86, 1.0), sky.weather.y * 0.7);
                let haze = smoothstep(420.0, 1850.0, t);
                light = mix(light, sky.horizon.rgb, haze * 0.82);
                let alpha = (1.0 - exp(-density * step_size * 0.11)) * (1.0 - haze * haze);
                scatter += transmission * alpha * light;
                transmission *= 1.0 - alpha;
                weighted_t += transmission * alpha * t;
                weight += transmission * alpha;
                if transmission < 0.02 {
                    transmission = 0.0;
                    break;
                }
            }
            t += step_size;
        }
    }

    // Un voile de cirrus très haut, derrière les cumulus : une seule lecture par pixel.
    let to_veil = (CIRRUS_HEIGHT - eye.y) / max(ray.y, 0.0001);
    if ray.y > 0.02 && to_veil > 0.0 && transmission > 0.0 {
        let p = eye.xz + ray.xz * to_veil - sky.drift.xy * 1.7;
        let along = vec2(p.x * 0.55 + p.y * 0.83, p.y * 0.55 - p.x * 0.83);
        let patches = noise(along * vec2(0.0016, 0.0024) + 17.0, sky.seed + 211u);
        let streaks = textureSampleLevel(
            shape_noise, noise_sampler, vec3(along.x / 1500.0, along.y / 520.0, 0.37), 0.0).r;
        let veil = smoothstep(0.55, 0.90, patches) * smoothstep(0.34, 0.86, streaks)
            * 0.34 * (1.0 - overcast) * smoothstep(0.06, 0.30, ray.y);
        let color = sky_light * 0.75 + direct * (0.35 + 0.22 * forward);
        scatter += transmission * veil * color;
        transmission *= 1.0 - veil;
    }

    let far = select(min(start + 200.0, max(end, start)), weighted_t / max(weight, 0.0001),
        weight > 0.001);
    let distance = select(1500.0, far, far > 0.0);
    return accumulate(vec4(scatter, 1.0 - transmission), eye + ray * distance);
}

// Diffusion des molécules selon l'angle (Rayleigh) et lobe avant des aérosols (Mie).
// Ces termes analytiques donnent une direction à la lumière sans table précalculée.
fn atmosphere(ray: vec3<f32>, sun: vec3<f32>, overcast: f32) -> vec3<f32> {
    let altitude = max(ray.y, 0.0);
    let sun_dot = dot(ray, sun);
    let rayleigh = 0.75 * (1.0 + sun_dot * sun_dot);
    let mie = pow(0.0625 / (1.5625 - 1.5 * sun_dot), 1.5);
    let day = smoothstep(-0.11, 0.26, sun.y);
    let twilight = smoothstep(-0.30, -0.08, sun.y) * (1.0 - smoothstep(0.0, 0.26, sun.y));
    let sky_blue = vec3(0.038, 0.19, 0.47) * (0.78 + 0.22 * rayleigh);
    let night_blue = vec3(0.0015, 0.003, 0.012);
    var zenith = mix(night_blue, sky_blue, day) + vec3(0.026, 0.036, 0.098) * twilight;
    // La teinte du lieu garde la clarté de l'heure (rapportée à celle du bleu de midi).
    let luma = vec3(0.2126, 0.7152, 0.0722);
    let tinted = sky.zenith.rgb * (dot(zenith, luma) / dot(vec3(0.038, 0.19, 0.47), luma));
    zenith = mix(zenith, tinted, sky.zenith.w * (1.0 - 0.5 * twilight));
    let gray = dot(zenith, vec3(0.2126, 0.7152, 0.0722));
    zenith = mix(zenith, gray * vec3(0.63, 0.76, 0.94), overcast * 0.87);
    let separation = smoothstep(0.0, 0.20, altitude);
    let haze = sky.horizon.rgb;
    var color = mix(haze, zenith, 1.0 - exp(-altitude * 2.85));
    let sunward = pow(max(sun_dot, 0.0), 3.5);
    let low_air = exp(-altitude * 4.2) * separation;
    let warmth = vec3(0.52, 0.154, 0.031) * sunward;
    let blue_hour = vec3(0.033, 0.055, 0.108) * (1.0 - sunward);
    color += (warmth + blue_hour) * twilight * low_air * (1.0 - overcast);
    let glow = vec3(1.0, 0.77, 0.50) * mie * smoothstep(-0.08, 0.10, sun.y);
    return color + glow * (1.0 - overcast) * (0.11 + 0.24 * twilight) * separation;
}

// Entrées de l'effet de ciel V1, après composition des nuages.
struct SkyEffect {
    color: vec3<f32>,
    ray: vec3<f32>,
    sun: vec3<f32>,
    overcast: f32,
    underwater: f32,
    time: f32,
};

// VOXEL_PACK_BEGIN
fn voxel_sky(input: SkyEffect) -> vec3<f32> {
    return input.color;
}
// VOXEL_PACK_END

@fragment
fn fs_sky(in: SkyVertex) -> @location(0) vec4<f32> {
    let ray = normalize(in.ray);
    let sun = normalize(sky.sun.xyz);
    let overcast = clamp(sky.weather.x, 0.0, 1.0);
    let night = 1.0 - smoothstep(-0.32, -0.11, sun.y);
    let haze = sky.horizon.rgb;
    var color = atmosphere(ray, sun, overcast);
    let sun_dot = dot(ray, sun);
    let moon_dot = -sun_dot;
    // Près de l'horizon l'air grossit l'astre et l'aplatit.
    let low = exp(-60.0 * sun.y * sun.y);
    let sun_radius = 0.045 * (1.0 + 0.16 * exp(-18.0 * abs(sun.y)));
    let moon_radius = 0.058 * (1.0 + 0.12 * exp(-18.0 * abs(sun.y)));
    let horizon_mask = smoothstep(0.0, 0.055, ray.y);
    let disc_horizon = smoothstep(-0.008, 0.012, ray.y);
    let sun_up = smoothstep(-0.048, 0.018, sun.y);
    let moon_up = smoothstep(-0.058, 0.023, -sun.y);
    // Distance au centre, en rayons du disque.
    var to_sun = ray - sun;
    to_sun.y *= 1.0 + 0.24 * low;
    let sun_r = length(to_sun) / sun_radius;
    let moon_r = length(ray + sun) / moon_radius;
    let pixel = max(fwidth(dot(ray, sun)) / (sun_radius * sun_radius * max(sun_r, 0.5)), 0.01);
    let sun_disc = (1.0 - smoothstep(1.0 - pixel, 1.0 + pixel, sun_r)) * sun_up * disc_horizon
        * step(0.0, sun_dot);
    let moon_disc = (1.0 - smoothstep(1.0 - pixel, 1.0 + pixel, moon_r)) * moon_up * disc_horizon
        * step(0.0, moon_dot);
    let open_sky = (1.0 - overcast) * (1.0 - overcast);
    if night > 0.0 {
        let turn = sun.xy / max(length(sun.xy), 0.0001);
        let star_ray = vec3(dot(ray.xz, vec2(turn.x, -turn.y)), ray.y, dot(ray.xz, turn.yx));
        color += stars(star_ray) * night * open_sky * horizon_mask * (1.0 - moon_disc);
    }
    let warm = exp(-22.0 * max(sun.y, 0.0) * max(sun.y, 0.0));
    let solar_glow = mix(vec3(1.0, 0.88, 0.62), vec3(1.0, 0.42, 0.11), warm);
    if sun_dot > 0.0 {
        let outside = max(sun_r - 1.0, 0.0);
        let corona = 0.30 * exp(-outside * 3.4) + 0.11 * exp(-outside * 0.75);
        color += solar_glow * corona * sun_up * open_sky * horizon_mask;
    }
    if moon_dot > 0.0 {
        let outside = max(moon_r - 1.0, 0.0);
        let halo = vec3(0.070, 0.098, 0.150) * exp(-outside * 3.0)
            + vec3(0.022, 0.036, 0.066) * exp(-outside * 0.55);
        color += halo * moon_up * open_sky * horizon_mask;
    }
    if sun_disc > 0.0 {
        // Le bord du soleil est plus sombre et plus orangé que son centre.
        let mu = pow(max(1.0 - sun_r * sun_r, 0.0), 0.3);
        let core = mix(vec3(1.0, 0.995, 0.94), vec3(1.0, 0.80, 0.40), warm);
        let edge = mix(vec3(1.0, 0.83, 0.42), vec3(0.96, 0.33, 0.06), warm);
        color = mix(color, mix(edge, core, mu), sun_disc * open_sky);
    }
    if moon_disc > 0.0 {
        let direction = -sun;
        let axis = select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(direction.y) > 0.98);
        let right = normalize(cross(axis, direction));
        let uv = vec2(dot(ray, right), dot(ray, cross(direction, right))) / moon_radius;
        let extinction = mix(vec3(1.0, 0.72, 0.45), vec3(1.0), smoothstep(-0.02, 0.25, -sun.y));
        color = mix(color, moon_surface(uv) * extinction, moon_disc * open_sky);
    }

    let jitter = hash(vec2<i32>(in.position.xy), 199u);
    color = mix(color, vec3(0.78, 0.84, 0.94), sky.weather.y * 0.38);
    // L'image intermédiaire contient déjà la lumière multipliée par l'opacité.
    let cloud = textureSampleLevel(cloud_image, cloud_sampler, in.uv, 0.0);
    // Épaulement doux : les sommets très éclairés gardent leur relief au lieu de saturer.
    let lit = cloud.rgb / max(cloud.a, 0.0001);
    let soft = min(lit, vec3(0.82)) + 0.18 * (1.0 - exp(-max(lit - 0.82, vec3(0.0)) / 0.18));
    color = color * (1.0 - cloud.a) + soft * cloud.a;
    color = mix(color, haze, sky.horizon.w);
    // Léger tramage avant la conversion sRGB pour adoucir les dégradés sombres.
    let dither = (jitter - 0.5) * 0.0011;
    let tinted = voxel_sky(SkyEffect(color, ray, sun, overcast, sky.horizon.w, sky.weather.z));
    return vec4(max(tinted + dither, vec3(0.0)), 1.0);
}
