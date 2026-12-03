//! Mécanique : dessins natifs et faces dédiées, à partir de matières originales.
//! L'atlas source a été créé pour ce projet ; aucun pixel de Create n'est utilisé.
use std::{io::Cursor, sync::LazyLock};
type Pixel = [u8; 4];

pub const BLOCKS: &[&str] = &[
    "shaft",
    "gear",
    "large_gear",
    "gearbox",
    "clutch",
    "clutch_off",
    "reverser",
    "reverser_on",
    "belt",
    "crank",
    "water_wheel",
    "press",
    "millstone",
    "saw",
    "basin",
    "mixer",
    "hearth",
    "hearth_lit",
    "tube",
    "funnel",
    "chute",
    "depot",
    "fan",
    "crusher",
    "drill",
    "tree_saw",
    "harvester",
    "hand",
    "pump",
    "steam_engine",
    "piston",
    "piston_rod",
    "piston_head",
    "bearing",
    "hinge",
    "hinge_open",
    "windmill",
    "sail",
    "gantry_beam",
    "gantry_carriage",
    "cart_assembler",
    "station",
    "semaphore",
    "packer",
    "unpacker",
    "stockkeeper",
    "order_desk",
    "drawing_table",
    "builder",
    "builder_panel",
    "track_switch",
    "track_coupler",
    "track_uncoupler",
    "boiler",
    "handcar",
    "conductor",
    "track_tie",
    "track_rail",
    "bogie",
    "bogie_wheel",
    "railyard",
    "train_controls",
    "halt",
    "signal",
    "signal_stop",
    "dock_loader",
    "dock_unloader",
    "whistle",
    "chimney",
    "buffer_stop",
    "buffer",
    "sliding_door",
    "applicator",
    "speed_controller",
    "programmer",
    "programmer_forward",
    "programmer_backward",
    "assembler",
    "arm",
];
const EXTRA_FACES: &[&str] = &[
    "boiler_firebox",
    "conductor_face",
    "track_mono_rail",
    "track_mono_support",
    "track_phantom_rail",
    "track_phantom_tie",
    "track_wide_rail",
    "track_wide_tie",
];

pub const FRONTS: &[&str] = &[
    "gearbox",
    "clutch",
    "clutch_off",
    "reverser",
    "reverser_on",
    "press",
    "saw",
    "mixer",
    "hearth",
    "hearth_lit",
    "fan",
    "crusher",
];
pub const ITEMS: &[&str] = &[
    "wrench",
    "call_whistle",
    "iron_plate",
    "copper_plate",
    "tinplate",
    "iron_grit",
    "copper_grit",
    "tin_grit",
    "peg",
    "nickel_silver",
    "nickel_silver_plate",
    "mechanism_blank",
    "mechanism_pressed",
    "mechanism_fitted",
    "precision_mechanism",
    "route",
    "parcel",
    "template",
    "drawbar",
    "timetable",
];
pub fn texture_names() -> Vec<String> {
    BLOCKS
        .iter()
        .flat_map(|n| [n.to_string(), format!("{n}_top")])
        .chain(EXTRA_FACES.iter().map(|name| (*name).to_owned()))
        .collect()
}

struct Atlas {
    width: usize,
    height: usize,
    data: Vec<Pixel>,
}
static ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    let mut decoder = png::Decoder::new(Cursor::new(include_bytes!(
        "../art/mecanique-materials.png"
    )));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("atlas original de Mécanique");
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let channels = if info.color_type == png::ColorType::Rgba {
        4
    } else {
        3
    };
    assert!(matches!(
        info.color_type,
        png::ColorType::Rgba | png::ColorType::Rgb
    ));
    let data = bytes[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|p| [p[0], p[1], p[2], 255])
        .collect();
    Atlas {
        width: info.width as usize,
        height: info.height as usize,
        data,
    }
});
#[derive(Clone, Copy)]
pub(crate) enum Mat {
    Iron,
    Steel,
    Copper,
    Wood,
    Belt,
    Stone,
    Black,
    Hot,
    Signal,
    Linen,
    Enamel,
    Brass,
    Oxide,
    CastIron,
    Uniform,
    Skin,
    Alloy,
    /// Les deux feux d'un signal.
    Green,
    Red,
}
fn material(mat: Mat, x: f32, y: f32, side: usize, shade: f32) -> Pixel {
    if matches!(
        mat,
        Mat::Black | Mat::Hot | Mat::Signal | Mat::Green | Mat::Red
    ) {
        let c = match mat {
            Mat::Black => [20., 26., 27.],
            Mat::Hot => [255., 127., 27.],
            Mat::Green => [92., 214., 96.],
            Mat::Red => [226., 56., 42.],
            _ => [222., 175., 72.],
        };
        return [
            (c[0] * shade).min(255.) as u8,
            (c[1] * shade).min(255.) as u8,
            (c[2] * shade).min(255.) as u8,
            255,
        ];
    }
    let atlas = &*ATLAS;
    let (col, row) = match mat {
        Mat::Copper => (1, 0),
        Mat::Wood => (0, 1),
        Mat::Belt | Mat::Linen => (1, 1),
        _ => (0, 0),
    };
    let (w, h) = (atlas.width / 2, atlas.height / 2);
    let samples = ((w / side) / 2).clamp(1, 8);
    let mut sum = [0.; 3];
    for sy in 0..samples {
        for sx in 0..samples {
            let u = (x / 16. + (sx as f32 + 0.5) / samples as f32 / side as f32).rem_euclid(1.);
            let v = (y / 16. + (sy as f32 + 0.5) / samples as f32 / side as f32).rem_euclid(1.);
            let p = atlas.data[(col * w + (u * w as f32) as usize).min(atlas.width - 1)
                + (row * h + (v * h as f32) as usize).min(atlas.height - 1) * atlas.width];
            for c in 0..3 {
                sum[c] += p[c] as f32 / (samples * samples) as f32;
            }
        }
    }
    let rgb = match mat {
        Mat::Iron => [sum[0] * 0.8 + 85., sum[1] * 0.75 + 84., sum[2] * 0.7 + 82.],
        Mat::Steel => [sum[0] * 1.05 + 14., sum[1] + 12., sum[2] * 0.95 + 12.],
        Mat::Copper => [sum[0] * 0.95 + 14., sum[1] * 1.12 + 12., sum[2] * 0.9 + 7.],
        Mat::Enamel => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [22. + g * 0.45, 54. + g * 0.49, 73. + g * 0.54]
        }
        Mat::Brass => [
            sum[0] * 0.68 + 113.,
            sum[1] * 0.65 + 84.,
            sum[2] * 0.45 + 36.,
        ],
        Mat::Oxide => [
            sum[0] * 0.58 + 104.,
            sum[1] * 0.40 + 29.,
            sum[2] * 0.33 + 25.,
        ],
        Mat::CastIron => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [38. + g * 0.26, 43. + g * 0.27, 46. + g * 0.28]
        }
        Mat::Uniform => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [22. + g * 0.21, 32. + g * 0.30, 52. + g * 0.40]
        }
        Mat::Skin => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [143. + g * 0.51, 91. + g * 0.48, 62. + g * 0.42]
        }
        Mat::Wood => [sum[0] * 0.82, sum[1] * 0.95 + 6., sum[2] * 1.05 + 7.],
        Mat::Stone => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [g + 79., g + 76., g + 67.]
        }
        Mat::Belt => sum.map(|v| v * 0.8),
        Mat::Linen => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [164. + g * 0.6, 151. + g * 0.6, 117. + g * 0.55]
        }
        Mat::Alloy => [
            sum[0] * 0.7 + 117.,
            sum[1] * 0.65 + 103.,
            sum[2] * 0.6 + 71.,
        ],
        _ => unreachable!(),
    };
    let rgb = rgb.map(|v| (v * shade).clamp(0., 255.) as u8);
    [rgb[0], rgb[1], rgb[2], 255]
}
pub(crate) struct Canvas {
    side: usize,
    pub(crate) pixels: Vec<Pixel>,
}
impl Canvas {
    pub(crate) fn new(side: usize, mat: Mat) -> Self {
        let mut c = Self {
            side,
            pixels: vec![[0; 4]; side * side],
        };
        c.rect([0., 0., 16., 16.], mat, 1.);
        c
    }
    pub(crate) fn transparent(side: usize) -> Self {
        Self {
            side,
            pixels: vec![[0; 4]; side * side],
        }
    }
    pub(crate) fn paint(&mut self, mat: Mat, shade: f32, inside: impl Fn(f32, f32) -> bool) {
        for y in 0..self.side {
            for x in 0..self.side {
                let u = (x as f32 + 0.5) * 16. / self.side as f32;
                let v = (y as f32 + 0.5) * 16. / self.side as f32;
                if inside(u, v) {
                    self.pixels[x + y * self.side] = material(mat, u, v, self.side, shade);
                }
            }
        }
    }
    pub(crate) fn rect(&mut self, r: [f32; 4], mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
        });
    }
    pub(crate) fn disk(&mut self, x: f32, y: f32, r: f32, mat: Mat, s: f32) {
        self.paint(mat, s, |u, v| (u - x).hypot(v - y) <= r);
    }
    pub(crate) fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            let t =
                (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0., 1.);
            (x - a.0 - dx * t).hypot(y - a.1 - dy * t) <= width * 0.5
        });
    }
    pub(crate) fn panel(&mut self, r: [f32; 4], mat: Mat) {
        self.rect(r, Mat::Black, 1.);
        self.rect([r[0] + 0.4, r[1] + 0.4, r[2] - 0.8, r[3] - 0.8], mat, 1.);
        self.rect([r[0] + 0.4, r[1] + 0.4, r[2] - 0.8, 0.35], mat, 1.35);
        self.rect([r[0] + 0.4, r[1] + 0.4, 0.35, r[3] - 0.8], mat, 1.18);
        self.rect([r[0] + 0.4, r[1] + r[3] - 0.7, r[2] - 0.8, 0.3], mat, 0.6);
    }
    pub(crate) fn bolt(&mut self, x: f32, y: f32) {
        self.disk(x, y, 0.55, Mat::Black, 1.);
        self.disk(x - 0.08, y - 0.10, 0.37, Mat::Iron, 1.20);
        if self.side >= 32 {
            self.line(
                (x - 0.18, y + 0.12),
                (x + 0.16, y - 0.16),
                0.14,
                Mat::Steel,
                0.65,
            );
        }
    }
    fn frame(&mut self, mat: Mat) {
        for r in [
            [0., 0., 16., 1.5],
            [0., 14.5, 16., 1.5],
            [0., 1.5, 1.5, 13.],
            [14.5, 1.5, 1.5, 13.],
        ] {
            self.panel(r, mat);
        }
        for (x, y) in [(0.8, 0.8), (15.2, 0.8), (0.8, 15.2), (15.2, 15.2)] {
            self.bolt(x, y);
        }
    }
    fn spokes(&mut self, mat: Mat, count: usize) {
        for i in 0..count {
            let a = i as f32 * std::f32::consts::TAU / count as f32;
            self.line(
                (8. + a.cos() * 2., 8. + a.sin() * 2.),
                (8. + a.cos() * 5.8, 8. + a.sin() * 5.8),
                0.9,
                mat,
                0.85,
            );
        }
    }
    fn hub(&mut self) {
        self.disk(8., 8., 2.15, Mat::Black, 1.);
        self.disk(8., 8., 1.8, Mat::Iron, 1.15);
        self.disk(8., 8., 0.8, Mat::Steel, 0.85);
        self.rect([7.75, 6.5, 0.5, 1.5], Mat::Black, 0.8);
    }
    pub(crate) fn polygon(&mut self, pts: &[(f32, f32)], mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[j]);
                if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
                j = i;
            }
            inside
        });
    }
}
fn surface(kind: &str, face: &str, side: usize) -> Vec<Pixel> {
    use Mat::*;
    let top = face == "top";
    let front = !top && FRONTS.contains(&kind);
    let base = match kind {
        "gear" | "large_gear" | "water_wheel" => Wood,
        "belt" => Belt,
        "millstone" => Stone,
        "basin" | "chute" | "shaft" | "saw" => Iron,
        "funnel" | "tube" => Copper,
        "depot" | "piston_head" | "packer" | "unpacker" | "stockkeeper" | "order_desk"
        | "drawing_table" | "track_tie" => Wood,
        "track_rail" | "bogie_wheel" => Iron,
        "sail" => Linen,
        "piston_rod" | "gantry_beam" => Iron,
        "steam_engine" | "pump" => Copper,
        _ => Steel,
    };
    let mut c = Canvas::new(side, base);
    match kind {
        "shaft" => {
            if top {
                c.rect([5., 5., 6., 6.], Steel, 0.75);
                c.rect([6., 6., 4., 4.], Iron, 1.35);
                c.rect([7.4, 6., 0.6, 4.], Steel, 0.9);
            } else {
                c.rect([6., 0., 4., 16.], Iron, 1.15);
                c.rect([6., 0., 0.5, 16.], Steel, 0.8);
                c.rect([9.2, 0., 0.8, 16.], Steel, 0.6);
                for y in [1.5, 13.5] {
                    c.panel([5., y, 6., 1.], Steel);
                }
                c.line((7., 3.), (7., 11.), 0.2, Iron, 1.5);
            }
        }
        "gear" | "large_gear" => {
            if top {
                c.disk(8., 8., 8.4, Iron, 0.88);
                c.disk(8., 8., 6.95, Copper, 1.22);
                c.disk(8., 8., 6.0, Wood, 1.08);
                if kind == "large_gear" {
                    c.spokes(Iron, 4);
                }
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let radius = if kind == "large_gear" { 6.15 } else { 3.8 };
                    c.bolt(8. + a.cos() * radius, 8. + a.sin() * radius);
                }
                c.hub();
            } else {
                for y in [6., 9.2] {
                    c.rect([0., y, 16., 0.7], Copper, 0.95);
                }
                c.rect([6., 0., 4., 6.], Iron, 1.1);
                c.rect([6., 10., 4., 6.], Iron, 1.1);
            }
        }
        "water_wheel" => {
            if top {
                c.disk(8., 8., 8.4, Wood, 0.94);
                c.disk(8., 8., 7.2, Iron, 0.88);
                c.disk(8., 8., 6.75, Copper, 1.1);
                c.disk(8., 8., 6.15, Wood, 1.16);
                c.spokes(Wood, 12);
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::TAU / 12.;
                    c.bolt(8. + a.cos() * 6.65, 8. + a.sin() * 6.65);
                }
                c.hub();
            } else {
                for x in [1., 4., 7., 10., 13.] {
                    c.line((x, 0.), (x, 16.), 0.25, Black, 0.85);
                }
                for y in [3., 11.5] {
                    c.panel([0., y, 16., 1.3], Steel);
                    for x in [2., 7., 13.] {
                        c.bolt(x, y + 0.6);
                    }
                }
            }
        }
        "gearbox" | "clutch" | "clutch_off" | "reverser" | "reverser_on" => {
            c.panel([2., 2., 12., 12.], Wood);
            c.frame(Steel);
            c.panel([4., 4., 8., 8.], Steel);
            if top {
                c.hub();
            } else {
                c.disk(8., 8., 3.1, Black, 1.);
                c.disk(8., 8., 2.7, Copper, 1.);
                c.disk(8., 8., 1.8, Iron, 1.15);
                if front {
                    for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                        c.bolt(x, y);
                    }
                    if kind.starts_with("clutch") {
                        let gap = if kind.ends_with("off") { 2.0 } else { 0.8 };
                        c.rect([5., 8. - gap - 0.6, 6., 0.9], Copper, 1.25);
                        c.rect([5., 8. + gap - 0.3, 6., 0.9], Copper, 1.25);
                    }
                    if kind.starts_with("reverser") {
                        c.line((5., 6.), (11., 10.), 0.8, Copper, 1.25);
                        c.line((5., 10.), (11., 6.), 0.8, Copper, 1.25);
                    }
                }
                let active = kind.ends_with("_on") || kind.ends_with("_off");
                c.panel([6.5, 12., 3., 1.7], Black);
                c.rect(
                    [7., 12.4, 2., 0.8],
                    if active { Signal } else { Iron },
                    if active { 1.1 } else { 0.6 },
                );
            }
        }
        // La bande tendue (voir `band_shape` dans le moteur) : le dessus est la toile, vue
        // avec l'avant en haut et répétée sur sa longueur ; la paroi porte sa tranche (les deux
        // premières colonnes) et, au milieu, le flanc d'une poulie.
        "belt" => {
            if top {
                c.rect([0., 0., 16., 16.], Belt, 1.25);
                for x in [1., 13.5] {
                    c.rect([x, 0., 1.5, 16.], Belt, 0.7);
                    for y in [0.5, 4.5, 8.5, 12.5] {
                        c.rect([x + 0.5, y, 0.5, 2.], Linen, 0.7);
                    }
                }
                // Des chevrons qui montrent le sens, même à l'arrêt.
                for y in [2., 10.] {
                    for (edge, light) in [(4.5, 1.9), (11.5, 1.9)] {
                        c.line((8., y + 1.2), (edge, y + 4.2), 1., Black, 1.5);
                        c.line((8., y), (edge, y + 3.), 1., Belt, light);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Belt, 1.);
                for y in [4., 12.] {
                    for x in [2.5, 6.5, 10.5, 14.5] {
                        c.rect([x, y - 0.25, 1.5, 0.5], Linen, 0.6);
                    }
                }
                c.rect([0., 0., 1., 16.], Belt, 0.8);
                c.rect([1., 0., 1., 16.], Belt, 1.35);
                for y in [0.5, 4.5, 8.5, 12.5] {
                    c.rect([1., y, 0.5, 2.], Linen, 0.7);
                }
                c.disk(8., 8., 3.4, Black, 1.);
                c.disk(8., 8., 3.0, Iron, 1.15);
                for (x, y) in [(8., 5.6), (10.4, 8.), (8., 10.4), (5.6, 8.)] {
                    c.disk(x, y, 0.65, Copper, 1.35);
                }
                c.disk(8., 8., 1.9, Steel, 1.);
                c.disk(8., 8., 0.8, Iron, 1.3);
            }
        }
        "crank" => {
            c.panel([3., 3., 10., 10.], Steel);
            for (x, y) in [(4., 4.), (12., 4.), (4., 12.), (12., 12.)] {
                c.bolt(x, y);
            }
            c.panel([6., 6., 4., 4.], Copper);
            if top {
                c.rect([6., 2., 4., 5.], Wood, 1.25);
            } else {
                c.rect([7., 1., 2., 7.], Copper, 1.15);
                c.rect([6., 1., 4., 2.], Wood, 1.2);
            }
        }
        "press" => {
            if top {
                c.panel([0., 0., 16., 16.], Steel);
                for x in [2., 13.] {
                    for y in [2., 13.] {
                        c.bolt(x, y);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.85);
                c.panel([0., 0., 16., 2.], Copper);
                c.panel([0., 13., 16., 3.], Steel);
                for x in [1., 12.] {
                    c.panel([x, 2., 3., 11.], Steel);
                    c.line((x + 0.8, 3.), (x + 0.8, 12.), 0.35, Iron, 1.2);
                }
                c.panel([6., 2., 4., 4.], Iron);
                c.panel([4., 6., 8., 2.], Iron);
                c.panel([4., 12., 8., 1.], Copper);
                if !front {
                    c.panel([4., 3., 8., 9.], Wood);
                    c.disk(8., 8., 2.5, Steel, 1.);
                    c.hub();
                }
                for (x, y) in [(2.5, 1.), (13.5, 1.), (2.5, 14.5), (13.5, 14.5)] {
                    c.bolt(x, y);
                }
            }
        }
        "millstone" => {
            if top {
                c.disk(8., 8., 7.5, Stone, 0.7);
                c.disk(8., 8., 6.8, Stone, 1.15);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(
                        (8. + a.cos() * 2., 8. + a.sin() * 2.),
                        (8. + (a + 0.15).cos() * 6.8, 8. + (a + 0.15).sin() * 6.8),
                        0.45,
                        Stone,
                        0.5,
                    );
                }
                c.disk(8., 8., 1.6, Black, 1.);
            } else {
                c.rect([0., 0., 16., 6.], Stone, 1.);
                c.rect([0., 6., 16., 4.], Wood, 1.);
                c.rect([0., 11., 16., 5.], Steel, 0.9);
                for y in [2., 5.] {
                    c.line((0., y), (16., y), 0.3, Stone, 0.5);
                }
            }
        }
        "saw" => {
            if top {
                c.panel([1., 1., 14., 14.], Wood);
                c.panel([5., 2., 6., 12.], Iron);
                c.rect([7., 2., 2., 12.], Black, 1.);
                for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                    c.bolt(x, y);
                }
            } else {
                c.panel([1., 6., 14., 10.], Wood);
                c.rect([0., 6., 16., 1.2], Iron, 1.2);
                c.panel([1., 12., 14., 4.], Steel);
                c.disk(8., 8., 2.2, Copper, 1.);
                if front {
                    c.disk(8., 5., 4., Iron, 1.3);
                    for i in 0..10 {
                        let a = i as f32 * std::f32::consts::TAU / 10.;
                        c.line(
                            (8. + a.cos() * 3.4, 5. + a.sin() * 3.4),
                            (8. + a.cos() * 4.3, 5. + a.sin() * 4.3),
                            0.7,
                            Steel,
                            0.9,
                        );
                    }
                    c.disk(8., 5., 0.8, Copper, 1.1);
                }
            }
        }
        "basin" => {
            c.frame(Iron);
            if top {
                c.panel([2., 2., 12., 12.], Iron);
                c.panel([3.5, 3.5, 9., 9.], Steel);
            } else {
                c.rect([0., 2., 16., 11.], Iron, 0.9);
                c.panel([0., 2., 16., 1.4], Iron);
                c.panel([0., 13.5, 16., 2.5], Copper);
                for x in [2., 8., 14.] {
                    c.bolt(x, 4.);
                    c.bolt(x, 12.);
                }
                c.line((3., 7.), (13., 7.), 0.25, Iron, 1.2);
            }
        }
        "mixer" => {
            if top {
                c.disk(8., 8., 6.4, Wood, 1.);
                c.spokes(Copper, 4);
                c.hub();
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.9);
                c.panel([6., 0., 4., 6.], Iron);
                c.panel([0., 6., 16., 4.], Wood);
                c.panel([6., 6., 4., 4.], Copper);
                c.rect([7., 10., 2., 6.], Iron, 1.25);
                c.panel([4., 14., 8., 2.], Iron);
            }
        }
        "hearth" | "hearth_lit" => {
            c.rect([0., 0., 16., 16.], Stone, 0.6);
            if top {
                for y in [2., 6., 10., 14.] {
                    c.panel([0., y, 16., 1.2], Steel);
                }
                c.frame(Steel);
            } else {
                for x in [0., 13.] {
                    c.panel([x, 0., 3., 16.], Steel);
                }
                c.panel([0., 0., 16., 3.], Steel);
                c.panel([0., 12., 16., 4.], Steel);
                c.rect([3., 4., 10., 8.], Black, 1.);
                if kind == "hearth_lit" {
                    for i in 0..7 {
                        let x = 4. + i as f32;
                        let rise = 2. + ((i * 5 + 3) % 4) as f32;
                        c.line(
                            (x, 11.),
                            (x + 0.4, 11. - rise),
                            0.8,
                            Hot,
                            0.85 + (i % 2) as f32 * 0.3,
                        );
                    }
                }
                for x in [4., 6.5, 9., 11.5] {
                    c.rect([x, 5., 0.6, 7.], Steel, 1.1);
                }
                c.bolt(1.5, 1.5);
                c.bolt(14.5, 1.5);
            }
        }
        "tube" => {
            c.rect([4., 0., 8., 16.], Iron, 0.95);
            for x in [4., 11.] {
                c.rect([x, 0., 1., 16.], Copper, 1.1);
            }
            for y in [0., 6.5, 14.] {
                c.panel([0., y, 16., 1.5], Steel);
            }
            if top {
                c.panel([4., 4., 8., 8.], Copper);
                c.panel([5.5, 5.5, 5., 5.], Black);
            }
        }
        "funnel" => {
            if top {
                c.frame(Copper);
                c.panel([3., 3., 10., 10.], Steel);
            } else {
                c.rect([0., 0., 16., 16.], Copper, 0.95);
                c.panel([2., 0., 12., 2.], Iron);
                c.panel([2., 4., 12., 1.], Copper);
                c.panel([4., 6., 8., 6.], Copper);
                c.panel([6., 12., 4., 4.], Steel);
                for (x, y) in [(3., 1.), (13., 1.), (6., 7.), (10., 7.)] {
                    c.bolt(x, y);
                }
            }
        }
        "chute" => {
            if top {
                c.panel([3., 3., 10., 10.], Iron);
                c.panel([5., 5., 6., 6.], Black);
            } else {
                c.panel([3., 0., 10., 16.], Iron);
                for x in [3., 12.] {
                    c.rect([x, 0., 0.6, 16.], Steel, 0.7);
                }
                for y in [1., 13.5] {
                    c.panel([2., y, 12., 1.5], Copper);
                    c.bolt(4., y + 0.6);
                    c.bolt(12., y + 0.6);
                }
            }
        }
        "station" => {
            if top {
                c.panel([1., 1., 14., 14.], Copper);
                c.disk(8., 8., 4., Black, 1.);
                c.disk(8., 8., 3.2, Signal, 1.);
                c.disk(8., 8., 1.2, Black, 1.);
            } else {
                // Le panneau : un bandeau clair et deux lignes d'écriture.
                c.panel([1., 1., 14., 7.], Linen);
                c.line((3., 3.5), (13., 3.5), 1.1, Black, 1.);
                c.line((4., 5.8), (10., 5.8), 0.8, Black, 1.);
                c.panel([6., 8., 4., 8.], Iron);
                c.bolt(2.2, 2.2);
                c.bolt(13.8, 2.2);
            }
        }
        "semaphore" => {
            if top {
                c.panel([2., 2., 12., 12.], Black);
                c.bolt(4., 4.);
                c.bolt(12., 12.);
            } else {
                // Le boîtier et ses deux feux.
                c.panel([4., 0., 8., 9.], Black);
                c.disk(8., 2.6, 1.9, Hot, 1.);
                c.disk(8., 6.4, 1.9, Signal, 0.45);
                c.panel([6.5, 9., 3., 7.], Iron);
            }
        }
        "packer" | "unpacker" => {
            let packs = kind == "packer";
            let enamel = if packs { Enamel } else { Oxide };
            c.rect([0., 0., 16., 16.], CastIron, 1.);
            if top {
                c.panel([2.5, 2.5, 11., 11.], enamel);
                c.panel([3.5, 0., 9., 9.], CastIron);
                for z in [0.8, 2.5, 4.2, 5.9, 7.6] {
                    c.rect([4., z, 8., 0.82], Iron, 0.94);
                    c.rect([4., z + 0.82, 8., 0.28], Iron, 0.61);
                }
                c.rect([3.2, 0., 0.65, 9.3], Steel, 1.15);
                c.rect([12.1, 0., 0.65, 9.3], Steel, 1.15);
                c.panel([5.4, 10.1, 5.2, 3.5], CastIron);
                c.bolt(3.8, 11.9);
                c.bolt(12.2, 11.9);
            } else {
                // Dans le couloir, les pièces métalliques et le presseur restent visibles.
                c.rect([0., 0., 16., 4.], enamel, 0.96);
                c.rect([0., 3.2, 16., 0.55], Steel, 1.22);
                c.rect([0.75, 4., 2.6, 9.], enamel, 0.85);
                c.rect([12.65, 4., 2.6, 9.], enamel, 0.85);
                c.rect([3.3, 5.1, 9.4, 5.8], Black, 1.05);
                c.rect([3.2, 10.7, 9.6, 1.1], Iron, 0.88);
                if packs {
                    c.rect([5., 7., 6., 1.1], Iron, 1.1);
                } else {
                    for x in [4.5, 10.] {
                        c.rect([x, 6.7, 1.5, 1.5], Brass, 1.);
                    }
                }
                c.disk(4., 1.7, 0.58, if packs { Green } else { Signal }, 0.91);
                c.rect([5.5, 1.2, 5., 1.12], CastIron, 0.78);
                c.bolt(13., 1.85);
            }
        }
        "stockkeeper" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.06);
            if top {
                c.panel([3., 3., 10., 10.], Enamel);
                c.panel([5.4, 5.2, 5.1, 5.5], CastIron);
                c.rect([5., 7., 6., 2.], Brass, 0.97);
            } else {
                c.rect([3., 6., 10., 5.7], Enamel, 0.92);
                c.panel([4., 6.7, 8., 3.8], Black);
                for (y, w) in [(7.6, 4.8), (8.5, 3.6), (9.3, 2.0)] {
                    c.rect([4.75, y, w, 0.43], Signal, 0.82);
                }
                c.rect([5.2, 11., 4.2, 0.65], Black, 1.1);
                c.disk(11.25, 11.1, 0.54, Green, 0.84);
                c.rect([4., 1., 8., 1.], Brass, 0.92);
                c.rect([7.15, 2., 1.7, 3.1], Iron, 0.89);
            }
        }
        "order_desk" => {
            c.rect([0., 0., 16., 16.], Wood, 0.78);
            if top {
                c.panel([2.5, 2., 6.7, 5.8], Linen);
                c.rect([2.85, 2.5, 5.5, 0.76], Brass, 0.91);
                for (y, width) in [(4., 5.), (5.2, 3.8), (6.4, 4.5)] {
                    c.rect([3.15, y, width, 0.32], Enamel, 0.9);
                }
                c.panel([3., 8., 10., 5.], CastIron);
                c.rect([4.3, 9.0, 7.4, 0.7], Iron, 1.07);
            } else {
                c.rect([3.2, 0., 9.6, 4.2], CastIron, 1.11);
                c.panel([4.2, 0.65, 7.6, 2.7], Black);
                c.rect([5., 1.22, 4.4, 0.67], Signal, 0.91);
                c.disk(11., 1.88, 0.45, Green, 0.86);
                c.rect([0., 4.2, 16., 0.55], Wood, 1.23);
                c.panel([4., 7.2, 8., 3.7], Wood);
                c.rect([6., 8.15, 4., 0.8], Brass, 0.93);
            }
        }
        "drawing_table" => {
            c.rect([0., 0., 16., 16.], Wood, 0.91);
            if top {
                c.panel([2.2, 3.1, 10.1, 7.8], Enamel);
                for (x, y) in [(4.5, 5.), (6.75, 6.65), (9., 8.3), (11.25, 9.95)] {
                    c.line((x, 3.9), (x, 10.3), 0.24, Enamel, 1.51);
                    c.line((2.8, y), (11.7, y), 0.24, Enamel, 1.51);
                }
                c.line((4., 9.), (4., 5.3), 0.54, Linen, 1.05);
                c.line((4., 5.3), (10.3, 5.3), 0.54, Linen, 1.);
                c.line((10.3, 5.3), (10.3, 9.), 0.54, Linen, 1.05);
                c.line((4., 9.), (10.3, 9.), 0.42, Linen, 0.94);
                c.rect([2., 2., 11., 1.2], Brass, 0.98);
                for x in [3., 5., 7., 9., 11.] {
                    c.rect([x, 2.05, 0.27, 0.6], CastIron, 0.86);
                }
                c.rect([13., 4., 1., 7.], Iron, 1.05);
            } else {
                c.rect([0., 2.15, 16., 0.6], Wood, 1.19);
                c.rect([0., 5.5, 16., 0.8], Wood, 0.64);
                for x in [2.4, 13.6] {
                    c.bolt(x, 5.13);
                }
            }
        }
        "track_tie" => {
            c.rect([0., 0., 16., 16.], Wood, 0.71);
            // Les traverses du rendu en jeu échantillonnent les premiers texels en X.
            for (x, shade) in [
                (0.7, 1.05),
                (2.1, 0.58),
                (3.4, 0.86),
                (6., 0.59),
                (10., 0.85),
                (14., 0.66),
            ] {
                c.line((x, 0.), (x + 0.55, 16.), 0.48, Wood, shade);
            }
            c.rect([0., 0., 16., 0.5], Wood, 0.52);
            c.rect([0., 15.45, 16., 0.55], Wood, 0.56);
            c.rect([0., 13.55, 16., 1.9], Wood, 0.51);
        }
        "track_rail" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.08);
            c.rect([0., 0., 16., if top { 16. } else { 2.25 }], Iron, 1.06);
            c.rect([0., 0.55, 16., 0.36], Iron, 1.23);
            if !top {
                c.rect([0., 13.62, 16., 0.55], Iron, 1.06);
                c.rect([0., 14.19, 16., 1.1], Copper, 0.47);
                c.rect([0., 15.29, 16., 0.71], CastIron, 1.05);
            }
        }
        "track_mono_rail" | "track_wide_rail" | "track_phantom_rail" => {
            // Le rendu des voies bride les UV à l'épaisseur des pièces en blocs.
            // Le bord haut d'une joue reste donc dans les premiers millimètres du motif.
            let (body, cap, trim) = match kind {
                "track_mono_rail" => (CastIron, Iron, Brass),
                "track_wide_rail" => (CastIron, Iron, Copper),
                _ => (Enamel, Enamel, Linen),
            };
            let ghost = kind == "track_phantom_rail";
            let mono = kind == "track_mono_rail";
            c.rect([0., 0., 16., 16.], body, if ghost { 1.05 } else { 1.2 });
            c.rect([0., 0., 16., 1.1], cap, if ghost { 1.61 } else { 1.15 });
            c.rect([0., 13.65, 16., 0.62], cap, if ghost { 1.45 } else { 0.98 });
            c.rect(
                [0., if mono { 14.45 } else { 14.9 }, 16., 0.58],
                trim,
                if ghost { 0.71 } else { 0.74 },
            );
            c.rect([0., 15.58, 16., 0.42], body, 0.86);
            if mono {
                c.line((0., 4.1), (16., 4.1), 0.49, CastIron, 1.22);
                c.line((0., 5.2), (16., 5.2), 0.35, Iron, 1.19);
            }
        }
        "track_mono_support" | "track_wide_tie" | "track_phantom_tie" => match kind {
            "track_mono_support" => {
                c.rect([0., 0., 16., 16.], CastIron, 1.24);
                c.rect([0.38, 0., 0.8, 16.], Iron, 0.94);
                c.rect([2.35, 0., 0.34, 16.], Brass, 0.78);
                for z in [1.55, 7.3, 10.1, 14.45] {
                    c.bolt(1.7, z);
                }
            }
            "track_wide_tie" => {
                c.rect([0., 0., 16., 16.], Wood, 0.89);
                c.line((1.05, 0.), (1.55, 16.), 0.66, Wood, 0.55);
                c.line((2.8, 0.), (3.15, 16.), 0.46, Wood, 1.18);
                for z in [6.9, 8.0, 15.1] {
                    c.rect([0., z, 16., 0.48], CastIron, 1.22);
                    c.bolt(2.4, z);
                }
            }
            _ => {
                c.rect([0., 0., 16., 16.], Enamel, 0.93);
                c.rect([0., 0., 0.72, 16.], Enamel, 1.54);
                for v in [2., 6., 10., 14.] {
                    c.rect([0., v, 16., 0.5], Enamel, 1.46);
                }
            }
        },
        "track_switch" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.1);
            if top {
                c.panel([3., 4., 10., 8.], CastIron);
                c.line((8., 10.7), (8., 7.), 0.59, Iron, 1.18);
                c.line((8., 7.), (4.4, 5.), 0.56, Iron, 1.11);
                c.line((8., 7.), (11.6, 5.), 0.56, Iron, 1.11);
                c.panel([6., 6., 4., 4.], Brass);
            } else {
                c.rect([6., 2., 4., 3.], Oxide, 1.24);
                c.rect([7.15, 5., 1.7, 8.], Iron, 1.11);
                c.rect([4., 10., 3.2, 1.2], Brass, 1.17);
                c.rect([3., 13., 10., 0.68], Iron, 0.83);
                c.bolt(5., 14.6);
                c.bolt(11., 14.6);
            }
        }
        "track_coupler" | "track_uncoupler" => {
            let couple = kind == "track_coupler";
            let paint = if couple { Enamel } else { Oxide };
            c.rect([0., 0., 16., 16.], CastIron, 1.05);
            if top {
                c.panel([2., 4., 12., 8.], CastIron);
                if couple {
                    c.rect([3., 6., 10., 4.], Iron, 1.01);
                    c.rect([6., 6.7, 4., 2.6], paint, 1.11);
                    for x in [4.1, 11.9] {
                        c.bolt(x, 8.);
                    }
                } else {
                    c.rect([7., 3., 2., 10.], Iron, 1.16);
                    c.rect([7., 6.3, 2., 3.4], paint, 1.12);
                }
            } else {
                c.panel([5., 9., 6., 4.], paint);
                c.rect([7.2, 9.3, 1.6, 3.3], Iron, 1.03);
                c.rect([3., 7., 10., 1.05], Iron, 1.08);
                c.rect([2., 13., 12., 0.53], paint, 1.22);
                c.bolt(3.5, 14.55);
                c.bolt(12.5, 14.55);
            }
        }
        "boiler" | "boiler_firebox" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.03);
            if top {
                c.panel([1., 1., 14., 14.], CastIron);
                c.disk(8., 8., 4.05, Brass, 0.91);
                c.disk(8., 8., 3.36, CastIron, 0.86);
                c.disk(8., 8., 2.48, Steel, 1.04);
                for (x, z) in [(5., 5.), (11., 5.), (5., 11.), (11., 11.)] {
                    c.bolt(x, z);
                }
            } else {
                for (x, shade) in [(1.2, 0.65), (3.4, 1.23), (12., 0.79), (14.2, 0.68)] {
                    c.rect([x, 0., 0.95, 16.], CastIron, shade);
                }
                for y in [5., 10.] {
                    c.rect([0., y, 16., 1.08], Brass, 0.85);
                    c.rect([0., y, 16., 0.28], Brass, 1.17);
                    for x in [2.4, 7.8, 13.6] {
                        c.bolt(x, y + 0.55);
                    }
                }
                c.rect([0., 14.2, 16., 1.8], Steel, 0.73);
                if kind == "boiler_firebox" {
                    c.panel([4., 7.1, 8., 6.2], Oxide);
                    c.panel([4.75, 7.75, 6.5, 4.9], CastIron);
                    c.rect([5.55, 10.7, 4.75, 1.05], Black, 1.12);
                    for y in [8.55, 10.] {
                        c.rect([4.35, y, 1.6, 0.55], Steel, 1.13);
                    }
                    c.disk(9.7, 9.3, 0.72, Brass, 1.26);
                    c.disk(8., 3.65, 1.47, Brass, 1.08);
                    c.disk(8., 3.65, 1.05, Linen, 1.09);
                    c.line((8., 3.85), (8.5, 3.05), 0.31, CastIron, 0.96);
                }
            }
        }
        "handcar" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.07);
            if top {
                c.panel([4., 4., 8., 8.], Wood);
                c.rect([2., 7., 12., 2.], Iron, 1.01);
                for x in [1.3, 13.1] {
                    c.rect([x, 6., 1.6, 4.], Brass, 0.94);
                }
            } else {
                c.rect([4., 14., 8., 2.], Wood, 1.15);
                c.rect([7., 7., 2., 7.], CastIron, 1.27);
                c.disk(8., 6., 1.13, Brass, 1.1);
                c.rect([2., 5., 12., 2.], Wood, 1.14);
                for x in [1., 13.] {
                    c.rect([x, 4., 2., 4.], Iron, 0.86);
                    for y in [4.5, 5.6, 6.7] {
                        c.rect([x, y, 2., 0.31], Black, 0.9);
                    }
                }
            }
        }
        "conductor" | "conductor_face" => {
            c.rect([0., 0., 16., 16.], Uniform, 1.);
            if top {
                c.rect([4., 4., 8., 8.], Uniform, 1.18);
                c.rect([4.3, 3.1, 7.4, 1.35], Black, 1.1);
                c.rect([5.2, 5.1, 5.6, 0.59], Uniform, 1.43);
            } else {
                c.rect([4., 1.05, 8., 1.1], Black, 1.12);
                c.rect([4., 1.15, 8., 0.35], Brass, 1.18);
                c.rect([5., 2.05, 6., 2.95], Skin, 1.);
                c.rect([5., 2., 6., 0.79], Wood, 0.78);
                c.rect([4., 5.0, 8., 0.55], Uniform, 1.38);
                c.rect([4., 9.53, 8., 0.47], Uniform, 0.78);
                c.rect([0., 14., 16., 2.], Black, 1.11);
                if kind == "conductor_face" {
                    c.rect([5.9, 2.72, 1.0, 0.72], Black, 1.11);
                    c.rect([9.11, 2.72, 1.0, 0.72], Black, 1.11);
                    c.rect([7.42, 4.05, 1.16, 0.36], Wood, 0.67);
                    c.rect([7.4, 0.36, 1.2, 0.64], Brass, 1.3);
                    c.polygon(&[(6., 5.), (10., 5.), (8., 7.45)], Linen, 1.);
                    c.line((8., 5.), (8., 6.7), 0.86, Oxide, 1.05);
                    c.rect([9.5, 6.6, 1.75, 0.74], Brass, 1.10);
                    c.disk(8., 8.7, 0.43, Brass, 1.13);
                } else {
                    c.rect([9.8, 2.75, 1.2, 2.25], Wood, 0.79);
                    c.rect([7.55, 5.35, 0.55, 4.25], Uniform, 0.79);
                }
            }
        }
        "bogie" if top => {
            c.rect([0., 0., 16., 16.], CastIron, 1.03);
            c.panel([1., 1., 14., 14.], CastIron);
            c.disk(8., 8., 4.65, CastIron, 0.78);
            c.disk(8., 8., 3.85, Iron, 0.88);
            c.disk(8., 8., 3.2, CastIron, 1.14);
            c.disk(8., 8., 2.0, Black, 1.24);
            for (x, y) in [(3.3, 3.3), (12.7, 3.3), (3.3, 12.7), (12.7, 12.7)] {
                c.bolt(x, y);
            }
        }
        "bogie" => {
            // Le volume du cadre porte le relief. Le métal a un grain mat et des arêtes nettes.
            c.rect([0., 0., 16., 16.], CastIron, 1.10);
            c.rect([0., 0., 16., 1.3], CastIron, 1.34);
            c.rect([0., 14.6, 16., 1.4], CastIron, 0.76);
            for x in [2.4, 13.6] {
                c.rect([x - 0.4, 4., 0.8, 8.], CastIron, 0.78);
                c.bolt(x, 8.);
            }
            c.rect([6.2, 7.2, 3.6, 1.3], CastIron, 1.32);
        }
        "bogie_wheel" => {
            c.rect([0., 0., 16., 16.], CastIron, 0.85);
            for (r, mat, shade) in [
                (7.9, Iron, 0.97),
                (7.45, CastIron, 0.88),
                (6.6, CastIron, 1.15),
                (4., CastIron, 0.99),
                (3.2, Iron, 0.88),
                (2.65, CastIron, 1.25),
            ] {
                c.disk(8., 8., r, mat, shade);
            }
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.;
                c.bolt(8. + a.cos() * 3.65, 8. + a.sin() * 3.65);
            }
        }
        "railyard" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.01);
            if top {
                c.panel([2., 4., 12., 8.], CastIron);
                c.panel([3., 5., 10., 6.], Enamel);
                for x in [4.1, 11.8] {
                    c.rect([x - 0.4, 4.1, 0.8, 7.8], Iron, 0.88);
                    c.bolt(x, 5.7);
                    c.bolt(x, 10.1);
                }
            } else {
                c.rect([0., 0., 16., 3.8], Enamel, 0.96);
                c.rect([0., 3.1, 16., 0.57], Iron, 0.92);
                c.rect([6., 4.05, 4., 2.1], Brass, 0.86);
                c.rect([7.2, 6.1, 1.6, 2.88], Iron, 1.01);
                c.rect([5., 9.1, 6., 2.4], CastIron, 0.76);
                c.bolt(3.2, 5.2);
                c.bolt(12.8, 5.2);
                c.rect([1., 13.1, 14., 0.5], Enamel, 1.24);
            }
        }
        "signal" | "signal_stop" => {
            c.rect([0., 0., 16., 16.], CastIron, 0.93);
            if top {
                c.rect([3., 3., 10., 10.], CastIron, 1.13);
                c.rect([4., 4., 8., 0.6], CastIron, 1.45);
                c.bolt(6., 6.);
                c.bolt(10., 10.);
            } else {
                let lens = if kind == "signal" { Green } else { Red };
                c.disk(8., 5.5, 2.8, Black, 1.);
                c.disk(8., 5.5, 2.25, lens, 0.72);
                c.disk(8., 5.65, 1.8, lens, 1.16);
                for (y, span) in [(4.3, 1.8), (5.0, 3.0), (6.3, 2.8)] {
                    c.rect([8. - span * 0.5, y, span, 0.28], lens, 0.89);
                }
                c.disk(7.4, 4.65, 0.48, Linen, 1.09);
                c.rect([7.4, 9.4, 1.2, 4.6], Iron, 0.94);
            }
        }
        "whistle" => {
            c.rect([0., 0., 16., 16.], Brass, 0.93);
            if top {
                c.disk(8., 8., 3.8, Brass, 1.18);
                c.disk(8., 8., 1.2, CastIron, 0.87);
            } else {
                c.rect([5., 1., 1.18, 12.6], Brass, 1.30);
                c.rect([9.7, 1., 1.35, 12.6], Brass, 0.75);
                c.rect([0., 6.55, 16., 0.5], Brass, 1.21);
                c.rect([0., 7., 16., 2.], Brass, 0.52);
                c.rect([0., 9., 16., 0.7], Brass, 1.10);
                c.rect([0., 14., 16., 2.], CastIron, 0.92);
            }
        }
        "chimney" => {
            c.rect([0., 0., 16., 16.], CastIron, 0.94);
            if top {
                c.panel([2., 2., 12., 12.], CastIron);
                c.disk(8., 8., 5.7, CastIron, 1.1);
                c.rect([5., 5., 6., 6.], Black, 0.64);
            } else {
                c.rect([0., 0., 16., 0.72], CastIron, 1.33);
                c.rect([0., 2.05, 16., 0.78], Brass, 0.84);
                c.rect([5.2, 6., 0.7, 6.2], CastIron, 1.28);
                c.rect([0., 12.15, 16., 0.67], CastIron, 1.19);
                for x in [3.7, 12.3] {
                    c.bolt(x, 14.65);
                }
            }
        }
        "buffer_stop" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.);
            if top {
                c.rect([0., 7., 16., 2.], Oxide, 1.27);
                c.rect([0., 7., 16., 0.45], Brass, 0.94);
            } else {
                c.rect([0., 4., 16., 6.], Oxide, 1.08);
                for x in [0., 5.35, 10.7] {
                    c.line((x, 9.5), (x + 3.1, 4.65), 1.2, Linen, 0.94);
                }
                c.panel([4., 5., 8., 4.], CastIron);
                c.rect([5.15, 5.5, 5.7, 0.55], Iron, 0.94);
                c.bolt(4.8, 7.9);
                c.bolt(11.2, 7.9);
            }
        }
        "buffer" => {
            c.rect([0., 0., 16., 16.], CastIron, 0.97);
            if top {
                c.rect([1., 13., 14., 3.], Oxide, 0.94);
                for x in [3., 11.] {
                    c.rect([x, 5., 2., 8.], Iron, 0.99);
                }
            } else {
                c.rect([1., 5., 14., 6.], Oxide, 0.86);
                for x in [4., 12.] {
                    c.rect([x - 3., 5., 6., 6.], CastIron, 0.86);
                    c.disk(x, 8., 2.86, Iron, 1.06);
                    c.disk(x, 8., 2.31, CastIron, 0.95);
                    c.line((x - 1.4, 7.1), (x + 1.4, 7.1), 0.37, CastIron, 1.31);
                }
            }
        }
        "sliding_door" => {
            c.rect([0., 0., 16., 16.], Enamel, 0.89);
            if top {
                for z in [0.2, 2.25] {
                    c.rect([0., z, 16., 0.62], Iron, 0.99);
                }
            } else {
                for x in [1.5, 14.1] {
                    c.rect([x, 0., 0.56, 16.], CastIron, 1.12);
                }
                c.rect([0., 0.75, 16., 0.64], Iron, 0.91);
                c.rect([0., 14.85, 16., 0.64], Iron, 0.91);
                c.rect([3.3, 11.2, 9.4, 0.48], Brass, 0.89);
                c.rect([10., 12., 2., 1.0], Brass, 1.13);
                c.rect([3.8, 13.7, 8.4, 0.55], Enamel, 1.22);
            }
        }
        "dock_loader" | "dock_unloader" => {
            let load = kind == "dock_loader";
            let paint = if load { Enamel } else { Oxide };
            c.rect([0., 0., 16., 16.], paint, 0.91);
            if top {
                c.rect([3., 0., 2., 6.], Iron, 0.99);
                c.rect([11., 0., 2., 6.], Iron, 0.99);
                c.panel([4., 6., 8., 6.], CastIron);
                c.rect([5.4, 6.3, 0.9, 4.9], Brass, 0.87);
                c.rect([9.7, 6.3, 0.9, 4.9], Brass, 0.87);
                c.bolt(8., 7.3);
                c.bolt(8., 10.9);
            } else {
                c.rect([0., 1.0, 16., 2.2], CastIron, 0.93);
                c.rect([3., 4.0, 10., 0.72], Brass, 0.84);
                c.rect([6.7, 6.0, 2.6, 6.2], CastIron, 1.08);
                c.rect([7.1, 6.2, 1.8, 5.35], Iron, 0.89);
                c.disk(8., 5., 1.05, Iron, 1.);
                for x in [3.75, 12.25] {
                    c.disk(x, 5.25, 0.65, CastIron, 0.83);
                }
            }
        }
        "halt" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.0);
            if top {
                c.rect([1., 6., 14., 4.], Enamel, 0.93);
                c.rect([1., 6., 14., 0.65], Brass, 0.91);
            } else {
                c.panel([1.45, 1.2, 13.1, 5.7], Enamel);
                c.rect([2.2, 2.1, 11.6, 0.45], Brass, 0.93);
                c.rect([2.2, 5.68, 11.6, 0.45], Brass, 0.93);
                c.rect([3.7, 3.65, 6.7, 1.02], Linen, 0.96);
                c.bolt(12.85, 4.13);
                c.rect([7.2, 7., 1.6, 7.1], Iron, 0.87);
            }
        }
        "train_controls" => {
            c.rect([0., 0., 16., 16.], CastIron, 1.08);
            if top {
                c.panel([1., 4., 14., 10.], Enamel);
                c.panel([5., 4.8, 3., 3.2], CastIron);
                c.rect([6.05, 5.3, 0.9, 2.4], Iron, 0.95);
                c.rect([4., 3., 5., 3.], Oxide, 1.15);
                c.disk(11.25, 10.9, 1.35, Brass, 1.04);
                c.disk(11.25, 10.9, 0.93, Black, 1.13);
            } else {
                c.rect([4., 0., 5., 2.], Oxide, 1.22);
                c.rect([6., 2., 1.35, 4.8], Iron, 1.23);
                c.rect([2.2, 2.2, 11.6, 3.8], Enamel, 0.98);
                c.disk(11.4, 3.55, 1.25, Brass, 1.08);
                c.disk(11.4, 3.55, 0.94, Linen, 1.10);
                c.line((11.4, 3.78), (11.75, 3.0), 0.3, Black, 1.05);
                c.rect([2., 7.2, 12., 1.3], Enamel, 1.02);
                c.rect([5.1, 9., 5.8, 6.2], CastIron, 1.19);
            }
        }
        "builder" | "builder_panel" => {
            c.rect([0., 0., 16., 16.], CastIron, 0.98);
            if top {
                c.panel([1.6, 1.6, 12.8, 12.8], Enamel);
                c.panel([4.9, 4.9, 6.2, 6.2], CastIron);
                c.disk(8., 8., 2.15, Iron, 0.99);
                c.disk(8., 8., 1.35, Black, 0.91);
                for x in [3., 13.] {
                    c.rect([x - 0.5, 2., 1., 12.], Iron, 0.91);
                    c.bolt(x, 4.);
                    c.bolt(x, 12.);
                }
            } else if kind == "builder_panel" {
                c.rect([4., 4., 8., 7.], Enamel, 0.89);
                c.panel([4.9, 4.9, 6.2, 4.2], Black);
                for (x, y) in [(6., 6.9), (7.2, 6.9), (7.2, 5.65), (8.4, 6.9)] {
                    c.rect([x, y, 0.88, 0.91], Green, 0.82);
                }
                c.rect([5.1, 9.5, 3.25, 0.55], Brass, 0.93);
                c.disk(9.9, 9.8, 0.53, Signal, 0.87);
            } else {
                c.rect([0., 0., 16., 3.], Enamel, 0.94);
                c.rect([0., 13., 16., 3.], Enamel, 0.94);
                c.panel([3.4, 4., 9.2, 8.1], CastIron);
                c.rect([4.3, 5., 7.4, 1.0], Iron, 0.93);
                c.rect([5.1, 6.45, 5.8, 2.55], Brass, 0.88);
                c.bolt(4.4, 10.5);
                c.bolt(11.6, 10.5);
            }
        }
        "depot" => {
            if top {
                c.panel([1., 1., 14., 14.], Copper);
                c.panel([2., 2., 12., 12.], Wood);
                for x in [3., 7., 11.] {
                    c.line((x, 2.), (x, 14.), 0.25, Wood, 0.55);
                }
            }
            for r in [[1., 3., 14., 3.], [6., 6., 4., 8.], [3., 14., 10., 2.]] {
                if !top {
                    c.panel(r, Steel);
                }
            }
            c.bolt(2., 2.);
            c.bolt(14., 14.);
        }
        "fan" => {
            c.frame(Steel);
            if top {
                c.panel([2., 2., 12., 12.], Wood);
            } else {
                c.rect([3., 3., 10., 10.], Black, 1.);
                c.disk(8., 8., 4.8, Iron, 0.8);
                if front {
                    for i in 0..4 {
                        let a = i as f32 * std::f32::consts::FRAC_PI_2;
                        c.line(
                            (8., 8.),
                            (8. + a.cos() * 4., 8. + a.sin() * 4.),
                            1.5,
                            Copper,
                            1.,
                        );
                    }
                    for x in [4., 6., 8., 10., 12.] {
                        c.line((x, 3.), (x, 13.), 0.22, Iron, 1.3);
                    }
                } else {
                    c.panel([3., 3., 10., 10.], Wood);
                }
                c.hub();
            }
        }
        "crusher" => {
            if top {
                c.frame(Steel);
                for x in [3., 8.5] {
                    c.panel([x, 2., 4.5, 12.], Iron);
                    for y in [3., 6., 9., 12.] {
                        c.line((x + 0.5, y), (x + 3.5, y + 0.5), 0.65, Steel, 0.5);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.9);
                c.panel([0., 0., 16., 2.], Copper);
                c.panel([0., 13., 16., 3.], Steel);
                c.panel([2., 5., 12., 6.], Iron);
                for x in [3., 6., 9., 12.] {
                    c.rect([x, 5., 0.5, 6.], Steel, 0.55);
                }
                if !front {
                    c.hub();
                }
                c.bolt(1., 1.);
                c.bolt(15., 1.);
            }
        }
        _ => extension(kind, top, &mut c),
    }
    c.pixels
}
include!("mechanical_extension.rs");

fn item(name: &str, side: usize) -> Vec<Pixel> {
    use Mat::*;
    let mut c = Canvas::transparent(side);
    match name {
        "wrench" => {
            let outline = [
                (8., 0.),
                (11., 0.),
                (10., 2.8),
                (12.1, 4.1),
                (14.5, 2.5),
                (15., 5.),
                (12., 8.),
                (9.5, 7.5),
                (4., 14.5),
                (1.8, 15.5),
                (0.5, 13.2),
                (7., 5.2),
                (6.5, 2.5),
            ];
            c.polygon(&outline, Steel, 0.65);
            c.line((2.8, 13.), (9., 6.), 2.0, Iron, 1.25);
            c.line((3.2, 12.7), (6., 9.5), 2.3, Copper, 1.05);
            c.polygon(
                &[
                    (8., 1.),
                    (9.7, 0.7),
                    (8.8, 3.1),
                    (12.3, 5.4),
                    (14.4, 4.),
                    (14., 5.4),
                    (11.7, 7.),
                    (8.2, 6.),
                    (7.5, 3.),
                ],
                Iron,
                1.3,
            );
            c.disk(2.8, 13., 0.5, Black, 1.);
        }
        "route" => {
            c.polygon(&[(3., 1.), (13., 1.), (13., 15.), (3., 15.)], Black, 1.);
            c.polygon(
                &[(3.6, 1.6), (12.4, 1.6), (12.4, 14.4), (3.6, 14.4)],
                Linen,
                1.15,
            );
            c.line((6., 4.), (6., 12.), 0.7, Black, 1.);
            for y in [4., 8., 12.] {
                c.disk(6., y, 1.3, Copper, 1.1);
                c.line((8.2, y), (11., y), 0.6, Black, 1.);
            }
        }
        "template" => {
            // Un rouleau de plan bleu, à demi déroulé.
            c.polygon(&[(2., 3.), (13., 3.), (13., 13.), (2., 13.)], Black, 1.);
            c.polygon(
                &[(2.6, 3.6), (12.4, 3.6), (12.4, 12.4), (2.6, 12.4)],
                Alloy,
                0.75,
            );
            c.line((4.5, 10.5), (10.5, 10.5), 0.6, Linen, 1.3);
            c.line((4.5, 10.5), (4.5, 6.5), 0.6, Linen, 1.3);
            c.line((4.5, 6.5), (7.5, 5.), 0.6, Linen, 1.3);
            c.line((7.5, 5.), (10.5, 6.5), 0.6, Linen, 1.3);
            c.line((10.5, 6.5), (10.5, 10.5), 0.6, Linen, 1.3);
            c.line((13.4, 2.4), (13.4, 13.6), 2.6, Copper, 1.15);
        }
        "parcel" => {
            // Une caisse de carton ficelée, avec son étiquette.
            c.polygon(
                &[
                    (1., 5.),
                    (8., 2.),
                    (15., 5.),
                    (15., 12.),
                    (8., 15.),
                    (1., 12.),
                ],
                Black,
                1.,
            );
            c.polygon(&[(2., 5.4), (8., 3.), (14., 5.4), (8., 7.8)], Linen, 1.2);
            c.polygon(&[(2., 5.9), (7.6, 8.4), (7.6, 14.), (2., 11.5)], Wood, 1.25);
            c.polygon(
                &[(8.4, 8.4), (14., 5.9), (14., 11.5), (8.4, 14.)],
                Wood,
                0.95,
            );
            c.line((5., 4.2), (11.2, 6.7), 0.9, Copper, 1.2);
            c.line((4.8, 7.1), (4.8, 12.8), 0.9, Copper, 1.2);
            c.polygon(
                &[(9.6, 9.6), (12.8, 8.2), (12.8, 10.4), (9.6, 11.8)],
                Linen,
                1.3,
            );
        }
        "timetable" => {
            // Un billet plié : des arrêts reliés par un trait, et une pendule.
            c.panel([2., 2., 12., 12.], Linen);
            c.line((5., 5.), (5., 11.5), 0.7, Copper, 1.);
            for y in [5., 8.2, 11.4] {
                c.disk(5., y, 1.1, Black, 1.);
                c.line((7., y), (9., y), 0.5, Black, 1.);
            }
            c.disk(11., 5.6, 2.3, Black, 1.);
            c.disk(11., 5.6, 1.7, Linen, 1.4);
            c.line((11., 5.6), (11., 4.4), 0.4, Black, 1.);
            c.line((11., 5.6), (12.1, 5.9), 0.4, Black, 1.);
        }
        "drawbar" => {
            // Une barre entre deux anneaux.
            c.line((4., 12.), (12., 4.), 3.4, Black, 1.);
            c.line((4., 12.), (12., 4.), 2.2, Iron, 1.2);
            for (x, y) in [(3.8, 12.2), (12.2, 3.8)] {
                c.disk(x, y, 3.2, Black, 1.);
                c.disk(x, y, 2.5, Steel, 1.1);
                c.disk(x, y, 1.1, Black, 1.);
            }
            c.disk(8., 8., 1.2, Copper, 1.2);
        }
        "call_whistle" => {
            c.polygon(
                &[
                    (1., 9.),
                    (4., 8.),
                    (5.5, 6.5),
                    (11.5, 2.2),
                    (14.4, 3.5),
                    (15., 7.6),
                    (8.5, 12.),
                    (5.6, 12.35),
                    (3.5, 14.15),
                    (1., 13.3),
                ],
                Black,
                1.,
            );
            c.polygon(
                &[
                    (2., 9.4),
                    (5.1, 8.2),
                    (6.65, 10.65),
                    (3.6, 13.1),
                    (2., 12.6),
                ],
                Brass,
                0.86,
            );
            c.polygon(
                &[
                    (5.0, 7.1),
                    (11.65, 3.1),
                    (13.55, 4.2),
                    (14.05, 7.0),
                    (8.0, 10.85),
                    (6.75, 10.62),
                ],
                Brass,
                1.12,
            );
            c.line((6.2, 7.1), (11.8, 3.85), 0.86, Brass, 1.47);
            c.line((7.9, 9.9), (13.55, 6.33), 0.56, Copper, 0.81);
            c.line((6.55, 8.65), (8.38, 7.62), 0.93, Black, 1.05);
            c.line((11.67, 3.45), (13.7, 6.98), 0.88, Brass, 1.32);
            c.disk(11.9, 11.85, 1.86, Black, 1.);
            c.paint(Brass, 1.11, |x, y| {
                let r = (x - 11.9).hypot(y - 11.85);
                (1.03..=1.84).contains(&r)
            });
            c.line((10.4, 9.71), (11.42, 10.94), 0.81, Brass, 1.08);
        }
        "peg" => {
            c.line((3., 13.), (11., 5.), 4., Steel, 0.7);
            c.line((3., 12.), (11., 4.), 2.4, Copper, 1.1);
            c.polygon(&[(8., 3.), (11., 1.), (15., 5.), (12., 8.)], Wood, 1.2);
            c.line((10., 3.), (13., 6.), 0.6, Iron, 1.4);
        }
        "nickel_silver" => {
            c.polygon(
                &[
                    (1., 6.),
                    (11., 3.),
                    (15., 6.),
                    (15., 10.),
                    (5., 14.),
                    (1., 11.),
                ],
                Steel,
                0.8,
            );
            c.polygon(&[(1., 6.), (11., 3.), (15., 6.), (5., 10.)], Alloy, 1.2);
            c.polygon(&[(5., 10.), (15., 6.), (15., 10.), (5., 14.)], Alloy, 0.8);
            c.line((1., 6.), (5., 10.), 0.6, Iron, 1.4);
            c.line((5., 10.), (14., 6.5), 0.4, Alloy, 1.5);
        }
        "mechanism_blank" | "mechanism_pressed" | "mechanism_fitted" | "precision_mechanism" => {
            c.panel([2., 3., 12., 11.], Steel);
            c.panel([3., 4., 10., 8.], Alloy);
            c.bolt(3.5, 5.);
            c.bolt(12.5, 11.5);
            if name != "mechanism_blank" {
                c.disk(7., 8., 3.7, Steel, 0.7);
                c.disk(7., 8., 3.1, Copper, 1.15);
                c.disk(7., 8., 1.4, Black, 1.);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(
                        (7. + a.cos() * 2.5, 8. + a.sin() * 2.5),
                        (7. + a.cos() * 3.8, 8. + a.sin() * 3.8),
                        0.7,
                        Alloy,
                        1.1,
                    );
                }
            }
            if matches!(name, "mechanism_fitted" | "precision_mechanism") {
                c.disk(11., 5., 2.2, Steel, 0.8);
                c.disk(11., 5., 1.6, Iron, 1.3);
                c.line((6., 9.), (11., 5.), 0.5, Steel, 0.8);
                c.bolt(7., 8.);
                c.bolt(11., 5.);
            }
            if name == "precision_mechanism" {
                c.panel([3., 11., 10., 2.], Copper);
                c.rect([4., 11.5, 1., 0.6], Signal, 1.3);
                c.line((4., 2.), (12., 2.), 1., Iron, 1.35);
            }
        }
        "iron_plate" | "copper_plate" | "tinplate" | "nickel_silver_plate" => {
            let mat = match name {
                "copper_plate" => Copper,
                "nickel_silver_plate" => Alloy,
                _ => Iron,
            };
            c.polygon(
                &[(1., 4.), (11., 1.), (15., 10.), (5., 15.), (1., 13.)],
                Steel,
                0.7,
            );
            c.polygon(
                &[(1., 4.), (11., 1.), (15., 10.), (5., 13.)],
                mat,
                if name == "tinplate" { 1.45 } else { 1.1 },
            );
            c.line((2., 4.), (10.5, 1.8), 0.6, mat, 1.4);
            c.line((5., 13.), (14.5, 10.5), 0.8, mat, 0.65);
            c.line((5., 5.), (10., 3.5), 0.25, mat, 1.35);
        }
        _ => {
            let mat = match name {
                "copper_grit" => Copper,
                "tin_grit" => Iron,
                _ => Steel,
            };
            for (x, y, r) in [
                (4., 5., 2.6),
                (10., 4., 2.5),
                (12., 10., 2.8),
                (5., 12., 2.8),
                (7.7, 8., 2.2),
            ] {
                c.polygon(
                    &[
                        (x - r, y),
                        (x - r * 0.4, y - r),
                        (x + r * 0.8, y - r * 0.5),
                        (x + r, y + r * 0.7),
                        (x - r * 0.5, y + r),
                    ],
                    Black,
                    1.,
                );
                c.polygon(
                    &[
                        (x - r * 0.7, y - 0.1),
                        (x - r * 0.3, y - r * 0.8),
                        (x + r * 0.7, y - r * 0.4),
                        (x + r * 0.7, y + r * 0.5),
                        (x - r * 0.3, y + r * 0.65),
                    ],
                    mat,
                    if name == "tin_grit" { 1.45 } else { 1.1 },
                );
                c.line(
                    (x - r * 0.3, y - r * 0.5),
                    (x + r * 0.5, y - r * 0.15),
                    0.4,
                    mat,
                    1.45,
                );
            }
        }
    }
    c.pixels
}
pub fn draw(name: &str, side: usize, is_item: bool) -> Option<Vec<Pixel>> {
    if is_item {
        return ITEMS.contains(&name).then(|| item(name, side));
    }
    let (kind, face) = if let Some(n) = name.strip_suffix("_top") {
        (n, "top")
    } else {
        (name, "side")
    };
    (BLOCKS.contains(&kind) || EXTRA_FACES.contains(&name)).then(|| surface(kind, face, side))
}
