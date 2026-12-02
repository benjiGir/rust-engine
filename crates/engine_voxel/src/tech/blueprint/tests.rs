use glam::Vec3;

use super::*;
use crate::streaming::{StreamingConfig, tests::pump_until_idle};
use crate::tech::capabilities::{Capabilities, ItemStack};
use crate::worldgen::generator::TerrainGenerator;

/// Le coin de la zone de travail, en l'air.
const AT: IVec3 = IVec3::new(4, 140, 4);

struct Rig {
    s: ChunkStreamer,
    items: ItemRegistry,
}

impl Rig {
    fn new() -> Self {
        let config = StreamingConfig {
            view_radius: 1,
            ..StreamingConfig::default()
        };
        let mut s = ChunkStreamer::new(TerrainGenerator::new(7), config);
        pump_until_idle(&mut s, Vec3::new(5.0, 140.0, 5.0));
        let items = ItemRegistry::builtin(s.world().registry()).unwrap();
        Self { s, items }
    }

    fn id(&self, key: &str) -> BlockId {
        self.s.world().registry().id(key).expect(key)
    }

    fn key(&self, block: BlockId) -> String {
        self.s.world().registry().def(block).key.clone()
    }

    fn put(&mut self, at: IVec3, block: BlockId) {
        assert!(self.s.set_block(AT + at, block));
    }

    fn capture(&self, a: IVec3, b: IVec3) -> Result<Captured, CaptureError> {
        Template::capture(&self.s, &self.items, AT + a, AT + b)
    }
}

#[test]
fn only_what_can_be_paid_for_is_copied_and_never_a_content() {
    let mut rig = Rig::new();
    let (stone, chest) = (rig.id("core:stone"), rig.id("core:chest"));
    let (water, wheat) = (rig.id("core:water"), rig.id("core:wheat_3"));
    let lamp_on = rig.id("core:power_lamp_on");
    rig.put(IVec3::ZERO, stone);
    rig.put(IVec3::X, chest);
    let mut full = Inventory::new(1);
    full.slots[0] = Some(ItemStack {
        item: "core:stone".into(),
        count: 64,
        damage: 0,
    });
    rig.s.set_block_entity(
        AT + IVec3::X,
        Some(BlockEntity {
            caps: Some(Box::new(Capabilities {
                inventory: Some(full),
                ..Capabilities::default()
            })),
            ..BlockEntity::default()
        }),
    );
    rig.put(IVec3::new(2, 0, 0), lamp_on);
    rig.put(IVec3::new(0, 0, 1), water);
    rig.put(IVec3::new(1, 0, 1), wheat);

    let copy = rig.capture(IVec3::ZERO, IVec3::new(2, 0, 1)).unwrap();
    assert_eq!(copy.template.extent(), IVec3::new(3, 1, 2));
    assert_eq!(copy.template.filled(), 4);
    assert_eq!(copy.skipped.values().sum::<u32>(), 1, "{:?}", copy.skipped);
    let registry = rig.s.world().registry().clone();
    let plan = copy.template.plan(&registry, 0);
    let keys: Vec<String> = plan.iter().map(|p| rig.key(p.block)).collect();
    // Le blé mûr repart de sa graine.
    assert_eq!(
        keys,
        [
            "core:stone",
            "core:chest",
            "core:power_lamp",
            "core:wheat_0"
        ]
    );
    assert!(
        plan.iter().all(|p| p.data.is_empty()),
        "ni contenu ni état de coffre"
    );
    let seed = seed_of(&registry, &rig.items, rig.id("core:wheat_0")).unwrap();
    assert_eq!(rig.items.get(seed).plants.as_deref(), Some("core:wheat_0"));
    assert!(plan.iter().all(|p| {
        rig.items.of_block(p.block).is_some() || seed_of(&registry, &rig.items, p.block).is_some()
    }));
}

#[test]
fn a_turned_copy_turns_its_places_and_its_blocks() {
    let mut rig = Rig::new();
    let registry = rig.s.world().registry().clone();
    let base = rig.id("core:pump");
    // Une pompe qui regarde au nord, à l'est d'une pierre.
    let north = registry.variant(base, &[0]);
    rig.put(IVec3::ZERO, rig.id("core:stone"));
    rig.put(IVec3::new(2, 0, 0), north);
    let copy = rig.capture(IVec3::ZERO, IVec3::new(2, 0, 0)).unwrap();

    let turned = copy.template.plan(&registry, 1);
    assert_eq!(copy.template.turned_extent(1), IVec3::new(1, 1, 3));
    assert_eq!(turned.len(), 2);
    assert_eq!(turned[0].at, IVec3::ZERO);
    assert_eq!(turned[1].at, IVec3::new(0, 0, 2));
    // Le nord devient l'est.
    assert_eq!(turned[1].block, registry.variant(base, &[1]));
    // Quatre quarts de tour ne changent rien.
    assert_eq!(
        copy.template.plan(&registry, 4),
        copy.template.plan(&registry, 0)
    );
}

#[test]
fn a_door_is_one_block_to_pay_and_is_copied_closed() {
    let mut rig = Rig::new();
    let registry = rig.s.world().registry().clone();
    let parts =
        crate::blocks::door::placement(&registry, rig.id("core:wooden_door"), AT, Vec3::NEG_Z)
            .unwrap();
    let stone = rig.id("core:stone");
    rig.put(IVec3::NEG_Y, stone);
    assert!(rig.s.place_pair(parts));
    assert!(rig.s.toggle_door(AT));
    assert_ne!(rig.s.world().block(AT), parts[0].1, "la porte est ouverte");

    let copy = rig.capture(IVec3::ZERO, IVec3::Y).unwrap();
    let plan = copy.template.plan(&registry, 0);
    assert_eq!(plan.len(), 1, "{plan:?}");
    assert_eq!(plan[0].block, parts[0].1);
    assert_eq!(plan[0].pair, Some((IVec3::Y, parts[1].1)));
    assert_eq!((copy.template.filled(), copy.template.pieces()), (2, 1));
    // La moitié seule n'est pas copiée.
    assert_eq!(
        rig.capture(IVec3::ZERO, IVec3::ZERO),
        Err(CaptureError::Empty)
    );
}

#[test]
fn a_piston_keeps_its_facing_through_a_turn() {
    let mut rig = Rig::new();
    let registry = rig.s.world().registry().clone();
    let piston = rig.id("core:piston");
    rig.put(IVec3::ZERO, piston);
    let state = crate::tech::circuits::placement_state("core:piston", Vec3::X).unwrap();
    rig.s.set_block_entity(AT, Some(state.clone()));
    let copy = rig.capture(IVec3::ZERO, IVec3::ZERO).unwrap();
    assert_eq!(copy.template.plan(&registry, 0)[0].data, state.data);
    let south = crate::tech::circuits::placement_state("core:piston", Vec3::Z).unwrap();
    assert_eq!(copy.template.plan(&registry, 1)[0].data, south.data);
}

#[test]
fn a_box_too_wide_is_refused() {
    let rig = Rig::new();
    assert_eq!(
        rig.capture(IVec3::ZERO, IVec3::new(TEMPLATE_SIDE, 0, 0)),
        Err(CaptureError::TooLarge)
    );
}

#[test]
fn a_faster_shaft_builds_sooner() {
    assert_eq!(build_delay(64.0), 1);
    assert_eq!(build_delay(-16.0), 4);
    assert_eq!(build_delay(0.5), SLOWEST);
}
