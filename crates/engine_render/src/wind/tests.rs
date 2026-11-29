use super::*;

/// Des points loin les uns des autres, dont certains très loin de l'origine et en négatif.
fn points() -> Vec<Vec2> {
    (0..256)
        .map(|i| {
            let i = i as f32;
            // Un point sur cinq est à des milliers de blocs de l'origine.
            let far: f32 = if (i as u32).is_multiple_of(5) {
                20_000.0
            } else {
                0.0
            };
            Vec2::new(i * 13.37 - 900.0 + far, 700.0 - i * 7.91 - far)
        })
        .collect()
}

#[test]
fn gusts_stay_in_range_and_cover_calm_and_full_blows() {
    let wind = Wind::default();
    let gusts: Vec<f32> = (0..4000)
        .map(|i| wind.gust(Vec2::new((i % 200) as f32 * 5.0, (i / 200) as f32 * 31.0)))
        .collect();
    assert!(gusts.iter().all(|g| (0.0..=1.0).contains(g)));
    let calm = gusts.iter().filter(|g| **g < 0.1).count();
    let blowing = gusts.iter().filter(|g| **g > 0.9).count();
    assert!(
        calm > 200 && blowing > 200,
        "{calm} calmes, {blowing} forts"
    );
}

#[test]
fn gusts_travel_without_a_jump_when_the_path_wraps() {
    for p in points() {
        let before = gust(p, Vec2::new(WIND_PERIOD - 0.001, 12.0));
        let after = gust(p, Vec2::new(0.001, 12.0));
        assert!((before - after).abs() < 0.02, "{p} : {before} puis {after}");
    }
}

#[test]
fn a_gust_moves_with_the_air() {
    // Les grands fronts suivent l'air : après un petit pas, la rafale en aval ressemble à celle
    // qu'on avait en amont bien plus qu'au hasard.
    let step = Vec2::new(2.0, 0.0);
    let (mut followed, mut stayed) = (0.0, 0.0);
    for p in points() {
        followed += (gust(p + step, step) - gust(p, Vec2::ZERO)).abs();
        stayed += (gust(p + Vec2::new(0.0, 40.0), step) - gust(p, Vec2::ZERO)).abs();
    }
    assert!(followed < stayed * 0.5, "{followed} contre {stayed}");
}

#[test]
fn no_wind_carries_nothing_and_a_storm_pushes_downwind() {
    let still = Wind {
        strength: 0.0,
        ..Wind::default()
    };
    assert_eq!(still.velocity(Vec2::new(3.0, 4.0)), Vec2::ZERO);
    let storm = Wind {
        direction: std::f32::consts::FRAC_PI_2,
        strength: 1.0,
        ..Wind::default()
    };
    let v = storm.velocity(Vec2::new(3.0, 4.0));
    assert!(v.y >= 2.0 && v.x.abs() < 1e-5, "{v}");
}

#[test]
#[ignore = "nécessite un adaptateur GPU ; compare wind.wgsl à sa copie en Rust"]
fn the_shader_and_the_cpu_feel_the_same_gust() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let source = format!(
        "{}
         @group(0) @binding(0) var<storage, read> inputs: array<vec4<f32>>;
         @group(0) @binding(1) var<storage, read_write> outputs: array<f32>;
         @compute @workgroup_size(64)
         fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
             if id.x < arrayLength(&inputs) {{
                 outputs[id.x] = wind_gust(inputs[id.x].xy, inputs[id.x].zw);
             }}
         }}",
        include_str!("../wind.wgsl")
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let inputs: Vec<[f32; 4]> = points()
        .iter()
        .enumerate()
        .map(|(i, p)| [p.x, p.y, (i as f32 * 97.3) % WIND_PERIOD, i as f32 * 3.1])
        .collect();
    let bytes = (inputs.len() * 4) as u64;
    let buffer = |size, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let source_buffer = buffer(
        bytes * 4,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let result = buffer(
        bytes,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    );
    let readback = buffer(
        bytes,
        wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
    );
    queue.write_buffer(&source_buffer, 0, bytemuck::cast_slice(&inputs));
    let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: source_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: result.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &binding, &[]);
        pass.dispatch_workgroups(inputs.len().div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&result, 0, &readback, 0, bytes);
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = slice.get_mapped_range().unwrap();
    let gpu: &[f32] = bytemuck::cast_slice(&data);
    for (input, &seen) in inputs.iter().zip(gpu) {
        let expected = gust(Vec2::new(input[0], input[1]), Vec2::new(input[2], input[3]));
        assert!(
            (seen - expected).abs() < 0.01,
            "{input:?} : GPU {seen}, CPU {expected}"
        );
    }
}
