//! Les **gabarits** : copier une construction et la faire rebâtir par une machine.
//!
//! - Un gabarit vierge en main désigne deux coins ; la construction entre les deux passe dans sa
//!   fiche (`player/item_data.rs`), qui porte un [`Design`] ([`play`]).
//! - La **table à dessin** renomme, duplique et efface le gabarit tenu.
//! - Le **bâtisseur** entraîné par la rotation pose le gabarit bloc par bloc devant lui, avec les
//!   matériaux des coffres qui le touchent ([`building`]). Rien n'est créé : chaque bloc posé est
//!   payé de l'objet qui l'aurait posé à la main.
//!
//! Les réglages d'un bâtisseur ([`BuilderSettings`]) sont dans le bloc ; il n'y a rien d'autre à
//! sauvegarder : un bloc déjà conforme est simplement reconnu au passage.

pub mod building;
pub mod play;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

use engine_voxel::{Planned, Template};
use glam::IVec3;
use serde::{Deserialize, Serialize};

use crate::player::item_data::{self, ItemData};
use crate::player::players::PlayerId;

/// La longueur d'un nom de gabarit.
pub const NAME_MAX: usize = 32;
/// Le plus grand décalage d'un bâtisseur, dans chaque sens.
pub const MAX_OFFSET: i8 = 32;
/// Au-delà, un aperçu ne montre que les premiers blocs à poser.
pub const PREVIEW_MAX: usize = 4096;

/// Ce que porte la fiche d'un gabarit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub name: String,
    pub template: Template,
}

impl Design {
    pub fn card(&self) -> TemplateCard {
        TemplateCard {
            name: self.name.clone(),
            size: self.template.size,
            blocks: self.template.pieces() as u32,
        }
    }
}

/// Le résumé d'un gabarit : ce qu'une fenêtre montre sans en connaître les blocs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateCard {
    pub name: String,
    /// Largeur, hauteur, profondeur.
    pub size: [u8; 3],
    pub blocks: u32,
}

/// Les réglages d'un bâtisseur, gardés dans son bloc.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuilderSettings {
    /// Le décalage de la construction : vers l'avant, vers le haut, vers la droite.
    pub offset: [i8; 3],
    /// Les quarts de tour du gabarit.
    pub turns: u8,
    pub running: bool,
}

impl BuilderSettings {
    pub fn read(data: &[u8]) -> Self {
        postcard::from_bytes(data).unwrap_or_default()
    }

    pub fn write(self) -> Vec<u8> {
        postcard::to_allocvec(&self).unwrap_or_default()
    }
}

/// Le coin le plus bas d'une construction de `size` blocs devant le bâtisseur `builder`, tourné
/// vers `forward` (horizontal), avec le décalage `offset`. Sans décalage, elle commence au bloc
/// devant lui, centrée, au même niveau.
pub fn origin(builder: IVec3, forward: IVec3, size: IVec3, offset: [i8; 3]) -> IVec3 {
    let mut corner = builder;
    for axis in [0, 2] {
        corner[axis] = match forward[axis] {
            1.. => builder[axis] + 1,
            0 => builder[axis] - (size[axis] - 1) / 2,
            _ => builder[axis] - size[axis],
        };
    }
    let right = forward.cross(IVec3::Y);
    corner
        + forward * i32::from(offset[0])
        + IVec3::Y * i32::from(offset[1])
        + right * i32::from(offset[2])
}

/// Un matériau qui manque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Material {
    pub item: String,
    pub damage: u32,
    pub count: u32,
}

/// Où en est un bâtisseur.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// Les blocs du gabarit (une porte compte pour un).
    pub total: u32,
    /// Ceux déjà en place.
    pub placed: u32,
    /// Ceux dont la place est prise par autre chose : ils sont sautés.
    pub occupied: u32,
    /// Ce que les coffres voisins n'ont pas, pour ce qui reste à poser.
    pub missing: Vec<Material>,
}

/// L'aperçu d'un bâtisseur : les blocs qu'il lui reste à poser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    pub builder: [i32; 3],
    /// La place et le numéro de chaque bloc.
    pub cells: Vec<([i32; 3], u16)>,
}

/// Un plan déjà calculé, pour ne pas relire le gabarit à chaque bloc posé.
pub(crate) struct Cached {
    pub damage: u32,
    pub turns: u8,
    pub plan: Arc<Vec<Planned>>,
    pub size: IVec3,
}

/// L'état des gabarits d'une dimension. Rien n'est sauvegardé.
#[derive(Default)]
pub struct Builders {
    /// Le premier coin désigné par chaque joueur.
    pub(crate) corners: HashMap<PlayerId, IVec3>,
    /// Les bâtisseurs dont l'aperçu est demandé.
    pub(crate) previewed: BTreeSet<[i32; 3]>,
    pub previews: Vec<Preview>,
    pub(crate) reports: BTreeMap<[i32; 3], Report>,
    pub(crate) plans: BTreeMap<[i32; 3], Cached>,
}

/// Les gabarits d'une dimension qu'on ouvre : aucun chantier suivi.
pub fn setup(world: &mut engine_ecs::World) {
    world.insert_resource(Builders::default());
}

/// Les gabarits que le serveur a décrits à cette fenêtre : un invité n'a pas les fiches.
static SHOWN: LazyLock<Mutex<BTreeMap<u32, TemplateCard>>> = LazyLock::new(Mutex::default);

/// Remplace les gabarits décrits par le serveur (`ServerMsg::Templates`).
pub fn show_cards(cards: Vec<(u32, TemplateCard)>) {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = cards.into_iter().collect();
}

/// Le gabarit d'une pile montrée à l'écran (bulle d'information).
pub fn shown_card(damage: u32) -> Option<TemplateCard> {
    if !item_data::is_extended(damage) {
        return None;
    }
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown
        .get(&item_data::number(damage))
        .cloned()
        .or_else(|| card_of(damage))
}

/// Le résumé du gabarit d'une pile (sans copier ses blocs).
pub fn card_of(damage: u32) -> Option<TemplateCard> {
    if !item_data::is_extended(damage) {
        return None;
    }
    item_data::read(|s| {
        s.get(item_data::number(damage))
            .and_then(|d| d.design.as_ref())
            .map(Design::card)
    })
}

/// Le gabarit d'une pile, si elle en porte un.
pub fn design_of(damage: u32) -> Option<Design> {
    item_data::sheet(damage).and_then(|s| s.design)
}

/// Range un gabarit dans une fiche neuve ; renvoie le `damage` de sa pile (`None` : plus de
/// numéro de fiche).
pub fn seal(design: Design) -> Option<u32> {
    item_data::write(|s| {
        s.create(ItemData {
            design: Some(design),
            ..ItemData::default()
        })
    })
    .map(|number| item_data::EXTENDED | number)
}
