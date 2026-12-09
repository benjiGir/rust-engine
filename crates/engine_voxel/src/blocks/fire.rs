//! Le feu : des blocs de flammes qui consument ce qui brûle autour d'eux et gagnent de proche en
//! proche.
//!
//! # Les règles
//!
//! Un feu vit dans une case libre, contre un **combustible** (bois, feuilles, herbes : voir
//! [`burns`]). Toutes les secondes environ, il peut ronger un voisin (la case devient du feu),
//! allumer une case libre proche qui touche du combustible, ou s'éteindre s'il n'a plus rien à
//! manger. L'eau l'éteint, la pluie aussi quand elle tombe sur lui.
//!
//! La lave allume ce qu'elle touche ou frôle.
//!
//! # Près des joueurs seulement
//!
//! Le feu ne se propage que dans la colonne de chunks d'un joueur et les huit qui l'entourent.
//! Dès qu'il n'y a plus personne, il **s'éteint** : on ne retrouve jamais une forêt brûlée en son
//! absence. Les quantités sont aussi bornées ([`MAX_FIRES`]).
//!
//! La liste des feux n'est pas sauvegardée : un feu relu avec son chunk est retrouvé par le
//! même sondage au hasard qui cherche la lave autour des joueurs.

use glam::IVec3;
use rustc_hash::FxHashMap;

use crate::ToolKind;
use crate::block::BlockId;
use crate::registry::{BlockDef, Shape};
use crate::streaming::ChunkStreamer;
use crate::world::World;

/// Le bloc des flammes.
pub const FIRE: &str = "core:fire";
/// Au plus ce nombre de feux à la fois : un incendie ne peut pas étouffer le serveur.
pub const MAX_FIRES: usize = 256;
/// Le feu vit à au plus ce nombre de colonnes de chunks d'un joueur.
const NEAR: i32 = 1;
/// Cases sondées par seconde autour de chaque joueur, et la demi-taille de la zone.
const SAMPLES_PER_SECOND: f32 = 9000.0;
const SCAN: IVec3 = IVec3::new(20, 12, 20);

const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Ce bloc brûle-t-il, quand son fichier ne le dit pas (`flammable:`) ? Les feuillages et les
/// herbes, et tout ce qui se taille à la hache sans rien renfermer ni piloter : un coffre ou une
/// machine ne part pas en fumée avec son contenu.
pub(crate) fn burns_by_default(
    tool: Option<ToolKind>,
    cutout: bool,
    sway: bool,
    behavior: bool,
    unbreakable: bool,
) -> bool {
    !unbreakable && ((cutout && sway) || (tool == Some(ToolKind::Axe) && !behavior))
}

/// Un feuillage ou une herbe : il flambe bien plus vite que le bois.
fn is_tinder(def: &BlockDef) -> bool {
    def.cutout || def.shape != Shape::Cube
}

/// Les feux en cours.
#[derive(Debug)]
pub struct FireSim {
    fire: BlockId,
    lava: BlockId,
    water: BlockId,
    /// Par case : les secondes avant le prochain pas, et le nombre de pas vécus.
    flames: FxHashMap<IVec3, (f32, u8)>,
    samples: f32,
    rng: u64,
    /// La propagation (réglage du monde). Sans elle, un feu brûle sur place et s'éteint.
    pub spread: bool,
}

impl FireSim {
    pub fn new(registry: &crate::BlockRegistry, seed: u64) -> Self {
        let id = |key: &str| registry.id(key).unwrap_or(BlockId::AIR);
        Self {
            fire: id(FIRE),
            lava: id("core:lava"),
            water: id("core:water"),
            flames: FxHashMap::default(),
            samples: 0.0,
            // Étaler la graine : un petit nombre donnerait d'abord des tirages tous proches de 0.
            rng: seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            spread: true,
        }
    }

    pub fn len(&self) -> usize {
        self.flames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.flames.is_empty()
    }

    /// Un nombre de 0 à 1 (xorshift).
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Un nombre entier de `-reach` à `reach`.
    fn offset(&mut self, reach: i32) -> i32 {
        ((self.random() * (2 * reach + 1) as f32) as i32).min(2 * reach) - reach
    }

    fn flammable(world: &World, pos: IVec3) -> bool {
        world.registry().def(world.block(pos)).flammable
    }

    fn fuelled(world: &World, pos: IVec3) -> bool {
        SIDES.iter().any(|&side| Self::flammable(world, pos + side))
    }

    fn doused(&self, world: &World, pos: IVec3) -> bool {
        SIDES
            .iter()
            .any(|&side| world.block(pos + side) == self.water)
    }

    /// Allume la case `pos`, si elle est libre (de l'air, ou une herbe qui brûle) et à sec.
    /// Les changements du monde sont notés dans `changed`.
    pub fn ignite(&mut self, s: &mut ChunkStreamer, pos: IVec3, changed: &mut Vec<IVec3>) -> bool {
        let world = s.world();
        let block = world.block(pos);
        let def = world.registry().def(block);
        let free = block.is_air() || (def.flammable && def.shape != Shape::Cube && !def.solid);
        if !free || self.doused(world, pos) || self.flames.len() >= MAX_FIRES {
            return false;
        }
        if !s.set_block_quiet(pos, self.fire) {
            return false;
        }
        let wait = 0.5 + self.random();
        self.flames.insert(pos, (wait, 0));
        changed.push(pos);
        true
    }

    fn put_out(&mut self, s: &mut ChunkStreamer, pos: IVec3, changed: &mut Vec<IVec3>) {
        self.flames.remove(&pos);
        if s.world().block(pos) == self.fire && s.set_block_quiet(pos, BlockId::AIR) {
            changed.push(pos);
        }
    }

    /// Un pas : `players` sont les positions des joueurs, `rained` dit si la pluie tombe sur une
    /// case. Renvoie les cases changées, à signaler au reste du jeu.
    pub fn step(
        &mut self,
        s: &mut ChunkStreamer,
        dt: f32,
        players: &[IVec3],
        rained: impl Fn(&World, IVec3) -> bool,
    ) -> Vec<IVec3> {
        let mut changed = Vec::new();
        self.scan(s, dt, players, &mut changed);
        let mut due = Vec::new();
        for (&pos, (wait, _)) in &mut self.flames {
            *wait -= dt;
            if *wait <= 0.0 {
                due.push(pos);
            }
        }
        // L'ordre d'une table de hachage n'est pas stable : on le fixe pour rejouer à l'identique.
        due.sort_unstable_by_key(|p| p.to_array());
        for pos in due {
            self.burn(s, pos, players, &rained, &mut changed);
        }
        changed
    }

    fn burn(
        &mut self,
        s: &mut ChunkStreamer,
        pos: IVec3,
        players: &[IVec3],
        rained: &impl Fn(&World, IVec3) -> bool,
        changed: &mut Vec<IVec3>,
    ) {
        let Some(&(_, age)) = self.flames.get(&pos) else {
            return;
        };
        if s.world().block(pos) != self.fire {
            // Cassé, noyé ou recouvert entre-temps.
            self.flames.remove(&pos);
            return;
        }
        let column = World::split(pos).0;
        let watched = players.iter().any(|&player| {
            let gap = World::split(player).0 - column;
            gap.x.abs() <= NEAR && gap.z.abs() <= NEAR
        });
        let wet = rained(s.world(), pos) && self.random() < 0.6;
        if !watched || wet || self.doused(s.world(), pos) {
            self.put_out(s, pos, changed);
            return;
        }
        let fuel: Vec<IVec3> = SIDES
            .iter()
            .map(|&side| pos + side)
            .filter(|&p| Self::flammable(s.world(), p))
            .collect();
        // Sans rien à manger, une flamme ne tient que quelques secondes.
        let worn = if fuel.is_empty() { 2 } else { 14 };
        if age >= worn && self.random() < if fuel.is_empty() { 0.4 } else { 0.15 } {
            self.put_out(s, pos, changed);
            return;
        }
        let wait = 0.6 + self.random() * 0.8;
        self.flames.insert(pos, (wait, age.saturating_add(1)));
        for target in fuel {
            let world = s.world();
            let tinder = is_tinder(world.registry().def(world.block(target)));
            if self.random() < if tinder { 0.22 } else { 0.035 } {
                self.consume(s, target, changed);
            }
        }
        if !self.spread {
            return;
        }
        // Les flammes lèchent surtout vers le haut.
        for _ in 0..4 {
            let near = pos
                + IVec3::new(
                    self.offset(1),
                    self.offset(1) + i32::from(self.random() < 0.4),
                    self.offset(1),
                );
            if s.world().block(near).is_air()
                && Self::fuelled(s.world(), near)
                && self.random() < 0.25
            {
                self.ignite(s, near, changed);
            }
        }
    }

    /// Le combustible rongé disparaît. Une flamme prend sa place si la propagation est active.
    fn consume(&mut self, s: &mut ChunkStreamer, pos: IVec3, changed: &mut Vec<IVec3>) {
        if !s.set_block_quiet(pos, BlockId::AIR) {
            return;
        }
        changed.push(pos);
        if self.spread && self.random() < 0.7 {
            self.ignite(s, pos, changed);
        }
    }

    /// Sonde des cases au hasard autour des joueurs : la lave y allume ce qu'elle frôle, et un
    /// feu relu avec son chunk reprend sa place dans la liste.
    fn scan(
        &mut self,
        s: &mut ChunkStreamer,
        dt: f32,
        players: &[IVec3],
        changed: &mut Vec<IVec3>,
    ) {
        self.samples += SAMPLES_PER_SECOND * dt.min(0.1);
        let count = self.samples as u32;
        self.samples -= count as f32;
        for &player in players {
            for _ in 0..count {
                let pos = player
                    + IVec3::new(
                        self.offset(SCAN.x),
                        self.offset(SCAN.y),
                        self.offset(SCAN.z),
                    );
                let block = s.world().block(pos);
                if block == self.lava {
                    self.lick(s, pos, changed);
                } else if block == self.fire
                    && !self.flames.contains_key(&pos)
                    && self.flames.len() < MAX_FIRES
                {
                    self.flames.insert(pos, (1.0, 0));
                }
            }
        }
    }

    /// La lave en `pos` allume peut-être une case proche qui touche un combustible : à côté
    /// d'elle ou un à deux blocs au-dessus.
    fn lick(&mut self, s: &mut ChunkStreamer, pos: IVec3, changed: &mut Vec<IVec3>) {
        let near = pos + IVec3::new(self.offset(2), (self.random() * 3.0) as i32, self.offset(2));
        let world = s.world();
        let block = world.block(near);
        if (block.is_air() && Self::fuelled(world, near)) || Self::tuft(world, near) {
            self.ignite(s, near, changed);
        }
    }

    /// Une herbe sèche sur pied : elle s'enflamme là où elle est.
    fn tuft(world: &World, pos: IVec3) -> bool {
        let def = world.registry().def(world.block(pos));
        def.flammable && def.shape != Shape::Cube && !def.solid
    }
}

#[cfg(test)]
mod tests;
