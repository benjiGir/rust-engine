//! Les deux commandes de la rotation, réglées dans leur menu :
//!
//! - **le régulateur d'allure** : le jeu entraîne sa sortie à la vitesse choisie (`regulator:`
//!   dans `blocks.ron`) ; la vitesse est rangée dans sa capacité de rotation ;
//! - **le programmateur de rotation** : un signal lance ses étapes. Pour chacune, il se remplace
//!   par la variante arrêtée, en marche avant ou en marche arrière.

use std::collections::HashMap;

use mod_sdk::{
    Block, Pos, Sides,
    ui::{Menu, UiEvent},
};

/// Les étapes d'un programme.
const STEPS: usize = 5;
/// Les ticks d'une seconde.
const SECOND: f32 = 20.0;
/// Les degrés d'arbre qui font un quart de tour à un pivot, et une case à un vérin.
const QUARTER: f32 = 90.0;
const CELL: f32 = 192.0;
/// Le temps laissé à une structure pour finir son dernier pas, en ticks.
const SETTLE: f32 = 24.0;
/// Les ticks entre deux écritures de l'avancement.
const SAVE_EVERY: u32 = 10;
/// La vitesse la plus haute d'un régulateur, celle des réseaux.
const MAX_SPEED: f32 = 192.0;
const PRESETS: [u32; 5] = [8, 16, 32, 64, 128];
/// Aucune étape en cours.
const IDLE: u8 = 255;

/// Les identifiants des éléments du menu.
const BUTTON_RUN: u32 = 1;
const TOGGLE_REPEAT: u32 = 2;
const SLIDER_SPEED: u32 = 3;
const BUTTON_ACTION: u32 = 10;
const BUTTON_UNIT: u32 = 20;
const SLIDER_AMOUNT: u32 = 30;
const BUTTON_PRESET: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    End,
    Forward,
    Backward,
    Pause,
}

impl Action {
    const ALL: [Action; 4] = [Self::End, Self::Forward, Self::Backward, Self::Pause];

    fn name(self) -> &'static str {
        match self {
            Self::End => "Fin",
            Self::Forward => "Avant",
            Self::Backward => "Arrière",
            Self::Pause => "Pause",
        }
    }

    fn moves(self) -> bool {
        matches!(self, Self::Forward | Self::Backward)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Seconds,
    Quarters,
    Cells,
}

impl Unit {
    const ALL: [Unit; 3] = [Self::Seconds, Self::Quarters, Self::Cells];

    fn name(self) -> &'static str {
        match self {
            Self::Seconds => "secondes",
            Self::Quarters => "quarts de tour",
            Self::Cells => "cases",
        }
    }

    fn most(self) -> u8 {
        match self {
            Self::Seconds => 60,
            Self::Quarters => 16,
            Self::Cells => 32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Step {
    action: Action,
    unit: Unit,
    amount: u8,
}

impl Step {
    fn new(action: Action, unit: Unit, amount: u8) -> Self {
        Self {
            action,
            unit,
            amount,
        }
    }

    /// L'unité qui compte : une pause ne se mesure qu'en secondes.
    fn measure(self) -> Unit {
        if self.action.moves() {
            self.unit
        } else {
            Unit::Seconds
        }
    }
}

/// Le programme d'un programmateur et son avancement, rangés dans les données du bloc.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    steps: [Step; STEPS],
    /// Recommencer tant que le signal dure.
    repeat: bool,
    /// L'étape en cours, ou [`IDLE`].
    current: u8,
    /// La sortie est coupée, le temps que la structure finisse son pas.
    settling: bool,
    /// Les degrés d'arbre parcourus, ou les ticks écoulés.
    done: f32,
    powered: bool,
}

impl Default for Program {
    /// Un aller et retour de quatre cases.
    fn default() -> Self {
        let end = Step::new(Action::End, Unit::Seconds, 1);
        Self {
            steps: [
                Step::new(Action::Forward, Unit::Cells, 4),
                Step::new(Action::Pause, Unit::Seconds, 1),
                Step::new(Action::Backward, Unit::Cells, 4),
                end,
                end,
            ],
            repeat: false,
            current: IDLE,
            settling: false,
            done: 0.0,
            powered: false,
        }
    }
}

/// Ce que la sortie doit faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Stopped,
    Forward,
    Backward,
}

impl Program {
    const BYTES: usize = 3 * STEPS + 8;

    fn encode(&self) -> [u8; Self::BYTES] {
        let mut bytes = [0; Self::BYTES];
        for (i, step) in self.steps.iter().enumerate() {
            bytes[3 * i] = step.action as u8;
            bytes[3 * i + 1] = step.unit as u8;
            bytes[3 * i + 2] = step.amount;
        }
        let tail = &mut bytes[3 * STEPS..];
        tail[0] =
            u8::from(self.repeat) | u8::from(self.settling) << 1 | u8::from(self.powered) << 2;
        tail[1] = self.current;
        tail[2..6].copy_from_slice(&self.done.to_le_bytes());
        bytes
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::BYTES {
            return None;
        }
        let steps = std::array::from_fn(|i| {
            let action = Action::ALL[usize::from(bytes[3 * i]) % Action::ALL.len()];
            let unit = Unit::ALL[usize::from(bytes[3 * i + 1]) % Unit::ALL.len()];
            Step::new(action, unit, bytes[3 * i + 2].max(1))
        });
        let tail = &bytes[3 * STEPS..];
        let done = f32::from_le_bytes(tail[2..6].try_into().ok()?);
        Some(Self {
            steps,
            repeat: tail[0] & 1 != 0,
            settling: tail[0] & 2 != 0,
            powered: tail[0] & 4 != 0,
            current: tail[1],
            done: if done.is_finite() { done } else { 0.0 },
        })
    }

    fn step(&self) -> Option<Step> {
        self.steps.get(usize::from(self.current)).copied()
    }

    pub fn running(&self) -> bool {
        self.step().is_some()
    }

    /// Va à l'étape `index`, ou au repos quand le programme est fini.
    fn enter(&mut self, index: usize) {
        let runs = self
            .steps
            .get(index)
            .is_some_and(|s| s.action != Action::End);
        self.current = if runs { index as u8 } else { IDLE };
        self.settling = false;
        self.done = 0.0;
    }

    fn start(&mut self) {
        self.enter(0);
    }

    /// Un tick avec un arbre qui tourne à `speed` tr/min.
    fn advance(&mut self, speed: f32) {
        let Some(step) = self.step() else {
            return;
        };
        let finished = if self.settling {
            self.done += 1.0;
            self.done >= SETTLE
        } else {
            match step.measure() {
                Unit::Seconds => {
                    self.done += 1.0;
                    self.done >= f32::from(step.amount) * SECOND
                }
                unit => {
                    let size = if unit == Unit::Cells { CELL } else { QUARTER };
                    // Une structure finit toujours le pas commencé : la sortie se coupe au
                    // milieu du dernier.
                    self.done += speed.abs() * 360.0 / 60.0 / SECOND;
                    if self.done >= (f32::from(step.amount) - 0.5) * size - 0.01 {
                        self.settling = true;
                        self.done = 0.0;
                    }
                    false
                }
            }
        };
        if finished {
            let next = usize::from(self.current) + 1;
            self.enter(next);
            if !self.running() && self.repeat && self.powered {
                self.start();
            }
        }
    }

    pub fn output(&self) -> Output {
        match self.step() {
            Some(step) if !self.settling => match step.action {
                Action::Forward => Output::Forward,
                Action::Backward => Output::Backward,
                Action::End | Action::Pause => Output::Stopped,
            },
            _ => Output::Stopped,
        }
    }
}

#[derive(Default)]
pub struct Controls {
    /// Le programmateur arrêté, en marche avant, en marche arrière.
    pub programmers: [Block; 3],
    pub regulator: Block,
    /// Les programmes en cours : leur avancement n'est écrit que de temps en temps.
    running: HashMap<Pos, (Program, u32)>,
}

impl Controls {
    pub fn is_programmer(&self, base: Block) -> bool {
        base != Block::default() && self.programmers.contains(&base)
    }

    fn program(&self, pos: Pos) -> Program {
        let Some(saved) = mod_sdk::data(pos).filter(|d| !d.is_empty()) else {
            // Un bloc neuf : rien ne reste de celui qui était là.
            return Program::default();
        };
        match self.running.get(&pos) {
            Some((program, _)) => program.clone(),
            None => Program::decode(&saved).unwrap_or_default(),
        }
    }

    /// Garde le programme et met le bloc dans la variante que sa sortie demande.
    fn keep(&mut self, pos: Pos, program: Program, write: bool) {
        let wanted = self.programmers[program.output() as usize];
        let current = mod_sdk::get_block(pos);
        let swap = mod_sdk::block_base(current) != wanted;
        if swap {
            let facing = super::state_value(current, "north");
            if let Some(next) = super::variant(wanted, "facing", &facing, "north") {
                mod_sdk::set_block(pos, next);
            }
        }
        // Remplacer le bloc efface ses données.
        if swap || write {
            mod_sdk::set_data(pos, &program.encode());
        }
        if program.running() {
            let age = self.running.get(&pos).map_or(0, |r| r.1);
            self.running.insert(pos, (program, age));
            mod_sdk::schedule_tick(pos, 1);
        } else {
            self.running.remove(&pos);
        }
    }

    /// Un programmateur posé ou relu reprend où il en était.
    pub fn wake(&mut self, pos: Pos) {
        let program = self.program(pos);
        let write = mod_sdk::data(pos).is_none_or(|d| d.is_empty());
        self.keep(pos, program, write);
    }

    pub fn tick(&mut self, pos: Pos) {
        let mut program = self.program(pos);
        if !program.running() {
            return;
        }
        let before = (program.current, program.settling);
        program.advance(mod_sdk::kinetic_speed(pos));
        let age = self.running.get(&pos).map_or(0, |r| r.1) + 1;
        let write = before != (program.current, program.settling) || age >= SAVE_EVERY;
        if let Some(run) = self.running.get_mut(&pos) {
            run.1 = if write { 0 } else { age };
        }
        self.keep(pos, program, write);
    }

    /// Un signal qui arrive lance le programme.
    pub fn signal(&mut self, pos: Pos) {
        let mut program = self.program(pos);
        let powered = mod_sdk::received_power(pos) > 0;
        if powered == program.powered {
            return;
        }
        program.powered = powered;
        if powered && !program.running() {
            program.start();
        }
        self.keep(pos, program, true);
    }

    /// Tourne un programmateur au repos vers `facing`. Faux : son programme tourne.
    pub fn turn_programmer(&mut self, pos: Pos, facing: &str) -> bool {
        let program = self.program(pos);
        if program.running() {
            return false;
        }
        let Some(next) = super::variant(self.programmers[0], "facing", facing, "north") else {
            return false;
        };
        mod_sdk::set_block(pos, next);
        mod_sdk::set_data(pos, &program.encode());
        true
    }

    /// La vitesse choisie d'un régulateur.
    pub fn target(pos: Pos) -> f32 {
        mod_sdk::kinetic_speed(pos)
    }

    pub fn set_target(pos: Pos, speed: f32) {
        let speed = speed.round().clamp(0.0, MAX_SPEED);
        if !mod_sdk::set_kinetic(pos, speed, 0.0, 0.0) {
            mod_sdk::add_kinetic(pos, Sides::ALL);
            mod_sdk::set_kinetic(pos, speed, 0.0, 0.0);
        }
    }

    pub fn menu(&self, pos: Pos) -> Option<Menu> {
        let base = mod_sdk::block_base(mod_sdk::get_block(pos));
        if base == self.regulator {
            Some(regulator_menu(Self::target(pos)))
        } else if self.is_programmer(base) {
            Some(programmer_menu(&self.program(pos)))
        } else {
            None
        }
    }

    pub fn ui(&mut self, pos: Pos, event: UiEvent) {
        let base = mod_sdk::block_base(mod_sdk::get_block(pos));
        if base == self.regulator {
            match event {
                UiEvent::Slider(SLIDER_SPEED, value) => Self::set_target(pos, value),
                UiEvent::Button(id) if id >= BUTTON_PRESET => {
                    if let Some(&speed) = PRESETS.get((id - BUTTON_PRESET) as usize) {
                        Self::set_target(pos, speed as f32);
                    }
                }
                _ => {}
            }
        } else if self.is_programmer(base) {
            let mut program = self.program(pos);
            if edit(&mut program, event) {
                self.keep(pos, program, true);
            }
        }
    }
}

/// Applique une action du menu au programme. Faux : rien n'a changé.
fn edit(program: &mut Program, event: UiEvent) -> bool {
    let before = program.clone();
    // La place de l'étape visée par un élément de la série qui commence à `first`.
    let step = |id: u32, first: u32| {
        let i = id.checked_sub(first)? as usize;
        (i < STEPS).then_some(i)
    };
    match event {
        UiEvent::Button(BUTTON_RUN) if program.running() => program.enter(STEPS),
        UiEvent::Button(BUTTON_RUN) => program.start(),
        UiEvent::Toggle(TOGGLE_REPEAT, on) => program.repeat = on,
        UiEvent::Button(id) => {
            if let Some(i) = step(id, BUTTON_ACTION) {
                let at = &mut program.steps[i];
                at.action = Action::ALL[(at.action as usize + 1) % Action::ALL.len()];
                at.amount = at.amount.min(at.measure().most());
            } else if let Some(i) = step(id, BUTTON_UNIT) {
                let at = &mut program.steps[i];
                at.unit = Unit::ALL[(at.unit as usize + 1) % Unit::ALL.len()];
                at.amount = at.amount.min(at.measure().most());
            }
        }
        UiEvent::Slider(id, value) => {
            if let Some(i) = step(id, SLIDER_AMOUNT) {
                let at = &mut program.steps[i];
                at.amount = value.round().clamp(1.0, f32::from(at.measure().most())) as u8;
            }
        }
        _ => {}
    }
    *program != before
}

fn regulator_menu(target: f32) -> Menu {
    let mut menu = Menu::new("Régulateur d'allure")
        .label("La sortie tourne à la vitesse choisie, dans le sens de l'entrée.")
        .slider(SLIDER_SPEED, "Vitesse (tr/min)", 0.0, MAX_SPEED, target)
        .row_begin();
    for (i, speed) in PRESETS.iter().enumerate() {
        menu = menu.button(BUTTON_PRESET + i as u32, &speed.to_string());
    }
    menu.row_end()
}

fn programmer_menu(program: &Program) -> Menu {
    let state = match program.step() {
        Some(_) => format!("Étape {} en cours.", program.current + 1),
        None => "Au repos : un signal lance le programme.".to_string(),
    };
    let mut menu = Menu::new("Programmateur de rotation").label(&state);
    for (i, step) in program.steps.iter().enumerate() {
        let id = i as u32;
        menu = menu
            .row_begin()
            .label(&format!("{}.", i + 1))
            .button(BUTTON_ACTION + id, step.action.name());
        if step.action.moves() {
            menu = menu.button(BUTTON_UNIT + id, step.unit.name());
        }
        if step.action != Action::End {
            let unit = step.measure();
            menu = menu.slider(
                SLIDER_AMOUNT + id,
                unit.name(),
                1.0,
                f32::from(unit.most()),
                f32::from(step.amount),
            );
        }
        menu = menu.row_end();
    }
    let run = if program.running() {
        "Arrêter"
    } else {
        "Démarrer"
    };
    menu.separator()
        .toggle(
            TOGGLE_REPEAT,
            "Répéter tant que le signal dure",
            program.repeat,
        )
        .button(BUTTON_RUN, run)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(program: &mut Program, speed: f32, most: u32) -> u32 {
        let output = program.output();
        for tick in 1..=most {
            program.advance(speed);
            if program.output() != output {
                return tick;
            }
        }
        most
    }

    #[test]
    fn a_program_survives_its_bytes() {
        let mut program = Program {
            repeat: true,
            powered: true,
            ..Program::default()
        };
        program.start();
        program.advance(32.0);
        assert_eq!(Program::decode(&program.encode()), Some(program));
        assert_eq!(Program::decode(&[1, 2]), None);
    }

    #[test]
    fn cells_stop_in_the_middle_of_the_last_one() {
        let mut program = Program::default();
        program.start();
        assert_eq!(program.output(), Output::Forward);
        // 32 tr/min : une case par seconde, la sortie coupe après trois cases et demie.
        assert_eq!(ticks(&mut program, 32.0, 200), 70);
        assert_eq!(program.output(), Output::Stopped);
        // Le temps de finir, la pause, puis le retour.
        assert_eq!(ticks(&mut program, 32.0, 200), 24 + 20);
        assert_eq!(program.output(), Output::Backward);
        assert_eq!(ticks(&mut program, 32.0, 200), 70);
        for _ in 0..24 {
            program.advance(32.0);
        }
        assert!(!program.running());
    }

    #[test]
    fn a_still_shaft_waits_and_a_signal_repeats() {
        let mut program = Program {
            repeat: true,
            powered: true,
            ..Program::default()
        };
        program.steps = [Step::new(Action::End, Unit::Seconds, 1); STEPS];
        program.steps[0] = Step::new(Action::Forward, Unit::Quarters, 1);
        program.start();
        assert_eq!(ticks(&mut program, 0.0, 100), 100);
        // 15 tr/min : un quart de tour par seconde, coupé à la moitié.
        assert_eq!(ticks(&mut program, 15.0, 100), 10);
        for _ in 0..24 {
            program.advance(15.0);
        }
        assert_eq!(program.output(), Output::Forward, "il recommence");
        program.powered = false;
        for _ in 0..34 {
            program.advance(15.0);
        }
        assert!(!program.running());
    }

    #[test]
    fn the_menu_changes_a_step() {
        let mut program = Program::default();
        assert!(edit(&mut program, UiEvent::Button(BUTTON_UNIT)));
        assert_eq!(program.steps[0].unit, Unit::Seconds);
        assert!(edit(&mut program, UiEvent::Slider(SLIDER_AMOUNT, 99.0)));
        assert_eq!(program.steps[0].amount, 60);
        assert!(edit(&mut program, UiEvent::Button(BUTTON_ACTION + 3)));
        assert_eq!(program.steps[3].action, Action::Forward);
        assert!(!edit(&mut program, UiEvent::Refresh));
    }
}
