//! Les textures des blocs : la mise en page du groupe, le tableau de textures avec ses mipmaps
//! (calculés à la main : voir `downsample`), et la création du groupe de liaison.

use super::*;

pub(super) fn block_texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("block textures"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

/// Crée le tableau de textures (couche 0 blanche, puis `layers`) avec ses mipmaps.
pub(super) fn create_texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    layers: &[Vec<u8>],
) -> wgpu::BindGroup {
    let side = layers
        .iter()
        .filter_map(|l| texture_side(l))
        .max()
        .unwrap_or(TEXTURE_SIZE);
    let mips = side.ilog2() + 1;
    let pixels = (side * side * 4) as usize;
    let white = vec![255u8; pixels];
    let all: Vec<&[u8]> = std::iter::once(white.as_slice())
        .chain(layers.iter().map(|l| l.as_slice()))
        .collect();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("block textures"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: all.len() as u32,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // sRGB : les PNG sont en sRGB, le GPU les reconvertit en linéaire à la lecture.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, data) in all.iter().enumerate() {
        // Une image de la mauvaise taille est remplacée par du blanc plutôt que de planter.
        let mut level: Vec<u8> = if data.len() == pixels {
            data.to_vec()
        } else {
            white.clone()
        };
        let mut size = side;
        for mip in 0..mips {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &level,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size * 4),
                    rows_per_image: Some(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
            level = downsample(&level, size);
            size /= 2;
        }
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let realistic = side == 128;
    let filter = if realistic {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("block sampler"),
        // `Repeat` : la texture se répète sur les grands quads du greedy.
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        // Le filtrage anisotrope garde le détail le long des surfaces vues de biais,
        // avec des mipmaps pour éviter le scintillement. Les autres packs gardent leurs pixels.
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: if realistic { 8 } else { 1 },
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("block textures"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

/// Le niveau de mipmap suivant : chaque pixel est la moyenne d'un carré de 2 × 2.
pub(super) fn downsample(pixels: &[u8], size: u32) -> Vec<u8> {
    let half = (size / 2).max(1);
    let mut out = vec![0u8; (half * half * 4) as usize];
    // L'atlas est sRGB. Les texels transparents ne doivent pas noircir le feuillage.
    static LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    for y in 0..half {
        for x in 0..half {
            let mut rgb = [0.; 3];
            let mut alpha = 0u32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i =
                    (((2 * y + dy).min(size - 1) * size + (2 * x + dx).min(size - 1)) * 4) as usize;
                let weight = pixels[i + 3];
                alpha += u32::from(weight);
                for c in 0..3 {
                    rgb[c] += LINEAR[pixels[i + c] as usize] * f32::from(weight);
                }
            }
            let i = ((x + y * half) * 4) as usize;
            if alpha > 0 {
                for c in 0..3 {
                    let mean = rgb[c] / alpha as f32;
                    let hi = LINEAR.partition_point(|&v| v < mean).min(255);
                    let lo = hi.saturating_sub(1);
                    out[i + c] = if mean - LINEAR[lo] < LINEAR[hi] - mean {
                        lo
                    } else {
                        hi
                    } as u8;
                }
            }
            out[i + 3] = ((alpha + 2) / 4) as u8;
        }
    }
    out
}

#[cfg(test)]
mod texture_pack_tests {
    use super::*;

    #[test]
    fn mipmaps_preserve_leaf_color_and_linear_light() {
        let green = [36, 146, 80, 255];
        let masked = [green, [0; 4], [0; 4], [0; 4]].concat();
        assert_eq!(downsample(&masked, 2), [36, 146, 80, 64]);
        let contrast = [[0, 0, 0, 255], [255; 4], [0, 0, 0, 255], [255; 4]].concat();
        assert_eq!(downsample(&contrast, 2), [188, 188, 188, 255]);
    }

    #[test]
    fn rgba_sizes_and_the_full_mip_chain_keep_the_128_pixel_image() {
        let mut data = [180, 90, 30, 255].repeat(128 * 128);
        assert_eq!(texture_side(&data), Some(128));
        for side in [128, 64, 32, 16, 8, 4, 2, 1] {
            assert_eq!(data.len(), side * side * 4);
            assert!(
                data.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [180, 90, 30, 255])
            );
            data = downsample(&data, side as u32);
        }
        assert_eq!(texture_side(&[0; 16384]), Some(64));
        assert_eq!(texture_side(&[0; 4096]), Some(32));
        assert_eq!(texture_side(&[0; 1024]), Some(16));
        assert_eq!(texture_side(&[0; 4]), None);
    }

    #[test]
    fn texture_packs_validate_the_sampler_and_mip_chain_without_a_gpu() {
        let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        check_texture_packs(&device, &queue);
    }

    #[test]
    #[ignore = "nécessite un adaptateur GPU pour vérifier les quatre résolutions"]
    fn gpu_texture_packs_upload_all_mips_and_can_return_to_16() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .expect("adaptateur GPU");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("périphérique GPU");
        check_texture_packs(&device, &queue);
    }

    fn check_texture_packs(device: &wgpu::Device, queue: &wgpu::Queue) {
        let layout = block_texture_layout(device);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for side in [16, 32, 64, 128, 16] {
            let layers = vec![[120, 180, 90, 255].repeat(side * side); 3];
            let _binding = create_texture_bind_group(device, queue, &layout, &layers);
            queue.submit([]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(pollster::block_on(scope.pop()).is_none());
    }
}
