// Anticrénelage temporel : l'image du décor, tracée avec un léger décalage (jitter) différent à
// chaque image, est mélangée à l'image précédente reprojetée. Sur un point immobile, les
// décalages successifs échantillonnent des endroits différents du pixel : le mélange donne
// une arête lissée, comme un suréchantillonnage, pour presque rien.
//
// Le mouvement est celui de la caméra seule (on reprojette chaque pixel avec sa profondeur) :
// les objets qui bougent d'eux-mêmes (créatures, feuillages, vagues) n'ont pas de vecteur de
// mouvement. Pour qu'ils ne laissent pas de traînée, l'historique est ramené dans la boîte des
// couleurs du voisinage 3 x 3 de l'image courante avant d'être mélangé.

struct Taa {
    inverse_view_projection: mat4x4<f32>,
    previous_view_projection: mat4x4<f32>,
    // Taille de l'image en pixels.
    size: vec2<f32>,
    // 1 : l'historique est utilisable ; 0 : première image (ou image redimensionnée).
    history_valid: f32,
    padding: f32,
};

@group(0) @binding(0) var<uniform> taa: Taa;
@group(0) @binding(1) var scene_color: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var history_sampler: sampler;

struct Screen {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> Screen {
    let xy = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[index];
    return Screen(vec4(xy, 0.0, 1.0));
}

struct Resolved {
    // L'image affichée, et la même dans l'historique de l'image suivante.
    @location(0) screen: vec4<f32>,
    @location(1) history: vec4<f32>,
};

@fragment
fn fs_resolve(in: Screen) -> Resolved {
    let size = vec2<i32>(taa.size);
    let pixel = vec2<i32>(in.position.xy);
    let current = textureLoad(scene_color, pixel, 0).rgb;

    // La boîte des couleurs autour du pixel.
    var low = current;
    var high = current;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let neighbour = clamp(pixel + vec2(dx, dy), vec2(0), size - vec2(1));
            let color = textureLoad(scene_color, neighbour, 0).rgb;
            low = min(low, color);
            high = max(high, color);
        }
    }

    // Où était ce point à l'image précédente ? (Profondeur 0 : le ciel, à l'infini.)
    let uv = (vec2<f32>(pixel) + 0.5) / taa.size;
    let depth = textureLoad(scene_depth, pixel, 0);
    let clip = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let world = taa.inverse_view_projection * clip;
    let previous = taa.previous_view_projection * vec4(world.xyz / world.w, 1.0);
    let previous_uv = vec2(
        0.5 + 0.5 * previous.x / previous.w,
        0.5 - 0.5 * previous.y / previous.w,
    );
    let on_screen = previous.w > 0.0
        && all(previous_uv >= vec2(0.0))
        && all(previous_uv <= vec2(1.0));

    var result = current;
    if taa.history_valid > 0.5 && on_screen {
        let remembered = textureSampleLevel(history, history_sampler, previous_uv, 0.0).rgb;
        let kept = clamp(remembered, low, high);
        // La part de l'image courante : 10 % à l'arrêt (environ dix images moyennées), plus
        // quand ça bouge vite, où l'historique est flou et vite périmé.
        let speed = length((previous_uv - uv) * taa.size);
        let fresh = clamp(0.1 + speed * 0.05, 0.1, 0.6);
        result = mix(kept, current, fresh);
    }
    return Resolved(vec4(result, 1.0), vec4(result, 1.0));
}
