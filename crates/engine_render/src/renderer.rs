//! Le renderer wgpu : tout ce que Unity fait entre ton mesh et l'écran.
//!
//! Vocabulaire wgpu :
//! - `Instance` : point d'entrée, choisit le backend (Metal, DirectX 12, Vulkan).
//! - `Surface` : la zone de la fenêtre où l'on dessine.
//! - `Adapter` : la carte graphique choisie. `Device` : notre connexion à elle.
//! - `Queue` : la file où l'on envoie les commandes et les données.
//! - `RenderPipeline` : shaders + format des sommets + état de rendu, figés ensemble.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Vec3};
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::Wind;
use crate::arena::{GeometryArena, OriginEntry, OriginTable, Slice};
use crate::camera::Camera;
use crate::frustum::{Aabb, Frustum};
use crate::lines::Lines;
use crate::mesh::{self, ColorVertex, Vertex};
use crate::sky::{Sky, SkyPass};
use crate::spinners::{SpinInstance, SpinMesh, SpinPipelines, Spinners};
use crate::water::WaterScene;

pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
// Modes partagés avec torch_flame.wgsl, après les surfaces opaques et découpées.
const SURFACE_TORCH_FLAME: u32 = 2;
const SURFACE_TORCH_WOOD: u32 = 3;
const SURFACE_LAVA_BUBBLE: u32 = 4;
const SURFACE_LAVA_DROP: u32 = 5;
const SURFACE_SOFT_PARTICLE: u32 = 6;
/// Côté par défaut des textures de blocs.
pub const TEXTURE_SIZE: u32 = 16;

/// Résolutions RGBA prises en charge par le rendu et les icônes.
pub fn texture_side(pixels: &[u8]) -> Option<u32> {
    match pixels.len() {
        1024 => Some(16),
        4096 => Some(32),
        16384 => Some(64),
        65536 => Some(128),
        _ => None,
    }
}
/// Le shader des chunks, intégré au binaire. Son chemin sur le disque permet au jeu
/// de le surveiller et de le recharger à chaud pendant le développement.
pub const CHUNK_SHADER_SOURCE: &str = include_str!("chunk_shader.wgsl");
pub(crate) const CUBE_SHADER_SOURCE: &str = concat!(
    include_str!("shader.wgsl"),
    "\n",
    include_str!("torch_flame.wgsl")
);
pub(crate) const HAND_SHADER_SOURCE: &str = concat!(
    include_str!("hand.wgsl"),
    "\n",
    include_str!("torch_flame.wgsl")
);

/// Le shader des chunks complet : `source` (rechargeable à chaud, avec l'effet d'un pack) suivi
/// des morceaux intégrés.
pub(crate) fn terrain_with_flame(source: &str) -> String {
    [
        source,
        include_str!("torch_flame.wgsl"),
        include_str!("lava.wgsl"),
        include_str!("wind.wgsl"),
        include_str!("sway.wgsl"),
        include_str!("water.wgsl"),
    ]
    .join("\n")
}
pub const CHUNK_SHADER_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/chunk_shader.wgsl");

/// Une boîte à dessiner (les entités sont faites de boîtes colorées) : son centre,
/// sa taille, sa couleur, sa rotation autour de la verticale et la lumière qu'elle reçoit.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CubeInstance {
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub color: [f32; 3],
    /// Rotation autour de l'axe vertical, en radians (même convention que la caméra).
    pub yaw: f32,
    /// Lumière du ciel et des blocs à cet endroit, de 0 à 1.
    pub light: [f32; 2],
    pub opacity: f32,
    /// Dessus, côtés, dessous ; 0 : couleur unie.
    pub textures: [u32; 3],
    pub cutout: u32,
    /// Coordonnées du fragment de bloc représenté par cette boîte.
    pub uv_min: [f32; 3],
    pub uv_max: [f32; 3],
    /// Un balancement : l'angle (radians, autour de l'axe latéral de la boîte : une patte qui part
    /// vers l'avant, +x, avec un angle positif) et la hauteur du pivot au-dessus du centre de la
    /// boîte (une patte pivote par la hanche, en haut).
    pub swing: [f32; 2],
    pub ends: [u32; 2],
    pub orientation: [f32; 4],
    primitive: u32,
}

impl CubeInstance {
    /// Une boîte de taille `size` centrée en `center`, en plein jour.
    pub fn new(center: Vec3, size: Vec3, color: Vec3) -> Self {
        Self {
            center: center.to_array(),
            size: size.to_array(),
            color: color.to_array(),
            yaw: 0.0,
            light: [1.0, 0.0],
            opacity: 1.0,
            textures: [0; 3],
            cutout: 0,
            uv_min: [0.0; 3],
            uv_max: [1.0; 3],
            swing: [0.0; 2],
            ends: [0; 2],
            orientation: glam::Quat::IDENTITY.to_array(),
            primitive: 0,
        }
    }

    /// Fait balancer la boîte de `angle` radians autour d'un pivot situé `pivot` au-dessus de son
    /// centre (voir [`CubeInstance::swing`]).
    pub fn with_swing(mut self, angle: f32, pivot: f32) -> Self {
        self.swing = [angle, pivot];
        self
    }

    /// Panneau taillé par le shader de flamme. Le modèle utilise les UV de 0 à 1.
    pub fn with_flame(mut self) -> Self {
        self.cutout = SURFACE_TORCH_FLAME;
        // Les deux grandes faces gardent leurs UV. Les chants exposent l'axe mince
        // dans leurs UV et sont écartés par le masque de flamme.
        let thin = if self.size[0] < self.size[2] { 0 } else { 2 };
        self.uv_min[thin] = -1.0;
        self.uv_max[thin] = -1.0;
        self
    }

    /// Fissures incandescentes du bois brûlé d'une torche.
    pub fn with_torch_wood(mut self) -> Self {
        self.cutout = SURFACE_TORCH_WOOD;
        self
    }

    /// Petite sphère de lave dessinée en imposteur, auto-éclairée et découpée.
    pub fn with_lava_particle(mut self, bubble: bool) -> Self {
        self.cutout = if bubble {
            SURFACE_LAVA_BUBBLE
        } else {
            SURFACE_LAVA_DROP
        };
        self
    }

    /// Vapeur et poussière sur un panneau face caméra, avec un bord progressif.
    pub fn with_soft_particle(mut self) -> Self {
        self.cutout = SURFACE_SOFT_PARTICLE;
        self
    }

    pub fn with_surface(
        mut self,
        textures: [u32; 3],
        min: Vec3,
        max: Vec3,
        cutout: bool,
        opacity: f32,
    ) -> Self {
        self.textures = textures;
        self.ends = [textures[1]; 2];
        self.uv_min = min.to_array();
        self.uv_max = max.to_array();
        self.cutout = u32::from(cutout);
        self.opacity = opacity;
        self
    }

    pub fn with_ends(mut self, front: u32, back: u32) -> Self {
        self.ends = [front, back];
        self
    }

    /// Remplace le cube par un cylindre opaque dont l'axe est le Z local.
    pub fn with_cylinder(mut self) -> Self {
        self.primitive = 1;
        self
    }

    pub fn is_cylinder(&self) -> bool {
        self.primitive == 1
    }

    /// Roue à rayons, d'axe Z : la bande de roulement et le flanc ont leurs propres UV.
    pub fn with_road_wheel(mut self) -> Self {
        self.primitive = 2;
        self
    }

    /// Oriente la pièce dans le monde, après son lacet et son balancement locaux.
    pub fn with_orientation(mut self, orientation: glam::Quat) -> Self {
        self.orientation = orientation.to_array();
        self
    }

    pub fn with_yaw(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }

    pub fn with_light(mut self, sky: f32, block: f32) -> Self {
        self.light = [sky, block];
        self
    }
}

/// Une boîte du bras ou de l'objet tenu, en coordonnées de vue (voir `hand.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HandInstance {
    /// La matrice de la boîte (position, rotation, taille), colonne par colonne. Elle
    /// s'applique à un cube unité centré sur l'origine.
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
    /// Dessus, côtés, dessous ; 0 : couleur unie.
    pub textures: [u32; 3],
    pub cutout: u32,
    pub uv_min: [f32; 3],
    pub uv_max: [f32; 3],
    pub ends: [u32; 2],
}

impl HandInstance {
    pub fn new(model: glam::Mat4, color: [f32; 3]) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            color: [color[0], color[1], color[2], 1.0],
            textures: [0; 3],
            cutout: 0,
            uv_min: [0.0; 3],
            uv_max: [1.0; 3],
            ends: [0; 2],
        }
    }

    pub fn from_cube(pose: glam::Mat4, part: &CubeInstance) -> Self {
        let model = pose
            * glam::Mat4::from_translation(Vec3::from_array(part.center))
            * glam::Mat4::from_scale(Vec3::from_array(part.size));
        Self {
            color: [part.color[0], part.color[1], part.color[2], part.opacity],
            textures: part.textures,
            cutout: part.cutout,
            uv_min: part.uv_min,
            uv_max: part.uv_max,
            ends: part.ends,
            ..Self::new(model, part.color)
        }
    }
}

/// Le tampon uniforme du bras.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct HandUniform {
    proj: [[f32; 4]; 4],
    light: [f32; 4],
    sun_color: [f32; 4],
}

/// L'interface egui d'une image, prête à dessiner (voir `egui::Context::tessellate`).
pub struct UiFrame {
    pub primitives: Vec<egui::ClippedPrimitive>,
    /// Les textures qu'egui ajoute, modifie ou libère (police, images...).
    pub textures: egui::TexturesDelta,
    /// Pixels physiques par point egui (2 sur un écran Retina).
    pub pixels_per_point: f32,
}

/// Une image dessinée hors écran par [`Renderer::capture`].
pub struct Capture {
    pub width: u32,
    pub height: u32,
    /// 4 octets par pixel (rouge, vert, bleu, alpha), ligne par ligne depuis le haut.
    pub rgba: Vec<u8>,
    pub stats: RenderStats,
}

/// Ce qui a été dessiné pendant la dernière image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// Maillages (chunks) dessinés, après frustum culling.
    pub meshes_drawn: usize,
    /// Maillages chargés au total.
    pub meshes_total: usize,
    /// Maillages dans le champ mais écartés, invisibles depuis la caméra (culling des
    /// grottes).
    pub meshes_hidden: usize,
    /// Triangles envoyés au GPU (maillages dessinés et cubes instanciés).
    pub triangles: usize,
    /// Appels de dessin des chunks (opaque et translucide).
    pub chunk_draws: usize,
    /// Changements de page de géométrie pendant l'image (un par page en opaque).
    pub page_binds: usize,
    /// Pages de l'arène, octets réservés au GPU et octets occupés par des maillages.
    pub arena_pages: usize,
    pub arena_reserved_bytes: u64,
    pub arena_used_bytes: u64,
    /// Entrées occupées de la table des origines (une par maillage vivant, plus celles en attente).
    pub arena_origin_slots: usize,
    /// Temps du GPU sur la passe du décor, mesuré par le GPU (la dernière mesure
    /// arrivée, de quelques images plus tôt). `None` si le GPU ne sait pas mesurer.
    pub gpu_scene: Option<std::time::Duration>,
    /// Temps passé à attendre l'image suivante de l'écran (la VSync) : pas du travail.
    pub wait: std::time::Duration,
}

/// Identifiant d'un maillage chargé, renvoyé par [`Renderer::add_mesh`].
///
/// Un « handle » opaque : le jeu le garde et le rend pour retirer le maillage,
/// sans jamais toucher aux tampons GPU eux-mêmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MeshId(u64);

/// Un brouillard linéaire : invisible avant `start`, couleur du ciel après `end`.
/// Il cache la limite du monde chargé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub start: f32,
    pub end: f32,
}

/// Un maillage chargé sur le GPU : ses tampons et sa boîte englobante.
///
/// Pas besoin d'écrire de code de libération : quand un `GpuMesh` est détruit
/// (retiré de la `HashMap`), Rust appelle `Drop` sur ses deux `wgpu::Buffer`,
/// qui rendent leur mémoire au GPU. C'est le RAII, comme `using` en C# mais automatique.
struct GpuMesh {
    casts_shadow: bool,
    /// Où sont ses sommets et ses indices dans l'arène (opaques, puis translucides).
    slice: Slice,
    /// Son entrée dans la table des origines : origine, lacet et base des textures (32 octets).
    slot: u32,
    opaque_count: u32,
    translucent_count: u32,
    bounds: Aabb,
}

/// Le soleil : direction (vers le soleil) et intensité de la lumière du jour,
/// de 0 (nuit noire) à 1 (plein midi). La lumière du ciel stockée dans les blocs
/// est multipliée par cette intensité : la nuit tombe sans rien recalculer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    pub direction: Vec3,
    pub daylight: f32,
    /// Teinte de la lumière du ciel : blanche à midi, orangée au coucher, bleutée la nuit.
    pub color: Vec3,
}

impl Default for Sun {
    fn default() -> Self {
        Self {
            direction: Vec3::new(0.4, 1.0, 0.3).normalize(),
            daylight: 1.0,
            color: Vec3::ONE,
        }
    }
}

/// Fissure affichée sur le bloc en cours de minage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiningCrack {
    pub block: IVec3,
    /// Point du premier impact, dans le repère du bloc (de 0 à 1).
    pub impact: Vec3,
    pub progress: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    /// Position de la caméra (xyz) et début du brouillard (w).
    camera_fog_start: [f32; 4],
    /// Couleur du brouillard (rgb) et fin du brouillard (w).
    fog_color_end: [f32; 4],
    /// Direction du soleil (xyz) et intensité du jour (w).
    sun: [f32; 4],
    /// Teinte de la lumière du ciel (xyz).
    sun_color: [f32; 4],
    /// Immersion, altitude de la surface, couverture nuageuse, ciel dynamique actif.
    water: [f32; 4],
    chest_lids: [[f32; 4]; 4],
    shadow_projection: [[f32; 4]; 4],
    shadow_strength: [f32; 4],
    cloud_weather: [u32; 4],
    shadow_projection_next: [[f32; 4]; 4],
    /// Direction du vent (xy, un vecteur unitaire dans le plan horizontal), sa force (z) et
    /// l'horloge de ses oscillations (w).
    wind: [f32; 4],
    /// Position monde du bloc (xyz) et progression du minage (w, 0 : désactivé).
    mining_block: [f32; 4],
    mining_impact: [f32; 4],
    /// Le chemin parcouru par l'air (xy), en blocs.
    wind_flow: [f32; 4],
    /// Colonne centrale (xy, en chunks) et rayon au carré (z) du monde détaillé, où le terrain
    /// lointain n'est pas dessiné (0 : aucun découpage), et largeur (w, en chunks) du fondu tramé au
    /// bord du disque.
    far_cutout: [f32; 4],
}

pub struct Renderer {
    // `'static` : la surface garde un `Arc<Window>`, elle ne peut donc pas lui survivre.
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    primitive_index_counts: [u32; 3],
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    shadow_next_buffer: wgpu::Buffer,
    shadow_next_bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    instance_capacity: usize,
    instance_count: u32,
    chunk_pipelines: ChunkPipelines,
    water_scene: WaterScene,
    /// Réfraction et reflets du paysage dans l'eau (coûte une copie de l'image).
    pub water_reflections: bool,
    spinners: Spinners,
    sun_shadows: crate::sun_shadows::SunShadows,
    sun_rays: crate::sun_rays::SunRays,
    lighting: crate::shader_pack::Lighting,
    format: wgpu::TextureFormat,
    camera_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    texture_bind_group: wgpu::BindGroup,
    /// Le moteur de rendu d'egui (l'interface : inventaire, inspecteur).
    egui: egui_wgpu::Renderer,
    egui_free: Vec<egui::TextureId>,
    meshes: HashMap<MeshId, GpuMesh>,
    arena: GeometryArena,
    /// Les copies de géométrie en attente (voir `arena::Uploads`).
    uploads: crate::arena::Uploads,
    origins: OriginTable,
    next_mesh_id: u64,
    lines: Lines,
    /// Une boîte dont on dessine les arêtes, par exemple le bloc visé.
    pub outline: Option<Aabb>,
    /// Le repère de cette boîte quand elle n'est pas alignée sur le monde (un bloc de structure).
    pub outline_frame: Option<glam::Mat4>,
    pub mining_crack: Option<MiningCrack>,
    /// Une croix au centre de l'écran.
    pub crosshair: bool,
    /// Couleur du ciel.
    pub clear_color: wgpu::Color,
    /// Ne dessine que les maillages dont la boîte touche le champ de vision.
    pub frustum_culling: bool,
    /// Les seuls maillages à dessiner (`None` : tous), voir [`Renderer::set_visible_meshes`].
    visible_meshes: Option<std::collections::HashSet<MeshId>>,
    /// Le chronomètre du GPU (`None` sans `TIMESTAMP_QUERY`).
    gpu_timer: Option<crate::gpu_timer::GpuTimer>,
    /// `None` : pas de brouillard.
    pub fog: Option<Fog>,
    /// De 0 (la caméra est dehors) à 1 (sous la surface de l'eau) : active la brume bleue, la
    /// perte des rouges et les reflets mouvants sous l'eau.
    pub underwater: f32,
    /// Le monde détaillé : colonne centrale (xy, en chunks) et rayon au carré (z). Le terrain
    /// lointain est écarté dans ce disque ; `z = 0` le dessine partout. `w` : la largeur, en chunks,
    /// du fondu tramé entre les deux au bord du disque (0 : coupure nette).
    pub far_cutout: [f32; 4],
    /// L'altitude de la surface au-dessus de la caméra, quand elle est sous l'eau.
    pub water_surface: f32,
    /// Position du bloc (xyz) et angle d'ouverture (w) des couvercles animés.
    pub chest_lids: [[f32; 4]; 4],
    pub sun: Sun,
    /// Le ciel procédural des mondes avec un cycle jour/nuit.
    pub sky: Option<Sky>,
    sky_pass: SkyPass,
    /// Le temps en secondes, pour animer le vent dans les feuilles et les herbes.
    pub time: f32,
    /// Le vent du moment (voir [`Wind`]).
    pub wind: Wind,
    /// La houle : son heure (secondes) et sa force, de 0 à 1.
    pub swell: [f32; 2],
    translucent_cubes: wgpu::RenderPipeline,
    opaque_instances: u32,
    opaque_primitives: [u32; 3],
    hand_pipeline: wgpu::RenderPipeline,
    translucent_hand: wgpu::RenderPipeline,
    hand_buffer: wgpu::Buffer,
    hand_uniform: wgpu::Buffer,
    hand_bind_group: wgpu::BindGroup,
    hand_capacity: usize,
    hand_count: u32,
    opaque_hand_count: u32,
    /// La lumière (ciel, blocs) à la position du joueur, pour éclairer le bras.
    hand_light: [f32; 2],
    /// Le champ de vision du bras, en degrés : fixe, pour que le bras garde sa forme
    /// quel que soit le champ de vision choisi pour le monde.
    pub hand_fov: f32,
}

impl Renderer {
    /// L'initialisation de wgpu est asynchrone ; `pollster` attend simplement le résultat.
    pub fn new(window: Arc<Window>) -> Result<Self> {
        pollster::block_on(Self::new_async(window))
    }

    async fn new_async(window: Arc<Window>) -> Result<Self> {
        let size = window.inner_size();
        // Le « display handle » permet à wgpu de choisir le bon backend pour cet écran.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(window.clone()),
        ));
        let surface = instance.create_surface(window)?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .context("aucune carte graphique compatible")?;
        log::info!("GPU : {:?}", adapter.get_info());

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("device"),
                // Les timestamps du GPU, s'il les a (voir `gpu_timer.rs`).
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                // Le tableau des textures de blocs a une couche par texture : la limite par défaut
                // (256) est dépassée avec les biomes de la génération v3. On prend ce que la carte
                // permet (2 048 sur Metal), sans aller au-delà.
                required_limits: wgpu::Limits {
                    max_texture_array_layers: adapter.limits().max_texture_array_layers.min(2048),
                    ..wgpu::Limits::default()
                },
                ..Default::default()
            })
            .await?;
        let gpu_timer = crate::gpu_timer::GpuTimer::new(&device, &queue);
        let origins = OriginTable::new(&device);
        let uploads = crate::arena::Uploads::new(&device);

        // On part de la configuration proposée par wgpu pour cette surface.
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("surface non supportée par cette carte graphique")?;
        // On préfère un format sRGB : le GPU convertit alors nos couleurs linéaires
        // pour l'écran, ce qui donne des dégradés corrects.
        let caps = surface.get_capabilities(&adapter);
        log::debug!("modes de présentation possibles : {:?}", caps.present_modes);
        if let Some(srgb) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = srgb;
        }
        // `AutoVsync` : synchronisé sur l'écran. `AutoNoVsync` pour mesurer les FPS max.
        config.present_mode = wgpu::PresentMode::AutoVsync;
        // egui produit des couleurs déjà « encodées » pour l'écran. Dessinées dans une vue
        // sRGB, elles seraient encodées une seconde fois (couleurs délavées). On autorise
        // donc une seconde vue, sans conversion sRGB, de la même image.
        config.view_formats = vec![config.format.remove_srgb_suffix()];
        // L'eau recopie l'image en cours (voir `water.rs`).
        config.usage |= caps.usages & wgpu::TextureUsages::COPY_SRC;
        surface.configure(&device, &config);
        let format = config.format;
        let depth_view = create_depth_view(&device, &config);
        let sky_pass = SkyPass::new(&device, format, DEPTH_FORMAT);

        let camera_layout = camera_bind_layout(&device);
        let camera_binding = |label| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size_of::<CameraUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &camera_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            (buffer, binding)
        };
        let (camera_buffer, camera_bind_group) = camera_binding("camera");
        let (shadow_next_buffer, shadow_next_bind_group) =
            camera_binding("angle suivant des ombres");

        // Pipeline des cubes instanciés. Tampon 0 : un sommet du cube.
        // Tampon 1 : une instance, avancée une fois par cube.
        let cube_layouts = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 15 => Float32x3],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<CubeInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    2 => Float32x3, 3 => Float32x3, 4 => Float32x3, 5 => Float32, 6 => Float32x2,
                    7 => Float32, 8 => Uint32x3, 9 => Uint32, 10 => Float32x3, 11 => Float32x3,
                    12 => Float32x2, 13 => Uint32x2, 14 => Float32x4
                ],
            }),
        ];

        // Les textures des blocs : un « tableau de textures » (une couche par texture)
        // et un échantillonneur, liés au groupe 1 des shaders de chunks.
        let texture_layout = block_texture_layout(&device);
        let texture_bind_group = create_texture_bind_group(&device, &queue, &texture_layout, &[]);
        let cube_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cube"),
            source: wgpu::ShaderSource::Wgsl(CUBE_SHADER_SOURCE.into()),
        });
        let cube_groups = [Some(&camera_layout), Some(&texture_layout)];
        let pipeline = create_pipeline(
            &device,
            &cube_groups,
            format,
            &cube_shader,
            &cube_layouts,
            "cubes",
            false,
        );
        let translucent_cubes = create_pipeline(
            &device,
            &cube_groups,
            format,
            &cube_shader,
            &cube_layouts,
            "translucent cubes",
            true,
        );

        let water_scene = WaterScene::new(&device, format);
        let sun_shadows = crate::sun_shadows::SunShadows::new(&device);
        let sun_rays = crate::sun_rays::SunRays::new(&device, &sun_shadows.layout, format);
        let chunk_pipelines = create_chunk_pipelines(
            &device,
            &camera_layout,
            &texture_layout,
            &sun_shadows.layout,
            &water_scene.layout,
            format,
            CHUNK_SHADER_SOURCE,
        );

        let (mut vertices, mut indices) = mesh::cube();
        let index_count = indices.len() as u32;
        let mut primitive_index_counts = [index_count, 0, 0];
        for (count, (shape, faces)) in primitive_index_counts[1..]
            .iter_mut()
            .zip([mesh::cylinder(), mesh::road_wheel()])
        {
            *count = faces.len() as u32;
            let base = vertices.len() as u16;
            indices.extend(faces.into_iter().map(|index| base + index));
            vertices.extend(shape);
        }
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instance mesh vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instance mesh indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let lines = Lines::new(&device, &camera_layout, format, DEPTH_FORMAT);
        let egui = egui_wgpu::Renderer::new(
            &device,
            format.remove_srgb_suffix(),
            egui_wgpu::RendererOptions::default(),
        );

        let instance_capacity = 1024;
        let instance_buffer = create_instance_buffer(&device, instance_capacity);

        // Le bras : son propre uniforme (une projection à lui), les textures des blocs
        // (pour un bloc tenu), et le même cube unité que les entités.
        let hand_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hand"),
            size: size_of::<HandUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hand_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hand"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: hand_uniform.as_entire_binding(),
            }],
        });
        let hand_layouts = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<HandInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
                    7 => Uint32x3, 8 => Uint32, 9 => Float32x3, 10 => Float32x3, 11 => Uint32x2
                ],
            }),
        ];
        let hand_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hand"),
            source: wgpu::ShaderSource::Wgsl(HAND_SHADER_SOURCE.into()),
        });
        let hand_groups = [Some(&camera_layout), Some(&texture_layout)];
        let hand_pipeline = create_pipeline(
            &device,
            &hand_groups,
            format,
            &hand_shader,
            &hand_layouts,
            "hand",
            false,
        );
        let translucent_hand = create_pipeline(
            &device,
            &hand_groups,
            format,
            &hand_shader,
            &hand_layouts,
            "translucent hand",
            true,
        );
        let hand_capacity = 512;
        let hand_buffer = create_hand_buffer(&device, hand_capacity);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            pipeline,
            vertex_buffer,
            index_buffer,
            index_count,
            primitive_index_counts,
            camera_buffer,
            camera_bind_group,
            shadow_next_buffer,
            shadow_next_bind_group,
            instance_buffer,
            instance_capacity,
            instance_count: 0,
            chunk_pipelines,
            spinners: Spinners::default(),
            sun_shadows,
            sun_rays,
            water_scene,
            water_reflections: true,
            lighting: Default::default(),
            format,
            camera_layout,
            texture_layout,
            texture_bind_group,
            egui,
            egui_free: Vec::new(),
            lines,
            outline: None,
            outline_frame: None,
            mining_crack: None,
            crosshair: false,
            meshes: HashMap::new(),
            arena: GeometryArena::new(),
            uploads,
            origins,
            next_mesh_id: 0,
            frustum_culling: true,
            visible_meshes: None,
            gpu_timer,
            fog: None,
            underwater: 0.0,
            far_cutout: [0.0; 4],
            water_surface: 0.0,
            chest_lids: [[0.0; 4]; 4],
            sun: Sun::default(),
            sky: None,
            sky_pass,
            time: 0.0,
            wind: Wind::default(),
            swell: [0.0, 0.25],
            translucent_cubes,
            opaque_instances: 0,
            opaque_primitives: [0; 3],
            hand_pipeline,
            translucent_hand,
            hand_buffer,
            hand_uniform,
            hand_bind_group,
            hand_capacity,
            hand_count: 0,
            opaque_hand_count: 0,
            hand_light: [1.0, 0.0],
            hand_fov: 70.0,
            clear_color: wgpu::Color {
                r: 0.45,
                g: 0.65,
                b: 0.9,
                a: 1.0,
            },
        })
    }

    /// Remplace les textures des blocs. `layers[i]` devient la couche `i + 1`
    /// (la couche 0 est blanche : les blocs sans texture gardent leur couleur).
    /// Chaque couche : même résolution, 16 × 16 ou 32 × 32 pixels RGBA.
    pub fn set_block_textures(&mut self, layers: &[Vec<u8>]) {
        self.texture_bind_group =
            create_texture_bind_group(&self.device, &self.queue, &self.texture_layout, layers);
    }

    /// Les formes des pièces tournantes, par type de bloc (les instances sont à renvoyer).
    pub fn set_spin_shapes(&mut self, shapes: &[(u32, SpinMesh)]) {
        self.spinners.set_shapes(&self.device, shapes);
    }

    /// Toutes les pièces tournantes à dessiner, groupées par type (voir [`SpinInstance`]).
    pub fn set_spinners<'a>(&mut self, groups: impl Iterator<Item = (u32, &'a [SpinInstance])>) {
        self.spinners
            .set_instances(&self.device, &self.queue, groups);
    }

    /// Recompile le shader des chunks à partir de `source`. En cas d'erreur (WGSL
    /// invalide), on garde l'ancien pipeline et on renvoie l'erreur : le jeu ne plante pas.
    ///
    /// Par défaut, wgpu panique sur une erreur de validation. Une « portée d'erreur »
    /// (`push_error_scope`) les capture à la place : on crée le shader et les pipelines,
    /// puis on regarde si une erreur est survenue.
    pub fn reload_chunk_shader(&mut self, source: &str) -> Result<()> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = create_chunk_pipelines(
            &self.device,
            &self.camera_layout,
            &self.texture_layout,
            &self.sun_shadows.layout,
            &self.water_scene.layout,
            self.format,
            source,
        );
        if let Some(error) = pollster::block_on(scope.pop()) {
            anyhow::bail!("shader invalide, l'ancien est gardé :\n{error}");
        }
        self.chunk_pipelines = pipelines;
        Ok(())
    }

    /// Valide les deux passes avant de remplacer le rendu. Une erreur laisse
    /// tous les pipelines du pack précédent en place.
    pub fn reload_shaders(&mut self, sources: &crate::ShaderSources<'_>) -> Result<()> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let terrain = create_chunk_pipelines(
            &self.device,
            &self.camera_layout,
            &self.texture_layout,
            &self.sun_shadows.layout,
            &self.water_scene.layout,
            self.format,
            &sources.terrain,
        );
        let sky =
            self.sky_pass
                .prepare_pipelines(&self.device, self.format, DEPTH_FORMAT, &sources.sky);
        if let Some(error) = pollster::block_on(scope.pop()) {
            anyhow::bail!("pack de shaders invalide :\n{error}");
        }
        self.chunk_pipelines = terrain;
        self.lighting = sources.lighting;
        self.sun_shadows
            .set_enabled(&self.device, self.lighting.needs_shadows());
        if !self.lighting.sun_rays {
            self.sun_rays.release();
        }
        self.sky_pass.set_pipelines(sky);
        Ok(())
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    /// Les ondes à dessiner sur l'eau (voir [`Ripples`](crate::Ripples)).
    pub fn set_ripples(&mut self, ripples: &crate::Ripples) {
        self.water_scene.set_ripples(&self.queue, ripples);
    }

    /// À appeler quand la fenêtre change de taille.
    pub fn resize(&mut self, width: u32, height: u32) {
        // Une fenêtre minimisée fait 0×0 : wgpu refuse une surface vide.
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, &self.config);
    }

    /// Remplace la liste des cubes à dessiner. Le tampon GPU grandit si besoin.
    pub fn set_instances(&mut self, instances: &[CubeInstance]) {
        self.set_instances_at(instances, Vec3::ZERO);
    }

    /// Les opaques d'abord, les transparents du plus loin au plus proche.
    pub fn set_instances_at(&mut self, instances: &[CubeInstance], eye: Vec3) {
        let mut ordered = instances.to_vec();
        let transparent = |v: &CubeInstance| v.primitive == 0 && v.opacity < 1.0;
        ordered.sort_by(|a, b| {
            transparent(a).cmp(&transparent(b)).then_with(|| {
                if transparent(a) {
                    Vec3::from_array(b.center)
                        .distance_squared(eye)
                        .total_cmp(&Vec3::from_array(a.center).distance_squared(eye))
                } else {
                    a.primitive.cmp(&b.primitive)
                }
            })
        });
        self.opaque_primitives = [0; 3];
        for v in ordered.iter().take_while(|v| !transparent(v)) {
            self.opaque_primitives[v.primitive as usize] += 1;
        }
        self.opaque_instances = self.opaque_primitives.iter().sum();
        let instances = ordered.as_slice();
        if instances.len() > self.instance_capacity {
            self.instance_capacity = instances.len().next_power_of_two();
            self.instance_buffer = create_instance_buffer(&self.device, self.instance_capacity);
        }
        self.queue
            .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(instances));
        self.instance_count = instances.len() as u32;
    }

    /// Active ou coupe la synchronisation verticale (une image par rafraîchissement de
    /// l'écran, sans déchirure ; coupée, le jeu dessine aussi vite qu'il peut).
    pub fn set_vsync(&mut self, on: bool) {
        self.config.present_mode = if on {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        self.surface.configure(&self.device, &self.config);
        log::debug!("présentation : {:?}", self.config.present_mode);
    }

    /// Les boîtes du bras et de l'objet tenu, avec la lumière à la position du joueur.
    /// Une liste vide : pas de bras (menu, capture sans bras).
    pub fn set_hand(&mut self, parts: &[HandInstance], light: [f32; 2]) {
        if parts.len() > self.hand_capacity {
            self.hand_capacity = parts.len().next_power_of_two();
            self.hand_buffer = create_hand_buffer(&self.device, self.hand_capacity);
        }
        self.opaque_hand_count = parts.iter().filter(|p| p.color[3] == 1.0).count() as u32;
        if self.opaque_hand_count as usize == parts.len() {
            self.queue
                .write_buffer(&self.hand_buffer, 0, bytemuck::cast_slice(parts));
        } else {
            let ordered: Vec<_> = parts
                .iter()
                .filter(|p| p.color[3] == 1.0)
                .chain(parts.iter().filter(|p| p.color[3] < 1.0))
                .copied()
                .collect();
            self.queue
                .write_buffer(&self.hand_buffer, 0, bytemuck::cast_slice(&ordered));
        }
        self.hand_count = parts.len() as u32;
        self.hand_light = light;
    }

    /// Charge un maillage (un chunk) sur le GPU. Il sera dessiné à chaque image
    /// jusqu'à [`Renderer::remove_mesh`] ou [`Renderer::clear_meshes`].
    ///
    /// `origin` : la position dans le monde de l'origine du chunk, à laquelle les
    /// sommets sont relatifs. `bounds` sert au frustum culling : la boîte (dans le
    /// monde) doit contenir tous les sommets.
    /// Renvoie `None` pour un maillage vide (wgpu refuse les tampons vides).
    pub fn add_mesh(
        &mut self,
        vertices: &[ColorVertex],
        indices: &[u32],
        translucent_indices: &[u32],
        origin: Vec3,
        bounds: Aabb,
    ) -> Option<MeshId> {
        self.add_mesh_in_frame(
            vertices,
            indices,
            translucent_indices,
            origin,
            origin,
            bounds,
        )
    }

    /// Comme [`Renderer::add_mesh`] pour un maillage d'une **structure mobile** : `origin` est
    /// la position actuelle de l'origine du chunk dans le monde, `uv_base` son origine dans le
    /// repère de la structure (les textures y sont accrochées). On le déplace ensuite avec
    /// [`Renderer::set_mesh_transform`].
    pub fn add_mesh_in_frame(
        &mut self,
        vertices: &[ColorVertex],
        indices: &[u32],
        translucent_indices: &[u32],
        origin: Vec3,
        uv_base: Vec3,
        bounds: Aabb,
    ) -> Option<MeshId> {
        self.add_mesh_scaled(
            vertices,
            indices,
            translucent_indices,
            origin,
            uv_base,
            1.0,
            bounds,
        )
    }

    /// Un maillage dont les positions locales sont multipliées par `scale` : un terrain
    /// lointain dessine une cellule de 4, 8, 16... blocs avec les mêmes sommets compacts qu'un
    /// chunk (voir `engine_voxel::far`).
    #[allow(clippy::too_many_arguments)]
    pub fn add_mesh_scaled(
        &mut self,
        vertices: &[ColorVertex],
        indices: &[u32],
        translucent_indices: &[u32],
        origin: Vec3,
        uv_base: Vec3,
        scale: f32,
        bounds: Aabb,
    ) -> Option<MeshId> {
        if indices.is_empty() && translucent_indices.is_empty() {
            return None;
        }
        // Les deux listes à la suite : on dessinera chaque partie avec une plage d'indices.
        let all_indices: Vec<u32> = indices.iter().chain(translucent_indices).copied().collect();
        let slice = self
            .arena
            .alloc(&self.device, &mut self.uploads, vertices, &all_indices);
        let slot = self.origins.alloc(
            &self.device,
            &mut self.uploads,
            [
                origin.extend(0.0).to_array(),
                uv_base.extend(scale).to_array(),
                // Pas de penché : l'axe garde l'heure de l'envoi, pour l'eau qui glisse.
                [self.time, 0.0, 0.0, 0.0],
            ],
        );
        if self.uploads.should_flush() {
            self.uploads.flush(&self.queue);
        }
        let id = MeshId(self.next_mesh_id);
        self.next_mesh_id += 1;
        self.meshes.insert(
            id,
            GpuMesh {
                casts_shadow: scale <= 1.0,
                slice,
                slot,
                opaque_count: indices.len() as u32,
                translucent_count: translucent_indices.len() as u32,
                bounds,
            },
        );
        Some(id)
    }

    /// Déplace un maillage de structure mobile : où est l'origine de son chunk dans le monde,
    /// son lacet (rotation autour de la verticale), son penchant appliqué avant (axe unitaire
    /// et angle ; nul : aucun), et sa boîte englobante dans le monde (pour le frustum culling).
    pub fn set_mesh_transform(
        &mut self,
        id: MeshId,
        origin: Vec3,
        yaw: f32,
        lean: [f32; 4],
        bounds: Aabb,
    ) {
        let Some(mesh) = self.meshes.get_mut(&id) else {
            return;
        };
        mesh.bounds = bounds;
        // L'échelle et la base des textures ne bougent pas : on ne change que l'origine et le lacet.
        let slot = mesh.slot;
        let mut entry: OriginEntry = self.origins.entry(slot);
        entry[0] = [origin.x, origin.y, origin.z, yaw];
        entry[2] = lean;
        self.origins
            .write(&self.device, &mut self.uploads, slot, entry);
    }

    /// Vide peu à peu la page la moins remplie de l'arène (voir « Défragmentation » dans
    /// `arena.rs`) : au plus [`crate::arena::DEFRAG_BYTES_PER_FRAME`] octets déplacés par image.
    fn defragment(&mut self) {
        let Some(page) = self.arena.drain_target() else {
            return;
        };
        let mut budget = crate::arena::DEFRAG_BYTES_PER_FRAME as i64;
        for mesh in self.meshes.values_mut() {
            if mesh.slice.page != page {
                continue;
            }
            if budget <= 0 {
                return;
            }
            match self.arena.relocate(&mut self.uploads, mesh.slice) {
                Some(moved) => {
                    budget -= (u64::from(moved.vertex_count) * size_of::<ColorVertex>() as u64
                        + u64::from(moved.index_count) * 4) as i64;
                    mesh.slice = moved;
                }
                None => {
                    self.arena.stop_draining();
                    return;
                }
            }
        }
    }

    /// Retire un maillage ; ses tampons GPU sont libérés.
    pub fn remove_mesh(&mut self, id: MeshId) {
        if let Some(mesh) = self.meshes.remove(&id) {
            self.arena.free(mesh.slice);
            self.origins.free(mesh.slot);
        }
    }

    /// Ne dessiner que ces maillages (le jeu sait lesquels sont visibles, par exemple
    /// grâce au culling des grottes), ou tous avec `None`. Valable jusqu'au prochain appel.
    pub fn set_visible_meshes(&mut self, ids: Option<&[MeshId]>) {
        match ids {
            Some(ids) => {
                let set = self.visible_meshes.get_or_insert_with(Default::default);
                set.clear();
                set.extend(ids.iter().copied());
            }
            None => self.visible_meshes = None,
        }
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    /// Retire tous les maillages. Leurs tampons GPU sont libérés quand
    /// les `wgpu::Buffer` sont détruits (le trait `Drop` s'en charge).
    pub fn clear_meshes(&mut self) {
        self.meshes.clear();
        self.arena.clear();
        self.origins.clear();
    }

    /// L'occupation de l'arène de géométrie (pages, octets réservés et occupés).
    pub fn arena_stats(&self) -> crate::arena::ArenaStats {
        crate::arena::ArenaStats {
            origin_slots: self.origins.in_use(),
            ..self.arena.stats()
        }
    }

    /// Dessine une image vue par `camera` et renvoie ce qui a été dessiné,
    /// ou `None` si l'image a été sautée (fenêtre cachée, surface à reconfigurer).
    pub fn render(
        &mut self,
        camera: &Camera,
        mut ui: Option<UiFrame>,
    ) -> Result<Option<RenderStats>> {
        {
            let _span = engine_trace::span("interface : préparation");
            self.prepare_ui(&mut ui);
        }
        // Avec la VSync, attendre l'image suivante se fait ici : ce temps-là n'est pas
        // du travail, mais il apparaît dans la trace.
        let acquire = engine_trace::span("attente de l'écran");
        let acquire_start = std::time::Instant::now();
        // Un `enum` riche : chaque cas porte (ou non) une texture. `match` nous oblige
        // à traiter tous les cas, sinon le code ne compile pas.
        use wgpu::CurrentSurfaceTexture as Current;
        let (frame, suboptimal) = match self.surface.get_current_texture() {
            Current::Success(frame) => (frame, false),
            Current::Suboptimal(frame) => (frame, true),
            // Fenêtre cachée ou GPU en retard : on saute simplement cette image.
            Current::Timeout => {
                log::debug!("image sautée : délai dépassé");
                return Ok(None);
            }
            Current::Occluded => {
                log::debug!("image sautée : fenêtre cachée");
                // Rien à dessiner : on laisse le processeur se reposer un peu au lieu de
                // reboucler des centaines de milliers de fois par seconde.
                std::thread::sleep(std::time::Duration::from_millis(16));
                return Ok(None);
            }
            // Surface périmée (fenêtre redimensionnée, écran changé) : on la reconfigure.
            Current::Outdated | Current::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Ok(None);
            }
            Current::Validation => anyhow::bail!("erreur de validation de la surface"),
        };
        drop(acquire);
        let wait = acquire_start.elapsed();
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let ui_view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });

        let size = [self.config.width, self.config.height];
        let mut stats = {
            let _span = engine_trace::span("dessin");
            self.draw_scene(&view, &ui_view, None, camera, size, ui)
        };
        stats.wait = wait;
        let _span = engine_trace::span("présentation");
        self.queue.present(frame);
        if suboptimal {
            self.surface.configure(&self.device, &self.config);
        }
        Ok(Some(stats))
    }

    /// Dessine la scène dans `view` (l'écran ou une texture) et envoie les commandes.
    /// `&self` suffit : wgpu ne demande qu'une référence partagée pour envoyer des données
    /// (`write_buffer`) ou des commandes (`submit`) au GPU.
    fn encode_sun_shadow(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        projection: glam::Mat4,
        layer: usize,
        timing: Option<wgpu::RenderPassTimestampWrites<'_>>,
        stats: &mut RenderStats,
    ) {
        // Un arbre hors de l'image peut ombrager le premier plan. Le tri se
        // fait dans le champ solaire et ignore l'occlusion propre à la caméra.
        let frustum = Frustum::from_view_proj(projection);
        let mut casters: Vec<_> = self
            .meshes
            .values()
            .filter(|mesh| {
                mesh.casts_shadow && mesh.opaque_count != 0 && frustum.intersects(&mesh.bounds)
            })
            .collect();
        casters.sort_unstable_by_key(|mesh| (mesh.slice.page, mesh.slice.first_index));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ombres solaires"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.sun_shadows.view(layer),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timing,
            ..Default::default()
        });
        pass.set_pipeline(&self.chunk_pipelines.shadow);
        let camera = if layer == 0 {
            &self.camera_bind_group
        } else {
            &self.shadow_next_bind_group
        };
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.texture_bind_group, &[]);
        let mut chunks = ChunkDraws::new(&self.arena, &self.origins);
        chunks.begin(&mut pass);
        for mesh in casters {
            chunks.draw(&mut pass, mesh, 0, mesh.opaque_count, stats);
            stats.triangles += (mesh.opaque_count / 3) as usize;
        }
        // La passe `layer` utilise la caméra correspondante, déjà liée.
        self.spinners
            .draw_shadow(&mut pass, &self.chunk_pipelines.spin, stats);
    }

    fn draw_scene(
        &mut self,
        view: &wgpu::TextureView,
        ui_view: &wgpu::TextureView,
        depth_override: Option<&wgpu::TextureView>,
        camera: &Camera,
        size: [u32; 2],
        ui: Option<UiFrame>,
    ) -> RenderStats {
        self.defragment();
        // Les maillages arrivés depuis la dernière image : copiés avant de dessiner.
        self.uploads.flush(&self.queue);
        // Les plages libérées arrivées à échéance redeviennent utilisables.
        self.arena.begin_frame();
        self.origins.begin_frame();
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        // `depth_override` : la profondeur d'une capture ; sinon celle de l'écran.
        // On lit le champ directement (et pas via une méthode) : Rust voit alors que
        // `self.depth_view` (lu) et `self.egui` (modifié plus bas) sont deux champs
        // distincts, et accepte les deux emprunts en même temps.
        let depth_view = depth_override.unwrap_or(&self.depth_view);
        let view_proj = camera.view_projection(aspect);
        // Sans brouillard, on le repousse très loin. Pas `f32::MAX` : `smoothstep`
        // diviserait par `end - start`, ici 0, et le shader renverrait n'importe quoi.
        let fog = self.fog.unwrap_or(Fog {
            start: 1e30,
            end: 2e30,
        });
        let sky = self.clear_color;
        let overcast = self.sky.map_or(0.0, |sky| sky.overcast);
        let rays_enabled = self.lighting.sun_rays && self.sky.is_some() && self.underwater < 0.95;
        let shadow = self
            .sun_shadows
            .frame(
                camera,
                self.sun,
                self.lighting.moonlight && self.sky.is_some(),
                overcast,
            )
            .filter(|frame| frame.moon || self.lighting.sun_shadows || rays_enabled);
        let rays = shadow.filter(|_| rays_enabled);
        let shadow_strength = shadow
            .filter(|frame| self.lighting.sun_shadows || frame.moon)
            .map_or(0.0, |frame| frame.strength);
        let moon = shadow
            .filter(|frame| frame.moon)
            .map_or(0.0, |frame| frame.strength);
        let projections = shadow.map_or([glam::Mat4::IDENTITY; 2], |frame| frame.projections);
        let shadow_blend = shadow.map_or(0.0, |frame| frame.blend);
        let (mining_block, mining_impact) =
            self.mining_crack.map_or(([0.0; 4], [0.0; 4]), |crack| {
                (
                    crack
                        .block
                        .as_vec3()
                        .extend(crack.progress.clamp(0.0, 1.0))
                        .to_array(),
                    crack.impact.extend(0.0).to_array(),
                )
            });
        let uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            camera_fog_start: camera.position.extend(fog.start).to_array(),
            fog_color_end: [sky.r as f32, sky.g as f32, sky.b as f32, fog.end],
            sun: self.sun.direction.extend(self.sun.daylight).to_array(),
            sun_color: self.sun.color.extend(self.time).to_array(),
            water: [
                self.underwater,
                self.water_surface,
                self.sky.map_or(0.0, |sky| sky.overcast),
                if self.sky.is_some() { 1.0 } else { 0.0 },
            ],
            chest_lids: self.chest_lids,
            shadow_projection: projections[0].to_cols_array_2d(),
            shadow_projection_next: projections[1].to_cols_array_2d(),
            cloud_weather: self.sky.map_or([0; 4], |sky| {
                [sky.seed, sky.drift[0].to_bits(), sky.drift[1].to_bits(), 0]
            }),
            shadow_strength: [
                shadow_strength,
                moon,
                crate::sun_shadows::DEPTH_SPAN,
                shadow_blend,
            ],
            wind: [
                self.wind.direction.cos(),
                self.wind.direction.sin(),
                self.wind.strength.clamp(0.0, 1.0),
                self.wind.clock,
            ],
            wind_flow: [
                self.wind.travel.x,
                self.wind.travel.y,
                self.swell[0],
                self.swell[1],
            ],
            mining_block,
            mining_impact,
            far_cutout: self.far_cutout,
        };
        let frustum = Frustum::from_view_proj(view_proj);
        if let Some(timer) = &mut self.gpu_timer {
            timer.collect(&self.device);
            timer.begin_frame();
        }
        let arena = self.arena_stats();
        let mut stats = RenderStats {
            arena_pages: arena.pages,
            arena_reserved_bytes: arena.reserved_bytes,
            arena_used_bytes: arena.used_bytes,
            arena_origin_slots: arena.origin_slots,
            meshes_total: self.meshes.len(),
            gpu_scene: self.gpu_timer.as_ref().and_then(|t| t.last()),
            ..RenderStats::default()
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let draw_sky = self.sky.filter(|_| self.underwater < 0.999);
        if let Some(sky) = draw_sky {
            self.sky_pass.prepare(
                &self.queue,
                camera,
                aspect,
                self.sun,
                sky,
                [
                    uniform.fog_color_end[0],
                    uniform.fog_color_end[1],
                    uniform.fog_color_end[2],
                    self.underwater,
                ],
            );
        }
        if self.hand_count > 0 {
            // Une projection à part : proche (0,05) pour ne jamais couper le bras. Profondeur
            // inversée (lointain puis proche), comme celle de la caméra.
            let proj = glam::camera::rh::proj::directx::perspective(
                self.hand_fov.to_radians(),
                aspect,
                10.0,
                0.05,
            );
            let hand = HandUniform {
                proj: proj.to_cols_array_2d(),
                light: [
                    self.hand_light[0],
                    self.hand_light[1],
                    self.sun.daylight,
                    self.time,
                ],
                sun_color: self.sun.color.extend(1.0).to_array(),
            };
            self.queue
                .write_buffer(&self.hand_uniform, 0, bytemuck::bytes_of(&hand));
        }
        // Les écritures de tampons partent avant les commandes de cette image.
        self.lines.upload(
            &self.queue,
            self.outline.as_ref(),
            self.outline_frame,
            aspect,
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let mut scene_timing = self
            .gpu_timer
            .as_ref()
            .and_then(|timer| timer.pass_writes());
        // Le chronomètre commence à la première passe du décor. Après les
        // ombres, la passe des nuages ne doit plus écrire le même timestamp.
        let mut begin_timing = || {
            let timing = scene_timing.as_mut()?;
            Some(wgpu::RenderPassTimestampWrites {
                query_set: timing.query_set,
                beginning_of_pass_write_index: Some(timing.beginning_of_pass_write_index.take()?),
                end_of_pass_write_index: None,
            })
        };
        if let Some(shadow) = shadow {
            let next = CameraUniform {
                shadow_projection: uniform.shadow_projection_next,
                ..uniform
            };
            self.queue
                .write_buffer(&self.shadow_next_buffer, 0, bytemuck::bytes_of(&next));
            for (layer, projection) in shadow.projections.into_iter().enumerate() {
                self.encode_sun_shadow(&mut encoder, projection, layer, begin_timing(), &mut stats);
            }
        }
        if draw_sky.is_some() {
            self.sky_pass
                .encode_clouds(&self.device, &mut encoder, size, begin_timing());
        }
        // L'eau lit une copie du décor (voir `water.rs`).
        let copy_scene = self.water_reflections
            && self.underwater < 0.01
            && view
                .texture()
                .usage()
                .contains(wgpu::TextureUsages::COPY_SRC);
        self.water_scene.prepare(
            &self.device,
            &self.queue,
            copy_scene,
            size,
            [camera.near, camera.far],
        );
        let rays_timing = rays.and_then(|_| {
            let timing = scene_timing.as_mut()?;
            Some(wgpu::RenderPassTimestampWrites {
                query_set: timing.query_set,
                beginning_of_pass_write_index: None,
                end_of_pass_write_index: Some(timing.end_of_pass_write_index.take()?),
            })
        });
        {
            // La passe de rendu emprunte `encoder` : ce bloc la termine avant `finish()`.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: scene_timing.clone().and_then(|mut timing| {
                    // Coupée en deux, la scène ne finit qu'à la fin de la seconde passe.
                    if copy_scene {
                        timing.end_of_pass_write_index = None;
                    }
                    (timing.beginning_of_pass_write_index.is_some()
                        || timing.end_of_pass_write_index.is_some())
                    .then_some(timing)
                }),
                ..Default::default()
            });
            pass.set_bind_group(3, self.water_scene.binding(), &[]);
            // La caméra est partagée par les deux pipelines (même bind group).
            pass.set_bind_group(0, &self.camera_bind_group, &[]);

            if self.opaque_instances > 0 {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                let (mut index, mut instance) = (0, 0);
                for (indices, instances) in self
                    .primitive_index_counts
                    .into_iter()
                    .zip(self.opaque_primitives)
                {
                    if instances > 0 {
                        pass.draw_indexed(
                            index..index + indices,
                            0,
                            instance..instance + instances,
                        );
                        stats.triangles += (indices / 3 * instances) as usize;
                    }
                    index += indices;
                    instance += instances;
                }
            }

            // `filter` saute les chunks hors champ : ils ne coûtent alors rien au GPU.
            let culling = self.frustum_culling;
            let allowed = self.visible_meshes.as_ref();
            let visible: Vec<&GpuMesh> = self
                .meshes
                .iter()
                .filter(|(_, m)| !culling || frustum.intersects(&m.bounds))
                // Dans le champ mais caché (derrière la roche) : compté à part.
                .filter(|(id, _)| {
                    let shown = allowed.is_none_or(|ids| ids.contains(id));
                    stats.meshes_hidden += usize::from(!shown);
                    shown
                })
                .map(|(_, m)| m)
                .collect();

            // Passe 1 : l'opaque, dans n'importe quel ordre (le tampon de profondeur trie).
            // On regroupe par page de l'arène : une page se lie une seule fois, puis chaque
            // chunk n'est plus qu'un `draw_indexed` (plage d'indices, `base_vertex`, origine).
            pass.set_bind_group(1, &self.texture_bind_group, &[]);
            pass.set_pipeline(&self.chunk_pipelines.opaque);
            pass.set_bind_group(2, self.sun_shadows.binding(), &[]);
            let mut opaque: Vec<&GpuMesh> = Vec::with_capacity(visible.len());
            for mesh in &visible {
                stats.meshes_drawn += 1;
                stats.triangles += ((mesh.opaque_count + mesh.translucent_count) / 3) as usize;
                if mesh.opaque_count > 0 {
                    opaque.push(mesh);
                }
            }
            opaque.sort_unstable_by_key(|m| (m.slice.page, m.slice.first_index));
            let mut chunks = ChunkDraws::new(&self.arena, &self.origins);
            chunks.begin(&mut pass);
            for mesh in opaque {
                chunks.draw(&mut pass, mesh, 0, mesh.opaque_count, &mut stats);
            }
            self.spinners
                .draw(&mut pass, &self.chunk_pipelines.spin, &mut stats);

            if draw_sky.is_some() {
                self.sky_pass.draw(&mut pass);
                // Le ciel a son propre groupe 0 ; les maillages suivants reprennent la caméra.
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
            }

            // Passe 2 : le translucide. Le mélange alpha dépend de l'ordre : un objet
            // translucide doit être dessiné après ce qu'il y a derrière lui. On trie donc
            // les chunks du plus loin au plus proche (un tri grossier, par chunk et pas
            // par face : suffisant pour de l'eau et du verre).
            let mut translucent: Vec<(f32, &GpuMesh)> = visible
                .iter()
                .filter(|m| m.translucent_count > 0)
                .map(|m| {
                    let centre = (m.bounds.min + m.bounds.max) / 2.0;
                    (centre.distance_squared(camera.position), *m)
                })
                .collect();
            // `total_cmp` : une comparaison complète des flottants (gère NaN), à l'envers.
            translucent.sort_by(|a, b| b.0.total_cmp(&a.0));
            if copy_scene {
                drop(pass);
                self.water_scene
                    .copy(&mut encoder, view.texture(), depth_view.texture());
                pass = crate::water::resume_scene(&mut encoder, view, depth_view, scene_timing);
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
                pass.set_bind_group(3, self.water_scene.binding(), &[]);
                chunks = ChunkDraws::new(&self.arena, &self.origins);
            }
            pass.set_pipeline(&self.chunk_pipelines.translucent);
            pass.set_bind_group(2, self.sun_shadows.binding(), &[]);
            // Le tri du plus loin au plus proche est conservé : on ne regroupe que les
            // voisins consécutifs d'une même page (la liaison de page est sautée alors).
            chunks.begin(&mut pass);
            for (_, mesh) in translucent {
                chunks.draw(
                    &mut pass,
                    mesh,
                    mesh.opaque_count,
                    mesh.translucent_count,
                    &mut stats,
                );
            }

            if self.opaque_instances < self.instance_count {
                pass.set_pipeline(&self.translucent_cubes);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(
                    0..self.index_count,
                    0,
                    self.opaque_instances..self.instance_count,
                );
                stats.triangles +=
                    (self.index_count / 3 * (self.instance_count - self.opaque_instances)) as usize;
            }

            if rays.is_none() {
                self.lines
                    .draw(&mut pass, self.outline.is_some(), self.crosshair);
            }
        }

        if let Some(shadow) = rays {
            let brightness = if shadow.moon { 0.30 } else { self.sun.daylight };
            let intensity =
                brightness * shadow.strength * (1.0 - self.underwater) * (1.0 - overcast * 0.86);
            self.sun_rays.encode(
                &self.device,
                &self.queue,
                &mut encoder,
                crate::sun_rays::RayFrame {
                    size,
                    depth: depth_view,
                    surface: view,
                    shadows: self.sun_shadows.binding(),
                    view_projection: view_proj,
                    shadow_projections: shadow.projections,
                    shadow_blend: shadow.blend,
                    eye: camera.position,
                    direction: self.sun.direction.normalize_or_zero()
                        * if shadow.moon { -1.0 } else { 1.0 },
                    intensity,
                    moon: shadow.moon,
                },
                rays_timing,
            );
            if self.outline.is_some() || self.crosshair {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("contours et réticule"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                self.lines
                    .draw(&mut pass, self.outline.is_some(), self.crosshair);
            }
        }

        if let Some(timer) = &self.gpu_timer {
            timer.resolve(&mut encoder);
        }

        // Le bras, dans sa propre passe : la profondeur est effacée avant, il passe donc
        // devant tout le décor et ne traverse jamais un mur trop proche.
        if self.hand_count > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hand"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.hand_pipeline);
            pass.set_bind_group(0, &self.hand_bind_group, &[]);
            pass.set_bind_group(1, &self.texture_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.hand_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.index_count, 0, 0..self.opaque_hand_count);
            if self.opaque_hand_count < self.hand_count {
                pass.set_pipeline(&self.translucent_hand);
                pass.draw_indexed(
                    0..self.index_count,
                    0,
                    self.opaque_hand_count..self.hand_count,
                );
            }
        }

        // L'interface egui, dans sa propre passe, par-dessus tout (sans profondeur).
        if let Some(ui) = &ui {
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: size,
                pixels_per_point: ui.pixels_per_point,
            };
            let extra = self.egui.update_buffers(
                &self.device,
                &self.queue,
                &mut encoder,
                &ui.primitives,
                &screen,
            );
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: ui_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // `Load` : on garde l'image de la scène et on dessine par-dessus.
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            // egui demande une passe `'static` : `forget_lifetime` la détache de
            // l'encodeur (wgpu vérifie alors à l'exécution qu'on la termine avant lui).
            let mut pass = pass.forget_lifetime();
            self.egui.render(&mut pass, &ui.primitives, &screen);
            drop(pass);
            self.queue
                .submit(extra.into_iter().chain([encoder.finish()]));
        } else {
            self.queue.submit([encoder.finish()]);
        }
        if let Some(timer) = &mut self.gpu_timer {
            timer.after_submit();
        }
        // Les textures qu'egui n'utilise plus : libérées après une image dessinée.
        for id in std::mem::take(&mut self.egui_free) {
            self.egui.free_texture(&id);
        }
        stats
    }

    /// Envoie au GPU les textures nouvelles ou modifiées d'egui (la police, les icônes).
    /// Fait dès le début de l'image, même si elle est ensuite sautée : sinon une texture
    /// créée pendant une image sautée serait perdue (et egui panique si on oublie ses
    /// modifications).
    fn prepare_ui(&mut self, ui: &mut Option<UiFrame>) {
        let Some(ui) = ui else { return };
        let mut textures = std::mem::take(&mut ui.textures);
        for (id, deltas) in &textures.set {
            for delta in deltas {
                self.egui
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        self.egui_free.extend(textures.free.iter().copied());
        // Tout est appliqué : egui (en debug) panique si on jette des modifications non vidées.
        textures.clear();
    }

    /// Dessine une image hors de l'écran et renvoie ses pixels.
    ///
    /// Utile pour des captures d'écran, même quand la fenêtre est cachée : on dessine
    /// dans une texture à nous, puis on la recopie dans un tampon que le processeur
    /// peut lire. `width` est arrondie à un multiple de 64 : wgpu exige que chaque
    /// ligne copiée fasse un multiple de 256 octets (64 pixels × 4 octets).
    pub fn capture(
        &mut self,
        camera: &Camera,
        width: u32,
        height: u32,
        mut ui: Option<UiFrame>,
    ) -> Result<Capture> {
        self.prepare_ui(&mut ui);
        let width = width.div_ceil(64).max(1) * 64;
        let height = height.max(1);
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Le même format que l'écran : nos pipelines sont créés pour lui.
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[self.config.format.remove_srgb_suffix()],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let ui_view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format.remove_srgb_suffix()),
            ..Default::default()
        });
        let depth = create_depth_texture_view(&self.device, width, height);
        let stats = self.draw_scene(&view, &ui_view, Some(&depth), camera, [width, height], ui);

        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture readback"),
            size: (width * height * 4) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("capture copy"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);

        // Lire un tampon GPU est asynchrone : on demande la lecture, puis on attend
        // que le GPU ait fini (`poll`). Le résultat arrive par un petit canal.
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        receiver.recv()??;
        let mut rgba = slice.get_mapped_range()?.to_vec();
        buffer.unmap();
        // L'écran du Mac stocke souvent les pixels en BGRA : on remet dans l'ordre RGBA.
        if matches!(
            self.config.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        ) {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(Capture {
            width,
            height,
            rgba,
            stats,
        })
    }
}

fn create_depth_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> wgpu::TextureView {
    create_depth_texture_view(device, config.width, config.height)
}

fn create_depth_texture_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_hand_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hand instances"),
        size: (capacity * size_of::<HandInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cube instances"),
        size: (capacity * size_of::<CubeInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Dessine les chunks depuis l'arène : lie la page seulement quand elle change.
struct ChunkDraws<'a> {
    arena: &'a GeometryArena,
    origins: &'a OriginTable,
    page: Option<u32>,
}

impl<'a> ChunkDraws<'a> {
    fn new(arena: &'a GeometryArena, origins: &'a OriginTable) -> Self {
        Self {
            arena,
            origins,
            page: None,
        }
    }

    /// Début d'une série de dessins : la page et la table des origines sont à (re)lier,
    /// d'autres dessins ont pu changer les tampons entre-temps.
    fn begin(&mut self, pass: &mut wgpu::RenderPass<'_>) {
        self.page = None;
        pass.set_vertex_buffer(1, self.origins.buffer_ref().slice(..));
    }

    /// Dessine `count` indices du maillage, `skip` indices après le début de ses indices.
    fn draw(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        mesh: &GpuMesh,
        skip: u32,
        count: u32,
        stats: &mut RenderStats,
    ) {
        let slice = mesh.slice;
        if self.page != Some(slice.page) {
            let Some(page) = self.arena.page(slice.page) else {
                return;
            };
            pass.set_vertex_buffer(0, page.vertex_buffer.slice(..));
            // Indices en `u32` : un chunk peut dépasser les 65 536 sommets d'un `u16`.
            pass.set_index_buffer(page.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            self.page = Some(slice.page);
            stats.page_binds += 1;
        }
        let first = slice.first_index + skip;
        let base_vertex = slice.first_vertex as i32;
        stats.chunk_draws += 1;
        // L'origine du chunk est l'entrée `slot` de la table : `first_instance = slot`.
        pass.draw_indexed(first..first + count, base_vertex, mesh.slot..mesh.slot + 1);
    }
}

fn camera_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            // Le fragment shader des chunks lit aussi la caméra (pour le brouillard).
            // Oublier une étape ici est une erreur de validation à la création du pipeline.
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn block_texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("block textures"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

struct ChunkPipelines {
    opaque: wgpu::RenderPipeline,
    translucent: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    spin: SpinPipelines,
}

/// Les passes des chunks à partir du même source WGSL et des mêmes sommets.
fn create_chunk_pipelines(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    shadow_layout: &wgpu::BindGroupLayout,
    water_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    source: &str,
) -> ChunkPipelines {
    // Un sommet compact (voir `ColorVertex`) : position (u16), normale (i8 → -1..1),
    // couleur et lumière (u8 → 0..1), couche de texture. Le GPU convertit lui-même les
    // formats `Snorm` et `Unorm`.
    let layouts = [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<ColorVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Uint16x4, 1 => Snorm8x4, 2 => Unorm8x4, 3 => Unorm8x4, 4 => Uint32
            ],
        }),
        // L'origine du chunk, son lacet et la base des textures : une seule valeur pour tout
        // le maillage (une « instance »).
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<OriginEntry>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4],
        }),
    ];
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("chunk shader"),
        source: wgpu::ShaderSource::Wgsl(terrain_with_flame(source).into()),
    });
    let caster_groups = [Some(camera_layout), Some(texture_layout)];
    let groups = [
        Some(camera_layout),
        Some(texture_layout),
        Some(shadow_layout),
        Some(water_layout),
    ];
    let opaque = create_pipeline(device, &groups, format, &shader, &layouts, "chunks", false);
    // Même shader, mais avec mélange alpha et sans écriture de profondeur.
    let translucent = create_pipeline(
        device,
        &groups,
        format,
        &shader,
        &layouts,
        "translucent chunks",
        true,
    );
    let shadow = crate::sun_shadows::depth_pipeline(
        device,
        &caster_groups,
        &shader,
        "vs_sun_shadow",
        &layouts,
    );
    let spin = crate::spinners::pipelines(
        device,
        &groups,
        format,
        DEPTH_FORMAT,
        &terrain_with_flame(source),
    );
    ChunkPipelines {
        opaque,
        translucent,
        shadow,
        spin,
    }
}

/// Crée le tableau de textures (couche 0 blanche, puis `layers`) avec ses mipmaps.
fn create_texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    layers: &[Vec<u8>],
) -> wgpu::BindGroup {
    let side = layers
        .iter()
        .filter_map(|l| texture_side(l))
        .max()
        .unwrap_or(TEXTURE_SIZE);
    let mips = side.ilog2() + 1;
    let pixels = (side * side * 4) as usize;
    let white = vec![255u8; pixels];
    let all: Vec<&[u8]> = std::iter::once(white.as_slice())
        .chain(layers.iter().map(|l| l.as_slice()))
        .collect();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("block textures"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: all.len() as u32,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // sRGB : les PNG sont en sRGB, le GPU les reconvertit en linéaire à la lecture.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, data) in all.iter().enumerate() {
        // Une image de la mauvaise taille est remplacée par du blanc plutôt que de planter.
        let mut level: Vec<u8> = if data.len() == pixels {
            data.to_vec()
        } else {
            white.clone()
        };
        let mut size = side;
        for mip in 0..mips {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &level,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size * 4),
                    rows_per_image: Some(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
            level = downsample(&level, size);
            size /= 2;
        }
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let realistic = side == 128;
    let filter = if realistic {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("block sampler"),
        // `Repeat` : la texture se répète sur les grands quads du greedy.
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        // Le filtrage anisotrope garde le détail le long des surfaces vues de biais,
        // avec des mipmaps pour éviter le scintillement. Les autres packs gardent leurs pixels.
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: if realistic { 8 } else { 1 },
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("block textures"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

/// Le niveau de mipmap suivant : chaque pixel est la moyenne d'un carré de 2 × 2.
fn downsample(pixels: &[u8], size: u32) -> Vec<u8> {
    let half = (size / 2).max(1);
    let mut out = vec![0u8; (half * half * 4) as usize];
    // L'atlas est sRGB. Les texels transparents ne doivent pas noircir le feuillage.
    static LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    for y in 0..half {
        for x in 0..half {
            let mut rgb = [0.; 3];
            let mut alpha = 0u32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i =
                    (((2 * y + dy).min(size - 1) * size + (2 * x + dx).min(size - 1)) * 4) as usize;
                let weight = pixels[i + 3];
                alpha += u32::from(weight);
                for c in 0..3 {
                    rgb[c] += LINEAR[pixels[i + c] as usize] * f32::from(weight);
                }
            }
            let i = ((x + y * half) * 4) as usize;
            if alpha > 0 {
                for c in 0..3 {
                    let mean = rgb[c] / alpha as f32;
                    let hi = LINEAR.partition_point(|&v| v < mean).min(255);
                    let lo = hi.saturating_sub(1);
                    out[i + c] = if mean - LINEAR[lo] < LINEAR[hi] - mean {
                        lo
                    } else {
                        hi
                    } as u8;
                }
            }
            out[i + 3] = ((alpha + 2) / 4) as u8;
        }
    }
    out
}

fn create_pipeline(
    device: &wgpu::Device,
    bind_group_layouts: &[Option<&wgpu::BindGroupLayout>],
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    vertex_layouts: &[Option<wgpu::VertexBufferLayout<'_>>],
    label: &str,
    translucent: bool,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts,
        ..Default::default()
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: vertex_layouts,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                // Translucide : couleur finale = alpha × la nôtre + (1 - alpha) × celle derrière.
                blend: translucent.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            // On ne dessine pas les faces arrière : moitié moins de travail. Sauf pour le
            // translucide : sous l'eau, on doit voir la surface par en dessous.
            cull_mode: (!translucent).then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // Le translucide lit la profondeur (il est caché derrière un mur) mais ne
            // l'écrit pas : sinon une vitre cacherait l'eau derrière elle.
            depth_write_enabled: Some(!translucent),
            // Profondeur inversée : le plus proche a la plus grande valeur.
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod texture_pack_tests {
    use super::*;

    #[test]
    fn mipmaps_preserve_leaf_color_and_linear_light() {
        let green = [36, 146, 80, 255];
        let masked = [green, [0; 4], [0; 4], [0; 4]].concat();
        assert_eq!(downsample(&masked, 2), [36, 146, 80, 64]);
        let contrast = [[0, 0, 0, 255], [255; 4], [0, 0, 0, 255], [255; 4]].concat();
        assert_eq!(downsample(&contrast, 2), [188, 188, 188, 255]);
    }

    #[test]
    fn rgba_sizes_and_the_full_mip_chain_keep_the_128_pixel_image() {
        let mut data = [180, 90, 30, 255].repeat(128 * 128);
        assert_eq!(texture_side(&data), Some(128));
        for side in [128, 64, 32, 16, 8, 4, 2, 1] {
            assert_eq!(data.len(), side * side * 4);
            assert!(
                data.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [180, 90, 30, 255])
            );
            data = downsample(&data, side as u32);
        }
        assert_eq!(texture_side(&[0; 16384]), Some(64));
        assert_eq!(texture_side(&[0; 4096]), Some(32));
        assert_eq!(texture_side(&[0; 1024]), Some(16));
        assert_eq!(texture_side(&[0; 4]), None);
    }

    #[test]
    fn texture_packs_validate_the_sampler_and_mip_chain_without_a_gpu() {
        let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        check_texture_packs(&device, &queue);
    }

    #[test]
    #[ignore = "nécessite un adaptateur GPU pour vérifier les quatre résolutions"]
    fn gpu_texture_packs_upload_all_mips_and_can_return_to_16() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("adaptateur GPU");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("périphérique GPU");
        check_texture_packs(&device, &queue);
    }

    fn check_texture_packs(device: &wgpu::Device, queue: &wgpu::Queue) {
        let layout = block_texture_layout(device);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for side in [16, 32, 64, 128, 16] {
            let layers = vec![[120, 180, 90, 255].repeat(side * side); 3];
            let _binding = create_texture_bind_group(device, queue, &layout, &layers);
            queue.submit([]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(pollster::block_on(scope.pop()).is_none());
    }
}

#[cfg(test)]
mod shadow_pipeline_tests {
    use super::*;

    // Le backend de validation de wgpu contrôle l'interface du shader, les
    // formats et les groupes de ressources sur les machines sans adaptateur.
    #[test]
    fn terrain_and_depth_pipelines_share_the_resources_with_a_shadow_map() {
        let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let camera = camera_bind_layout(&device);
        let textures = block_texture_layout(&device);
        let layers = vec![[120, 180, 90, 255].repeat(128 * 128)];
        let packed_textures = create_texture_bind_group(&device, &queue, &textures, &layers);
        let mut shadow = crate::sun_shadows::SunShadows::new(&device);
        shadow.set_enabled(&device, true);
        let pipelines = create_chunk_pipelines(
            &device,
            &camera,
            &textures,
            &shadow.layout,
            &crate::water::WaterScene::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb).layout,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            CHUNK_SHADER_SOURCE,
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: shadow.view(0),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&pipelines.shadow);
            pass.set_bind_group(1, &packed_textures, &[]);
        }
        queue.submit([encoder.finish()]);
        assert!(pollster::block_on(scope.pop()).is_none());
    }
}
