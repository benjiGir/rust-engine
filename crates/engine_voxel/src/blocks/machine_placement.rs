//! Ce qu'une machine poserait avec un objet : le bloc, ou le premier stade de la plante d'une
//! graine, aux mêmes conditions qu'un joueur.

use glam::IVec3;

use super::block_rules::is_supported;
use super::paired_block;
use crate::block::BlockId;
use crate::items::ItemDef;
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;

/// Le bloc que cet objet donnerait en `pos`, posé par une machine qui regarde vers `look`.
/// `None` : l'objet ne se pose pas, la case est prise, il manque un support, ou le bloc tient
/// sur deux cases (porte, lit).
pub fn machine_placement(
    streamer: &ChunkStreamer,
    registry: &BlockRegistry,
    item: &ItemDef,
    pos: IVec3,
    look: IVec3,
) -> Option<BlockId> {
    let block = item
        .block
        .or_else(|| item.plants.as_deref().and_then(|key| registry.id(key)))
        .or_else(|| item.places.as_deref().and_then(|key| registry.id(key)))?;
    // Comme posé sur le dessus d'une case, en regardant dans le sens de la machine.
    let block = registry.placement_variant(block, look.as_vec3(), IVec3::Y, 0.0);
    if paired_block::partner(registry, pos, block).is_some() {
        return None;
    }
    // De l'air, ou un liquide que le bloc chasse.
    let there = streamer.world().block(pos);
    let free = there.is_air() || registry.def(there).liquid;
    let support = registry.def(block).support;
    (free && is_supported(streamer, registry, pos, support)).then_some(block)
}
