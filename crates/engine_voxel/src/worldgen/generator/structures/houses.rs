//! Les bâtiments des hameaux : chaumière, maison à étage, grande salle, forge, grange, champ
//! et jardin. Chacun est dessiné dans le repère de son emplacement, la porte du côté `lz = 0`,
//! tournée vers son chemin.

use glam::IVec3;

use super::hamlet::{Lot, LotKind};
use super::shapes::face_toward;
use super::styles::{Region, Style};
use super::{Builder, Frame, Spot};

/// Un bâtiment en cours de dessin.
#[derive(Clone, Copy)]
struct House {
    f: Frame,
    /// La hauteur où l'on marche au rez-de-chaussée.
    y: i32,
    /// La hauteur des murs.
    walls: i32,
    /// La hauteur du chemin qui mène à la porte.
    path: i32,
    style: Style,
    roof: &'static str,
}

impl House {
    /// La case (`lx`, `dy` au-dessus du sol, `lz`) dans le monde.
    fn at(&self, lx: i32, dy: i32, lz: i32) -> IVec3 {
        self.f.map(lx, self.y + dy, lz)
    }

    /// La direction du monde des `lx` croissants.
    fn right(&self) -> IVec3 {
        self.f.map(1, 0, 0) - self.f.map(0, 0, 0)
    }

    /// La direction du monde qui s'enfonce de la porte vers le fond.
    fn back(&self) -> IVec3 {
        self.f.map(0, 0, 1) - self.f.map(0, 0, 0)
    }

    /// Dans la savane, les maisons se perchent sur des pilotis.
    fn stilts(&self) -> bool {
        self.style.region == Region::Savanna
    }

    /// La poutre couchée dans la direction `along`.
    fn beam(&self, along: IVec3) -> &'static str {
        self.style.beam[usize::from(along.x == 0)]
    }

    /// Le bloc d'un mur à cette case.
    fn wall(&self, lx: i32, lz: i32, dy: i32) -> &'static str {
        let (w, d) = (self.f.w, self.f.d);
        let side = lx == 0 || lx == w - 1;
        let corner = side && (lz == 0 || lz == d - 1);
        let beam = self.beam(if side { self.back() } else { self.right() });
        // Les sablières : en haut des murs, et sous l'étage.
        let top = dy == self.walls - 1 || (self.walls == 7 && dy == 3);
        match self.style.region {
            Region::Desert if top => "core:terracotta_pale",
            Region::Desert => self.style.wall,
            // Une cabane de rondins.
            Region::Cold if corner => self.style.post,
            Region::Cold => beam,
            // Le colombage.
            _ if corner => self.style.post,
            _ if top => beam,
            _ if !side && lx == w / 2 => self.style.post,
            _ => self.style.wall,
        }
    }

    /// Le sol qui entoure le bâtiment.
    fn surface(&self) -> &'static str {
        match self.style.region {
            Region::Desert => "core:sand",
            _ => "core:grass",
        }
    }
}

impl Builder<'_> {
    /// Le bâtiment (ou le champ) d'un emplacement.
    pub(super) fn lot(&mut self, lot: Lot, style: &Style) {
        let roof = style.roofs[self.rng.below(2) as usize];
        let mut house = House {
            f: lot.frame,
            y: lot.floor,
            walls: lot.kind.walls(),
            path: lot.path,
            style: *style,
            roof,
        };
        match lot.kind {
            LotKind::Field => return self.field(house),
            LotKind::Garden => return self.garden(house),
            _ => {}
        }
        if house.stilts() {
            house.y = house.path + 2;
        }
        let floor = match lot.kind {
            LotKind::Forge => style.base,
            _ => style.planks,
        };
        self.foundation(&house, floor);
        match lot.kind {
            LotKind::Cottage => self.cottage(house),
            LotKind::TallHouse => self.tall_house(house),
            LotKind::Hall => self.hall(house),
            LotKind::Forge => self.forge(house),
            LotKind::Barn => self.barn(house),
            LotKind::Field | LotKind::Garden => {}
        }
    }

    /// Le terrain dégagé, le soubassement jusqu'au sol (ou les pilotis), le plancher, et le
    /// tour du bâtiment mis au niveau.
    fn foundation(&mut self, h: &House, floor: &str) {
        let (w, d) = (h.f.w, h.f.d);
        // La hauteur du sol autour du bâtiment.
        let level = if h.stilts() { h.y - 2 } else { h.y - 1 };
        for lz in -1..=d {
            for lx in -1..=w {
                let p = h.at(lx, 0, lz);
                let ground = self.height(p.x, p.z);
                let inside = (0..w).contains(&lx) && (0..d).contains(&lz);
                if !inside {
                    if ground > level {
                        for y in level + 1..=ground {
                            self.air(IVec3::new(p.x, y, p.z));
                        }
                        self.set(IVec3::new(p.x, level, p.z), h.surface());
                    }
                    continue;
                }
                let post = (lx == 0 || lx == w - 1 || lx == w / 2) && (lz == 0 || lz == d - 1);
                if h.stilts() {
                    // Du vide sous le plancher, porté par quelques poteaux.
                    self.air(IVec3::new(p.x, h.y - 2, p.z));
                    self.set(IVec3::new(p.x, h.y - 3, p.z), h.style.base);
                    for y in (ground + 1).max(h.y - 9)..h.y - 3 {
                        self.set(IVec3::new(p.x, y, p.z), h.style.base);
                    }
                    if post {
                        for y in (ground + 1).min(h.y - 2).max(h.y - 9)..h.y - 1 {
                            self.set(IVec3::new(p.x, y, p.z), h.style.post);
                        }
                    }
                } else {
                    for y in (ground + 1).max(h.y - 9)..h.y - 1 {
                        self.set(IVec3::new(p.x, y, p.z), h.style.base);
                    }
                }
                self.set(IVec3::new(p.x, h.y - 1, p.z), floor);
                for dy in 0..=h.walls + d / 2 + 3 {
                    self.air(IVec3::new(p.x, h.y + dy, p.z));
                }
            }
        }
        // Quelques fleurs derrière les maisons des pays doux.
        if h.style.region == Region::Temperate {
            for lx in 0..w {
                if self.rng.next_f32() < 0.35 {
                    let flower = self.flower();
                    let p = h.f.map(lx, 0, d);
                    let ground = self.height(p.x, p.z).min(level);
                    if ground == level {
                        self.set(IVec3::new(p.x, level, p.z), "core:grass");
                        self.set(IVec3::new(p.x, level + 1, p.z), flower);
                    }
                }
            }
        }
    }

    pub(super) fn flower(&mut self) -> &'static str {
        const FLOWERS: [&str; 7] = [
            "core:poppy",
            "core:daisy",
            "core:cornflower",
            "core:allium",
            "core:tulip",
            "core:lavender",
            "core:dandelion",
        ];
        FLOWERS[self.rng.below(FLOWERS.len() as u32) as usize]
    }

    /// La marche devant la porte : du chemin au plancher, sans sauter.
    fn doorstep(&mut self, h: &House, lx: i32) {
        let p = h.at(lx, 0, -1);
        let ground = h.path.min(h.y - 1);
        self.ground(p.x, p.z, ground, h.style.base, 3);
        if h.y - 1 > ground {
            let step = IVec3::new(p.x, h.y - 1, p.z);
            if h.stilts() {
                self.stair(step, h.back(), h.style.planks);
            } else {
                self.slab(step, h.style.base);
            }
        }
    }

    fn walls(&mut self, h: &House) {
        let (w, d) = (h.f.w, h.f.d);
        for lz in 0..d {
            for lx in 0..w {
                if lx == 0 || lx == w - 1 || lz == 0 || lz == d - 1 {
                    for dy in 0..h.walls {
                        self.set(h.at(lx, dy, lz), h.wall(lx, lz, dy));
                    }
                }
            }
        }
    }

    /// Des vitres sur les quatre côtés, à la hauteur `dy`.
    fn windows(&mut self, h: &House, dy: i32) {
        let (w, d) = (h.f.w, h.f.d);
        let front = if w >= 9 { 2 } else { 1 };
        for lx in [front, w - 1 - front] {
            self.window(h.at(lx, dy, 0));
        }
        for lx in [2, w - 3] {
            self.window(h.at(lx, dy, d - 1));
        }
        for lx in [0, w - 1] {
            self.window(h.at(lx, dy, d / 2));
        }
    }

    fn front_door(&mut self, h: &House, lx: i32) {
        self.door(h.at(lx, 0, 0), h.back());
        self.doorstep(h, lx);
    }

    /// Le toit : en terrasse dans le désert, à deux pans ailleurs.
    fn roof(&mut self, h: &House) {
        if h.style.region == Region::Desert {
            self.flat_roof(h);
        } else {
            self.gable_roof(h);
        }
    }

    fn flat_roof(&mut self, h: &House) {
        let (w, d) = (h.f.w, h.f.d);
        for lz in 0..d {
            for lx in 0..w {
                self.set(h.at(lx, h.walls, lz), h.style.wall);
                if lx == 0 || lx == w - 1 || lz == 0 || lz == d - 1 {
                    self.low_wall(h.at(lx, h.walls + 1, lz), h.style.base);
                }
            }
        }
        // Un auvent d'étoffe au-dessus de la porte.
        for (i, lx) in (w / 2 - 1..=w / 2 + 1).enumerate() {
            let cloth = if i == 1 {
                "core:terracotta_pale"
            } else {
                h.roof
            };
            self.top_slab(h.at(lx, 2, -1), cloth);
        }
    }

    /// Deux pans en pente qui débordent d'un bloc, et les deux pignons.
    fn gable_roof(&mut self, h: &House) {
        let (w, d) = (h.f.w, h.f.d);
        let eave = h.walls - 1;
        let snowy = h.style.region == Region::Cold;
        for k in 0.. {
            let (front, rear) = (k - 1, d - k);
            if front > rear {
                break;
            }
            let dy = eave + k;
            for lx in -1..=w {
                if snowy && rear - front <= 1 {
                    // Une couche de neige tient sur le faîte.
                    self.slab(h.at(lx, dy, front), "core:snow");
                    self.slab(h.at(lx, dy, rear), "core:snow");
                } else if front == rear {
                    self.slab(h.at(lx, dy, front), h.roof);
                } else {
                    self.slope(h.at(lx, dy, front), face_toward(h.back()), h.roof);
                    self.slope(h.at(lx, dy, rear), face_toward(-h.back()), h.roof);
                }
            }
            if k == 0 {
                continue;
            }
            for lz in (front + 1).max(0)..=(rear - 1).min(d - 1) {
                let block = match h.style.region {
                    Region::Cold => h.style.planks,
                    _ if lz == d / 2 => h.style.post,
                    _ => h.style.wall,
                };
                self.set(h.at(0, dy, lz), block);
                self.set(h.at(w - 1, dy, lz), block);
            }
        }
    }

    /// Une poutre en travers de la pièce, à la hauteur `dy`, portant des pierres lumineuses
    /// aux colonnes `lights`.
    fn tie_beam(&mut self, h: &House, dy: i32, lights: &[i32]) {
        let beam = h.beam(h.right());
        for lx in 1..h.f.w - 1 {
            let block = if lights.contains(&lx) {
                "core:glowstone"
            } else {
                beam
            };
            self.set(h.at(lx, dy, h.f.d / 2), block);
        }
    }

    /// Une cheminée dans le mur du fond, qui dépasse du toit.
    fn chimney(&mut self, h: &House, lx: i32) {
        let top = match h.style.region {
            Region::Desert => h.walls + 2,
            _ => h.walls + (h.f.d + 1) / 2,
        };
        for dy in 0..=top {
            self.set(h.at(lx, dy, h.f.d - 1), h.style.base);
        }
    }

    fn cottage(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.walls(&h);
        self.windows(&h, 1);
        self.front_door(&h, w / 2);
        self.roof(&h);
        self.tie_beam(&h, h.walls - 1, &[w / 2]);
        self.bed(h.at(1, 0, d - 2), h.back());
        self.set(h.at(w - 2, 0, 1), "core:workbench");
        self.set(h.at(3, 0, d - 2), "core:furnace");
        self.top_slab(h.at(1, 0, 1), h.style.planks);
        if self.rng.next_f32() < 0.6 {
            self.chest(h.at(w - 2, 0, d - 2));
        }
    }

    fn tall_house(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.walls(&h);
        self.windows(&h, 1);
        self.windows(&h, 5);
        self.window(h.at(w / 2, 5, 0));
        self.front_door(&h, w / 2);
        self.roof(&h);
        // Le plancher de l'étage, ouvert au-dessus de l'escalier du fond.
        for lz in 1..d - 1 {
            for lx in 1..w - 1 {
                if lz != d - 2 || !(2..=4).contains(&lx) {
                    self.set(h.at(lx, 3, lz), h.style.planks);
                }
            }
        }
        self.set(h.at(w / 2, 3, d / 2), "core:glowstone");
        for step in 0..4 {
            self.stair(h.at(2 + step, step, d - 2), h.right(), h.style.planks);
        }
        for lx in 2..=4 {
            self.fence(h.at(lx, 4, d - 3), h.style.planks);
        }
        // En bas, l'atelier ; en haut, la chambre.
        self.set(h.at(w - 2, 0, 1), "core:workbench");
        self.set(h.at(1, 0, 1), "core:furnace");
        self.top_slab(h.at(1, 0, d / 2), h.style.planks);
        self.bed(h.at(1, 4, 2), h.back());
        self.set(h.at(w - 2, 4, 2), "core:shelf_oak");
        if self.rng.next_f32() < 0.7 {
            self.chest(h.at(w - 2, 4, 1));
        }
        self.tie_beam(&h, h.walls - 1, &[w / 2]);
    }

    /// La grande salle : une longue table, des bancs, un âtre et un marchand.
    fn hall(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.walls(&h);
        self.windows(&h, 1);
        self.windows(&h, 2);
        self.front_door(&h, w / 2 - 1);
        self.front_door(&h, w / 2);
        self.roof(&h);
        self.tie_beam(&h, h.walls - 1, &[3, w - 4]);
        let middle = d / 2;
        for lx in 3..=w - 4 {
            self.top_slab(h.at(lx, 0, middle), h.style.planks);
            // Les dossiers regardent à l'opposé de la table.
            self.stair(h.at(lx, 0, middle - 1), -h.back(), h.style.planks);
            self.stair(h.at(lx, 0, middle + 1), h.back(), h.style.planks);
        }
        self.chimney(&h, w / 2);
        self.set(h.at(w / 2, 0, d - 2), "core:furnace");
        self.set(h.at(w / 2 - 1, 0, d - 2), "core:shelf_oak");
        self.chest(h.at(1, 0, d - 2));
        self.chest(h.at(w - 2, 0, d - 2));
        self.bp.spots.push(Spot {
            pos: h.at(1, 0, 1),
            mob: "core:merchant".to_string(),
        });
    }

    /// La forge, ouverte sur le chemin : des fourneaux, l'enclume, le bac à eau.
    fn forge(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        for lz in 0..d {
            for lx in 0..w {
                let side = lx == 0 || lx == w - 1;
                let post = side && lz == 0;
                let wall = lz == d - 1 || (side && lz >= d / 2);
                for dy in 0..h.walls {
                    if post {
                        self.set(h.at(lx, dy, lz), h.style.post);
                    } else if wall {
                        self.set(h.at(lx, dy, lz), h.wall(lx, lz, dy));
                    }
                }
                // La sablière au-dessus de l'ouverture.
                if lz == 0 && !side {
                    self.set(h.at(lx, h.walls - 1, lz), h.beam(h.right()));
                }
                self.slab(h.at(lx, h.walls, lz), h.roof);
            }
        }
        for lx in 0..w {
            self.slab(h.at(lx, h.walls, -1), h.roof);
        }
        self.doorstep(&h, w / 2);
        self.chimney(&h, 1);
        self.set(h.at(w / 2, 2, d - 1), "core:glowstone");
        self.set(h.at(1, 0, d - 2), "core:furnace");
        self.set(h.at(2, 0, d - 2), "core:furnace");
        self.set(h.at(w - 3, 0, d - 3), "core:simple_anvil");
        self.set(h.at(w - 2, 0, d - 2), "core:workbench");
        self.chest(h.at(w - 2, 0, d - 3));
        self.set(h.at(w - 2, -2, 1), h.style.base);
        self.set(h.at(w - 2, -1, 1), "core:water");
        self.bp.spots.push(Spot {
            pos: h.at(2, 0, 2),
            mob: "core:smith".to_string(),
        });
    }

    /// La grange : une large barrière, des tas de bois et des caisses.
    fn barn(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.walls(&h);
        for lx in [0, w - 1] {
            self.window(h.at(lx, 2, d / 2));
        }
        self.roof(&h);
        for lx in w / 2 - 1..=w / 2 + 1 {
            for dy in 0..3 {
                self.air(h.at(lx, dy, 0));
            }
            self.set(h.at(lx, 3, 0), h.beam(h.right()));
            self.fence_gate(h.at(lx, 0, 0), h.style.planks);
            self.doorstep(&h, lx);
        }
        self.tie_beam(&h, h.walls - 1, &[w / 2]);
        let log = h.beam(h.back());
        for lz in 2..d - 1 {
            self.set(h.at(1, 0, lz), log);
            self.set(h.at(1, 1, lz), log);
            if lz > 2 {
                self.set(h.at(2, 0, lz), log);
            }
        }
        for (lx, dy) in [(w - 2, 0), (w - 3, 0), (w - 2, 1)] {
            self.set(h.at(lx, dy, d - 2), h.style.planks);
        }
        self.chest(h.at(w - 2, 0, d - 3));
    }

    /// Le sol d'un champ ou d'un jardin, mis à plat.
    fn plot(&mut self, h: &House) {
        let (w, d) = (h.f.w, h.f.d);
        for lz in 0..d {
            for lx in 0..w {
                let p = h.at(lx, 0, lz);
                self.ground(p.x, p.z, h.y - 1, "core:grass", 4);
                let ground = self.height(p.x, p.z);
                for y in (ground + 1).max(h.y - 9)..h.y - 1 {
                    self.set(IVec3::new(p.x, y, p.z), "core:dirt");
                }
                self.set(IVec3::new(p.x, h.y - 2, p.z), "core:dirt");
            }
        }
    }

    /// Un champ clos : des rangs mûrs de part et d'autre d'un canal, et un fermier.
    fn field(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.plot(&h);
        const CROPS: [&str; 5] = [
            "core:wheat_3",
            "core:carrot_3",
            "core:potato_3",
            "core:cabbage_3",
            "core:melon_3",
        ];
        let crop = CROPS[self.rng.below(CROPS.len() as u32) as usize];
        let gate = 2;
        for lz in 0..d {
            for lx in 0..w {
                if lx == 0 || lx == w - 1 || lz == 0 || lz == d - 1 {
                    self.set(h.at(lx, -1, lz), h.style.base);
                    self.fence(h.at(lx, 0, lz), h.style.planks);
                } else if lx == w / 2 {
                    self.set(h.at(lx, -1, lz), "core:water");
                } else {
                    self.set(h.at(lx, -1, lz), "core:farmland_wet");
                    if (lx, lz) != (gate, 1) {
                        self.set(h.at(lx, 0, lz), crop);
                    }
                }
            }
        }
        self.fence_gate(h.at(gate, 0, 0), h.style.planks);
        self.doorstep(&h, gate);
        self.bp.spots.push(Spot {
            pos: h.at(gate, 0, 1),
            mob: "core:farmer".to_string(),
        });
    }

    /// Un jardin : des fleurs, un banc au fond, deux petits arbres taillés.
    fn garden(&mut self, h: House) {
        let (w, d) = (h.f.w, h.f.d);
        self.plot(&h);
        for lz in 0..d - 1 {
            for lx in 0..w {
                // Une allée au milieu.
                if lx == w / 2 {
                    self.set(h.at(lx, -1, lz), h.style.path[0]);
                } else if self.rng.next_f32() < 0.55 {
                    let flower = self.flower();
                    self.set(h.at(lx, 0, lz), flower);
                }
            }
        }
        for lx in 1..w - 1 {
            self.stair(h.at(lx, 0, d - 1), h.back(), h.style.planks);
        }
        for lx in [0, w - 1] {
            // Les feuilles touchent le tronc : elles ne meurent pas.
            self.set(h.at(lx, 0, d - 1), "core:oak_log");
            self.set(h.at(lx, 1, d - 1), "core:oak_leaves");
        }
        self.doorstep(&h, w / 2);
    }
}
