//! Le script du mod Mécanique, écrit **uniquement avec l'API publique** (`mod_sdk`).
//!
//! La rotation elle-même n'a pas de script : chaque pièce décrit ses liaisons dans
//! `blocks.ron` (`kinetic:`), et le moteur calcule les vitesses. Le script ne s'occupe que de
//! ce qui est particulier :
//!
//! - **la manivelle** est une source : un clic droit la fait tourner quelques secondes ;
//! - **la roue à aubes** est une source qui tourne tant que de l'eau touche ses aubes ;
//! - **l'embrayage** et **l'inverseur de marche** changent de bloc quand un circuit les alimente ;
//! - **la clé à molette** oriente les pièces et change le sens d'une roue à aubes ;
//! - **la presse** consomme de la rotation : elle transforme l'objet de sa case d'entrée selon
//!   les recettes `mecanique:press` de `machine_recipes.ron`, d'autant plus vite qu'elle tourne
//!   vite. Son menu (clic droit) montre les deux cases, la progression et la vitesse.

use mod_sdk::ui::{Menu, UiEvent};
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
/// Ce que la presse demande au réseau : exactement ce que fournit une manivelle.
const PRESS_IMPACT: f32 = CRANK_SPEED * CRANK_CAPACITY;
/// À cette vitesse (tr/min) la presse avance d'un tick de recette par tick de jeu.
const REFERENCE_SPEED: f32 = 16.0;
const INPUT: usize = 0;
const OUTPUT: usize = 1;
const STACK: u32 = 64;
const PRESS_RECIPES: &str = "mecanique:press";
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
    press: Block,
    clutch: Block,
    clutch_off: Block,
    reverser: Block,
    reverser_on: Block,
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

/// Fixe la vitesse d'une source, seulement si elle change (écrire un état fait sauvegarder
/// le chunk).
fn drive(pos: Pos, speed: f32, capacity: f32) {
    if mod_sdk::kinetic_speed(pos) != speed {
        mod_sdk::set_kinetic(pos, speed, capacity, 0.0);
    }
}

/// La progression de la presse (en ticks de recette), rangée dans les données du bloc.
fn progress(pos: Pos) -> f32 {
    match mod_sdk::data(pos).as_deref() {
        Some(&[a, b, c, d, ..]) => f32::from_le_bytes([a, b, c, d]),
        _ => 0.0,
    }
}

fn set_progress(pos: Pos, value: f32) {
    mod_sdk::set_data(pos, &value.to_le_bytes());
}

/// La recette que la presse peut faire avec le contenu de sa case d'entrée.
fn current_recipe(pos: Pos) -> Option<mod_sdk::Recipe> {
    let (item, count) = mod_sdk::slot(pos, INPUT)?;
    mod_sdk::find_recipe(PRESS_RECIPES, &[(&item, count)])
}

/// La case de sortie peut-elle recevoir ces objets ?
fn output_has_room(pos: Pos, outputs: &[(String, u32)]) -> bool {
    let Some((item, count)) = outputs.first() else {
        return false;
    };
    match mod_sdk::slot(pos, OUTPUT) {
        None => *count <= STACK,
        Some((have, n)) => have == *item && n + count <= STACK,
    }
}

/// Un tick de presse : avance la recette si elle tourne, la termine si c'est le moment.
/// Renvoie vrai si la presse doit se réveiller au tick suivant.
fn run_press(pos: Pos) -> bool {
    let speed = mod_sdk::kinetic_speed(pos).abs();
    let recipe = current_recipe(pos);
    let Some(recipe) = recipe.filter(|r| output_has_room(pos, &r.outputs)) else {
        // Rien à faire : la presse dort (une case modifiée ou la rotation la réveillera).
        set_progress(pos, 0.0);
        return false;
    };
    if speed == 0.0 {
        return false;
    }
    let done = progress(pos) + speed / REFERENCE_SPEED;
    if done < recipe.ticks as f32 {
        set_progress(pos, done);
        return true;
    }
    // Terminé : on consomme l'entrée et on range la sortie.
    set_progress(pos, 0.0);
    if let Some((item, count)) = mod_sdk::slot(pos, INPUT) {
        let need = recipe.inputs.first().map_or(1, |(_, n)| *n);
        let left = count.saturating_sub(need);
        mod_sdk::set_slot(pos, INPUT, (left > 0).then_some((item.as_str(), left)));
    }
    if let Some((item, n)) = recipe.outputs.first() {
        let total = mod_sdk::slot(pos, OUTPUT).map_or(0, |(_, have)| have) + n;
        mod_sdk::set_slot(pos, OUTPUT, Some((item.as_str(), total)));
    }
    true
}

fn press_menu(pos: Pos) -> Menu {
    let speed = mod_sdk::kinetic_speed(pos).abs();
    let (label, fraction) = match current_recipe(pos) {
        Some(recipe) if recipe.ticks > 0 => (
            "Pressage".to_string(),
            (progress(pos) / recipe.ticks as f32).clamp(0.0, 1.0),
        ),
        Some(_) => ("Pressage".to_string(), 1.0),
        None => ("Dépose un lingot ou un pavé".to_string(), 0.0),
    };
    let status = if speed > 0.0 {
        format!("Rotation : {speed:.0} tr/min")
    } else {
        "À l'arrêt : amène un arbre qui tourne, avec assez de force".to_string()
    };
    Menu::new("Presse")
        .label(&status)
        .row_begin()
        .slots(INPUT as u16, 1, 1)
        .bar(&label, fraction)
        .slots(OUTPUT as u16, 1, 1)
        .row_end()
}

impl Mecanique {
    fn setup(&self, pos: Pos, block: Block) {
        if block == self.crank {
            // Une source : elle n'impose sa vitesse que pendant son tour.
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, CRANK_CAPACITY, 0.0);
        } else if block == self.wheel {
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, WHEEL_CAPACITY, 0.0);
            self.run_wheel(pos);
            mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
        } else if block == self.press {
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, 0.0, 0.0, PRESS_IMPACT);
            mod_sdk::add_inventory(pos, 2, Sides::ALL);
            mod_sdk::schedule_tick(pos, 1);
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
    fn turn(&self, pos: Pos, face: Face) -> bool {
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
        self.press = block("mecanique:press");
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
                    if block == self.press {
                        mod_sdk::schedule_tick(pos, 1);
                    } else if block == self.crank {
                        // Les ticks programmés ne sont pas sauvegardés : le tour est fini.
                        drive(pos, 0.0, CRANK_CAPACITY);
                    } else if block == self.wheel {
                        mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
                    } else {
                        self.switch(pos, block);
                    }
                }
                MachineCall::NeighborChanged => {
                    if block == self.wheel {
                        self.run_wheel(pos);
                    } else {
                        self.switch(pos, block);
                    }
                }
                MachineCall::ScheduledTick => {
                    if block == self.press {
                        if run_press(pos) {
                            mod_sdk::schedule_tick(pos, 1);
                        }
                    } else if block == self.crank {
                        // Fin du tour : la manivelle s'arrête.
                        drive(pos, 0.0, CRANK_CAPACITY);
                    } else if block == self.wheel {
                        self.run_wheel(pos);
                        mod_sdk::schedule_tick(pos, WHEEL_PERIOD);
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
        } else if block == self.press {
            mod_sdk::show_menu(pos, &press_menu(pos));
            true
        } else {
            false
        }
    }

    fn ui(&mut self, pos: Pos, event: UiEvent) {
        if event == UiEvent::Refresh {
            mod_sdk::show_menu(pos, &press_menu(pos));
        }
    }
}

mod_sdk::export_mod!(Mecanique);
