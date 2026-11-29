//! La météo : ciel clair, pluie, orage. Elle change au hasard, assombrit le ciel, fait
//! tomber de la pluie ou de la neige selon le biome, et couvre le ciel de nuages.
//!
//! Les nuages sont calculés dans le shader de ciel. Une goutte est une fine boîte et un flocon
//! un petit cube. Ils tombent jusqu'au premier bloc plein sous eux : sous un toit, on est au sec.

use engine_voxel::{Precipitation, World, precipitation_at};
use glam::{IVec3, Vec2, Vec3};

/// Les gouttes et les flocons gardés en vie, au plus.
const MAX_DROPS: usize = 700;
/// Les précipitations tombent dans ce rayon autour du joueur.
const RADIUS: f32 = 14.0;
/// Hauteur d'où tombent les gouttes, au-dessus de la tête du joueur.
const SKY_OFFSET: f32 = 14.0;
/// La vitesse de chute d'une goutte et d'un flocon, en blocs par seconde.
pub const RAIN_SPEED: f32 = 22.0;
pub const SNOW_SPEED: f32 = 2.5;
/// Le ciel se couvre (ou se dégage) en une dizaine de secondes.
const FADE_SPEED: f32 = 0.1;
/// Le chemin de l'air revient à zéro à cette distance : les bruits du vent s'y répètent (voir
/// `engine_render::WIND_PERIOD`).
pub const TRAVEL_PERIOD: f32 = 4096.0;
/// L'horloge des oscillations boucle sur 200 π (les fréquences du shader ont deux décimales).
pub const CLOCK_PERIOD: f32 = 200.0 * std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sky {
    Clear,
    Rain,
    Storm,
}

impl Sky {
    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "clair",
            Self::Rain => "pluie",
            Self::Storm => "orage",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "clear" | "clair" => Some(Self::Clear),
            "rain" | "pluie" => Some(Self::Rain),
            "storm" | "orage" => Some(Self::Storm),
            _ => None,
        }
    }

    /// À quel point le ciel est couvert quand ce temps est installé.
    fn overcast(self) -> f32 {
        match self {
            Self::Clear => 0.0,
            Self::Rain => 0.7,
            Self::Storm => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Drop {
    position: Vec3,
    /// La hauteur où elle s'arrête (le dessus du premier bloc plein), si elle en trouve un.
    ground: f32,
}

/// Le vent que voit la fenêtre : il couche les herbes et agite les feuilles (voir le shader des
/// chunks), et poussera les feuilles qui tombent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wind {
    /// D'où il pousse : un angle dans le plan horizontal (0 vers +x, π/2 vers +z).
    pub direction: f32,
    /// De 0 (calme plat) à 1 (tempête) : une brise par beau temps, fort sous la pluie, très fort sous
    /// l'orage.
    pub strength: f32,
    /// Le chemin parcouru par l'air (x, z), en blocs, modulo [`TRAVEL_PERIOD`].
    pub travel: Vec2,
    /// L'horloge des oscillations, plus rapide quand il souffle fort, modulo [`CLOCK_PERIOD`].
    pub clock: f32,
}

pub struct Weather {
    pub sky: Sky,
    /// De 0 (ciel dégagé) à 1 (orage) : suit `sky` en douceur.
    pub overcast: f32,
    /// Secondes avant le prochain changement de temps.
    timer: f32,
    /// Secondes avant le prochain éclair, et la lueur de celui en cours (1 → 0).
    lightning_in: f32,
    flash: f32,
    /// Le tonnerre arrive après l'éclair (le son voyage moins vite que la lumière).
    thunder_in: Option<f32>,
    /// Ce qui tombe ici (selon le biome du joueur), relu régulièrement.
    precipitation: Precipitation,
    check_in: f32,
    drops: Vec<Drop>,
    /// Temps écoulé, pour la lente rotation du vent.
    time: f32,
    /// Cumulés image après image : le chemin de l'air, l'horloge des oscillations et le chemin
    /// des nuages. Les calculer comme « temps × vitesse du moment » les ferait sauter dès que le
    /// vent change.
    travel: Vec2,
    wind_clock: f32,
    cloud_drift: Vec2,
    rng: u64,
    /// Répartition des nuages propre au monde.
    seed: u32,
    /// La copie de la fenêtre : le temps qu'il fait vient du serveur ([`Weather::follow`]), elle ne
    /// le tire jamais elle-même.
    follower: bool,
}

impl Weather {
    pub fn new(seed: u32) -> Self {
        let mut weather = Self {
            sky: Sky::Clear,
            overcast: 0.0,
            timer: 0.0,
            lightning_in: 10.0,
            flash: 0.0,
            thunder_in: None,
            precipitation: Precipitation::Rain,
            check_in: 0.0,
            drops: Vec::new(),
            time: 0.0,
            travel: Vec2::ZERO,
            wind_clock: 0.0,
            cloud_drift: Vec2::ZERO,
            rng: 0x9E37_79B9_7F4A_7C15 ^ seed as u64,
            seed,
            follower: false,
        };
        weather.timer = weather.clear_duration();
        weather
    }

    fn random(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }

    fn clear_duration(&mut self) -> f32 {
        240.0 + self.random() * 420.0
    }

    /// Impose un temps (la commande `weather`) ; il dure un moment.
    pub fn set(&mut self, sky: Sky) {
        self.sky = sky;
        self.timer = match sky {
            Sky::Clear => self.clear_duration(),
            _ => 120.0 + self.random() * 180.0,
        };
    }

    /// De la pluie ou de la neige tombe-t-elle à l'écran (ciel assez couvert, et pas un désert) ?
    pub fn precipitation(&self) -> Precipitation {
        if self.overcast < 0.5 {
            Precipitation::None
        } else {
            self.precipitation
        }
    }

    /// La force des précipitations, de 0 à 1.
    pub fn amount(&self) -> f32 {
        if self.precipitation() == Precipitation::None {
            0.0
        } else {
            ((self.overcast - 0.5) * 2.0).clamp(0.0, 1.0)
        }
    }

    /// Un facteur sur la lumière du ciel : 1 par beau temps, plus sombre sous les nuages,
    /// et un éclair l'éclaire d'un coup.
    pub fn daylight_factor(&self) -> f32 {
        (1.0 - 0.5 * self.overcast).max(self.flash)
    }

    /// La lueur de l'éclair en cours (1 → 0).
    pub fn flash(&self) -> f32 {
        self.flash
    }

    /// Le temps écoulé de la météo.
    pub fn clock(&self) -> f32 {
        self.time
    }

    /// Le chemin parcouru par les nuages (x, z), en blocs.
    pub fn cloud_drift(&self) -> Vec2 {
        self.cloud_drift
    }

    /// Le vent du moment. Sa direction, propre au monde, tourne lentement de part et d'autre de sa
    /// direction dominante ; sa force suit les nuages (elle monte et descend avec eux, sans à-coup)
    /// et respire un peu par beau temps.
    pub fn wind(&self) -> Wind {
        let t = self.time;
        let prevailing = (self.seed % 6283) as f32 / 1000.0;
        let direction = prevailing + 0.55 * (t / 173.0).sin() + 0.25 * (t / 47.0).sin();
        let breeze = 0.22 + 0.08 * (t / 29.0).sin();
        let strength = breeze + (1.0 - breeze) * self.overcast.clamp(0.0, 1.0);
        Wind {
            direction,
            strength: strength.clamp(0.0, 1.0),
            travel: self.travel,
            clock: self.wind_clock,
        }
    }

    /// Fait avancer l'air de `dt` secondes au vent du moment.
    fn blow(&mut self, dt: f32) {
        let wind = self.wind();
        let step = Vec2::from_angle(wind.direction) * dt;
        let travel = self.travel + step * (3.0 + 11.0 * wind.strength);
        self.travel = Vec2::new(
            travel.x.rem_euclid(TRAVEL_PERIOD),
            travel.y.rem_euclid(TRAVEL_PERIOD),
        );
        self.wind_clock =
            (self.wind_clock + (1.0 + 1.2 * wind.strength) * dt).rem_euclid(CLOCK_PERIOD);
        // Les nuages ne bouclent pas : leur bruit ne se répète pas.
        self.cloud_drift += step * (0.8 + 3.0 * wind.strength);
    }

    /// La graine de la répartition des nuages.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Le ciel grisonne avec les nuages, et blanchit pendant un éclair.
    pub fn tint_sky(&self, sky: Vec3) -> Vec3 {
        let gray = Vec3::splat(sky.dot(Vec3::new(0.3, 0.59, 0.11)) * 0.55);
        let overcast = sky.lerp(gray, self.overcast * 0.75);
        overcast.lerp(Vec3::splat(0.9), self.flash * 0.6)
    }

    /// Le brouillard se resserre sous la pluie.
    pub fn fog_scale(&self) -> f32 {
        1.0 - 0.4 * self.overcast
    }

    /// Avance d'un pas. Renvoie `true` quand le tonnerre doit se faire entendre.
    #[cfg(test)]
    pub fn update(&mut self, dt: f32, world: &World, player: Vec3) -> bool {
        self.update_sky(dt);
        self.update_visuals(dt, world, player, |_| Vec2::ZERO)
    }

    /// La copie de la fenêtre : elle suit le temps du serveur, et n'en change jamais d'elle-même.
    pub fn follower(seed: u32, sky: Sky, overcast: f32) -> Self {
        let mut weather = Self::new(seed);
        weather.follower = true;
        weather.sky = sky;
        weather.overcast = overcast;
        weather
    }

    /// Le temps qu'il fait au serveur ; la copie y glisse en douceur.
    pub fn follow(&mut self, sky: Sky) {
        self.sky = sky;
    }

    /// Le serveur : le temps change à son heure, le ciel se couvre ou se découvre.
    pub fn update_sky(&mut self, dt: f32) {
        self.time += dt;
        self.timer -= dt;
        if self.timer <= 0.0 && !self.follower {
            self.next_weather();
        }
        let target = self.sky.overcast();
        self.overcast += (target - self.overcast).clamp(-FADE_SPEED * dt, FADE_SPEED * dt);
        self.blow(dt);
    }

    /// La fenêtre : ce qui tombe autour du joueur, les éclairs et le tonnerre (vrai quand il gronde).
    /// `air` : la vitesse horizontale (x, z) de l'air en un point, qui incline et emporte ce qui
    /// tombe.
    pub fn update_visuals(
        &mut self,
        dt: f32,
        world: &World,
        player: Vec3,
        air: impl Fn(Vec3) -> Vec2,
    ) -> bool {
        self.check_in -= dt;
        if self.check_in <= 0.0 {
            self.check_in = 1.0;
            self.precipitation = precipitation_at(world, player.floor().as_ivec3());
        }

        // Les éclairs, seulement dans l'orage.
        self.flash = (self.flash - dt * 3.0).max(0.0);
        let mut thunder = false;
        if self.sky == Sky::Storm && self.overcast > 0.9 {
            self.lightning_in -= dt;
            if self.lightning_in <= 0.0 {
                self.lightning_in = 6.0 + self.random() * 18.0;
                self.flash = 1.0;
                self.thunder_in = Some(0.4 + self.random() * 1.8);
            }
        }
        if let Some(delay) = &mut self.thunder_in {
            *delay -= dt;
            if *delay <= 0.0 {
                self.thunder_in = None;
                thunder = true;
            }
        }

        self.move_drops(dt, world, player, air);
        thunder
    }

    /// Le temps change : du beau temps vers la pluie (parfois l'orage), puis le retour.
    fn next_weather(&mut self) {
        let roll = self.random();
        self.sky = match self.sky {
            Sky::Clear if roll < 0.75 => Sky::Rain,
            Sky::Clear => Sky::Storm,
            Sky::Rain if roll < 0.3 => Sky::Storm,
            Sky::Rain | Sky::Storm => Sky::Clear,
        };
        self.timer = match self.sky {
            Sky::Clear => self.clear_duration(),
            _ => 90.0 + self.random() * 150.0,
        };
    }

    fn move_drops(&mut self, dt: f32, world: &World, player: Vec3, air: impl Fn(Vec3) -> Vec2) {
        let wanted = (MAX_DROPS as f32 * self.amount()) as usize;
        let snow = self.precipitation == Precipitation::Snow;
        let speed = if snow { SNOW_SPEED } else { RAIN_SPEED };
        // Un flocon, léger, ne prend qu'une partie de la vitesse de l'air.
        let grip = if snow { 0.6 } else { 1.0 };
        // Trop de gouttes (la pluie faiblit) : on en retire quelques-unes à chaque pas.
        self.drops
            .truncate(wanted.max(self.drops.len().saturating_sub(40)));
        // Elles naissent au vent du joueur, pour tomber autour de lui.
        let upwind =
            (air(player) * grip * (SKY_OFFSET / speed * 0.5)).clamp_length_max(RADIUS * 0.8);
        while self.drops.len() < wanted {
            let drop = self.new_drop(world, player, upwind, true);
            self.drops.push(drop);
        }
        for i in 0..self.drops.len() {
            let mut drop = self.drops[i];
            let before = column(drop.position);
            let mut push = air(drop.position) * grip;
            if snow {
                push.x += (self.time * 1.3 + i as f32).sin() * 0.6;
                push.y += (self.time * 0.9 + i as f32 * 0.7).cos() * 0.6;
            }
            drop.position += Vec3::new(push.x, -speed, push.y) * dt;
            // Emportée dans une autre colonne : son sol n'est plus le même. Sous un toit ou contre
            // un mur, il est au-dessus d'elle et elle disparaît.
            if column(drop.position) != before {
                let top = player.y + SKY_OFFSET;
                drop.ground = ground_below(world, drop.position.x, drop.position.z, top);
            }
            let aside = Vec2::new(drop.position.x - player.x, drop.position.z - player.z);
            let far = aside.length() > RADIUS * 2.0;
            if drop.position.y <= drop.ground || far || drop.position.y < player.y - 20.0 {
                drop = self.new_drop(world, player, upwind, false);
            }
            self.drops[i] = drop;
        }
        // Moins de précipitations qu'avant : on retire les surplus au fil du temps.
        if self.drops.len() > wanted {
            self.drops.truncate(wanted);
        }
    }

    /// Une nouvelle goutte au-dessus du joueur, décalée contre le vent de `upwind` ; `spread` : à
    /// n'importe quelle hauteur (pour remplir le ciel d'un coup).
    fn new_drop(&mut self, world: &World, player: Vec3, upwind: Vec2, spread: bool) -> Drop {
        let angle = self.random() * std::f32::consts::TAU;
        let distance = self.random().sqrt() * RADIUS;
        let x = player.x + angle.cos() * distance - upwind.x;
        let z = player.z + angle.sin() * distance - upwind.y;
        let top = player.y + SKY_OFFSET;
        let ground = ground_below(world, x, z, top);
        let y = if spread {
            ground.max(player.y - 6.0) + self.random() * (top - ground.max(player.y - 6.0)).max(0.0)
        } else {
            top + self.random() * 4.0
        };
        Drop {
            position: Vec3::new(x, y, z),
            ground,
        }
    }

    /// Les instances des précipitations locales.
    /// Ce qui tombe autour du joueur : la neige (sinon la pluie), et la place de chaque flocon ou goutte.
    pub fn snowing(&self) -> bool {
        self.precipitation == Precipitation::Snow
    }

    pub fn drops(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.drops.iter().map(|d| d.position)
    }
}

/// La colonne de blocs d'un point.
fn column(p: Vec3) -> (i32, i32) {
    (p.x.floor() as i32, p.z.floor() as i32)
}

/// Le dessus du premier bloc plein sous `(x, top, z)`, ou très bas s'il n'y en a pas.
fn ground_below(world: &World, x: f32, z: f32, top: f32) -> f32 {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = top.floor() as i32;
    for y in (start - 48..=start).rev() {
        if world.is_solid(IVec3::new(bx, y, bz)) {
            return y as f32 + 1.0;
        }
    }
    f32::MIN
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_world() -> World {
        World::with_registry(std::sync::Arc::new(crate::test_registry()))
    }

    #[test]
    fn the_wind_rises_with_the_clouds_and_turns_slowly() {
        let mut weather = Weather::new(7);
        let calm = weather.wind();
        assert!((0.1..0.35).contains(&calm.strength), "{calm:?}");
        weather.overcast = 1.0;
        let storm = weather.wind();
        assert!(storm.strength > 0.95, "{storm:?}");
        // Une seconde plus tard, la direction a à peine bougé : pas de saute de vent.
        weather.time += 1.0;
        assert!((weather.wind().direction - storm.direction).abs() < 0.02);
        // Deux mondes n'ont pas le même vent dominant.
        assert_ne!(Weather::new(8).wind().direction, calm.direction);
    }

    #[test]
    fn the_air_moves_smoothly_even_after_hours_and_during_a_weather_change() {
        let mut weather = Weather::new(7);
        weather.follower = true;
        let dt = 1.0 / 60.0;
        // Trois heures de jeu, puis un orage qui se lève.
        for _ in 0..(3 * 3600) {
            weather.update_sky(1.0);
        }
        weather.follow(Sky::Storm);
        let mut before = weather.wind();
        let mut drift = weather.cloud_drift();
        for _ in 0..(20 * 60) {
            weather.update_sky(dt);
            let now = weather.wind();
            // Ni l'horloge ni l'air ne vont plus vite que leur maximum (aux rebouclages près).
            let tick = (now.clock - before.clock).rem_euclid(CLOCK_PERIOD);
            assert!(tick > 0.0 && tick < 2.3 * dt, "horloge : {tick}");
            let step = now.travel - before.travel;
            let wrap =
                |d: f32| (d + TRAVEL_PERIOD * 0.5).rem_euclid(TRAVEL_PERIOD) - TRAVEL_PERIOD * 0.5;
            let step = Vec2::new(wrap(step.x), wrap(step.y)).length();
            assert!(step < 14.1 * dt + 1e-3, "air : {step}");
            assert!(weather.cloud_drift().distance(drift) < 4.0 * dt);
            before = now;
            drift = weather.cloud_drift();
        }
        assert!(before.strength > 0.95);
    }

    #[test]
    fn rain_slants_with_the_wind_and_stays_out_from_under_a_roof() {
        let mut world = empty_world();
        let stone = world.registry().id("core:stone").unwrap();
        // Un toit côté +x, que la pluie poussée vers +x ne doit pas traverser par en dessous.
        for x in 2..24 {
            for z in -24..24 {
                world.set_block(IVec3::new(x, 12, z), stone);
            }
        }
        let mut weather = Weather::new(3);
        weather.sky = Sky::Storm;
        weather.overcast = 1.0;
        let player = Vec3::new(0.5, 8.0, 0.5);
        let gale = |_| Vec2::new(10.0, 0.0);
        for _ in 0..200 {
            weather.update_visuals(0.05, &world, player, gale);
        }
        let drops: Vec<Vec3> = weather.drops().collect();
        assert!(drops.len() > 100);
        let sheltered = drops
            .iter()
            .filter(|p| (2.0..24.0).contains(&p.x) && p.y < 12.0)
            .count();
        assert_eq!(sheltered, 0, "il pleut sous le toit");
    }

    #[test]
    fn the_sky_clouds_over_then_clears_and_storms_flash() {
        let world = empty_world();
        let mut weather = Weather::new(1);
        let player = Vec3::new(0.0, 80.0, 0.0);
        weather.set(Sky::Storm);
        let mut thunder = 0;
        let mut flashed = false;
        for _ in 0..(120 * 20) {
            thunder += weather.update(0.05, &world, player) as u32;
            flashed |= weather.flash > 0.5;
        }
        assert!(weather.overcast > 0.99);
        assert!(
            flashed && thunder > 0,
            "éclairs {flashed}, tonnerre {thunder}"
        );
        assert!(weather.daylight_factor() < 0.6 || weather.flash > 0.0);
        weather.set(Sky::Clear);
        for _ in 0..(30 * 20) {
            weather.update(0.05, &world, player);
        }
        assert!(weather.overcast < 0.01);
        assert_eq!(weather.amount(), 0.0);
    }

    #[test]
    fn rain_falls_only_when_overcast_and_stops_at_a_roof() {
        let mut world = empty_world();
        // Un toit de pierre à y = 90, large.
        let stone = world.registry().clone().id("core:stone").unwrap();
        for x in -20..20 {
            for z in -20..20 {
                world.set_block(IVec3::new(x, 90, z), stone);
            }
        }
        let mut weather = Weather::new(2);
        let player = Vec3::new(0.0, 80.0, 0.0);
        for _ in 0..40 {
            weather.update(0.05, &world, player);
        }
        assert_eq!(weather.drops().count(), 0);
        weather.set(Sky::Rain);
        for _ in 0..(40 * 20) {
            weather.update(0.05, &world, player);
        }
        assert!(weather.amount() > 0.3);
        assert!(!weather.drops.is_empty());
        // Sous le toit : aucune goutte ne passe sous y = 90.
        assert!(weather.drops.iter().all(|d| d.position.y > 89.0));
        assert!(weather.drops().count() > 0);
    }

    #[test]
    fn weather_names_parse() {
        assert_eq!(Sky::parse("orage"), Some(Sky::Storm));
        assert_eq!(Sky::parse("rain"), Some(Sky::Rain));
        assert_eq!(Sky::parse("grêle"), None);
    }
}
