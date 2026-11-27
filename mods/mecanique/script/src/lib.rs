//! Le script du mod Mécanique, écrit **uniquement avec l'API publique** (`mod_sdk`).
//!
//! La rotation elle-même n'a pas de script : chaque pièce décrit ses liaisons dans
//! `blocks.ron` (`kinetic:`), et le moteur calcule les vitesses. Le script ne s'occupe que de
//! ce qui est particulier :
//!
//! - **la manivelle** est une source : un clic droit la fait tourner quelques secondes ;
//! - **la roue à aubes** est une source qui tourne tant que de l'eau touche ses aubes ;
//! - **l'embrayage** et **l'inverseur de marche** changent de bloc quand un circuit les alimente ;
//! - **la clé à molette** oriente les pièces et change le sens d'une roue à aubes.
//!
//! - **la foreuse**, **la scie à arbres** et **la faucheuse** travaillent devant elles quand un
//!   arbre les entraîne (`gather.rs`).
//!
//! La presse n'a pas de script non plus : c'est une machine à données (`core:processor`).

mod gather;

use std::collections::HashMap;

use mod_sdk::{Block, DIRECTIONS, Event, EventKind, Face, Item, MachineCall, Mod, Pos, Sides};

/// La manivelle : sa vitesse (tr/min), sa durée (ticks) et sa capacité par tr/min, qui doit
/// être celle de `blocks.ron`.
const CRANK_SPEED: f32 = 24.0;
const CRANK_TICKS: u32 = 100;
const CRANK_CAPACITY: f32 = 6.0;
/// La roue à aubes, de même, et le nombre de ticks entre deux regards sur l'eau.
const WHEEL_SPEED: f32 = 12.0;
const WHEEL_CAPACITY: f32 = 24.0;
const WHEEL_PERIOD: u32 = 10;
/// La portée de la clé à molette, en blocs.
const REACH: f32 = 6.0;
const WRENCH: &str = "mecanique:wrench";
const TURN_SOUND: &str = "core:place_metal";
/// Les valeurs de l'état `axis`, dans l'ordre où la clé les parcourt.
const AXES: [&str; 3] = ["y", "x", "z"];

#[derive(Default)]
struct Mecanique {
    crank: Block,
    wheel: Block,
    clutch: Block,
    clutch_off: Block,
    reverser: Block,
    reverser_on: Block,
    /// La courroie à plat, montante puis descendante : l'ordre où la clé les parcourt.
    belts: [Block; 3],
    /// Les machines de récolte, et le travail en cours de chacune.
    gatherers: [(Block, gather::Kind); 3],
    work: HashMap<Pos, gather::Work>,
    /// Les pièces que la clé couche sur un autre axe.
    axial: Vec<Block>,
    water: Block,
    wrench: Option<Item>,
}

fn block(key: &str) -> Block {
    mod_sdk::block_id(key).unwrap_or_default()
}

/// La valeur de l'état d'un bloc : `mecanique:shaft[axis=x]` donne `x`. Le bloc de base, sans
/// crochets, a la valeur `default`.
fn state_value(block: Block, default: &str) -> String {
    mod_sdk::block_key(block)
        .and_then(|key| {
            let (_, state) = key.split_once('[')?;
            let (_, value) = state.trim_end_matches(']').split_once('=')?;
            Some(value.to_string())
        })
        .unwrap_or_else(|| default.to_string())
}

/// La variante de `base` où l'état `state` vaut `value`.
fn variant(base: Block, state: &str, value: &str, default: &str) -> Option<Block> {
    if value == default {
        return Some(base);
    }
    let key = mod_sdk::block_key(base)?;
    mod_sdk::block_id(&format!("{key}[{state}={value}]"))
}

/// L'axe que traverse une face.
fn axis_of(face: Face) -> &'static str {
    match face {
        Face::PosX | Face::NegX => "x",
        Face::PosY | Face::NegY => "y",
        Face::PosZ | Face::NegZ => "z",
    }
}

/// L'orientation dont l'avant regarde vers cette face.
fn facing_of(face: Face) -> &'static str {
    match face {
        Face::PosX => "east",
        Face::NegX => "west",
        Face::PosY => "up",
        Face::NegY => "down",
        Face::PosZ => "south",
        Face::NegZ => "north",
    }
}

fn opposite(facing: &str) -> &'static str {
    match facing {
        "east" => "west",
        "west" => "east",
        "up" => "down",
        "down" => "up",
        "south" => "north",
        _ => "south",
    }
}

/// L'orientation un quart de tour plus loin, vue de dessus.
fn clockwise(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// Fixe la vitesse d'une source, seulement si elle change (écrire un état fait sauvegarder
/// le chunk).
fn drive(pos: Pos, speed: f32, capacity: f32) {
    if mod_sdk::kinetic_speed(pos) != speed {
        mod_sdk::set_kinetic(pos, speed, capacity, 0.0);
    }
}

impl Mecanique {
    fn gatherer(&self, block: Block) -> Option<gather::Kind> {
        self.gatherers
            .iter()
            .find(|&&(b, _)| b == block && b != Block::default())
            .map(|&(_, kind)| kind)
    }

    /// Un coup d'une machine de récolte, puis l'attente du suivant.
    fn gather(&mut self, pos: Pos, kind: gather::Kind) {
        let speed = mod_sdk::kinetic_speed(pos).abs();
        if speed > 0.0 {
            let step = gather::front(&state_value(mod_sdk::get_block(pos), "north"));
            gather::run(kind, pos, step, speed, self.work.entry(pos).or_default());
        } else {
            self.work.remove(&pos);
        }
        mod_sdk::schedule_tick(pos, gather::PERIOD);
    }

    fn setup(&self, pos: Pos, block: Block) {
        if self.gatherer(block).is_some() {
            mod_sdk::schedule_tick(pos, gather::PERIOD);
        } else if block == self.crank {
            // Une source : elle n'impose sa vitesse que pendant son tour.
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, CRANK_CAPACITY, 0.0);
        } else if block == self.wheel {
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, WHEEL_CAPACITY, 0.0);
            self.run_wheel(pos);
            mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
        } else {
            self.switch(pos, block);
        }
    }

    /// De l'eau dans une des quatre cases autour de l'axe de la roue ?
    fn touches_water(&self, pos: Pos) -> bool {
        let axis = state_value(mod_sdk::get_block(pos), "y");
        // `DIRECTIONS` va par paires : ±X, ±Y, ±Z.
        DIRECTIONS
            .iter()
            .enumerate()
            .filter(|(i, _)| ["x", "y", "z"][i / 2] != axis)
            .any(|(_, &side)| mod_sdk::get_block(pos.offset(side)) == self.water)
    }

    fn run_wheel(&self, pos: Pos) {
        let speed = match (self.touches_water(pos), reversed(pos)) {
            (false, _) => 0.0,
            (true, false) => WHEEL_SPEED,
            (true, true) => -WHEEL_SPEED,
        };
        drive(pos, speed, WHEEL_CAPACITY);
    }

    /// L'embrayage et l'inverseur : la variante qui correspond au courant reçu, sur le même axe.
    fn switch(&self, pos: Pos, block: Block) {
        let (off, on) = if block == self.clutch || block == self.clutch_off {
            (self.clutch, self.clutch_off)
        } else if block == self.reverser || block == self.reverser_on {
            (self.reverser, self.reverser_on)
        } else {
            return;
        };
        let wanted = if mod_sdk::received_power(pos) > 0 {
            on
        } else {
            off
        };
        if wanted != block {
            let axis = state_value(mod_sdk::get_block(pos), "y");
            if let Some(next) = variant(wanted, "axis", &axis, "y") {
                mod_sdk::set_block(pos, next);
            }
        }
    }

    /// Un coup de clé sur la face `face` du bloc en `pos`. Faux : ce bloc ne se règle pas.
    ///
    /// Remplacer un bloc efface son état : il est refait ensuite.
    fn turn(&mut self, pos: Pos, face: Face) -> bool {
        let current = mod_sdk::get_block(pos);
        let base = mod_sdk::block_base(current);
        if base == self.crank {
            // La poignée va vers la face visée ; si elle y est déjà, à l'opposé.
            let facing = state_value(current, "north");
            let wanted = facing_of(face);
            let next = if facing == wanted {
                opposite(wanted)
            } else {
                wanted
            };
            let Some(next) = variant(base, "facing", next, "north") else {
                return false;
            };
            mod_sdk::set_block(pos, next);
            self.setup(pos, base);
        } else if let Some(kind) = self.gatherer(base) {
            // La machine regarde vers la face visée, ou à l'opposé si elle y regarde déjà.
            // La scie et la faucheuse restent à plat : sur le dessus, un quart de tour.
            let facing = state_value(current, "north");
            let flat = kind != gather::Kind::Drill;
            let wanted = match face {
                Face::PosY | Face::NegY if flat => clockwise(&facing),
                _ => facing_of(face),
            };
            let next = if facing == wanted {
                opposite(wanted)
            } else {
                wanted
            };
            let Some(next) = variant(base, "facing", next, "north") else {
                return false;
            };
            mod_sdk::set_block(pos, next);
            self.work.remove(&pos);
            self.setup(pos, base);
        } else if let Some(slope) = self.belts.iter().position(|&b| b == base) {
            // Remplacer un segment effacerait la pile qu'il porte.
            if mod_sdk::slot(pos, 0).is_some() {
                mod_sdk::say("Retire d'abord la pile de la courroie.");
                return true;
            }
            let facing = state_value(current, "north");
            let next = self.belts[(slope + 1) % self.belts.len()];
            let Some(next) = variant(next, "facing", &facing, "north") else {
                return false;
            };
            mod_sdk::set_block(pos, next);
        } else if base == self.wheel && state_value(current, "y") == axis_of(face) {
            // Sur un bout de son arbre : la roue change de sens.
            set_reversed(pos, !reversed(pos));
            self.run_wheel(pos);
        } else if base == self.wheel || self.axial.contains(&base) {
            // La pièce se couche sur l'axe visé ; si elle y est déjà, sur le suivant.
            let axis = state_value(current, "y");
            let wanted = axis_of(face);
            let next = if axis == wanted {
                let i = AXES.iter().position(|&a| a == axis).unwrap_or(0);
                AXES[(i + 1) % AXES.len()]
            } else {
                wanted
            };
            let Some(next) = variant(base, "axis", next, "y") else {
                return false;
            };
            let backwards = base == self.wheel && reversed(pos);
            mod_sdk::set_block(pos, next);
            if base == self.wheel {
                self.setup(pos, base);
                set_reversed(pos, backwards);
                self.run_wheel(pos);
            }
        } else {
            return false;
        }
        mod_sdk::play_sound(pos, TURN_SOUND);
        true
    }
}

/// Le sens de la roue à aubes, rangé dans les données du bloc.
fn reversed(pos: Pos) -> bool {
    mod_sdk::data(pos).as_deref() == Some(&[1])
}

fn set_reversed(pos: Pos, reversed: bool) {
    mod_sdk::set_data(pos, &[u8::from(reversed)]);
}

impl Mod for Mecanique {
    fn init(&mut self) {
        self.crank = block("mecanique:crank");
        self.wheel = block("mecanique:water_wheel");
        self.clutch = block("mecanique:clutch");
        self.clutch_off = block("mecanique:clutch_off");
        self.reverser = block("mecanique:reverser");
        self.reverser_on = block("mecanique:reverser_on");
        self.axial = vec![
            block("mecanique:shaft"),
            block("mecanique:gear"),
            block("mecanique:large_gear"),
            block("mecanique:gearbox"),
            self.clutch,
            self.clutch_off,
            self.reverser,
            self.reverser_on,
        ];
        self.belts = ["belt", "belt_up", "belt_down"].map(|k| block(&format!("mecanique:{k}")));
        self.gatherers = [
            (block("mecanique:drill"), gather::Kind::Drill),
            (block("mecanique:tree_saw"), gather::Kind::Saw),
            (block("mecanique:harvester"), gather::Kind::Harvester),
        ];
        self.water = block("core:water");
        self.wrench = mod_sdk::item_id(WRENCH);
        mod_sdk::subscribe(EventKind::ItemUsed);
    }

    fn event(&mut self, event: Event) {
        // La clé sur une pièce sans comportement (un arbre, une roue dentée) : le clic arrive
        // ici, et le jeu dit quel bloc et quelle face le joueur vise.
        if let Event::ItemUsed { item } = event
            && Some(item) == self.wrench
            && let Some((pos, face)) = mod_sdk::player_target_block(REACH)
        {
            self.turn(pos, face);
        }
    }

    fn machines(&mut self, call: MachineCall, positions: &[Pos]) {
        for &pos in positions {
            let block = mod_sdk::block_base(mod_sdk::get_block(pos));
            match call {
                MachineCall::Placed => self.setup(pos, block),
                MachineCall::Loaded => {
                    if block == self.crank {
                        // Les ticks programmés ne sont pas sauvegardés : le tour est fini.
                        drive(pos, 0.0, CRANK_CAPACITY);
                    } else if block == self.wheel {
                        mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
                    } else if self.gatherer(block).is_some() {
                        self.setup(pos, block);
                    } else {
                        self.switch(pos, block);
                    }
                }
                MachineCall::NeighborChanged => {
                    if block == self.wheel {
                        self.run_wheel(pos);
                    } else if self.gatherer(block).is_some() {
                        self.setup(pos, block);
                    } else {
                        self.switch(pos, block);
                    }
                }
                MachineCall::ScheduledTick => {
                    if block == self.crank {
                        // Fin du tour : la manivelle s'arrête.
                        drive(pos, 0.0, CRANK_CAPACITY);
                    } else if block == self.wheel {
                        self.run_wheel(pos);
                        mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
                    } else if let Some(kind) = self.gatherer(block) {
                        self.gather(pos, kind);
                    }
                }
            }
        }
    }

    fn used(&mut self, pos: Pos) -> bool {
        if mod_sdk::held_item().as_deref() == Some(WRENCH)
            && let Some((target, face)) = mod_sdk::player_target_block(REACH)
            && target == pos
            && self.turn(pos, face)
        {
            return true;
        }
        let block = mod_sdk::block_base(mod_sdk::get_block(pos));
        if block == self.crank {
            drive(pos, CRANK_SPEED, CRANK_CAPACITY);
            mod_sdk::schedule_tick(pos, CRANK_TICKS);
            true
        } else {
            false
        }
    }
}

mod_sdk::export_mod!(Mecanique);
