// Shader des chunks : chaque sommet porte sa position dans le chunk, sa normale, sa
// couleur et sa lumière, en format compact (24 octets, voir `ColorVertex`). L'origine
// du chunk arrive à part, une fois pour tout le maillage (une « instance »).

struct Camera {
    view_proj: mat4x4<f32>,
    // xyz : position de la caméra, w : début du brouillard.
    position_fog_start: vec4<f32>,
    // rgb : couleur du brouillard (le ciel), w : fin du brouillard.
    fog_color_end: vec4<f32>,
    // xyz : direction vers le soleil, w : intensité du jour (0 la nuit, 1 à midi).
    sun: vec4<f32>,
    // rgb : teinte de la lumière du ciel, w : le temps en secondes (pour le vent).
    sun_color: vec4<f32>,
    // Immersion, altitude de la surface, couverture nuageuse et ciel dynamique actif.
    water: vec4<f32>,
    chest_lids: array<vec4<f32>, 4>,
    shadow_projection: mat4x4<f32>,
    // Poids de l’ombre, lumière lunaire, profondeur en blocs, mélange des deux angles.
    shadow_strength: vec4<f32>,
    cloud_weather: vec4<u32>,
    shadow_projection_next: mat4x4<f32>,
    // xy : direction du vent (unitaire, dans le plan horizontal), z : sa force (0 à 1), w :
    // l'horloge de ses oscillations.
    wind: vec4<f32>,
    // xyz : cellule minée, w : avancement (0 : aucune fissure).
    mining_block: vec4<f32>,
    mining_impact: vec4<f32>,
    // xy : le chemin parcouru par l'air, en blocs (les rafales le suivent).
    wind_flow: vec4<f32>,
    // Le terrain lointain se retire sous les chunks détaillés : xy : la colonne (en chunks) au
    // centre du monde détaillé, z : le rayon au carré (0 : aucun découpage).
    far_cutout: vec4<f32>,
    // La cascade d'ombres lointaine : sa projection ; x : 1 si une carte est prête, y : sa couche
    // (2 ou 3 : elles alternent, voir `FarCascade`).
    shadow_far_projection: mat4x4<f32>,
    shadow_far: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

// Les textures des blocs : un tableau de couches 16 × 16 (la couche 0 est blanche).
@group(1) @binding(0)
var block_textures: texture_2d_array<f32>;
@group(1) @binding(1)
var block_sampler: sampler;
@group(2) @binding(0) var sun_depth: texture_depth_2d_array;
@group(2) @binding(1) var sun_compare: sampler_comparison;

struct VertexIn {
    // Position dans le chunk : (p + 8) × 1024 ; w : index du bloc animé (x + 32z + 1024y).
    @location(0) position: vec4<u32>,
    // Déjà ramenée de -127..127 à -1..1 par le GPU (`Snorm8x4`) ; w : vitesse × 8 / 127.
    @location(1) normal: vec4<f32>,
    @location(2) color: vec4<f32>,
    // x : ciel, y : blocs, z : AO ; w : axe de rotation / 255 (X = 0, Y = 1, Z = 2).
    @location(3) light: vec4<f32>,
    // Les 16 bits du bas : la couche de texture ; au-dessus, des drapeaux.
    @location(4) texture: u32,
    // L'origine du chunk dans le monde (xyz) et, pour une structure mobile, son lacet (w) :
    // les sommets tournent autour de l'axe vertical avant d'être placés.
    @location(5) origin: vec4<f32>,
    // La base des coordonnées de texture (xyz) : l'origine du chunk dans son propre repère.
    // Pour le monde, c'est l'origine ; pour une structure qui bouge, ses coordonnées locales,
    // afin que les textures restent collées aux blocs. `w` : l'échelle des positions locales
    // (0 ou 1 : un bloc par unité ; un terrain lointain en met 4, 8, 16... par unité).
    @location(6) uv_base: vec4<f32>,
    // Le penchant d'une structure (une voiture sur une pente) : axe (xyz) et angle (w),
    // appliqué avant le lacet.
    @location(7) lean: vec4<f32>,
};

// Le codage des positions (voir `engine_voxel::POSITION_SCALE` et `POSITION_BIAS`).
const POSITION_SCALE: f32 = 1024.0;
const POSITION_BIAS: f32 = 8.0;

// Les drapeaux de `texture` (voir `engine_voxel::mesh`).
const FLAG_CUTOUT: u32 = 65536u;   // 1 << 16 : pixels transparents découpés
const FLAG_SWAY: u32 = 131072u;    // 1 << 17 : se balance au vent
const FLAG_FILLED: u32 = 262144u;  // 1 << 18 : pixels transparents remplis (feuille opaque)
const FLAG_ROTATE: u32 = 524288u;
const FLAG_FURNACE_FIRE: u32 = 1048576u;
const FLAG_GROUND: u32 = 2097152u;
const FLAG_WATER: u32 = 4194304u;   // 1 << 22 : eau libre, animée
const FLAG_LAVA: u32 = FLAG_WATER | FLAG_FURNACE_FIRE;
const TURN_SHIFT: u32 = 23u;        // 2 bits : quarts de tour de la texture (les rails)
const FLAG_MODEL_UV: u32 = 1u << 25u;
const FLAG_DOOR_OPEN: u32 = 1u << 26u;
const FLAG_CHEST_LID: u32 = 1u << 27u;
const FLAG_TORCH_FLAME: u32 = 1u << 28u;
const FLAG_TORCH_WOOD: u32 = 1u << 29u;
const FLAG_PLANT: u32 = 1u << 30u;     // un sommet souple d'une plante : il plie, pas comme une feuille
const FLAG_PLANT_UV: u32 = 1u << 31u;
// Une plante sous l'eau : le bit de la porte ouverte, qui n'a de sens qu'avec `FLAG_MODEL_UV`.
const FLAG_AQUATIC: u32 = FLAG_DOOR_OPEN;
const TEXTURE_MASK: u32 = 65535u;

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) light: vec3<f32>,
    // `flat` : un entier ne s'interpole pas, on garde la valeur du premier sommet.
    @location(4) @interpolate(flat) texture: u32,
    @location(5) @interpolate(flat) flags: u32,
    // Position et normale dans le repère des textures (celui de la structure, s'il y en a une).
    @location(6) tex_position: vec3<f32>,
    @location(7) tex_normal: vec3<f32>,
    @location(8) water_depth: f32,
    @location(9) @interpolate(flat) side_tint: u32,
    // 1 pour un maillage de terrain lointain (positions à l'échelle).
    @location(10) @interpolate(flat) is_far: u32,
    // Pour l'eau. x : la proximité d'une berge (dessus) ou du pied d'une chute (côtés), de 0 à 1.
    // y : la hauteur sous le sommet de la chute, en blocs.
    @location(11) water_edge: vec2<f32>,
};

// Fait tourner un vecteur autour de l'axe vertical (même convention que `rotate_y` côté jeu).
fn rotate_y(v: vec3<f32>, yaw: f32) -> vec3<f32> {
    let s = sin(yaw);
    let c = cos(yaw);
    return vec3<f32>(v.x * c - v.z * s, v.y, v.x * s + v.z * c);
}

fn rotate_axis(v: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    return v * c + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - c);
}

fn project_vertex(vertex: VertexIn, projection: mat4x4<f32>, foliage_wind: bool) -> VertexOut {
    var out: VertexOut;
    var local = vec3<f32>(vertex.position.xyz) / POSITION_SCALE - vec3<f32>(POSITION_BIAS);
    if vertex.uv_base.w > 1.0 {
        local = local * vertex.uv_base.w;
    }
    // Les UV restent dans le repère de repos : la texture tourne avec la pièce.
    var tex_position = vertex.uv_base.xyz + local;
    var tex_normal = vertex.normal.xyz;
    let detailed_plant = (vertex.texture & FLAG_PLANT_UV) != 0u;
    if detailed_plant {
        let uv = vec2<f32>(f32(vertex.position.w & 255u), f32(vertex.position.w >> 8u)) / 128.0;
        tex_position = vec3(uv, 0.0);
    }
    // Une rotation de modèle transforme aussi les côtés (axe de projection des UV).
    if (vertex.texture & FLAG_MODEL_UV) != 0u {
        let turns = (vertex.texture >> TURN_SHIFT) & 3u;
        for (var i = 0u; i < turns; i++) {
            tex_position = vec3<f32>(tex_position.z, tex_position.y, -tex_position.x);
            tex_normal = vec3<f32>(tex_normal.z, tex_normal.y, -tex_normal.x);
        }
        if (vertex.texture & FLAG_DOOR_OPEN) != 0u {
            tex_position.z += 3.0 / 16.0;
        }
    }
    var normal = vertex.normal.xyz;
    if (vertex.texture & FLAG_CHEST_LID) != 0u {
        let index = vertex.position.w;
        let block = vec3<f32>(f32(index & 31u), f32(index >> 10u), f32((index >> 5u) & 31u));
        for (var slot = 0u; slot < 4u; slot++) {
            let lid = camera.chest_lids[slot];
            if lid.w != 0.0 && all(vertex.origin.xyz + block == lid.xyz) {
                let turns = (vertex.texture >> TURN_SHIFT) & 3u;
                var axis = vec3<f32>(1.0, 0.0, 0.0);
                let hinge_y = round(vertex.normal.w * 127.0) / 16.0;
                let hinge_z = round(vertex.light.w * 255.0) / 16.0;
                var offset = vec3<f32>(0.0, 0.0, hinge_z - 0.5);
                for (var turn = 0u; turn < turns; turn++) {
                    axis = vec3<f32>(-axis.z, axis.y, axis.x);
                    offset = vec3<f32>(-offset.z, offset.y, offset.x);
                }
                let pivot = block + vec3<f32>(0.5, hinge_y, 0.5) + offset;
                local = pivot + rotate_axis(local - pivot, axis, lid.w);
                normal = rotate_axis(normal, axis, lid.w);
                break;
            }
        }
    }
    if (vertex.texture & FLAG_ROTATE) != 0u {
        let index = vertex.position.w;
        let pivot = vec3<f32>(f32(index & 31u), f32(index >> 10u), f32((index >> 5u) & 31u)) + vec3<f32>(0.5);
        let axis_index = u32(round(vertex.light.w * 255.0));
        var axis = vec3<f32>(0.0);
        axis[axis_index] = 1.0;
        let angle = camera.sun_color.w * vertex.normal.w * (127.0 / 8.0);
        local = pivot + rotate_axis(local - pivot, axis, angle);
        normal = rotate_axis(normal, axis, angle);
    }
    if vertex.lean.w != 0.0 {
        local = rotate_axis(local, vertex.lean.xyz, vertex.lean.w);
        normal = rotate_axis(normal, vertex.lean.xyz, vertex.lean.w);
    }
    var world = vertex.origin.xyz + local;
    // La rotation d'une structure : l'angle, plus 100 pour un axe X ou 200 pour un axe Z
    // (`TurnAxis::shader_angle` côté jeu).
    if vertex.origin.w != 0.0 {
        let kind = round(vertex.origin.w / 100.0);
        let angle = vertex.origin.w - kind * 100.0;
        if kind == 0.0 {
            local = rotate_y(local, angle);
            normal = rotate_y(normal, angle);
        } else {
            let axis = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), kind == 1.0);
            local = rotate_axis(local, axis, angle);
            normal = rotate_axis(normal, axis, angle);
        }
        world = vertex.origin.xyz + local;
    }
    // La houle soulève l'eau libre : le maillage marque les sommets éloignés des rives et des
    // chutes (`position.w`). Elle s'éteint au loin et à l'abri du ciel.
    let water = (vertex.texture & FLAG_LAVA) == FLAG_WATER;
    if water && (vertex.position.w & 1u) == 1u {
        let reach = 1.0 - smoothstep(48.0, 96.0, distance(world.xz, camera.position_fog_start.xz));
        let shelter = 0.3 + 0.7 * smoothstep(0.34, 0.89, vertex.light.x);
        world.y += swell(world.xz, camera.wind_flow.z, camera.wind_flow.w).x * reach * shelter;
    }
    let lava = (vertex.texture & FLAG_LAVA) == FLAG_LAVA;
    if lava && (vertex.position.w & 1u) == 1u {
        world.y += lava_bulge(world.xz, camera.sun_color.w);
    }
    // Une eau qui vient de changer glisse de son ancienne hauteur à la nouvelle, le temps d'un
    // pas de la simulation (`position.w`, octet haut ; `lean.x`, l'heure de l'envoi). La lave
    // n'avance qu'un pas sur six : elle met six fois plus longtemps (`trail::LAVA_GLIDE`).
    let glide = vertex.position.w >> 8u;
    if (water || lava) && glide != 0u {
        let from_height = f32(bitcast<i32>(glide << 24u) >> 24u) / 127.0;
        let pace = select(0.1, 0.6, lava);
        let done = clamp((camera.sun_color.w - vertex.lean.x) / pace, 0.0, 1.0);
        world.y += from_height * (1.0 - done);
    }
    // Le côté d'une chute ondule. Le décalage ne dépend que du point : deux faces qui partagent
    // un sommet restent jointes.
    let drop = f32((vertex.position.w >> 1u) & 127u) / 8.0;
    if water && drop > 0.0 && abs(vertex.normal.y) < 0.5 {
        let wave = camera.sun_color.w * 5.5;
        world.x += sin(world.y * 2.1 + wave + world.z * 3.1) * 0.055;
        world.z += sin(world.y * 2.6 + wave * 0.86 + world.x * 2.7) * 0.055;
    }
    // Une chute de lave ondule aussi, en bourrelets lents qui descendent.
    if lava && drop > 0.0 && abs(vertex.normal.y) < 0.5 {
        let wave = camera.sun_color.w * 2.2;
        world.x += sin(world.y * 3.3 + wave + world.z * 2.3) * 0.05;
        world.z += sin(world.y * 2.9 + wave * 0.9 + world.x * 2.1) * 0.05;
    }
    var position = world;
    // Le vent (voir `sway.wgsl`) : une plante, un feuillage ou une algue. Un endroit coupé du
    // ciel est à l'abri.
    if foliage_wind && (vertex.texture & FLAG_SWAY) != 0u {
        let plant = (vertex.texture & FLAG_PLANT) != 0u;
        let aquatic = (vertex.texture & (FLAG_AQUATIC | FLAG_MODEL_UV)) == FLAG_AQUATIC;
        // Une plante donne sa souplesse par sommet : les deux moitiés d'une grande plante la
        // partagent à leur jonction.
        if aquatic {
            position += water_sway(world, camera.sun_color.w, vertex.light.w);
        } else if plant || detailed_plant {
            position += plant_sway(world, vertex.light.w * wind_reach(vertex.light.x));
        } else {
            position += leaf_sway(world) * wind_reach(vertex.light.x);
        }
    }
    out.clip_position = projection * vec4<f32>(position, 1.0);
    out.color = vertex.color;
    out.normal = normal;
    out.world_position = world;
    out.tex_position = tex_position;
    out.tex_normal = tex_normal;
    // Interpolée entre les sommets : c'est ce qui rend la lumière « douce ».
    out.light = vertex.light.xyz;
    out.water_depth = vertex.light.w * 4.0;
    // Pour les autres blocs, `x` porte la lueur de la lave voisine. Les pièces qui tournent et les
    // couvercles rangent autre chose dans `normal.w`.
    let moving = (vertex.texture & (FLAG_ROTATE | FLAG_CHEST_LID)) != 0u;
    out.water_edge = vec2<f32>(
        select(max(vertex.normal.w, 0.0), 0.0, moving), select(0.0, drop, water || lava));
    out.texture = vertex.texture & TEXTURE_MASK;
    out.flags = vertex.texture & ~TEXTURE_MASK;
    out.side_tint = select(vertex.position.w, 0u, water);
    out.is_far = select(0u, 1u, vertex.uv_base.w > 1.0);
    return out;
}

@vertex
fn vs_main(vertex: VertexIn) -> VertexOut {
    return project_vertex(vertex, camera.view_proj, true);
}

@vertex
fn vs_sun_shadow(vertex: VertexIn) -> VertexOut {
    // Le vent du feuillage est un détail visuel. Déplacer le masque d'ombre
    // ferait passer ses petits trous d'un texel à l'autre à chaque rafale.
    return project_vertex(vertex, camera.shadow_projection, false);
}

// Un niveau de lumière (0 à 1) vers une luminosité. Chaque niveau en moins divise
// par 1,25 environ, comme dans Minecraft : 15 donne 1, 7 donne 0,17, 0 donne 0,04.
fn brightness(level: f32) -> f32 {
    return pow(0.8, (1.0 - level) * 15.0);
}

// Coordonnées de texture tirées de la position dans le monde, selon l'orientation de la
// face : un bloc = une texture entière, et un grand quad fusionné la répète toute seule.
// Sur les côtés, v suit -y : le haut de l'image est en haut du bloc.
fn face_uv(position: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    let n = abs(normal);
    if n.y > 0.5 {
        return position.xz;
    }
    if n.x > 0.5 {
        return vec2<f32>(position.z, -position.y);
    }
    return vec2<f32>(position.x, -position.y);
}

// Dérivée de la houle en espace monde. Les détails fins disparaissent en premier.
fn wave_gradient(p: vec2<f32>, t: f32, fine: f32) -> vec2<f32> {
    let a = vec2<f32>(0.64, 1.18);
    let b = vec2<f32>(-1.36, 0.87);
    let c = vec2<f32>(4.1, -2.7);
    let d = vec2<f32>(1.5, 6.7);
    let warp = sin(dot(p, vec2<f32>(0.20, 0.29)) + t * 0.28);
    return 0.034 * a * cos(dot(p, a) - t * 0.94 + warp * 1.6)
        + 0.023 * b * cos(dot(p, b) - t * 1.23)
        + fine * (0.010 * c * cos(dot(p, c) - t * 2.56 + warp)
            + 0.006 * d * cos(dot(p, d) - t * 3.12 - warp));
}

// La force du vent qui touche l'eau en `p` : x, la rafale du lieu (0 à 1) ; y, la prise qu'elle
// a sur la surface (nulle sous un toit ou au fond d'une grotte).
fn water_wind(p: vec2<f32>, sky_visible: f32) -> vec2<f32> {
    let gust = wind_gust(p, camera.wind_flow.xy);
    return vec2<f32>(gust, camera.wind.z * (0.35 + 0.95 * gust) * sky_visible);
}

// La pente des rides que le vent lève : deux tailles de bruit qui glissent avec lui. `fine` efface
// les plus petites avec la distance.
fn wind_ripples(p: vec2<f32>, fine: f32) -> vec2<f32> {
    let travel = camera.wind_flow.xy;
    let broad = wind_noise(p - travel + vec2<f32>(5.0, 11.0), 2.0).yz;
    let small = wind_noise(p - travel * 2.0 + vec2<f32>(31.0, 3.0), 1.0).yz;
    return broad * 0.036 + small * (0.028 * fine);
}

// Un bruit étiré dans la direction `side` : la moyenne de trois points alignés.
fn stretched_noise(p: vec2<f32>, side: vec2<f32>) -> f32 {
    return (wind_noise(p - side, 2.0).x + wind_noise(p, 2.0).x + wind_noise(p + side, 2.0).x) / 3.0;
}

// Les moutons d'écume : de courts traits en travers du vent, au front des vaguelettes (là où le
// bruit chute en allant sous le vent), effilochés par un bruit fin. Ils filent avec l'air.
fn whitecaps(p: vec2<f32>) -> f32 {
    let dir = camera.wind.xy;
    let side = vec2<f32>(-dir.y, dir.x) * 1.1;
    let q = p - camera.wind_flow.xy * 2.0;
    let here = stretched_noise(q, side);
    let front = here - stretched_noise(q + dir * 0.7, side);
    let frayed = front + (wind_noise(q, 0.5).x - 0.5) * 0.12;
    return smoothstep(0.10, 0.20, frayed) * smoothstep(0.38, 0.55, here);
}

// Les reflets de lumière qui dansent au fond de l'eau : des lignes fines là où des ondulations
// se renforcent.
fn caustics(p: vec2<f32>, t: f32) -> f32 {
    let a = sin(p.x * 1.7 + t * 0.8 + sin(p.y * 1.3 + t * 0.6));
    let b = sin(p.y * 2.1 - t * 0.7 + sin(p.x * 1.9 - t * 0.5));
    let c = sin((p.x + p.y) * 1.1 + t * 0.4);
    return pow(1.0 - abs((a + b + c) / 3.0), 6.0);
}

// La nappe d'une chute d'eau. `along` : la position en travers ; `course` : la position le long
// du courant, qui grandit vers l'aval.
// x : l'épaisseur de la nappe, y : les paquets d'eau blanche (0 à 1 chacun).
fn fall_sheet(along: f32, course: f32, t: f32) -> vec2<f32> {
    let flight = course - t * 4.2;
    let warp = wind_noise(vec2<f32>(along, flight * 0.5), 0.5).x - 0.5;
    let u = along + warp * 0.3;
    let broad = wind_noise(vec2<f32>(u, flight * 0.16), 0.25).x;
    let threads = wind_noise(vec2<f32>(u + 7.3, flight * 0.09 - t * 0.2), 0.125).x;
    let clumps = wind_noise(vec2<f32>(u + 3.1, flight * 0.45 - t * 0.35), 0.25).x;
    return vec2<f32>(broad * 0.55 + threads * 0.45, clumps * 0.7 + threads * 0.3);
}

// L'écume du rivage à `distance` blocs de la berge. `shallow` : la pente du fond, qui renforce
// le ressac sur une plage.
fn shore_foam(p: vec2<f32>, distance: f32, shallow: f32, t: f32) -> f32 {
    // La distance connue aux coins des blocs est anguleuse : le bruit lui rend un trait vivant.
    let wander = wind_noise(p + vec2<f32>(t * 0.11, -t * 0.08), 0.5).x - 0.5;
    let broken = wind_noise(p - vec2<f32>(t * 0.17, t * 0.12), 0.25).x;
    let fine = wind_noise(p + vec2<f32>(-t * 0.23, t * 0.19), 0.125).x;
    let d = distance + wander * 0.7;
    let lace = broken * 0.55 + fine * 0.45;
    // Le liseré : il avance et se retire doucement.
    let breath = 0.5 + 0.5 * sin(t * 1.6 + wander * 6.0 + (p.x + p.y) * 0.35);
    let reach = 0.4 + 0.4 * breath;
    let edge = (1.0 - smoothstep(reach * 0.45, reach, d)) * smoothstep(0.18, 0.46, lace);
    // Les vaguelettes : des crêtes qui viennent du large et se brisent en arrivant.
    let phase = fract(d * 0.85 + t * 0.55 + wander * 0.35);
    let crest = smoothstep(0.6, 0.88, phase) * (1.0 - smoothstep(0.88, 1.0, phase));
    let surf = crest * (1.0 - smoothstep(1.2, 2.7, d)) * smoothstep(0.3, 0.62, lace);
    let strength = 0.85 + 0.15 * smoothstep(0.02, 0.22, shallow);
    return clamp(max(edge, surf * 0.85) * strength, 0.0, 1.0);
}

fn cloud_hash_bits(key: u32) -> f32 {
    var bits = key;
    bits = (bits ^ (bits >> 16u)) * 0x7feb352du;
    bits = (bits ^ (bits >> 15u)) * 0x846ca68bu;
    return f32((bits ^ (bits >> 16u)) >> 8u) * (1.0 / 16777216.0);
}

fn cloud_hash(cell: vec2<i32>, salt: u32) -> f32 {
    let p = bitcast<vec2<u32>>(cell);
    return cloud_hash_bits((p.x * 0x8da6b343u) ^ (p.y * 0xd8163841u) ^ (salt * 0xcb1ab31fu));
}

fn cloud_noise(p: vec2<f32>, salt: u32) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(cloud_hash(cell, salt), cloud_hash(cell + vec2(1, 0), salt), u.x),
        mix(cloud_hash(cell + vec2(0, 1), salt), cloud_hash(cell + vec2(1, 1), salt), u.x),
        u.y,
    );
}

fn reflected_sky(ray: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let day = smoothstep(-0.11, 0.26, sun.y);
    let twilight = smoothstep(-0.28, -0.07, sun.y) * (1.0 - smoothstep(0.02, 0.29, sun.y));
    let overcast = clamp(camera.water.z, 0.0, 1.0);
    let zenith = mix(vec3<f32>(0.0015, 0.003, 0.012), vec3<f32>(0.037, 0.19, 0.46), day);
    let gray = dot(zenith, vec3<f32>(0.2126, 0.7152, 0.0722));
    let top = mix(zenith, gray * vec3<f32>(0.64, 0.77, 0.95), overcast * 0.87);
    let haze = camera.fog_color_end.rgb;
    let height = max(ray.y, 0.0);
    let warmth = vec3<f32>(0.47, 0.14, 0.034) * pow(max(dot(ray, sun), 0.0), 4.0);
    let color = mix(haze, top, 1.0 - exp(-height * 2.85))
        + warmth * twilight * (1.0 - overcast) * smoothstep(0.0, 0.17, height) * exp(-height * 4.2);
    return mix(haze, color, camera.water.w);
}

// L'écume qu'une eau charrie, de 0 à 1 : des paquets emportés vers `flow`, à `speed` blocs par
// seconde. Deux jeux décalés d'une demi-période se relaient, pour que le retour au départ de l'un
// se cache derrière l'autre.
fn current_foam(p: vec2<f32>, flow: vec2<f32>, speed: f32, t: f32) -> f32 {
    var total = 0.0;
    for (var half = 0; half < 2; half++) {
        let phase = fract(t * 0.6 + f32(half) * 0.5);
        let weight = 1.0 - abs(phase * 2.0 - 1.0);
        let q = p - flow * (phase * speed / 0.6) + vec2<f32>(f32(half) * 7.3);
        // Deux relevés à la suite dans le sens du courant : les paquets s'étirent en filets.
        let clump = (wind_noise(q, 0.5).x + wind_noise(q + flow * 0.34, 0.5).x) * 0.5;
        let grain = wind_noise(q * 1.1 + vec2<f32>(3.1), 0.25).x;
        total += smoothstep(0.54, 0.70, clump * 0.62 + grain * 0.38) * weight;
    }
    return total;
}

// La surface de l'eau : sa couleur et son opacité, comme un voile posé sur ce qu'il y a derrière.
// Quand `replace` vaut 1, ce qu'il y a derrière est `behind` (le fond réfracté, voir `water.wgsl`)
// au lieu de l'image telle quelle.
struct WaterShade {
    color: vec4<f32>,
    behind: vec3<f32>,
    replace: f32,
};

fn water_surface(in: VertexOut, albedo: vec4<f32>, light: vec3<f32>, sun: vec3<f32>, visibility: f32, shore_slope: f32) -> WaterShade {
    let time = camera.sun_color.w;
    let to_eye = camera.position_fog_start.xyz - in.world_position;
    let distance = max(length(to_eye), 0.001);
    let view = to_eye / distance;
    let top = abs(in.tex_normal.y) > 0.5;
    var normal = normalize(in.normal);
    let slope = length(normal.xz);
    let flow = normal.xz / max(slope, 0.001);
    let fall = select(1.0, smoothstep(0.48, 0.80, slope), top);
    let calm = smoothstep(28.0, 105.0, distance);
    let sky_visible = smoothstep(0.34, 0.89, in.light.x);
    let air = water_wind(in.world_position.xz, sky_visible);
    var wake = vec2<f32>(0.0);
    var splashed = 0.0;
    if top {
        let disturbed = ripples_at(in.world_position);
        wake = disturbed.xy;
        splashed = disturbed.z;
    }
    if top && calm < 1.0 {
        let fine = 1.0 - smoothstep(7.0, 33.0, distance / max(abs(view.y) * 1.6, 0.33));
        let drift = flow * smoothstep(0.012, 0.24, slope) * time * 0.48;
        let p = in.world_position.xz - drift;
        // Presque lisse par temps calme à l'abri, agitée sous les rafales.
        let chop = 0.45 + 0.85 * air.y;
        let gradient = wave_gradient(p, time, fine) * chop
            + wind_ripples(p, fine) * smoothstep(0.02, 0.9, air.y)
            + swell(in.world_position.xz, camera.wind_flow.z, camera.wind_flow.w).yz;
        let slope_sum = gradient + wake;
        normal = normalize(normal - vec3<f32>(slope_sum.x, 0.0, slope_sum.y) * (1.0 - calm) * (1.0 - fall));
    }
    normal = select(-normal, normal, dot(normal, view) >= 0.0);
    var smooth_normal = normalize(in.normal);
    smooth_normal = select(-smooth_normal, smooth_normal, dot(smooth_normal, view) >= 0.0);
    let angle = clamp(dot(view, normal), 0.0, 1.0);
    let reflecting = 1.0 - angle;
    let edge = reflecting * reflecting;
    var fresnel = (0.0204 + 0.9796 * edge * edge * reflecting) * mix(0.13, 1.0, f32(top));
    let reflection = reflect(-view, normal);
    let immersed = camera.water.x;
    let inside = albedo.rgb * light * vec3<f32>(0.44, 0.91, 1.1);
    // Projection sur une couche nuageuse au-dessus du monde. Les rides
    // déplacent le reflet et les nuages se fondent dans la brume à l’horizon.
    let cloud_plane = max(234.0 - in.world_position.y, 0.0);
    // Les nuages reflétés dérivent comme ceux du ciel.
    let cloud_pos = in.world_position.xz + reflection.xz * cloud_plane / max(reflection.y, 0.06)
        - bitcast<vec2<f32>>(camera.cloud_weather.yz);
    let seed = camera.cloud_weather.x;
    let weather = cloud_noise(cloud_pos * 0.0048, seed) * 0.72
        + cloud_noise(cloud_pos * 0.011 + 41.3, seed + 5u) * 0.28;
    let cloud = smoothstep(0.44, 0.72, weather + camera.water.z * 0.20)
        * smoothstep(0.05, 0.23, reflection.y) * smoothstep(0.0, 20.0, cloud_plane);
    let environment = mix(reflected_sky(reflection, sun), camera.fog_color_end.rgb,
        cloud * (0.32 + 0.30 * camera.water.z) * camera.water.w);
    let sky = mix(inside * 0.55, environment, sky_visible);
    // Une rafale hérisse la surface : de loin, elle y dessine une plaque plus sombre qui avance.
    let ruffled = smoothstep(0.4, 1.1, air.y) * f32(top) * (1.0 - immersed);
    var reflected = mix(sky, inside, immersed) * mix(vec3<f32>(1.0), vec3<f32>(0.70, 0.78, 0.86), ruffled);
    // Vue du dessus, hors d'une chute : le décor derrière la surface et devant elle est connu.
    let on_screen = water_scene.enabled > 0.5 && top && immersed < 0.01 && fall <= 0.0;
    let pixel_uv = in.clip_position.xy / water_scene.size;
    var below = -1.0;
    var behind = vec3<f32>(0.0);
    if on_screen {
        below = depth_below(in.world_position, pixel_uv);
        let uv = refracted_uv(in.world_position, pixel_uv, smooth_normal, normal, below);
        behind = textureSampleLevel(scene_color, scene_sampler, uv, 0.0).rgb;
        // Les rides sont adoucies pour le reflet : il se déforme sans partir en miettes.
        let mirrored = reflect(-view, normalize(mix(smooth_normal, normal, 0.55)));
        let mirror = screen_reflection(in.world_position, mirrored);
        reflected = mix(reflected, mirror.rgb, mirror.a);
        // Un paysage reflété doit se lire : un peu plus de miroir que la physique seule.
        fresnel += mirror.a * 0.16 * (1.0 - fresnel);
    }
    // Sous l'eau, la surface devient un miroir au-delà de l'angle critique.
    fresnel = mix(fresnel, max(fresnel, 1.0 - smoothstep(0.62, 0.70, angle)), immersed * f32(top));

    // La profondeur vraie quand on la connaît ; sinon celle du maillage (4 blocs au plus).
    let depth = select(in.water_depth, min(below, 16.0), below > 0.0);
    // L'angle du rayon dans l'eau suit Snell : la traversée ne devient pas infinie au ras de l'eau.
    let path = depth * inverseSqrt(1.0 - 0.56 * (1.0 - angle * angle));
    // Le rouge est absorbé plus vite que le bleu. Les petits fonds laissent
    // apparaître le lit de la rivière, même à travers une ride.
    let extinction = vec3<f32>(0.51, 0.22, 0.14) * (0.8 + albedo.a);
    let transmission = exp(-path * extinction);
    let absorb = 1.0 - 0.985 * dot(transmission, vec3<f32>(0.21, 0.72, 0.07));
    let depth_tint = mix(vec3<f32>(0.98, 1.20, 1.07), vec3<f32>(0.45, 0.78, 0.92), smoothstep(0.2, 4.0, depth));
    let body = albedo.rgb * depth_tint * light;

    let sun_day = smoothstep(-0.025, 0.12, sun.y);
    let moon_night = smoothstep(0.13, 0.35, -sun.y) * camera.water.w;
    let warm = exp(-20.0 * sun.y * sun.y);
    let sun_tint = mix(vec3<f32>(1.0, 0.95, 0.81), vec3<f32>(1.0, 0.52, 0.23), warm);
    // Un cœur brillant entouré d'un reflet plus diffus sur les vaguelettes.
    let sun_offset = 1.0 - clamp(dot(reflection, sun), 0.0, 1.0);
    let solar = 0.78 * exp2(-mix(850.0, 250.0, calm) * sun_offset)
        + 0.22 * exp2(-85.0 * sun_offset);
    let lunar = exp2(-430.0 * (1.0 - clamp(dot(reflection, -sun), 0.0, 1.0)));
    let open_sky = (1.0 - camera.water.z) * (1.0 - camera.water.z) * sky_visible;
    let moon_pack = camera.shadow_strength.y;
    let moon_color = mix(vec3<f32>(0.30, 0.48, 0.77), vec3<f32>(0.40, 0.61, 0.92), moon_pack);
    let moon_glint = moon_color * lunar * moon_night
        * mix(0.27, 0.65 * visibility, moon_pack);
    let glint = (sun_tint * solar * sun_day * visibility * 0.82 + moon_glint)
        * open_sky * (1.0 - immersed) * (1.0 - fall);
    let alpha = absorb * (1.0 - fresnel) + fresnel;
    let opaque_glint = max(glint.r, max(glint.g, glint.b));
    let surface_alpha = min(alpha + opaque_glint * (1.0 - alpha), 1.0);
    let surface_color = (body * absorb * (1.0 - fresnel) + reflected * fresnel + glint)
        / max(surface_alpha, 0.001);

    if fall > 0.0 {
        let across = vec2<f32>(-flow.y, flow.x);
        // Un côté se lit en travers de sa face ; une surface raide, en travers de son courant.
        let along = select(dot(in.world_position.xz, vec2<f32>(-in.tex_normal.z, in.tex_normal.x)),
            dot(in.world_position.xz, across), top);
        // L'eau accélère en tombant : sur un côté, le motif suit la durée de la chute (en racine
        // de la hauteur), il s'étire et file de plus en plus vite vers le bas.
        let drop = select(in.water_edge.y, 1.2, top);
        let course = select(sqrt(in.water_edge.y + 0.35) * 3.4,
            dot(in.world_position.xz, flow) * 2.2, top);
        let sheet = fall_sheet(along, course, time);
        let detail = 1.0 - calm;
        let thick = smoothstep(0.3, 0.68, sheet.x);
        // Lisse et claire à la lèvre, la nappe se brise et blanchit en descendant.
        let broken = smoothstep(0.0, 3.5, drop);
        let foot = select(in.water_edge.x, 0.0, top);
        let white = clamp(smoothstep(0.56 - 0.16 * broken, 0.78, sheet.y) * (0.45 + 0.6 * broken)
            + smoothstep(0.5, 0.76, sheet.x) * 0.45
            + foot * foot * (0.35 + 1.1 * smoothstep(0.25, 0.7, sheet.y)), 0.0, 1.0) * detail;
        let clear = mix(0.42, 0.1 + 0.55 * thick, broken * detail + 0.35 * (1.0 - broken));
        let water = mix(albedo.rgb * light, vec3<f32>(0.55, 0.74, 0.80) * light, thick * 0.6);
        let spray = mix(water, vec3<f32>(0.84, 0.92, 0.94) * light, white);
        let falling = mix(vec4<f32>(surface_color, surface_alpha),
            vec4<f32>(spray, mix(clear, 0.94, white)), fall);
        return WaterShade(falling, behind, 0.0);
    }
    // Sous la tempête, des moutons d'écume naissent au sommet des rafales, au large.
    let storm = smoothstep(0.6, 0.95, camera.wind.z) * sky_visible;
    var crests = 0.0;
    if top && storm > 0.0 && calm < 1.0 {
        crests = whitecaps(in.world_position.xz) * smoothstep(0.35, 0.85, air.x) * storm
            * smoothstep(0.5, 1.6, in.water_depth) * (1.0 - calm) * (1.0 - immersed);
    }
    // Le rivage : une dentelle d'écume contre la berge, et des vaguelettes qui s'en approchent.
    // Seulement sur une eau au repos : une eau qui coule a son écume de courant.
    var foam = 0.0;
    let still = 1.0 - smoothstep(0.004, 0.03, slope);
    if top && in.water_edge.x > 0.0 && still > 0.0 && calm < 1.0 {
        foam = shore_foam(in.world_position.xz, (1.0 - in.water_edge.x) * 3.0, shore_slope, time)
            * still * (1.0 - calm) * (1.0 - immersed);
    }
    // Un liseré d'écume là où un bloc, une berge ou une coque perce la surface.
    var contact = 0.0;
    if below > 0.0 && calm < 1.0 {
        let churn = wind_noise(in.world_position.xz * 1.7 + vec2<f32>(time * 0.35, -time * 0.22), 0.5).x;
        let reach = 0.08 + 0.16 * churn;
        contact = (1.0 - smoothstep(reach * 0.4, reach, below)) * (1.0 - calm) * 0.6;
    }
    // Les ondes les plus raides blanchissent : l'étrave d'un nageur, le cœur d'un plongeon.
    let froth = smoothstep(0.3, 0.75, length(wake)) * 0.28 * (1.0 - immersed);
    // Une surface en pente coule : elle charrie des filets d'écume, plus vite quand elle penche.
    var carried = 0.0;
    let running = smoothstep(0.04, 0.2, slope);
    if top && running > 0.0 && calm < 1.0 {
        let speed = 0.6 + 2.2 * smoothstep(0.02, 0.4, slope);
        carried = current_foam(in.world_position.xz, flow, speed, time) * running
            * (1.0 - calm) * (1.0 - immersed) * 0.68;
    }
    // L'écume des plongeons et du pied des chutes : une mousse trouée qui se défait.
    var churned = 0.0;
    if splashed > 0.0 {
        let p = in.world_position.xz;
        let lace = wind_noise(p + vec2<f32>(time * 0.13, time * 0.07), 0.25).x * 0.6
            + wind_noise(p - vec2<f32>(time * 0.21, -time * 0.16), 0.125).x * 0.4;
        // Des trous même au cœur, qui s'élargissent à mesure que l'écume vieillit.
        let hole = lace * 1.5 - 0.12;
        churned = smoothstep(hole, hole + 0.18, splashed) * (0.3 + 0.5 * splashed)
            * (1.0 - immersed);
    }
    let white = max(max(max(max(max(foam, crests * 0.75), contact), froth), carried), churned);
    let foamed = vec4<f32>(mix(surface_color, vec3<f32>(0.70, 0.83, 0.81) * light, white),
        mix(surface_alpha, 0.92, white));
    return WaterShade(foamed, behind, f32(on_screen));
}

// Entrées de l'effet de terrain V1. Couleurs RGB linéaires, distances en blocs.
struct TerrainEffect {
    lit: vec3<f32>,
    alpha: f32,
    position: vec3<f32>,
    normal: vec3<f32>,
    fog_color: vec3<f32>,
    fog: f32,
    distance: f32,
    daylight: f32,
    sun: vec3<f32>,
    time: f32,
    water: bool,
    underwater: f32,
    eye: vec3<f32>,
    water_depth: f32,
};

// VOXEL_PACK_BEGIN
fn voxel_terrain(input: TerrainEffect) -> vec4<f32> {
    return vec4(mix(input.lit, input.fog_color, input.fog), input.alpha);
}
// VOXEL_PACK_END

fn block_uv(in: VertexOut) -> vec2<f32> {
    if (in.flags & FLAG_PLANT_UV) != 0u {
        // Les bords correspondent aux centres des texels extrêmes dans chaque pack.
        let side = vec2<f32>(textureDimensions(block_textures));
        return (in.tex_position.xy * (side - 1.0) + 0.5) / side;
    }
    var uv = face_uv(in.tex_position, in.tex_normal);
    // Un rail : le même dessin tourné d'un, deux ou trois quarts de tour (sens horaire, vu d'en haut).
    let turns = (in.flags >> TURN_SHIFT) & 3u;
    if turns != 0u && (in.flags & FLAG_MODEL_UV) == 0u {
        let cell = floor(uv);
        var t = uv - cell;
        for (var i = 0u; i < turns; i++) {
            t = vec2<f32>(t.y, 1.0 - t.x);
        }
        uv = cell + t;
    }
    return uv;
}

@fragment
fn fs_sun_shadow(in: VertexOut) {
    let uv = block_uv(in);
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    if (in.flags & FLAG_TORCH_FLAME) != 0u { discard; }
    if (in.flags & FLAG_CUTOUT) != 0u && (in.flags & FLAG_FILLED) == 0u {
        // Un texel d'ombre couvre plusieurs pixels du feuillage. Intégrer une
        // empreinte un peu plus large filtre les petites ouvertures instables.
        let footprint = select(1.0, 1.7, (in.flags & FLAG_SWAY) != 0u);
        let mask = textureSampleGrad(block_textures, block_sampler, uv, in.texture, dx * footprint, dy * footprint);
        if mask.a < 0.5 {
            discard;
        }
    }
}

// Noyau cubique centré sur le pixel. Les texels qui entrent ou sortent
// du noyau ont un poids nul à la limite de son support.
fn shadow_weight(distance: f32) -> f32 {
    let d = abs(distance);
    if d < 1.0 {
        return 4.0 - 6.0 * d * d + 3.0 * d * d * d;
    }
    let tail = max(2.0 - d, 0.0);
    return tail * tail * tail;
}

fn filtered_shadow(uv: vec2<f32>, reference: f32, slope: vec2<f32>, elevation: f32, layer: i32) -> f32 {
    let size = vec2<i32>(textureDimensions(sun_depth));
    let pixel = uv * vec2<f32>(size) - 0.5;
    let depth_step = slope / vec2<f32>(size);
    // Au soleil bas, un texel projeté couvre une bande plus longue au sol.
    // Une bordure un peu plus douce évite que ces bandes apparaissent par à-coups.
    let scale = 1.0 + 0.25 * (1.0 - smoothstep(0.13, 0.42, elevation));
    let wide = scale > 1.0;
    let width = select(4, 5, wide);
    let start = vec2<i32>(floor(pixel + select(0.0, 0.5, wide))) - select(1, 2, wide);
    let offset = vec2<f32>(start) - pixel;

    var wx: array<f32, 5>;
    var wy: array<f32, 5>;
    for (var i = 0; i < width; i++) {
        wx[i] = shadow_weight((offset.x + f32(i)) / scale);
        wy[i] = shadow_weight((offset.y + f32(i)) / scale);
    }
    // Une mince bande autour du plan fait varier la comparaison en continu
    // quand la profondeur d'une face et celle d'un texel sont presque égales.
    let depth_feather = 0.006 / camera.shadow_strength.z;
    var visible = 0.0;
    var norm = 0.0;
    for (var y = 0; y < width; y++) {
        for (var x = 0; x < width; x++) {
            let at = clamp(start + vec2(x, y), vec2(0), size - 1);
            let depth = textureLoad(sun_depth, at, layer, 0);
            let receiver = reference + dot(vec2<f32>(at) - pixel, depth_step);
            let weight = wx[x] * wy[y];
            visible += weight * smoothstep(-depth_feather, depth_feather, depth - receiver);
            norm += weight;
        }
    }
    return visible / norm;
}

// Ce que la carte d'ombres `layer` dit d'un point : la lumière directe que sa face reçoit
// (selon son angle), la visibilité du soleil (1 : éclairé) et la part de la carte qui le couvre
// (0 hors de la carte, 1 au milieu : les bords s'estompent).
struct ShadowSample {
    direct: f32,
    visible: f32,
    coverage: f32,
};

fn shadow_sample(world: vec3<f32>, normal: vec3<f32>, projection: mat4x4<f32>, layer: i32, fine: bool) -> ShadowSample {
    let axes = transpose(projection);
    let toward_light = -normalize(axes[2].xyz);
    let facing = dot(normal, toward_light);
    // Une face rasante reçoit peu de lumière directe. Sa profondeur projetée
    // devient mal conditionnée lorsqu'elle est parallèle aux rayons.
    let direct = smoothstep(0.05, 0.20, facing);
    if direct <= 0.0 {
        return ShadowSample(0.0, 1.0, 0.0);
    }
    let p = (projection * vec4(world, 1.0)).xyz;
    let edge = max(abs(p.x), abs(p.y));
    if edge >= 0.995 || p.z <= 0.0 || p.z >= 1.0 {
        return ShadowSample(direct, 1.0, 0.0);
    }
    let uv = vec2(0.5 + 0.5 * p.x, 0.5 - 0.5 * p.y);
    let coverage = 1.0 - smoothstep(0.76, 0.995, edge);
    let slope = vec2(dot(normal, axes[0].xyz) / dot(axes[0].xyz, axes[0].xyz),
                    -dot(normal, axes[1].xyz) / dot(axes[1].xyz, axes[1].xyz))
        * (2.0 * length(axes[2].xyz) / facing);
    if !fine {
        // Cascade lointaine : un seul échantillon comparé (filtré par le matériel) suffit, ses
        // texels sont déjà larges. Le biais suit la pente sur un texel, plus une marge.
        let size = f32(textureDimensions(sun_depth).x);
        let bias = 0.0004 + 0.5 * (abs(slope.x) + abs(slope.y)) / size;
        let visible = textureSampleCompareLevel(sun_depth, sun_compare, uv, layer, p.z - bias);
        return ShadowSample(direct, visible, coverage);
    }
    // Petit biais numérique en profondeur. Le point reste sur la géométrie :
    // le décaler le long de la normale détacherait l'ombre au pied des blocs.
    let bias = 0.012 / camera.shadow_strength.z;
    let shadow = filtered_shadow(uv, p.z - bias, slope, toward_light.y, layer);
    return ShadowSample(direct, shadow, coverage);
}

// Visibilité pour une direction : la cascade proche (fine) là où elle couvre, la lointaine
// (grossière, une seule direction) au-delà, avec un fondu sur le bord de la proche.
fn shadow_visibility(world: vec3<f32>, normal: vec3<f32>, near_projection: mat4x4<f32>, near_layer: i32) -> f32 {
    let near = shadow_sample(world, normal, near_projection, near_layer, true);
    if near.direct <= 0.0 {
        return 0.0;
    }
    var visible = mix(1.0, near.visible, near.coverage);
    if near.coverage < 1.0 && camera.shadow_far.x > 0.5 {
        let far = shadow_sample(world, normal, camera.shadow_far_projection, i32(camera.shadow_far.y), false);
        let far_visible = mix(1.0, far.visible, far.coverage);
        visible = mix(far_visible, near.visible, near.coverage);
    }
    return near.direct * visible;
}

fn solar_visibility(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let strength = camera.shadow_strength.x;
    if strength <= 0.0 {
        return 1.0;
    }
    let a = shadow_visibility(world, normal, camera.shadow_projection, 0);
    let b = shadow_visibility(world, normal, camera.shadow_projection_next, 1);
    return mix(1.0, mix(a, b, camera.shadow_strength.w), strength);
}

fn crack_zigzag(value: vec3<f32>) -> vec3<f32> {
    return 1.0 - 4.0 * abs(fract(value) - 0.5);
}

// Des plans dentelés traversent la matière. Leur intersection avec les faces
// dessine la même fente de part et d'autre d'une arête.
fn mining_fissure(local: vec3<f32>, progress: f32, footprint: f32) -> vec2<f32> {
    let p = local - camera.mining_impact.xyz;
    let phase = fract(dot(camera.mining_block.xyz, vec3(0.173, 0.389, 0.217)));
    let offset = phase + vec3(0.18, 0.57, 0.81);
    let wave = vec3(dot(p, vec3(5.7, 2.8, 4.1)), dot(p, vec3(-3.1, 6.7, 2.1)),
                    dot(p, vec3(2.7, -3.4, 6.2)));
    let q = p + 0.018 * (crack_zigzag(wave + offset) - crack_zigzag(offset));
    let spine = vec3(dot(q, vec3(0.78, 0.41, -0.48)), dot(q, vec3(-0.43, 0.76, 0.49)),
                     dot(q, vec3(0.39, -0.48, 0.78)));
    var distance = min(abs(spine.x), min(abs(spine.y), abs(spine.z)));

    // Les ramifications se séparent des fissures principales quand leur front les atteint.
    if progress > 0.26 {
        let along = vec3(dot(q, vec3(0.41, 0.65, 0.59)), dot(q, vec3(-0.6, 0.25, 0.76)),
                         dot(q, vec3(0.80, 0.59, -0.13)));
        let fork = abs(along) - vec3(0.19, 0.28, 0.35);
        let split = abs(spine + sign(along) * fork * vec3(0.68, -0.79, 0.63));
        let branches = select(vec3(2.0), split + 0.004, fork > vec3(0.0));
        let branch = min(branches.x, min(branches.y, branches.z));
        distance = min(distance, branch + 0.034 * (1.0 - smoothstep(0.26, 0.54, progress)));
    }

    let reach = 0.06 + 1.69 * progress;
    let front = 1.0 - smoothstep(reach - 0.08, reach, length(p));
    let opacity = front * smoothstep(0.01, 0.12, progress);
    let width = mix(0.005, 0.012, progress);
    let aa = clamp(footprint * 0.63, 0.002, 0.022);
    let core = 1.0 - smoothstep(max(0.0, width - aa), width + aa, distance);
    let edge = 1.0 - smoothstep(width + 0.002, width + 0.008 + aa, distance);
    return vec2(core, max(0.0, edge - core)) * opacity;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Fondu entre le monde détaillé et le terrain lointain. `far_cutout` : xy = la colonne de chunks
    // du centre, z = le rayon² (en chunks) du disque entièrement dessiné, w = la largeur du fondu
    // (en chunks, 0 = coupure nette). Le détaillé occupe le disque ; sur la dernière bande de
    // largeur w, chaque pixel est tiré au sort : le détaillé en perd de plus en plus vers le bord,
    // le lointain en gagne autant. Le même bruit sert aux deux, donc ils se complètent sans trou
    // ni superposition. Un tramage (pixels alternés) évite tout mélange de couleurs à payer.
    if camera.far_cutout.z > 0.0 {
        let radius = sqrt(camera.far_cutout.z) + 0.5;
        let offset = in.world_position.xz / 32.0 - (camera.far_cutout.xy + vec2<f32>(0.5));
        let band = max(camera.far_cutout.w, 0.001);
        // 0 à l'intérieur du fondu, 1 au bord du disque détaillé, plus loin : 1 aussi.
        let t = smoothstep(radius - band, radius, length(offset));
        // Bruit « interleaved gradient » (Jimenez) : stable par pixel d'écran, sans texture.
        let noise = fract(52.9829189 * fract(dot(in.clip_position.xy, vec2<f32>(0.06711056, 0.00583715))));
        if in.is_far != 0u {
            // Lointain : absent dans le disque (t = 0), de plus en plus présent vers le bord. Sans
            // fondu (w = 0), coupure nette au bord du disque.
            let hidden = select(length(offset) < radius, noise >= t, camera.far_cutout.w > 0.0);
            if hidden {
                discard;
            }
        } else if camera.far_cutout.w > 0.0 && noise < t {
            // Détaillé : retiré là où le lointain prend la place.
            discard;
        }
    }
    let time = camera.sun_color.w;
    let is_lava = (in.flags & FLAG_LAVA) == FLAG_LAVA;
    let is_water = (in.flags & FLAG_LAVA) == FLAG_WATER;
    let uv = block_uv(in) * select(1.0, 0.18, is_water);
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    var texel: vec4<f32>;
    if is_water && abs(in.tex_normal.y) > 0.5 {
        // Le dernier mip contient la couleur moyenne du pack, sans motif sur la surface.
        let mip = i32(textureNumLevels(block_textures) - 1u);
        texel = textureLoad(block_textures, vec2<i32>(0), in.texture, mip);
    } else {
        texel = textureSampleGrad(block_textures, block_sampler, uv, in.texture, dx, dy);
    }
    // Une feuille au cœur du feuillage : ses trous deviennent un vert sombre (la couleur
    // de la feuille, assombrie), comme le fond d'un buisson dense.
    // Le dernier mip est la couleur moyenne des pixels opaques (pondérée par l'alpha) : un
    // gris fixe ressortait clair, comme de la neige, sur les feuilles sans teinte (sapin).
    if (in.flags & FLAG_FILLED) != 0u && texel.a < 0.5 {
        let mip = i32(textureNumLevels(block_textures) - 1u);
        let mean = textureLoad(block_textures, vec2<i32>(0), in.texture, mip);
        texel = vec4<f32>(mean.rgb * 0.45, 1.0);
    }
    // Feuilles et plantes : les pixels transparents de la texture sont jetés. Le reste
    // est opaque, dessiné dans la passe opaque (pas de tri, pas de mélange).
    if (in.flags & FLAG_CUTOUT) != 0u && texel.a < 0.5 {
        discard;
    }
    var albedo = in.color * texel;
    if (in.flags & FLAG_SWAY) != 0u && (in.flags & FLAG_CUTOUT) != 0u {
        // Feuillage et herbes : chaque bloc a sa propre nuance (clarté et un peu de teinte), tirée de
        // sa case dans le repère de repos (donc stable quand le vent la déplace). Sans cela, mille
        // feuilles côte à côte ont la même couleur, et une forêt paraît pressée dans un moule.
        let cell = floor(in.tex_position - in.tex_normal * 0.02);
        let h1 = fract(sin(dot(cell, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
        let h2 = fract(sin(dot(cell, vec3<f32>(269.5, 183.3, 246.1))) * 43758.5453);
        albedo = vec4<f32>(
            albedo.rgb * vec3<f32>(0.91 + 0.18 * h1, 0.93 + 0.14 * h1, 0.90 + 0.12 * h2),
            albedo.a);
    }
    if (in.flags & FLAG_GROUND) != 0u {
        // Variation douce sur plusieurs blocs, sans changement d'UV aux limites des
        // blocs ou des quads greedy. Le motif 16×16 n'impose plus une grille au terrain.
        let p = in.tex_position.xz * 0.13;
        let cell = floor(p);
        let f = fract(p);
        let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
        let a = fract(sin(dot(cell, vec2<f32>(127.1, 311.7))) * 43758.5453);
        let b = fract(sin(dot(cell + vec2<f32>(1.0, 0.0), vec2<f32>(127.1, 311.7))) * 43758.5453);
        let c = fract(sin(dot(cell + vec2<f32>(0.0, 1.0), vec2<f32>(127.1, 311.7))) * 43758.5453);
        let d = fract(sin(dot(cell + vec2<f32>(1.0), vec2<f32>(127.1, 311.7))) * 43758.5453);
        let variation = 0.96 + 0.08 * mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
        var cover = 1.0;
        if in.side_tint != 0u {
            cover = textureSampleGrad(block_textures, block_sampler, uv, in.side_tint, dx, dy).a;
        }
        albedo = vec4<f32>(texel.rgb * mix(vec3<f32>(1.0), in.color.rgb * variation, cover), albedo.a);
    }
    if (in.flags & FLAG_CUTOUT) != 0u {
        albedo.a = in.color.a;
    }
    let daylight = camera.sun.w;
    let sun_direction = normalize(camera.sun.xyz);
    let normal = normalize(in.normal);

    // Le ciel : sa lumière stockée, multipliée par l'intensité du jour. Le soleil
    // éclaire plus les faces tournées vers lui (éclairage diffus) ; sous l'horizon,
    // il n'éclaire plus directement.
    let facing = max(dot(normal, sun_direction), 0.0) * step(0.0, sun_direction.y);
    let visibility = solar_visibility(in.world_position, normal);
    let lunar = camera.shadow_strength.y;
    let diffuse = 0.6 + 0.4 * facing;
    let solar_light = diffuse - (1.0 - visibility) * (diffuse - 0.29);
    let moon_facing = max(dot(normal, -sun_direction), 0.0);
    let lunar_light = 0.44 + (0.27 + 0.80 * moon_facing) * visibility;
    let sky = brightness(in.light.x) * daylight * mix(solar_light, lunar_light, lunar)
        * camera.sun_color.rgb;
    // Les torches : une lumière chaude, la même jour et nuit.
    let torch = brightness(in.light.y) * vec3<f32>(1.0, 0.82, 0.6);
    // Un peu de lumière partout, pour ne jamais voir du noir complet.
    let ambient = 0.03;
    // On garde la plus forte des deux, comme Minecraft (on ne les additionne pas).
    var light = max(sky, torch) + ambient;
    // Occlusion ambiante : un coin enfermé descend à 45 % de la lumière.
    light *= 0.45 + 0.55 * in.light.z;
    var lit = albedo.rgb * light;
    // La lueur de la lave : orange, un peu vacillante, discrète sous le plein soleil.
    let warmth = in.water_edge.x;
    if warmth > 0.0 && !is_water && !is_lava {
        let waver = 0.9 + 0.1 * sin(time * 1.7 + dot(in.world_position, vec3<f32>(0.9, 0.4, 0.7)));
        let outshone = 1.0 - 0.55 * daylight * smoothstep(0.5, 1.0, in.light.x);
        lit += (albedo.rgb * 0.85 + 0.12) * vec3<f32>(1.0, 0.30, 0.035) * pow(warmth, 1.6)
            * waver * outshone * (0.45 + 0.55 * in.light.z);
    }
    var alpha = albedo.a;
    let world_dx = max(length(dpdx(in.world_position)), 0.001);
    let world_dy = max(length(dpdy(in.world_position)), 0.001);
    let shore_slope = length(vec2<f32>(
        dpdx(in.water_depth) / world_dx,
        dpdy(in.water_depth) / world_dy));
    var behind = vec3<f32>(0.0);
    var replace = 0.0;
    if is_water {
        let surface = water_surface(in, albedo, light, sun_direction, visibility, shore_slope);
        lit = surface.color.rgb;
        alpha = surface.color.a;
        behind = surface.behind;
        replace = surface.replace;
    }
    if is_lava {
        lit = lava_surface(in, light, max(world_dx, world_dy));
        alpha = 1.0;
    }
    if (in.flags & FLAG_TORCH_FLAME) != 0u {
        // La marque dans l'alpha sépare la petite flamme d'une torche du brasier d'un bloc.
        var flame = vec4<f32>(0.0);
        if in.color.a < 0.75 {
            flame = block_fire(in.color.xy, time, in.color.z * 16.0);
        } else {
            flame = torch_flame(in.color.xy, time, in.color.z * 16.0);
        }
        if flame.a < 0.5 { discard; }
        lit = flame.rgb;
        alpha = 1.0;
    }
    if (in.flags & FLAG_TORCH_WOOD) != 0u {
        let phase = dot(floor(in.tex_position), vec3(0.71, 0.51, 1.17));
        lit += torch_embers(albedo.rgb, time, phase);
    }
    if (in.flags & FLAG_FURNACE_FIRE) != 0u && !is_lava {
        if textureDimensions(block_textures).x >= 128u {
            let phase = dot(floor(in.world_position - normal * 0.002), vec3(0.71, 0.51, 1.17));
            let fire = furnace_fire(fract(face_uv(in.tex_position, in.tex_normal)), time, phase);
            lit = mix(lit, fire.rgb, fire.a);
        } else {
            // Même bouche 8 × 6 que furnace_front.png. Animation pixel art à 10 images/s,
            // calculée sur place : aucune texture transférée ni chunk remaillé par image.
            let pixel = floor(fract(face_uv(in.tex_position, in.tex_normal)) * 16.0);
            let frame = floor(camera.sun_color.w * 10.0);
            let height = 2.0 + floor(3.0 * fract(sin(pixel.x * 12.9898 + frame * 4.1414) * 43758.5453));
            if pixel.x >= 4.0 && pixel.x < 12.0 && pixel.y >= 14.0 - height && pixel.y < 14.0 {
                // Les flammes éclairent leur propre surface, même dans une grotte.
                lit = select(vec3<f32>(1.0, 0.22, 0.015), vec3<f32>(1.0, 0.72, 0.12), pixel.y >= 12.0);
            }
        }
    }
    let progress = camera.mining_block.w;
    if progress > 0.0 && !is_water && !is_lava {
        let local = in.world_position - camera.mining_block.xyz;
        // Sur une face commune, le léger retrait de la normale désigne le bon bloc.
        let inside = local - normal * 0.002;
        if all(inside >= vec3(0.0)) && all(inside < vec3(1.0)) {
            let crack = mining_fissure(local, progress, max(world_dx, world_dy));
            lit = lit * (1.0 - 0.85 * crack.x) + min(light, vec3(1.0)) * (0.10 * crack.y);
        }
    }

    // Brouillard : distance horizontale, le brouillard forme un cylindre comme le
    // rayon de chargement. `smoothstep` : 0 avant le début, 1 après la fin.
    let offset = in.world_position.xz - camera.position_fog_start.xz;
    var fog = smoothstep(camera.position_fog_start.w, camera.fog_color_end.w, length(offset));
    let underwater = camera.water.x;
    if underwater > 0.0 {
        // Sous l'eau : le rouge s'éteint vite, puis le vert ; au loin tout devient un bleu
        // sombre. Des reflets de lumière dansent sur ce qui est près de la surface.
        let distance = length(in.world_position - camera.position_fog_start.xyz);
        let depth = max(camera.water.y - in.world_position.y, 0.0);
        let shafts = caustics(in.world_position.xz * 0.9 + in.world_position.y * 0.35, time);
        let day = 0.25 + 0.75 * daylight;
        let caustic_light = daylight * facing * visibility * smoothstep(0.35, 0.9, in.light.x);
        lit *= 1.0 + underwater * shafts * 1.1 * exp(-depth * 0.14) * caustic_light;
        let transmit = exp(-distance * vec3<f32>(0.20, 0.075, 0.04));
        let deep = vec3<f32>(0.015, 0.11, 0.17) * day;
        lit = mix(lit, lit * transmit + deep * (vec3<f32>(1.0) - transmit), underwater);
        // Le brouillard du ciel n'a plus de sens sous l'eau : c'est la couleur de l'eau.
        fog *= 1.0 - underwater;
    }
    let shaded = voxel_terrain(TerrainEffect(
        lit,
        alpha,
        in.world_position,
        normal,
        camera.fog_color_end.rgb,
        fog,
        length(offset),
        daylight,
        sun_direction,
        time,
        is_water,
        underwater,
        camera.position_fog_start.xyz,
        in.water_depth,
    ));
    // Le mélange que ferait le GPU, mais avec le fond réfracté.
    if replace > 0.5 {
        return vec4<f32>(mix(behind, shaded.rgb, shaded.a), 1.0);
    }
    return shaded;
}
