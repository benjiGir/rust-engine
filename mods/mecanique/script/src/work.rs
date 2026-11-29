//! Les machines qui agissent sur le monde : la foreuse, la scie à arbres, la faucheuse et la
//! main mécanique. Entraînées par un arbre, elles travaillent devant elles ; les trois premières
//! rendent ce qu'elles obtiennent derrière elles, où une courroie le ramasse.

use std::collections::{HashSet, VecDeque};

use mod_sdk::{Block, Pos};

/// Le nombre de ticks entre deux coups d'une machine.
pub const PERIOD: u32 = 4;
/// Le palier d'outil de la foreuse : le fer.
const DRILL_TIER: u8 = 2;
/// Le travail d'un coup de foreuse, en (tr/min × ticks) par point de dureté : la pierre (1,5)
/// cède en une seconde à 24 tr/min.
const DRILL_WORK: f32 = 320.0;
/// La profondeur d'un puits : posée vers le bas, la foreuse descend jusque-là.
const DRILL_DEPTH: i32 = 128;
/// Le travail de la scie par point de dureté de chaque tronc.
const SAW_WORK: f32 = 120.0;
/// Au plus ce nombre de troncs par arbre, à cette distance du pied.
const TREE_LOGS: usize = 96;
const TREE_SPREAD: i32 = 6;
/// Le travail d'une récolte, et la portée de la faucheuse en blocs.
const HARVEST_WORK: f32 = 160.0;
const HARVEST_REACH: i32 = 4;
/// Le travail d'un geste de la main mécanique.
const HAND_WORK: f32 = 240.0;
/// Le travail que vaut à la main une seconde d'un joueur (casser avec un outil) : à 24 tr/min,
/// elle va aussi vite que lui.
const HAND_SECOND: f32 = 480.0;

/// Ce que fait la machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Drill,
    Saw,
    Harvester,
    Hand,
}

/// Le travail en cours d'une machine : sur quel bloc, et où elle en est. Il n'est pas
/// sauvegardé : un monde rechargé recommence le coup entamé.
#[derive(Debug, Clone, Copy, Default)]
pub struct Work {
    target: Block,
    done: f32,
    need: f32,
}

/// La case vers laquelle regarde une orientation, vue de la machine.
pub fn front(facing: &str) -> Pos {
    match facing {
        "east" => Pos::new(1, 0, 0),
        "west" => Pos::new(-1, 0, 0),
        "up" => Pos::new(0, 1, 0),
        "down" => Pos::new(0, -1, 0),
        "south" => Pos::new(0, 0, 1),
        _ => Pos::new(0, 0, -1),
    }
}

fn times(step: Pos, n: i32) -> Pos {
    Pos::new(step.x * n, step.y * n, step.z * n)
}

/// Un tronc : les blocs dont le nom finit par `_log`, couchés ou debout.
fn is_log(block: Block) -> bool {
    mod_sdk::block_key(mod_sdk::block_base(block)).is_some_and(|key| key.ends_with("_log"))
}

/// Les troncs reliés à celui-ci, côtés et diagonales, sans descendre sous lui.
fn tree(foot: Pos) -> Vec<Pos> {
    let mut seen = HashSet::from([foot]);
    let mut queue = VecDeque::from([foot]);
    let mut logs = Vec::new();
    while let Some(at) = queue.pop_front() {
        logs.push(at);
        for (dx, dy, dz) in
            (-1..=1).flat_map(|x| (0..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z))))
        {
            let next = at.offset(Pos::new(dx, dy, dz));
            let near =
                (next.x - foot.x).abs() <= TREE_SPREAD && (next.z - foot.z).abs() <= TREE_SPREAD;
            if near
                && seen.len() < TREE_LOGS
                && !seen.contains(&next)
                && is_log(mod_sdk::get_block(next))
            {
                seen.insert(next);
                queue.push_back(next);
            }
        }
    }
    logs
}

/// Le bloc que la foreuse attaque : celui de devant ; vers le bas, le premier sous elle.
fn drill_target(pos: Pos, step: Pos) -> Option<(Pos, Block)> {
    let reach = if step.y < 0 { DRILL_DEPTH } else { 1 };
    (1..=reach)
        .map(|n| {
            let at = pos.offset(times(step, n));
            (at, mod_sdk::get_block(at))
        })
        .find(|&(_, block)| block != Block::default())
}

/// Un coup de la machine, orientée vers `step` et tournant à `speed` (tr/min, sans signe).
pub fn run(kind: Kind, pos: Pos, step: Pos, speed: f32, work: &mut Work) {
    let gained = speed * PERIOD as f32;
    // Derrière la machine : là où tombe ce qu'elle obtient.
    let out = pos.offset(times(step, -1));
    match kind {
        Kind::Drill => {
            let target = drill_target(pos, step);
            let hardness = target.and_then(|(_, block)| mod_sdk::block_hardness(block));
            let (Some((at, block)), Some(hardness)) = (target, hardness) else {
                *work = Work::default();
                return;
            };
            if work.target != block {
                *work = Work {
                    target: block,
                    done: 0.0,
                    need: hardness * DRILL_WORK,
                };
            }
            work.done += gained;
            if work.done >= work.need {
                mod_sdk::break_block(at, DRILL_TIER, out);
                *work = Work::default();
            }
        }
        Kind::Saw => {
            let at = pos.offset(step);
            let block = mod_sdk::get_block(at);
            if !is_log(block) {
                *work = Work::default();
                return;
            }
            if work.target != block {
                // L'effort est celui de l'arbre entier, mesuré quand la lame l'attaque.
                let hardness = mod_sdk::block_hardness(block).unwrap_or(1.0);
                *work = Work {
                    target: block,
                    done: 0.0,
                    need: tree(at).len() as f32 * hardness * SAW_WORK,
                };
            }
            work.done += gained;
            if work.done >= work.need {
                for log in tree(at) {
                    mod_sdk::break_block(log, DRILL_TIER, out);
                }
                *work = Work::default();
            }
        }
        Kind::Hand => {
            let at = pos.offset(step);
            // Un autre bloc devant elle : le travail entamé est perdu.
            let block = mod_sdk::get_block(at);
            if work.target != block {
                *work = Work {
                    target: block,
                    done: work.done.min(HAND_WORK),
                    need: HAND_WORK,
                };
            }
            let seconds = mod_sdk::use_seconds(pos, 0, at);
            let need = seconds.map_or(HAND_WORK, |s| (s * HAND_SECOND).max(HAND_WORK));
            // Prête, la main attend d'avoir quelque chose à faire.
            work.done = (work.done + gained).min(need);
            if seconds.is_some() && work.done >= need && mod_sdk::use_item(pos, 0, at) {
                work.done = 0.0;
            }
        }
        Kind::Harvester => {
            // Prête, la lame attend qu'une plante mûrisse.
            work.done = (work.done + gained).min(HARVEST_WORK);
            if work.done >= HARVEST_WORK
                && (1..=HARVEST_REACH)
                    .any(|n| mod_sdk::harvest_block(pos.offset(times(step, n)), out))
            {
                work.done = 0.0;
            }
        }
    }
}
