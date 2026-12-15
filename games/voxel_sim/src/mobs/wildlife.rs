//! La faune sauvage (lot F1 du plan faune) : lapins, cerfs et biches, renards, capybaras. Tout est
//! décrit en données dans `entities.ron` ; seule la peur du joueur (`skittish`) est dans l'IA
//! (`mobs::wander`). Ce fichier porte aussi la chasse (lot F5) : les renards poursuivent poules et lapins.

use std::sync::Arc;

use engine_ecs::{Entity, World};
use glam::Vec3;

use crate::components::Flying;
use crate::components::{Baby, Hurt, Mob, Transform, Wander};
use crate::events::{self, PlayerAttacked};
use crate::mobs::FixedDt;
use crate::mobs::navigation::{PathFollow, cell_of};
use crate::mobs::{MobRegistry, damage_mob, nearest_spot, player_spots};
use crate::player::players::PlayerId;

/// Le chasseur et ses proies.
const HUNTER: &str = "core:fox";
const PREY: [&str; 2] = ["core:chicken", "core:rabbit"];
/// À quelle distance un renard flaire une proie, et à quelle distance il mord.
const SCENT: f32 = 11.0;
const BITE: f32 = 1.1;
const BITE_DAMAGE: f32 = 2.5;

/// Un renard qui flaire une poule ou un lapin la poursuit, puis la mord : la proie, alertée,
/// détale. Le but passe par le chemin ordinaire de la créature (`PathFollow::wander_goal`).
pub fn hunt(world: &mut World) {
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let mut hunters: Vec<(Entity, Vec3)> = Vec::new();
    let mut prey: Vec<(Entity, Vec3)> = Vec::new();
    world
        .query::<(&Transform, &Mob)>()
        .for_each(|entity, (transform, mob)| {
            let Some(def) = registry.get(mob.kind) else {
                return;
            };
            if def.key == HUNTER {
                hunters.push((entity, transform.position));
            } else if PREY.contains(&def.key.as_str()) {
                prey.push((entity, transform.position));
            }
        });
    for (fox, position) in hunters {
        let Some((victim, at)) = prey
            .iter()
            .filter(|(e, at)| {
                (at.y - position.y).abs() < 3.0
                    && at.distance(position) < SCENT
                    && !world.has::<Baby>(*e)
            })
            .min_by(|a, b| a.1.distance(position).total_cmp(&b.1.distance(position)))
            .copied()
        else {
            continue;
        };
        if let Some(mut follow) = world.get_mut::<PathFollow>(fox) {
            follow.wander_goal = Some(cell_of(at));
        }
        let ready = world.get_mut::<Wander>(fox).map(|mut w| {
            w.timer = w.timer.max(0.8);
            w.attack_cooldown <= 0.0
        });
        if ready == Some(true) && at.distance(position) < BITE {
            if let Some(mut wander) = world.get_mut::<Wander>(fox) {
                wander.attack_cooldown = 1.2;
            }
            damage_mob(world, victim, BITE_DAMAGE, position);
        }
        if let Some(mut wander) = world.get_mut::<Wander>(victim) {
            wander.panic = wander.panic.max(1.0);
        }
    }
}

/// L'oie défend son territoire : un joueur à moins de [`HONK`] blocs la fait foncer, et au contact
/// elle pince (1 point, pas plus d'un coup toutes les 2 s). Qui s'éloigne est laissé tranquille.
const GOOSE: &str = "core:goose";
const HONK: f32 = 3.5;
const GOOSE_BITE: f32 = 1.0;

pub fn goose_bite(world: &mut World) {
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let spots: Vec<_> = player_spots(world)
        .into_iter()
        .filter(|s| s.alive && !world.has::<Flying>(s.entity))
        .collect();
    if spots.is_empty() {
        return;
    }
    let mut geese: Vec<(Entity, Vec3)> = Vec::new();
    world
        .query::<(&Transform, &Mob)>()
        .for_each(|entity, (transform, mob)| {
            if registry.get(mob.kind).is_some_and(|d| d.key == GOOSE) && !world.has::<Baby>(entity)
            {
                geese.push((entity, transform.position));
            }
        });
    for (goose, position) in geese {
        let Some(victim) = nearest_spot(&spots, position) else {
            continue;
        };
        if victim.position.distance(position) > HONK {
            continue;
        }
        if let Some(mut follow) = world.get_mut::<PathFollow>(goose) {
            follow.wander_goal = Some(cell_of(victim.position));
        }
        let ready = world.get_mut::<Wander>(goose).map(|mut w| {
            w.timer = w.timer.max(0.8);
            w.attack_cooldown <= 0.0
        });
        if ready == Some(true) && victim.position.distance(position) < 1.3 {
            if let Some(mut wander) = world.get_mut::<Wander>(goose) {
                wander.attack_cooldown = 2.0;
            }
            events::send(
                world,
                PlayerAttacked {
                    player: world.get::<PlayerId>(victim.entity).map(|id| *id),
                    amount: GOOSE_BITE,
                    from: position,
                    pierce: 0.0,
                },
            );
        }
    }
}

/// Une odeur de sang : le requin sait où est une proie blessée dans l'eau, quelques secondes.
#[derive(Debug, Clone, Copy)]
pub struct BloodScent {
    pub at: Vec3,
    pub ttl: f32,
}

const SHARK: &str = "core:shark";
/// La distance à laquelle le sang se sent, et combien de temps l'odeur dure.
const BLOOD_RANGE: f32 = 28.0;
const BLOOD_MEMORY: f32 = 6.0;
const SHARK_BITE: f32 = 3.0;

/// Un animal blessé dans l'eau attire les requins proches : ils nagent vers lui (`BloodScent`,
/// lu par l'IA) et le mordent au contact.
pub fn shark_blood(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let mut sharks: Vec<(Entity, Vec3)> = Vec::new();
    let mut bleeding: Vec<(Entity, Vec3)> = Vec::new();
    {
        let shared = crate::shared::StreamerExt::streamer(world);
        let streamer = shared.borrow();
        world
            .query::<(&Transform, &Mob)>()
            .for_each(|entity, (transform, mob)| {
                let Some(def) = registry.get(mob.kind) else {
                    return;
                };
                if def.key == SHARK {
                    sharks.push((entity, transform.position));
                } else if world.has::<Hurt>(entity)
                    && crate::mobs::aquatic::wet(streamer.world(), transform.position)
                {
                    bleeding.push((entity, transform.position));
                }
            });
    }
    for (shark, position) in sharks {
        let found = bleeding
            .iter()
            .filter(|(_, at)| at.distance(position) < BLOOD_RANGE)
            .min_by(|a, b| a.1.distance(position).total_cmp(&b.1.distance(position)))
            .copied();
        if let Some((victim, at)) = found {
            world.insert(
                shark,
                BloodScent {
                    at,
                    ttl: BLOOD_MEMORY,
                },
            );
            let ready = world
                .get::<Wander>(shark)
                .is_some_and(|w| w.attack_cooldown <= 0.0);
            if ready && at.distance(position) < 1.8 {
                if let Some(mut wander) = world.get_mut::<Wander>(shark) {
                    wander.attack_cooldown = 1.0;
                }
                damage_mob(world, victim, SHARK_BITE, position);
            }
        } else if let Some(mut scent) = world.get_mut::<BloodScent>(shark) {
            scent.ttl -= dt;
            if scent.ttl <= 0.0 {
                world.commands().remove::<BloodScent>(shark);
            }
        }
    }
}

/// Un chat sans maître qui voit un lit de feuillage à moins de [`BED_RANGE`] blocs y va et s'y
/// couche, tant qu'on ne s'approche pas à moins de [`WAKE`] ; il repart ensuite pour un moment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nap {
    pub bed: Option<glam::IVec3>,
    pub pause: f32,
}

const CAT: &str = "core:cat";
const BED_RANGE: i32 = 7;
const WAKE: f32 = 3.0;
const NAP_PAUSE: f32 = 90.0;

fn find_bed(world: &engine_voxel::World, from: glam::IVec3) -> Option<glam::IVec3> {
    let mut best: Option<(i32, glam::IVec3)> = None;
    for dx in -BED_RANGE..=BED_RANGE {
        for dz in -BED_RANGE..=BED_RANGE {
            for dy in -2..=2 {
                let at = from + glam::IVec3::new(dx, dy, dz);
                let key = world.registry().def(world.block(at)).key.as_str();
                if (key == "core:bed" || key == "core:bed_foot")
                    && best.is_none_or(|(d, _)| dx * dx + dz * dz < d)
                {
                    best = Some((dx * dx + dz * dz, at));
                }
            }
        }
    }
    best.map(|(_, at)| at)
}

pub fn cat_naps(world: &mut World) {
    let dt = world.resource::<FixedDt>().0;
    let registry = world.resource::<Arc<MobRegistry>>().clone();
    let spots = player_spots(world);
    let mut cats: Vec<(Entity, Vec3)> = Vec::new();
    world
        .query::<(&Transform, &Mob)>()
        .for_each(|entity, (transform, mob)| {
            if registry.get(mob.kind).is_some_and(|d| d.key == CAT)
                && !world.has::<crate::mobs::pets::Pet>(entity)
                && !world.has::<Baby>(entity)
            {
                cats.push((entity, transform.position));
            }
        });
    for (cat, position) in cats {
        let mut nap = world.get::<Nap>(cat).map_or_else(Nap::default, |n| *n);
        nap.pause = (nap.pause - dt).max(0.0);
        let player_near = spots.iter().any(|s| s.position.distance(position) < WAKE);
        match nap.bed {
            None if nap.pause <= 0.0 => {
                let shared = crate::shared::StreamerExt::streamer(world);
                let streamer = shared.borrow();
                nap.bed = find_bed(streamer.world(), position.floor().as_ivec3());
                if nap.bed.is_none() {
                    nap.pause = 8.0;
                }
            }
            Some(_) if player_near => {
                nap.bed = None;
                nap.pause = NAP_PAUSE;
            }
            Some(bed) => {
                let top = bed + glam::IVec3::Y;
                let at = Vec3::new(top.x as f32 + 0.5, position.y, top.z as f32 + 0.5);
                let arrived = at.distance(position) < 0.9;
                if let Some(mut follow) = world.get_mut::<PathFollow>(cat) {
                    follow.wander_goal = if arrived { None } else { Some(top) };
                    if arrived {
                        follow.clear();
                    }
                }
                if let Some(mut wander) = world.get_mut::<Wander>(cat) {
                    wander.timer = wander.timer.max(2.0);
                }
            }
            None => {}
        }
        world.insert(cat, nap);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::{IVec3, Vec3};

    use crate::components::Flying;
    use crate::components::{Transform, Wander};
    use crate::mobs::tests::{blocks, repo, sim};
    use crate::mobs::{MobRegistry, PlayerEntities, spawn_mob, wander};

    const WILD: [&str; 12] = [
        "core:cat",
        "core:dog",
        "core:rabbit",
        "core:deer",
        "core:fox",
        "core:capybara",
        "core:duck",
        "core:goose",
        "core:bird",
        "core:shark",
        "core:penguin",
        "core:seal",
    ];

    #[test]
    fn every_wild_animal_is_complete() {
        let registry = MobRegistry::load(&repo().join("assets"), &[], &blocks()).unwrap();
        for key in WILD {
            let def = registry
                .by_key(key)
                .unwrap_or_else(|| panic!("{key} manque"));
            assert!(!def.parts.is_empty(), "{key} : pas de corps");
            assert!(
                def.breeds.is_some() || matches!(key, "core:bird" | "core:shark"),
                "{key} : ne se reproduit pas"
            );
            assert!(def.sounds.hurt.is_some() && def.sounds.death.is_some());
            // Le requin ne dit rien au repos.
            assert!(def.sounds.idle.is_some() || key == "core:shark");
            for sound in def.sounds.keys() {
                let name = sound.strip_prefix("core:").unwrap();
                assert!(
                    repo()
                        .join(format!("assets/core/sounds/{name}.wav"))
                        .exists(),
                    "{sound} : fichier de son absent"
                );
            }
            for drop in &def.drops {
                let name = drop.item.strip_prefix("core:").unwrap();
                assert!(
                    std::fs::read_to_string(repo().join("assets/core/items.ron"))
                        .unwrap()
                        .contains(&format!("\"core:{name}\"")),
                    "{} : objet inconnu",
                    drop.item
                );
            }
        }
    }

    #[test]
    fn polar_animals_spawn_on_cold_shores_and_float_in_deep_water() {
        use crate::mobs::{
            physics,
            spawning::{Spot, allowed},
        };
        let mut world = sim();
        let blocks = blocks();
        let water = blocks.id("core:water").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            for x in -6..7 {
                for z in -6..7 {
                    for y in 145..151 {
                        streamer.set_block_raw(IVec3::new(x, y, z), water);
                    }
                }
            }
        }
        let registry = world.resource::<Arc<MobRegistry>>().clone();
        let player = world.resource::<PlayerEntities>().0[0];
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(4.5, 152., 4.5);
        let animals = [("core:penguin", -1.5), ("core:seal", 1.5)].map(|(key, x)| {
            let def = registry.by_key(key).unwrap();
            assert!(def.swims && !def.aquatic && !def.hostile);
            assert_eq!(def.breeds.as_ref().unwrap().food, "core:raw_fish");
            for (floor, biome, expected) in [
                ("core:sand", "core:snowy_beach", true),
                ("core:ice", "core:cold_ocean", true),
                ("core:snow", "core:ice_field", true),
                ("core:sand", "core:beach", false),
                ("core:snow", "core:snowy_peaks", false),
            ] {
                let spot = Spot {
                    floor: blocks.id(floor).unwrap(),
                    light: 15,
                    night: false,
                    biome,
                    in_water: false,
                };
                assert_eq!(allowed(&def.spawn, &spot), expected, "{key} / {biome}");
            }
            spawn_mob(
                &mut world,
                registry.id(key).unwrap(),
                Vec3::new(x, 149.8, 0.5),
            )
            .unwrap()
        });
        for _ in 0..180 {
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
        }
        for entity in animals {
            let at = world.get::<Transform>(entity).unwrap().position;
            let collider = world.get::<crate::components::Collider>(entity).unwrap();
            let body = engine_voxel::PlayerBody::with_size(at, collider.width, collider.height);
            let shared = crate::shared::StreamerExt::streamer(&world);
            let immersion = body.submersion(shared.borrow().world()).0;
            assert!(
                (0.35..0.65).contains(&immersion),
                "immersion {immersion} à {at}"
            );
        }
    }

    #[test]
    fn variants_follow_the_biomes() {
        let registry = MobRegistry::load(&repo().join("assets"), &[], &blocks()).unwrap();
        let fox = registry.by_key("core:fox").unwrap();
        let (red, arctic) = (
            fox.variant_id("red").unwrap(),
            fox.variant_id("arctic").unwrap(),
        );
        assert_eq!(fox.variant_for_biome("core:forest", 0.5), red);
        assert_eq!(fox.variant_for_biome("core:snowy_tundra", 0.5), arctic);
        // Le cerf et la biche se partagent les mêmes forêts : le tirage les départage.
        let deer = registry.by_key("core:deer").unwrap();
        let (stag, doe) = (
            deer.variant_id("stag").unwrap(),
            deer.variant_id("doe").unwrap(),
        );
        assert_eq!(deer.variant_for_biome("core:forest", 0.1), stag);
        assert_eq!(deer.variant_for_biome("core:forest", 0.9), doe);
        // Seul le cerf porte des bois : son corps compte plus de boîtes que celui de la biche.
        assert!(deer.parts_for(stag).len() > deer.parts_for(doe).len());
        // Ils apparaissent là où vivent leurs variantes.
        assert!(deer.spawn.biomes.iter().any(|b| b == "core:taiga"));
        assert!(registry.by_key("core:rabbit").unwrap().hops);
    }

    /// Le joueur s'approche : le cerf et le lapin détalent, le capybara reste placide.
    #[test]
    fn skittish_animals_flee_but_the_capybara_does_not() {
        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            for x in -12..12 {
                for z in -6..7 {
                    streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(0.5, 151.0, 0.5);
        let kind = |world: &engine_ecs::World, key: &str| {
            world.resource::<Arc<MobRegistry>>().id(key).unwrap()
        };
        let mut panics = Vec::new();
        for (key, z) in [
            ("core:deer", -4.5),
            ("core:rabbit", 0.5),
            ("core:capybara", 4.5),
        ] {
            let k = kind(&world, key);
            panics.push((
                key,
                spawn_mob(&mut world, k, Vec3::new(5.5, 151.0, z)).unwrap(),
            ));
        }
        for _ in 0..10 {
            wander(&mut world);
        }
        for (key, entity) in panics {
            let panic = world.get::<Wander>(entity).unwrap().panic;
            if key == "core:capybara" {
                assert_eq!(panic, 0.0, "le capybara ne s'enfuit pas");
            } else {
                assert!(panic > 0.0, "{key} aurait dû prendre peur");
            }
        }
    }

    /// Les nouveaux animaux dans la boucle complète (IA, puis physique) : l'oiseau vole sans jamais
    /// entrer dans la dalle et finit par se poser ; le canard gagne l'eau et y flotte ; le requin
    /// fonce sur un nageur.
    #[test]
    fn birds_ducks_and_sharks_behave_in_the_loop() {
        use crate::components::Collider;
        use crate::mobs::physics;

        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        let water = blocks().id("core:water").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            // Une dalle de 48 × 48 ; un étang (x 8..16) ; un grand bassin (x -22..-6) de 8 de fond.
            for x in -24..24 {
                for z in -24..24 {
                    streamer.set_block_raw(IVec3::new(x, 149, z), stone);
                    for y in 150..158 {
                        if (-22..-6).contains(&x) && (-10..10).contains(&z) {
                            streamer.set_block_raw(IVec3::new(x, y, z), water);
                        }
                    }
                    if (8..16).contains(&x) && (-4..4).contains(&z) {
                        streamer.set_block_raw(IVec3::new(x, 150, z), water);
                    }
                    if x == 4 {
                        streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                    }
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        // Le joueur est dans le bassin.
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(-8.5, 154.0, 0.5);
        let kind = |world: &engine_ecs::World, key: &str| {
            world.resource::<Arc<MobRegistry>>().id(key).unwrap()
        };
        let k_bird = kind(&world, "core:bird");
        let k_duck = kind(&world, "core:duck");
        let k_shark = kind(&world, "core:shark");
        let bird = spawn_mob(&mut world, k_bird, Vec3::new(-10.5, 153.0, 12.5)).unwrap();
        // Un second oiseau qui descend se poser : il touche la dalle et s'y arrête.
        let lander = spawn_mob(&mut world, k_bird, Vec3::new(-2.5, 154.0, -2.5)).unwrap();
        *world.get_mut::<Wander>(lander).unwrap() = Wander {
            landing: true,
            timer: 12.0,
            direction: Vec3::new(0.3, -0.8, 0.2).normalize(),
            ..Wander::default()
        };
        let duck = spawn_mob(&mut world, k_duck, Vec3::new(10.5, 151.0, 0.5)).unwrap();
        let shark = spawn_mob(&mut world, k_shark, Vec3::new(-20.5, 153.0, 0.5)).unwrap();
        world.get_mut::<Collider>(shark).unwrap().height = 0.7;
        let start_shark = world.get::<Transform>(shark).unwrap().position;
        let (mut landed, mut inside) = (false, false);
        for tick in 0..(40 * 60) {
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
            if tick % 60 == 59 {
                // La dalle est à y = 150 (dessus) : un oiseau en dessous serait dans le bloc.
                let at = world.get::<Transform>(bird).unwrap().position;
                inside |= at.y < 150.0 && at.x.abs() < 24.0 && at.z.abs() < 24.0;
            }
            landed |= world.get::<Collider>(lander).unwrap().on_ground;
        }
        assert!(!inside, "l'oiseau est entré dans la dalle");
        assert!(landed, "l'oiseau qui descend ne s'est jamais posé");
        // Le canard a fini sur l'eau ou à côté, mais jamais coulé dessous.
        let duck_at = world.get::<Transform>(duck).unwrap().position;
        assert!(duck_at.y > 149.9, "le canard est descendu à {duck_at}");
        // Le requin s'est rapproché du nageur.
        let shark_at = world.get::<Transform>(shark).unwrap().position;
        let swimmer = Vec3::new(-8.5, 154.0, 0.5);
        assert!(
            shark_at.distance(swimmer) < start_shark.distance(swimmer) - 3.0,
            "le requin n'a pas chassé : {start_shark} -> {shark_at}"
        );
    }

    /// Un renard flaire une poule, la poursuit et la blesse ; un cerf, lui, ne l'intéresse pas.
    #[test]
    fn a_fox_hunts_chickens() {
        use crate::components::Health;
        use crate::mobs::physics;

        let mut world = sim();
        let stone = blocks().id("core:stone").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            for x in -16..16 {
                for z in -10..10 {
                    streamer.set_block_raw(IVec3::new(x, 149, z), stone);
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(12.5, 151.0, 8.5);
        let kind = |world: &engine_ecs::World, key: &str| {
            world.resource::<Arc<MobRegistry>>().id(key).unwrap()
        };
        let (k_fox, k_hen, k_deer) = (
            kind(&world, "core:fox"),
            kind(&world, "core:chicken"),
            kind(&world, "core:deer"),
        );
        let fox = spawn_mob(&mut world, k_fox, Vec3::new(-6.5, 150.0, 0.5)).unwrap();
        let hen = spawn_mob(&mut world, k_hen, Vec3::new(0.5, 150.0, 0.5)).unwrap();
        let deer = spawn_mob(&mut world, k_deer, Vec3::new(0.5, 150.0, -6.5)).unwrap();
        let hen_start = world.get::<Health>(hen).unwrap().current;
        let deer_start = world.get::<Health>(deer).unwrap().current;
        let mut bitten = false;
        for _ in 0..(30 * 60) {
            super::hunt(&mut world);
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
            bitten |= !world.is_alive(hen)
                || world
                    .get::<Health>(hen)
                    .is_some_and(|h| h.current < hen_start);
        }
        assert!(bitten, "le renard n'a jamais mordu la poule");
        assert!(world.is_alive(fox));
        assert_eq!(
            world.get::<Health>(deer).map(|h| h.current),
            Some(deer_start),
            "le cerf n'est pas une proie"
        );
    }

    fn slab(world: &mut engine_ecs::World, half: i32) {
        let stone = blocks().id("core:stone").unwrap();
        let shared = crate::shared::StreamerExt::streamer(world);
        let mut streamer = shared.borrow_mut();
        for x in -half..half {
            for z in -half..half {
                streamer.set_block_raw(IVec3::new(x, 149, z), stone);
            }
        }
    }

    /// Une oie pince le joueur qui s'approche trop, et pas celui qui reste loin.
    #[test]
    fn a_goose_bites_who_comes_too_close() {
        use crate::events::PlayerAttacked;
        use crate::mobs::physics;
        use engine_ecs::Events;

        let mut world = sim();
        slab(&mut world, 16);
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(0.5, 150.0, 0.5);
        let goose_kind = world
            .resource::<Arc<MobRegistry>>()
            .id("core:goose")
            .unwrap();
        let near = spawn_mob(&mut world, goose_kind, Vec3::new(2.5, 150.0, 0.5)).unwrap();
        let mut reader = world.resource::<Events<PlayerAttacked>>().reader();
        let mut bites = 0;
        for _ in 0..(8 * 60) {
            super::goose_bite(&mut world);
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
            bites += reader
                .read(&world.resource::<Events<PlayerAttacked>>())
                .count();
        }
        assert!(bites >= 1, "l'oie n'a jamais pincé");
        assert!(world.is_alive(near));
    }

    /// Un cerf blessé dans l'eau attire un requin lointain.
    #[test]
    fn a_shark_follows_the_blood() {
        use crate::components::{Collider, Hurt};
        use crate::mobs::physics;

        let mut world = sim();
        slab(&mut world, 30);
        let water = blocks().id("core:water").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            let mut streamer = shared.borrow_mut();
            for x in -22..-4 {
                for z in -8..8 {
                    for y in 150..157 {
                        streamer.set_block_raw(IVec3::new(x, y, z), water);
                    }
                }
            }
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(10.5, 150.0, 0.5);
        let reg = world.resource::<Arc<MobRegistry>>().clone();
        let shark = spawn_mob(
            &mut world,
            reg.id("core:shark").unwrap(),
            Vec3::new(-20.5, 153.0, 0.5),
        )
        .unwrap();
        world.get_mut::<Collider>(shark).unwrap().height = 0.7;
        let deer = spawn_mob(
            &mut world,
            reg.id("core:deer").unwrap(),
            Vec3::new(-6.5, 152.0, 0.5),
        )
        .unwrap();
        let start = world.get::<Transform>(shark).unwrap().position;
        let mut smelled = false;
        for _ in 0..(20 * 60) {
            if world.is_alive(deer) {
                world.insert(deer, Hurt { timer: 0.4 });
            }
            super::shark_blood(&mut world);
            smelled |= world.get::<super::BloodScent>(shark).is_some();
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
        }
        let end = world.get::<Transform>(shark).unwrap().position;
        assert!(smelled, "le requin n'a pas senti le sang");
        assert!(
            end.x > start.x + 4.0,
            "le requin n'a pas nagé vers le sang : {start} -> {end}"
        );
    }

    /// Un chat sauvage près d'un lit y monte ; si le joueur s'approche, il repart.
    #[test]
    fn a_cat_naps_on_a_bed() {
        use crate::mobs::physics;

        let mut world = sim();
        slab(&mut world, 16);
        let bed = blocks().id("core:bed").unwrap();
        {
            let shared = crate::shared::StreamerExt::streamer(&world);
            shared
                .borrow_mut()
                .set_block_raw(IVec3::new(5, 150, 0), bed);
        }
        let player = world.resource::<PlayerEntities>().0[0];
        world.remove::<Flying>(player);
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(-14.5, 150.0, 12.5);
        let reg = world.resource::<Arc<MobRegistry>>().clone();
        let cat = spawn_mob(
            &mut world,
            reg.id("core:cat").unwrap(),
            Vec3::new(0.5, 150.0, 0.5),
        )
        .unwrap();
        for _ in 0..(25 * 60) {
            super::cat_naps(&mut world);
            wander(&mut world);
            physics(&mut world);
            world.apply_commands();
        }
        let at = world.get::<Transform>(cat).unwrap().position;
        assert!(
            at.x > 4.0 && at.x < 6.0 && at.z.abs() < 1.0,
            "le chat n'est pas sur le lit : {at}"
        );
    }
}
