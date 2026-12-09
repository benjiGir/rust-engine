//! Le maillage : transformer les blocs d'un chunk en triangles.
//!
//! Deux algorithmes :
//! - [`mesh_culled`] (« face culling ») : une face par côté de bloc visible.
//!   Les faces cachées entre deux blocs pleins disparaissent.
//! - [`mesh_greedy`] (« greedy meshing ») : on part des mêmes faces, puis on fusionne
//!   les faces voisines, coplanaires et **identiques** (même bloc, même lumière, même
//!   occlusion à chaque coin) en grands rectangles.
//!
//! Chaque sommet porte sa lumière, lissée :
//! - **lumière douce** : la moyenne des 4 cellules d'air qui touchent ce coin de la
//!   face, au lieu de la lumière d'une seule cellule (qui ferait des marches d'escalier) ;
//! - **occlusion ambiante** (AO) : un coin coincé contre des blocs reçoit moins de
//!   lumière diffuse. On compte les 3 blocs autour du coin (deux côtés et la diagonale),
//!   méthode décrite par Mikola Lysenko (« 0fps »).
//!
//! Les blocs translucides (eau, verre) vont dans une liste d'indices à part, dessinée
//! dans une seconde passe avec mélange alpha.
//!
//! Les positions sont en coordonnées monde : le renderer n'a pas besoin de savoir
//! où se trouve le chunk. Avec des coordonnées en f32, c'est précis jusqu'à
//! plusieurs centaines de milliers de blocs de l'origine, largement assez ici.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Vec3};

use crate::block::BlockId;
use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::registry::{BlockBox, BlockDef, BlockRegistry, RotationAxis, Shape, Tint};
use crate::world::World;

mod binary;
mod flames;
mod motion;
mod shaped;
mod shore;
mod tints;
mod vegetation;
mod warmth;

const SIZE: i32 = CHUNK_SIZE as i32;
/// La lumière moyenne d'un coin est gardée en entier, de 0 à 60 (4 × 15) :
/// assez fin pour être lisse, et comparable exactement pour le greedy.
const LIGHT_SCALE: f32 = 60.0;
/// La surface d'un fluide plein est un peu sous le haut du bloc (14/16).
const FLUID_SURFACE: f32 = 0.875;
/// Au-delà, l'eau prend sa teinte de pleine profondeur. Même unité dans le shader.
pub(crate) const WATER_DEPTH_LIMIT: i32 = 4;

/// Un sommet du maillage, compact : 24 octets au lieu de 56 en `f32`. À chaque image,
/// le GPU relit les sommets de tous les chunks dessinés (plusieurs millions) : moins
/// d'octets, c'est moins de mémoire lue, et c'est là que passe l'essentiel de son temps.
///
/// `#[repr(C)]` fixe l'ordre des champs en mémoire, le même que dans le shader.
/// `Pod` (« plain old data ») dit que ce n'est qu'une suite d'octets : le jeu peut
/// ainsi passer ces sommets au renderer sans les recopier (`bytemuck::cast_slice`).
/// Le shader décode chaque champ (le GPU convertit lui-même les `u8` en 0..1).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct MeshVertex {
    /// Position dans le chunk, en 1/1024 de bloc à partir de -8 (voir
    /// [`MeshVertex::local_position`]) : les coins entiers restent exacts, donc pas de
    /// fente entre deux faces voisines. Le 4e nombre est le pivot d'un bloc animé ou
    /// la couche du masque de teinte d'une face herbeuse, ou les UV d'une plante 64.
    pub position: [u16; 4],
    /// Normale, de -127 à 127 par axe ; w : vitesse de rotation × 8 (rad/s).
    pub normal: [i8; 4],
    /// Couleur du bloc et opacité (alpha), de 0 à 255. Pour une flamme de torche,
    /// les trois premiers octets contiennent les UV du panneau et la phase.
    pub color: [u8; 4],
    /// Lumière du ciel, lumière des blocs et occlusion ambiante, de 0 à 255 ; w :
    /// axe de rotation (0 : X, 1 : Y, 2 : Z), profondeur de l'eau ou prise au vent d'une plante.
    pub light: [u8; 4],
    /// Couche de la texture (0 = pas de texture) dans les 16 bits du bas, et des
    /// drapeaux au-dessus ([`FLAG_CUTOUT`], [`FLAG_SWAY`]). Les coordonnées de texture,
    /// elles, sont calculées dans le shader à partir de la position : la texture se
    /// répète toute seule sur un quad fusionné par le greedy.
    pub texture: u32,
}

/// Les positions des sommets : `(locale + POSITION_BIAS) × POSITION_SCALE`. De -8 à
/// 56 blocs autour de l'origine du chunk (32 blocs), au 1/1024.
pub const POSITION_SCALE: f32 = 1024.0;
pub const POSITION_BIAS: f32 = 8.0;

impl MeshVertex {
    /// Un sommet à la position `local` (relative à l'origine du chunk).
    pub fn new(
        local: Vec3,
        normal: [f32; 3],
        color: [f32; 4],
        light: [f32; 3],
        texture: u32,
    ) -> Self {
        let position = local.to_array().map(|c| {
            ((c + POSITION_BIAS) * POSITION_SCALE)
                .round()
                .clamp(0.0, f32::from(u16::MAX)) as u16
        });
        let unorm = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        let snorm = |x: f32| (x.clamp(-1.0, 1.0) * 127.0).round() as i8;
        Self {
            position: [position[0], position[1], position[2], 0],
            normal: [snorm(normal[0]), snorm(normal[1]), snorm(normal[2]), 0],
            color: color.map(unorm),
            light: [unorm(light[0]), unorm(light[1]), unorm(light[2]), 0],
            texture,
        }
    }

    /// La position relative à l'origine du chunk, comme le shader la décode.
    pub fn local_position(&self) -> Vec3 {
        Vec3::new(
            f32::from(self.position[0]),
            f32::from(self.position[1]),
            f32::from(self.position[2]),
        ) / POSITION_SCALE
            - Vec3::splat(POSITION_BIAS)
    }

    pub fn normal(&self) -> Vec3 {
        Vec3::new(
            f32::from(self.normal[0]),
            f32::from(self.normal[1]),
            f32::from(self.normal[2]),
        ) / 127.0
    }

    /// Lumière du ciel, des blocs, et occlusion ambiante, de 0 à 1.
    pub fn light(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| f32::from(self.light[i]) / 255.0)
    }
}

pub(crate) fn water_depth_byte(depth: f32) -> u8 {
    ((depth / WATER_DEPTH_LIMIT as f32).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Les pixels transparents de la texture sont jetés (`discard`) : feuilles, plantes.
pub const FLAG_CUTOUT: u32 = 1 << 16;
/// Le sommet se balance au vent.
pub const FLAG_SWAY: u32 = 1 << 17;
/// Les pixels transparents de la texture sont remplis d'un vert sombre : une feuille au
/// cœur du feuillage, dessinée opaque (culling des feuilles).
pub const FLAG_FILLED: u32 = 1 << 18;
/// Le haut d'une plante (herbe, fleur, culture) : il plie au vent bien plus qu'une feuille.
pub const FLAG_PLANT: u32 = 1 << 30;
/// UV explicites et prise au vent par sommet pour la végétation détaillée.
const FLAG_PLANT_UV: u32 = 1 << 31;
/// Une plante sous l'eau (algue) : un courant la fait onduler, pas le vent. C'est le bit de la
/// porte ouverte, que le shader ne lit qu'avec [`FLAG_MODEL_UV`] : une plante n'a jamais les deux.
pub const FLAG_AQUATIC: u32 = FLAG_DOOR_OPEN;
/// Rotation d'une boîte autour du centre de son bloc (métadonnées dans les w inutilisés).
pub const FLAG_ROTATE: u32 = 1 << 19;
/// Flammes dans la bouche du four, seulement pendant la combustion.
pub const FLAG_FURNACE_FIRE: u32 = 1 << 20;
/// Variation continue de l'herbe à l'échelle du terrain, indépendante des blocs.
pub const FLAG_GROUND: u32 = 1 << 21;
/// Une eau libre (translucide, sans lumière propre) : le shader l'anime (vagues, reflets).
pub const FLAG_WATER: u32 = 1 << 22;
/// Matériau lave : combinaison réservée, les 16 bits de drapeaux étant occupés.
/// Un four n'est jamais liquide ; cette combinaison ne peut donc pas se produire ailleurs.
pub const FLAG_LAVA: u32 = FLAG_WATER | FLAG_FURNACE_FIRE;
/// Le décalage des deux bits qui font tourner la texture de quarts de tour (les rails : un seul
/// dessin pour les quatre orientations).
pub const FLAG_TURN_SHIFT: u32 = 23;
/// Les deux bits de rotation s'appliquent au repère 3D du modèle, avant projection des UV.
pub const FLAG_MODEL_UV: u32 = 1 << 25;
/// Correction de la largeur du montant dans les UV d'un battant ouvert.
pub const FLAG_DOOR_OPEN: u32 = 1 << 26;
/// Pièce mobile du couvercle d'un coffre.
pub const FLAG_CHEST_LID: u32 = 1 << 27;
/// Panneau émissif de la flamme, ignoré dans la carte d'ombres.
const FLAG_TORCH_FLAME: u32 = 1 << 28;
/// Bois de la torche, dont les fissures orange restent visibles dans le noir.
const FLAG_TORCH_WOOD: u32 = 1 << 29;
/// Les bits de la couche de texture dans [`MeshVertex::texture`].
pub const TEXTURE_MASK: u32 = 0xFFFF;

/// Le maillage d'un chunk : 4 sommets et 6 indices (2 triangles) par quad.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ChunkMesh {
    pub vertices: Vec<MeshVertex>,
    /// Les triangles opaques.
    pub indices: Vec<u32>,
    /// Les triangles translucides (eau, verre), dans les mêmes sommets.
    pub translucent_indices: Vec<u32>,
    /// Les faces du chunk reliées par l'air, pour le culling des grottes.
    pub visibility: crate::FaceConnections,
    /// L'origine du chunk dans le monde (en blocs) : les sommets lui sont relatifs.
    pub origin: IVec3,
    /// Les pièces tournantes du chunk, dont les boîtes ne sont pas dans les sommets (voir
    /// [`Neighbourhood::with_spinning`]).
    pub spinners: Vec<crate::Spinner>,
}

impl ChunkMesh {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty() && self.translucent_indices.is_empty()
    }

    /// Ce que le GPU recevra pour ce maillage, en octets (sommets et indices) : l'unité du budget
    /// de transfert (voir `streaming/transfer.rs`).
    pub fn byte_size(&self) -> usize {
        self.vertices.len() * std::mem::size_of::<MeshVertex>()
            + (self.indices.len() + self.translucent_indices.len()) * std::mem::size_of::<u32>()
    }

    pub fn quad_count(&self) -> usize {
        self.triangle_count() / 2
    }

    pub fn triangle_count(&self) -> usize {
        (self.indices.len() + self.translucent_indices.len()) / 3
    }

    /// La position d'un sommet dans le monde.
    pub fn world_position(&self, vertex: &MeshVertex) -> Vec3 {
        self.origin.as_vec3() + vertex.local_position()
    }

    /// Ajoute un sommet donné en position monde.
    fn push_vertex(
        &mut self,
        world: Vec3,
        normal: [f32; 3],
        color: [f32; 4],
        light: [f32; 3],
        texture: u32,
    ) {
        let local = world - self.origin.as_vec3();
        self.vertices
            .push(MeshVertex::new(local, normal, color, light, texture));
    }

    /// La boîte englobante des sommets (min, max), ou `None` si le maillage est vide.
    /// Plus serrée que le chunk entier : idéal pour le frustum culling.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        // `fold` réduit l'itérateur à une seule valeur, ici la paire (min, max).
        self.vertices
            .iter()
            .map(|v| {
                let p = self.world_position(v);
                if v.texture & FLAG_CHEST_LID != 0 {
                    return (
                        p - Vec3::new(0.25, 0.25, 0.25),
                        p + Vec3::new(0.25, 1.0, 0.25),
                    );
                }
                if v.texture & FLAG_ROTATE == 0 {
                    return (p, p);
                }
                // L'orbite entière, pour qu'un engrenage ne disparaisse pas en tournant
                // au bord de l'écran. Même codage du pivot que dans le shader.
                let index = usize::from(v.position[3]);
                let pivot = self.origin.as_vec3()
                    + Vec3::new(
                        (index % CHUNK_SIZE) as f32,
                        (index / (CHUNK_SIZE * CHUNK_SIZE)) as f32,
                        ((index / CHUNK_SIZE) % CHUNK_SIZE) as f32,
                    )
                    + Vec3::splat(0.5);
                let axis = usize::from(v.light[3]);
                let mut radial = p - pivot;
                radial[axis] = 0.0;
                let mut radius = Vec3::splat(radial.length());
                radius[axis] = 0.0;
                let mut center = pivot;
                center[axis] = p[axis];
                (center - radius, center + radius)
            })
            .fold(None, |acc: Option<(Vec3, Vec3)>, (lo, hi)| match acc {
                None => Some((lo, hi)),
                Some((min, max)) => Some((min.min(lo), max.max(hi))),
            })
    }

    /// Ajoute un rectangle sur la face `face` d'une boîte de blocs.
    ///
    /// `axis` est l'axe de la normale (0 = x, 1 = y, 2 = z) ; les deux autres axes,
    /// `u` et `v`, sont pris dans l'ordre circulaire x → y → z → x. Ce choix garantit
    /// `e_u × e_v = e_axis` : les coins p0, p1, p2, p3 tournent alors dans le sens
    /// anti-horaire vu depuis +axis. Pour une face négative, on inverse l'ordre.
    ///
    /// `look.corners` est indexé par coin de la face : 0 = (-u, -v), 1 = (+u, -v),
    /// 2 = (+u, +v), 3 = (-u, +v).
    fn push_quad(&mut self, face: Face, corner: IVec3, size: (i32, i32), look: FaceLook) {
        let (u, v) = face.tangents();
        let p0 = corner.as_vec3();
        let du = (u * size.0).as_vec3();
        let dv = (v * size.1).as_vec3();
        let (positions, order) = if face.positive {
            ([p0, p0 + du, p0 + du + dv, p0 + dv], [0, 1, 2, 3])
        } else {
            ([p0, p0 + dv, p0 + du + dv, p0 + du], [0, 3, 2, 1])
        };
        let corners = order.map(|c| look.corners[c]);
        let drops = order.map(|c| look.drops[c]);

        let base = self.vertices.len() as u32;
        let mut normal = face.normal().as_vec3().to_array();
        // Le dessus d'une eau libre : la normale suit la pente de la surface (la différence des
        // hauteurs des coins). Le shader en tire le sens et la vitesse du courant.
        if face.axis == 1 && face.positive && look.flags & FLAG_WATER != 0 {
            let lowered: Vec<Vec3> = positions
                .iter()
                .zip(drops)
                .map(|(p, d)| *p - Vec3::Y * (d as f32 / 255.0))
                .collect();
            let tilt = (lowered[1] - lowered[0]).cross(lowered[2] - lowered[0]);
            // Un lac de lave versé à la main garde de petites bosses : ce n'est pas un courant.
            let rest = look.flags & FLAG_LAVA == FLAG_LAVA && shore::resting(drops);
            if tilt.y > 1e-4 && !rest {
                normal = tilt.normalize().to_array();
            }
        }
        let depths = order.map(|c| look.water_depth[c]);
        // L'eau et la lave (qui porte aussi ce drapeau).
        let fluid = look.flags & FLAG_WATER != 0;
        for ((((position, corner), drop), depth), source) in positions
            .into_iter()
            .zip(corners)
            .zip(drops)
            .zip(depths)
            .zip(order)
        {
            // La surface d'un fluide : le coin descend selon la quantité.
            let position = position - Vec3::Y * (drop as f32 / 255.0);
            self.push_vertex(
                position,
                normal,
                look.color,
                [
                    corner.sky as f32 / LIGHT_SCALE,
                    corner.block as f32 / LIGHT_SCALE,
                    corner.ao as f32 / 3.0,
                ],
                look.texture | look.flags,
            );
            let vertex = self.vertices.last_mut().expect("sommet ajouté");
            vertex.light[3] = depth;
            vertex.normal[3] = look.shore[source] as i8;
            // Pour un fluide, ce champ dit au shader si la houle (ou le bombement de la lave)
            // soulève le sommet (bit 0), de combien il est sous le sommet d'une chute (bits 1 à 7)
            // et d'où il part quand la quantité vient de changer (octet haut).
            vertex.position[3] = if fluid {
                u16::from(look.swell >> source & 1)
                    | u16::from(look.descent[source]) << 1
                    | u16::from(look.motion[source] as u8) << 8
            } else {
                look.side_tint
            };
        }
        // Un quad se coupe en deux triangles par une diagonale. Si l'éclairage varie
        // d'un coin à l'autre, le choix de la diagonale se voit : on coupe selon la
        // diagonale dont les coins sont les plus clairs, sinon l'AO dessine des
        // traînées en biais (« anisotropie »).
        let brightness = corners.map(|c| c.brightness());
        let triangles = if brightness[0] + brightness[2] >= brightness[1] + brightness[3] {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 1, 3, 1, 2, 3]
        };
        let list = if look.translucent {
            &mut self.translucent_indices
        } else {
            &mut self.indices
        };
        list.extend(triangles.map(|i| base + i));
    }
}

/// Une des 6 directions de face : un axe et un sens.
#[derive(Debug, Clone, Copy)]
struct Face {
    axis: usize,
    positive: bool,
}

impl Face {
    /// Les 6 faces, dans l'ordre +x, -x, +y, -y, +z, -z.
    const ALL: [Face; 6] = [
        Face::new(0, true),
        Face::new(0, false),
        Face::new(1, true),
        Face::new(1, false),
        Face::new(2, true),
        Face::new(2, false),
    ];

    const fn new(axis: usize, positive: bool) -> Self {
        Self { axis, positive }
    }

    /// La face dont la normale (alignée sur un axe) est `n`.
    fn of_normal(n: Vec3) -> Face {
        let axis = (0..3)
            .max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs()))
            .unwrap_or(1);
        Face::new(axis, n[axis] > 0.0)
    }

    fn normal(self) -> IVec3 {
        let mut n = IVec3::ZERO;
        n[self.axis] = if self.positive { 1 } else { -1 };
        n
    }

    fn tangents(self) -> (IVec3, IVec3) {
        let mut u = IVec3::ZERO;
        let mut v = IVec3::ZERO;
        u[(self.axis + 1) % 3] = 1;
        v[(self.axis + 2) % 3] = 1;
        (u, v)
    }
}

/// L'éclairage d'un coin de face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CornerLight {
    /// Lumière moyenne, de 0 à 60 (voir [`LIGHT_SCALE`]).
    sky: u8,
    block: u8,
    /// Occlusion ambiante : 3 = coin dégagé, 0 = coin enfermé.
    ao: u8,
}

impl CornerLight {
    fn brightness(self) -> u32 {
        self.ao as u32 * 128 + self.sky.max(self.block) as u32
    }
}

/// Tout ce qui décide de l'apparence d'une face. Deux faces voisines ne sont
/// fusionnées par le greedy que si elles sont identiques sur tous ces points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FaceLook {
    block: BlockId,
    color: [f32; 4],
    texture: u32,
    side_tint: u16,
    flags: u32,
    translucent: bool,
    corners: [CornerLight; 4],
    /// Pour un fluide : de combien chaque coin du haut descend sous le haut du bloc, en
    /// 255e de bloc (0 : rien). La surface suit la quantité de fluide.
    drops: [u8; 4],
    /// Profondeur optique de l'eau, moyennée aux coins pour raccorder les cellules ; pour la lave,
    /// à quel point chaque coin du dessus est un front qui fige.
    water_depth: [u8; 4],
    /// Un bit par coin du dessus d'une eau que la houle peut soulever. Une telle face n'est pas
    /// fusionnée : il faut un sommet par bloc pour dessiner les vagues.
    swell: u8,
    /// D'où part chaque coin du haut d'une eau qui vient de changer, en 127e de bloc au-dessus
    /// de sa hauteur actuelle (voir `mesh/motion.rs`). Une telle face n'est pas fusionnée.
    motion: [i8; 4],
    /// À chaque coin, de 0 à 127. Pour l'eau : la proximité d'une berge (dessus) ou du pied d'une
    /// chute (côtés), voir `mesh/shore.rs` ; pour la lave : la proximité d'une berge ; pour les
    /// autres blocs : la lueur de la lave voisine, voir `mesh/warmth.rs`.
    shore: [u8; 4],
    /// De combien chaque coin du côté d'une chute est sous son sommet, en 8e de bloc.
    descent: [u8; 4],
}

impl FaceLook {
    /// Peut-on réunir cette face à ses voisines identiques ? Pas si l'eau y a besoin d'un
    /// sommet par bloc : la houle, un glissement, ou une valeur qui change d'un coin à l'autre.
    fn merges(&self) -> bool {
        self.swell == 0
            && self.motion == [0; 4]
            && self.shore == [self.shore[0]; 4]
            && self.descent == [0; 4]
            && (self.flags & FLAG_LAVA != FLAG_LAVA || self.water_depth == [self.water_depth[0]; 4])
    }
}

/// Un chunk et ses 26 voisins : tout ce qu'il faut pour le mailler.
///
/// Pour savoir si une face au bord du chunk est cachée, il faut regarder le bloc
/// dans le chunk d'à côté ; pour la lumière douce et l'AO d'un coin, il faut même les
/// chunks en diagonale. On récupère les voisins une fois pour toutes plutôt que
/// d'interroger la `HashMap` du monde pour chaque bloc du bord.
///
/// La struct possède des `Arc<Chunk>` au lieu d'emprunter le monde (`&World`) :
/// elle ne dépend donc d'aucune durée de vie et on peut la déplacer (« move »)
/// vers un thread de fond. Le monde, lui, reste sur le thread principal.
#[derive(Debug, Clone)]
pub struct Neighbourhood {
    position: IVec3,
    /// 3 × 3 × 3 chunks, le chunk maillé au centre (indice 13). `None` : chunk d'air.
    chunks: [Option<Arc<Chunk>>; 27],
    /// Pour savoir quels blocs sont transparents, et leur couleur.
    registry: Arc<BlockRegistry>,
    /// Les teintes de l'herbe, du feuillage et de l'eau de chaque colonne du chunk central
    /// (x + 32 z), déjà fondues (voir [`tints`]). Vides si les biomes sont inconnus.
    grass_tint: Vec<[f32; 3]>,
    foliage_tint: Vec<[f32; 3]>,
    water_tint: Vec<[f32; 3]>,
    /// Retirer les faces de feuilles enfouies (voir [`Neighbourhood::visible_face`]).
    leaf_culling: bool,
    /// Laisser de côté les boîtes qui tournent et noter leurs pièces dans le maillage.
    spinning: bool,
    rail_instruments: bool,
    animated_models: Option<Arc<std::collections::HashSet<IVec3>>>,
    trails: Option<Box<[Option<Arc<crate::fluids::trail::FluidTrail>>; 27]>>,
    /// La proximité de la lave, calculée au premier besoin (voir `mesh/warmth.rs`).
    warmth: std::sync::OnceLock<Option<Box<[u8]>>>,
    /// La plus basse couche de chunks du monde : en dessous, un chunk absent est le vide noir.
    bottom: i32,
}

impl Neighbourhood {
    fn entity(&self, p: IVec3) -> Option<&crate::BlockEntity> {
        let offset = p.div_euclid(IVec3::splat(SIZE));
        let q = p.rem_euclid(IVec3::splat(SIZE));
        self.chunks[index_of(offset)].as_ref()?.block_entity(
            q.x as usize,
            q.y as usize,
            q.z as usize,
        )
    }

    /// Prend des copies des `Arc` du chunk et de ses voisins (aucun bloc n'est copié).
    /// `None` si le chunk lui-même n'existe pas.
    pub fn from_world(world: &World, chunk_pos: IVec3) -> Option<Self> {
        world.chunk(chunk_pos)?;
        // `from_fn` construit le tableau en appelant la closure pour chaque indice.
        let chunks: [Option<Arc<Chunk>>; 27] =
            std::array::from_fn(|i| world.chunk_arc(chunk_pos + offset_of(i)));
        let [grass_tint, foliage_tint, water_tint] = match (world.biomes(), &chunks[13]) {
            (Some(biomes), Some(center)) if center.biome(0, 0).is_some() => {
                tints::tints(biomes, &chunks)
            }
            _ => [Vec::new(), Vec::new(), Vec::new()],
        };
        Some(Self {
            position: chunk_pos,
            chunks,
            registry: world.registry().clone(),
            grass_tint,
            foliage_tint,
            water_tint,
            leaf_culling: true,
            spinning: false,
            rail_instruments: false,
            animated_models: None,
            trails: None,
            warmth: Default::default(),
            bottom: world.vertical().start,
        })
    }

    /// Garder (`false`) ou retirer (`true`, par défaut) les faces de feuilles enfouies.
    pub fn with_leaf_culling(mut self, leaf_culling: bool) -> Self {
        self.leaf_culling = leaf_culling;
        self
    }

    /// Les pièces de rotation animées (`false` par défaut : tout reste dans le maillage, comme
    /// sur une structure mobile, dont les pièces ne tournent pas).
    pub fn with_spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }

    /// Les commandes ferroviaires de la structure sont dessinées par le client.
    pub fn with_rail_instruments(mut self) -> Self {
        self.rail_instruments = true;
        self
    }

    /// Ces modèles en coordonnées de la structure sont dessinés par le client en instances.
    pub fn without_animated_models(mut self, cells: Arc<std::collections::HashSet<IVec3>>) -> Self {
        self.animated_models = Some(cells);
        self
    }

    /// La hauteur de la surface d'un fluide dans la cellule `p` (de 0 à 1), `None` si ce
    /// n'est pas ce fluide. Une cellule recouverte du même fluide est pleine jusqu'en haut.
    fn fluid_height(&self, fluid: BlockId, p: IVec3) -> Option<f32> {
        if self.get(p) != fluid {
            return None;
        }
        if self.get(p + IVec3::Y) == fluid {
            return Some(1.0);
        }
        let offset = p.div_euclid(IVec3::splat(SIZE));
        let amount = self.chunks[index_of(offset)].as_ref().and_then(|c| {
            let q = p.rem_euclid(IVec3::splat(SIZE));
            c.fluid_amount(q.x as usize, q.y as usize, q.z as usize)
        });
        // Un réservoir (pas de quantité) est plein ; la surface est un peu sous le haut
        // du bloc, comme une eau calme.
        let level = amount.map_or(1.0, |a| {
            (a as f32 / crate::fluids::sim::FULL as f32).min(1.0)
        });
        Some(level * FLUID_SURFACE)
    }

    /// La hauteur d'un coin de surface : le coin (cx, cz) est partagé par quatre cellules
    /// à l'altitude `y` ; on fait la moyenne de celles qui contiennent ce fluide ou de
    /// l'air (l'air tire le bord vers le bas, comme une cascade qui déborde). Si une des
    /// quatre est recouverte de fluide, le coin est tout en haut.
    fn corner_height(&self, fluid: BlockId, y: i32, cx: i32, cz: i32) -> f32 {
        self.corner_average(y, cx, cz, |cell| self.fluid_height(fluid, cell))
    }

    fn corner_average(
        &self,
        y: i32,
        cx: i32,
        cz: i32,
        height: impl Fn(IVec3) -> Option<f32>,
    ) -> f32 {
        let (mut sum, mut count) = (0.0, 0.0);
        for (dx, dz) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let cell = IVec3::new(cx + dx, y, cz + dz);
            match height(cell) {
                Some(h) if h >= 1.0 => return 1.0,
                Some(h) => {
                    sum += h;
                    count += 1.0;
                }
                None => {
                    let block = self.get(cell);
                    if block.is_air() || !self.registry.is_solid(block) {
                        count += 1.0;
                    }
                }
            }
        }
        if count == 0.0 {
            FLUID_SURFACE
        } else {
            sum / count
        }
    }

    /// Le coin est-il en pleine eau calme : quatre cellules pleines autour de lui, à l'air libre ?
    /// Une rive, une chute, un nénuphar ou une eau qui coule le retiennent, pour que la surface
    /// ne se décolle de rien.
    fn open_water_corner(&self, fluid: BlockId, corner: IVec3) -> bool {
        [(-1, -1), (0, -1), (-1, 0), (0, 0)]
            .into_iter()
            .all(|(dx, dz)| {
                let cell = corner + IVec3::new(dx, 0, dz);
                self.get(cell + IVec3::Y).is_air()
                    && self.fluid_height(fluid, cell) == Some(FLUID_SURFACE)
            })
    }

    fn corner_water_depth(&self, corner: IVec3) -> f32 {
        let mut sum = 0.0;
        for (dx, dz) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let surface = corner + IVec3::new(dx, 0, dz);
            for depth in 0..=WATER_DEPTH_LIMIT {
                let block = self.get(surface - IVec3::Y * depth);
                let def = self.registry.def(block);
                if !def.liquid || depth == WATER_DEPTH_LIMIT {
                    // L'air au bord d'un ruisseau est à profondeur nulle. Une chute sans
                    // fond solide à cette hauteur garde une colonne optiquement profonde.
                    sum += if depth > 0 && !def.solid {
                        WATER_DEPTH_LIMIT
                    } else {
                        depth
                    } as f32;
                    break;
                }
            }
        }
        sum * 0.25
    }

    /// La teinte (un multiplicateur de couleur) de la colonne (x, z) du chunk central.
    fn tint(&self, tint: Tint, x: i32, z: i32) -> [f32; 3] {
        let table = match tint {
            Tint::None => return [1.0; 3],
            Tint::Grass => &self.grass_tint,
            Tint::Foliage => &self.foliage_tint,
            Tint::Water => &self.water_tint,
        };
        let i = (x.clamp(0, SIZE - 1) + z.clamp(0, SIZE - 1) * SIZE) as usize;
        table.get(i).copied().unwrap_or([1.0; 3])
    }

    pub fn position(&self) -> IVec3 {
        self.position
    }

    /// Le bloc et la lumière (ciel, blocs) en coordonnées locales, de -1 à 32 sur chaque axe.
    #[inline]
    fn cell(&self, p: IVec3) -> (BlockId, u8, u8) {
        let offset = p.div_euclid(IVec3::splat(SIZE));
        match &self.chunks[index_of(offset)] {
            Some(chunk) => {
                let q = p.rem_euclid(IVec3::splat(SIZE));
                let (x, y, z) = (q.x as usize, q.y as usize, q.z as usize);
                (
                    chunk.get(x, y, z),
                    chunk.sky_light(x, y, z),
                    chunk.block_light(x, y, z),
                )
            }
            // Un chunk absent est de l'air en plein ciel ; sous le monde, il fait noir.
            None if self.position.y + offset.y < self.bottom => (BlockId::AIR, 0, 0),
            None => (BlockId::AIR, 15, 0),
        }
    }

    #[inline]
    fn get(&self, p: IVec3) -> BlockId {
        // Cas le plus fréquent d'abord : le bloc est dans le chunk central.
        // `cmpge` / `cmplt` comparent les 3 composantes d'un coup.
        if p.cmpge(IVec3::ZERO).all()
            && p.cmplt(IVec3::splat(SIZE)).all()
            && let Some(center) = &self.chunks[13]
        {
            return center.get(p.x as usize, p.y as usize, p.z as usize);
        }
        self.cell(p).0
    }

    /// Un bloc qui fait de l'ombre aux coins voisins (pour l'AO) et cache la lumière.
    #[inline]
    fn occludes(&self, block: BlockId) -> bool {
        !self.registry.is_transparent(block)
    }

    /// Le bloc à `p`, si sa face `face` doit être dessinée : le bloc n'est pas de l'air
    /// et son voisin de ce côté est transparent (de l'air, ou un bloc transparent
    /// d'un autre type : entre deux blocs d'eau ou de verre identiques, pas de face).
    ///
    /// Exceptions : les plantes (formes autres que le cube) n'ont pas de faces de cube ;
    /// deux feuilles côte à côte gardent leurs faces (on voit à travers leurs trous),
    /// sauf au cœur du feuillage (culling des feuilles) ; deux liquides côte à côte (l'eau
    /// et des algues) n'en ont pas entre eux ; un bloc translucide (glace, verre) n'a pas de
    /// face contre un liquide, dont la surface est déjà dessinée.
    #[inline]
    fn visible_face(&self, p: IVec3, face: Face) -> Option<BlockId> {
        let block = self.get(p);
        if block.is_air() {
            return None;
        }
        let def = self.registry.def(block);
        if def.shape != Shape::Cube {
            return None;
        }
        let neighbour = self.get(p + face.normal());
        if neighbour.is_air() {
            return Some(block);
        }
        let other = self.registry.def(neighbour);
        if def.liquid && other.liquid {
            return None;
        }
        // Le dessous de la glace sur l'eau : les faces translucides ne s'écrivent pas dans la
        // profondeur, l'ordre de dessin décide de la couleur. Dans un chunk, chaque colonne
        // pose le dessus de la glace puis son dessous (plus sombre, éclairé par l'eau) : le
        // dessous passait par-dessus. D'un chunk à l'autre l'ordre s'inverse, et la banquise se
        // couvrait d'un quadrillage de bandes claires le long des bordures de chunks.
        if other.liquid && self.registry.is_translucent(block) {
            return None;
        }
        // Culling des feuilles : une feuille entourée de feuilles (ou de blocs pleins) est
        // dessinée opaque (voir `enclosed_leaf`) : une face contre elle ne se voit plus.
        if self.enclosed_leaf(p + face.normal()) {
            return None;
        }
        // Un liquide ne cache jamais la face d'un autre bloc, même opaque (la lave) : sa surface est
        // un peu sous le haut du bloc, on voit les parois entre les deux.
        let visible = (other.transparent || other.liquid) && (neighbour != block || def.cutout);
        visible.then_some(block)
    }

    /// Une feuille au cœur du feuillage : ses 6 voisins sont des feuilles ou des blocs
    /// pleins. Elle est alors dessinée opaque (ses pixels transparents remplis, voir
    /// [`FLAG_FILLED`]) : on ne voit rien derrière elle, et les faces contre elle sont
    /// retirées. À travers les trous des feuilles du bord, on voit donc un feuillage
    /// dense, jamais le ciel. (Retirer seulement les faces entre feuilles laissait voir le
    /// ciel : les trous des textures s'alignent d'une couche à l'autre.)
    fn enclosed_leaf(&self, p: IVec3) -> bool {
        if !self.leaf_culling || !is_leaf(self.registry.def(self.get(p))) {
            return false;
        }
        Face::ALL.iter().all(|face| {
            let neighbour = self.get(p + face.normal());
            let def = self.registry.def(neighbour);
            !neighbour.is_air() && ((!def.transparent && !def.liquid) || is_leaf(def))
        })
    }

    /// L'apparence de la face `face` du bloc `block` en `p`.
    fn face_look(&self, p: IVec3, face: Face, block: BlockId) -> FaceLook {
        let (u, v) = face.tangents();
        let front = p + face.normal();
        let def = self.registry.def(block);
        let corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(su, sv)| {
            // La cellule devant la face, ses deux voisines de côté et la diagonale.
            let cells = [
                front,
                front + u * su,
                front + v * sv,
                front + u * su + v * sv,
            ]
            .map(|c| self.cell(c));
            let side1 = self.occludes(cells[1].0);
            let side2 = self.occludes(cells[2].0);
            let diagonal = self.occludes(cells[3].0);
            // Coincé entre deux côtés pleins : le coin est complètement dans l'ombre,
            // même si la diagonale est vide (la lumière ne peut pas y passer).
            let ao = if side1 && side2 {
                0
            } else {
                3 - (side1 as u8 + side2 as u8 + diagonal as u8)
            };
            // Lumière douce : la moyenne des cellules qui laissent passer la lumière.
            let mut sky = 0u32;
            let mut blk = 0u32;
            let mut count = 0u32;
            for (k, &(id, s, b)) in cells.iter().enumerate() {
                let hidden = k == 3 && side1 && side2;
                if k == 0 || (!self.occludes(id) && !hidden) {
                    sky += s as u32;
                    blk += b as u32;
                    count += 1;
                }
            }
            // Moyenne arrondie, sur l'échelle 0..60 (4 × la lumière).
            let average = |sum: u32| ((sum * 4 + count / 2) / count) as u8;
            CornerLight {
                sky: average(sky),
                block: average(blk),
                ao,
            }
        });
        // Dessus, côtés ou dessous.
        let texture = def.face_texture(face.axis, face.positive);
        // Une face texturée prend les couleurs de sa texture : la couleur du registre ne
        // sert plus que de repli pour les blocs sans texture.
        let rgb = if texture == 0 { def.color } else { [1.0; 3] };
        let (tint_kind, side_tint) = face_tint(def, face);
        let tint = self.tint(tint_kind, p.x, p.z);
        // Un fluide : la hauteur de chaque coin du haut, moyenne des cellules qui le
        // partagent (pas de marche ni de trou entre deux cellules voisines).
        let mut motion = [0; 4];
        let drops = if def.liquid {
            std::array::from_fn(|i| {
                let (su, sv) = [(-1, -1), (1, -1), (1, 1), (-1, 1)][i];
                let mut vertex = if face.positive {
                    face.normal()
                } else {
                    IVec3::ZERO
                };
                if su > 0 {
                    vertex += u;
                }
                if sv > 0 {
                    vertex += v;
                }
                if vertex.y == 1 {
                    let (cx, cz) = (p.x + vertex.x, p.z + vertex.z);
                    motion[i] = self.corner_motion(block, p.y, cx, cz);
                    let height = self.corner_height(block, p.y, cx, cz);
                    ((1.0 - height) * 255.0).round() as u8
                } else {
                    0
                }
            })
        } else {
            [0; 4]
        };
        let flags = block_flags(def);
        let water_depth = if flags & FLAG_LAVA == FLAG_LAVA && face.axis == 1 && face.positive {
            // La lave n'a pas de profondeur à voir : ce champ dit où elle fige (son front).
            [IVec3::ZERO, u, u + v, v].map(|o| self.lava_front(block, p.y, p.x + o.x, p.z + o.z))
        } else if flags & FLAG_LAVA != FLAG_WATER {
            [0; 4]
        } else if face.axis == 1 && face.positive {
            let offsets = [IVec3::ZERO, u, u + v, v];
            std::array::from_fn(|i| {
                water_depth_byte(
                    self.corner_water_depth(p + offsets[i]) - f32::from(drops[i]) / 255.0,
                )
            })
        } else {
            [255; 4]
        };
        let swell = if flags & FLAG_WATER != 0 && face.axis == 1 && face.positive {
            [IVec3::ZERO, u, u + v, v]
                .iter()
                .enumerate()
                .filter(|&(_, &offset)| self.open_water_corner(block, p + offset))
                .fold(0, |bits, (corner, _)| bits | 1 << corner)
        } else {
            0
        };
        let (shore, descent) = if flags & FLAG_WATER != 0 {
            self.water_edges(block, p, face)
        } else {
            (self.face_warmth(p, face), [0; 4])
        };
        let fire = self.furnace_fire(p, def, face);
        FaceLook {
            swell,
            motion,
            shore,
            descent,
            block,
            texture,
            side_tint,
            drops,
            // Une feuille opaque : ses trous sont remplis, plus découpés.
            flags: fire
                | if tint_kind == Tint::Grass {
                    FLAG_GROUND
                } else {
                    0
                }
                | if self.enclosed_leaf(p) {
                    (flags & !FLAG_CUTOUT) | FLAG_FILLED
                } else {
                    flags
                },
            color: [
                rgb[0] * tint[0],
                rgb[1] * tint[1],
                rgb[2] * tint[2],
                def.alpha,
            ],
            translucent: self.registry.is_translucent(block),
            corners,
            water_depth,
        }
    }
}

/// Le dessous de l'herbe garde la couleur de la terre. Les côtés ne reçoivent la
/// couleur du biome que si leur texture fournit un masque.
fn face_tint(def: &BlockDef, face: Face) -> (Tint, u16) {
    match def.tint {
        Tint::Grass if face.axis == 1 && face.positive => (Tint::Grass, 0),
        Tint::Grass if face.axis != 1 && def.side_tint != 0 => (Tint::Grass, def.side_tint),
        Tint::Grass => (Tint::None, 0),
        tint => (tint, 0),
    }
}

/// Les drapeaux de sommet d'un bloc.
fn block_flags(def: &BlockDef) -> u32 {
    let mut flags = 0;
    if def.cutout {
        flags |= FLAG_CUTOUT;
    }
    if def.sway {
        flags |= FLAG_SWAY;
    }
    if def.liquid && def.alpha < 1.0 && def.light_emission == 0 {
        flags |= FLAG_WATER;
    }
    if def.liquid && def.fluid.as_deref() == Some("core:lava") {
        flags |= FLAG_LAVA;
    }
    flags
}

/// Les plantes du chunk : deux panneaux en X (`Cross`) ou un panneau au sol (`Flat`).
/// Chaque panneau est émis deux fois, une par face : on le voit des deux côtés.
fn plants(hood: &Neighbourhood, mesh: &mut ChunkMesh) {
    let origin = World::chunk_origin(hood.position);
    let visual_size = hood.registry.texture_size();
    let center = match &hood.chunks[13] {
        Some(chunk) => chunk.clone(),
        None => return,
    };
    for y in 0..SIZE {
        for z in 0..SIZE {
            for x in 0..SIZE {
                let block = center.get(x as usize, y as usize, z as usize);
                if block.is_air() {
                    continue;
                }
                let def = hood.registry.def(block);
                if def.shape == Shape::Cube {
                    continue;
                }
                let p = IVec3::new(x, y, z);
                if def.key == crate::FIRE {
                    flames::block_fire(hood, mesh, p, (origin + p).as_vec3());
                    continue;
                }
                if hood
                    .animated_models
                    .as_ref()
                    .is_some_and(|cells| cells.contains(&(origin + p)))
                {
                    continue;
                }
                // Une case de formes : ses pièces, avec les textures de leurs matériaux.
                if crate::shaped::is_shaped_block(def) {
                    let entity = center.block_entity(x as usize, y as usize, z as usize);
                    shaped::mesh_cell(hood, mesh, p, origin, entity);
                    continue;
                }
                let (_, sky, light) = hood.cell(p);
                let tint = hood.tint(def.tint, x, z);
                let rgb = if def.face_textures[1] == 0 {
                    def.color
                } else {
                    [1.0; 3]
                };
                let color = [rgb[0] * tint[0], rgb[1] * tint[1], rgb[2] * tint[2], 1.0];
                let vertex_light = [sky as f32 / 15.0, light as f32 / 15.0, 1.0];
                let base = (origin + p).as_vec3();
                let aquatic = if def.liquid && def.sway {
                    FLAG_AQUATIC
                } else {
                    0
                };
                let flags = block_flags(def) | FLAG_CUTOUT | aquatic;
                if visual_size >= 32 {
                    if def.shape == Shape::Cross
                        && let Some(crop) = vegetation::cereal_profile(&def.key)
                    {
                        vegetation::cereal(
                            mesh,
                            crop,
                            origin + p,
                            color,
                            vertex_light,
                            def.face_textures[1] | flags,
                        );
                        continue;
                    }
                    if visual_size >= 64 && def.key == "core:cactus" && def.shape == Shape::Model {
                        vegetation::cactus(
                            mesh,
                            base,
                            color,
                            vertex_light,
                            def.face_textures,
                            [
                                hood.get(p + IVec3::Y) == block,
                                hood.get(p - IVec3::Y) == block,
                            ],
                        );
                        continue;
                    }
                    if (visual_size >= 64 || def.key == "core:lavender")
                        && let Some(plant) = vegetation::profile(&def.key, def.shape)
                    {
                        vegetation::mesh(
                            mesh,
                            &def.key,
                            plant,
                            origin + p,
                            color,
                            vertex_light,
                            def.face_textures[1] | flags,
                        );
                        continue;
                    }
                }
                let mut texture = def.face_textures[1] | (flags & !FLAG_SWAY);
                let mut rail_corners = None;
                if def.shape == Shape::Rail {
                    let shape = center
                        .block_entity(x as usize, y as usize, z as usize)
                        .and_then(|e| e.data.first().copied())
                        .map_or(crate::RailShape::NorthSouth, crate::RailShape::from_index);
                    let (layer, turns, corners) = rail_quad(def, shape);
                    texture = layer | (flags & !FLAG_SWAY) | (turns << FLAG_TURN_SHIFT);
                    rail_corners = Some(corners);
                }
                // La prise au vent du bas et du haut du panneau : le pied reste planté.
                let [low, high] = plant_flexibility(def);
                if def.shape == Shape::Model {
                    let mut flags = block_flags(def);
                    if crate::blocks::door::is_door(def) {
                        let open = u32::from(def.state_values[0]);
                        let turns = (u32::from(def.state_values[1]) + open) % 4;
                        flags |= FLAG_MODEL_UV | (turns << FLAG_TURN_SHIFT);
                        if open != 0 {
                            flags |= FLAG_DOOR_OPEN;
                        }
                    } else if crate::blocks::bed::is_part(&hood.registry, block) {
                        flags |=
                            FLAG_MODEL_UV | (u32::from(def.state_values[0]) << FLAG_TURN_SHIFT);
                    } else if def.has_end_textures() || def.lid.is_some() {
                        flags |= FLAG_MODEL_UV | (u32::from(def.facing_turns()) << FLAG_TURN_SHIFT);
                    }
                    if def.key == crate::torch::KEY {
                        flags |= FLAG_TORCH_WOOD;
                        torch_flame(mesh, base);
                    }
                    model_boxes(hood, mesh, def, p, base, color, flags);
                    continue;
                }
                let quads: Vec<([Vec3; 4], [f32; 3])> = match def.shape {
                    Shape::Cross => {
                        let n = std::f32::consts::FRAC_1_SQRT_2;
                        vec![
                            (
                                [
                                    Vec3::new(0.0, 0.0, 0.0),
                                    Vec3::new(1.0, 0.0, 1.0),
                                    Vec3::new(1.0, 1.0, 1.0),
                                    Vec3::new(0.0, 1.0, 0.0),
                                ],
                                [n, 0.0, -n],
                            ),
                            (
                                [
                                    Vec3::new(1.0, 0.0, 0.0),
                                    Vec3::new(0.0, 0.0, 1.0),
                                    Vec3::new(0.0, 1.0, 1.0),
                                    Vec3::new(1.0, 1.0, 0.0),
                                ],
                                [n, 0.0, n],
                            ),
                        ]
                    }
                    Shape::Flat => vec![(
                        [
                            Vec3::new(0.0, 0.02, 0.0),
                            Vec3::new(1.0, 0.02, 0.0),
                            Vec3::new(1.0, 0.02, 1.0),
                            Vec3::new(0.0, 0.02, 1.0),
                        ],
                        [0.0, 1.0, 0.0],
                    )],
                    Shape::Rail => rail_corners.into_iter().collect(),
                    Shape::Cube | Shape::Model => Vec::new(),
                };
                for (corners, normal) in quads {
                    let start = mesh.vertices.len() as u32;
                    for corner in corners {
                        let flexibility = if corner.y > 0.5 { high } else { low };
                        let swaying = flags & FLAG_SWAY != 0 && flexibility > 0.0;
                        mesh.push_vertex(
                            base + corner,
                            normal,
                            color,
                            vertex_light,
                            texture | if swaying { FLAG_SWAY | FLAG_PLANT } else { 0 },
                        );
                        if swaying && let Some(vertex) = mesh.vertices.last_mut() {
                            vertex.light[3] = (flexibility * 255.0).round() as u8;
                        }
                    }
                    // Les deux faces : sens direct et sens inverse.
                    mesh.indices
                        .extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| start + i));
                }
            }
        }
    }
}

/// La prise au vent (0 à 1) du bas et du haut d'un panneau de plante simple. Les deux moitiés
/// d'une grande plante se rejoignent avec la même valeur ; une liane, suspendue, bouge d'un bloc
/// à l'autre sans s'ouvrir.
fn plant_flexibility(def: &BlockDef) -> [f32; 2] {
    if def.shape != Shape::Cross {
        return [0.0, 0.0];
    }
    let tall = def.behavior.as_deref() == Some("core:tall_plant");
    match def.key.as_str() {
        "core:vine" | "core:willow_fronds" => [0.25, 0.25],
        key if tall && key.ends_with("_top") => [0.35, 0.85],
        _ if tall => [0.0, 0.35],
        _ => [0.0, 0.75],
    }
}

/// Le panneau d'un rail : la couche de texture, le nombre de quarts de tour à lui donner et les
/// quatre coins (avec la normale). Le rail droit et la montée utilisent `textures.top`, le virage
/// `textures.side`. Un rail est posé juste au-dessus du sol, et la montée suit sa pente.
fn rail_quad(def: &BlockDef, shape: crate::RailShape) -> (u32, u32, ([Vec3; 4], [f32; 3])) {
    use crate::RailShape::*;
    let straight = def.face_textures[0];
    let curve = if def.face_textures[1] == 0 {
        straight
    } else {
        def.face_textures[1]
    };
    let (layer, turns) = match shape {
        NorthSouth | AscendNorth | AscendSouth => (straight, 0),
        EastWest | AscendEast | AscendWest => (straight, 1),
        SouthEast => (curve, 0),
        SouthWest => (curve, 1),
        NorthWest => (curve, 2),
        NorthEast => (curve, 3),
    };
    const LOW: f32 = 0.02;
    // La hauteur des quatre coins (x0 z0, x1 z0, x1 z1, x0 z1).
    let (heights, normal) = match shape {
        AscendEast => ([LOW, 1.0 + LOW, 1.0 + LOW, LOW], [-1.0, 1.0, 0.0]),
        AscendWest => ([1.0 + LOW, LOW, LOW, 1.0 + LOW], [1.0, 1.0, 0.0]),
        AscendNorth => ([1.0 + LOW, 1.0 + LOW, LOW, LOW], [0.0, 1.0, 1.0]),
        AscendSouth => ([LOW, LOW, 1.0 + LOW, 1.0 + LOW], [0.0, 1.0, -1.0]),
        _ => ([LOW; 4], [0.0, 1.0, 0.0]),
    };
    let n = Vec3::from(normal).normalize().to_array();
    let corners = [
        Vec3::new(0.0, heights[0], 0.0),
        Vec3::new(1.0, heights[1], 0.0),
        Vec3::new(1.0, heights[2], 1.0),
        Vec3::new(0.0, heights[3], 1.0),
    ];
    (layer, turns, (corners, n))
}

impl Neighbourhood {
    /// Le masque de feu dépend de la machine, quelle que soit sa géométrie.
    fn furnace_fire(&self, p: IVec3, def: &BlockDef, face: Face) -> u32 {
        let front = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][def.facing_turns() as usize];
        if face.normal() == front
            && def.behavior.as_deref() == Some("core:furnace")
            && self.chunks[13]
                .as_ref()
                .and_then(|chunk| chunk.block_entity(p.x as usize, p.y as usize, p.z as usize))
                .is_some_and(|entity| crate::FurnaceState::read(entity).burning())
        {
            FLAG_FURNACE_FIRE
        } else {
            0
        }
    }
}

/// Les boîtes d'un bloc `Shape::Model` : jusqu'à six faces par boîte. Une face posée contre
/// le bord du bloc est omise si le voisin est opaque. Les textures sont coupées, pas
/// étirées (le shader les déduit de la position) : une dalle montre la moitié de la texture.
fn model_boxes(
    hood: &Neighbourhood,
    mesh: &mut ChunkMesh,
    def: &BlockDef,
    p: IVec3,
    base: Vec3,
    color: [f32; 4],
    flags: u32,
) {
    // Une grande voie, la fenêtre la dessine elle-même, plus large que sa case.
    if hood.spinning && def.behavior.as_deref() == Some(crate::motion::track::TRACK) {
        return;
    }
    let road_wheel = hood.spinning && def.flight == Some(crate::FlightPart::Wheel);
    let rail_fitting = if hood.spinning || hood.rail_instruments {
        def.rail_fitting()
    } else {
        None
    };
    let articulated_dock = hood.spinning && def.has_animated_dock_arm();
    let mail_flag = hood.spinning && def.has_animated_mail_flag();
    let (block, own_sky, own_light) = hood.cell(p);
    let spinning = if hood.spinning {
        crate::tech::kinetics::shape::spinning_boxes(def)
    } else {
        0
    };
    let belt_surface = def
        .belt
        .as_ref()
        .filter(|_| hood.spinning)
        .map_or(&[][..], |belt| belt.surface.as_slice());
    if spinning != 0
        || !belt_surface.is_empty()
        || articulated_dock
        || road_wheel
        || mail_flag
        || rail_fitting.is_some()
    {
        // La plus forte lumière autour : la pièce n'a qu'une lumière pour toutes ses faces.
        let light = Face::ALL.iter().fold([own_sky, own_light], |best, face| {
            let (_, sky, light) = hood.cell(p + face.normal());
            [best[0].max(sky), best[1].max(light)]
        });
        let variant =
            crate::tech::kinetics::band_shape::band_variant(&hood.registry, def, p, |q| {
                hood.get(q)
            });
        mesh.spinners.push(crate::Spinner {
            cell: World::chunk_origin(hood.position) + p,
            block,
            light,
            variant,
        });
    }
    if road_wheel {
        return;
    }
    let boxes = crate::blocks::connections::boxes_at(
        &hood.registry,
        p,
        |p| hood.get(p),
        |p| hood.entity(p),
    );
    let shell = crate::conduit_shell(def, &boxes);
    let (solid, windows) = shell.as_ref().map_or((boxes.as_ref(), &[][..]), |s| {
        (s.rails.as_slice(), s.windows.as_slice())
    });
    let chest_body = def.lid.as_ref().map(|lid| chest_walls(solid[lid.body]));
    let chest_joint = def.lid.as_ref().and_then(|_| {
        crate::blocks::double_chest::partner(&hood.registry, p, hood.get(p))
            .filter(|&(other, expected)| hood.get(other) == expected)
            .map(|(other, _)| other - p)
    });
    for (box_index, b) in solid.iter().chain(windows).enumerate() {
        if (box_index < 64 && spinning & (1 << box_index) != 0)
            || (articulated_dock && box_index >= 3)
            || (mail_flag && box_index >= def.boxes.len().saturating_sub(2))
            || rail_fitting.is_some_and(|part| box_index >= part.base_boxes())
        {
            continue;
        }
        let pane = def.glazing == Some(box_index);
        let glass = pane || box_index >= solid.len();
        let body = def.lid.as_ref().filter(|lid| lid.body == box_index);
        let lid = def
            .lid
            .as_ref()
            .filter(|lid| lid.boxes.contains(&box_index));
        let pieces = if body.is_some() {
            chest_body.as_ref().unwrap().as_slice()
        } else {
            std::slice::from_ref(b)
        };
        let rotation = def.rotation.as_ref().filter(|r| {
            shell.is_none() && {
                box_index < def.boxes.len() && (r.boxes.is_empty() || r.boxes.contains(&box_index))
            }
        });
        for (piece, b) in pieces.iter().enumerate() {
            // La moitié d'un grand coffre n'a pas de paroi à la jointure.
            let joint = match piece {
                1 => b.min.x <= 0.0,
                2 => b.max.x >= 1.0,
                3 => b.min.z <= 0.0,
                4 => b.max.z >= 1.0,
                _ => false,
            };
            if body.is_some() && joint {
                continue;
            }
            for face in Face::ALL {
                if face.axis == 1 && face.positive && belt_surface.contains(&box_index) {
                    continue;
                }
                let a = face.axis;
                let on_edge = if face.positive {
                    b.max[a] >= 1.0
                } else {
                    b.min[a] <= 0.0
                };
                if on_edge && chest_joint == Some(face.normal()) {
                    continue;
                }
                let (neighbour, sky, light) = hood.cell(p + face.normal());
                if rotation.is_none()
                    && lid.is_none()
                    && on_edge
                    && !hood.registry.is_transparent(neighbour)
                    && !hood.registry.def(neighbour).liquid
                {
                    continue;
                }
                // Le bloc plein est noir de l'intérieur : la lumière est celle de l'air à côté.
                let vertex_light = [
                    sky.max(own_sky) as f32 / 15.0,
                    light.max(own_light) as f32 / 15.0,
                    1.0,
                ];
                let layer = if let Some(body) = body.filter(|_| {
                    face.normal()
                        == [IVec3::Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z][piece]
                }) {
                    body.inside
                } else if let Some(lid) =
                    lid.filter(|lid| box_index == lid.boxes[0] && a == 1 && !face.positive)
                {
                    lid.inside
                } else {
                    def.face_texture(a, face.positive)
                };
                let (u, v) = face.tangents();
                let (u, v) = (u.as_vec3(), v.as_vec3());
                let mut origin = b.min;
                if face.positive {
                    origin[a] = b.max[a];
                }
                let du = u * (b.max - b.min).dot(u);
                let dv = v * (b.max - b.min).dot(v);
                let corners = if face.positive {
                    [origin, origin + du, origin + du + dv, origin + dv]
                } else {
                    [origin, origin + dv, origin + du + dv, origin + du]
                };
                let start = mesh.vertices.len() as u32;
                let normal = face.normal().as_vec3().to_array();
                for corner in corners {
                    mesh.push_vertex(
                        base + corner,
                        normal,
                        if pane {
                            crate::blocks::door::GLAZING_COLOR
                        } else if glass {
                            [0.35, 0.5, 0.46, 0.14]
                        } else {
                            color
                        },
                        vertex_light,
                        if glass {
                            0
                        } else {
                            layer | flags | hood.furnace_fire(p, def, face)
                        },
                    );
                    if let Some(rotation) = rotation {
                        let vertex = mesh.vertices.last_mut().expect("sommet ajouté");
                        vertex.texture |= FLAG_ROTATE;
                        vertex.position[3] =
                            Chunk::index(p.x as usize, p.y as usize, p.z as usize) as u16;
                        vertex.normal[3] = (rotation.speed * 8.0).round() as i8;
                        vertex.light[3] = match rotation.axis {
                            RotationAxis::X => 0,
                            RotationAxis::Y => 1,
                            RotationAxis::Z => 2,
                        };
                    }
                    if let Some(lid) = lid {
                        let vertex = mesh.vertices.last_mut().unwrap();
                        vertex.texture |= FLAG_CHEST_LID;
                        vertex.position[3] =
                            Chunk::index(p.x as usize, p.y as usize, p.z as usize) as u16;
                        vertex.normal[3] = lid.hinge.0 as i8;
                        vertex.light[3] = lid.hinge.1;
                    }
                }
                let list = if glass || def.alpha < 1.0 {
                    &mut mesh.translucent_indices
                } else {
                    &mut mesh.indices
                };
                list.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
            }
        }
    }
}

fn torch_flame(mesh: &mut ChunkMesh, base: Vec3) {
    let b = crate::torch::FLAME;
    let center = (b.min + b.max) * 0.5;
    let cell = base.as_ivec3();
    let phase = (cell.x.wrapping_mul(31) ^ cell.y.wrapping_mul(43) ^ cell.z.wrapping_mul(73))
        .rem_euclid(256) as f32
        / 255.0;
    let bottom = Vec3::new(center.x, b.min.y, center.z);
    let height = Vec3::Y * (b.max.y - b.min.y);
    for (axis, normal) in [(Vec3::X, [0.0, 0.0, 1.0]), (Vec3::Z, [1.0, 0.0, 0.0])] {
        let half_width = axis * (b.max.x - b.min.x) * 0.5;
        let start = mesh.vertices.len() as u32;
        for (offset, u, v) in [
            (-half_width, 0.0, 1.0),
            (half_width, 1.0, 1.0),
            (half_width + height, 1.0, 0.0),
            (-half_width + height, 0.0, 0.0),
        ] {
            mesh.push_vertex(
                base + bottom + offset,
                normal,
                [u, v, phase, 1.0],
                [1.0; 3],
                FLAG_TORCH_FLAME,
            );
        }
        mesh.indices
            .extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| start + i));
    }
}

fn chest_walls(body: BlockBox) -> [BlockBox; 5] {
    let (a, b) = (body.min, body.max);
    let t = ((b - a).min_element() * 0.25).min(1.0 / 16.0);
    let floor = a.y + t;
    // À la jointure d'un grand coffre, l'avant et le dos vont jusqu'au bord (pas de paroi de côté).
    let x0 = if a.x <= 0.0 { a.x } else { a.x + t };
    let x1 = if b.x >= 1.0 { b.x } else { b.x - t };
    [
        BlockBox {
            min: a,
            max: Vec3::new(b.x, floor, b.z),
        },
        BlockBox {
            min: Vec3::new(a.x, floor, a.z),
            max: Vec3::new(a.x + t, b.y, b.z),
        },
        BlockBox {
            min: Vec3::new(b.x - t, floor, a.z),
            max: b,
        },
        BlockBox {
            min: Vec3::new(x0, floor, a.z),
            max: Vec3::new(x1, b.y, a.z + t),
        },
        BlockBox {
            min: Vec3::new(x0, floor, b.z - t),
            max: Vec3::new(x1, b.y, b.z),
        },
    ]
}

/// Décalage (de -1 à 1 sur chaque axe) du voisin numéro `i` (0 à 26).
fn offset_of(i: usize) -> IVec3 {
    let i = i as i32;
    IVec3::new(i % 3, i / 9, (i / 3) % 3) - IVec3::ONE
}

/// L'inverse de [`offset_of`].
#[inline]
fn index_of(offset: IVec3) -> usize {
    ((offset.x + 1) + (offset.z + 1) * 3 + (offset.y + 1) * 9) as usize
}

/// Le coin du quad de taille 1 pour la face `face` du bloc `p` (local),
/// converti en coordonnées monde.
fn face_corner(origin: IVec3, p: IVec3, face: Face) -> IVec3 {
    let mut corner = origin + p;
    if face.positive {
        // La face positive est sur le plan « de l'autre côté » du bloc.
        corner[face.axis] += 1;
    }
    corner
}

/// L'algorithme de maillage. Un `enum` sans données, comme en C#.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mesher {
    Culling,
    Greedy,
    /// Le même résultat que `Greedy`, par masques binaires (voir `mesh/binary.rs`) : plusieurs fois
    /// plus rapide.
    Binary,
}

impl Mesher {
    pub fn other(self) -> Self {
        match self {
            Self::Culling => Self::Greedy,
            Self::Greedy => Self::Binary,
            Self::Binary => Self::Culling,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Culling => "culling",
            Self::Greedy => "greedy",
            Self::Binary => "binaire",
        }
    }

    pub fn mesh(self, hood: &Neighbourhood) -> ChunkMesh {
        match self {
            Self::Culling => culled(hood),
            Self::Greedy => greedy(hood),
            Self::Binary => binary::binary(hood),
        }
    }
}

/// Maillage avec suppression des faces cachées : un quad 1×1 par face visible.
///
/// Renvoie un maillage vide si le chunk n'existe pas.
pub fn mesh_culled(world: &World, chunk_pos: IVec3) -> ChunkMesh {
    Neighbourhood::from_world(world, chunk_pos).map_or_else(ChunkMesh::default, |h| culled(&h))
}

/// Greedy meshing (voir [`greedy`]). Renvoie un maillage vide si le chunk n'existe pas.
pub fn mesh_greedy(world: &World, chunk_pos: IVec3) -> ChunkMesh {
    Neighbourhood::from_world(world, chunk_pos).map_or_else(ChunkMesh::default, |h| greedy(&h))
}

/// Maillage par masques binaires (voir `mesh/binary.rs`) : les mêmes quads que [`mesh_greedy`],
/// bien plus vite. Renvoie un maillage vide si le chunk n'existe pas.
pub fn mesh_binary(world: &World, chunk_pos: IVec3) -> ChunkMesh {
    Neighbourhood::from_world(world, chunk_pos)
        .map_or_else(ChunkMesh::default, |h| binary::binary(&h))
}

/// Une feuille : un cube aux pixels découpés.
fn is_leaf(def: &crate::BlockDef) -> bool {
    def.cutout && def.shape == Shape::Cube
}

/// Un maillage vide, avec déjà les connexions du chunk pour le culling des grottes : le
/// chunk est en mémoire et on est sur un thread de fond, c'est le bon moment.
fn new_mesh(hood: &Neighbourhood) -> ChunkMesh {
    ChunkMesh {
        origin: World::chunk_origin(hood.position),
        visibility: hood.chunks[13]
            .as_ref()
            .map_or_default(|chunk| crate::FaceConnections::of_chunk(chunk, &hood.registry)),
        ..ChunkMesh::default()
    }
}

fn culled(hood: &Neighbourhood) -> ChunkMesh {
    let mut mesh = new_mesh(hood);
    let origin = World::chunk_origin(hood.position);

    for y in 0..SIZE {
        for z in 0..SIZE {
            for x in 0..SIZE {
                let p = IVec3::new(x, y, z);
                for face in Face::ALL {
                    if let Some(block) = hood.visible_face(p, face) {
                        let look = hood.face_look(p, face, block);
                        mesh.push_quad(face, face_corner(origin, p, face), (1, 1), look);
                    }
                }
            }
        }
    }
    plants(hood, &mut mesh);
    mesh
}

/// Greedy meshing : fusionne les faces visibles en rectangles aussi grands que possible.
///
/// Pour chaque direction de face, on découpe le chunk en 32 tranches. Dans chaque
/// tranche, un « masque » 32×32 note l'apparence de la face visible à chaque case.
/// On balaie ce masque : depuis chaque case non vide, on étend le rectangle
/// le long de `u` tant que l'apparence est la même, puis le long de `v` tant que
/// toute la ligne suivante correspond. On émet ce quad et on efface ses cases.
fn greedy(hood: &Neighbourhood) -> ChunkMesh {
    let mut mesh = new_mesh(hood);
    let origin = World::chunk_origin(hood.position);
    let n = CHUNK_SIZE;
    // Un seul masque, réutilisé pour chaque tranche : pas d'allocation dans la boucle.
    // `Option<FaceLook>` : `None` là où il n'y a pas de face.
    let mut mask: Vec<Option<FaceLook>> = vec![None; n * n];

    for face in Face::ALL {
        // Les vecteurs unitaires de la tranche : `p = slice·n + i·u + j·v`.
        // Plus rapide que d'écrire `p[axe] = …`, qui passe par un `match` sur l'axe.
        let n_axis = face.normal().abs();
        let (u, v) = face.tangents();
        for slice in 0..SIZE {
            // 1. Remplir le masque de cette tranche.
            for j in 0..n {
                for i in 0..n {
                    let p = n_axis * slice + u * i as i32 + v * j as i32;
                    mask[i + j * n] = hood
                        .visible_face(p, face)
                        .map(|block| hood.face_look(p, face, block));
                }
            }

            // 2. Le découper en rectangles.
            for j in 0..n {
                let mut i = 0;
                while i < n {
                    let Some(look) = mask[i + j * n] else {
                        i += 1;
                        continue;
                    };
                    let merges = look.merges();
                    let mut width = 1;
                    while merges && i + width < n && mask[i + width + j * n] == Some(look) {
                        width += 1;
                    }
                    let mut height = 1;
                    // `all` s'arrête au premier `false` : on teste la ligne suivante entière.
                    while merges
                        && j + height < n
                        && (0..width).all(|k| mask[i + k + (j + height) * n] == Some(look))
                    {
                        height += 1;
                    }

                    let p = n_axis * slice + u * i as i32 + v * j as i32;
                    let corner = face_corner(origin, p, face);
                    mesh.push_quad(face, corner, (width as i32, height as i32), look);

                    for dj in 0..height {
                        // `fill` remplit une tranche du tableau d'un coup.
                        mask[i + (j + dj) * n..i + width + (j + dj) * n].fill(None);
                    }
                    i += width;
                }
            }
        }
    }
    plants(hood, &mut mesh);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::test_blocks::{grass, stone};
    use crate::worldgen::biome::BiomeRegistry;
    use crate::worldgen::generator::TerrainGenerator;

    #[test]
    fn lava_is_opaque_and_uses_its_own_material_in_both_meshers() {
        let mut world = World::new();
        let lava = world.registry().id("core:lava").unwrap();
        let water = world.registry().id("core:water").unwrap();
        world.set_block(IVec3::ZERO, lava);
        for mesher in [Mesher::Culling, Mesher::Greedy] {
            let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
            let mesh = mesher.mesh(&hood);
            assert!(!mesh.vertices.is_empty());
            assert!(!mesh.indices.is_empty());
            assert!(mesh.translucent_indices.is_empty());
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.texture & FLAG_LAVA == FLAG_LAVA)
            );
        }
        world.set_block(IVec3::ZERO, water);
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Greedy.mesh(&hood);
        assert!(!mesh.translucent_indices.is_empty());
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.texture & FLAG_LAVA == FLAG_WATER)
        );
    }

    #[test]
    fn open_water_keeps_a_vertex_per_block_and_its_banks_stay_put() {
        let mut world = World::new();
        let water = world.registry().id("core:water").unwrap();
        // Un bassin de 6 × 6 entouré de pierre.
        for x in 3..11 {
            for z in 3..11 {
                let rim = x == 3 || x == 10 || z == 3 || z == 10;
                world.set_block(IVec3::new(x, 4, z), if rim { stone() } else { water });
                world.set_block(IVec3::new(x, 3, z), stone());
            }
        }
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        for mesher in [Mesher::Greedy, Mesher::Binary] {
            let mesh = mesher.mesh(&hood);
            let surface: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.texture & FLAG_LAVA == FLAG_WATER && v.normal[1] > 0)
                .collect();
            assert_eq!(surface.len(), 36 * 4, "un quad par bloc de pleine eau");
            for vertex in surface {
                let at = vertex.local_position();
                let (x, z) = (at.x, at.z);
                let inside = (4.5..9.5).contains(&x) && (4.5..9.5).contains(&z);
                assert_eq!(vertex.position[3] == 1, inside, "sommet ({x}, {z})");
            }
        }
    }

    #[test]
    fn rotating_parts_keep_their_pivot_at_chunk_edges_and_expand_render_bounds() {
        let mut registry = BlockRegistry::empty();
        registry
            .add_source(
                "test",
                r#"[(
            id: "test:rotor", name: "Rotor", color: (1.0, 1.0, 1.0),
            boxes: [(from: (0, 0, 0), to: (16, 4, 16)), (from: (1, 6, 1), to: (15, 10, 15))],
            rotation: (axis: Y, speed: 1.5, boxes: [1]),
        )]"#,
                "test",
            )
            .unwrap();
        let rotor = registry.id("test:rotor").unwrap();
        let mut world = World::with_registry(Arc::new(registry));
        world.set_block(IVec3::new(-1, 5, -1), rotor);
        for mesher in [Mesher::Culling, Mesher::Greedy] {
            let hood = Neighbourhood::from_world(&world, IVec3::new(-1, 0, -1)).unwrap();
            let mesh = mesher.mesh(&hood);
            let rotating: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.texture & FLAG_ROTATE != 0)
                .collect();
            assert_eq!(rotating.len(), 24, "seule la deuxième boîte tourne");
            for vertex in rotating {
                assert_eq!(vertex.position[3], Chunk::index(31, 5, 31) as u16);
                assert_eq!(vertex.normal[3], 12);
                assert_eq!(vertex.light[3], 1);
            }
            let (min, max) = mesh.bounds().unwrap();
            assert!(min.x < -1.1 && max.x > 0.1);
            assert!(min.z < -1.1 && max.z > 0.1);
            assert_eq!(std::mem::size_of::<MeshVertex>(), 24);
        }
    }

    #[test]
    fn torch_mesh_has_wood_and_two_flame_panels_in_every_mesher() {
        let mut world = World::new();
        let pos = IVec3::new(2, SIZE - 1, 4);
        world.set_block(pos, id(crate::torch::KEY));
        for mesher in [mesh_greedy, mesh_culled, mesh_binary] {
            let mesh = mesher(&world, IVec3::ZERO);
            let flame: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.texture & FLAG_TORCH_FLAME != 0)
                .collect();
            assert_eq!(flame.len(), 8);
            for (i, vertex) in flame.into_iter().enumerate() {
                let local = vertex.local_position() - pos.as_vec3();
                assert!(local.cmpge(crate::torch::FLAME.min).all());
                assert!(local.cmple(crate::torch::FLAME.max).all());
                assert_eq!(
                    vertex.color[..2],
                    [[0, 255], [255, 255], [255, 0], [0, 0]][i % 4]
                );
            }
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| { v.texture & FLAG_TORCH_WOOD != 0 && v.texture & TEXTURE_MASK != 0 })
            );
        }
    }

    #[test]
    fn the_station_platform_keeps_the_warning_strip_on_the_selected_front() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let registry =
            Arc::new(BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).unwrap());
        let mut world = World::with_registry(registry.clone());
        let platform = registry.id("decor:platform_edge").unwrap();
        let position = IVec3::new(4, 3, 5);
        let front = registry.def(platform).face_texture(2, false);
        let top = registry.def(platform).face_textures[0];

        for (turn, front_normal) in [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X]
            .into_iter()
            .enumerate()
        {
            world.set_block(position, registry.variant(platform, &[turn as u8]));
            let mesh = mesh_binary(&world, IVec3::ZERO);
            assert!(mesh.vertices.iter().any(|v| {
                v.normal() == Vec3::Y
                    && v.texture & TEXTURE_MASK == top
                    && v.texture & FLAG_MODEL_UV != 0
                    && (v.texture >> FLAG_TURN_SHIFT) & 3 == turn as u32
            }));
            let facade: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.texture & TEXTURE_MASK == front)
                .collect();
            assert_eq!(facade.len(), 4);
            assert!(facade.iter().all(|v| v.normal() == front_normal));
        }
    }

    #[test]
    fn furnace_fire_follows_the_front_of_a_burning_furnace_after_reload() {
        let mut world = World::new();
        let registry = world.registry().clone();
        let furnace = id("core:furnace");
        let hot = IVec3::new(2, 3, 2);
        world.set_block(IVec3::new(5, 3, 2), furnace);
        let mut entity = crate::BlockEntity::default();
        crate::FurnaceState {
            burn_left: 3,
            burn_total: 100,
            ..Default::default()
        }
        .write(&mut entity);
        let saved = postcard::to_stdvec(&entity).unwrap();
        for (turns, (axis, positive, normal)) in [
            (2, false, -Vec3::Z),
            (0, true, Vec3::X),
            (2, true, Vec3::Z),
            (0, false, -Vec3::X),
        ]
        .into_iter()
        .enumerate()
        {
            let facing = registry.variant(furnace, &[turns as u8]);
            world.set_block(hot, facing);
            let loaded = postcard::from_bytes(&saved).unwrap();
            world
                .chunk_mut(IVec3::ZERO)
                .set_block_entity(2, 3, 2, Some(loaded));
            let front = registry.def(facing).face_texture(axis, positive);
            for mesher in [mesh_greedy, mesh_culled, mesh_binary] {
                let mesh = mesher(&world, IVec3::ZERO);
                let fire: Vec<_> = mesh
                    .vertices
                    .iter()
                    .filter(|v| v.texture & FLAG_FURNACE_FIRE != 0)
                    .collect();
                assert!(!fire.is_empty());
                assert!(fire.iter().all(|v| {
                    v.normal() == normal
                        && (v.texture & TEXTURE_MASK) == front
                        && v.local_position().x <= 3.0
                }));
            }
        }
        world.chunk_mut(IVec3::ZERO).set_block_entity(2, 3, 2, None);
        assert!(
            mesh_greedy(&world, IVec3::ZERO)
                .vertices
                .iter()
                .all(|v| v.texture & FLAG_FURNACE_FIRE == 0)
        );
    }

    #[test]
    fn chest_mesh_separates_the_lid_and_keeps_the_hinge_at_a_chunk_edge() {
        let mut world = World::new();
        let registry = world.registry().clone();
        let chest = registry.variant(id("core:chest"), &[1]);
        let pos = IVec3::new(31, 31, 31);
        world.set_block(pos, chest);
        let mesh = mesh_binary(&world, IVec3::ZERO);
        let lid = registry.def(chest).lid.as_ref().unwrap();
        let moving: Vec<_> = mesh
            .vertices
            .iter()
            .filter(|v| v.texture & FLAG_CHEST_LID != 0)
            .collect();
        assert_eq!(moving.len(), 24 * lid.boxes.len());
        for vertex in moving {
            assert_eq!(vertex.position[3], Chunk::index(31, 31, 31) as u16);
            assert_eq!(vertex.normal[3] as u8, lid.hinge.0);
            assert_eq!(vertex.light[3], lid.hinge.1);
            assert_eq!((vertex.texture >> FLAG_TURN_SHIFT) & 3, 1);
        }
        assert!(
            mesh.vertices
                .iter()
                .any(|v| v.texture == lid.inside | FLAG_MODEL_UV | (1 << FLAG_TURN_SHIFT))
        );
        assert!(mesh.bounds().unwrap().1.y > 32.0);
    }

    #[test]
    fn double_chest_mesh_uses_paired_faces_and_hides_the_join_across_chunks() {
        let registry = BlockRegistry::builtin();
        for (turn, side) in [IVec3::X, IVec3::Z, IVec3::NEG_X, IVec3::NEG_Z]
            .into_iter()
            .enumerate()
        {
            let mut world = World::new();
            let base = registry.id("core:iron_chest").unwrap();
            let right = registry.variant(base, &[turn as u8, 2]);
            let left = registry.variant(base, &[turn as u8, 1]);
            let start = 31 * side.max(IVec3::ZERO) + IVec3::new(0, 5, 0);
            world.set_block(start, right);
            world.set_block(start + side, left);
            let axis = if side.x == 0 { 2 } else { 0 };
            let center = (start[axis] + i32::from(side[axis] > 0)) as f32;
            let front = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][turn];
            let normal = front.as_vec3();
            let front_axis = if front.x == 0 { 2 } else { 0 };
            for (part, pos, block) in [("right", start, right), ("left", start + side, left)] {
                let model = registry.def(block);
                let layer = model.face_texture(front_axis, front[front_axis] > 0);
                assert_eq!(
                    registry.textures()[layer as usize - 1],
                    format!("core:iron_chest_double_{part}_front")
                );
                let mesh = mesh_binary(&world, pos.div_euclid(IVec3::splat(CHUNK_SIZE as i32)));
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| v.normal() == normal && v.texture & TEXTURE_MASK == layer)
                );
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| v.texture & TEXTURE_MASK == model.lid.as_ref().unwrap().inside)
                );
                assert!(!mesh.vertices.as_chunks::<4>().0.iter().any(|quad| {
                    quad[0].normal()[axis].abs() == 1.0
                        && quad.iter().all(|v| mesh.world_position(v)[axis] == center)
                }));
            }
        }
    }

    fn terrain(chunks: i32) -> World {
        TerrainGenerator::new(42).generate_region(chunks, chunks)
    }

    fn world_with(blocks: &[IVec3]) -> World {
        let mut world = World::new();
        for &p in blocks {
            world.set_block(p, stone());
        }
        world
    }

    fn id(key: &str) -> BlockId {
        BlockRegistry::builtin().id(key).unwrap()
    }

    /// Aire totale du maillage : la somme des aires des triangles.
    fn surface(mesh: &ChunkMesh) -> f32 {
        let indices: Vec<u32> = mesh
            .indices
            .iter()
            .chain(&mesh.translucent_indices)
            .copied()
            .collect();
        indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] =
                    [t[0], t[1], t[2]].map(|k| mesh.world_position(&mesh.vertices[k as usize]));
                (b - a).cross(c - a).length() / 2.0
            })
            .sum()
    }

    /// Les quads dont la normale vaut `normal` (4 sommets chacun).
    fn quads_facing(mesh: &ChunkMesh, normal: Vec3) -> Vec<&[MeshVertex]> {
        mesh.vertices
            .chunks(4)
            .filter(|q| q[0].normal() == normal)
            .collect()
    }

    /// La glace posée sur l'eau n'a pas de face du dessous (ni la vitre contre l'eau) : la
    /// surface de l'eau suffit, et l'ordre de dessin des faces translucides ne change plus
    /// la couleur d'un chunk à l'autre.
    #[test]
    fn translucent_blocks_have_no_face_against_a_liquid() {
        let mut world = World::new();
        let (water, ice) = (id("core:water"), id("core:ice"));
        world.set_block(IVec3::new(4, 4, 4), water);
        world.set_block(IVec3::new(4, 5, 4), ice);
        let mesh = mesh_culled(&world, IVec3::ZERO);
        let down = quads_facing(&mesh, -Vec3::Y);
        let up = quads_facing(&mesh, Vec3::Y);
        // Vers le bas : seulement le dessous de l'eau, pas celui de la glace.
        assert_eq!(down.len(), 1);
        assert!(mesh.world_position(&down[0][0]).y < 4.5);
        // Vers le haut : le dessus de la glace et la surface de l'eau sous elle.
        assert_eq!(up.len(), 2);
    }

    #[test]
    fn neighbour_indices_round_trip() {
        for i in 0..27 {
            assert_eq!(index_of(offset_of(i)), i);
        }
        assert_eq!(offset_of(13), IVec3::ZERO);
    }

    #[test]
    fn single_block_has_six_faces() {
        let world = world_with(&[IVec3::new(3, 4, 5)]);
        assert_eq!(mesh_culled(&world, IVec3::ZERO).quad_count(), 6);
        assert_eq!(mesh_greedy(&world, IVec3::ZERO).quad_count(), 6);
    }

    #[test]
    fn two_touching_blocks_hide_two_faces() {
        let world = world_with(&[IVec3::new(3, 4, 5), IVec3::new(4, 4, 5)]);
        assert_eq!(mesh_culled(&world, IVec3::ZERO).quad_count(), 10);
        // Le greedy fusionne les paires de faces côte à côte : une boîte 2×1×1 = 6 quads.
        assert_eq!(mesh_greedy(&world, IVec3::ZERO).quad_count(), 6);
    }

    #[test]
    fn flat_layer_is_one_quad_on_top_with_greedy() {
        let mut world = World::new();
        for x in 0..SIZE {
            for z in 0..SIZE {
                world.set_block(IVec3::new(x, 0, z), grass());
            }
        }
        let culled = mesh_culled(&world, IVec3::ZERO);
        let greedy = mesh_greedy(&world, IVec3::ZERO);
        assert_eq!(quads_facing(&culled, Vec3::Y).len(), 32 * 32);
        assert_eq!(quads_facing(&greedy, Vec3::Y).len(), 1);
        // Dessus, dessous et 4 bandes sur les côtés.
        assert_eq!(greedy.quad_count(), 6);
    }

    #[test]
    fn faces_between_chunks_are_hidden() {
        // x = 31 dans le chunk 0 et x = 32 (local 0) dans le chunk 1.
        let world = world_with(&[IVec3::new(31, 0, 0), IVec3::new(32, 0, 0)]);
        assert_eq!(mesh_culled(&world, IVec3::ZERO).quad_count(), 5);
        assert_eq!(mesh_culled(&world, IVec3::X).quad_count(), 5);
        assert_eq!(mesh_greedy(&world, IVec3::X).quad_count(), 5);
    }

    #[test]
    fn transparent_neighbours_keep_faces_visible() {
        let glass = id("core:glass");
        let mut world = World::new();
        world.set_block(IVec3::new(0, 0, 0), stone());
        world.set_block(IVec3::new(1, 0, 0), glass);
        world.set_block(IVec3::new(2, 0, 0), glass);
        let mesh = mesh_culled(&world, IVec3::ZERO);
        // Pierre : 6 faces (celle contre le verre reste visible à travers lui).
        // Premier verre : 4 faces (cachées contre la pierre, opaque, et contre l'autre verre).
        // Second verre : 5 faces (pas de face entre deux blocs de verre identiques).
        assert_eq!(mesh.quad_count(), 6 + 4 + 5);
        // Le verre est translucide : ses 9 faces vont dans la seconde liste.
        assert_eq!(mesh.translucent_indices.len(), 9 * 6);
    }

    #[test]
    fn opaque_liquids_never_hide_the_walls_around_them() {
        // La lave est opaque, mais sa surface est sous le haut du bloc : la pierre qui la touche garde
        // sa face, sinon on voit à travers (le cratère d'un volcan).
        let lava = id("core:lava");
        let mut world = World::new();
        world.set_block(IVec3::new(0, 0, 0), stone());
        world.set_block(IVec3::new(1, 0, 0), lava);
        // La pierre : ses 6 faces ; la lave : 5 (pas de face contre la pierre, opaque).
        assert_eq!(mesh_culled(&world, IVec3::ZERO).quad_count(), 6 + 5);
        assert_eq!(mesh_binary(&world, IVec3::ZERO).quad_count(), 6 + 5);
    }

    #[test]
    fn compact_vertices_keep_positions_exact() {
        assert_eq!(std::mem::size_of::<MeshVertex>(), 24);
        // Les coins entiers, de part et d'autre du chunk : exacts (pas de fente).
        for c in [-8.0, -1.0, 0.0, 17.0, 32.0, 33.0, 55.0] {
            let v = MeshVertex::new(Vec3::splat(c), [0.0, 1.0, 0.0], [1.0; 4], [1.0; 3], 0);
            assert_eq!(v.local_position(), Vec3::splat(c));
        }
        // La surface d'un fluide (un 255e de bloc) : à moins d'un millième près.
        let surface = 7.0 + 200.0 / 255.0;
        let v = MeshVertex::new(
            Vec3::new(0.0, surface, 0.0),
            [0.0; 3],
            [0.0; 4],
            [0.0; 3],
            0,
        );
        assert!((v.local_position().y - surface).abs() < 0.001);
        // Normale diagonale d'une plante, lumière et couleur sur 8 bits.
        let n = std::f32::consts::FRAC_1_SQRT_2;
        let v = MeshVertex::new(
            Vec3::ZERO,
            [n, 0.0, -n],
            [0.5, 0.0, 1.0, 1.0],
            [1.0, 0.0, 2.0 / 3.0],
            7,
        );
        assert!((v.normal() - Vec3::new(n, 0.0, -n)).length() < 0.01);
        assert_eq!(v.color, [128, 0, 255, 255]);
        assert!((v.light()[2] - 2.0 / 3.0).abs() < 0.01);
        assert_eq!(v.texture, 7);
    }

    #[test]
    fn enclosed_leaves_are_opaque_and_hide_their_neighbours_faces() {
        let leaves = id("core:oak_leaves");
        let mut world = World::new();
        for x in 1..4 {
            for y in 1..4 {
                for z in 1..4 {
                    world.set_block(IVec3::new(x, y, z), leaves);
                }
            }
        }
        let hood = || Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let all = Mesher::Culling.mesh(&hood().with_leaf_culling(false));
        let culled = Mesher::Culling.mesh(&hood());
        // Sans culling : 6 faces par feuille.
        assert_eq!(all.quad_count(), 27 * 6);
        // Le centre (2, 2, 2) est entouré : opaque. Les 6 faces de ses voisines tournées
        // vers lui disparaissent ; les siennes restent, remplies (pas de trous).
        assert_eq!(culled.quad_count(), 27 * 6 - 6);
        let centre = Vec3::splat(2.0);
        let filled: Vec<&[MeshVertex]> = culled
            .vertices
            .chunks(4)
            .filter(|q| q[0].texture & FLAG_FILLED != 0)
            .collect();
        assert_eq!(filled.len(), 6, "les 6 faces du centre");
        for quad in filled {
            assert_eq!(quad[0].texture & FLAG_CUTOUT, 0, "plus découpée");
            let middle = quad.iter().map(|v| culled.world_position(v)).sum::<Vec3>() / 4.0;
            assert!((middle - (centre + Vec3::splat(0.5))).abs().max_element() <= 0.5);
        }
    }

    #[test]
    fn water_optical_depth_is_shared_across_chunks_and_varies_with_the_bottom() {
        let mut world = World::new();
        let water = id("core:water");
        for x in 28..36 {
            for z in 4..16 {
                let floor = if z < 10 { 30 } else { 26 };
                world.set_block(IVec3::new(x, floor, z), stone());
                for y in floor + 1..=31 {
                    world.set_block(IVec3::new(x, y, z), water);
                }
            }
        }
        let boundary = |chunk| {
            let mesh = mesh_binary(&world, chunk);
            mesh.vertices
                .iter()
                .filter_map(|v| {
                    let p = mesh.world_position(v);
                    (v.texture & FLAG_WATER != 0 && v.normal().y > 0.9 && p.x == 32.0)
                        .then_some((p.z as i32, v.light[3]))
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let left = boundary(IVec3::ZERO);
        let right = boundary(IVec3::X);
        assert_eq!(left, right);
        assert_eq!(left[&5], water_depth_byte(1.0 - 32.0 / 255.0));
        assert_eq!(left[&15], water_depth_byte(4.0 - 32.0 / 255.0));
    }

    #[test]
    fn faces_between_water_blocks_are_hidden() {
        let water = id("core:water");
        let mut world = World::new();
        // Un bassin d'eau 4 × 1 × 4 : seulement le contour extérieur.
        for x in 0..4 {
            for z in 0..4 {
                world.set_block(IVec3::new(x, 5, z), water);
            }
        }
        let mesh = mesh_culled(&world, IVec3::ZERO);
        assert_eq!(
            mesh.quad_count(),
            16 + 16 + 4 * 4,
            "dessus, dessous, 4 côtés"
        );
        assert!(mesh.indices.is_empty(), "rien d'opaque");
    }

    #[test]
    fn missing_chunk_gives_empty_mesh() {
        let world = World::new();
        assert!(mesh_culled(&world, IVec3::ZERO).is_empty());
        assert!(mesh_greedy(&world, IVec3::ZERO).is_empty());
    }

    #[test]
    fn different_blocks_are_not_merged() {
        let mut world = world_with(&[IVec3::new(0, 0, 0)]);
        world.set_block(IVec3::new(1, 0, 0), grass());
        let greedy = mesh_greedy(&world, IVec3::ZERO);
        // Le dessus reste en deux quads : pierre et herbe n'ont pas la même couleur.
        assert_eq!(quads_facing(&greedy, Vec3::Y).len(), 2);
    }

    #[test]
    fn grass_border_uses_its_top_tint_in_all_meshers() {
        let mut world = World::new();
        let biomes = Arc::new(BiomeRegistry::builtin(world.registry()).unwrap());
        let savanna = biomes.id("core:savanna").unwrap();
        world.set_biomes(biomes);
        world.set_block(IVec3::splat(12), grass());
        world
            .chunk_mut(IVec3::ZERO)
            .set_biomes(vec![savanna.0; CHUNK_SIZE * CHUNK_SIZE]);
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mask = world.registry().def(grass()).side_tint;
        assert_ne!(mask, 0);
        for mesher in [Mesher::Culling, Mesher::Greedy, Mesher::Binary] {
            let mesh = mesher.mesh(&hood);
            let top = quads_facing(&mesh, Vec3::Y)[0][0].color;
            assert_ne!(top, [255; 4]);
            for vertex in mesh.vertices {
                let normal = vertex.normal();
                let side = normal.y == 0.0;
                assert_eq!(vertex.position[3], if side { mask } else { 0 });
                assert_eq!(vertex.color, if normal.y < 0.0 { [255; 4] } else { top });
                assert_eq!(vertex.texture & FLAG_GROUND != 0, normal.y >= 0.0);
            }
        }
    }

    #[test]
    fn corner_ambient_occlusion() {
        // Un sol de 3 × 3 et un bloc posé dessus, dans le coin (2, 1, 2).
        let mut blocks: Vec<IVec3> = (0..3)
            .flat_map(|x| (0..3).map(move |z| IVec3::new(x, 0, z)))
            .collect();
        blocks.push(IVec3::new(2, 1, 2));
        let world = world_with(&blocks);
        let mesh = mesh_culled(&world, IVec3::ZERO);
        let top_of = |x: f32, z: f32| {
            quads_facing(&mesh, Vec3::Y)
                .into_iter()
                .find(|q| {
                    q.iter().all(|v| {
                        v.local_position()[1] == 1.0
                            && (x..=x + 1.0).contains(&v.local_position()[0])
                            && (z..=z + 1.0).contains(&v.local_position()[2])
                    })
                })
                .unwrap()
        };
        // Le dessus du bloc central du sol (1, 0, 1) : son coin (2, 1, 2) touche le bloc
        // posé en diagonale (AO 2 sur 3), les trois autres sont dégagés.
        for v in top_of(1.0, 1.0) {
            let ao = v.light()[2];
            if v.local_position()[0] == 2.0 && v.local_position()[2] == 2.0 {
                assert!(
                    (ao - 2.0 / 3.0).abs() < 0.01,
                    "coin occulté par la diagonale : {ao}"
                );
            } else {
                assert_eq!(ao, 1.0, "coin dégagé en {:?}", v.local_position());
            }
        }
        // Le dessus du sol en (2, 0, 1), collé au bloc posé : ses deux coins côté z = 2
        // touchent un côté plein.
        let occluded = top_of(2.0, 1.0)
            .iter()
            .filter(|v| v.light()[2] < 1.0)
            .count();
        assert_eq!(occluded, 2);
    }

    #[test]
    fn greedy_does_not_merge_faces_with_different_light() {
        let mut world = world_with(&(0..8).map(|x| IVec3::new(x, 0, 0)).collect::<Vec<_>>());
        assert_eq!(
            quads_facing(&mesh_greedy(&world, IVec3::ZERO), Vec3::Y).len(),
            1,
            "même éclairage : un seul quad"
        );
        // De la lumière de torche au-dessus de la moitié de la rangée.
        for x in 0..4 {
            world.chunk_mut(IVec3::ZERO).set_block_light(x, 1, 0, 10);
        }
        let top = quads_facing(&mesh_greedy(&world, IVec3::ZERO), Vec3::Y).len();
        assert!(top >= 2, "deux éclairages, au moins deux quads : {top}");
    }

    #[test]
    fn greedy_and_culled_cover_the_same_surface() {
        let world = terrain(2);
        for chunk in [IVec3::ZERO, IVec3::new(1, 1, 1)] {
            let culled = mesh_culled(&world, chunk);
            let greedy = mesh_greedy(&world, chunk);
            // Chaque face 1×1 a une aire de 1, sauf les faces des fluides dont la surface
            // est plus basse que le haut du bloc : l'aire vaut au plus le nombre de faces.
            assert!(surface(&culled) <= culled.quad_count() as f32 + 0.01);
            assert!((surface(&greedy) - surface(&culled)).abs() < 0.5);
            assert!(greedy.quad_count() < culled.quad_count());
        }
    }

    /// Même règle que pour le cube instancié : sens anti-horaire vu de l'extérieur,
    /// sinon le backface culling du GPU cache la face. Vrai aussi pour les quads
    /// dont on a retourné la diagonale.
    #[test]
    fn triangles_face_outwards() {
        let world = terrain(1);
        for mesh in [
            mesh_culled(&world, IVec3::new(0, 1, 0)),
            mesh_greedy(&world, IVec3::new(0, 1, 0)),
        ] {
            for tri in mesh.indices.chunks(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]]
                    .map(|k| mesh.world_position(&mesh.vertices[k as usize]));
                let geometric = (b - a).cross(c - a).normalize();
                let declared = mesh.vertices[tri[0] as usize].normal();
                // Les plantes sont dessinées des deux côtés (un triangle par sens) : on
                // ne vérifie que les faces de cubes (normale sur un axe, sommets entiers).
                let plant = declared.abs().max_element() < 0.99 || a.y.fract().abs() > 0.001;
                if plant {
                    continue;
                }
                assert!(
                    geometric.dot(declared) > 0.99,
                    "triangle {tri:?} mal orienté"
                );
            }
        }
    }

    #[test]
    fn bounds_fit_the_mesh() {
        let world = world_with(&[IVec3::new(32, 0, 0)]);
        let mesh = mesh_greedy(&world, IVec3::X);
        assert_eq!(
            mesh.bounds(),
            Some((Vec3::new(32.0, 0.0, 0.0), Vec3::new(33.0, 1.0, 1.0)))
        );
        assert_eq!(ChunkMesh::default().bounds(), None);
    }

    #[test]
    fn a_slab_is_meshed_as_half_a_block_and_its_neighbours_keep_their_faces() {
        let registry = std::sync::Arc::new(crate::registry::tests::with_shapes());
        let slab = registry.id("test:slab").unwrap();
        let mut world = World::with_registry(registry);
        world.set_block(IVec3::new(5, 5, 5), slab);
        let mesh = mesh_culled(&world, IVec3::ZERO);
        assert_eq!(mesh.quad_count(), 6, "une boîte : six faces");
        // Aire : dessus + dessous = 2, quatre côtés de 1 x 0.5 = 2.
        assert!(
            (surface(&mesh) - 4.0).abs() < 1e-3,
            "aire {}",
            surface(&mesh)
        );
        let top = mesh
            .vertices
            .iter()
            .map(|v| mesh.world_position(v).y)
            .fold(f32::MIN, f32::max);
        assert!((top - 5.5).abs() < 1e-3, "haut à {top}");
        // Un cube collé à la dalle garde sa face contre elle (la dalle ne la cache pas).
        world.set_block(IVec3::new(6, 5, 5), stone());
        let both = mesh_culled(&world, IVec3::ZERO);
        assert_eq!(
            both.quad_count(),
            5 + 6,
            "la dalle perd sa face contre le cube (5), le cube garde les siennes (6)"
        );
    }

    #[test]
    fn plants_bend_from_their_foot_and_seaweed_follows_the_current() {
        let mut world = World::new();
        let foot = IVec3::new(4, 4, 4);
        world.set_block(foot, id("core:tall_grass_double"));
        world.set_block(foot + IVec3::Y, id("core:tall_grass_double_top"));
        world.set_block(IVec3::new(12, 4, 12), id("core:seaweed"));
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Greedy.mesh(&hood);
        let (mut grass, mut weed) = (Vec::new(), 0);
        for v in mesh.vertices.iter().filter(|v| v.texture & FLAG_PLANT != 0) {
            let p = mesh.world_position(v);
            if v.texture & FLAG_AQUATIC != 0 {
                assert!(p.x > 8.0, "seule l'algue suit le courant");
                weed += 1;
            } else {
                grass.push((p.y.round() as i32, v.light[3]));
            }
        }
        assert!(weed > 0);
        grass.sort_unstable();
        grass.dedup();
        // Le pied (y = 4) ne bouge pas ; les deux moitiés se rejoignent à y = 5 avec la même
        // prise au vent, et la pointe en a bien davantage.
        assert_eq!(grass, [(5, 89), (6, 217)]);
    }
}
