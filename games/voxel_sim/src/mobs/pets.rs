//! Les familiers (lot F3 du plan faune) : chats et chiens. Une créature qui a `pet` dans
//! `entities.ron` peut être **apprivoisée** :
//!
//! ```ron
//! pet: (food: ["core:raw_fish", "core:cooked_fish"], tame: 0.35, attack: 0.0),
//! ```
//!
//! - `food` : les aliments qui la séduisent ; chaque offrande est mangée et l'apprivoise avec la
//!   chance `tame` (0,35 par défaut) ;
//! - `attack` : les dégâts de ses coups quand elle défend son maître (0 : elle ne se bat pas).
//!
//! Une fois apprivoisée, elle reçoit [`Pet`] : elle **suit** son maître de loin (et le rejoint d'un
//! bond s'il s'éloigne trop), **reste assise** quand il le lui demande (clic droit à vide) et, si elle
//! a une `attack`, **attaque** les hostiles qui s'approchent de lui. Elle ne disparaît plus quand
//! on s'éloigne. Le serveur fait foi, comme pour la monture.

use engine_ecs::{Entity, World};
use glam::{IVec3, Vec3};
use serde::Deserialize;
use std::sync::Arc;

use crate::components::{Baby, Mob, PlayerUuid, Transform, Wander};
use crate::mobs::navigation::cell_of;
use crate::mobs::{MobRegistry, damage_mob, player_spots};

fn default_tame() -> f32 {
    0.35
}

/// Ce que `pet` écrit dans `entities.ron`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PetDef {
    /// Les aliments qui l'attirent.
    pub food: Vec<String>,
    /// La chance d'être apprivoisée à chaque offrande.
    #[serde(default = "default_tame")]
    pub tame: f32,
    /// Les dégâts de ses coups pour défendre son maître (0 : elle ne se bat pas).
    #[serde(default)]
    pub attack: f32,
}

/// Un familier : à qui il est (l'identifiant stable du joueur, voir [`PlayerUuid`]), s'il est assis,
/// et la case de l'ennemi qu'il poursuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pet {
    pub owner: u128,
    pub sitting: bool,
    pub target: Option<IVec3>,
}

/// Au-delà de cette distance (blocs, à plat), il rejoint son maître en courant.
pub const FOLLOW: f32 = 5.0;
/// Au-delà, il court.
pub const RUN_FROM: f32 = 10.0;
/// Au-delà, il se téléporte près de son maître.
pub const TELEPORT: f32 = 26.0;
/// Il protège son maître des hostiles à cette distance (blocs) de lui.
const GUARD_RANGE: f32 = 10.0;
/// Il frappe à cette portée (blocs).
const BITE_RANGE: f32 = 1.6;

/// Ce qu'a donné un clic droit sur une créature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Ce n'est pas l'affaire des familiers (le reste du jeu s'en occupe : élevage, monture).
    Ignored,
    /// L'aliment est mangé, sans effet.
    Refused,
    /// Apprivoisée.
    Tamed,
    /// Elle s'assoit.
    Sat,
    /// Elle se relève.
    Stood,
}

fn def_of(world: &World, entity: Entity) -> Option<PetDef> {
    let kind = world.get::<Mob>(entity)?.kind;
    world.resource::<Arc<MobRegistry>>().get(kind)?.pet.clone()
}

/// Le joueur `player` clique sur `mob`, avec `held` en main (la clé de l'objet). `roll` : un nombre
/// dans [0, 1[ pour la chance d'apprivoiser.
pub fn interact(
    world: &mut World,
    player: Entity,
    mob: Entity,
    held: Option<&str>,
    roll: f32,
) -> Outcome {
    let Some(def) = def_of(world, mob) else {
        return Outcome::Ignored;
    };
    let Some(player) = world.get::<PlayerUuid>(player).map(|u| u.0) else {
        return Outcome::Ignored;
    };
    if world.has::<Baby>(mob) {
        return Outcome::Ignored;
    }
    let liked = held.is_some_and(|key| def.food.iter().any(|f| f == key));
    if let Some(pet) = world.get::<Pet>(mob).map(|p| *p) {
        // Le familier d'un autre n'obéit pas ; un aliment est pour l'élevage (`breeding`).
        if pet.owner != player || liked {
            return Outcome::Ignored;
        }
        let sitting = !pet.sitting;
        world.insert(
            mob,
            Pet {
                sitting,
                target: None,
                ..pet
            },
        );
        return if sitting {
            Outcome::Sat
        } else {
            Outcome::Stood
        };
    }
    if !liked {
        return Outcome::Ignored;
    }
    if roll < def.tame {
        world.insert(
            mob,
            Pet {
                owner: player,
                sitting: false,
                target: None,
            },
        );
        Outcome::Tamed
    } else {
        Outcome::Refused
    }
}

/// Les familiers qui se battent : l'ennemi le plus proche de leur maître (une hostile à pied, à
/// moins de [`GUARD_RANGE`] de lui), puis un coup quand ils sont à portée.
pub fn guard(world: &mut World) {
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let spots = player_spots(world);
    let mut fighters: Vec<(Entity, Pet, Vec3, f32)> = Vec::new();
    world
        .query::<(&Pet, &Transform, &Mob)>()
        .for_each(|entity, (pet, transform, mob)| {
            let attack = registry
                .get(mob.kind)
                .and_then(|d| d.pet.as_ref())
                .map_or(0.0, |p| p.attack);
            if attack > 0.0 && !pet.sitting {
                fighters.push((entity, *pet, transform.position, attack));
            }
        });
    if fighters.is_empty() {
        return;
    }
    let mut enemies: Vec<(Entity, Vec3)> = Vec::new();
    world
        .query::<(&Transform, &Mob)>()
        .for_each(|entity, (transform, mob)| {
            if registry
                .get(mob.kind)
                .is_some_and(|d| d.hostile && !d.aquatic)
            {
                enemies.push((entity, transform.position));
            }
        });
    for (entity, pet, position, attack) in fighters {
        let Some(owner) = spots.iter().find(|s| {
            world
                .get::<PlayerUuid>(s.entity)
                .is_some_and(|u| u.0 == pet.owner)
        }) else {
            continue;
        };
        let target = enemies
            .iter()
            .filter(|(_, at)| at.distance(owner.position) < GUARD_RANGE)
            .min_by(|a, b| a.1.distance(position).total_cmp(&b.1.distance(position)))
            .copied();
        let goal = target.map(|(_, at)| cell_of(at));
        if let Some(mut pet) = world.get_mut::<Pet>(entity) {
            pet.target = goal;
        }
        let ready = world
            .get::<Wander>(entity)
            .is_some_and(|w| w.attack_cooldown <= 0.0);
        if let Some((enemy, at)) = target
            && ready
            && at.distance(position) < BITE_RANGE
        {
            if let Some(mut wander) = world.get_mut::<Wander>(entity) {
                wander.attack_cooldown = 1.0;
            }
            damage_mob(world, enemy, attack, position);
        }
    }
}

// ----- Sauvegarde -----

/// Le fichier des familiers, dans le dossier du monde.
const FILE: &str = "pets.ron";

/// Un familier tel qu'écrit sur disque. Seuls les familiers sont gardés : le reste de la faune
/// réapparaît de lui-même, et garder tout le monde alourdirait la sauvegarde.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct SavedPet {
    pub kind: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub variant: u8,
    pub health: f32,
    /// L'identifiant du maître, en hexadécimal (RON ne sait pas écrire un `u128`).
    pub owner: String,
    pub sitting: bool,
    /// Le temps qui reste avant l'âge adulte, pour un petit.
    pub baby: Option<f32>,
}

/// Les familiers à relever au chargement, tant que le monde n'a pas démarré (voir [`restore`]).
#[derive(Debug, Default)]
pub struct PendingPets(pub Vec<SavedPet>);

/// Tous les familiers vivants.
pub fn collect(world: &World) -> Vec<SavedPet> {
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let mut saved = Vec::new();
    world
        .query::<(&Pet, &Transform, &Mob)>()
        .for_each(|entity, (pet, transform, mob)| {
            let Some(def) = registry.get(mob.kind) else {
                return;
            };
            saved.push(SavedPet {
                kind: def.key.clone(),
                position: transform.position.to_array(),
                yaw: transform.yaw,
                variant: world
                    .get::<crate::mobs::variants::Variant>(entity)
                    .map_or(0, |v| v.0),
                health: world
                    .get::<crate::components::Health>(entity)
                    .map_or(def.health, |h| h.current),
                owner: crate::player::players::uuid_name(pet.owner),
                sitting: pet.sitting,
                baby: world.get::<Baby>(entity).map(|b| b.age_left),
            });
        });
    // Un ordre stable : le fichier ne change pas quand rien n'a changé.
    saved.sort_by(|a, b| {
        let key = |p: &SavedPet| {
            (
                p.owner.clone(),
                p.kind.clone(),
                p.position.map(f32::to_bits),
            )
        };
        key(a).cmp(&key(b))
    });
    saved
}

/// Écrit les familiers dans `pets.ron` ; sans familier, le fichier est supprimé.
pub fn save(world: &World, dir: &std::path::Path) {
    let saved = collect(world);
    let path = dir.join(FILE);
    let result = if saved.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path).map_err(anyhow::Error::from)
        } else {
            Ok(())
        }
    } else {
        ron::ser::to_string_pretty(&saved, ron::ser::PrettyConfig::default())
            .map_err(anyhow::Error::from)
            .and_then(|text| engine_voxel::write_atomic(&path, text.as_bytes()))
    };
    if let Err(err) = result {
        log::error!("sauvegarde des familiers : {err:#}");
    }
}

/// Lit `pets.ron` : les familiers attendent dans [`PendingPets`] que le monde tourne.
pub fn setup(world: &mut World, dir: Option<&std::path::Path>) {
    let saved = dir
        .map(|dir| dir.join(FILE))
        .filter(|path| path.exists())
        .and_then(|path| {
            std::fs::read_to_string(&path)
                .map_err(anyhow::Error::from)
                .and_then(|text| ron::from_str::<Vec<SavedPet>>(&text).map_err(Into::into))
                .inspect_err(|err| log::error!("familiers non chargés : {err:#}"))
                .ok()
        })
        .unwrap_or_default();
    if !saved.is_empty() {
        log::info!("{} familier(s) à relever", saved.len());
    }
    world.insert_resource(PendingPets(saved));
}

/// Relève les familiers lus au chargement (une fois) : ils reprennent leur place, leur maître et leur
/// posture ; un maître absent les retrouvera à son retour.
pub fn restore(world: &mut World) {
    let pending = match world.get_resource_mut::<PendingPets>() {
        Some(mut pending) if !pending.0.is_empty() => std::mem::take(&mut pending.0),
        _ => return,
    };
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    for saved in pending {
        let Some(owner) = crate::player::players::parse_uuid(&saved.owner) else {
            log::warn!("familier « {} » : maître illisible, ignoré", saved.kind);
            continue;
        };
        let Some(kind) = registry.id(&saved.kind) else {
            log::warn!("familier « {} » : créature inconnue, ignoré", saved.kind);
            continue;
        };
        let Some(entity) = crate::mobs::spawn_mob(world, kind, Vec3::from_array(saved.position))
        else {
            continue;
        };
        if let Some(mut transform) = world.get_mut::<Transform>(entity) {
            transform.yaw = saved.yaw;
        }
        if let Some(mut health) = world.get_mut::<crate::components::Health>(entity) {
            health.current = saved.health;
        }
        if saved.variant > 0 {
            world.insert(entity, crate::mobs::variants::Variant(saved.variant));
        }
        if let Some(left) = saved.baby {
            world.insert(entity, Baby { age_left: left });
            if let (Some(def), Some(mut collider)) = (
                registry.get(kind),
                world.get_mut::<crate::components::Collider>(entity),
            ) {
                collider.width = def.width * crate::mobs::breeding::BABY_SCALE;
                collider.height = def.height * crate::mobs::breeding::BABY_SCALE;
            }
        }
        world.insert(
            entity,
            Pet {
                owner,
                sitting: saved.sitting,
                target: None,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::tests::sim;
    use crate::mobs::{PlayerEntities, spawn_mob};

    fn mob(world: &mut World, key: &str, at: Vec3) -> Entity {
        let kind = world.resource::<Arc<MobRegistry>>().id(key).unwrap();
        spawn_mob(world, kind, at).unwrap()
    }

    #[test]
    fn a_cat_is_tamed_with_fish_sits_on_request_and_ignores_strangers() {
        let mut world = sim();
        let me = world.resource::<PlayerEntities>().0[0];
        world.insert(me, PlayerUuid(7));
        let cat = mob(&mut world, "core:cat", Vec3::new(5.5, 80.0, 5.5));
        // Sans aliment, un chat sauvage ne dit rien ; une pierre non plus.
        assert_eq!(interact(&mut world, me, cat, None, 0.0), Outcome::Ignored);
        assert_eq!(
            interact(&mut world, me, cat, Some("core:stone"), 0.0),
            Outcome::Ignored
        );
        // Un poisson, mais le sort est mauvais : mangé, pas apprivoisé.
        assert_eq!(
            interact(&mut world, me, cat, Some("core:raw_fish"), 0.99),
            Outcome::Refused
        );
        assert!(!world.has::<Pet>(cat));
        assert_eq!(
            interact(&mut world, me, cat, Some("core:raw_fish"), 0.0),
            Outcome::Tamed
        );
        assert_eq!(world.get::<Pet>(cat).unwrap().owner, 7);
        // À vide : il s'assoit, puis se relève.
        assert_eq!(interact(&mut world, me, cat, None, 0.0), Outcome::Sat);
        assert!(world.get::<Pet>(cat).unwrap().sitting);
        assert_eq!(interact(&mut world, me, cat, None, 0.0), Outcome::Stood);
        // Un aliment à un apprivoisé : c'est l'affaire de l'élevage.
        assert_eq!(
            interact(&mut world, me, cat, Some("core:raw_fish"), 0.0),
            Outcome::Ignored
        );
        // Les autres joueurs ne lui donnent pas d'ordres.
        let stranger = world.spawn((Transform::default(), PlayerUuid(8)));
        assert_eq!(
            interact(&mut world, stranger, cat, None, 0.0),
            Outcome::Ignored
        );
        // Une vache n'est pas un familier.
        let cow = mob(&mut world, "core:cow", Vec3::new(8.5, 80.0, 5.5));
        assert_eq!(
            interact(&mut world, me, cow, Some("core:raw_fish"), 0.0),
            Outcome::Ignored
        );
    }

    #[test]
    fn a_dog_attacks_a_hostile_near_its_owner_and_cats_do_not() {
        let mut world = sim();
        let me = world.resource::<PlayerEntities>().0[0];
        world.insert(me, PlayerUuid(7));
        world.get_mut::<Transform>(me).unwrap().position = Vec3::new(5.5, 80.0, 5.5);
        let dog = mob(&mut world, "core:dog", Vec3::new(6.5, 80.0, 5.5));
        world.insert(
            dog,
            Pet {
                owner: 7,
                sitting: false,
                target: None,
            },
        );
        let cat = mob(&mut world, "core:cat", Vec3::new(4.5, 80.0, 5.5));
        world.insert(
            cat,
            Pet {
                owner: 7,
                sitting: false,
                target: None,
            },
        );
        let enemy = mob(&mut world, "core:prowler", Vec3::new(7.0, 80.0, 5.5));
        let before = world
            .get::<crate::components::Health>(enemy)
            .unwrap()
            .current;
        guard(&mut world);
        assert!(world.get::<Pet>(dog).unwrap().target.is_some(), "il vise");
        let after = world
            .get::<crate::components::Health>(enemy)
            .unwrap()
            .current;
        assert!(after < before, "il a mordu ({before} -> {after})");
        assert!(
            world.get::<Pet>(cat).unwrap().target.is_none(),
            "le chat ne se bat pas"
        );
        // Assis, il ne bouge plus.
        world.insert(
            dog,
            Pet {
                owner: 7,
                sitting: true,
                target: None,
            },
        );
        guard(&mut world);
        assert!(world.get::<Pet>(dog).unwrap().target.is_none());
    }

    /// Dans la boucle complète : un familier rejoint son maître qui s'éloigne ; assis, il reste ;
    /// trop loin, il se téléporte à côté de lui.
    #[test]
    fn a_pet_follows_its_owner_sits_when_told_and_teleports_when_left_far_behind() {
        use crate::components::Flying;
        use crate::mobs::{physics, wander};
        let mut world = sim();
        let stone = crate::mobs::tests::blocks().id("core:stone").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            for x in -24..24 {
                for z in -24..24 {
                    streamer.set_block_raw(IVec3::new(x, 149, z), stone);
                }
            }
        }
        let me = world.resource::<PlayerEntities>().0[0];
        world.insert(me, PlayerUuid(7));
        world.remove::<Flying>(me);
        world.get_mut::<Transform>(me).unwrap().position = Vec3::new(14.5, 150.0, 0.5);
        let follower = mob(&mut world, "core:dog", Vec3::new(0.5, 150.0, 0.5));
        let sitter = mob(&mut world, "core:cat", Vec3::new(0.5, 150.0, 4.5));
        for pet in [follower, sitter] {
            world.insert(
                pet,
                Pet {
                    owner: 7,
                    sitting: pet == sitter,
                    target: None,
                },
            );
        }
        for _ in 0..(12 * 60) {
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
        }
        let owner = Vec3::new(14.5, 150.0, 0.5);
        let dog_at = world.get::<Transform>(follower).unwrap().position;
        assert!(
            dog_at.distance(owner) < FOLLOW + 2.0,
            "le chien est resté à {dog_at}"
        );
        let cat_at = world.get::<Transform>(sitter).unwrap().position;
        assert!(
            cat_at.distance(Vec3::new(0.5, 150.0, 4.5)) < 0.5,
            "le chat assis a bougé : {cat_at}"
        );
        // Le maître part très loin : le chien le rejoint d'un bond.
        world.get_mut::<Transform>(me).unwrap().position = Vec3::new(-20.5, 150.0, -20.5);
        wander(&mut world);
        let dog_at = world.get::<Transform>(follower).unwrap().position;
        assert!(
            dog_at.distance(Vec3::new(-20.5, 150.0, -20.5)) < 1.0,
            "{dog_at}"
        );
    }

    /// La sauvegarde : un chat assis et un chien jeune survivent à la fermeture du monde, avec leur
    /// maître (par son identifiant stable), leur race et leur posture ; la faune sauvage, non.
    #[test]
    fn tamed_pets_survive_a_save_and_a_reload_but_wild_animals_do_not() {
        let dir = std::env::temp_dir().join(format!("voxel-pets-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut world = sim();
        let cat = mob(&mut world, "core:cat", Vec3::new(5.5, 80.0, 5.5));
        let dog = mob(&mut world, "core:dog", Vec3::new(9.5, 80.0, 5.5));
        let _wild = mob(&mut world, "core:fox", Vec3::new(2.5, 80.0, 5.5));
        world.insert(
            cat,
            Pet {
                owner: 42,
                sitting: true,
                target: None,
            },
        );
        world.insert(
            dog,
            Pet {
                owner: 42,
                sitting: false,
                target: None,
            },
        );
        world.insert(dog, crate::mobs::variants::Variant(2));
        world.insert(dog, Baby { age_left: 123.0 });
        world
            .get_mut::<crate::components::Health>(dog)
            .unwrap()
            .current = 5.0;
        save(&world, &dir);
        assert_eq!(collect(&world).len(), 2, "seuls les familiers");

        // Un autre monde, un autre lancement : le fichier est relu, puis les familiers relevés.
        let mut reborn = sim();
        setup(&mut reborn, Some(&dir));
        assert_eq!(reborn.resource::<PendingPets>().0.len(), 2);
        restore(&mut reborn);
        restore(&mut reborn); // une seule fois
        let pets = collect(&reborn);
        assert_eq!(pets.len(), 2, "{pets:?}");
        let cat = pets.iter().find(|p| p.kind == "core:cat").unwrap();
        assert!(cat.sitting && cat.owner == crate::player::players::uuid_name(42));
        assert_eq!(cat.position, [5.5, 80.0, 5.5]);
        let dog = pets.iter().find(|p| p.kind == "core:dog").unwrap();
        assert_eq!((dog.variant, dog.health, dog.baby), (2, 5.0, Some(123.0)));
        // Sans familier, le fichier disparaît.
        let empty = sim();
        save(&empty, &dir);
        assert!(!dir.join(FILE).exists());
        assert!(
            dir.starts_with(std::env::temp_dir())
                && dir.to_string_lossy().contains("voxel-pets-test")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
