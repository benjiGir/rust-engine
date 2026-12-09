//! La surface d'une eau qui change : d'où part chaque coin (voir `fluids/trail.rs`).

use std::sync::Arc;

use glam::IVec3;

use super::{FLUID_SURFACE, Neighbourhood, SIZE, index_of, offset_of};
use crate::block::BlockId;
use crate::fluids::trail::FluidTrail;

/// Un bloc de glissement tient sur un octet signé.
const SCALE: f32 = 127.0;

impl Neighbourhood {
    /// Joint les changements récents du chunk et de ses voisins.
    pub(crate) fn with_trails(mut self, trail: impl Fn(IVec3) -> Option<Arc<FluidTrail>>) -> Self {
        let trails: [Option<Arc<FluidTrail>>; 27] =
            std::array::from_fn(|i| trail(self.position + offset_of(i)).filter(|t| t.fresh()));
        self.trails = trails.iter().any(Option::is_some).then(|| Box::new(trails));
        self
    }

    fn trail(&self, p: IVec3) -> Option<&FluidTrail> {
        self.trails.as_ref()?[index_of(p.div_euclid(IVec3::splat(SIZE)))].as_deref()
    }

    /// La quantité d'avant, si ce changement est encore à rejouer.
    fn before(&self, p: IVec3, lava: bool) -> Option<u16> {
        let q = p.rem_euclid(IVec3::splat(SIZE));
        self.trail(p)
            .filter(|trail| trail.remaining(lava) > 0.0)?
            .previous(q.x as usize, q.y as usize, q.z as usize)
    }

    /// Comme `fluid_height`, avant le dernier changement.
    fn previous_height(&self, fluid: BlockId, p: IVec3, lava: bool) -> Option<f32> {
        let now = self.fluid_height(fluid, p)?;
        let above = p + IVec3::Y;
        if self.get(above) == fluid && self.before(above, lava) != Some(0) {
            return Some(1.0);
        }
        Some(match self.before(p, lava) {
            Some(amount) => {
                (f32::from(amount) / crate::fluids::sim::FULL as f32).min(1.0) * FLUID_SURFACE
            }
            // Inchangée, sauf si c'est le fluide du dessus qui vient d'arriver.
            None if now >= 1.0 => FLUID_SURFACE,
            None => now,
        })
    }

    /// De combien le coin (cx, cz) de la surface part au-dessus (positif) ou au-dessous de sa
    /// hauteur actuelle, en 127e de bloc.
    pub(super) fn corner_motion(&self, fluid: BlockId, y: i32, cx: i32, cz: i32) -> i8 {
        if self.trails.is_none() {
            return 0;
        }
        let lava = self.registry.def(fluid).fluid.as_deref() == Some("core:lava");
        let before = self.corner_average(y, cx, cz, |cell| self.previous_height(fluid, cell, lava));
        let now = self.corner_height(fluid, y, cx, cz);
        // Le coin appartient à quatre cellules : on prend le changement le plus récent.
        let remaining = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
            .into_iter()
            .filter_map(|(dx, dz)| self.trail(IVec3::new(cx + dx, y, cz + dz)))
            .map(|t| t.remaining(lava))
            .fold(0.0, f32::max);
        ((before - now) * remaining * SCALE)
            .round()
            .clamp(-SCALE, SCALE) as i8
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::IVec3;

    use crate::chunk::Chunk;
    use crate::fluids::trail::FluidTrail;
    use crate::mesh::{FLAG_WATER, Mesher, Neighbourhood};
    use crate::world::World;

    /// Une cellule de fluide dans un trou de pierre : (avant, après) en 4096e, `None` pour de
    /// l'air. `wait` : le temps passé entre le changement et le maillage.
    fn glides_of(fluid: &str, before: Option<u16>, after: u16, wait: u64) -> Vec<i8> {
        let mut world = World::new();
        let water = world.registry().id(fluid).unwrap();
        let stone = world.registry().id("core:stone").unwrap();
        let cell = IVec3::new(5, 5, 5);
        for x in -1..=1 {
            for z in -1..=1 {
                world.set_block(cell + IVec3::new(x, 0, z), stone);
                world.set_block(cell + IVec3::new(x, -1, z), stone);
            }
        }
        world.set_block(cell, crate::BlockId::AIR);
        let mut old: Chunk = world.chunk(IVec3::ZERO).unwrap().clone();
        if let Some(amount) = before {
            old.set(5, 5, 5, water);
            old.set_fluid_amount(5, 5, 5, Some(amount));
        }
        world.set_block(cell, water);
        world
            .chunk_mut(IVec3::ZERO)
            .set_fluid_amount(5, 5, 5, Some(after));
        let trail =
            FluidTrail::between(Some(&old), world.chunk(IVec3::ZERO).unwrap()).map(Arc::new);
        std::thread::sleep(std::time::Duration::from_millis(wait));
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO)
            .unwrap()
            .with_trails(|chunk| trail.clone().filter(|_| chunk == IVec3::ZERO));
        let mesh = Mesher::Binary.mesh(&hood);
        mesh.vertices
            .iter()
            .filter(|v| v.texture & FLAG_WATER != 0 && v.normal[1] > 0)
            .map(|v| (v.position[3] >> 8) as u8 as i8)
            .collect()
    }

    fn glides(before: Option<u16>, after: u16) -> Vec<i8> {
        glides_of("core:water", before, after, 0)
    }

    #[test]
    fn lava_keeps_gliding_from_where_it_is_when_remeshed() {
        let at = |wait| glides_of("core:lava", Some(4096), 2048, wait)[0];
        let (start, half) = (at(0), at(300));
        assert!(start > 40);
        assert!((half - start / 2).abs() < 10, "{half} pour {start}");
        assert_eq!(at(650), 0);
        // L'eau, elle, ne rejoue pas un changement vieux de plus d'un pas.
        assert_eq!(glides_of("core:water", Some(4096), 2048, 150)[0], 0);
    }

    #[test]
    fn the_surface_of_changing_water_starts_from_where_it_was() {
        let falling = glides(Some(4096), 2048);
        assert_eq!(falling.len(), 4);
        assert!(falling.iter().all(|&g| g > 40), "{falling:?}");
        let new = glides(None, 4096);
        assert!(new.iter().all(|&g| g < -90), "elle monte du fond : {new:?}");
        assert!(glides(Some(2048), 2048).iter().all(|&g| g == 0));
    }
}
