//! Ce que les machines du savoir lisent et écrivent sur un objet (voir
//! `engine_voxel::Scribe`) : désenchanter, appliquer le livre posé dans l'enchanteur mécanique,
//! copier un livre enchanté, un horaire ou un gabarit.
//!
//! # Les prix
//!
//! En quintessence, dix millibuckets valant un point d'expérience. Un enchantement de niveau `n`
//! pèse `2^(n-1)` parts : désenchanter rend 50 mB la part, appliquer en coûte 150 et copier 200.
//! Un trésor se paie le triple, sans rendre davantage. Aucune boucle ne rapporte donc.

use std::sync::Arc;

use engine_voxel::{ItemDef, ItemRegistry, ItemStack, LoreWork, Scribe};

use crate::adventure::data::current;
use crate::enchanting::books::{BOOK, ENCHANTED_BOOK, book_damage};
use crate::enchanting::{self, Enchantment};
use crate::player::item_data::{self, ItemData};

const REFUND: u32 = 50;
const APPLY: u32 = 150;
const COPY: u32 = 200;
const TREASURE: u32 = 3;
/// La copie d'un horaire ou d'un gabarit.
const PAPER: u32 = 500;

fn weight(level: u8) -> u32 {
    if level == 0 {
        0
    } else {
        1 << (u32::from(level) - 1).min(15)
    }
}

fn surcharge(kind: Enchantment) -> u32 {
    if kind.is_treasure() { TREASURE } else { 1 }
}

pub struct Desk {
    items: Arc<ItemRegistry>,
}

/// Un enchantement à poser : sa sorte, le niveau obtenu et le prix.
struct Step {
    kind: Enchantment,
    level: u8,
    price: u32,
}

impl Desk {
    pub fn new(items: Arc<ItemRegistry>) -> Self {
        Self { items }
    }

    fn def(&self, stack: &ItemStack) -> Option<&ItemDef> {
        Some(self.items.get(self.items.id(&stack.item)?))
    }

    /// Les enchantements qu'on peut retirer de cet objet.
    fn removable(&self, target: &ItemStack) -> Option<Vec<(Enchantment, u8)>> {
        let def = self.def(target)?;
        let carries =
            target.item == ENCHANTED_BOOK || def.durability.is_some() || def.armor.is_some();
        let found = carries.then(|| enchanting::enchantments_of(target.damage))?;
        (!found.is_empty()).then_some(found)
    }

    /// Le premier enchantement du livre qui ferait monter l'objet.
    fn step(&self, target: &ItemStack, pattern: &ItemStack) -> Option<Step> {
        if pattern.item != ENCHANTED_BOOK {
            return None;
        }
        let def = self.def(target)?;
        let limit = current().max_enchantments;
        let held = enchanting::enchantments_of(target.damage).len();
        enchanting::enchantments_of(pattern.damage)
            .into_iter()
            .find_map(|(kind, offered)| {
                let existing = enchanting::level_of(target.damage, kind);
                let level = offered.min(kind.hard_max());
                let fits =
                    kind.applies_to(def) && level > existing && (existing > 0 || held < limit);
                fits.then(|| Step {
                    kind,
                    level,
                    price: APPLY * (weight(level) - weight(existing)) * surcharge(kind),
                })
            })
    }

    /// Le prix de la copie de `pattern` sur le vierge `blank`.
    fn copy_price(&self, blank: &ItemStack, pattern: &ItemStack) -> Option<u32> {
        if blank.damage != 0 {
            return None;
        }
        if pattern.item == ENCHANTED_BOOK && blank.item == BOOK {
            let found = enchanting::enchantments_of(pattern.damage);
            let price: u32 = found
                .iter()
                .map(|&(kind, level)| COPY * weight(level) * surcharge(kind))
                .sum();
            return (price > 0).then_some(price);
        }
        if pattern.item != blank.item {
            return None;
        }
        let sheet = item_data::sheet(pattern.damage)?;
        (sheet.route.is_some() || sheet.design.is_some()).then_some(PAPER)
    }

    fn copied(&self, blank: &ItemStack, pattern: &ItemStack) -> Option<ItemStack> {
        if pattern.item == ENCHANTED_BOOK {
            let found = enchanting::enchantments_of(pattern.damage);
            let damage = book_damage(&found);
            // Le magasin plein n'écrit qu'une partie du livre : on ne rend rien.
            if enchanting::enchantments_of(damage).len() != found.len() {
                enchanting::release(damage);
                return None;
            }
            return Some(stack(ENCHANTED_BOOK, damage));
        }
        let sheet = item_data::sheet(pattern.damage)?;
        // La fiche neuve ne reprend que le papier : ni affixes, ni colis.
        let paper = ItemData {
            route: sheet.route,
            design: sheet.design,
            ..ItemData::default()
        };
        let number = item_data::write(|s| s.create(paper))?;
        Some(stack(&blank.item, item_data::EXTENDED | number))
    }
}

fn stack(item: &str, damage: u32) -> ItemStack {
    ItemStack {
        item: item.to_string(),
        count: 1,
        damage,
    }
}

impl Scribe for Desk {
    fn price(
        &self,
        work: LoreWork,
        target: &ItemStack,
        pattern: Option<&ItemStack>,
    ) -> Option<u32> {
        match work {
            LoreWork::Strip => Some(
                self.removable(target)?
                    .iter()
                    .map(|&(_, level)| REFUND * weight(level))
                    .sum(),
            ),
            LoreWork::Inscribe => Some(self.step(target, pattern?)?.price),
            LoreWork::Copy => self.copy_price(target, pattern?),
        }
    }

    fn write(
        &self,
        work: LoreWork,
        target: &ItemStack,
        pattern: Option<&ItemStack>,
    ) -> Option<ItemStack> {
        match work {
            LoreWork::Strip => {
                self.removable(target)?;
                if target.item == ENCHANTED_BOOK {
                    enchanting::release(target.damage);
                    return Some(stack(BOOK, 0));
                }
                let (damage, _) = enchanting::strip_enchantments(target.damage);
                Some(stack(&target.item, damage))
            }
            LoreWork::Inscribe => {
                let step = self.step(target, pattern?)?;
                let damage = enchanting::with_enchantment(target.damage, step.kind, step.level);
                (enchanting::level_of(damage, step.kind) == step.level)
                    .then(|| stack(&target.item, damage))
            }
            LoreWork::Copy => {
                self.copy_price(target, pattern?)?;
                self.copied(target, pattern?)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Desk {
        Desk::new(Arc::new(
            ItemRegistry::builtin(&crate::test_registry()).unwrap(),
        ))
    }

    #[test]
    fn stripping_keeps_the_wear_and_never_pays_back_what_applying_cost() {
        let desk = desk();
        let book = stack(ENCHANTED_BOOK, book_damage(&[(Enchantment::SHARPNESS, 3)]));
        let sword = stack("core:iron_sword", 7);
        assert_eq!(desk.price(LoreWork::Strip, &sword, None), None);
        let cost = desk
            .price(LoreWork::Inscribe, &sword, Some(&book))
            .expect("applicable");
        let sharp = desk
            .write(LoreWork::Inscribe, &sword, Some(&book))
            .expect("écrite");
        assert_eq!(
            enchanting::level_of(sharp.damage, Enchantment::SHARPNESS),
            3
        );
        assert_eq!(enchanting::wear(sharp.damage), 7);
        // Le même livre ne fait pas monter plus haut.
        assert_eq!(desk.price(LoreWork::Inscribe, &sharp, Some(&book)), None);
        let back = desk
            .price(LoreWork::Strip, &sharp, None)
            .expect("à retirer");
        assert!(back < cost);
        let bare = desk.write(LoreWork::Strip, &sharp, None).expect("retiré");
        assert_eq!(bare, sword);
    }

    #[test]
    fn a_copy_costs_more_than_stripping_it_returns_and_leaves_the_model() {
        let desk = desk();
        let model = stack(ENCHANTED_BOOK, book_damage(&[(Enchantment::EFFICIENCY, 2)]));
        let blank = stack(BOOK, 0);
        let cost = desk
            .price(LoreWork::Copy, &blank, Some(&model))
            .expect("copiable");
        let copy = desk
            .write(LoreWork::Copy, &blank, Some(&model))
            .expect("copié");
        assert_eq!(copy.item, ENCHANTED_BOOK);
        assert_eq!(
            enchanting::enchantments_of(copy.damage),
            enchanting::enchantments_of(model.damage)
        );
        assert!(desk.price(LoreWork::Strip, &copy, None).unwrap() < cost);
        assert_eq!(desk.price(LoreWork::Copy, &model, Some(&model)), None);
        let sword = stack("core:iron_sword", 0);
        assert_eq!(desk.price(LoreWork::Copy, &sword, Some(&model)), None);
    }
}

#[cfg(test)]
mod server_tests {
    use super::*;
    use crate::server::VoxelServer;
    use crate::server::boot::tests::headless;
    use engine_voxel::{BlockEntity, lore_account};
    use glam::IVec3;

    const FLUID: &str = "core:quintessence";

    fn run(server: &mut VoxelServer, steps: u32) {
        for _ in 0..steps {
            server.fixed_step(1.0 / 60.0);
        }
    }

    fn edit(server: &mut VoxelServer, pos: IVec3, f: impl FnOnce(&mut BlockEntity)) {
        let mut state = server
            .streamer()
            .block_entity(pos)
            .cloned()
            .expect("un état");
        f(&mut state);
        server.streamer_mut().set_block_entity(pos, Some(state));
        server.mods.machines.wake(engine_voxel::GridPos::world(pos));
    }

    fn put(server: &mut VoxelServer, pos: IVec3, index: usize, stack: ItemStack) {
        edit(server, pos, |e| {
            e.caps_mut().inventory.as_mut().expect("des cases").slots[index] = Some(stack);
        });
    }

    fn slot(server: &VoxelServer, pos: IVec3, index: usize) -> Option<ItemStack> {
        server
            .streamer()
            .block_entity(pos)
            .and_then(|e| e.caps.as_ref()?.inventory.as_ref()?.slots[index].clone())
    }

    fn tank(server: &VoxelServer, pos: IVec3) -> u32 {
        server
            .streamer()
            .block_entity(pos)
            .and_then(|e| Some(e.caps.as_ref()?.tanks.first()?.amount))
            .unwrap_or(0)
    }

    fn fill(server: &mut VoxelServer, pos: IVec3, amount: u32) {
        edit(server, pos, |e| {
            let tank = &mut e.caps_mut().tanks[0];
            tank.fluid = Some(FLUID.to_string());
            tank.amount = amount;
        });
    }

    /// Une machine en `at`, entraînée par une roue à aubes contre sa face est.
    fn driven(server: &mut VoxelServer, at: IVec3, key: &str) {
        let wheel = at + IVec3::X;
        for (pos, key) in [
            (at, key),
            (wheel, "mecanique:water_wheel[axis=x]"),
            (wheel + IVec3::Y, "core:water"),
        ] {
            let block = server.registry.id(key).expect(key);
            assert!(server.edit(pos, block), "{key}");
        }
        run(server, 5);
    }

    fn stage() -> (VoxelServer, IVec3) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let at = feet.floor().as_ivec3() + IVec3::new(3, 8, 0);
        (server, at)
    }

    #[test]
    fn a_grindstone_turns_an_enchanted_sword_into_quintessence() {
        let (mut server, at) = stage();
        driven(&mut server, at, "savoir:grindstone");
        let sharp = enchanting::with_enchantment(7, Enchantment::SHARPNESS, 3);
        put(&mut server, at, 0, stack("core:iron_sword", sharp));
        run(&mut server, 900);
        assert_eq!(slot(&server, at, 0), None);
        assert_eq!(slot(&server, at, 1), Some(stack("core:iron_sword", 7)));
        assert_eq!(tank(&server, at), 200);
    }

    #[test]
    fn the_enchanter_holds_the_tool_on_its_depot_until_it_is_paid_for() {
        let (mut server, depot) = stage();
        let block = server.registry.id("mecanique:depot").expect("l'établi");
        server.edit(depot, block);
        let at = depot + IVec3::Y;
        driven(&mut server, at, "savoir:enchanter");
        let book = book_damage(&[(Enchantment::SHARPNESS, 2)]);
        put(&mut server, at, 0, stack(ENCHANTED_BOOK, book));
        put(&mut server, depot, 0, stack("core:iron_sword", 0));
        fill(&mut server, at, 100);
        run(&mut server, 900);
        // Le prix est de 300 : cent versés au compte, l'épée attend.
        let state = server.streamer().block_entity(at).cloned().expect("état");
        assert_eq!(lore_account(&state), 100);
        assert_eq!(slot(&server, depot, 0).expect("elle attend").damage, 0);
        fill(&mut server, at, 1_000);
        run(&mut server, 900);
        let sword = slot(&server, depot, 0).expect("l'épée");
        assert_eq!(
            enchanting::level_of(sword.damage, Enchantment::SHARPNESS),
            2
        );
        assert_eq!(tank(&server, at), 800, "rien de plus que le prix");
        assert_eq!(slot(&server, at, 0).expect("le modèle").damage, book);
    }

    #[test]
    fn the_press_copies_one_book_of_a_stack_at_a_time() {
        let (mut server, at) = stage();
        driven(&mut server, at, "savoir:copier");
        let model = book_damage(&[(Enchantment::EFFICIENCY, 1)]);
        put(&mut server, at, 0, stack(ENCHANTED_BOOK, model));
        let mut blanks = stack(BOOK, 0);
        blanks.count = 3;
        put(&mut server, at, 1, blanks);
        fill(&mut server, at, 1_000);
        run(&mut server, 1_500);
        assert_eq!(slot(&server, at, 1).expect("il en reste").count, 2);
        let copy = slot(&server, at, 2).expect("la copie");
        assert_eq!(
            enchanting::enchantments_of(copy.damage),
            enchanting::enchantments_of(model)
        );
        // La sortie prise, la suivante part.
        assert_eq!(tank(&server, at), 800);
        edit(&mut server, at, |e| {
            e.caps_mut().inventory.as_mut().expect("des cases").slots[2] = None;
        });
        run(&mut server, 1_500);
        assert_eq!(slot(&server, at, 1).expect("il en reste").count, 1);
        assert_eq!(tank(&server, at), 600);
    }
}
