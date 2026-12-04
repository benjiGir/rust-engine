//! Ce qui passe par les **amarres** : leurs réserves (objets, fluide, énergie) et le transvasement
//! d'un bloc à un autre, même d'une grille à l'autre. Les objets suivent les règles des tubes
//! ([`super::machines::Machines::move_items`]).

use glam::IVec3;

use super::{energy, ensure_caps, tank};
use crate::grid::{GridPos, Grids};
use crate::tech::capabilities::{Capabilities, Face, Inventory, Io};
use crate::tech::machines::{BlockBehavior, MachineContext};

/// Les cases d'une amarre.
pub const MOORING_SLOTS: usize = 9;
const TANK: u32 = 4_000;
const BATTERY: u64 = 20_000;
const RATE: u64 = 1_000;
/// Le fluide qu'un transvasement déplace, en mB.
const POUR: u32 = 500;

/// Une amarre : une réserve que les tuyaux et les câbles ne font que remplir (au départ) ou que
/// vider (à l'arrivée) ; les tubes la voient comme un coffre.
pub(super) struct Mooring(pub Io);

impl BlockBehavior for Mooring {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ensure_caps(ctx, at, |c| {
                c.inventory = Some(Inventory::new(MOORING_SLOTS));
                c.tanks = vec![tank(TANK, self.0)];
                c.energy = Some(energy(BATTERY, RATE, self.0));
            });
        }
    }
}

/// La face d'un bloc tournée vers `direction` (une des six).
pub fn face_toward(direction: IVec3) -> Option<Face> {
    [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ]
    .iter()
    .position(|&d| d == direction)
    .map(|i| Face::ALL[i])
}

/// Déplace de l'énergie et du fluide de `from` vers `to`. Une face donnée désigne un voisin de
/// l'amarre : on ne prend pas à un consommateur, on ne donne pas à un producteur. Sans face, c'est
/// d'une amarre à l'autre. `true` : quelque chose a bougé.
pub fn pour(
    grids: Grids,
    from: GridPos,
    from_face: Option<Face>,
    to: GridPos,
    to_face: Option<Face>,
) -> bool {
    let read = |at| grids.read(at, |e| e.caps.clone()).flatten();
    let (Some(mut source), Some(mut target)) = (read(from), read(to)) else {
        return false;
    };
    let energy = pour_energy(&mut source, from_face, &mut target, to_face);
    let fluid = pour_fluid(&mut source, from_face, &mut target, to_face);
    // N'écrire que s'il y a eu mouvement : une écriture fait sauvegarder et renvoyer le chunk.
    if energy || fluid {
        grids.write(from, |e| e.caps = Some(source));
        grids.write(to, |e| e.caps = Some(target));
    }
    energy || fluid
}

fn pour_energy(
    source: &mut Capabilities,
    from: Option<Face>,
    target: &mut Capabilities,
    to: Option<Face>,
) -> bool {
    let (Some(a), Some(b)) = (source.energy.as_mut(), target.energy.as_mut()) else {
        return false;
    };
    if (from.is_some() && a.sides.io() == Io::In) || (to.is_some() && b.sides.io() == Io::Out) {
        return false;
    }
    let offered = a.extract(from, a.max_extract, true);
    let accepted = b.insert(to, offered, true);
    let taken = a.extract(from, accepted, false);
    b.insert(to, taken, false) > 0
}

fn pour_fluid(
    source: &mut Capabilities,
    from: Option<Face>,
    target: &mut Capabilities,
    to: Option<Face>,
) -> bool {
    for a in &mut source.tanks {
        if from.is_some() && a.sides.io() == Io::In {
            continue;
        }
        let Some(fluid) = a.fluid.clone() else {
            continue;
        };
        let offered = a.drain(from, None, POUR, true);
        for b in &mut target.tanks {
            if to.is_some() && b.sides.io() == Io::Out {
                continue;
            }
            let accepted = b.fill(to, &fluid, offered, false);
            if accepted > 0 {
                a.drain(from, Some(&fluid), accepted, false);
                return true;
            }
        }
    }
    false
}
