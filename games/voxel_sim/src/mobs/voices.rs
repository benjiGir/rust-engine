//! La voix des créatures : un cri de temps en temps, un autre quand on la frappe, un dernier à sa
//! mort. Les sons viennent des données (`sounds` dans `entities.ron`) : une créature sans `sounds`
//! reste muette.
//!
//! La simulation ne joue rien : elle range les cris dans [`Cries`], et le serveur les envoie aux
//! joueurs assez proches (voir `server/step.rs`).

use std::sync::Arc;

use engine_ecs::{Entity, World};
use glam::Vec3;
use serde::Deserialize;

use crate::components::{Baby, Health, Mob, Transform};
use crate::mobs::{GameRng, MobRegistry};

/// Les sons d'une créature, par identifiant (`core:cow_idle`). Les prises `_1`, `_2`... du même
/// nom sont tirées au hasard par la fenêtre.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MobSounds {
    pub idle: Option<String>,
    pub hurt: Option<String>,
    pub death: Option<String>,
    /// Secondes entre deux cris (min, max). Par défaut : [`EVERY`].
    pub every: Option<(f32, f32)>,
}

/// Le silence entre deux cris d'une même créature, en secondes.
const EVERY: (f32, f32) = (10.0, 30.0);

/// Un petit a la voix plus aiguë.
const BABY_PITCH: f32 = 1.45;

impl MobSounds {
    /// Complète les noms courts avec l'espace de noms du fichier.
    pub fn qualify(mut self, namespace: &str) -> Self {
        for key in [&mut self.idle, &mut self.hurt, &mut self.death]
            .into_iter()
            .flatten()
        {
            if !key.contains(':') {
                *key = format!("{namespace}:{key}");
            }
        }
        self
    }

    /// Les identifiants cités, pour charger les fichiers à l'avance.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        [&self.idle, &self.hurt, &self.death].into_iter().flatten()
    }
}

/// Un cri à faire entendre.
#[derive(Debug, Clone, PartialEq)]
pub struct Cry {
    pub key: String,
    pub at: Vec3,
    pub pitch: f32,
}

/// Les cris du pas en cours, que le serveur vide à chaque image.
#[derive(Debug, Default)]
pub struct Cries(pub Vec<Cry>);

/// Les secondes avant le prochain cri d'une créature.
#[derive(Debug, Clone, Copy)]
struct Voice {
    quiet: f32,
}

/// La hauteur d'une voix : un peu variable d'un cri à l'autre, bien plus aiguë chez un petit.
fn pitch(world: &mut World, entity: Entity) -> f32 {
    let base = if world.has::<Baby>(entity) {
        BABY_PITCH
    } else {
        1.0
    };
    base * (0.92 + world.resource_mut::<GameRng>().next_f32() * 0.16)
}

fn push(world: &mut World, entity: Entity, key: String) {
    let Some(at) = world.get::<Transform>(entity).map(|t| t.position) else {
        return;
    };
    let pitch = pitch(world, entity);
    if let Some(mut cries) = world.get_resource_mut::<Cries>() {
        cries.0.push(Cry { key, at, pitch });
    }
}

fn sounds_of(world: &World, entity: Entity) -> Option<MobSounds> {
    let kind = world.get::<Mob>(entity)?.kind;
    let registry = world.get_resource::<Arc<MobRegistry>>()?;
    let variant = world
        .get::<super::variants::Variant>(entity)
        .map_or(0, |v| v.0);
    Some(registry.get(kind)?.sounds_for(variant).clone())
}

/// Le cri d'une créature qu'on vient de frapper. Un coup fatal laisse la place au cri de mort.
pub fn hurt(world: &mut World, entity: Entity) {
    if world
        .get::<Health>(entity)
        .is_some_and(|h| h.current <= 0.0)
    {
        return;
    }
    if let Some(key) = sounds_of(world, entity).and_then(|s| s.hurt) {
        push(world, entity, key);
    }
}

/// Les cris au fil du temps. Une créature qui apparaît attend avant son premier cri : un troupeau
/// ne crie pas d'une seule voix.
pub fn idle(world: &mut World) {
    let dt = world.resource::<crate::mobs::FixedDt>().0;
    let mut waiting = Vec::new();
    world
        .query::<&Mob>()
        .for_each(|entity, _| waiting.push(entity));
    for entity in waiting {
        let Some(sounds) = sounds_of(world, entity) else {
            continue;
        };
        let Some(key) = sounds.idle else {
            continue;
        };
        let (min, max) = sounds.every.unwrap_or(EVERY);
        let left = world.get_mut::<Voice>(entity).map(|mut voice| {
            voice.quiet -= dt;
            voice.quiet
        });
        let next = |world: &mut World, from: f32| {
            from + world.resource_mut::<GameRng>().next_f32() * (max - from).max(0.0)
        };
        match left {
            None => {
                let quiet = next(world, 1.0);
                world.insert(entity, Voice { quiet });
            }
            Some(left) if left <= 0.0 => {
                let quiet = next(world, min);
                world.insert(entity, Voice { quiet });
                push(world, entity, key);
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::tests::sim;
    use crate::mobs::{damage_mob, spawn_mob};

    fn heard(world: &mut World) -> Vec<Cry> {
        std::mem::take(&mut world.resource_mut::<Cries>().0)
    }

    #[test]
    fn variant_calls_are_loaded_and_follow_the_animal() {
        let mut world = sim();
        let registry = world.resource::<Arc<MobRegistry>>().clone();
        let keys = registry.voice_keys();
        for (species, breed, voice) in [
            ("core:bird", "gull", "gull"),
            ("core:bird", "parrot", "parrot"),
            ("core:bird", "sparrow", "bird"),
            ("core:deer", "stag", "deer"),
            ("core:deer", "doe", "doe"),
        ] {
            let kind = registry.id(species).unwrap();
            let def = registry.get(kind).unwrap();
            let mob = spawn_mob(&mut world, kind, Vec3::new(5.5, 60.0, 5.5)).unwrap();
            world.insert(
                mob,
                super::super::variants::Variant(def.variant_id(breed).unwrap()),
            );
            let sounds = sounds_of(&world, mob).unwrap();
            for (event, key) in
                ["idle", "hurt", "death"]
                    .into_iter()
                    .zip([sounds.idle, sounds.hurt, sounds.death])
            {
                let key = key.unwrap();
                assert_eq!(key, format!("core:{voice}_{event}"));
                assert!(keys.contains(&key));
            }
        }
    }

    #[test]
    fn a_creature_cries_now_and_then_and_when_hit_but_not_on_the_fatal_blow() {
        let mut world = sim();
        world.insert_resource(Cries::default());
        let cow = world.resource::<Arc<MobRegistry>>().id("core:cow").unwrap();
        let mob = spawn_mob(&mut world, cow, Vec3::new(5.5, 60.0, 5.5)).unwrap();
        // Au plus 30 s de silence par défaut, à 60 pas par seconde.
        let dt = world.resource::<crate::mobs::FixedDt>().0;
        idle(&mut world);
        assert!(heard(&mut world).is_empty(), "pas de cri à l'apparition");
        for _ in 0..(31.0 / dt) as u32 {
            idle(&mut world);
        }
        let cries = heard(&mut world);
        assert!(!cries.is_empty() && cries.iter().all(|c| c.key == "core:cow_idle"));

        assert!(damage_mob(&mut world, mob, 1.0, Vec3::X));
        assert_eq!(heard(&mut world)[0].key, "core:cow_hurt");

        world.remove::<crate::components::Hurt>(mob);
        assert!(damage_mob(&mut world, mob, 1000.0, Vec3::X));
        assert!(heard(&mut world).is_empty());
    }
}
