//! Le script du mod Mécanique, écrit **uniquement avec l'API publique** (`mod_sdk`).
//!
//! La rotation elle-même n'a pas de script : chaque pièce décrit ses liaisons dans
//! `blocks.ron` (`kinetic:`), et le moteur calcule les vitesses. Le script ne s'occupe que de
//! ce qui est particulier :
//!
//! - **la manivelle** est une source : un clic droit la fait tourner quelques secondes ;
//! - **la roue à aubes** est une source qui tourne tant que de l'eau touche ses aubes ;
//! - **la machine à piston** tourne sans script (`core:boiler`) ; la clé l'inverse ou la couche ;
//! - **l'embrayage** et **l'inverseur de marche** changent de bloc quand un circuit les alimente ;
//! - **la clé à molette** oriente les pièces et change le sens d'une roue à aubes.
//!
//! - **la foreuse**, **la scie à arbres**, **la faucheuse** et **la main mécanique** agissent
//!   devant elles quand un arbre les entraîne (`work.rs`). La main pose ce qu'on lui confie.
//!
//! - **le régulateur d'allure** et **le programmateur de rotation** se règlent dans leur menu
//!   (`control.rs`).
//! - **le bras articulé** porte des objets entre les blocs que la clé lui désigne (`arm.rs`).
//!
//! La presse n'a pas de script non plus : c'est une machine à données (`core:processor`).

mod arm;
mod control;
mod work;

use std::collections::HashMap;

use mod_sdk::{
    Block, DIRECTIONS, Event, EventKind, Face, Item, MachineCall, Mod, Pos, Sides, ui::UiEvent,
};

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
const PEG: &str = "mecanique:peg";
const TURN_SOUND: &str = "core:place_metal";
/// Les valeurs de l'état `axis`, dans l'ordre où la clé les parcourt.
const AXES: [&str; 3] = ["y", "x", "z"];

#[derive(Default)]
struct Mecanique {
    crank: Block,
    wheel: Block,
    /// La machine à piston, que le script ne fait qu'orienter.
    engine: Block,
    clutch: Block,
    clutch_off: Block,
    reverser: Block,
    reverser_on: Block,
    /// La courroie à plat, montante puis descendante : l'ordre où la clé les parcourt.
    belts: [Block; 3],
    /// Les machines qui agissent sur le monde, et le travail en cours de chacune.
    actors: [(Block, work::Kind); 4],
    work: HashMap<Pos, work::Work>,
    /// Les pièces que la clé couche sur un autre axe.
    axial: Vec<Block>,
    water: Block,
    wrench: Option<Item>,
    /// Le vérin, sa rallonge et sa tête : le jeu les anime, la clé les oriente.
    piston: Block,
    piston_arm: [Block; 2],
    /// Le pivot, la charnière et la charnière ouverte.
    bearing: Block,
    hinges: [Block; 2],
    windmill: Block,
    peg: Option<Item>,
    /// Le premier coin choisi avec une cheville, en attendant le second.
    corner: Option<Pos>,
    /// Le régulateur d'allure et les programmateurs de rotation.
    controls: control::Controls,
    /// Les bras articulés.
    arms: arm::Arms,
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
    fn actor(&self, block: Block) -> Option<work::Kind> {
        self.actors
            .iter()
            .find(|&&(b, _)| b == block && b != Block::default())
            .map(|&(_, kind)| kind)
    }

    /// Un clic avec une cheville : le premier choisit un coin, le second cheville la boîte.
    fn pin(&mut self, pos: Pos) {
        match self.corner.take() {
            None => {
                self.corner = Some(pos);
                mod_sdk::say("Premier coin choisi : visez le coin opposé.");
            }
            Some(first) if first == pos => mod_sdk::say("Choix annulé."),
            Some(first) => {
                if mod_sdk::peg_blocks(first, pos) {
                    mod_sdk::play_sound(pos, TURN_SOUND);
                } else {
                    mod_sdk::say("Les deux coins sont trop éloignés.");
                }
            }
        }
    }

    /// Un clic sur la main mécanique : l'objet tenu y entre, un exemplaire à la fois ; à main
    /// vide, on reprend ce qu'elle tient. Un outil ou un seau passe en entier, avec son usure ou
    /// son contenu.
    fn handle(&self, pos: Pos) -> bool {
        let carried = mod_sdk::slot(pos, 0);
        let Some(held) = mod_sdk::held_item() else {
            return carried.is_some() && mod_sdk::exchange_held(pos, 0);
        };
        let whole =
            |item: &str| mod_sdk::item_durability(item) > 0 || mod_sdk::item_max_stack(item) <= 1;
        if whole(&held) {
            return mod_sdk::exchange_held(pos, 0);
        }
        // Un objet empilé ne remplace pas un outil sans le rendre.
        if carried.as_ref().is_some_and(|(item, _)| whole(item)) {
            return false;
        }
        let count = match carried {
            None => 0,
            Some((item, count)) if item == held && count < mod_sdk::item_max_stack(&held) => count,
            Some(_) => return false,
        };
        mod_sdk::set_slot(pos, 0, Some((&held, count + 1)));
        mod_sdk::consume_held(1);
        true
    }

    /// Un coup d'une machine qui agit sur le monde, puis l'attente du suivant.
    fn act(&mut self, pos: Pos, kind: work::Kind) {
        let speed = mod_sdk::kinetic_speed(pos).abs();
        if speed > 0.0 {
            let step = work::front(&state_value(mod_sdk::get_block(pos), "north"));
            work::run(kind, pos, step, speed, self.work.entry(pos).or_default());
        } else {
            self.work.remove(&pos);
        }
        mod_sdk::schedule_tick(pos, work::PERIOD);
    }

    fn setup(&mut self, pos: Pos, block: Block) {
        if let Some(kind) = self.actor(block) {
            if kind == work::Kind::Hand {
                mod_sdk::add_inventory(pos, 1, Sides::ALL);
            }
            mod_sdk::schedule_tick(pos, work::PERIOD);
        } else if block == self.crank {
            // Une source : elle n'impose sa vitesse que pendant son tour.
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, CRANK_CAPACITY, 0.0);
        } else if block == self.wheel {
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, WHEEL_CAPACITY, 0.0);
            self.run_wheel(pos);
            mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
        } else if self.controls.is_programmer(block) {
            self.controls.wake(pos);
        } else if block == self.arms.block {
            mod_sdk::schedule_tick(pos, arm::IDLE);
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
        // Un bras en cours de réglage prend les coups de clé pour lui.
        if self.arms.wrench(pos) {
            mod_sdk::play_sound(pos, TURN_SOUND);
            return true;
        }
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
        } else if let Some(kind) = self.actor(base) {
            // Remplacer la main ferait tomber ce qu'elle tient.
            if kind == work::Kind::Hand && mod_sdk::slot(pos, 0).is_some() {
                mod_sdk::say("Reprends d'abord ce que tient la main.");
                return true;
            }
            // La machine regarde vers la face visée, ou à l'opposé si elle y regarde déjà.
            // La scie et la faucheuse restent à plat : sur le dessus, un quart de tour.
            let facing = state_value(current, "north");
            let flat = matches!(kind, work::Kind::Saw | work::Kind::Harvester);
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
        } else if base == self.bearing || self.hinges.contains(&base) {
            // Pivot et charnière : le même bloc, réglé autrement.
            let (next, text) = if base == self.bearing {
                (
                    self.hinges[0],
                    "Charnière : un quart de tour, et retour en sens inverse.",
                )
            } else {
                (self.bearing, "Pivot : il tourne tant que son arbre tourne.")
            };
            let facing = state_value(current, "north");
            let Some(next) = variant(next, "facing", &facing, "north") else {
                return false;
            };
            mod_sdk::set_block(pos, next);
            mod_sdk::say(text);
        } else if base == self.controls.regulator || self.controls.is_programmer(base) {
            let facing = state_value(current, "north");
            let wanted = facing_of(face);
            let next = if facing == wanted {
                opposite(wanted)
            } else {
                wanted
            };
            if base == self.controls.regulator {
                let speed = control::Controls::target(pos);
                let Some(next) = variant(base, "facing", next, "north") else {
                    return false;
                };
                mod_sdk::set_block(pos, next);
                control::Controls::set_target(pos, speed);
            } else if !self.controls.turn_programmer(pos, next) {
                mod_sdk::say("Le programme tourne : attends qu'il finisse.");
                return true;
            }
        } else if base == self.windmill {
            // Le sens des ailes : pris en compte au prochain quart de tour.
            set_reversed(pos, !reversed(pos));
            mod_sdk::say("Le moulin tourne dans l'autre sens.");
        } else if base == self.piston {
            // Le bras sorti resterait en plan.
            let facing = state_value(current, "north");
            let ahead = mod_sdk::block_base(mod_sdk::get_block(pos.offset(work::front(&facing))));
            if self.piston_arm.contains(&ahead) {
                mod_sdk::say("Rentre d'abord le vérin.");
                return true;
            }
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
        } else if (base == self.wheel || base == self.engine)
            && state_value(current, "y") == axis_of(face)
        {
            // Sur un bout de son arbre : la source change de sens.
            set_reversed(pos, !reversed(pos));
            if base == self.wheel {
                self.run_wheel(pos);
            }
        } else if base == self.wheel || base == self.engine || self.axial.contains(&base) {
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
            let source = base == self.wheel || base == self.engine;
            let backwards = source && reversed(pos);
            mod_sdk::set_block(pos, next);
            if base == self.wheel {
                self.setup(pos, base);
                set_reversed(pos, backwards);
                self.run_wheel(pos);
            } else if source {
                // La machine à piston est celle du jeu : elle ne relit que son sens.
                set_reversed(pos, backwards);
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
        self.engine = block("mecanique:steam_engine");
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
        self.actors = [
            (block("mecanique:drill"), work::Kind::Drill),
            (block("mecanique:tree_saw"), work::Kind::Saw),
            (block("mecanique:harvester"), work::Kind::Harvester),
            (block("mecanique:hand"), work::Kind::Hand),
        ];
        self.water = block("core:water");
        self.wrench = mod_sdk::item_id(WRENCH);
        self.piston = block("mecanique:piston");
        self.piston_arm = [
            block("mecanique:piston_rod"),
            block("mecanique:piston_head"),
        ];
        self.axial.push(self.piston_arm[0]);
        self.bearing = block("mecanique:bearing");
        self.hinges = ["hinge", "hinge_open"].map(|k| block(&format!("mecanique:{k}")));
        self.windmill = block("mecanique:windmill");
        self.peg = mod_sdk::item_id(PEG);
        self.controls.regulator = block("mecanique:speed_controller");
        self.controls.programmers = ["programmer", "programmer_forward", "programmer_backward"]
            .map(|k| block(&format!("mecanique:{k}")));
        self.arms.block = block("mecanique:arm");
        mod_sdk::subscribe(EventKind::ItemUsed);
    }

    fn event(&mut self, event: Event) {
        // La clé sur une pièce sans comportement (un arbre, une roue dentée) : le clic arrive
        // ici, et le jeu dit quel bloc et quelle face le joueur vise.
        if let Event::ItemUsed { item } = event
            && let Some((pos, face)) = mod_sdk::player_target_block(REACH)
        {
            if Some(item) == self.wrench {
                self.turn(pos, face);
            } else if Some(item) == self.peg {
                self.pin(pos);
            }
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
                    } else if self.actor(block).is_some() {
                        mod_sdk::schedule_tick(pos, work::PERIOD);
                    } else if self.controls.is_programmer(block) {
                        self.controls.wake(pos);
                    } else if block == self.arms.block {
                        mod_sdk::schedule_tick(pos, arm::IDLE);
                    } else {
                        self.switch(pos, block);
                    }
                }
                MachineCall::NeighborChanged => {
                    if block == self.wheel {
                        self.run_wheel(pos);
                    } else if self.actor(block).is_some() {
                        mod_sdk::schedule_tick(pos, work::PERIOD);
                    } else if self.controls.is_programmer(block) {
                        self.controls.signal(pos);
                    } else if block != self.arms.block {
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
                    } else if let Some(kind) = self.actor(block) {
                        self.act(pos, kind);
                    } else if self.controls.is_programmer(block) {
                        self.controls.tick(pos);
                    } else if block == self.arms.block {
                        self.arms.run(pos);
                    }
                }
            }
        }
    }

    fn used(&mut self, pos: Pos) -> bool {
        if mod_sdk::held_item().as_deref() == Some(PEG) {
            self.pin(pos);
            return true;
        }
        if mod_sdk::held_item().as_deref() == Some(WRENCH)
            && let Some((target, face)) = mod_sdk::player_target_block(REACH)
            && target == pos
            && self.turn(pos, face)
        {
            return true;
        }
        let block = mod_sdk::block_base(mod_sdk::get_block(pos));
        if self.actor(block) == Some(work::Kind::Hand) {
            self.handle(pos)
        } else if block == self.crank {
            drive(pos, CRANK_SPEED, CRANK_CAPACITY);
            mod_sdk::schedule_tick(pos, CRANK_TICKS);
            true
        } else if let Some(menu) = self.controls.menu(pos) {
            mod_sdk::show_menu(pos, &menu);
            true
        } else {
            false
        }
    }

    fn ui(&mut self, pos: Pos, event: UiEvent) {
        if event == UiEvent::Closed {
            return;
        }
        self.controls.ui(pos, event);
        // Le menu montre l'état à jour.
        if let Some(menu) = self.controls.menu(pos) {
            mod_sdk::show_menu(pos, &menu);
        }
    }
}

mod_sdk::export_mod!(Mecanique);
