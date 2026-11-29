//! Ce qu'une machine ferait d'un objet **comme un joueur** (la main mécanique) : casser avec un
//! outil, labourer, fertiliser, puiser ou verser un fluide, poser, s'occuper d'une créature.
//!
//! La même question sert au script (« combien de temps, et est-ce possible ? ») et au jeu, qui
//! la repose au moment d'agir : rien n'est fait sur une réponse périmée.

use glam::IVec3;

use super::farming::{fertilized, tilled};
use super::machine_placement::machine_placement;
use crate::block::BlockId;
use crate::items::{ItemDef, ToolKind, break_time, can_harvest};
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;

/// L'engrais, le seul objet qui fait pousser une culture.
pub const FERTILIZER: &str = "core:fertilizer";
/// Le seau vide.
pub const BUCKET: &str = "core:bucket";

/// Le geste d'une machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MachineUse {
    /// Poser ce bloc (ou planter cette graine) devant elle.
    Place(BlockId),
    /// Casser le bloc avec l'outil tenu, en `seconds` pour un joueur.
    Mine {
        pos: IVec3,
        block: BlockId,
        seconds: f32,
    },
    Till {
        pos: IVec3,
        farmland: BlockId,
    },
    Fertilize {
        pos: IVec3,
        next: BlockId,
    },
    /// Remplir un seau vide du fluide de cette case.
    Scoop {
        pos: IVec3,
    },
    /// Vider un seau plein du fluide `fluid` dans cette case.
    Pour {
        pos: IVec3,
        fluid: BlockId,
    },
    /// Tondre, nourrir ou frapper une créature qui se tient dans la case : seul le jeu les voit.
    Creature,
}

impl MachineUse {
    /// La case du monde que ce geste modifie.
    pub fn target(self, front: IVec3) -> IVec3 {
        match self {
            Self::Mine { pos, .. }
            | Self::Till { pos, .. }
            | Self::Fertilize { pos, .. }
            | Self::Scoop { pos }
            | Self::Pour { pos, .. } => pos,
            Self::Place(_) | Self::Creature => front,
        }
    }

    /// Le temps qu'il demande, en secondes (0 : un geste).
    pub fn seconds(self) -> f32 {
        match self {
            Self::Mine { seconds, .. } => seconds,
            _ => 0.0,
        }
    }
}

/// Ce que ferait de `item` une machine qui regarde la case `front`, dans la direction `look`.
/// `None` : rien à faire avec lui ici.
pub fn machine_use(
    streamer: &ChunkStreamer,
    registry: &BlockRegistry,
    item: &ItemDef,
    front: IVec3,
    look: IVec3,
) -> Option<MachineUse> {
    let world = streamer.world();
    let there = world.block(front);
    let def = registry.def(there);
    // Le sol se travaille devant la machine ou, quand elle regarde à plat, une case plus bas.
    let reach = [Some(front), (look.y == 0).then(|| front - IVec3::Y)];
    let mut reach = reach.into_iter().flatten();

    if let Some(tool) = item.tool {
        match tool.kind {
            ToolKind::Pickaxe | ToolKind::Axe | ToolKind::Shovel => {
                // Seulement ce qui est fait pour cet outil : une pioche ne démonte pas une porte.
                let fit = !there.is_air()
                    && !def.liquid
                    && def.tool == Some(tool.kind)
                    && can_harvest(def, Some(&tool))
                    && !crate::shaped::is_shaped_block(def);
                return fit
                    .then(|| break_time(def, Some(&tool)))
                    .flatten()
                    .map(|seconds| MachineUse::Mine {
                        pos: front,
                        block: there,
                        seconds,
                    });
            }
            ToolKind::Hoe => {
                return reach.find_map(|pos| {
                    let farmland = tilled(world, registry, pos)?;
                    Some(MachineUse::Till { pos, farmland })
                });
            }
            ToolKind::Sword | ToolKind::Shears => {
                return (!def.solid).then_some(MachineUse::Creature);
            }
        }
    }
    if item.key == FERTILIZER {
        let next = fertilized(registry, there)?;
        return Some(MachineUse::Fertilize { pos: front, next });
    }
    if item.key == BUCKET {
        return reach
            .find(|&pos| registry.def(world.block(pos)).liquid)
            .map(|pos| MachineUse::Scoop { pos });
    }
    if let Some(fluid) = item
        .key
        .strip_suffix("_bucket")
        .and_then(|key| registry.id(key))
        .filter(|&id| registry.def(id).liquid)
    {
        let free = there.is_air() || def.liquid;
        return free.then_some(MachineUse::Pour { pos: front, fluid });
    }
    if let Some(block) = machine_placement(streamer, registry, item, front, look) {
        return Some(MachineUse::Place(block));
    }
    // Le reste ne sert qu'à nourrir une bête.
    (item.block.is_none() && !def.solid).then_some(MachineUse::Creature)
}
