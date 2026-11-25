//! Les petits décors du sol et de la litière (plan nature, lots NM3 à NM7) : feuilles mortes, aiguilles,
//! mousse, cailloux, brindilles, herbes courtes, et les bûches couchées.
use super::{Image, SIZE, scale, seamless_ground, texel_hash};

/// Des taches de feuilles mortes de deux à quatre pixels, dans les teintes données, sur fond transparent.
pub(super) fn leaf_litter(shades: [[f32; 3]; 3], seed: u64) -> Image {
    let mut image = Image::transparent();
    for n in 0..38u64 {
        let h = texel_hash(n as usize, 3, seed);
        let (x, y) = ((h % 16) as usize, ((h >> 8) % 16) as usize);
        let color = scale(
            shades[((h >> 16) % 3) as usize],
            0.85 + (h >> 40) as f32 % 4.0 * 0.07,
        );
        image.set(x, y, color);
        // Une feuille : un pixel et un ou deux voisins, dans un sens tiré au hasard.
        let (dx, dy) = [(1, 0), (0, 1), (1, 1)][((h >> 20) % 3) as usize];
        image.set((x + dx) % SIZE, (y + dy) % SIZE, scale(color, 0.9));
        if (h >> 28).is_multiple_of(3) {
            image.set((x + 2 * dx) % SIZE, (y + 2 * dy) % SIZE, scale(color, 0.8));
        }
    }
    image
}

/// Des aiguilles de conifère : de courts traits fins, bruns et verts sombres.
pub(super) fn needle_litter() -> Image {
    let mut image = Image::transparent();
    let shades = [[0.36, 0.25, 0.13], [0.29, 0.31, 0.14], [0.44, 0.32, 0.18]];
    for n in 0..30u64 {
        let h = texel_hash(n as usize, 5, 6101);
        let (x, y) = ((h % 16) as i32, ((h >> 8) % 16) as i32);
        let color = shades[((h >> 16) % 3) as usize];
        let (dx, dy) = [(1, 0), (0, 1), (1, 1), (1, -1)][((h >> 20) % 4) as usize];
        for k in 0..3 {
            image.plot(x + dx * k, y + dy * k, scale(color, 1.0 - 0.07 * k as f32));
        }
    }
    image
}

/// Le bloc de mousse : un vert profond et duveteux, périodique.
pub(super) fn moss_block() -> Image {
    let base = [0.25, 0.42, 0.15];
    let mut image = seamless_ground(base, 6111, 0.16);
    for y in 0..SIZE {
        for x in 0..SIZE {
            match texel_hash(x, y, 6112) % 11 {
                0 => image.set(x, y, scale(base, 1.3)),
                1 => image.set(x, y, scale(base, 0.72)),
                _ => {}
            }
        }
    }
    image
}

/// Un tapis de mousse : presque toute la case, avec quelques trous où l'on voit le sol.
pub(super) fn moss_carpet() -> Image {
    let base = [0.27, 0.45, 0.16];
    let ground = seamless_ground(base, 6121, 0.18);
    let mut image = Image::transparent();
    for y in 0..SIZE {
        for x in 0..SIZE {
            if !texel_hash(x / 2, y / 2, 6122).is_multiple_of(9) {
                image.pixels[x + y * SIZE] = ground.pixels[x + y * SIZE];
            }
        }
    }
    image
}

/// De petits cailloux gris : des galets de deux ou trois pixels, avec une face claire et une ombre.
pub(super) fn pebbles() -> Image {
    let mut image = Image::transparent();
    for n in 0..9u64 {
        let h = texel_hash(n as usize, 9, 6131);
        let (x, y) = ((h % 14) as usize, ((h >> 8) % 14) as usize);
        let tone = 0.46 + ((h >> 16) % 4) as f32 * 0.06;
        let gray = [tone, tone * 1.0, tone * 1.02];
        image.set(x, y, scale(gray, 1.15));
        image.set(x + 1, y, gray);
        image.set(x, y + 1, scale(gray, 0.85));
        image.set(x + 1, y + 1, scale(gray, 0.7));
        if (h >> 24).is_multiple_of(2) {
            image.set(x + 2, y + 1, scale(gray, 0.75));
        }
    }
    image
}

/// Des brindilles : de fines tiges brunes, qui se croisent parfois.
pub(super) fn twigs() -> Image {
    let mut image = Image::transparent();
    for n in 0..4u64 {
        let h = texel_hash(n as usize, 11, 6141);
        let (mut x, mut y) = ((h % 10) as i32 + 2, ((h >> 8) % 12) as i32 + 2);
        let (dx, dy) = [(1, 0), (1, 1), (1, -1), (0, 1)][((h >> 16) % 4) as usize];
        let tone = 0.85 + ((h >> 20) % 4) as f32 * 0.08;
        for k in 0..(5 + (h >> 24) % 4) as i32 {
            image.plot(x, y, scale([0.36, 0.24, 0.12], tone - 0.03 * k as f32));
            // La tige part parfois d'un cran sur le côté.
            if k % 3 == 2 {
                x += if dy == 0 { 0 } else { 1 };
                y += if dy == 0 { 1 } else { 0 };
            }
            x += dx;
            y += dy;
        }
    }
    image
}

/// Une touffe d'herbe : des brins de `min` à `min + spread` pixels de haut, de la couleur donnée.
pub(super) fn tuft(color: [f32; 3], seed: u64, min: i32, spread: i32, step: usize) -> Image {
    let mut image = Image::transparent();
    for x in (1..15).step_by(step) {
        let h = texel_hash(x, 2, seed);
        let height = min + (h % (spread as u64 + 1)) as i32;
        let lean = ((h >> 8) % 3) as i32 - 1;
        for k in 0..height {
            let px = x as i32 + lean * k / 3;
            image.plot(
                px,
                15 - k,
                scale(color, 0.82 + 0.06 * ((h >> 12) % 5) as f32),
            );
        }
    }
    image
}

/// L'image tournée d'un quart de tour : le fil du bois d'une bûche couchée court en travers.
pub(super) fn rotated(source: &Image) -> Image {
    let mut image = Image::transparent();
    for y in 0..SIZE {
        for x in 0..SIZE {
            image.pixels[x + y * SIZE] = source.pixels[y + (SIZE - 1 - x) * SIZE];
        }
    }
    image
}
