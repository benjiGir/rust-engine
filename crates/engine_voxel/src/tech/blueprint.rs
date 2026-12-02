//! Les gabarits vus du moteur : ce qu'une copie retient d'une construction, comment on la relit
//! (tournée d'un quart de tour ou non), et les deux blocs qui s'en servent.
//!
//! # Ce qu'un gabarit retient
//!
//! La clé de chaque bloc (l'orientation en fait partie), l'état orienté des pistons, inverseurs,
//! répéteurs et hélices, et les pièces des cases de formes. **Rien d'autre** : ni le contenu des
//! coffres, ni l'énergie, ni les fluides, ni les réglages. Une machine rebâtie est neuve.
//!
//! Un bloc n'est copié que s'il peut être **payé** : il a un objet qui le pose. Un fil allumé ou
//! une herse ouverte se copient éteint ou fermée ; une porte ouverte, fermée. Une culture se copie
//! à son premier stade, payée d'une graine. Les liquides, le socle et les têtes de piston sont
//! laissés de côté et comptés ([`Captured`]).
//!
//! # Les blocs
//!
//! - le **bâtisseur** ([`BUILDER`]) : une case pour le gabarit ; tant que la rotation l'entraîne,
//!   il demande au jeu de poser un bloc à intervalle régulier ([`MachineAction::Build`]) ;
//! - la **table à dessin** ([`DRAWING_TABLE`]) : un bloc sans état, son écran est tenu par le jeu.

use std::collections::{BTreeMap, HashMap};

use glam::IVec3;
use serde::{Deserialize, Serialize};

use crate::block::BlockId;
use crate::blocks::block_rules::{can_fall_through, is_supported};
use crate::blocks::paired_block;
use crate::chunk::BlockEntity;
use crate::grid::{GridId, GridPos};
use crate::items::ItemRegistry;
use crate::motion::subgrid::{TurnAxis, is_oriented, turned_entity};
use crate::registry::{BlockRegistry, StateKind};
use crate::streaming::ChunkStreamer;
use crate::tech::capabilities::Inventory;
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext};
use crate::world::World;

/// Les noms des comportements dans `blocks.ron`.
pub const BUILDER: &str = "core:builder";
pub const DRAWING_TABLE: &str = "core:drawing_table";
/// Le plus long côté d'un gabarit, en blocs.
pub const TEMPLATE_SIDE: i32 = 32;
/// La rotation (tours par minute) à laquelle un bâtisseur pose un bloc par tick de machine ; à
/// une vitesse plus basse, il attend proportionnellement plus.
const FULL_SPEED: f32 = 64.0;
/// Le plus long délai entre deux blocs, en ticks de machine (20 par seconde).
const SLOWEST: u32 = 40;

/// Une sorte de bloc d'un gabarit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TemplateBlock {
    /// La clé du bloc, orientation comprise.
    pub block: String,
    /// L'état à rendre au bloc (orientation d'un piston, pièces d'une case de formes) ; vide le
    /// plus souvent.
    pub data: Vec<u8>,
}

/// Une construction copiée.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    /// Largeur (x), hauteur (y) et profondeur (z).
    pub size: [u8; 3],
    pub palette: Vec<TemplateBlock>,
    /// Une valeur par case, dans l'ordre x puis z puis y : 0 pour le vide, sinon l'indice dans
    /// la palette plus un.
    pub cells: Vec<u16>,
    /// Les cases qui sont la seconde moitié d'une porte, d'un lit ou d'une plante haute.
    pub halves: u16,
}

/// Le résultat d'une copie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub template: Template,
    /// Les blocs laissés de côté, par nom.
    pub skipped: BTreeMap<String, u32>,
}

/// Pourquoi une copie est refusée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    /// Un côté dépasse [`TEMPLATE_SIDE`].
    TooLarge,
    /// Rien à copier entre les deux coins.
    Empty,
    /// Une partie de la zone n'est pas chargée.
    NotLoaded,
}

/// Un bloc à poser, une fois le gabarit tourné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Sa place depuis le coin le plus bas du gabarit tourné.
    pub at: IVec3,
    pub block: BlockId,
    pub data: Vec<u8>,
    /// L'autre moitié d'une porte, d'un lit ou d'une plante haute, posée du même geste.
    pub pair: Option<(IVec3, BlockId)>,
}

impl Planned {
    /// L'état à donner au bloc une fois posé.
    pub fn entity(&self, registry: &BlockRegistry) -> Option<BlockEntity> {
        let leaves = registry.def(self.block).behavior.as_deref() == Some("core:leaves");
        // Des feuilles posées ne se décomposent pas : une entité de bloc les marque.
        (leaves || !self.data.is_empty()).then(|| BlockEntity {
            data: self.data.clone(),
            ..BlockEntity::default()
        })
    }
}

/// Le bloc qu'une copie retient pour `block` : lui-même au repos s'il a un objet qui le pose,
/// sa forme éteinte ou fermée sinon ; `None` si on ne peut pas le payer.
pub fn copy_of(registry: &BlockRegistry, items: &ItemRegistry, block: BlockId) -> Option<BlockId> {
    let def = registry.def(block);
    if block.is_air() || def.liquid || def.hardness < 0.0 {
        return None;
    }
    if crate::shaped::is_shaped_block(def) {
        return Some(block);
    }
    if def.behavior.as_deref() == Some("core:crop") {
        return seedling(registry, items, block);
    }
    let rest = at_rest(registry, block);
    if items.of_block(rest).is_some() {
        return Some(rest);
    }
    let def = registry.def(rest);
    let stem = ["_on", "_open", "_lit", "_stop"]
        .iter()
        .find_map(|end| def.key.strip_suffix(end))?;
    let off = registry.id(stem)?;
    (def.behavior.is_some()
        && registry.def(off).behavior == def.behavior
        && items.of_block(off).is_some())
    .then_some(off)
}

/// Une culture se copie à son premier stade : on la paie d'une graine, et elle repousse.
fn seedling(registry: &BlockRegistry, items: &ItemRegistry, block: BlockId) -> Option<BlockId> {
    let (stem, stage) = registry.def(block).key.rsplit_once('_')?;
    stage.parse::<u32>().ok()?;
    let first = registry.id(&format!("{stem}_0"))?;
    seed_of(registry, items, first).map(|_| first)
}

/// La graine qui plante ce bloc de culture.
pub fn seed_of(
    registry: &BlockRegistry,
    items: &ItemRegistry,
    block: BlockId,
) -> Option<crate::items::ItemId> {
    let key = &registry.def(block).key;
    items
        .iter()
        .find_map(|(id, def)| (def.plants.as_deref() == Some(key.as_str())).then_some(id))
}

/// La variante d'un bloc fermée et seule : une porte close, un coffre non raccordé.
fn at_rest(registry: &BlockRegistry, block: BlockId) -> BlockId {
    let def = registry.def(block);
    if !def
        .states
        .iter()
        .any(|s| matches!(s, StateKind::DoorOpen | StateKind::ChestPart))
    {
        return block;
    }
    let values: Vec<u8> = def
        .states
        .iter()
        .zip(&def.state_values)
        .map(|(state, &v)| match state {
            StateKind::DoorOpen | StateKind::ChestPart => 0,
            _ => v,
        })
        .collect();
    registry.variant(block, &values)
}

/// Une moitié qui se pose avec l'autre : le pied d'un lit, le bas d'une porte ou d'une plante.
fn is_first_half(registry: &BlockRegistry, block: BlockId, to_other: IVec3) -> bool {
    match crate::blocks::bed::part(registry, block) {
        Some(head) => !head,
        None => to_other == IVec3::Y,
    }
}

impl Template {
    /// Copie la boîte dont `a` et `b` sont deux coins.
    pub fn capture(
        streamer: &ChunkStreamer,
        items: &ItemRegistry,
        a: IVec3,
        b: IVec3,
    ) -> Result<Captured, CaptureError> {
        let registry = streamer.world().registry().clone();
        let (min, max) = (a.min(b), a.max(b));
        let size = max - min + IVec3::ONE;
        if size.max_element() > TEMPLATE_SIDE {
            return Err(CaptureError::TooLarge);
        }
        // Le bloc retenu à cet endroit du monde.
        let seen = |p: IVec3| copy_of(&registry, items, streamer.world().block(p));
        let mut template = Template {
            size: size.to_array().map(|v| v as u8),
            ..Template::default()
        };
        let mut known: HashMap<TemplateBlock, u16> = HashMap::new();
        let mut skipped = BTreeMap::new();
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    let p = IVec3::new(x, y, z);
                    if !streamer.is_generated(World::chunk_containing(p.as_vec3())) {
                        return Err(CaptureError::NotLoaded);
                    }
                    let block = streamer.world().block(p);
                    if block.is_air() {
                        template.cells.push(0);
                        continue;
                    }
                    let kept = seen(p).filter(|&kept| {
                        // Une moitié ne se copie qu'avec l'autre.
                        match paired_block::partner(&registry, p, kept) {
                            Some((other, expected)) => {
                                other.cmpge(min).all()
                                    && other.cmple(max).all()
                                    && seen(other) == Some(at_rest(&registry, expected))
                            }
                            None => true,
                        }
                    });
                    let entry = kept.and_then(|kept| {
                        let def = registry.def(kept);
                        let entity = streamer.block_entity(p);
                        let data = if crate::shaped::is_shaped_block(def) {
                            let data = entity.map(|e| e.data.clone()).unwrap_or_default();
                            if crate::shaped::read(entity).is_empty() {
                                return None;
                            }
                            data
                        } else if is_oriented(&registry, kept) {
                            let facing = entity.and_then(|e| e.data.first().copied());
                            facing.map_or_else(Vec::new, |f| vec![f, 0])
                        } else {
                            Vec::new()
                        };
                        Some(TemplateBlock {
                            block: def.key.clone(),
                            data,
                        })
                    });
                    let Some(entry) = entry else {
                        *skipped.entry(registry.def(block).name.clone()).or_insert(0) += 1;
                        template.cells.push(0);
                        continue;
                    };
                    if let Some(kept) = kept
                        && let Some((other, _)) = paired_block::partner(&registry, p, kept)
                        && !is_first_half(&registry, kept, other - p)
                    {
                        template.halves += 1;
                    }
                    let index = *known.entry(entry.clone()).or_insert_with(|| {
                        template.palette.push(entry);
                        template.palette.len() as u16
                    });
                    template.cells.push(index);
                }
            }
        }
        if template.palette.is_empty() {
            return Err(CaptureError::Empty);
        }
        Ok(Captured { template, skipped })
    }

    /// Largeur, hauteur et profondeur.
    pub fn extent(&self) -> IVec3 {
        IVec3::new(
            self.size[0].into(),
            self.size[1].into(),
            self.size[2].into(),
        )
    }

    /// [`Self::extent`] après `turns` quarts de tour.
    pub fn turned_extent(&self, turns: u8) -> IVec3 {
        let size = self.extent();
        if turns.is_multiple_of(2) {
            size
        } else {
            IVec3::new(size.z, size.y, size.x)
        }
    }

    /// Le nombre de cases occupées.
    pub fn filled(&self) -> usize {
        self.cells.iter().filter(|&&c| c != 0).count()
    }

    /// Le nombre de blocs à poser : une porte compte pour un, comme dans [`Self::plan`].
    pub fn pieces(&self) -> usize {
        self.filled().saturating_sub(usize::from(self.halves))
    }

    /// Les blocs à poser après `turns` quarts de tour autour de la verticale, de bas en haut. Un
    /// bloc dont le mod a disparu est ignoré.
    pub fn plan(&self, registry: &BlockRegistry, turns: u8) -> Vec<Planned> {
        let size = self.extent();
        if size.min_element() <= 0 || size.max_element() > TEMPLATE_SIDE {
            return Vec::new();
        }
        let turns = turns % 4;
        let turn = |p: IVec3| TurnAxis::Yaw.quarter(p, i32::from(turns));
        // Le coin le plus bas après rotation : on y ramène l'origine.
        let corner = turn(IVec3::ZERO).min(turn(size - IVec3::ONE));
        let mut placed: HashMap<IVec3, (BlockId, Vec<u8>)> = HashMap::new();
        for (index, &cell) in self.cells.iter().enumerate() {
            let Some(entry) = usize::from(cell)
                .checked_sub(1)
                .and_then(|i| self.palette.get(i))
            else {
                continue;
            };
            let Some(block) = registry.id(&entry.block) else {
                continue;
            };
            let index = index as i32;
            let from = IVec3::new(
                index % size.x,
                index / (size.x * size.z),
                (index / size.x) % size.z,
            );
            let block = paired_block::turned(registry, block, turns);
            let data = if entry.data.is_empty() {
                Vec::new()
            } else {
                let entity = BlockEntity {
                    data: entry.data.clone(),
                    ..BlockEntity::default()
                };
                turned_entity(registry, block, entity, TurnAxis::Yaw, turns).data
            };
            placed.insert(turn(from) - corner, (block, data));
        }
        let mut plan: Vec<Planned> = placed
            .iter()
            .filter_map(|(&at, (block, data))| {
                let pair = match paired_block::partner(registry, at, *block) {
                    Some((other, expected)) => {
                        let there = placed.get(&other).map(|(b, _)| *b);
                        // La seconde moitié part avec la première.
                        if there != Some(expected) || !is_first_half(registry, *block, other - at) {
                            return None;
                        }
                        Some((other, expected))
                    }
                    None => None,
                };
                Some(Planned {
                    at,
                    block: *block,
                    data: data.clone(),
                    pair,
                })
            })
            .collect();
        plan.sort_by_key(|p| (p.at.y, p.at.z, p.at.x));
        plan
    }
}

/// Le bloc `block` tiendrait-il en `pos` : son support est là, et il ne tomberait pas aussitôt.
pub fn would_stay(streamer: &ChunkStreamer, pos: IVec3, block: BlockId) -> bool {
    let registry = streamer.world().registry().clone();
    let def = registry.def(block);
    is_supported(streamer, &registry, pos, def.support)
        && !(def.gravity && can_fall_through(&registry, streamer.world().block(pos - IVec3::Y)))
}

/// Le nombre de ticks de machine entre deux blocs pour une rotation de `speed`.
pub fn build_delay(speed: f32) -> u32 {
    ((FULL_SPEED / speed.abs()).round() as u32).clamp(1, SLOWEST)
}

/// Les cases d'un bloc de gabarit qui en a : celle du gabarit d'un bâtisseur.
pub(crate) fn slots_of(behavior: &str) -> Option<usize> {
    (behavior == BUILDER).then_some(1)
}

/// Le comportement du bâtisseur : sa case, et un pas de construction à intervalle régulier tant
/// qu'il tourne.
pub(crate) struct Builder;

impl BlockBehavior for Builder {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                e.caps_mut()
                    .inventory
                    .get_or_insert_with(|| Inventory::new(1));
            });
            ctx.schedule(at, 1);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            // Les structures mobiles ne bâtissent rien.
            if at.grid != GridId::WORLD {
                continue;
            }
            let speed = ctx
                .grids
                .read(at, |e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
                .flatten()
                .unwrap_or(0.0);
            // Sans rotation, il dort : le réseau le réveillera.
            if speed != 0.0 {
                ctx.act(MachineAction::Build { pos: at.pos });
                ctx.reschedule(at, build_delay(speed));
            }
        }
    }
}

#[cfg(test)]
mod tests;
