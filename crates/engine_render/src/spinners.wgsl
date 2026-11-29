// Les pièces qui tournent, ajoutées au shader des chunks : mêmes textures, même lumière et mêmes
// ombres. Un sommet est donné au repos, relatif au centre de sa case ; l'instance donne la case et
// le mouvement, et l'angle est calculé ici à partir de l'heure.

struct SpinIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) texture: u32,
    // Le point et la face d'où viennent les coordonnées de texture, depuis le coin de la case.
    @location(4) uv_position: vec3<f32>,
    @location(5) uv_normal: vec4<f32>,
    // xyz : l'axe de rotation ; w : le sens de rotation (0 pour le tapis, ±0,5 pour une poulie).
    @location(6) axis: vec4<f32>,
    // Un point de l'axe, relatif au centre de la case.
    @location(11) pivot: vec3<f32>,
    // Instance. xyz : centre de la case ; w : décalage des dents.
    @location(7) centre_tooth: vec4<f32>,
    // Angle à l'instant z (radians), vitesse (radians par seconde), cet instant (secondes).
    @location(8) motion: vec3<f32>,
    // Lumière du ciel et des blocs.
    @location(9) light: vec2<f32>,
    @location(10) belt: vec2<f32>,
};

fn project_spin(vertex: SpinIn, projection: mat4x4<f32>) -> VertexOut {
    let elapsed = camera.sun_color.w - vertex.motion.z;
    let turned = vertex.motion.x + vertex.motion.y * elapsed;
    let is_belt = vertex.axis.w == 0.0;
    var angle = select(vertex.axis.w * turned + vertex.centre_tooth.w, 0.0, is_belt);
    // Une poulie roule avec le tapis : un demi-tour par bloc parcouru, que son disque à quatre
    // rayons répète sans saut quand la distance repart de zéro.
    if !is_belt && abs(vertex.axis.w) < 0.75 {
        angle = sign(vertex.axis.w) * 3.14159265 * (vertex.belt.x + vertex.belt.y * elapsed);
    }
    let axis = round(vertex.axis.xyz);
    let offset = rotate_axis(vertex.position - vertex.pivot, axis, angle);
    let world = vertex.centre_tooth.xyz + vertex.pivot + offset;
    var out: VertexOut;
    out.clip_position = projection * vec4<f32>(world, 1.0);
    out.color = vertex.color;
    out.normal = rotate_axis(vertex.normal.xyz, axis, angle);
    out.world_position = world;
    out.light = vec3<f32>(vertex.light, 1.0);
    out.texture = vertex.texture & TEXTURE_MASK;
    out.flags = vertex.texture & ~TEXTURE_MASK;
    // La texture reste dans le repère de repos : elle tourne avec la pièce.
    out.tex_position = vertex.centre_tooth.xyz - vec3<f32>(0.5) + vertex.uv_position;
    if is_belt {
        out.tex_position = vertex.uv_position + vec3<f32>(0.0, 0.0, vertex.belt.x + vertex.belt.y * elapsed);
    }
    out.tex_normal = vertex.uv_normal.xyz;
    out.water_depth = 0.0;
    out.side_tint = 0u;
    return out;
}

@vertex
fn vs_spin(vertex: SpinIn) -> VertexOut {
    return project_spin(vertex, camera.view_proj);
}

@vertex
fn vs_spin_shadow(vertex: SpinIn) -> VertexOut {
    return project_spin(vertex, camera.shadow_projection);
}
