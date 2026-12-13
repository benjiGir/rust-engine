//! Mesure du coût GPU du ciel (passe des nuages puis passe du ciel) sur plusieurs vues et temps.
//! `cargo test --release -p engine_render sky_gpu_cost -- --ignored --nocapture`

use glam::Vec3;

use super::*;

const SIZE: [u32; 2] = [1920, 1200];
const BATCHES: usize = 30;
const PER_BATCH: usize = 20;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[test]
#[ignore = "mesure sur un vrai GPU, à lancer à la main"]
fn sky_gpu_cost() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut sky = SkyPass::new(&device, &queue, FORMAT, DEPTH);
    let target = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SIZE[0],
                    height: SIZE[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let pixels = target(FORMAT);
    let depth = target(DEPTH);
    // (nom, hauteur de l'œil, inclinaison, couverture, hauteur du soleil)
    let views = [
        ("jour, horizon", 80.0, 0.15, 0.0, 0.8),
        ("jour, en l'air", 80.0, 1.2, 0.0, 0.8),
        ("couchant", 80.0, 0.2, 0.0, 0.05),
        ("orage", 80.0, 0.35, 1.0, 0.6),
        ("nuit", 80.0, 0.5, 0.0, -0.7),
        ("dans les nuages", 240.0, 0.0, 0.3, 0.6),
        ("au-dessus", 320.0, -0.5, 0.0, 0.6),
    ];
    println!("\n{SIZE:?}, ms : par image (nuages + ciel) : médiane / pire lot");
    for (name, height, pitch, overcast, sun_y) in views {
        let camera = Camera {
            position: Vec3::new(0.0, height, 0.0),
            pitch,
            ..Camera::default()
        };
        let mut times = Vec::new();
        for batch in 0..BATCHES + 2 {
            sky.prepare(
                &camera,
                SIZE[0] as f32 / SIZE[1] as f32,
                Sun {
                    direction: Vec3::new((1.0f32 - sun_y * sun_y).sqrt(), sun_y, 0.2).normalize(),
                    ..Sun::default()
                },
                Sky {
                    overcast,
                    flash: 0.0,
                    time: 0.0,
                    drift: [batch as f32 * 3.0, 0.0],
                    seed: 7,
                    zenith: [0.0; 4],
                },
                [0.40, 0.62, 0.78, 0.0],
            );
            let mut encoder = device.create_command_encoder(&Default::default());
            for _ in 0..PER_BATCH {
                sky.encode_clouds(&device, &queue, &mut encoder, SIZE, None);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &pixels,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                sky.draw(&mut pass);
            }
            let start = std::time::Instant::now();
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            if batch >= 2 {
                times.push(start.elapsed().as_secs_f64() * 1000.0 / PER_BATCH as f64);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{name:<16} {:.2} / {:.2}",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
