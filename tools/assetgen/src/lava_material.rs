//! Matière CPU commune aux textures et à la planche de contrôle.
//! Une version fixe de la matière, pour la texture du bloc ; la lave du monde vient de
//! engine_render/src/lava.wgsl.
use std::f32::consts::TAU;

pub struct Sample {
    pub color: [f32; 3],
    pub crust: f32,
    pub slope: [f32; 2],
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn hash(x: i32, y: i32, period: i32) -> f32 {
    let (x, y) = if period > 0 {
        (x.rem_euclid(period), y.rem_euclid(period))
    } else {
        (x, y)
    };
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h & 65535) as f32 / 65535.
}
fn noise(p: [f32; 2], period: i32) -> f32 {
    let x = p[0].floor() as i32;
    let y = p[1].floor() as i32;
    let u = smooth(0., 1., p[0] - p[0].floor());
    let v = smooth(0., 1., p[1] - p[1].floor());
    let a = hash(x, y, period);
    let b = hash(x + 1, y, period);
    let c = hash(x, y + 1, period);
    let d = hash(x + 1, y + 1, period);
    (a + (b - a) * u) * (1. - v) + (c + (d - c) * u) * v
}
fn fbm(p: [f32; 2], period: i32) -> f32 {
    0.57 * noise(p, period)
        + 0.28 * noise([p[0] * 2. + 17., p[1] * 2. + 9.], period * 2)
        + 0.15 * noise([p[0] * 4. + 37., p[1] * 4. + 13.], period * 4)
}

/// `period=4` : une tuile périodique de quatre unités ; `0` : le champ du monde.
pub fn sample(p: [f32; 2], time: f32, footprint: f32, period: i32) -> Sample {
    let p = [p[0] + time * 0.026, p[1] - time * 0.018];
    let slow = [p[0] * 0.5, p[1] * 0.5];
    let warp = [
        fbm(slow, period / 2),
        fbm([slow[0] + 19., slow[1] + 7.], period / 2),
    ];
    let q = [p[0] + (warp[0] - 0.5) * 3.4, p[1] + (warp[1] - 0.5) * 3.4];
    let broad = fbm([q[0] * 0.5, q[1] * 0.5], period / 2);
    let eddy = [
        fbm([q[0] * 1.5, q[1] * 1.5], period * 3 / 2),
        fbm([q[0] * 1.5 + 11., q[1] * 1.5 + 3.], period * 3 / 2),
    ];
    let r = [q[0] + (eddy[0] - 0.5) * 1.3, q[1] + (eddy[1] - 0.5) * 1.3];
    let detail = fbm([r[0] * 4., r[1] * 4.], period * 4);
    let phase = TAU * (r[1] * 0.75 + r[0] * 0.25) + broad * 5. + (detail - 0.5) * 2.;
    let fold = 0.5 + 0.5 * phase.sin();
    let fine = 1. - smooth(0.025, 0.16, footprint);
    let skin = eddy[0] * 0.58 + detail * 0.42 + (1. - fold) * 0.08;
    let crust = smooth(0.49, 0.62, skin);
    let heat = (0.30 + 0.35 * fold + 0.40 * (1. - eddy[0]) + 0.12 * detail).clamp(0., 1.);
    let hot = mix(
        mix(
            [0.42, 0.018, 0.001],
            [1., 0.13, 0.004],
            smooth(0.35, 0.72, heat),
        ),
        [1., 0.52, 0.055],
        smooth(0.77, 0.98, heat),
    );
    let grain = noise([r[0] * 19., r[1] * 19.], period * 19);
    let cooled = mix([0.016, 0.017, 0.018], [0.072, 0.047, 0.032], detail);
    let mut color = mix(hot, cooled, crust * 0.98);
    let pulse = 0.96 + 0.04 * (time * 0.55 + broad * 8.).sin();
    for channel in &mut color {
        *channel *= pulse * (0.88 + 0.18 * detail + 0.12 * (grain - 0.5) * fine);
    }
    let slope = [
        (noise([q[0] * 5. + 0.08, q[1] * 5.], period * 5)
            - noise([q[0] * 5. - 0.08, q[1] * 5.], period * 5))
            * 0.65,
        (noise([q[0] * 5., q[1] * 5. + 0.08], period * 5)
            - noise([q[0] * 5., q[1] * 5. - 0.08], period * 5))
            * 0.65
            + phase.cos() * 0.12,
    ];
    Sample {
        color,
        crust,
        slope,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_material_wraps_at_the_texture_edges() {
        for time in [0., 1.3, 7.2] {
            for i in 0..64 {
                let a = i as f32 / 16.;
                for (p, q) in [([0., a], [4., a]), ([a, 0.], [a, 4.])] {
                    let left = sample(p, time, 1. / 64., 4);
                    let right = sample(q, time, 1. / 64., 4);
                    for c in 0..3 {
                        assert!((left.color[c] - right.color[c]).abs() < 0.0003);
                    }
                    assert!((left.crust - right.crust).abs() < 0.0003);
                }
            }
        }
    }

    #[test]
    fn the_molten_mass_has_cool_fragments_and_advects_with_time() {
        let (mut cooled, mut molten, mut change) = (0, 0, 0.);
        for y in 0..32 {
            for x in 0..32 {
                let p = [x as f32 / 8., y as f32 / 8.];
                let a = sample(p, 0., 0.01, 0);
                let b = sample(p, 3., 0.01, 0);
                cooled += usize::from(a.crust > 0.75);
                molten += usize::from(a.crust < 0.25);
                change += (a.color[1] - b.color[1]).abs();
                assert!(
                    a.color
                        .iter()
                        .all(|v| v.is_finite() && *v >= 0. && *v < 1.2)
                );
            }
        }
        assert!(
            cooled > 40 && molten > 200,
            "croûtes={cooled}, fondu={molten}"
        );
        assert!(change / 1024. > 0.01);
    }
}
