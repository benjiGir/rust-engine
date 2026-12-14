//! Dessins en coordonnées de bloc (16 unités). Les ferrures suivent les boîtes des modèles.
type Rgb = [u8; 3];
const INK: Rgb = [25, 30, 38];
const IRON: Rgb = [76, 89, 101];
const SILVER: Rgb = [171, 193, 194];
const BRONZE: Rgb = [173, 101, 55];
const GOLD: Rgb = [239, 174, 88];
const TEAL: Rgb = [52, 198, 181];

fn shade(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (v as f32 * k).clamp(0., 255.) as u8)
}
fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)) as u8)
}
fn grain(x: i32, y: i32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    ((v ^ (v >> 15)) & 255) as f32 / 255. - 0.5
}
fn stone(x: f32, y: f32) -> Rgb {
    // Quatre assises de pierres décalées, joints continus sur les bords opposés.
    let row = (y / 4.) as i32;
    let u = (x + [0., 4., 1., 5.][row as usize]) % 16.;
    let cut = [9., 7., 8., 10.][row as usize];
    let (a, w) = if u < cut {
        (u, cut)
    } else {
        (u - cut, 16. - cut)
    };
    let b = y % 4.;
    let id = 2 * row + i32::from(u >= cut);
    let dust = grain((a * 3.) as i32 + id * 31, (b * 3.) as i32);
    let pit = grain((a * 1.6) as i32, (b * 1.6) as i32 + id * 9);
    let low = a.min(b);
    let high = (w - a).min(4. - b);
    let edge = low.min(high) - dust * 0.16;
    let corner = low
        .min(high)
        .min((a.min(w - a) + b.min(4. - b) - 0.44) * 0.66);
    if edge < 0.16 || corner < 0. {
        return shade([35, 39, 44], 1. + pit * 0.24);
    }
    let base = blend([71, 79, 91], [110, 119, 122], 0.48 + grain(id, 72) * 0.93);
    let mut light = 1.09 - b * 0.052 + pit * 0.11 + dust * 0.085;
    if edge < 0.59 || corner < 0.24 {
        light *= if low < high { 1.31 } else { 0.61 }
    }
    if pit < -0.44 && dust < -0.12 {
        light *= 0.69
    }
    let vein = (a - w * 0.39 - b * 0.33 - (b * 4.).sin() * 0.17).abs();
    if id % 3 == 1 && vein < 0.095 && b < 2.1 {
        light *= 0.55
    }
    shade(base, light)
}
struct Face {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    edge: f32,
    r: f32,
}
impl Face {
    fn new(x: f32, y: f32) -> Self {
        let dx = (x - 8.).abs();
        let dy = (y - 8.).abs();
        Self {
            x,
            y,
            dx,
            dy,
            edge: 8. - dx.max(dy),
            r: dx.hypot(dy),
        }
    }
    fn rim(&self, c: Rgb) -> Rgb {
        shade(c, if self.x + self.y < 16. { 1.23 } else { 0.68 })
    }
    fn rivet(&self, at: f32) -> Option<Rgb> {
        let u = self.dx - at;
        let v = self.dy - at;
        let d = u.hypot(v);
        if d < 0.64 {
            Some(if d > 0.48 {
                INK
            } else if (self.x - 8.).signum() * u + (self.y - 8.).signum() * v < 0. {
                GOLD
            } else {
                BRONZE
            })
        } else {
            None
        }
    }
    fn frame(&self) -> Rgb {
        if let Some(c) = self.rivet(6.5) {
            return c;
        }
        match self.edge {
            e if e < 0.29 => INK,
            e if e < 0.62 => self.rim(IRON),
            e if e < 1.97 => shade(IRON, 0.78),
            e if e < 2.27 => INK,
            e if e < 2.58 => self.rim(BRONZE),
            _ => [42, 50, 59],
        }
    }
    fn cage(&self, boss: bool) -> Rgb {
        let (x, y) = (self.dx, self.dy);
        let glow = if boss { [255, 92, 42] } else { TEAL };
        let trim = if boss { GOLD } else { [123, 163, 148] };
        if self.edge < 2.6 {
            if self.edge > 1. && self.edge < 1.38 && x.min(y) < 5. {
                return trim;
            }
            if x.min(y) > 4.8 && self.rivet(6.5).is_none() {
                return self.rim(BRONZE);
            }
            return self.frame();
        }
        let d = if boss {
            x.max(y) + 0.48 * x.min(y)
        } else {
            x + y * 0.83
        };
        if d < 2.85 {
            if d > 2.42 {
                return self.rim(trim);
            }
            if d > 2.1 {
                return INK;
            }
            if d < 0.82 {
                return [255, 246, 193];
            }
            return shade(
                glow,
                if self.x < 8. && self.y < 8. {
                    1.35
                } else if self.y < 8. {
                    1.02
                } else if self.x < 8. {
                    0.77
                } else {
                    0.54
                },
            );
        }
        if (self.x - 7.5).abs() < 0.57 || (self.y - 7.5).abs() < 0.57 {
            return if self.r < 4.2 {
                self.rim(BRONZE)
            } else {
                self.rim(IRON)
            };
        }
        if (x + y - 6.3).abs() < 0.36 && x.min(y) > 1.6 {
            return trim;
        }
        blend(INK, glow, 0.5 * (1. - (d - 2.85) / 2.3))
    }
    fn spikes(&self) -> Rgb {
        let a = self.dx - 3.5;
        let b = self.dy - 3.5;
        let d = a.abs().max(b.abs()) + 0.38 * a.abs().min(b.abs());
        if d < 0.59 {
            return [232, 237, 221];
        }
        if d < 1.55 {
            return shade(
                SILVER,
                if a.abs() > b.abs() {
                    0.72
                } else if b < 0. {
                    1.17
                } else {
                    0.47
                },
            );
        }
        if d < 1.86 {
            return INK;
        }
        if d < 2.24 {
            return self.rim(BRONZE);
        }
        if self.edge < 2.5 {
            return self.frame();
        }
        if self.dx.min(self.dy) < 0.24 {
            return INK;
        }
        if self.dx + self.dy < 1.48 {
            return GOLD;
        }
        self.rim([57, 65, 73])
    }
    fn weathered_stone(&self) -> Rgb {
        // Deux cassures anguleuses qui se rejoignent sous le chanfrein.
        let (x, y) = (self.x, self.y);
        let vein = [
            (0., 4.1),
            (2.3, 5.),
            (3.2, 4.7),
            (6.1, 7.2),
            (7.3, 6.8),
            (9.1, 8.5),
            (10.2, 8.1),
            (12.8, 10.3),
            (16., 10.8),
        ];
        let mut d = 16.;
        for pair in vein.windows(2) {
            let [(a, u), (b, v)] = [pair[0], pair[1]];
            if y >= a && y < b {
                d = (x - u - (v - u) * (y - a) / (b - a)).abs();
                break;
            }
        }
        if (3.5..9.).contains(&y) {
            d = d.min(
                (x - 8.5 - (9. - y) * 0.63 - 0.8 * ((y - 6.).abs() - 3.)).abs() + 0.03 * (9. - y),
            );
        }
        if self.edge < 0.44 {
            return self.rim(IRON);
        }
        if self.edge < 0.79 {
            return self.rim([127, 131, 129]);
        }
        let fleck = grain((x * 1.6) as i32, (y * 1.6) as i32);
        if d < 0.13 + fleck * 0.08 {
            return INK;
        }
        if d < 0.26 {
            return [151, 148, 128];
        }
        shade(
            [109, 111, 113],
            1.09 - y * 0.012 + grain((x * 0.65) as i32, (y * 0.65) as i32) * 0.12 + fleck * 0.095,
        )
    }
    fn portal(&self, hot: bool) -> Rgb {
        let (dark, glow) = if hot {
            ([68, 23, 27], [255, 134, 37])
        } else {
            ([19, 37, 77], [62, 192, 226])
        };
        if self.dx > 6. || self.y < 2. {
            if self.rivet(6.5).is_some() {
                return GOLD;
            }
            if (self.dx - 6.35).abs() < 0.19 || (self.y - 1.6).abs() < 0.21 {
                return glow;
            }
            return self.rim(if self.edge < 0.44 { INK } else { BRONZE });
        }
        let angle = (self.y - 8.).atan2(self.x - 8.);
        let rim = self.dx.max(self.dy) + 0.41 * self.dx.min(self.dy);
        if (rim - 5.22).abs() < 0.12 || ((rim - 4.81).abs() < 0.19 && (angle * 16.).cos() > 0.06) {
            return self.rim(GOLD);
        }
        if rim > 5.38 {
            return blend(INK, dark, 0.65);
        }
        if (self.dx + self.dy - 1.42).abs() < 0.19 {
            return [255, 238, 167];
        }
        let vortex = (self.r * 2. - angle * 3. + (self.y * 1.67).sin() * 0.32).cos();
        let band = 0.16 + (vortex + 1.) * 0.23 + 0.43 * (1. - self.r / 7.).max(0.);
        let c = blend(dark, glow, (band * 9.).floor() / 9.);
        blend(c, [255, 246, 198], (band - 0.8) * 4. + (1. - self.r) * 0.55)
    }
    fn machine(&self, name: &str) -> Rgb {
        if self.edge < 2.6 {
            return self.frame();
        }
        let (x, y) = (self.dx, self.dy);
        let ring = (self.r - 4.).abs();
        match name {
            "drill_top" => {
                if ring < 0.55 {
                    return self.rim(SILVER);
                }
                if ring < 0.88 {
                    return INK;
                }
                if self.r < 1.3 {
                    return self.rim(IRON);
                }
                if self.r < 3.36 {
                    let theta = (self.y - 8.).atan2(self.x - 8.);
                    return shade(IRON, 1. + 0.56 * (theta * 6. + self.r * 2.7).sin());
                }
                if (x - y).abs() < 0.54 {
                    return BRONZE;
                }
            }
            "drill_side" => {
                if self.y < 5. && x < 4.3 {
                    return if self.y < 3.12 { GOLD } else { BRONZE };
                }
                if x < 3.85 - (self.y - 5.) * 0.41 {
                    return shade(
                        SILVER,
                        0.38 + 0.75 * (self.y + self.x * 0.41).rem_euclid(2.) / 2.,
                    );
                }
            }
            "sorter_top" => {
                let lane = (self.x - 2.).rem_euclid(4.);
                if x > 4.96 || y > 4.7 {
                    return INK;
                }
                if lane < 0.35 || lane > 3.65 {
                    return self.rim(IRON);
                }
                let chevron = (self.y - (lane - 2.).abs() * 0.72).rem_euclid(3.33);
                if chevron < 1.03 {
                    return [TEAL, GOLD, SILVER][((self.x - 2.) / 4.) as usize];
                }
                return [32, 40, 47];
            }
            "sorter_side" => {
                if self.y < 5. && x < 4.3 {
                    return if self.y < 3.17 { GOLD } else { BRONZE };
                }
                for i in 0..3 {
                    let t = self.y - 6.4 - 2.52 * i as f32;
                    if t.abs() < 1.03 && x < 4.35 {
                        return if t.abs() < 0.53 && (self.x - 5. - i as f32 * 2.).abs() < 1.44 {
                            [TEAL, GOLD, SILVER][i]
                        } else {
                            INK
                        };
                    }
                }
            }
            "harvester_top" => {
                if y > 4.56 || x > 4.6 {
                    return INK;
                }
                if y > 3.74 {
                    return self.rim(BRONZE);
                }
                let roller = (self.x - 3.5).rem_euclid(3.);
                if roller > 2.65 {
                    return INK;
                }
                if (self.y + roller * 0.74).rem_euclid(2.14) < 0.42 {
                    return SILVER;
                }
                return shade([108, 137, 69], 0.7 + 0.55 * (roller * 1.21).sin());
            }
            "harvester_side" | "breaker" => {
                if y < 3.8 {
                    let tooth = (self.x - 3.).rem_euclid(2.);
                    if y > 1.1 + tooth * 0.73 {
                        return if tooth < 1. { SILVER } else { IRON };
                    }
                    return INK;
                }
                return if name == "breaker" {
                    BRONZE
                } else {
                    [103, 135, 68]
                };
            }
            "rune_table" => {
                if ring < 0.21 || (self.r - 5.).abs() < 0.17 {
                    return GOLD;
                }
                if (x + y - 3.1).abs() < 0.31 || x + y < 1.2 {
                    return TEAL;
                }
                if x.min(y) < 0.26 && self.r > 2.8 {
                    return GOLD;
                }
                return blend([22, 32, 55], [42, 91, 100], 1. - self.r / 5.);
            }
            "power_lamp" | "power_lamp_on" => {
                let lit = name.ends_with("_on");
                if x + y > 7.7 {
                    return BRONZE;
                }
                if x.min(y) < 0.24 {
                    return self.rim(IRON);
                }
                return blend(
                    if lit { [219, 114, 36] } else { [60, 58, 51] },
                    if lit { [255, 252, 174] } else { [159, 126, 77] },
                    1.24 - self.r / 5.8,
                );
            }
            _ => unreachable!(),
        }
        [43, 53, 60]
    }
}
fn cavern(f: &Face, name: &str) -> Rgb {
    let (x, y) = (f.x, f.y);
    let tau = std::f32::consts::TAU;
    let (u, v) = (tau * x / 16., tau * y / 16.);
    let warp = (2. * u + v.sin()).sin() + (3. * v - u).sin() * 0.54;
    match name {
        "glow_moss" => {
            let a = (4. * u + warp).sin() * (5. * v + warp).cos();
            let b = (9. * u - 2. * v).cos() * (8. * v + warp).sin();
            let base = blend(
                [23, 55, 49],
                [69, 131, 82],
                0.48 + 0.29 * a + 0.18 * b + warp * 0.12,
            );
            blend(base, [135, 255, 207], (a + 0.54 * b - 0.64) * 3.)
        }
        "mycelium_top" | "mycelium_side" => {
            let depth = 3. + (3. * u).sin() + 0.42 * (8. * u).sin();
            if name == "mycelium_side" && y > depth {
                return shade(
                    [88, 85, 87],
                    if y - depth < 0.44 {
                        0.61
                    } else {
                        1. + warp * 0.066 + grain(x as i32, y as i32) * 0.16
                    },
                );
            }
            let strand = (4. * u + warp * 2.).sin() * (v * 3. - warp).sin();
            blend(
                shade([92, 78, 79], 1. + 0.08 * warp),
                [182, 158, 126],
                (0.17 - strand.abs()) * 4.,
            )
        }
        "mushroom_stem" => {
            let fiber = (11. * u + 0.6 * v.sin()).cos();
            shade(
                [213, 192, 153],
                1. + 0.06 * fiber
                    + 0.05 * (4. * u + v.cos()).sin()
                    + 0.035 * (21. * u + warp).cos(),
            )
        }
        "mushroom_cap" => {
            for (a, b, r) in [
                (3., 4., 1.64),
                (12., 3., 1.14),
                (8., 9., 1.72),
                (14., 12., 1.28),
                (2., 13., 0.87),
            ] {
                let d = (x - a).hypot(y - b) + 0.13 * warp;
                if d < r {
                    return shade([242, 211, 157], 1. - 0.09 * (y - b));
                }
                if d < r + 0.22 {
                    return [107, 41, 31];
                }
            }
            shade([163, 53, 33], 1. + 0.088 * warp)
        }
        _ => unreachable!(),
    }
}
pub const BLOCKS: &[(&str, &[&str])] = &[
    (
        "donjons",
        &["crypt_brick", "boss_spawner", "spawner", "spike_trap"],
    ),
    ("fonderie", &["gate", "return_gate"]),
    (
        "entrepot",
        &[
            "drill_top",
            "drill_side",
            "harvester_top",
            "harvester_side",
            "sorter_top",
            "sorter_side",
        ],
    ),
    ("example", &["ruby", "breaker"]),
    ("magie", &["rune_table"]),
    (
        "core",
        &[
            "power_lamp",
            "power_lamp_on",
            "glow_moss",
            "mycelium_top",
            "mycelium_side",
            "mushroom_stem",
            "mushroom_cap",
        ],
    ),
];
pub fn draw(ns: &str, kind: &str, name: &str, side: usize) -> Option<Vec<[u8; 4]>> {
    if kind == "items" && ns == "donjons" && name == "warden_sigil" {
        return crate::magic_items::draw(name, side);
    }
    if kind != "textures"
        || !(ns == "donjons" && matches!(name, "mob_warden_stone" | "mob_warden_plate")
            || BLOCKS
                .iter()
                .any(|&(n, names)| n == ns && names.contains(&name)))
    {
        return None;
    }
    let mut out = Vec::with_capacity(side * side);
    for j in 0..side {
        for i in 0..side {
            let step = 16. / side as f32;
            let (x, y) = ((i as f32 + 0.5) * step, (j as f32 + 0.5) * step);
            let f = Face::new(x, y);
            let color = match name {
                "crypt_brick" => stone(x, y),
                "spawner" | "boss_spawner" => f.cage(name == "boss_spawner"),
                "spike_trap" => f.spikes(),
                "gate" | "return_gate" => f.portal(name == "gate"),
                "mob_warden_stone" => f.weathered_stone(),
                "mob_warden_plate" => {
                    if f.edge < 0.44 {
                        INK
                    } else if f.edge < 1.17 {
                        f.rim(BRONZE)
                    } else if let Some(c) = f.rivet(5.8) {
                        c
                    } else if f.dx + f.dy > 10.2 {
                        f.rim(IRON)
                    } else {
                        shade([61, 68, 78], 1.22 - y * 0.028)
                    }
                }
                "ruby" => {
                    let a = f.dx.max(f.dy);
                    let b = f.dx.min(f.dy);
                    let cut = a + 0.42 * b;
                    if cut > 7.72 {
                        [68, 8, 24]
                    } else if cut < 3.41 {
                        shade([207, 29, 60], 1.16 - 0.019 * y)
                    } else if (x + y - 6.).abs() < 0.33 {
                        [255, 199, 164]
                    } else {
                        let facet = if b < 0.41 * a {
                            if f.dx > f.dy { x < 8. } else { y < 8. }
                        } else {
                            x + y < 16.
                        };
                        let gain = if facet { 1.16 } else { 0.61 };
                        shade(
                            [185, 28, 54],
                            gain + if b < 0.41 * a { 0.09 } else { -0.09 } + 0.031 * (7. - cut),
                        )
                    }
                }
                "mushroom_cap" | "mushroom_stem" | "glow_moss" | "mycelium_side"
                | "mycelium_top" => cavern(&f, name),
                _ => f.machine(name),
            };
            let fine = grain(i as i32, j as i32);
            let wear = grain((x * 2.) as i32, (y * 2.) as i32);
            let [r, g, b] = shade(color, 1. + 0.065 * fine + 0.054 * wear);
            out.push([r, g, b, 255]);
        }
    }
    Some(out)
}
