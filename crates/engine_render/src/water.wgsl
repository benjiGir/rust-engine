// L'eau face au décor : la copie de l'image et de la profondeur prise avant le translucide
// (voir `water.rs`). Réfraction et reflets en « espace écran » : on ne connaît du monde que ce
// que la caméra voit déjà.

struct WaterScene {
    size: vec2<f32>,
    near: f32,
    far: f32,
    enabled: f32,
    // Les ondes : coin x et z de leur fenêtre, altitude de leur surface, 1 / côté (0 : aucune).
    ripple: vec4<f32>,
};

@group(3) @binding(0) var scene_color: texture_2d<f32>;
@group(3) @binding(1) var scene_depth: texture_depth_2d;
@group(3) @binding(2) var scene_sampler: sampler;
@group(3) @binding(3) var<uniform> water_scene: WaterScene;
@group(3) @binding(4) var water_ripples: texture_2d<f32>;

// Les ondes (sillages, plongeons, pluie) au point `world` de la surface. xy : la pente, z :
// l'écume qu'ont laissée les chocs.
fn ripples_at(world: vec3<f32>) -> vec3<f32> {
    let window = water_scene.ripple;
    if window.w == 0.0 || abs(world.y - window.z) > 0.35 { return vec3<f32>(0.0); }
    let uv = (world.xz - window.xy) * window.w;
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) { return vec3<f32>(0.0); }
    let texel = textureSampleLevel(water_ripples, scene_sampler, uv, 0.0);
    // 0.5 : la pente que code un texel plein (`ripples::MAX_SLOPE`).
    return vec3<f32>(texel.rg * 0.5, texel.b);
}

// La houle : trois trains d'ondes assez longs pour un maillage d'un sommet par bloc. x : hauteur
// en blocs, yz : pente en x et z. `strength` : la force du vent (0 à 1).
fn swell(p: vec2<f32>, t: f32, strength: f32) -> vec3<f32> {
    let amplitude = 0.04 + 0.065 * strength;
    let a = vec2<f32>(0.62, 0.33);
    let b = vec2<f32>(-0.41, 0.94);
    let c = vec2<f32>(1.18, -0.76);
    let pa = dot(p, a) - t * 1.35;
    let pb = dot(p, b) - t * 1.75;
    let pc = dot(p, c) - t * 2.25;
    let height = 0.52 * sin(pa) + 0.31 * sin(pb) + 0.17 * sin(pc);
    let slope = 0.52 * a * cos(pa) + 0.31 * b * cos(pb) + 0.17 * c * cos(pc);
    return vec3<f32>(height, slope) * amplitude;
}

fn scene_texel_depth(uv: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(scene_depth));
    let at = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    return textureLoad(scene_depth, at, 0);
}

// La profondeur du tampon (inversée : 1 près, 0 au loin) ramenée à des blocs devant la caméra.
fn view_distance(depth: f32) -> f32 {
    return water_scene.near * water_scene.far
        / (water_scene.near + depth * (water_scene.far - water_scene.near));
}

fn screen_uv(clip: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w);
}

// Ce que le décor montre en un point de l'écran.
struct Behind {
    // La distance devant la caméra ; très grande pour le ciel.
    distance: f32,
    sky: bool,
};

fn scene_behind(uv: vec2<f32>) -> Behind {
    let depth = scene_texel_depth(uv);
    return Behind(view_distance(depth), depth <= 0.0);
}

// De combien le fond est sous la surface, à la verticale, pour le rayon qui touche l'eau en
// `world`. Négatif : le décor est devant l'eau.
fn depth_below(world: vec3<f32>, uv: vec2<f32>) -> f32 {
    let behind = scene_behind(uv);
    let surface_w = (camera.view_proj * vec4<f32>(world, 1.0)).w;
    let ray = world - camera.position_fog_start.xyz;
    let bottom = camera.position_fog_start.xyz + ray * (behind.distance / max(surface_w, 0.001));
    return world.y - bottom.y;
}

// Le fond vu à travers les rides : le rayon réfracté par la surface ridée, comparé à celui d'une
// surface lisse, déplace le point regardé. Une surface lisse ne déforme donc rien, et les rives
// restent à leur place.
fn refracted_uv(world: vec3<f32>, pixel_uv: vec2<f32>, smooth_normal: vec3<f32>, ripple_normal: vec3<f32>, thickness: f32) -> vec2<f32> {
    let incident = normalize(world - camera.position_fog_start.xyz);
    let bent = refract(incident, ripple_normal, 0.75) - refract(incident, smooth_normal, 0.75);
    let moved = world + bent * clamp(thickness, 0.0, 2.5) * 1.6;
    let clip = camera.view_proj * vec4<f32>(moved, 1.0);
    if clip.w <= water_scene.near { return pixel_uv; }
    let uv = screen_uv(clip);
    // Ne pas ramasser ce qui est devant l'eau (une berge, un poteau).
    let surface_w = (camera.view_proj * vec4<f32>(world, 1.0)).w;
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || scene_behind(uv).distance < surface_w {
        return pixel_uv;
    }
    return uv;
}

// Le reflet du paysage : on avance le long du rayon réfléchi, à pas de plus en plus grands, jusqu'à
// passer derrière le décor, puis on resserre. rgb : ce qui se reflète ; a : la confiance (0 : rien
// trouvé, le ciel calculé reste).
fn screen_reflection(world: vec3<f32>, direction: vec3<f32>) -> vec4<f32> {
    if direction.y <= 0.0 { return vec4<f32>(0.0); }
    var previous = 0.0;
    var travelled = 0.0;
    var step = 0.35;
    for (var i = 0; i < 40; i++) {
        travelled += step;
        let point = world + direction * travelled;
        let clip = camera.view_proj * vec4<f32>(point, 1.0);
        if clip.w <= water_scene.near { break; }
        let uv = screen_uv(clip);
        if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) { break; }
        let behind = scene_behind(uv);
        // Un décor a une épaisseur inconnue : au-delà, on suppose que le rayon passe derrière.
        let thickness = 1.5 + step * 1.5;
        if !behind.sky && clip.w > behind.distance && clip.w - behind.distance < thickness {
            var low = previous;
            var high = travelled;
            var hit = uv;
            for (var j = 0; j < 5; j++) {
                let middle = 0.5 * (low + high);
                let at = camera.view_proj * vec4<f32>(world + direction * middle, 1.0);
                let at_uv = screen_uv(at);
                let there = scene_behind(at_uv);
                if !there.sky && at.w > there.distance {
                    high = middle;
                    hit = at_uv;
                } else {
                    low = middle;
                }
            }
            // Le reflet s'efface en approchant des bords de l'image.
            let side = smoothstep(0.0, 0.16, min(hit.x, 1.0 - hit.x));
            let top = smoothstep(0.0, 0.08, min(hit.y, 1.0 - hit.y));
            return vec4<f32>(textureSampleLevel(scene_color, scene_sampler, hit, 0.0).rgb, side * top);
        }
        previous = travelled;
        step *= 1.14;
    }
    return vec4<f32>(0.0);
}
