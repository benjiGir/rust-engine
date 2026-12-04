//! Qui est attelé à qui : chaque attelage relie un bout d'une voiture à un bout d'une autre. Les
//! voitures qu'ils tiennent ensemble font un **train**, de sa tête à sa queue. Le mouvement est
//! dans `car/train.rs`.

use std::cell::RefCell;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::grid::GridId;

/// Un bout d'une voiture : son avant ou son arrière.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarEnd {
    pub car: GridId,
    pub front: bool,
}

/// Un attelage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coupling {
    pub ends: [CarEnd; 2],
    /// La distance à vol d'oiseau entre les deux bogies qu'il relie.
    pub reach: f32,
}

/// La forme écrite d'un attelage.
pub(crate) type SavedCoupling = ([(u32, bool); 2], f32);

/// Les voitures d'un train, de la tête à la queue.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Consist {
    /// Chaque voiture, et si son avant regarde vers la queue.
    pub cars: Vec<(GridId, bool)>,
    /// La longueur de chaque attelage, entre la voiture `i` et la suivante.
    pub reaches: Vec<f32>,
}

impl Consist {
    /// La place de la voiture et son sens : `1`, ou `-1` quand son avant regarde vers la queue.
    pub fn place_of(&self, car: GridId) -> Option<(usize, f32)> {
        let index = self.cars.iter().position(|c| c.0 == car)?;
        let sense = if self.cars[index].1 { -1.0 } else { 1.0 };
        Some((index, sense))
    }
}

/// Tous les attelages d'une dimension.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Couplings {
    saved: Vec<SavedCoupling>,
    /// Le jeu de chaque attelage, par son premier bout : il se retrouve à zéro au chargement.
    #[serde(skip)]
    play: RefCell<HashMap<(u32, bool), f32>>,
}

fn end(saved: (u32, bool)) -> CarEnd {
    CarEnd {
        car: GridId(saved.0),
        front: saved.1,
    }
}

impl Couplings {
    pub fn is_empty(&self) -> bool {
        self.saved.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = Coupling> + '_ {
        self.saved.iter().map(|&(ends, reach)| Coupling {
            ends: ends.map(end),
            reach,
        })
    }

    /// Ce qui est attelé à ce bout, et la longueur de l'attelage.
    pub fn at(&self, here: CarEnd) -> Option<(CarEnd, f32)> {
        self.iter().find_map(|c| match c.ends {
            [a, b] if a == here => Some((b, c.reach)),
            [a, b] if b == here => Some((a, c.reach)),
            _ => None,
        })
    }

    /// Attelle deux bouts libres de deux trains différents.
    pub fn couple(&mut self, a: CarEnd, b: CarEnd, reach: f32) -> bool {
        if self.at(a).is_some()
            || self.at(b).is_some()
            || self.train(a.car).place_of(b.car).is_some()
        {
            return false;
        }
        self.saved
            .push(([(a.car.0, a.front), (b.car.0, b.front)], reach));
        true
    }

    /// Détache ce qui est attelé à ce bout. Renvoie l'autre bout.
    pub fn uncouple(&mut self, here: CarEnd) -> Option<CarEnd> {
        let (other, _) = self.at(here)?;
        let here = (here.car.0, here.front);
        self.saved.retain(|(ends, _)| !ends.contains(&here));
        self.drop_loose_play();
        Some(other)
    }

    /// Détache la voiture de ses voisines (elle disparaît).
    pub fn forget(&mut self, car: GridId) {
        self.saved
            .retain(|(ends, _)| ends.iter().all(|e| e.0 != car.0));
        self.drop_loose_play();
    }

    fn drop_loose_play(&mut self) {
        let saved = &self.saved;
        self.play
            .get_mut()
            .retain(|first, _| saved.iter().any(|(ends, _)| ends[0] == *first));
    }

    /// Le premier bout de l'attelage entre la voiture `i` du train et la suivante.
    fn key(&self, train: &Consist, i: usize) -> Option<(u32, bool)> {
        let (car, flipped) = *train.cars.get(i)?;
        let end = (car.0, flipped);
        self.saved
            .iter()
            .find(|(ends, _)| ends.contains(&end))
            .map(|(ends, _)| ends[0])
    }

    /// Le jeu de chaque attelage du train, dans son ordre.
    pub fn play(&self, train: &Consist) -> Vec<f32> {
        let play = self.play.borrow();
        (0..train.reaches.len())
            .map(|i| {
                self.key(train, i)
                    .and_then(|k| play.get(&k).copied())
                    .unwrap_or(0.0)
            })
            .collect()
    }

    /// Note le jeu des attelages du train, après un pas.
    pub fn set_play(&self, train: &Consist, values: &[f32]) {
        for (i, &value) in values.iter().enumerate() {
            if let Some(key) = self.key(train, i) {
                self.play.borrow_mut().insert(key, value);
            }
        }
    }

    /// Le train de la voiture `car` (elle seule si rien ne lui est attelé).
    pub fn train(&self, car: GridId) -> Consist {
        // Remonter par les avants jusqu'à un bout libre : la tête.
        let mut head = CarEnd { car, front: true };
        for _ in 0..self.saved.len() {
            let Some((other, _)) = self.at(head) else {
                break;
            };
            head = CarEnd {
                car: other.car,
                front: !other.front,
            };
        }
        let mut train = Consist {
            cars: vec![(head.car, !head.front)],
            reaches: Vec::new(),
        };
        // Redescendre de la tête à la queue.
        let mut exit = CarEnd {
            car: head.car,
            front: !head.front,
        };
        while train.reaches.len() < self.saved.len() {
            let Some((other, reach)) = self.at(exit) else {
                break;
            };
            train.cars.push((other.car, !other.front));
            train.reaches.push(reach);
            exit = CarEnd {
                car: other.car,
                front: !other.front,
            };
        }
        train
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(car: u32, front: bool) -> CarEnd {
        CarEnd {
            car: GridId(car),
            front,
        }
    }

    #[test]
    fn couplings_order_a_train_from_either_side() {
        let mut couplings = Couplings::default();
        assert!(couplings.couple(at(1, false), at(2, true), 4.0));
        // La troisième est tournée à l'envers.
        assert!(couplings.couple(at(2, false), at(3, false), 5.0));
        // Ni deux fois le même bout, ni un train en rond.
        assert!(!couplings.couple(at(2, false), at(4, true), 4.0));
        assert!(!couplings.couple(at(3, true), at(1, true), 4.0));
        let train = couplings.train(GridId(2));
        assert_eq!(
            train.cars,
            vec![(GridId(1), false), (GridId(2), false), (GridId(3), true)]
        );
        assert_eq!(train.reaches, vec![4.0, 5.0]);
        assert_eq!(couplings.train(GridId(1)), train);
        // Lu depuis la voiture retournée, le train se compte depuis son autre bout.
        let other = couplings.train(GridId(3));
        assert_eq!(
            other.cars,
            vec![(GridId(3), false), (GridId(2), true), (GridId(1), true)]
        );
        assert_eq!(other.reaches, vec![5.0, 4.0]);
        assert_eq!(train.place_of(GridId(3)), Some((2, -1.0)));

        assert_eq!(couplings.uncouple(at(3, false)), Some(at(2, false)));
        assert_eq!(couplings.train(GridId(3)).cars, vec![(GridId(3), false)]);
        couplings.forget(GridId(1));
        assert!(couplings.is_empty());
    }
}
