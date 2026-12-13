//! Les deux volumes de bruit des nuages, calculés une fois au lancement. Ils se répètent sans
//! raccord : la forme (Perlin gonflé par des cellules de Worley) et le détail des bords (Worley).

const SHAPE_SIDE: u32 = 64;
const DETAIL_SIDE: u32 = 32;

pub(super) fn shape_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    texture(device, queue, "forme des nuages", SHAPE_SIDE, |p| {
        let perlin = 0.5
            + 0.75 * (perlin(p, 4, 11) * 0.62 + perlin(p, 8, 23) * 0.26 + perlin(p, 16, 37) * 0.12);
        let cells = worley(p, 4, 41) * 0.625 + worley(p, 8, 53) * 0.25 + worley(p, 16, 67) * 0.125;
        // Les cellules gonflent le bruit lisse en bourgeons de cumulus.
        remap(perlin.clamp(0.0, 1.0), cells - 1.0, 1.0)
    })
}

pub(super) fn detail_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    texture(device, queue, "détail des nuages", DETAIL_SIDE, |p| {
        worley(p, 4, 71) * 0.625 + worley(p, 8, 83) * 0.25 + worley(p, 16, 97) * 0.125
    })
}

/// Un cube de `side` voxels, une valeur de 0 à 1 par voxel, une tranche par thread ou presque.
fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    side: u32,
    value: impl Fn([f32; 3]) -> f32 + Sync,
) -> wgpu::TextureView {
    let mut texels = vec![0u8; (side * side * side) as usize];
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let slice = (side * side) as usize;
    let per_thread = (side as usize).div_ceil(threads) * slice;
    std::thread::scope(|scope| {
        for (chunk, part) in texels.chunks_mut(per_thread).enumerate() {
            let value = &value;
            scope.spawn(move || {
                for (index, texel) in part.iter_mut().enumerate() {
                    let index = (chunk * per_thread + index) as u32;
                    let p = [index % side, index / side % side, index / (side * side)]
                        .map(|c| (c as f32 + 0.5) / side as f32);
                    *texel = (value(p).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            });
        }
    });
    let size = wgpu::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: side,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &texels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side),
            rows_per_image: Some(side),
        },
        size,
    );
    texture.create_view(&Default::default())
}

fn remap(value: f32, low: f32, high: f32) -> f32 {
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

/// Trois nombres de 0 à 1 propres à une case du réseau (périodique).
fn hash(cell: [i32; 3], period: i32, salt: u32) -> [f32; 3] {
    let [x, y, z] = cell.map(|c| c.rem_euclid(period) as u32);
    let mut bits = x
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(y.wrapping_mul(0xd816_3841))
        .wrapping_add(z.wrapping_mul(0xcb1a_b31f))
        ^ salt.wrapping_mul(0x9e37_79b9);
    [(); 3].map(|()| {
        bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
        bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
        bits ^= bits >> 16;
        (bits >> 8) as f32 / 16_777_216.0
    })
}

/// Bruit de gradient, à peu près de -1 à 1.
fn perlin(p: [f32; 3], period: i32, salt: u32) -> f32 {
    let p = p.map(|c| c * period as f32);
    let cell = p.map(|c| c.floor() as i32);
    let f = [0, 1, 2].map(|axis| p[axis] - p[axis].floor());
    let ease = f.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let mut sum = 0.0;
    for corner in 0..8 {
        let o = [corner & 1, corner >> 1 & 1, corner >> 2];
        let gradient =
            hash([0, 1, 2].map(|axis| cell[axis] + o[axis]), period, salt).map(|g| g * 2.0 - 1.0);
        let mut weight = 1.0;
        let mut dot = 0.0;
        for axis in 0..3 {
            dot += gradient[axis] * (f[axis] - o[axis] as f32);
            weight *= if o[axis] == 1 {
                ease[axis]
            } else {
                1.0 - ease[axis]
            };
        }
        sum += dot * weight;
    }
    sum
}

/// Bruit cellulaire inversé : 1 au cœur d'une cellule, 0 loin de tout point.
fn worley(p: [f32; 3], period: i32, salt: u32) -> f32 {
    let p = p.map(|c| c * period as f32);
    let cell = p.map(|c| c.floor() as i32);
    let mut nearest = 1.0f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let other = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let point = hash(other, period, salt);
                let distance: f32 = (0..3)
                    .map(|a| (other[a] as f32 + point[a] - p[a]).powi(2))
                    .sum();
                nearest = nearest.min(distance);
            }
        }
    }
    1.0 - nearest.sqrt()
}
