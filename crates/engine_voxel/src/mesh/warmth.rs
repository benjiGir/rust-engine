//! La lueur de la lave sur ce qui l'entoure.
//!
//! La lumière des blocs dit combien une face est éclairée, pas par quoi : une torche et un lac de
//! lave donnent le même blanc chaud. On mesure donc à part la proximité de la lave, en avançant de
//! case en case à partir d'elle (un parcours en largeur, qui ne traverse pas les murs), et le
//! maillage la note à chaque coin de face. Le shader en tire une teinte orange.

use std::collections::VecDeque;

use glam::IVec3;

use super::{Face, Neighbourhood, SIZE};
use crate::block::BlockId;

/// La lueur porte à ce nombre de cases.
const REACH: i32 = 6;
/// La grille déborde du chunk : une lave voisine éclaire aussi son bord.
const MARGIN: i32 = REACH + 1;
const SIDE: i32 = SIZE + 2 * MARGIN;
const FULL: u32 = 127;

fn slot(p: IVec3) -> Option<usize> {
    let q = p + IVec3::splat(MARGIN);
    (q.cmpge(IVec3::ZERO).all() && q.cmplt(IVec3::splat(SIDE)).all())
        .then(|| (q.x + SIDE * (q.z + SIDE * q.y)) as usize)
}

impl Neighbourhood {
    /// La grille des proximités, calculée une seule fois par chunk et seulement si de la lave
    /// est dans le voisinage (`None` sinon : le cas ordinaire ne coûte qu'un coup d'œil aux
    /// palettes des chunks).
    fn warm_field(&self) -> Option<&[u8]> {
        self.warmth
            .get_or_init(|| {
                let lava = self.registry.id("core:lava")?;
                self.chunks
                    .iter()
                    .flatten()
                    .any(|chunk| chunk.contains(lava))
                    .then(|| self.spread_warmth(lava))
            })
            .as_deref()
    }

    fn spread_warmth(&self, lava: BlockId) -> Box<[u8]> {
        let mut field = vec![0u8; (SIDE * SIDE * SIDE) as usize].into_boxed_slice();
        let mut queue = VecDeque::new();
        for y in -MARGIN..SIZE + MARGIN {
            for z in -MARGIN..SIZE + MARGIN {
                for x in -MARGIN..SIZE + MARGIN {
                    let p = IVec3::new(x, y, z);
                    if self.get(p) == lava
                        && let Some(i) = slot(p)
                    {
                        field[i] = REACH as u8 + 1;
                        queue.push_back(p);
                    }
                }
            }
        }
        while let Some(p) = queue.pop_front() {
            let level = field[slot(p).expect("case de la grille")];
            if level <= 1 {
                continue;
            }
            for face in Face::ALL {
                let next = p + face.normal();
                if let Some(i) = slot(next)
                    && field[i] + 1 < level
                    && !self.occludes(self.get(next))
                {
                    field[i] = level - 1;
                    queue.push_back(next);
                }
            }
        }
        field
    }

    /// La lueur à chaque coin de la face `face` du bloc en `p`, de 0 à 127 : la moyenne des
    /// cases libres devant ce coin, comme la lumière douce.
    pub(super) fn face_warmth(&self, p: IVec3, face: Face) -> [u8; 4] {
        let Some(field) = self.warm_field() else {
            return [0; 4];
        };
        let (u, v) = face.tangents();
        let front = p + face.normal();
        [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(su, sv)| {
            let (mut sum, mut count) = (0u32, 0u32);
            for (k, offset) in [IVec3::ZERO, u * su, v * sv, u * su + v * sv]
                .into_iter()
                .enumerate()
            {
                let cell = front + offset;
                let level = slot(cell).map_or(0, |i| u32::from(field[i]));
                // La lave elle-même est opaque : elle compte pourtant, c'est la source.
                if k == 0 || level > 0 || !self.occludes(self.get(cell)) {
                    sum += level;
                    count += 1;
                }
            }
            let full = count * (REACH as u32 + 1);
            ((sum * FULL + full / 2) / full) as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::IVec3;

    use crate::mesh::{Mesher, Neighbourhood};
    use crate::world::World;

    /// La lueur la plus forte sur le dessus de la dalle, colonne par colonne.
    fn floor_warmth(wall: bool) -> impl Fn(f32) -> i8 {
        let mut world = World::new();
        let stone = world.registry().id("core:stone").unwrap();
        let lava = world.registry().id("core:lava").unwrap();
        for x in 0..20 {
            world.set_block(IVec3::new(x, 4, 5), stone);
        }
        world.set_block(IVec3::new(0, 5, 5), lava);
        if wall {
            // Un mur qui ferme tout le passage entre la lave et le reste de la dalle.
            for y in -4..16 {
                for z in -4..16 {
                    world.set_block(IVec3::new(2, y, z), stone);
                }
            }
        }
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Binary.mesh(&hood);
        move |x| {
            mesh.vertices
                .iter()
                .filter(|v| v.normal[1] > 0 && v.local_position()[1] == 5.0)
                .filter(|v| v.local_position()[0] == x)
                .map(|v| v.normal[3])
                .max()
                .unwrap_or(0)
        }
    }

    #[test]
    fn the_glow_fades_away_from_the_lava_and_stops_at_a_wall() {
        let open = floor_warmth(false);
        assert!(
            open(2.0) > open(4.0) && open(4.0) > open(6.0),
            "elle décroît"
        );
        assert!(open(2.0) > 60);
        assert_eq!(open(12.0), 0);
        assert_eq!(floor_warmth(true)(5.0), 0);
    }
}
