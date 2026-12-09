// Shader des boîtes instanciées (les entités) : un cube unité, déplacé, étiré et tourné
// par instance, éclairé comme les chunks (ciel × jour, torches, brouillard).

struct Camera {
    view_proj: mat4x4<f32>,
    position_fog_start: vec4<f32>,
    fog_color_end: vec4<f32>,
    sun: vec4<f32>,
    sun_color: vec4<f32>,
};

const SURFACE_LAVA_BUBBLE: u32 = 4u;
const SURFACE_LAVA_DROP: u32 = 5u;
const SURFACE_SOFT_PARTICLE: u32 = 6u;
const SURFACE_WATER_DROP: u32 = 7u;
const SURFACE_LAVA_STAIN: u32 = 8u;
const SURFACE_HOT_ROCK: u32 = 10u;

@group(0) @binding(0)
var<uniform> camera: Camera;
@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

struct VertexIn {
    // Un cube de (0, 0, 0) à (1, 1, 1).
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(15) uv_surface: vec3<f32>,
};

// Données propres à chaque boîte (une entrée du tampon d'instances).
struct InstanceIn {
    @location(2) center: vec3<f32>,
    @location(3) size: vec3<f32>,
    @location(4) color: vec3<f32>,
    @location(5) yaw: f32,
    @location(6) light: vec2<f32>,
    @location(7) opacity: f32,
    @location(8) textures: vec3<u32>,
    @location(9) cutout: u32,
    @location(10) uv_min: vec3<f32>,
    @location(11) uv_max: vec3<f32>,
    // x : angle de balancement (autour de l'axe latéral z), y : hauteur du pivot au-dessus du centre.
    @location(12) swing: vec2<f32>,
    @location(13) ends: vec2<u32>,
    @location(14) orientation: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) light: vec2<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) texture: u32,
    @location(6) @interpolate(flat) cutout: u32,
    @location(7) opacity: f32,
};

// Rotation autour de y : l'avant du modèle (+x) regarde dans la direction `yaw`.
fn rotate_y(v: vec3<f32>, yaw: f32) -> vec3<f32> {
    let c = cos(yaw);
    let s = sin(yaw);
    return vec3<f32>(v.x * c - v.z * s, v.y, v.x * s + v.z * c);
}

// Rotation autour de l'axe latéral (z) : un angle positif envoie le bas vers l'avant (+x).
fn rotate_z(v: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec3<f32>(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
}

fn rotate_quat(v: vec3<f32>, q: vec4<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@vertex
fn vs_main(vertex: VertexIn, instance: InstanceIn) -> VertexOut {
    var out: VertexOut;
    var local = (vertex.position - vec3<f32>(0.5)) * instance.size;
    var normal = vertex.normal;
    if vertex.uv_surface.z > 0.0 {
        // Le bandage est moins large que haut : corriger les normales de ses chanfreins.
        normal = normalize(normal / instance.size);
    }
    if instance.swing.x != 0.0 {
        // Une patte pivote par la hanche : on tourne autour du point d'attache.
        let pivot = vec3<f32>(0.0, instance.swing.y, 0.0);
        local = pivot + rotate_z(local - pivot, instance.swing.x);
        normal = rotate_z(normal, instance.swing.x);
    }
    var world = instance.center + rotate_quat(rotate_y(local, instance.yaw), instance.orientation);
    let billboard = instance.cutout == SURFACE_LAVA_BUBBLE
        || instance.cutout == SURFACE_LAVA_DROP || instance.cutout == SURFACE_SOFT_PARTICLE;
    if billboard {
        // Le cube devient un panneau face à la caméra. Ses chants sont dégénérés,
        // une seule des deux faces XY survit au culling ; aucune double transparence.
        let toward = normalize(camera.position_fog_start.xyz - instance.center);
        let reference = select(vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0), abs(toward.y) > 0.98);
        let right = normalize(cross(reference, toward));
        let up = cross(toward, right);
        world = instance.center + right * (vertex.position.x - 0.5) * instance.size.x
            + up * (vertex.position.y - 0.5) * instance.size.y;
    }
    if instance.cutout == SURFACE_WATER_DROP {
        // Étirée dans le sens de sa course, vue en perspective : de face, elle reste ronde.
        let toward = normalize(camera.position_fog_start.xyz - instance.center);
        let course = instance.orientation.xyz - toward * dot(instance.orientation.xyz, toward);
        let seen = length(course);
        let up = select(normalize(cross(toward, vec3(1.0, 0.0, 0.0))), course / max(seen, 0.001), seen > 0.05);
        let right = normalize(cross(up, toward));
        let stretch = max(instance.size.x, instance.size.y * seen);
        world = instance.center + right * (vertex.position.x - 0.5) * instance.size.x
            + up * (vertex.position.y - 0.5) * stretch;
    }
    out.clip_position = camera.view_proj * vec4<f32>(world, 1.0);
    out.color = instance.color;
    out.normal = rotate_quat(rotate_y(normal, instance.yaw), instance.orientation);
    out.world_position = world;
    out.light = instance.light;
    let p = mix(instance.uv_min, instance.uv_max, vertex.position);
    out.texture = instance.textures.y;
    if abs(vertex.normal.y) > 0.5 {
        out.texture = select(instance.textures.z, instance.textures.x, vertex.normal.y > 0.0);
        out.uv = p.xz;
    } else if abs(vertex.normal.x) > 0.5 {
        out.uv = vec2<f32>(p.z, 1.0 - p.y);
    } else {
        let layer = select(instance.ends.x, instance.ends.y, vertex.normal.z > 0.0);
        out.texture = select(out.texture, layer, layer != 0u);
        out.uv = vec2<f32>(p.x, 1.0 - p.y);
    }
    if vertex.uv_surface.z > 0.0 {
        out.uv = vertex.uv_surface.xy;
        out.texture = select(instance.textures.y, instance.textures.x, vertex.uv_surface.z < 1.5);
    }
    out.cutout = instance.cutout;
    out.opacity = instance.opacity;
    if billboard || instance.cutout == SURFACE_WATER_DROP {
        out.uv = vertex.position.xy;
        out.texture = 0u;
    }
    return out;
}

fn brightness(level: f32) -> f32 {
    return pow(0.8, (1.0 - level) * 15.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Échantillonnage inconditionnel : dérivées bien définies sur les limites de face.
    let texel = textureSample(block_textures, block_sampler, in.uv, in.texture);
    if in.cutout != 0u && in.cutout != SURFACE_TORCH_FLAME && texel.a < 0.5 { discard; }
    let sun_direction = normalize(camera.sun.xyz);
    let facing = max(dot(normalize(in.normal), sun_direction), 0.0) * step(0.0, sun_direction.y);
    let sky = brightness(in.light.x) * camera.sun.w * (0.6 + 0.4 * facing) * camera.sun_color.rgb;
    let torch = brightness(in.light.y) * vec3<f32>(1.0, 0.82, 0.6);
    // Les faces du bas un peu plus sombres : les boîtes ont du relief même dans l'ombre.
    let shade = 0.8 + 0.2 * max(in.normal.y, 0.0);
    var lit = in.color * texel.rgb * (max(sky, torch) + 0.03) * shade;
    var crack = 1.0;
    if in.cutout == SURFACE_HOT_ROCK {
        // Des fentes qui rougeoient dans la roche : le reste de la nappe est transparent.
        let q = in.world_position;
        let n = fire_noise(q.xz * 3.1 + q.y * vec2<f32>(1.7, 2.3))
            + 0.5 * fire_noise(q.zx * 7.3 - q.y * 3.1);
        crack = 1.0 - smoothstep(0.0, 0.2, abs(n / 1.5 - 0.5));
        lit = in.color * (0.5 + 1.5 * crack);
    }
    if in.cutout == SURFACE_TORCH_FLAME {
        let flame = torch_flame(in.uv, camera.sun_color.w, 0.0);
        if flame.a < 0.5 { discard; }
        lit = flame.rgb;
    }
    if in.cutout == SURFACE_TORCH_WOOD {
        lit += torch_embers(in.color * texel.rgb, camera.sun_color.w, 0.0);
    }
    if in.cutout == SURFACE_LAVA_BUBBLE || in.cutout == SURFACE_LAVA_DROP {
        let p = in.uv * 2.0 - 1.0;
        let r2 = dot(p, p);
        if r2 >= 1.0 { discard; }
        let z = sqrt(1.0 - r2);
        let n = vec3(p, z);
        let highlight = pow(max(dot(n, normalize(vec3(-0.4, 0.6, 1.0))), 0.0), 28.0);
        if in.cutout == SURFACE_LAVA_BUBBLE {
            let rim = (1.0 - smoothstep(0.0, 0.48, z)) * (0.45 + 0.55 * max(-p.y, 0.0));
            // Une cloque de matière en fusion : rouge au sommet, plus vive là où sa peau s'amincit.
            lit = mix(vec3(0.5, 0.045, 0.002), in.color, 0.25 + 0.75 * rim) * (0.8 + 0.3 * z)
                + vec3(0.9, 0.5, 0.08) * highlight * 0.6;
        } else {
            lit = in.color * (0.45 + 0.55 * z) + vec3(0.18, 0.045, 0.002) * highlight;
        }
    }
    if in.cutout == SURFACE_LAVA_STAIN {
        // Seul le dessus se voit ; le contour part en pointes, différentes d'une tache à l'autre.
        if in.normal.y < 0.5 { discard; }
        let p = in.uv * 2.0 - 1.0;
        let angle = atan2(p.y, p.x);
        let seed = dot(floor(in.world_position.xz * 2.0), vec2(1.7, 2.9));
        let edge = 0.66 + 0.2 * sin(angle * 3.0 + seed) + 0.13 * sin(angle * 7.0 - seed * 2.0);
        let r = length(p);
        if r > edge { discard; }
        // Le bord refroidit avant le cœur.
        lit = in.color * (1.15 - 0.65 * smoothstep(0.35, 1.0, r / edge));
    }
    var drop_shape = 1.0;
    if in.cutout == SURFACE_WATER_DROP {
        // Une larme : ronde et claire en tête, effilée vers la queue, avec un éclat.
        let p = in.uv * 2.0 - 1.0;
        let width = mix(0.35, 1.0, in.uv.y);
        let reach = p.x * p.x / (width * width) + p.y * p.y;
        drop_shape = (1.0 - smoothstep(0.25, 1.0, reach)) * mix(0.45, 1.0, in.uv.y);
        let glint = 1.0 - smoothstep(0.0, 0.4, length(p - vec2<f32>(-0.2, 0.45)));
        let day = brightness(in.light.x) * camera.sun.w * camera.sun_color.rgb;
        lit = in.color * (max(day * 0.95, torch) + 0.04) + day * glint * 0.45;
    }
    let offset = in.world_position.xz - camera.position_fog_start.xz;
    let fog = smoothstep(camera.position_fog_start.w, camera.fog_color_end.w, length(offset));
    var opacity = texel.a * in.opacity * drop_shape * crack;
    if in.cutout == SURFACE_SOFT_PARTICLE {
        let p = in.uv * 2.0 - 1.0;
        opacity *= 1.0 - smoothstep(0.06, 1.0, dot(p, p));
    }
    return vec4<f32>(mix(lit, camera.fog_color_end.rgb, fog), opacity);
}
