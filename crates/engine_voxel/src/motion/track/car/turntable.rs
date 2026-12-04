//! La **plaque tournante** : un palier enterré sous le milieu d'un plateau, une ligne droite de
//! tronçons qui pivote par crans de 45°. La voiture qui s'y tient tout entière tourne avec lui et
//! se retrouve sur la ligne du nouveau sens, ses bogies à la même distance du milieu.

use glam::{IVec3, Vec2, Vec3};

use super::{Heading, Run, TrainCar};

/// Le palier d'une plaque tournante, posé sous le tronçon du milieu.
pub const TURNTABLE: &str = "core:turntable";

/// Combien de tronçons le plateau compte de chaque côté du milieu, selon son axe : les diagonales
/// en ont un de moins, leurs cases étant plus longues.
pub fn plate_reach(axis: u8) -> i32 {
    if axis.is_multiple_of(2) { 4 } else { 3 }
}

/// Les tronçons du plateau centré sur `center`, dans l'axe `axis`.
pub fn plate_cells(center: IVec3, axis: u8) -> impl Iterator<Item = IVec3> {
    let step = Heading::new(axis % 4).step();
    let reach = plate_reach(axis);
    (-reach..=reach).map(move |k| center + step * k)
}

/// La direction à plat la plus proche de `along`.
fn nearest(along: Vec2) -> Heading {
    Heading::all()
        .max_by(|a, b| a.unit().dot(along).total_cmp(&b.unit().dot(along)))
        .unwrap_or(Heading::ALONG_X)
}

impl TrainCar {
    /// Où sont les bogies (arrière, avant) comptés depuis `middle` le long de la voiture, et la
    /// direction vers laquelle on les compte.
    pub fn offsets_from(&self, middle: Vec3) -> ([f32; 2], Heading) {
        let (front, front_along) = self.point(self.front);
        let (rear, _) = self.point(self.rear);
        let along = if self.span > 0.0 {
            front - rear
        } else {
            front_along
        };
        let toward = nearest(Vec2::new(along.x, along.z).normalize_or_zero());
        let unit = toward.unit();
        let offset = |point: Vec3| Vec2::new(point.x - middle.x, point.z - middle.z).dot(unit);
        ([offset(rear), offset(front)], toward)
    }

    /// La voiture arrêtée sur le plateau centré sur `center` et tourné vers `toward`, ses bogies
    /// (arrière, avant) à `offsets` blocs du milieu. `None` : ils n'y tiennent pas.
    pub fn on_plate(center: IVec3, toward: Heading, offsets: [f32; 2]) -> Option<Self> {
        let axis = toward.index() % 4;
        let reach = plate_reach(axis);
        let runs: Vec<Run> = (-reach..=reach)
            .map(|k| Run::segment(center + toward.step() * k, axis, toward))
            .collect();
        let length = runs[0].length();
        let middle = length * (reach as f32 + 0.5);
        let [rear, front] = offsets.map(|offset| middle + offset);
        if rear < length / 2.0 - 0.05 || front > 2.0 * middle - length / 2.0 + 0.05 || rear > front
        {
            return None;
        }
        Some(Self {
            runs,
            rear,
            front,
            span: front - rear,
            speed: 0.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_keeps_its_place_from_the_middle_when_its_plate_turns() {
        let center = IVec3::new(3, 5, -2);
        let middle = center.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        let east = Heading::ALONG_X;
        let car = TrainCar::on_plate(center, east, [-2.0, 2.0]).expect("tient");
        let (offsets, toward) = car.offsets_from(middle);
        assert_eq!(toward, east);
        assert!((offsets[0] + 2.0).abs() < 1e-3 && (offsets[1] - 2.0).abs() < 1e-3);
        let diagonal = Heading::new(east.index() + 1);
        let turned = TrainCar::on_plate(center, diagonal, offsets).expect("tient encore");
        let place = turned.place(Vec3::X);
        assert!(
            place.position.distance(middle + Vec3::Y) < 1e-3,
            "{place:?}"
        );
        assert!((place.yaw - std::f32::consts::FRAC_PI_4).abs() < 1e-3);
    }

    #[test]
    fn bogies_beyond_the_plate_do_not_fit() {
        assert!(TrainCar::on_plate(IVec3::ZERO, Heading::ALONG_X, [-4.0, 4.0]).is_some());
        assert!(TrainCar::on_plate(IVec3::ZERO, Heading::ALONG_X, [-5.0, 3.0]).is_none());
    }
}
