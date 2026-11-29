//! Ce que la fenêtre dessine de la météo (voir `world/weather.rs`, côté simulation) : le ciel
//! nuageux, les gouttes ou les flocons autour du joueur, et le vent du lieu.

use engine_render::{CubeInstance, Wind};
use engine_voxel::{SEA_LEVEL, TerrainGenerator};
use glam::{Vec2, Vec3};

use crate::VoxelGame;
use voxel_sim::world::weather::{RAIN_SPEED, Weather};

/// À partir de cette hauteur au-dessus de la mer le vent forcit, jusqu'à [`HEIGHT_GAIN`] de plus
/// [`HEIGHT_SPAN`] blocs plus haut.
const HEIGHT_FROM: f32 = 20.0;
const HEIGHT_SPAN: f32 = 80.0;
const HEIGHT_GAIN: f32 = 0.35;
/// En deçà de cette distance de l'œil, une goutte barrerait l'écran : elle n'est pas dessinée.
const EYE_CLEARANCE: f32 = 2.0;
/// La vitesse à laquelle le vent rejoint celui du lieu, par seconde.
const EASE: f32 = 0.6;
/// Le temps entre deux regards sur le lieu, en secondes.
const SAMPLE_PERIOD: f32 = 0.25;

/// Le ciel à dessiner : nuages, éclair, dérive.
pub fn sky(weather: &Weather) -> engine_render::Sky {
    engine_render::Sky {
        overcast: weather.overcast,
        flash: weather.flash(),
        time: weather.clock(),
        drift: weather.cloud_drift().to_array(),
        seed: weather.seed(),
        zenith: [0.0; 4],
    }
}

/// Les gouttes (ou les flocons) autour du joueur ; la pluie penche avec le vent.
pub fn instances(weather: &Weather, wind: Wind, eye: Vec3, out: &mut Vec<CubeInstance>) {
    let snow = weather.snowing();
    let clear_of_eye = |p: &Vec3| p.distance_squared(eye) > EYE_CLEARANCE * EYE_CLEARANCE;
    for position in weather.drops().filter(clear_of_eye) {
        out.push(if snow {
            CubeInstance::new(position, Vec3::splat(0.09), Vec3::splat(0.97))
        } else {
            let push = wind.velocity(Vec2::new(position.x, position.z));
            CubeInstance::new(
                position,
                Vec3::new(0.025, 0.55, 0.025),
                Vec3::new(0.55, 0.65, 0.9),
            )
            // Tournée vers où souffle le vent, le bas en avant.
            .with_yaw(push.y.atan2(push.x))
            .with_swing((push.length() / RAIN_SPEED).atan(), 0.0)
        });
    }
}

/// À quel point le lieu est exposé au vent : le biome (une forêt abrite, une crête ou le large non)
/// et l'altitude. La valeur glisse en douceur quand on change d'endroit.
pub struct Exposure {
    now: f32,
    target: f32,
    /// Secondes avant le prochain regard sur le lieu.
    wait: f32,
    started: bool,
}

impl Default for Exposure {
    fn default() -> Self {
        Self {
            now: 1.0,
            target: 1.0,
            wait: 0.0,
            started: false,
        }
    }
}

impl Exposure {
    pub fn follow(&mut self, dt: f32, generator: &TerrainGenerator, eye: Vec3) {
        self.wait -= dt;
        if self.wait <= 0.0 {
            self.wait = SAMPLE_PERIOD;
            let column = generator.column(eye.x.floor() as i32, eye.z.floor() as i32);
            self.target = generator.biome(column.biome).wind * height_factor(eye.y);
        }
        if !self.started {
            self.started = true;
            self.now = self.target;
        }
        self.now += (self.target - self.now) * (1.0 - (-EASE * dt).exp());
    }

    /// Le vent du temps qu'il fait, tel qu'il souffle ici.
    pub fn apply(&self, weather: &Weather) -> Wind {
        let wind = weather.wind();
        Wind {
            direction: wind.direction,
            strength: (wind.strength * self.now).clamp(0.0, 1.0),
            travel: wind.travel,
            clock: wind.clock,
        }
    }
}

fn height_factor(y: f32) -> f32 {
    let up = ((y - SEA_LEVEL as f32 - HEIGHT_FROM) / HEIGHT_SPAN).clamp(0.0, 1.0);
    1.0 + HEIGHT_GAIN * up * up * (3.0 - 2.0 * up)
}

impl VoxelGame {
    /// Le vent à la caméra : celui que voient le shader, les gouttes et les feuilles mortes.
    pub(crate) fn wind(&self) -> Wind {
        self.client.exposure.apply(&self.client.weather)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wind_grows_with_height() {
        assert_eq!(height_factor(10.0), 1.0);
        assert!(height_factor(130.0) > 1.15);
        assert!((height_factor(400.0) - 1.0 - HEIGHT_GAIN).abs() < 1e-6);
    }

    #[test]
    fn the_simulation_and_the_shader_wrap_the_air_at_the_same_distance() {
        assert_eq!(
            voxel_sim::world::weather::TRAVEL_PERIOD,
            engine_render::WIND_PERIOD
        );
    }

    #[test]
    fn a_sheltered_place_calms_the_weather_wind() {
        let weather = Weather::new(4);
        let sheltered = Exposure {
            now: 0.5,
            ..Exposure::default()
        };
        let open = Exposure::default().apply(&weather);
        assert_eq!(sheltered.apply(&weather).strength, open.strength * 0.5);
    }
}
