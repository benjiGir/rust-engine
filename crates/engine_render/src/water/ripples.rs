//! Les ondes à la surface de l'eau autour du joueur : sillages, plongeons, pluie.
//!
//! Une petite grille de hauteurs ([`SIDE`] × [`SIDE`] cases, [`PER_BLOCK`] par bloc) suit
//! l'équation des ondes : chaque case est tirée vers la moyenne de ses voisines et garde son élan.
//! Une rive renvoie l'onde (la case voisine « sèche » compte comme la case elle-même), les bords de
//! la fenêtre l'absorbent. Le shader ne reçoit que les pentes, qui inclinent la normale de l'eau.
//!
//! Tout est décoratif et local au client : la simulation des fluides n'en sait rien.

use glam::{IVec2, Vec2};

/// Cases par bloc.
pub const PER_BLOCK: usize = 4;
/// Côté de la fenêtre, en blocs.
pub const BLOCKS: usize = 64;
/// Côté de la grille, en cases.
pub const SIDE: usize = BLOCKS * PER_BLOCK;

/// La durée d'un pas.
const STEP: f32 = 1.0 / 60.0;
/// La vitesse des ondes, en blocs par seconde.
const SPEED: f32 = 3.2;
/// La part d'élan gardée à chaque pas.
const DAMPING: f32 = 0.988;
/// La fenêtre ne bouge que par sauts de ce nombre de blocs.
const SNAP: i32 = 8;
/// La largeur de la bordure qui absorbe, en cases.
const SPONGE: usize = 16;
/// Sous cette hauteur (en blocs), l'eau est tenue pour lisse.
const REST: f32 = 2e-4;
/// La pente codée par la valeur extrême d'un texel.
pub const MAX_SLOPE: f32 = 0.5;
/// En combien de secondes l'écume d'un choc perd les deux tiers de sa blancheur.
const FOAM_LIFE: f32 = 1.4;

pub struct Ripples {
    height: Vec<f32>,
    previous: Vec<f32>,
    next: Vec<f32>,
    /// Les blocs de la fenêtre où il y a de l'eau à la surface.
    open: Vec<bool>,
    /// Le coin de la fenêtre dans le monde, en blocs.
    origin: IVec2,
    /// L'altitude de la surface suivie.
    level: f32,
    pending: f32,
    moving: bool,
    /// La fenêtre a bougé : les pentes sont à renvoyer même si l'eau est calme.
    stale: bool,
    /// L'écume laissée par les plongeons et les chutes, de 0 à 1.
    foam: Vec<f32>,
    foaming: bool,
    texels: Vec<[i8; 4]>,
}

impl Default for Ripples {
    fn default() -> Self {
        Self {
            height: vec![0.0; SIDE * SIDE],
            previous: vec![0.0; SIDE * SIDE],
            next: vec![0.0; SIDE * SIDE],
            open: vec![false; BLOCKS * BLOCKS],
            origin: IVec2::ZERO,
            level: 0.0,
            pending: 0.0,
            moving: false,
            stale: true,
            foam: vec![0.0; SIDE * SIDE],
            foaming: false,
            texels: vec![[0; 4]; SIDE * SIDE],
        }
    }
}

impl Ripples {
    pub fn origin(&self) -> IVec2 {
        self.origin
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    /// Chaque case à envoyer au GPU : la pente en x, en z, puis l'écume.
    pub fn texels(&self) -> &[[i8; 4]] {
        &self.texels
    }

    /// Place la fenêtre autour de `center`, sur la surface à l'altitude `level`. Les ondes déjà là
    /// restent à leur place dans le monde ; changer de plan d'eau les efface.
    pub fn follow(&mut self, center: Vec2, level: f32) {
        let snapped = (center / SNAP as f32).round().as_ivec2() * SNAP;
        let origin = snapped - IVec2::splat(BLOCKS as i32 / 2);
        if (level - self.level).abs() > 0.4 {
            self.clear();
        } else if origin != self.origin {
            let shift = (origin - self.origin) * PER_BLOCK as i32;
            move_cells(&mut self.height, shift);
            move_cells(&mut self.previous, shift);
            move_cells(&mut self.foam, shift);
            // Le masque des rives est à refaire par l'appelant.
            self.open.fill(false);
            self.write_texels();
            self.stale = true;
        }
        self.origin = origin;
        self.level = level;
    }

    /// Redit où il y a de l'eau, bloc par bloc (coordonnées du monde).
    pub fn set_water(&mut self, mut water: impl FnMut(IVec2) -> bool) {
        for z in 0..BLOCKS {
            for x in 0..BLOCKS {
                self.open[x + z * BLOCKS] = water(self.origin + IVec2::new(x as i32, z as i32));
            }
        }
    }

    fn wet(&self, x: usize, z: usize) -> bool {
        self.open[x / PER_BLOCK + z / PER_BLOCK * BLOCKS]
    }

    /// Enfonce la surface autour de `at` (monde), sur `radius` blocs, de `depth` blocs au centre.
    /// Une profondeur négative la soulève.
    pub fn disturb(&mut self, at: Vec2, radius: f32, depth: f32) {
        self.moving |= stamp(
            &mut self.height,
            &self.open,
            at - self.origin.as_vec2(),
            radius,
            |height, bell| *height -= depth * bell,
        );
    }

    /// Blanchit d'écume autour de `at` : `amount` au centre, 1 au plus.
    pub fn froth(&mut self, at: Vec2, radius: f32, amount: f32) {
        self.foaming |= stamp(
            &mut self.foam,
            &self.open,
            at - self.origin.as_vec2(),
            radius,
            |foam, bell| *foam = (*foam + amount * bell.sqrt()).min(1.0),
        );
    }

    /// Avance les ondes. Renvoie `true` quand les texels ont changé et sont à renvoyer.
    pub fn step(&mut self, dt: f32) -> bool {
        let stale = std::mem::take(&mut self.stale);
        // Après une image très longue, on ne rattrape pas tout.
        self.pending = (self.pending + dt).min(STEP * 4.0);
        if self.pending < STEP {
            return stale;
        }
        if !self.moving && !self.foaming {
            self.pending = 0.0;
            return stale;
        }
        while self.pending >= STEP {
            self.pending -= STEP;
            if self.moving {
                self.advance();
            }
            if self.foaming {
                self.fade();
            }
        }
        self.write_texels();
        true
    }

    fn fade(&mut self) {
        let keep = (-STEP / FOAM_LIFE).exp();
        let mut left = false;
        for foam in &mut self.foam {
            *foam *= keep;
            if *foam < 0.03 {
                *foam = 0.0;
            } else {
                left = true;
            }
        }
        self.foaming = left;
    }

    fn advance(&mut self) {
        let pull = (SPEED * STEP * PER_BLOCK as f32).powi(2);
        let mut highest = 0.0f32;
        for z in 0..SIDE {
            for x in 0..SIDE {
                let i = x + z * SIDE;
                if !self.wet(x, z) {
                    self.next[i] = 0.0;
                    continue;
                }
                let here = self.height[i];
                // Une voisine sèche ou hors de la fenêtre vaut la case : rien ne passe.
                let side = |nx: usize, nz: usize| {
                    if nx < SIDE && nz < SIDE && self.wet(nx, nz) {
                        self.height[nx + nz * SIDE]
                    } else {
                        here
                    }
                };
                let around = side(x.wrapping_sub(1), z)
                    + side(x + 1, z)
                    + side(x, z.wrapping_sub(1))
                    + side(x, z + 1);
                let edge = x.min(z).min(SIDE - 1 - x).min(SIDE - 1 - z);
                let keep = if edge < SPONGE {
                    DAMPING * (0.85 + 0.15 * edge as f32 / SPONGE as f32)
                } else {
                    DAMPING
                };
                let value = here + (here - self.previous[i]) * keep + pull * (around - 4.0 * here);
                // Un léger rappel vers le repos efface les creux qui ne s'en vont pas.
                self.next[i] = value * 0.999;
                highest = highest.max(value.abs());
            }
        }
        std::mem::swap(&mut self.previous, &mut self.height);
        std::mem::swap(&mut self.height, &mut self.next);
        if highest < REST {
            self.height.fill(0.0);
            self.previous.fill(0.0);
            self.moving = false;
        }
    }

    fn write_texels(&mut self) {
        let scale = PER_BLOCK as f32 * 0.5 / MAX_SLOPE * 127.0;
        for z in 0..SIDE {
            for x in 0..SIDE {
                let at = |x: usize, z: usize| self.height[x + z * SIDE];
                let dx = at((x + 1).min(SIDE - 1), z) - at(x.saturating_sub(1), z);
                let dz = at(x, (z + 1).min(SIDE - 1)) - at(x, z.saturating_sub(1));
                self.texels[x + z * SIDE] = [
                    (dx * scale).clamp(-127.0, 127.0) as i8,
                    (dz * scale).clamp(-127.0, 127.0) as i8,
                    (self.foam[x + z * SIDE] * 127.0) as i8,
                    0,
                ];
            }
        }
    }

    fn clear(&mut self) {
        self.height.fill(0.0);
        self.previous.fill(0.0);
        self.foam.fill(0.0);
        self.texels.fill([0; 4]);
        self.open.fill(false);
        self.moving = false;
        self.foaming = false;
        self.stale = true;
    }
}

/// Applique `change` à chaque case mouillée à moins de `radius` blocs de `at` (compté depuis le
/// coin de la fenêtre), avec une cloche de 1 au centre à 0 au bord. Renvoie `true` s'il y en a.
fn stamp(
    cells: &mut [f32],
    open: &[bool],
    at: Vec2,
    radius: f32,
    change: impl Fn(&mut f32, f32),
) -> bool {
    let center = at * PER_BLOCK as f32;
    let reach = (radius * PER_BLOCK as f32).max(1.0);
    let low = (center - reach).floor().max(Vec2::ZERO).as_uvec2();
    let high = (center + reach).ceil().min(Vec2::splat(SIDE as f32 - 1.0));
    if high.x < 0.0 || high.y < 0.0 {
        return false;
    }
    let high = high.as_uvec2();
    let mut touched = false;
    for z in low.y..=high.y {
        for x in low.x..=high.x {
            let (x, z) = (x as usize, z as usize);
            let distance = Vec2::new(x as f32 + 0.5, z as f32 + 0.5).distance(center) / reach;
            if distance < 1.0 && open[x / PER_BLOCK + z / PER_BLOCK * BLOCKS] {
                // Une cloche douce : un bord net ferait des anneaux crénelés.
                let bell = 0.5 + 0.5 * (distance * std::f32::consts::PI).cos();
                change(&mut cells[x + z * SIDE], bell);
                touched = true;
            }
        }
    }
    touched
}

/// Déplace le contenu de la grille quand la fenêtre avance de `shift` cases.
fn move_cells(cells: &mut Vec<f32>, shift: IVec2) {
    let mut moved = vec![0.0; SIDE * SIDE];
    for z in 0..SIDE {
        for x in 0..SIDE {
            let from = IVec2::new(x as i32, z as i32) + shift;
            if (0..SIDE as i32).contains(&from.x) && (0..SIDE as i32).contains(&from.y) {
                moved[x + z * SIDE] = cells[from.x as usize + from.y as usize * SIDE];
            }
        }
    }
    *cells = moved;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La hauteur au point `at` du monde.
    fn height(ripples: &Ripples, at: Vec2) -> f32 {
        let cell = ((at - ripples.origin.as_vec2()) * PER_BLOCK as f32).as_uvec2();
        ripples.height[cell.x as usize + cell.y as usize * SIDE]
    }

    fn lake(water: impl FnMut(IVec2) -> bool) -> Ripples {
        let mut ripples = Ripples::default();
        ripples.follow(Vec2::ZERO, 10.0);
        ripples.set_water(water);
        ripples
    }

    /// La plus forte onde vue en `at` pendant `seconds`.
    fn peak(ripples: &mut Ripples, at: Vec2, seconds: f32) -> f32 {
        let mut peak = 0.0f32;
        for _ in 0..(seconds / STEP) as usize {
            ripples.step(STEP);
            peak = peak.max(height(ripples, at).abs());
        }
        peak
    }

    #[test]
    fn a_splash_travels_across_the_water_and_dies_out() {
        let mut ripples = lake(|_| true);
        ripples.disturb(Vec2::ZERO, 0.6, 0.1);
        let far = Vec2::new(3.0, 0.0);
        assert_eq!(height(&ripples, far), 0.0);
        assert!(peak(&mut ripples, far, 2.0) > 0.001);
        peak(&mut ripples, far, 20.0);
        assert!(!ripples.moving, "l'eau doit redevenir lisse");
    }

    #[test]
    fn a_bank_stops_the_wave_and_sends_it_back() {
        // Un mur d'un bloc d'épaisseur en x = 3.
        let mut walled = lake(|block| block.x != 3);
        let mut open = lake(|_| true);
        for ripples in [&mut walled, &mut open] {
            ripples.disturb(Vec2::ZERO, 0.6, 0.1);
        }
        assert_eq!(peak(&mut walled, Vec2::new(5.0, 0.0), 2.5), 0.0);
        // Devant le mur, l'onde et son écho se superposent.
        let before_wall = Vec2::new(2.5, 0.0);
        let mut walled = lake(|block| block.x != 3);
        walled.disturb(Vec2::ZERO, 0.6, 0.1);
        assert!(peak(&mut walled, before_wall, 2.5) > peak(&mut open, before_wall, 2.5));
    }

    #[test]
    fn moving_the_window_keeps_the_waves_in_place() {
        let mut ripples = lake(|_| true);
        ripples.disturb(Vec2::new(1.0, 2.0), 0.6, 0.1);
        let before = height(&ripples, Vec2::new(1.0, 2.0));
        assert!(before < 0.0);
        ripples.follow(Vec2::new(9.0, 0.0), 10.0);
        assert_eq!(height(&ripples, Vec2::new(1.0, 2.0)), before);
        ripples.follow(Vec2::new(9.0, 0.0), 20.0);
        assert_eq!(height(&ripples, Vec2::new(1.0, 2.0)), 0.0);
    }

    #[test]
    fn foam_stays_a_moment_on_the_water_then_fades() {
        let mut ripples = lake(|block| block.x < 3);
        ripples.froth(Vec2::new(0.5, 0.5), 1.0, 1.0);
        ripples.froth(Vec2::new(8.0, 0.5), 1.0, 1.0);
        let at = |ripples: &Ripples, p: Vec2| {
            let cell = ((p - ripples.origin.as_vec2()) * PER_BLOCK as f32).as_uvec2();
            ripples.texels[cell.x as usize + cell.y as usize * SIDE][2]
        };
        assert!(ripples.step(STEP));
        assert!(at(&ripples, Vec2::new(0.5, 0.5)) > 100);
        assert_eq!(at(&ripples, Vec2::new(8.0, 0.5)), 0, "pas d'écume au sec");
        for _ in 0..(10.0 / STEP) as usize {
            ripples.step(STEP);
        }
        assert_eq!(at(&ripples, Vec2::new(0.5, 0.5)), 0);
        assert!(!ripples.foaming);
    }

    #[test]
    fn dry_land_is_never_disturbed() {
        let mut ripples = lake(|_| false);
        ripples.disturb(Vec2::ZERO, 2.0, 0.1);
        assert!(!ripples.moving);
    }
}
