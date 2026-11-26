//! Les pièges des circuits : le tonnelet de poudre et le coffre à déclencheur.
//!
//! - **Tonnelet de poudre** : inerte tant qu'il ne reçoit pas de signal. Le casser le rend à
//!   l'inventaire comme n'importe quel bloc (même la mèche allumée : on le désamorce). Sous
//!   tension, sa mèche s'allume, il clignote, puis il saute : le jeu applique le souffle
//!   ([`MachineAction::Explode`]).
//! - **Coffre à déclencheur** : un coffre ordinaire qui émet un signal tant qu'un joueur le
//!   tient ouvert. C'est le serveur du jeu qui sait qui l'ouvre : il règle sa puissance
//!   ([`Machines::set_power`](crate::tech::machines::Machines::set_power)).

use std::rc::Rc;

use glam::Vec3;

use crate::block::BlockId;
use crate::grid::{GridId, GridPos};
use crate::registry::BlockRegistry;
use crate::tech::circuits::restyle;
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext, received_power};
use crate::tech::storage::StorageChest;

/// Le comportement du tonnelet de poudre, et son bloc inerte.
pub const KEG_KEY: &str = "core:powder_keg";
/// Le comportement (et le bloc) du coffre à déclencheur.
pub const TRIGGER_CHEST_KEY: &str = "core:trigger_chest";
/// La durée de la mèche, en ticks (20 par seconde) : le temps de fuir.
pub const FUSE_TICKS: u8 = 40;
/// Le clignotement de la mèche, en ticks.
const BLINK_TICKS: u8 = 4;
/// Le rayon du souffle, en blocs.
pub const KEG_RADIUS: f32 = 3.5;
/// Les dégâts au cœur du souffle ; ils décroissent jusqu'au double du rayon.
pub const KEG_DAMAGE: f32 = 22.0;

/// Le tonnelet : inerte, ou allumé (deux apparences qui alternent).
pub struct PowderKeg {
    idle: BlockId,
    lit: BlockId,
    flash: BlockId,
}

impl PowderKeg {
    fn is_lit(&self, block: BlockId) -> bool {
        block == self.lit || block == self.flash
    }

    fn powered(ctx: &MachineContext, at: GridPos) -> bool {
        ctx.grids
            .get(at.grid)
            .is_some_and(|g| received_power(&*g.borrow(), at.pos) > 0)
    }

    /// Allume la mèche d'un tonnelet inerte qui reçoit un signal. Sur un navire, il reste
    /// inerte : le souffle ne sait agir que sur le monde.
    fn light_if_powered(&self, ctx: &mut MachineContext, at: GridPos) {
        if at.grid == GridId::WORLD && ctx.block(at) == self.idle && Self::powered(ctx, at) {
            restyle(ctx, at, self.lit, |e| e.data = vec![FUSE_TICKS]);
            ctx.schedule(at, BLINK_TICKS.into());
        }
    }
}

impl BlockBehavior for PowderKeg {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if self.is_lit(ctx.block(at)) {
                // Une mèche relancée (partie rechargée) ou allumée par un autre souffle.
                if ctx.ensure_block_entity(at) {
                    ctx.with_block_entity(at, |e| {
                        if e.data.is_empty() {
                            e.data = vec![FUSE_TICKS];
                        }
                    });
                    ctx.schedule(at, BLINK_TICKS.into());
                }
            } else {
                self.light_if_powered(ctx, at);
            }
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            self.light_if_powered(ctx, at);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            let block = ctx.block(at);
            if !self.is_lit(block) {
                continue;
            }
            let fuse = ctx
                .block_entity(at)
                .and_then(|e| e.data.first().copied())
                .unwrap_or(0);
            let left = fuse.saturating_sub(BLINK_TICKS);
            if left == 0 {
                ctx.set_block(at, BlockId::AIR);
                ctx.act(MachineAction::Explode {
                    center: at.pos.as_vec3() + Vec3::splat(0.5),
                    radius: KEG_RADIUS,
                    damage: KEG_DAMAGE,
                });
            } else {
                let next = if block == self.lit {
                    self.flash
                } else {
                    self.lit
                };
                restyle(ctx, at, next, |e| e.data = vec![left]);
                ctx.schedule(at, BLINK_TICKS.into());
            }
        }
    }
}

/// Le coffre à déclencheur : tout se passe comme dans un coffre, sauf que son signal retombe
/// quand la partie est rechargée (plus personne ne le tient ouvert).
pub struct TriggerChest {
    storage: Rc<StorageChest>,
}

impl TriggerChest {
    pub fn new(storage: Rc<StorageChest>) -> Self {
        Self { storage }
    }
}

impl BlockBehavior for TriggerChest {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.storage.placed(ctx, positions);
    }

    fn loaded(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if ctx.power(at) > 0 {
                ctx.with_block_entity(at, |e| e.power = 0);
                ctx.notify_neighbors(at);
            }
        }
        self.storage.loaded(ctx, positions);
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.storage.neighbor_changed(ctx, positions);
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.storage.scheduled_tick(ctx, positions);
    }

    fn random_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.storage.random_tick(ctx, positions);
    }

    fn used(&self, ctx: &mut MachineContext, at: GridPos) -> bool {
        self.storage.used(ctx, at)
    }
}

/// Le tonnelet de poudre, s'il est dans le registre.
pub fn natives(registry: &BlockRegistry) -> Vec<(&'static str, Rc<dyn BlockBehavior>)> {
    let ids = (
        registry.id(KEG_KEY),
        registry.id("core:powder_keg_lit"),
        registry.id("core:powder_keg_flash"),
    );
    let (Some(idle), Some(lit), Some(flash)) = ids else {
        return Vec::new();
    };
    vec![(KEG_KEY, Rc::new(PowderKeg { idle, lit, flash }))]
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use glam::IVec3;

    use super::*;
    use crate::items::ItemRegistry;
    use crate::tech::crafting::{Brewing, Recipes, Smelting};
    use crate::tech::machines::Machines;
    use crate::tech::machines::tests::loaded_streamer;
    use crate::{BlockAccess, ChunkStreamer};

    struct Rig {
        world: RefCell<ChunkStreamer>,
        machines: Machines,
        actions: Vec<MachineAction>,
    }

    impl Rig {
        fn new() -> Self {
            let world = loaded_streamer();
            let blocks = world.borrow().world().registry().clone();
            let mut machines = Machines::with_natives(&blocks);
            let items = Arc::new(ItemRegistry::builtin(&blocks).unwrap());
            let recipes = Recipes::builtin(&items).unwrap();
            crate::tech::containers::register(
                &mut machines,
                &blocks,
                items.clone(),
                Arc::new(Smelting::builtin(&items).unwrap()),
                Arc::new(Brewing::builtin(&items).unwrap()),
                &recipes,
            );
            Self {
                world,
                machines,
                actions: Vec::new(),
            }
        }

        fn id(&self, key: &str) -> BlockId {
            self.world.borrow().world().registry().id(key).unwrap()
        }

        fn place(&mut self, pos: IVec3, key: &str) {
            let block = self.id(key);
            assert!(self.world.borrow_mut().set_block(pos, block), "{pos}");
            self.machines
                .block_changed(&self.world, pos, &mut self.actions);
        }

        fn run(&mut self, ticks: u32) {
            for _ in 0..ticks {
                self.machines.run_tick(&self.world, &mut self.actions);
            }
        }

        fn key_at(&self, pos: IVec3) -> String {
            let world = self.world.borrow();
            let block = BlockAccess::block(&*world, pos);
            world.world().registry().def(block).key.clone()
        }

        fn blasts(&self) -> usize {
            self.actions
                .iter()
                .filter(|a| matches!(a, MachineAction::Explode { .. }))
                .count()
        }
    }

    /// Une ligne au-dessus du sol : un levier, un câble, un tonnelet.
    fn line(rig: &mut Rig) -> [IVec3; 3] {
        let at = IVec3::new(2, 100, 2);
        let cells = [at, at + IVec3::X, at + 2 * IVec3::X];
        for cell in cells {
            rig.place(cell - IVec3::Y, "core:stone");
        }
        rig.place(cells[0], "core:lever");
        rig.place(cells[1], "core:wire");
        rig.place(cells[2], KEG_KEY);
        cells
    }

    #[test]
    fn a_keg_waits_for_a_signal() {
        let mut rig = Rig::new();
        let [_, _, keg] = line(&mut rig);
        rig.run(200);
        assert_eq!(rig.key_at(keg), KEG_KEY);
        assert_eq!(rig.blasts(), 0);
    }

    #[test]
    fn a_powered_keg_burns_its_fuse_then_blows_up_once() {
        let mut rig = Rig::new();
        let [lever, _, keg] = line(&mut rig);
        rig.machines.use_block(&rig.world, lever, &mut rig.actions);
        rig.run(10);
        assert!(rig.key_at(keg).starts_with("core:powder_keg_"));
        assert_eq!(rig.blasts(), 0, "la mèche laisse le temps de fuir");
        rig.run(u32::from(FUSE_TICKS) + 10);
        assert_eq!(rig.key_at(keg), "core:air");
        assert_eq!(rig.blasts(), 1);
    }

    #[test]
    fn a_trigger_chest_powers_the_wire_and_forgets_on_reload() {
        let mut rig = Rig::new();
        let [lever, wire, keg] = line(&mut rig);
        rig.place(lever, TRIGGER_CHEST_KEY);
        rig.run(5);
        assert_eq!(rig.key_at(keg), KEG_KEY);
        let chest = GridPos::world(lever);
        let mut streamer = rig.world.borrow_mut();
        let mut entity = streamer.block_entity(lever).cloned().unwrap_or_default();
        entity.power = 15;
        streamer.set_block_entity(lever, Some(entity));
        drop(streamer);
        // Rechargé tel quel : le signal retombe, rien ne saute.
        rig.machines
            .blocks_loaded(&rig.world, &[chest.pos], &mut rig.actions);
        rig.run(10);
        assert_eq!(rig.key_at(wire), "core:wire");
        assert_eq!(rig.key_at(keg), KEG_KEY);
    }
}
