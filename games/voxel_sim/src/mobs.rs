//! Les créatures : leur description (chargée depuis des fichiers, comme les blocs) et
//! les systèmes ECS qui les font vivre.

pub mod aquatic;
pub mod brains;
pub mod breeding;
pub mod elites;
pub mod fleece;
pub mod flight;
pub mod horse_coats;
pub mod model;
pub mod mounts;
pub mod navigation;
pub mod pets;
pub mod projectiles;
pub mod sheep_colors;
pub mod spawning;
pub mod trading;
pub mod variants;
pub mod villagers;
pub mod voices;
pub mod waterfowl;
pub mod wildlife;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::shared::StreamerExt;
use anyhow::{Context as _, Result, bail};
use engine_ecs::{Entity, World};
use engine_voxel::{BlockRegistry, ChunkStreamer, PlayerBody, ray_aabb};
use glam::{IVec3, Vec2, Vec3};
use serde::Deserialize;

use crate::adventure::tiers::TierEffects;
use crate::components::{
    Collider, Flying, Health, Hurt, Impulse, Mob, MobAnim, MoveIntent, PreviousPosition, Transform,
    Velocity, Wander,
};
use crate::events::{self, EntityDied, EntitySpawned, PlayerAttacked, Tick};
use crate::mobs::navigation::{DangerBlocks, PathFollow, SEARCHES_PER_STEP, cell_of};
use crate::player::attributes::Pierce;
use crate::player::players::PlayerId;
use crate::player::survival::{Senses, SurvivalRules, Vitals};

/// Au plus ce nombre de créatures autour du joueur.
/// Distance d'apparition (entre les deux) et de disparition, en blocs.
const DESPAWN_DISTANCE: f32 = 96.0;
/// Distance à laquelle une créature hostile repère le joueur.
const CHASE_DISTANCE: f32 = 14.0;
/// À cette distance (blocs), un requin sent un nageur.
const AQUATIC_CHASE_DISTANCE: f32 = 22.0;

// ----- La description des créatures -----

pub use crate::mobs::model::MobPart;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MobFileEntry {
    id: String,
    name: String,
    health: f32,
    speed: f32,
    size: (f32, f32),
    #[serde(default)]
    hostile: bool,
    #[serde(default)]
    damage: f32,
    #[serde(default)]
    hops: bool,
    #[serde(default)]
    aquatic: bool,
    spawn_on: Vec<String>,
    parts: Vec<MobPart>,
    #[serde(default)]
    drops: Vec<MobDrop>,
    #[serde(default)]
    xp: (u32, u32),
    // L'apparition (voir `mobs/spawning.rs`) : tout est facultatif.
    #[serde(default)]
    light: Option<(u8, u8)>,
    #[serde(default)]
    when: crate::mobs::spawning::When,
    #[serde(default)]
    biomes: Vec<String>,
    #[serde(default)]
    group: Option<(u32, u32)>,
    #[serde(default)]
    weight: Option<u32>,
    #[serde(default)]
    dissolves: Option<bool>,
    #[serde(default)]
    ranged: Option<crate::mobs::projectiles::RangedDef>,
    #[serde(default)]
    breeds: Option<crate::mobs::breeding::BreedingDef>,
    /// Le script de son mod la dirige (`Mod::mobs`) au lieu de l'IA du jeu.
    #[serde(default)]
    brain: bool,
    #[serde(default)]
    armor: f32,
    #[serde(default)]
    armor_pierce: f32,
    /// Un boss : il ne devient jamais élite, et le vaincre compte pour les paliers du monde.
    #[serde(default)]
    boss: bool,
    /// Ses races (voir `mobs/variants.rs`).
    #[serde(default)]
    variants: Vec<crate::mobs::variants::VariantEntry>,
    /// Sa toison : on la tond, elle repousse (voir `mobs/fleece.rs`).
    #[serde(default)]
    fleece: Option<crate::mobs::fleece::FleeceDef>,
    /// Elle crache sur qui la frappe (voir `mobs/projectiles.rs`).
    #[serde(default)]
    spit: Option<crate::mobs::projectiles::RangedDef>,
    /// Elle a une robe de cheval, tirée à la naissance (voir `mobs/horse_coats.rs`).
    #[serde(default)]
    horse_coat: bool,
    /// On peut la monter (voir `mobs/mounts.rs`).
    #[serde(default)]
    mount: Option<crate::mobs::mounts::MountDef>,
    /// À cette distance (blocs), elle détale devant le joueur sans qu'on la frappe.
    #[serde(default)]
    skittish: Option<f32>,
    /// On peut l'apprivoiser : chat, chien (voir `mobs/pets.rs`).
    #[serde(default)]
    pet: Option<crate::mobs::pets::PetDef>,
    /// Elle nage à la surface de l'eau et y va d'elle-même (canards, oies, manchots, phoques).
    #[serde(default)]
    swims: bool,
    /// Elle vole (voir `mobs/flight.rs`) : des oiseaux.
    #[serde(default)]
    flies: bool,
    /// Sa voix (voir `mobs/voices.rs`).
    #[serde(default)]
    sounds: crate::mobs::voices::MobSounds,
}

/// Ce que lâche une créature à sa mort : un objet, un nombre (min, max), une chance.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobDrop {
    pub item: String,
    pub count: (u32, u32),
    #[serde(default = "always")]
    pub chance: f32,
    /// Seule la variante de cet identifiant le laisse (les bois du cerf, pas de la biche).
    #[serde(default)]
    pub variant: Option<String>,
}

fn always() -> f32 {
    1.0
}

#[derive(Debug, Clone)]
pub struct MobDef {
    pub key: String,
    pub name: String,
    pub health: f32,
    pub speed: f32,
    pub width: f32,
    pub height: f32,
    pub hostile: bool,
    pub damage: f32,
    /// Ses points d'armure : ils retirent une part des dégâts des coups du joueur (voir
    /// `player/attributes.rs`). 0 par défaut.
    pub armor: f32,
    /// Les points d'armure du joueur que ses coups ignorent.
    pub armor_pierce: f32,
    pub hops: bool,
    pub aquatic: bool,
    /// Où et quand elle apparaît (voir `mobs/spawning.rs`).
    pub spawn: crate::mobs::spawning::SpawnRules,
    pub parts: Vec<MobPart>,
    /// Son butin (les objets sont vérifiés à la mort : ils peuvent venir d'un mod).
    pub drops: Vec<MobDrop>,
    /// L'expérience qu'elle rapporte (min, max).
    pub xp: (u32, u32),
    /// Une attaque à distance (voir `mobs/projectiles.rs`).
    pub ranged: Option<crate::mobs::projectiles::RangedDef>,
    /// Comment elle se reproduit (voir `mobs/breeding.rs`) ; `None` : elle ne le fait pas.
    pub breeds: Option<crate::mobs::breeding::BreedingDef>,
    /// Dirigée par le script de son mod (celui de l'espace de noms de son identifiant).
    pub brain: bool,
    /// Un boss (voir `mobs/elites.rs` et `adventure/tiers.rs`).
    pub boss: bool,
    /// Ses races, chacune avec son corps (voir `mobs/variants.rs`).
    pub variants: Vec<crate::mobs::variants::MobVariant>,
    /// Sa toison (voir `mobs/fleece.rs`) ; `None` : elle n'en a pas.
    pub fleece: Option<crate::mobs::fleece::FleeceDef>,
    /// Son crachat quand on la frappe : portée, intervalle, vitesse, dégâts, couleur.
    pub spit: Option<crate::mobs::projectiles::RangedDef>,
    /// Elle naît avec une robe de cheval (35 robes, voir `mobs/horse_coats.rs`).
    pub horse_coat: bool,
    /// Sa monture : vitesse, saut, apprivoisement, siège (voir `mobs/mounts.rs`).
    pub mount: Option<crate::mobs::mounts::MountDef>,
    /// La distance où elle prend peur du joueur et s'enfuit ; `None` : elle ne le craint pas.
    pub skittish: Option<f32>,
    /// Son apprivoisement (voir `mobs/pets.rs`) ; `None` : elle reste sauvage.
    pub pet: Option<crate::mobs::pets::PetDef>,
    /// Elle flotte et nage en surface (voir `mobs/waterfowl.rs`).
    pub swims: bool,
    /// Elle vole (voir `mobs/flight.rs`).
    pub flies: bool,
    /// Sa voix : cri, douleur, mort (voir `mobs/voices.rs`).
    pub sounds: crate::mobs::voices::MobSounds,
}

/// Toutes les créatures connues. Leur numéro (`Mob::kind`) est leur place dans la liste.
#[derive(Debug, Default, Clone)]
pub struct MobRegistry {
    defs: Vec<MobDef>,
    pub explorer: Vec<model::MobPart>,
}

impl MobRegistry {
    /// `assets/core/entities.ron`, puis `mods/<nom>/entities.ron` par ordre alphabétique.
    /// `assets/core/entities.ron`, puis celui de chaque mod dans l'ordre de chargement.
    pub fn load(assets: &Path, mods: &[(String, PathBuf)], blocks: &BlockRegistry) -> Result<Self> {
        let mut registry = Self::default();
        let avatar = assets.join("core/explorer.ron");
        registry.explorer = ron::from_str(&if avatar.exists() {
            std::fs::read_to_string(avatar)?
        } else {
            include_str!("../../../assets/core/explorer.ron").to_owned()
        })?;
        let core = assets.join("core").join("entities.ron");
        if core.exists() {
            registry.add_file("core", &core, blocks)?;
        }
        for (namespace, dir) in mods {
            let file = dir.join("entities.ron");
            if file.exists() {
                registry.add_file(namespace, &file, blocks)?;
            }
        }
        Ok(registry)
    }

    fn add_file(&mut self, namespace: &str, path: &Path, blocks: &BlockRegistry) -> Result<()> {
        let text = std::fs::read_to_string(path)?;
        self.add_source(namespace, &text, &path.display().to_string(), blocks)
    }

    pub fn add_source(
        &mut self,
        namespace: &str,
        text: &str,
        origin: &str,
        blocks: &BlockRegistry,
    ) -> Result<()> {
        let entries: Vec<MobFileEntry> =
            // `IMPLICIT_SOME` : un champ facultatif s'écrit `weight: 30`, sans `Some(...)`.
            ron::Options::default()
                .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
                .from_str(text)
                .with_context(|| format!("{origin} : fichier RON invalide"))?;
        for entry in entries {
            if !entry.id.starts_with(&format!("{namespace}:")) {
                bail!(
                    "{origin} : « {} » doit commencer par « {namespace}: »",
                    entry.id
                );
            }
            if self.defs.iter().any(|d| d.key == entry.id) {
                bail!(
                    "{origin} : la créature « {} » est définie deux fois",
                    entry.id
                );
            }
            let spawn_on = entry
                .spawn_on
                .iter()
                .map(|key| {
                    blocks
                        .id(key)
                        .with_context(|| format!("{origin} : bloc « {key} » inconnu"))
                })
                .collect::<Result<Vec<_>>>()?;
            // Une créature apparaît aussi là où vivent ses races.
            let mut biomes = entry.biomes;
            for variant in &entry.variants {
                for biome in &variant.biomes {
                    if !biomes.contains(biome) {
                        biomes.push(biome.clone());
                    }
                }
            }
            if entry.variants.len() > u8::MAX as usize - 1 {
                bail!("{origin} : « {} » a trop de variantes", entry.id);
            }
            self.defs.push(MobDef {
                key: entry.id,
                name: entry.name,
                health: entry.health,
                speed: entry.speed,
                width: entry.size.0,
                height: entry.size.1,
                hostile: entry.hostile,
                damage: entry.damage,
                armor: entry.armor,
                armor_pierce: entry.armor_pierce,
                hops: entry.hops,
                aquatic: entry.aquatic,
                spawn: crate::mobs::spawning::SpawnRules {
                    on: spawn_on,
                    // Par défaut : les hostiles dans le noir, les autres au jour.
                    light: entry
                        .light
                        .unwrap_or(if entry.hostile { (0, 7) } else { (9, 15) }),
                    when: entry.when,
                    biomes,
                    group: entry.group.unwrap_or((1, 1)),
                    weight: entry.weight.unwrap_or(10),
                    dissolves: entry.dissolves.unwrap_or(entry.hostile),
                },
                parts: entry.parts,
                drops: entry.drops,
                xp: entry.xp,
                ranged: entry.ranged,
                breeds: entry.breeds,
                brain: entry.brain,
                boss: entry.boss,
                variants: entry
                    .variants
                    .into_iter()
                    .map(|v| v.load(namespace))
                    .collect(),
                fleece: entry.fleece,
                spit: entry.spit,
                horse_coat: entry.horse_coat,
                mount: entry.mount,
                skittish: entry.skittish,
                pet: entry.pet,
                swims: entry.swims,
                flies: entry.flies,
                sounds: entry.sounds.qualify(namespace),
            });
        }
        Ok(())
    }

    /// Les sons cités par les créatures.
    pub fn voice_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .defs
            .iter()
            .flat_map(|def| {
                def.sounds.keys().chain(
                    def.variants
                        .iter()
                        .filter_map(|v| v.sounds.as_ref())
                        .flat_map(|sounds| sounds.keys()),
                )
            })
            .cloned()
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }

    /// Ajoute les surfaces des créatures après celles des blocs, pour le pack actif.
    pub fn bind_textures(&mut self, blocks: &mut BlockRegistry) {
        model::bind_textures(&mut self.explorer, "core", blocks);
        for def in &mut self.defs {
            let namespace = def.key.split_once(':').unwrap().0;
            crate::mobs::model::bind_textures(&mut def.parts, namespace, blocks);
            for variant in &mut def.variants {
                crate::mobs::model::bind_textures(&mut variant.parts, namespace, blocks);
            }
        }
    }

    /// Les identifiants des types de créatures, dans l'ordre de leur numéro.
    pub fn keys(&self) -> Vec<String> {
        self.defs.iter().map(|d| d.key.clone()).collect()
    }

    pub fn by_key(&self, key: &str) -> Option<&MobDef> {
        self.defs.iter().find(|d| d.key == key)
    }

    pub fn get(&self, kind: u32) -> Option<&MobDef> {
        self.defs.get(kind as usize)
    }

    pub fn id(&self, key: &str) -> Option<u32> {
        self.defs
            .iter()
            .position(|d| d.key == key)
            .map(|i| i as u32)
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

// ----- Les ressources partagées par les systèmes -----

/// La durée d'un pas de simulation (1/60 s).
#[derive(Debug, Clone, Copy)]
pub struct FixedDt(pub f32);

/// Les entités de tous les joueurs, dans l'ordre d'arrivée : le joueur local est le premier. Le
/// jeu la tient à jour (voir `player/players.rs`). Les systèmes qui visent « le joueur » prennent
/// le plus proche (voir [`player_spots`] et [`nearest_spot`]).
#[derive(Debug, Clone, Default)]
pub struct PlayerEntities(pub Vec<Entity>);

impl PlayerEntities {
    /// Le joueur local, celui de la fenêtre.
    pub fn local(&self) -> Option<Entity> {
        self.0.first().copied()
    }
}

/// Où est un joueur, pour les systèmes de créatures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSpot {
    pub entity: Entity,
    /// La position de ses pieds.
    pub position: Vec3,
    /// Il lui reste de la vie : un joueur mort n'est plus visé tant qu'un autre vit.
    pub alive: bool,
}

/// La position de chaque joueur (ceux qui n'ont plus de position sont ignorés).
pub fn player_spots(world: &World) -> Vec<PlayerSpot> {
    world
        .resource::<PlayerEntities>()
        .0
        .iter()
        .filter(|&&entity| !world.has::<crate::components::Hidden>(entity))
        .filter_map(|&entity| {
            let position = world.get::<Transform>(entity)?.position;
            let alive = world.get::<Health>(entity).is_none_or(|h| h.current > 0.0);
            Some(PlayerSpot {
                entity,
                position,
                alive,
            })
        })
        .collect()
}

/// Le joueur le plus proche de `from` parmi ceux qui vivent ; s'ils sont tous morts, le plus
/// proche tout court (avec un seul joueur, c'est donc toujours lui).
pub fn nearest_spot(spots: &[PlayerSpot], from: Vec3) -> Option<&PlayerSpot> {
    let closest = |alive_only: bool| {
        spots
            .iter()
            .filter(|s| s.alive || !alive_only)
            .min_by(|a, b| {
                let da = a.position.distance_squared(from);
                let db = b.position.distance_squared(from);
                da.total_cmp(&db)
            })
    };
    closest(true).or_else(|| closest(false))
}

/// La position du joueur le plus proche de `from`.
pub fn nearest_position(spots: &[PlayerSpot], from: Vec3) -> Option<Vec3> {
    nearest_spot(spots, from).map(|s| s.position)
}

/// Un générateur pseudo-aléatoire pour l'IA et l'apparition (xorshift).
#[derive(Debug, Clone, Copy)]
pub struct GameRng(pub u64);

impl GameRng {
    pub fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Compteurs de la simulation.
#[derive(Debug, Clone, Copy, Default)]
pub struct SimClock {
    pub tick: u64,
    pub spawn_timer: f32,
    pub dissolve_timer: f32,
    /// Le nombre de passages d'apparition : il désigne le joueur dont c'est le tour.
    pub spawn_turn: usize,
}

// ----- Les systèmes -----

/// Le terrain autour de la boîte est-il chargé ? Sinon l'entité attend, gelée :
/// le monde n'y contient encore que de l'air et elle tomberait à travers le sol.
pub fn surroundings_ready(streamer: &ChunkStreamer, body: &PlayerBody) -> bool {
    let (min, max) = body.bounds();
    let first = engine_voxel::World::chunk_containing(min - Vec3::ONE);
    let last = engine_voxel::World::chunk_containing(max + Vec3::ONE);
    (first.x..=last.x).all(|x| {
        (first.y..=last.y)
            .all(|y| (first.z..=last.z).all(|z| streamer.is_generated(IVec3::new(x, y, z))))
    })
}

/// La physique de toutes les entités (joueur compris) : gravité, collisions, eau.
pub fn physics(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let centers: Vec<Vec3> = player_spots(world).iter().map(|s| s.position).collect();
    let shared = world.streamer();
    let streamer = shared.borrow();
    // La gravité de la dimension (un multiple de la normale).
    let gravity = engine_voxel::GRAVITY
        * world
            .get_resource::<crate::components::GravityScale>()
            .map_or(1.0, |g| g.0);
    // Les structures mobiles, s'il y en a : une entité qui s'y tient se déplace dans leur repère.
    let subs = world
        .get_resource::<crate::shared::SharedSubGrids>()
        .map(|s| s.0.clone());
    let subs = subs.as_ref().map(|s| s.borrow());
    world
        .query::<(
            &mut Transform,
            &mut PreviousPosition,
            &mut Velocity,
            &mut Collider,
            &MoveIntent,
        )>()
        .for_each(
            |entity, (transform, previous, velocity, collider, intent)| {
                // Le joueur d'une fenêtre se simule chez elle, même à bord d'une structure (voir
                // `net/predicted.rs`), sauf aux commandes ou en wagon.
                if world.has::<crate::components::Predicted>(entity)
                    && !world.has::<crate::components::Driving>(entity)
                    && !world.has::<crate::vehicles::carts::Riding>(entity)
                {
                    return;
                }
                previous.0 = transform.position;
                if world.has::<Flying>(entity)
                    || crate::mobs::spawning::asleep(world, entity, transform.position, &centers)
                {
                    return;
                }
                // Aux commandes d'une voiture, on reste à son poste.
                let seated = world.has::<crate::components::Driving>(entity);
                // Sur une structure : on simule dans son repère (elle peut tourner et avancer).
                let ride = world
                    .get::<crate::components::OnGrid>(entity)
                    .and_then(|g| subs.as_ref()?.get(g.0));
                if let Some(cell) = ride {
                    let grid = cell.borrow();
                    let mut body = PlayerBody::with_size(
                        grid.to_local(transform.position),
                        collider.width,
                        collider.height,
                    );
                    body.velocity = grid.direction_to_local(velocity.0);
                    body.on_ground = collider.on_ground;
                    body.gravity = gravity;
                    let walk = if seated { Vec3::ZERO } else { intent.walk };
                    body.step(
                        grid.world(),
                        grid.direction_to_local(walk),
                        intent.jump && !seated,
                        dt,
                    );
                    transform.position = grid.to_world(body.position);
                    velocity.0 = grid.direction_to_world(body.velocity);
                    collider.on_ground = body.on_ground;
                    collider.in_liquid = false;
                    return;
                }
                let mut body =
                    PlayerBody::with_size(transform.position, collider.width, collider.height);
                body.velocity = velocity.0;
                body.on_ground = collider.on_ground;
                // Pour savoir qu'elle vient d'entrer dans l'eau (éclaboussure, freinage).
                body.in_liquid = collider.in_liquid;
                body.exit_boost = collider.exit_boost;
                body.gravity = gravity;
                // Les nageurs de surface gardent environ la moitié du corps hors de l'eau.
                if let Some(mob) = world.get::<Mob>(entity)
                    && world
                        .resource::<Arc<MobRegistry>>()
                        .get(mob.kind)
                        .is_some_and(|def| def.swims)
                {
                    body.buoyancy = 2.0;
                }
                // Un cheval monté saute selon sa race (`mobs/mounts.rs`).
                if world.has::<crate::mobs::mounts::Ridden>(entity)
                    && let Some(gait) = world.get::<crate::mobs::mounts::Gait>(entity)
                {
                    body.jump_speed = gait.jump_speed(gravity);
                }
                body.impulse = world.get::<Impulse>(entity).map_or(Vec3::ZERO, |i| i.0);
                collider.frozen = !surroundings_ready(&streamer, &body);
                if collider.frozen {
                    velocity.0 = Vec3::ZERO;
                    return;
                }
                if world.has::<crate::components::Winged>(entity) {
                    crate::mobs::flight::step(&mut body, streamer.world(), intent.walk, dt);
                } else if !world.has::<crate::components::Aquatic>(entity)
                    || !crate::mobs::aquatic::step(&mut body, streamer.world(), intent.walk, dt)
                {
                    body.step(streamer.world(), intent.walk, intent.jump, dt);
                }
                // Les coques des structures l'arrêtent (voir `engine_voxel::push_out_of_hulls`).
                if let Some(subs) = subs.as_ref() {
                    for id in subs.ids() {
                        let grid = subs.get(id).expect("identifiant connu").borrow();
                        engine_voxel::push_out_of_hulls(&mut body, streamer.world(), [&*grid]);
                    }
                }
                transform.position = body.position;
                velocity.0 = body.velocity;
                if let Some(mut impulse) = world.get_mut::<Impulse>(entity) {
                    impulse.0 = body.impulse;
                }
                collider.on_ground = body.on_ground;
                collider.in_liquid = body.in_liquid;
                collider.splash = body.splash;
                collider.exit_boost = body.exit_boost;
            },
        );
}

/// Crée une créature et prévient les abonnés (`EntitySpawned`).
pub fn spawn_mob(world: &mut World, kind: u32, position: Vec3) -> Option<Entity> {
    spawn_mob_with_coat(world, kind, position, None)
}

/// Fait apparaître une créature par son identifiant, d'une race (`variants`) au choix : pour les
/// commandes `/summon`.
pub fn summon(world: &mut World, key: &str, breed: Option<&str>, at: Vec3) -> Result<Entity> {
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let kind = registry
        .id(key)
        .with_context(|| format!("créature inconnue « {key} »"))?;
    let def = registry.get(kind).unwrap();
    // Pour un cheval, « race » est sa robe : `couleur` ou `couleur:marque` (bay:blaze).
    let horse_coat = match breed.filter(|_| def.horse_coat) {
        None => None,
        Some(text) => Some(
            crate::mobs::horse_coats::HorseCoat::parse(text)
                .with_context(|| format!("robe inconnue « {text} » (essayez bay ou gray:pied)"))?,
        ),
    };
    let variant = match breed.filter(|_| !def.horse_coat) {
        None => 0,
        Some(id) => def.variant_id(id).with_context(|| {
            let ids: Vec<_> = def.variants.iter().map(|v| v.id.as_str()).collect();
            format!("race inconnue « {id} » (connues : {})", ids.join(", "))
        })?,
    };
    let entity = spawn_mob(world, kind, at).context("impossible ici")?;
    if variant > 0 {
        world.insert(entity, crate::mobs::variants::Variant(variant));
    }
    if let Some(coat) = horse_coat {
        world.insert(entity, coat);
    }
    Ok(entity)
}

/// Une naissance peut fournir une couleur héritée ; les apparitions ordinaires la tirent au sort.
pub fn spawn_mob_with_coat(
    world: &mut World,
    kind: u32,
    position: Vec3,
    inherited: Option<crate::mobs::sheep_colors::SheepCoat>,
) -> Option<Entity> {
    let def = world.resource::<Arc<MobRegistry>>().get(kind)?.clone();
    // Un hostile naît plus robuste aux paliers hauts du monde (voir `adventure/tiers.rs`).
    let health = if def.hostile {
        def.health
            * world
                .get_resource::<TierEffects>()
                .map_or(1.0, |t| t.health)
    } else {
        def.health
    };
    let entity = world.spawn((
        Transform { position, yaw: 0.0 },
        PreviousPosition(position),
        Velocity::default(),
        Collider::new(def.width, def.height),
        MoveIntent::default(),
        Health::full(health),
        Mob { kind },
        Wander::default(),
    ));
    // À part : un « bundle » prend au plus 8 composants.
    world.insert(entity, PathFollow::default());
    world.insert(entity, MobAnim::default());
    if let Some(fleece) = def.fleece {
        let coat = inherited.unwrap_or_else(|| {
            crate::mobs::sheep_colors::SheepCoat::choose_in(
                fleece.coats,
                world.resource_mut::<GameRng>().next_f32(),
            )
        });
        log::debug!("{} : {} ({})", def.key, coat.data().name, coat.data().id);
        world.insert(entity, coat);
    }
    if def.horse_coat {
        let (roll_color, roll_mark) = {
            let mut rng = world.resource_mut::<GameRng>();
            (rng.next_f32(), rng.next_f32())
        };
        world.insert(
            entity,
            crate::mobs::horse_coats::HorseCoat::choose(roll_color, roll_mark),
        );
    }
    if def.mount.is_some() {
        crate::mobs::mounts::init(world, entity, None);
    }
    if def.aquatic {
        world.insert(entity, crate::components::Aquatic);
    }
    if def.flies {
        world.insert(entity, crate::components::Winged);
    }
    let rules = world.resource::<Arc<SurvivalRules>>().clone();
    world.insert(entity, MobVitals(Vitals::new(&rules)));
    events::send(
        world,
        EntitySpawned {
            entity,
            kind: def.key,
        },
    );
    Some(entity)
}

/// Le joueur (en jeu) à qui appartient un familier.
fn pet_owner<'a>(world: &World, spots: &'a [PlayerSpot], uuid: u128) -> Option<&'a PlayerSpot> {
    spots.iter().find(|s| {
        world
            .get::<crate::components::PlayerUuid>(s.entity)
            .is_some_and(|u| u.0 == uuid)
    })
}

/// L'IA : chacune choisit un but (poursuivre le joueur, fuir après un coup, errer vers
/// un point proche, ou rester là), puis suit un chemin vers lui (`mobs/navigation.rs`).
pub fn wander(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let spots = player_spots(world);
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let danger = world.resource::<Arc<DangerBlocks>>().clone();
    let shared = world.streamer();
    let streamer = shared.borrow();
    let mut rng = world.resource_mut::<GameRng>();
    // Au plus tant de recherches de chemin à ce pas, pour toutes les créatures.
    let mut searches = SEARCHES_PER_STEP;
    world
        .query::<(
            &mut Transform,
            &mut Wander,
            &mut MoveIntent,
            &Mob,
            &Collider,
            &mut PathFollow,
        )>()
        .for_each(
            |entity, (transform, wander, intent, mob, collider, follow)| {
                let Some(def) = registry.get(mob.kind) else {
                    return;
                };
                // Une créature à comportement est dirigée par son script (`mobs/brains.rs`).
                if def.brain {
                    return;
                }
                // Un cheval monté obéit à son cavalier (`mobs/mounts.rs`).
                if world.has::<crate::mobs::mounts::Ridden>(entity) {
                    return;
                }
                // Un familier laissé loin derrière rejoint son maître, même hors de la zone de
                // simulation (voir `mobs/pets.rs`).
                if let Some(pet) = world.get::<crate::mobs::pets::Pet>(entity).map(|p| *p)
                    && !pet.sitting
                    && let Some(owner) = pet_owner(world, &spots, pet.owner)
                    && crate::mobs::spawning::horizontal_distance(
                        owner.position,
                        transform.position,
                    ) > crate::mobs::pets::TELEPORT
                {
                    transform.position = owner.position;
                    follow.clear();
                    return;
                }
                let position = transform.position;
                // Le joueur le plus proche : sa cible, son regard, ce qu'elle fuit.
                let target = nearest_position(&spots, position);
                // Loin du joueur : elle ne pense pas (zone de simulation).
                if target.is_some_and(|t| {
                    crate::mobs::spawning::horizontal_distance(t, position)
                        > crate::mobs::spawning::SIM_DISTANCE
                }) {
                    intent.walk = Vec3::ZERO;
                    intent.jump = false;
                    return;
                }
                wander.timer -= dt;
                wander.panic = (wander.panic - dt).max(0.0);
                wander.attack_cooldown = (wander.attack_cooldown - dt).max(0.0);
                if def.aquatic {
                    // Un requin ne chasse que qui est à l'eau, et de près.
                    let hunted = target.filter(|t| {
                        def.hostile
                            && t.distance(position) < AQUATIC_CHASE_DISTANCE
                            && crate::mobs::aquatic::wet(streamer.world(), *t)
                    });
                    // Ou une proie blessée dont il sent le sang (`mobs/wildlife.rs`).
                    let hunted = hunted.or_else(|| {
                        world
                            .get::<crate::mobs::wildlife::BloodScent>(entity)
                            .map(|b| b.at)
                    });
                    let direction = hunted
                        .and_then(|t| {
                            crate::mobs::aquatic::toward(
                                streamer.world(),
                                position,
                                collider,
                                t + Vec3::Y * 0.9,
                            )
                        })
                        .unwrap_or_else(|| {
                            crate::mobs::aquatic::wander(
                                streamer.world(),
                                position,
                                collider,
                                wander,
                                &mut rng,
                                target,
                            )
                        });
                    intent.walk =
                        direction * def.speed * if wander.panic > 0.0 { 1.5 } else { 1.0 };
                    intent.jump = false;
                    if direction.x != 0.0 || direction.z != 0.0 {
                        let wanted = direction.z.atan2(direction.x);
                        transform.yaw += wrap_angle(wanted - transform.yaw) * (dt * 5.0).min(1.0);
                    }
                    return;
                }
                // Un oiseau vole : son IA et sa physique sont à lui (`mobs/flight.rs`).
                if def.flies {
                    if let (Some(fear), Some(t)) = (def.skittish, target)
                        && t.distance(position) < fear
                    {
                        wander.panic = wander.panic.max(2.0);
                    }
                    let direction = crate::mobs::flight::wander(
                        streamer.world(),
                        position,
                        collider,
                        wander,
                        &mut rng,
                        target,
                    );
                    intent.walk =
                        direction * def.speed * if wander.panic > 0.0 { 1.4 } else { 1.0 };
                    intent.jump = false;
                    if direction.x != 0.0 || direction.z != 0.0 {
                        let wanted = direction.z.atan2(direction.x);
                        transform.yaw += wrap_angle(wanted - transform.yaw) * (dt * 6.0).min(1.0);
                    }
                    return;
                }
                // Une proie farouche prend peur dès que le joueur s'approche.
                if let (Some(fear), Some(t)) = (def.skittish, target)
                    && !world.has::<crate::mobs::pets::Pet>(entity)
                    && wander.panic < 1.0
                    && t.distance(position) < fear
                {
                    wander.panic = 3.0;
                }
                // Un nageur de surface va à l'eau, nage, et revient parfois à la rive.
                if def.swims
                    && let Some(direction) = crate::mobs::waterfowl::steer(
                        streamer.world(),
                        position,
                        collider,
                        wander,
                        &mut rng,
                        dt,
                    )
                {
                    let speed = if wander.panic > 0.0 { 1.5 } else { 1.0 } * def.speed;
                    intent.walk = direction * speed;
                    intent.jump = false;
                    wander.direction = direction;
                    if direction != Vec3::ZERO {
                        let wanted = direction.z.atan2(direction.x);
                        transform.yaw += wrap_angle(wanted - transform.yaw) * (dt * 6.0).min(1.0);
                    }
                    return;
                }
                // Un familier suit son maître, reste assis, ou poursuit un ennemi.
                let pet = world.get::<crate::mobs::pets::Pet>(entity).map(|p| *p);
                let mut pet_goal = None;
                let mut pet_runs = false;
                if let Some(pet) = pet {
                    if pet.sitting {
                        intent.walk = Vec3::ZERO;
                        intent.jump = false;
                        follow.clear();
                        return;
                    }
                    if let Some(owner) = pet_owner(world, &spots, pet.owner) {
                        let gap =
                            crate::mobs::spawning::horizontal_distance(owner.position, position);
                        if let Some(cell) = pet.target {
                            pet_goal = Some(cell);
                            pet_runs = true;
                        } else if gap > crate::mobs::pets::FOLLOW {
                            pet_goal = Some(cell_of(owner.position));
                            pet_runs = gap > crate::mobs::pets::RUN_FROM;
                        }
                    }
                }
                let chasing =
                    def.hostile && target.is_some_and(|t| t.distance(position) < CHASE_DISTANCE);

                // Le but.
                let goal = if chasing {
                    target.map(cell_of)
                } else if wander.panic > 0.0
                    && let Some(from) = target
                {
                    // Fuir : à l'opposé du joueur, à 8 blocs.
                    let away = Vec3::new(position.x - from.x, 0.0, position.z - from.z)
                        .normalize_or_zero();
                    Some(cell_of(position + away * 8.0))
                } else if pet.is_some() {
                    // Près de son maître, un familier reste là.
                    pet_goal
                } else {
                    // Un habitant reste près de chez lui : ses idées partent de sa maison.
                    let home = world.get::<crate::components::Home>(entity).map(|h| h.0);
                    if wander.timer <= 0.0 {
                        // Une nouvelle idée : un point proche, ou rester sur place.
                        wander.timer = 3.0 + rng.next_f32() * 4.0;
                        follow.wander_goal = if rng.next_f32() < 0.3 {
                            None
                        } else {
                            let angle = rng.next_f32() * std::f32::consts::TAU;
                            let distance = 3.0 + rng.next_f32() * 5.0;
                            let (center, distance) = match home {
                                Some(h) => (h, distance.min(5.0)),
                                None => (position, distance),
                            };
                            Some(cell_of(
                                center + Vec3::new(angle.cos(), 0.0, angle.sin()) * distance,
                            ))
                        };
                    }
                    // Trop loin de chez lui : il rentre.
                    if let Some(h) = home
                        && crate::mobs::spawning::horizontal_distance(h, position) > 10.0
                    {
                        follow.wander_goal = Some(cell_of(h));
                    }
                    follow.wander_goal
                };
                match goal {
                    Some(goal) if searches > 0 && follow.wants(goal, position) => {
                        let _span = engine_trace::span("créatures : chemin");
                        follow.plan(streamer.world(), &danger, position, collider.height, goal);
                        searches -= 1;
                    }
                    Some(_) => {}
                    None => follow.clear(),
                }

                // Marcher : le long du chemin ; tout près du joueur, droit sur lui.
                let close = target.filter(|t| chasing && t.distance(position) < 2.0);
                let (mut direction, path_jump) = match (follow.steer(position, dt), close) {
                    (_, Some(t)) => (
                        Vec3::new(t.x - position.x, 0.0, t.z - position.z).normalize_or_zero(),
                        false,
                    ),
                    (Some(step), None) => step,
                    (None, None) => (Vec3::ZERO, false),
                };
                // Un coup reçu : elle s'arrête un instant (le recul).
                if world.get::<Hurt>(entity).is_some_and(|h| h.timer > 0.2) {
                    direction = Vec3::ZERO;
                }
                // Une créature qui tire s'arrête à portée, face au joueur.
                if chasing && let (Some(ranged), Some(t)) = (def.ranged, target) {
                    let eye = crate::mobs::projectiles::eye_of(position, collider);
                    let aim_at = t + Vec3::Y * 1.2;
                    if crate::mobs::projectiles::holds_position(
                        &ranged,
                        streamer.world(),
                        eye,
                        aim_at,
                    ) {
                        direction = Vec3::ZERO;
                        let to = aim_at - position;
                        let wanted = to.z.atan2(to.x);
                        let delta = (wanted - transform.yaw + std::f32::consts::PI)
                            .rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        transform.yaw += delta * (dt * 8.0).min(1.0);
                    }
                }
                let speed = if wander.panic > 0.0 || pet_runs {
                    def.speed * 1.5
                } else {
                    def.speed
                } * crate::mobs::elites::speed_of(world, entity);
                intent.walk = direction * speed;
                wander.direction = direction;
                if direction != Vec3::ZERO {
                    // Se tourner doucement vers sa direction.
                    let wanted = direction.z.atan2(direction.x);
                    let delta = (wanted - transform.yaw + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    transform.yaw += delta * (dt * 8.0).min(1.0);
                }
                // Sauter : par bonds (slime), vers une case plus haute, ou devant un obstacle.
                let ahead = position + direction * (collider.width * 0.5 + 0.4) + Vec3::Y * 0.5;
                let blocked = streamer.world().is_solid(ahead.floor().as_ivec3());
                intent.jump = direction != Vec3::ZERO && (def.hops || path_jump || blocked);
            },
        );
}

/// L'état de survie d'une créature : chute, lave, feu (les mêmes règles que le joueur,
/// sans la noyade pour les terrestres ; les poissons perdent leur air hors de l'eau).
#[derive(Debug, Clone)]
pub struct MobVitals(pub Vitals);

/// Les créatures se blessent comme le joueur : une chute trop haute, la lave, le feu.
pub fn environment(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let centers: Vec<Vec3> = player_spots(world).iter().map(|s| s.position).collect();
    let rules = world.resource::<Arc<SurvivalRules>>().clone();
    let danger = world.resource::<Arc<DangerBlocks>>().clone();
    let shared = world.streamer();
    let streamer = shared.borrow();
    let mut hurt = Vec::new();
    world
        .query::<(&Transform, &Collider, &mut MobVitals)>()
        .for_each(|entity, (transform, collider, vitals)| {
            if crate::mobs::spawning::asleep(world, entity, transform.position, &centers) {
                return;
            }
            let voxels = streamer.world();
            let at = |dy: f32| voxels.block((transform.position + Vec3::Y * dy).floor().as_ivec3());
            let blocks = [at(0.2), at(collider.height * 0.6)];
            let fluid_damage = blocks.iter().map(|b| danger.damage(*b)).fold(0.0, f32::max);
            let in_water = blocks
                .iter()
                .any(|b| voxels.registry().def(*b).liquid && danger.damage(*b) <= 0.0);
            let senses = Senses {
                feet_y: transform.position.y,
                on_ground: collider.on_ground,
                in_liquid: collider.in_liquid,
                in_water,
                head_under: world.has::<crate::components::Aquatic>(entity)
                    && !crate::mobs::aquatic::fits(
                        voxels,
                        transform.position,
                        collider.width,
                        collider.height,
                    ),
                fluid_damage,
                // Le feu compte déjà parmi les blocs dangereux (`fluid_damage`).
                in_fire: false,
                flying: false,
            };
            for (amount, cause) in vitals.0.step(&rules, senses, dt) {
                if vitals
                    .0
                    .hurt(&rules, amount, cause, 0.0, Pierce::NONE)
                    .is_some()
                {
                    hurt.push((entity, amount));
                }
            }
        });
    drop(streamer);
    for (entity, amount) in hurt {
        if let Some(mut health) = world.get_mut::<Health>(entity) {
            health.current -= amount;
        }
        world.insert(entity, Hurt { timer: 0.4 });
    }
}

/// Les créatures hostiles blessent le joueur au contact.
pub fn attack(world: &mut World) {
    // Ceux qui volent ne sont pas touchés.
    let spots: Vec<PlayerSpot> = player_spots(world)
        .into_iter()
        .filter(|s| !world.has::<Flying>(s.entity))
        .collect();
    if spots.is_empty() {
        return;
    }
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    world.query::<(&Transform, &mut Wander, &Mob)>().for_each(
        |entity, (transform, wander, mob)| {
            let Some(def) = registry.get(mob.kind) else {
                return;
            };
            if !def.hostile || wander.attack_cooldown > 0.0 {
                return;
            }
            // Elle frappe le joueur le plus proche, s'il est à portée.
            let Some(victim) = nearest_spot(&spots, transform.position) else {
                return;
            };
            if transform.position.distance(victim.position) >= def.width * 0.5 + 0.6 {
                return;
            }
            wander.attack_cooldown = 1.0;
            // Le jeu applique le coup (armure, invulnérabilité) : voir `player/survival.rs`.
            events::send(
                world,
                PlayerAttacked {
                    player: world.get::<PlayerId>(victim.entity).map(|id| *id),
                    amount: def.damage * crate::mobs::elites::damage_of(world, entity),
                    from: transform.position,
                    pierce: def.armor_pierce,
                },
            );
        },
    );
}

/// Les créatures sans vie meurent ; celles trop loin disparaissent ; les coups s'estompent.
pub fn cleanup(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let spots = player_spots(world);
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    world.query::<(&mut Hurt,)>().for_each(|entity, (hurt,)| {
        hurt.timer -= dt;
        if hurt.timer <= 0.0 {
            world.commands().remove::<Hurt>(entity);
        }
    });
    world
        .query::<(&Transform, &Health, &Mob)>()
        .for_each(|entity, (transform, health, mob)| {
            if health.current <= 0.0 {
                let kind = registry
                    .get(mob.kind)
                    .map(|d| d.key.clone())
                    .unwrap_or_default();
                events::send(
                    world,
                    EntityDied {
                        entity,
                        kind,
                        position: transform.position,
                        elite: crate::mobs::elites::of(world, entity),
                        coat: world
                            .get::<crate::mobs::sheep_colors::SheepCoat>(entity)
                            .map(|c| *c),
                        shorn: world.has::<crate::mobs::fleece::Shorn>(entity),
                        saddled: world.has::<crate::mobs::mounts::Saddled>(entity),
                        killer: world
                            .get::<crate::player::players::LastHitBy>(entity)
                            .map(|k| k.0),
                        variant: world
                            .get::<crate::mobs::variants::Variant>(entity)
                            .map_or(0, |v| v.0),
                    },
                );
                world.commands().despawn(entity);
            } else if spots
                .iter()
                .all(|s| transform.position.distance(s.position) > DESPAWN_DISTANCE)
                && !world.has::<crate::mobs::mounts::Tamed>(entity)
                && !world.has::<crate::mobs::pets::Pet>(entity)
            {
                // Loin de tous les joueurs : elle disparaît.
                world.commands().despawn(entity);
            }
        });
}

/// Compte les pas de simulation et l'annonce (`Tick`).
pub fn tick(world: &mut World) {
    let tick = {
        let mut clock = world.resource_mut::<SimClock>();
        clock.tick += 1;
        clock.tick
    };
    events::send(world, Tick(tick));
}

// ----- Interaction et rendu -----

/// La créature la plus proche touchée par le rayon, avant `max` blocs.
pub fn hit_mob(world: &World, origin: Vec3, dir: Vec3, max: f32) -> Option<(Entity, f32)> {
    let mut best: Option<(Entity, f32)> = None;
    world
        .query::<(&Transform, &Collider, &Mob)>()
        .for_each(|entity, (transform, collider, _)| {
            let half = Vec3::new(collider.width / 2.0, 0.0, collider.width / 2.0);
            // Un cavalier ne vise pas sa monture : son regard part de dessus.
            if world.has::<crate::mobs::mounts::Ridden>(entity)
                && (origin.x - transform.position.x).abs() < half.x + 0.3
                && (origin.z - transform.position.z).abs() < half.z + 0.3
            {
                return;
            }
            let min = transform.position - half;
            let max_corner = transform.position + half + Vec3::Y * collider.height;
            if let Some(t) = ray_aabb(origin, dir, min, max_corner)
                && t <= max
                && best.is_none_or(|(_, b)| t < b)
            {
                best = Some((entity, t));
            }
        });
    best
}

/// Un coup : des dégâts, un petit bond en arrière, un éclair rouge.
/// Renvoie `false` si le coup tombe pendant son invulnérabilité (juste après un autre
/// coup) : cliquer très vite ne tue pas plus vite.
pub fn damage_mob(world: &mut World, entity: Entity, amount: f32, from: Vec3) -> bool {
    if world.get::<Hurt>(entity).is_some_and(|h| h.timer > 0.0) {
        return false;
    }
    if let Some(mut health) = world.get_mut::<Health>(entity) {
        health.current -= amount;
    }
    // Le recul : un petit bond, et une poussée qui s'amortit (voir `PlayerBody::impulse`).
    if let Some(mut velocity) = world.get_mut::<Velocity>(entity) {
        velocity.0.y = 5.0;
    }
    world.insert(
        entity,
        Impulse(Vec3::new(from.x, 0.0, from.z).normalize_or_zero() * 5.0),
    );
    world.insert(entity, Hurt { timer: 0.4 });
    // Un animal fuit ; une créature hostile, elle, ne recule pas.
    let hostile = world
        .get::<Mob>(entity)
        .and_then(|m| {
            world
                .resource::<Arc<MobRegistry>>()
                .get(m.kind)
                .map(|d| d.hostile)
        })
        .unwrap_or(true);
    if !hostile && let Some(mut wander) = world.get_mut::<Wander>(entity) {
        wander.panic = 4.0;
    }
    crate::mobs::projectiles::spit_back(world, entity);
    crate::mobs::voices::hurt(world, entity);
    true
}

/// À quelle distance (blocs) une créature remarque le joueur et peut tourner la tête vers lui ; une
/// hostile le suit de plus loin.
const LOOK_RANGE: f32 = 8.0;
const LOOK_RANGE_HOSTILE: f32 = 16.0;
/// De combien la tête peut se tourner de chaque côté (radians).
const LOOK_LIMIT: f32 = 1.1;
/// La phase avance de tant de radians par bloc parcouru.
const PHASE_PER_BLOCK: f32 = 5.0;

fn wrap_angle(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Anime les créatures : la marche (pattes et bras) suit leur vitesse ; la tête se tourne vers le
/// joueur quand il est près, par moments (une créature ne le fixe pas sans cesse), ou fait un petit
/// coup d'œil au hasard.
pub fn animate(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let spots = player_spots(world);
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let mut rng = world.resource_mut::<GameRng>();
    world
        .query::<(&Transform, &Velocity, &Mob, &mut MobAnim)>()
        .for_each(|_, (transform, velocity, mob, anim)| {
            let target = nearest_position(&spots, transform.position);
            let Some(def) = registry.get(mob.kind) else {
                return;
            };
            let speed = Vec2::new(velocity.0.x, velocity.0.z).length();
            let goal = (speed / def.speed.max(0.5)).min(1.4);
            anim.stride += (goal - anim.stride) * (1.0 - (-10.0 * dt).exp());
            anim.phase = (anim.phase
                + dt * (speed + if def.aquatic { 0.4 } else { 0.0 }) * PHASE_PER_BLOCK)
                % std::f32::consts::TAU;

            // Le regard : près du joueur, la créature s'y intéresse un moment, puis passe à autre
            // chose.
            let to = target.map(|t| t - transform.position);
            let range = if def.hostile {
                LOOK_RANGE_HOSTILE
            } else {
                LOOK_RANGE
            };
            let near = to.is_some_and(|d| Vec2::new(d.x, d.z).length() < range);
            anim.timer -= dt;
            if anim.timer <= 0.0 {
                anim.attending = near && (def.hostile || rng.next_f32() < 0.6);
                anim.timer = if anim.attending {
                    2.0 + rng.next_f32() * 3.0
                } else {
                    1.5 + rng.next_f32() * 3.5
                };
                anim.glance = if rng.next_f32() < 0.5 {
                    (rng.next_f32() - 0.5) * 0.9
                } else {
                    0.0
                };
            }
            let wanted = match to {
                Some(d) if anim.attending && near => {
                    wrap_angle(d.z.atan2(d.x) - transform.yaw).clamp(-LOOK_LIMIT, LOOK_LIMIT)
                }
                _ => anim.glance,
            };
            anim.look += wrap_angle(wanted - anim.look) * (1.0 - (-6.0 * dt).exp());
        });
}

/// Nombre de créatures par type (pour l'inspecteur).
pub fn census(world: &World) -> HashMap<u32, usize> {
    let mut counts = HashMap::new();
    world.query::<(&Mob,)>().for_each(|_, (mob,)| {
        *counts.entry(mob.kind).or_default() += 1;
    });
    counts
}

#[cfg(any(test, feature = "testing"))]
#[allow(unused_imports)]
pub mod tests {
    use super::*;
    use engine_ecs::{EventReader, Events};
    use engine_voxel::{StreamingConfig, TerrainGenerator};

    pub fn blocks() -> Arc<BlockRegistry> {
        Arc::new(crate::test_registry())
    }

    pub fn repo() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn core_and_mod_mobs_load() {
        let registry = MobRegistry::load(
            &repo().join("assets"),
            &[("example".into(), repo().join("mods/example"))],
            &blocks(),
        )
        .unwrap();
        let pig = registry.get(registry.id("core:pig").unwrap()).unwrap();
        assert!(!pig.hostile && pig.parts.len() > 3);
        let slime = registry.get(registry.id("example:slime").unwrap()).unwrap();
        assert!(slime.hostile && slime.hops);
    }

    #[test]
    fn duplicate_or_foreign_mobs_are_refused() {
        let blocks = blocks();
        let mut registry = MobRegistry::default();
        let entry = |id: &str| {
            format!(
                r#"[(id: "{id}", name: "X", health: 1.0, speed: 1.0, size: (1.0, 1.0), spawn_on: [], parts: [])]"#
            )
        };
        registry
            .add_source("test", &entry("test:a"), "t", &blocks)
            .unwrap();
        assert!(
            registry
                .add_source("test", &entry("test:a"), "t", &blocks)
                .is_err()
        );
        assert!(
            registry
                .add_source("test", &entry("core:b"), "t", &blocks)
                .is_err()
        );
    }

    /// Un petit monde ECS avec un terrain chargé autour de l'origine.
    pub fn sim() -> World {
        sim_at(Vec3::new(5.0, 40.0, 5.0), 5)
    }

    /// Le même monde, chargé autour de `center`, avec cette graine.
    pub fn sim_at(center: Vec3, seed: u32) -> World {
        let blocks = blocks();
        let mut streamer = ChunkStreamer::new(
            TerrainGenerator::with_registry(seed, blocks.clone()).unwrap(),
            StreamingConfig {
                view_radius: 2,
                ..StreamingConfig::default()
            },
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            streamer.update(center);
            while streamer.next_event().is_some() {}
            if streamer.is_idle() {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let mut world = World::new();
        let mobs = MobRegistry::load(
            &repo().join("assets"),
            &[("example".into(), repo().join("mods/example"))],
            &blocks,
        )
        .unwrap();
        world.insert_resource(crate::shared::SharedStreamer(std::rc::Rc::new(
            std::cell::RefCell::new(streamer),
        )));
        world.insert_resource(Arc::new(mobs));
        world.insert_resource(FixedDt(1.0 / 60.0));
        world.insert_resource(GameRng(7));
        world.insert_resource(SimClock::default());
        world.insert_resource(crate::mobs::spawning::Sky::default());
        world.insert_resource(crate::mobs::spawning::Difficulty(1));
        world.insert_resource(Arc::new(DangerBlocks::default()));
        world.insert_resource(Arc::new(SurvivalRules::default()));
        events::register(&mut world);
        let player = world.spawn((Transform::default(), Flying));
        world.insert(player, PlayerId(0));
        world.insert_resource(PlayerEntities(vec![player]));
        world
    }

    #[test]
    fn a_mob_falls_and_lands_without_going_through_the_ground() {
        let mut world = sim();
        // Une colonne de terre ferme près de l'origine (pas un lac : le cochon y flotterait).
        let (x, z) = world
            .streamer()
            .borrow()
            .generator()
            .find_column(5, 5, 2, 48, |c| c.height > engine_voxel::SEA_LEVEL + 1)
            .expect("de la terre près de l'origine");
        let ground = world.streamer().borrow().generator().column(x, z).height;
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        let mob = spawn_mob(
            &mut world,
            pig,
            Vec3::new(x as f32 + 0.5, ground as f32 + 10.0, z as f32 + 0.5),
        )
        .unwrap();
        for _ in 0..240 {
            physics(&mut world);
        }
        let position = world.get::<Transform>(mob).unwrap().position;
        let collider = *world.get::<Collider>(mob).unwrap();
        assert!(collider.on_ground);
        // Les grottes peuvent percer la surface, et un arbre ou un buisson peut le couvrir : le
        // cochon est au plus sur le bloc solide le plus haut de la colonne.
        let top = (ground..ground + 32)
            .rev()
            .find(|&y| {
                world
                    .streamer()
                    .borrow()
                    .world()
                    .is_solid(glam::IVec3::new(x, y, z))
            })
            .unwrap_or(ground);
        assert!(
            position.y <= top as f32 + 1.01 && position.y > 1.0,
            "y = {}",
            position.y
        );
        assert!(
            world
                .streamer()
                .borrow()
                .world()
                .is_solid((position - Vec3::Y * 0.5).floor().as_ivec3())
        );
    }

    #[test]
    fn far_mobs_sleep_outside_the_simulation_zone() {
        let mut world = sim();
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        // Le joueur à l'origine ; le cochon à 60 blocs, dans le terrain chargé, en l'air.
        let mob = spawn_mob(&mut world, pig, Vec3::new(60.5, 120.0, 5.5)).unwrap();
        for _ in 0..30 {
            physics(&mut world);
        }
        assert_eq!(
            world.get::<Transform>(mob).unwrap().position.y,
            120.0,
            "endormi"
        );
        // Le joueur s'approche : il tombe.
        let player = world.resource::<PlayerEntities>().0[0];
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(50.0, 80.0, 5.0);
        for _ in 0..30 {
            physics(&mut world);
        }
        assert!(
            world.get::<Transform>(mob).unwrap().position.y < 119.0,
            "réveillé"
        );
    }

    /// Le jour, des cochons ; la nuit, des slimes (le mod d'exemple), jamais l'inverse.
    #[test]
    fn day_spawns_land_animals_and_monsters_only_in_the_dark() {
        // (hostiles au jour, hostiles dans le noir, animaux) : la lumière du ciel à
        // l'endroit où chacune est apparue, en plein jour.
        let census = |world: &World| {
            let registry = world.resource::<Arc<MobRegistry>>().clone();
            let shared = world.streamer();
            let streamer = shared.borrow();
            let mut found = (0, 0, 0);
            world
                .query::<(&Transform, &Mob)>()
                .for_each(|_, (transform, mob)| {
                    if registry.get(mob.kind).is_some_and(|d| d.hostile) {
                        let (sky, block) = streamer
                            .world()
                            .light((transform.position + Vec3::Y * 0.5).floor().as_ivec3());
                        if crate::mobs::spawning::effective_light(sky, block, 1.0) > 7 {
                            found.0 += 1;
                        } else {
                            found.1 += 1;
                        }
                    } else if registry.get(mob.kind).is_some_and(|d| !d.aquatic) {
                        found.2 += 1;
                    }
                });
            found
        };
        for night in [false, true] {
            let mut world = sim();
            let player = world.resource::<PlayerEntities>().0[0];
            world.get_mut::<Transform>(player).unwrap().position = Vec3::new(5.0, 70.0, 5.0);
            *world.resource_mut::<crate::mobs::spawning::Sky>() = crate::mobs::spawning::Sky {
                daylight: if night { 0.1 } else { 1.0 },
                night,
            };
            for _ in 0..400 {
                world.resource_mut::<SimClock>().spawn_timer = 0.0;
                crate::mobs::spawning::spawn(&mut world);
                world.apply_commands();
            }
            let (lit, dark, passives) = census(&world);
            if night {
                assert!(
                    lit + dark > 0 && passives == 0,
                    "nuit : {lit} + {dark} / {passives}"
                );
            } else {
                // Le jour : des animaux ; des hostiles seulement dans le noir (les grottes).
                assert!(
                    passives > 0 && lit == 0,
                    "jour : {lit} + {dark} / {passives}"
                );
            }
        }
    }

    #[test]
    fn night_creatures_dissolve_in_the_sun() {
        let mut world = sim();
        let registry = world.resource::<Arc<MobRegistry>>().clone();
        let slime = registry.id("example:slime").unwrap();
        let pig = registry.id("core:pig").unwrap();
        // Dehors, en plein jour : au-dessus de la plus haute colonne, la lumière du ciel.
        let monster = spawn_mob(&mut world, slime, Vec3::new(5.5, 150.0, 5.5)).unwrap();
        let animal = spawn_mob(&mut world, pig, Vec3::new(6.5, 150.0, 5.5)).unwrap();
        for _ in 0..40 {
            world.resource_mut::<SimClock>().dissolve_timer = 0.0;
            crate::mobs::spawning::dissolve(&mut world);
            world.apply_commands();
        }
        assert!(
            world.get::<Transform>(monster).is_none(),
            "le slime s'est dissous"
        );
        assert!(world.get::<Transform>(animal).is_some(), "le cochon reste");
    }

    /// Un slime, de l'autre côté d'un mur trop haut pour sauter : il en fait le tour
    /// pour atteindre le joueur (en ligne droite, il resterait collé au mur).
    #[test]
    fn hostile_mobs_walk_around_walls_to_reach_the_player() {
        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        {
            let shared = world.streamer();
            let mut streamer = shared.borrow_mut();
            // Une plateforme dans le ciel, et un mur de 3 blocs au milieu (z de -3 à 3).
            for x in -8..9 {
                for z in -8..9 {
                    streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                }
            }
            for z in -3..4 {
                for y in 151..154 {
                    streamer.set_block_raw(IVec3::new(0, y, z), stone);
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(4.5, 151.0, 0.5);
        let slime = world
            .resource::<Arc<MobRegistry>>()
            .id("example:slime")
            .unwrap();
        let mob = spawn_mob(&mut world, slime, Vec3::new(-3.5, 151.0, 0.5)).unwrap();
        let mut planned = false;
        for _ in 0..(20 * 60) {
            wander(&mut world);
            physics(&mut world);
            planned |= !world.get::<PathFollow>(mob).unwrap().remaining().is_empty();
            let at = world.get::<Transform>(mob).unwrap().position;
            if at.distance(Vec3::new(4.5, 151.0, 0.5)) < 2.0 {
                return;
            }
        }
        let at = world.get::<Transform>(mob).unwrap().position;
        panic!("pas arrivé (chemin trouvé : {planned}), il est en {at}");
    }

    /// Une créature dirigée par un script (`mob_move_to`) contourne un mur pour aller au point
    /// demandé : sans chemin, en ligne droite, elle resterait collée au mur.
    #[test]
    fn a_scripted_mob_walks_around_a_wall_to_its_goal() {
        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        {
            let shared = world.streamer();
            let mut streamer = shared.borrow_mut();
            for x in -8..9 {
                for z in -8..9 {
                    streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                }
            }
            for z in -3..4 {
                for y in 151..154 {
                    streamer.set_block_raw(IVec3::new(0, y, z), stone);
                }
            }
        }
        let slime = world
            .resource::<Arc<MobRegistry>>()
            .id("example:slime")
            .unwrap();
        let mob = spawn_mob(&mut world, slime, Vec3::new(-3.5, 151.0, 0.5)).unwrap();
        let goal = Vec3::new(4.5, 151.0, 0.5);
        world.insert(
            mob,
            crate::components::BrainGoal {
                cell: crate::mobs::navigation::cell_of(goal),
                speed: 3.0,
            },
        );
        for _ in 0..(20 * 60) {
            crate::mobs::brains::follow_goals(&mut world);
            physics(&mut world);
            if world.get::<Transform>(mob).unwrap().position.distance(goal) < 1.5 {
                return;
            }
        }
        let at = world.get::<Transform>(mob).unwrap().position;
        panic!("pas arrivé, il est en {at}");
    }

    #[test]
    fn mobs_get_hurt_by_falls_and_lava() {
        let mut world = sim();
        let blocks = blocks();
        let (stone, lava) = (
            blocks.id("core:stone").unwrap(),
            blocks.id("core:lava").unwrap(),
        );
        let mut danger = vec![0.0; blocks.len()];
        danger[lava.0 as usize] = 4.0;
        world.insert_resource(Arc::new(DangerBlocks(danger)));
        {
            let shared = world.streamer();
            let mut streamer = shared.borrow_mut();
            // Deux dalles dans le ciel ; sur la seconde, de la lave.
            for x in 0..3 {
                for z in 0..3 {
                    streamer.set_block_raw(IVec3::new(x, 140, z), stone);
                    streamer.set_block_raw(IVec3::new(x + 10, 140, z), stone);
                    streamer.set_block_raw(IVec3::new(x + 10, 141, z), lava);
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(5.0, 141.0, 1.0);
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        // Lâché de 20 blocs : 17 de trop, plus que ses 10 points de vie.
        let falling = spawn_mob(&mut world, pig, Vec3::new(1.5, 161.0, 1.5)).unwrap();
        let burning = spawn_mob(&mut world, pig, Vec3::new(11.5, 141.0, 1.5)).unwrap();
        for _ in 0..(3 * 60) {
            physics(&mut world);
            environment(&mut world);
            world.apply_commands();
        }
        let health = |e| world.get::<Health>(e).unwrap().current;
        assert!(
            health(falling) <= 0.0,
            "la chute l'a tué : {}",
            health(falling)
        );
        assert!(
            health(burning) < 10.0,
            "la lave l'a brûlé : {}",
            health(burning)
        );
    }

    /// Un archer (une créature de test) s'arrête à portée et touche le joueur.
    #[test]
    fn ranged_mobs_stop_at_range_and_hit_the_player() {
        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        let mut registry = world.resource::<Arc<MobRegistry>>().as_ref().clone();
        registry
            .add_source(
                "core",
                r#"[(id: "core:archer", name: "Archer", health: 10.0, speed: 2.0, size: (0.6, 1.8),
                    hostile: true, spawn_on: [], parts: [],
                    ranged: (range: 12.0, interval: 1.0, speed: 16.0, damage: 3.0))]"#,
                "test",
                &blocks(),
            )
            .unwrap();
        let archer = registry.id("core:archer").unwrap();
        world.insert_resource(Arc::new(registry));
        {
            let shared = world.streamer();
            let mut streamer = shared.borrow_mut();
            for x in -10..10 {
                for z in -3..4 {
                    streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                }
            }
        }
        // Le joueur au sol (pas en vol : on ne tire pas sur qui vole).
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(6.5, 151.0, 0.5);
        // À 11 blocs : il poursuit (moins de 14) et il est à portée (12).
        let mob = spawn_mob(&mut world, archer, Vec3::new(-4.5, 151.0, 0.5)).unwrap();
        let mut reader = world.resource::<Events<PlayerAttacked>>().reader();
        let mut hits = 0;
        for _ in 0..(6 * 60) {
            wander(&mut world);
            physics(&mut world);
            crate::mobs::projectiles::shoot(&mut world);
            crate::mobs::projectiles::fly(&mut world);
            world.apply_commands();
            hits += reader
                .read(&world.resource::<Events<PlayerAttacked>>())
                .count();
            world.resource_mut::<Events<PlayerAttacked>>().update();
        }
        let at = world.get::<Transform>(mob).unwrap().position;
        assert!(hits >= 2, "au moins deux projectiles au but : {hits}");
        assert!(at.x < 6.5 - 3.0, "il garde ses distances : {at}");
    }

    #[test]
    fn entities_wait_frozen_until_the_terrain_is_loaded() {
        let mut world = sim();
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        // Loin du terrain chargé (rayon de 2 chunks autour de l'origine), mais près du
        // joueur : dans la zone de simulation, elle devrait bouger.
        let player = world.resource::<PlayerEntities>().0[0];
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(5002.0, 80.0, 5.0);
        let mob = spawn_mob(&mut world, pig, Vec3::new(5000.5, 80.0, 5.5)).unwrap();
        for _ in 0..60 {
            physics(&mut world);
        }
        assert!(world.get::<Collider>(mob).unwrap().frozen);
        assert_eq!(
            world.get::<Transform>(mob).unwrap().position.y,
            80.0,
            "n'est pas tombé"
        );
    }

    #[test]
    fn hitting_a_mob_kills_it_and_announces_its_death() {
        let mut world = sim();
        let mut reader: EventReader = world.resource::<Events<EntityDied>>().reader();
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        let mob = spawn_mob(&mut world, pig, Vec3::new(5.5, 60.0, 5.5)).unwrap();
        // Le rayon le touche.
        let (hit, _) = hit_mob(&world, Vec3::new(0.0, 60.4, 5.5), Vec3::X, 10.0).unwrap();
        assert_eq!(hit, mob);
        // Un coup, puis un second aussitôt : ignoré (invulnérable un instant).
        assert!(damage_mob(&mut world, mob, 4.0, Vec3::X));
        assert!(!damage_mob(&mut world, mob, 4.0, Vec3::X));
        // Trois coups, l'invulnérabilité passée entre chacun : 12 > 10 points de vie.
        for _ in 0..2 {
            world.remove::<Hurt>(mob);
            assert!(damage_mob(&mut world, mob, 4.0, Vec3::X));
        }
        cleanup(&mut world);
        world.apply_commands();
        assert!(!world.is_alive(mob));
        let deaths: Vec<_> = reader
            .read(&world.resource::<Events<EntityDied>>())
            .cloned()
            .collect();
        assert_eq!(
            deaths,
            [EntityDied {
                entity: mob,
                kind: "core:pig".into(),
                position: deaths[0].position,
                elite: None,
                coat: None,
                shorn: false,
                saddled: false,
                killer: None,
                variant: 0,
            }]
        );
    }

    /// Un monde paisible : plus d'hostiles, celles qui restent disparaissent.
    #[test]
    fn peaceful_worlds_have_no_hostile_creatures() {
        let mut world = sim();
        world.insert_resource(crate::mobs::spawning::Difficulty(0));
        let slime = world
            .resource::<Arc<MobRegistry>>()
            .id("example:slime")
            .unwrap();
        let pig = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        let hostile = spawn_mob(&mut world, slime, Vec3::new(8.5, 90.0, 8.5)).unwrap();
        let friendly = spawn_mob(&mut world, pig, Vec3::new(9.5, 90.0, 8.5)).unwrap();
        // La nuit comme le jour : l'hostile finit par partir (un tirage par seconde).
        world.resource_mut::<crate::mobs::spawning::Sky>().night = true;
        for _ in 0..200 {
            world.resource_mut::<SimClock>().dissolve_timer = 0.0;
            crate::mobs::spawning::dissolve(&mut world);
            world.apply_commands();
        }
        assert!(world.get::<Mob>(hostile).is_none(), "l'hostile a disparu");
        assert!(world.get::<Mob>(friendly).is_some(), "le cochon reste");
    }
}
