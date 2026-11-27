//! Les objets au sol tels que les scripts les voient : le jeu en tient la liste à jour, et ce
//! qu'un script ramasse lui est rendu comme une demande (`MachineAction::TakeDrop`).

use std::cell::RefCell;
use std::rc::Rc;

use glam::Vec3;

/// Une pile neuve posée au sol.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundItem {
    /// Son nom pour le jeu.
    pub id: u64,
    pub position: Vec3,
    pub item: String,
    pub count: u32,
}

/// La liste partagée entre le jeu, qui la remplit, et les scripts.
pub type SharedGround = Rc<RefCell<Vec<GroundItem>>>;
