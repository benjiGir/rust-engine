//! Le **tracé d'une courroie tendue** entre deux cases : le jeu pose d'un coup tous les segments
//! qui vont de la première à la seconde (accroupi, deux clics avec une courroie en main).
//!
//! Le tracé est droit, à plat ou en pente d'une case par case. Quand la dénivellation est plus
//! courte que la distance, la pente est du côté bas et le reste est à plat en haut : une courroie
//! qui monte et celle qui redescend au même endroit occupent donc les mêmes cases.

use glam::IVec3;

use super::BeltSlope;

/// Un segment du tracé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandSegment {
    pub pos: IVec3,
    /// Le sens de la marche : la valeur de l'état `facing` (0 nord, 1 est, 2 sud, 3 ouest).
    pub turns: u8,
    pub slope: BeltSlope,
}

/// Pourquoi deux cases ne peuvent pas être reliées.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandError {
    /// Les deux clics désignent la même colonne.
    SameColumn,
    /// Les deux cases ne sont pas alignées.
    Diagonal,
    /// Plus d'une case de dénivelé par case parcourue.
    TooSteep,
    /// Plus de segments que la portée de la courroie.
    TooLong { reach: u32 },
}

/// Les segments d'une courroie qui porte de `from` vers `to`, dans le sens de la marche.
pub fn belt_band(from: IVec3, to: IVec3, reach: u32) -> Result<Vec<BandSegment>, BandError> {
    let delta = to - from;
    if delta.x != 0 && delta.z != 0 {
        return Err(BandError::Diagonal);
    }
    let length = delta.x.unsigned_abs() + delta.z.unsigned_abs();
    let rise = delta.y.unsigned_abs();
    if length == 0 {
        return Err(BandError::SameColumn);
    }
    if rise > length {
        return Err(BandError::TooSteep);
    }
    if length >= reach {
        return Err(BandError::TooLong { reach });
    }
    let forward = IVec3::new(delta.x.signum(), 0, delta.z.signum());
    let turns = match (forward.x, forward.z) {
        (1, _) => 1,
        (_, 1) => 2,
        (-1, _) => 3,
        _ => 0,
    };
    // Le tracé se construit depuis le bout bas : à plat là, puis la pente, puis à plat en haut.
    let (low, climb, slope) = match delta.y.signum() {
        1 => (from, forward, BeltSlope::Up),
        -1 => (to, -forward, BeltSlope::Down),
        _ => (from, forward, BeltSlope::Flat),
    };
    let mut segments: Vec<BandSegment> = (0..=length as i32)
        .map(|i| {
            let climbed = i.min(rise as i32);
            let sloped = i > 0 && i <= rise as i32;
            BandSegment {
                pos: low + climb * i + IVec3::Y * climbed,
                turns,
                slope: if sloped { slope } else { BeltSlope::Flat },
            }
        })
        .collect();
    if slope == BeltSlope::Down {
        segments.reverse();
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::super::BeltPath;
    use super::*;

    /// Chaque segment passe-t-il sa pile au suivant ?
    fn connected(segments: &[BandSegment]) -> bool {
        let path = |s: &BandSegment| BeltPath {
            forward: crate::tech::funnel::front_of(s.turns),
            slope: s.slope,
        };
        segments
            .windows(2)
            .all(|pair| path(&pair[0]).feeds(pair[0].pos, path(&pair[1]), pair[1].pos))
    }

    #[test]
    fn a_flat_band_goes_from_one_click_to_the_other() {
        let from = IVec3::new(4, 70, 2);
        let band = belt_band(from, from + IVec3::X * 3, 24).unwrap();
        assert_eq!(band.len(), 4);
        assert_eq!(band[0].pos, from);
        assert_eq!(band[3].pos, from + IVec3::X * 3);
        assert!(
            band.iter()
                .all(|s| s.turns == 1 && s.slope == BeltSlope::Flat)
        );
        assert!(connected(&band));
    }

    #[test]
    fn every_straight_or_sloped_band_hands_its_load_to_the_end() {
        let from = IVec3::new(0, 70, 0);
        for forward in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            for length in 1..6 {
                for rise in -length..=length {
                    let to = from + forward * length + IVec3::Y * rise;
                    let band = belt_band(from, to, 24).unwrap();
                    assert_eq!(band.len(), length as usize + 1);
                    assert!(connected(&band), "{forward} {length} {rise}: {band:?}");
                    // Les deux bouts sont aux cases cliquées, à une exception près : une pente
                    // sur toute la longueur commence à plat en bas et finit en pente en haut.
                    assert_eq!(band[0].pos, from, "{forward} {length} {rise}");
                    assert_eq!(band.last().unwrap().pos, to, "{forward} {length} {rise}");
                }
            }
        }
    }

    #[test]
    fn a_band_down_occupies_the_cells_of_the_band_up() {
        let low = IVec3::new(0, 70, 0);
        let high = IVec3::new(0, 72, 5);
        let cells = |a, b| {
            let mut cells: Vec<[i32; 3]> = belt_band(a, b, 24)
                .unwrap()
                .iter()
                .map(|s| s.pos.to_array())
                .collect();
            cells.sort_unstable();
            cells
        };
        assert_eq!(cells(low, high), cells(high, low));
    }

    #[test]
    fn crooked_steep_and_long_bands_are_refused() {
        let from = IVec3::ZERO;
        let refused = |to| belt_band(from, to, 8).unwrap_err();
        assert_eq!(refused(IVec3::new(2, 0, 2)), BandError::Diagonal);
        assert_eq!(refused(IVec3::new(0, 3, 0)), BandError::SameColumn);
        assert_eq!(refused(IVec3::new(2, 3, 0)), BandError::TooSteep);
        assert_eq!(
            refused(IVec3::new(8, 0, 0)),
            BandError::TooLong { reach: 8 }
        );
        assert!(belt_band(from, IVec3::new(7, 0, 0), 8).is_ok());
    }
}
