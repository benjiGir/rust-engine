// Le mouvement de la végétation. Chaque déplacement ne dépend que de la position au repos dans le
// monde et du vent : deux sommets au même endroit bougent pareil, les blocs voisins restent
// joints. Les fréquences ont au plus deux décimales (l'horloge boucle sur 200 π).

// Un feuillage : tout l'arbre bouge d'un seul tenant. Un sommet ne sait pas à quel arbre il
// appartient (les blocs voisins doivent rester joints) : les phases et la rafale varient donc
// très lentement d'un endroit à l'autre, et pas du tout avec la hauteur. Sur la largeur d'un
// arbre, les écarts ne se voient pas ; d'un arbre à un autre plus loin, si.
fn leaf_sway(p: vec3<f32>) -> vec3<f32> {
    let dir = camera.wind.xy;
    let side = vec2<f32>(-dir.y, dir.x);
    let strength = camera.wind.z;
    let t = camera.wind.w;
    // Les grands fronts seuls (64 blocs) : les remous de 16 blocs déformeraient la couronne.
    let gust = smoothstep(0.28, 0.76, wind_noise(p.xz - camera.wind_flow.xy, 64.0).x);
    let force = strength * (0.35 + 0.95 * gust);
    // La couronne penche sous le vent et se balance lentement ; les branches ajoutent un
    // mouvement plus vif, le même pour toutes.
    let crown = sin(t * 0.83 + dot(p.xz, vec2<f32>(0.035, 0.03)));
    let branch = sin(t * 1.91 + dot(p.xz, vec2<f32>(0.05, 0.04)));
    let along = force * (0.075 + 0.035 * crown) + branch * (0.004 + 0.022 * force);
    let across = crown * (0.006 + 0.022 * force)
        + cos(t * 1.37 + dot(p.xz, vec2<f32>(-0.04, 0.05))) * (0.004 + 0.014 * force);
    let rise = branch * (0.004 + 0.02 * force) - 0.025 * force * force;
    let flat = dir * along + side * across;
    return vec3<f32>(flat.x, rise, flat.y);
}

// Le haut d'une plante : elle se courbe sous le vent, oscille autour de cette pente et se relève
// quand la rafale est passée. `flexibility` : 0 au pied, jusqu'à 1 à la pointe.
fn plant_sway(p: vec3<f32>, flexibility: f32) -> vec3<f32> {
    let dir = camera.wind.xy;
    let side = vec2<f32>(-dir.y, dir.x);
    let strength = camera.wind.z;
    let t = camera.wind.w;
    let gust = wind_gust(p.xz, camera.wind_flow.xy);
    let force = strength * (0.25 + 1.05 * gust);
    let swing = sin(t * 2.69 + dot(p.xz, vec2<f32>(0.71, 0.53)));
    let flutter = sin(t * 5.21 + dot(p.xz, vec2<f32>(-1.93, 2.37)));
    let along = force * 0.44 + swing * (0.02 + 0.065 * force) + flutter * (0.006 + 0.018 * force);
    let across = cos(t * 1.87 + dot(p.xz, vec2<f32>(0.47, -0.83))) * (0.012 + 0.045 * force);
    let flat = (dir * along + side * across) * flexibility;
    // La tige garde sa longueur : ce qui part de côté descend (un arc, pas un étirement).
    let drop = min(dot(flat, flat) * 0.65, 0.3 * flexibility);
    return vec3<f32>(flat.x, -drop, flat.y);
}

// Une plante sous l'eau ignore le vent : un courant lent la fait onduler de bas en haut.
fn water_sway(p: vec3<f32>, time: f32, flexibility: f32) -> vec3<f32> {
    let x = sin(time * 0.9 - p.y * 1.4 + p.x * 0.43 + p.z * 0.17);
    let z = cos(time * 0.7 - p.y * 1.1 + p.z * 0.51 - p.x * 0.23);
    return vec3<f32>(x * 0.11, 0.0, z * 0.08) * flexibility;
}

// À quel point le vent atteint un endroit, d'après la lumière du ciel qu'il reçoit : presque rien
// au fond d'une grotte, tout dès le sous-bois (une transition large : deux faces d'un même coin,
// aux lumières un peu différentes, ne doivent pas s'écarter).
fn wind_reach(sky_light: f32) -> f32 {
    return 0.06 + 0.94 * smoothstep(0.0, 0.45, sky_light);
}

// Le même pour un feuillage, saturé plus tôt : le dessous d'une couronne, un peu moins éclairé,
// doit suivre le dessus.
fn leaf_reach(sky_light: f32) -> f32 {
    return 0.06 + 0.94 * smoothstep(0.0, 0.15, sky_light);
}
