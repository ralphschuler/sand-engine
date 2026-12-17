use sand_engine::{MaterialCatalogV2, MaterialWorld};
use std::{
    future::Future,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};
use wgpu::{util::DeviceExt, *};

struct Thread(std::thread::Thread);
impl Wake for Thread {
    fn wake(self: Arc<Self>) {
        self.0.unpark()
    }
}
fn wait<T>(f: impl Future<Output = T>) -> T {
    let w = Waker::from(Arc::new(Thread(std::thread::current())));
    let mut f = std::pin::pin!(f);
    loop {
        match f.as_mut().poll(&mut Context::from_waker(&w)) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park(),
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, left, right] = args.as_slice() else {
        return Err("expected materials.json left:id right:id".into());
    };
    let bytes = std::fs::read(path)?;
    let catalog = MaterialCatalogV2::from_json(path, &bytes)?;
    let volume = serde_json::from_slice::<serde_json::Value>(&bytes)?["cellVolumeM3"]
        .as_f64()
        .ok_or("missing volume")?;
    let properties = |id: &str| -> Result<_, &'static str> {
        let m = catalog.element(id).ok_or("unknown element")?;
        let k = m.thermal["conductivityWPerMK"]
            .as_f64()
            .ok_or("missing conductivity")?;
        let c = m.thermal["specificHeatJPerKgK"]
            .as_f64()
            .ok_or("missing heat capacity")?
            * volume
            * m.physics.density_kg_per_m3;
        Ok((k, c))
    };
    let (a, ca) = properties(left)?;
    let (b, cb) = properties(right)?;
    let conductance = if a + b == 0. {
        0.
    } else {
        2. * a * b / (a + b) * volume.cbrt() * catalog.tick_seconds()
    };
    let transfer = conductance.min(0.125 / (1. / ca + 1. / cb));
    // Only bounded numeric coefficients enter WGSL. No mod-provided code or identifiers.
    let source = format!(
        r#"
 @group(0) @binding(0) var<storage,read_write> pairs:array<vec2<f32>>;
 @compute @workgroup_size(64)
 fn heat(@builtin(global_invocation_id) id:vec3<u32>){{
 if(id.x>=arrayLength(&pairs)){{return;}}
 let t=pairs[id.x];
 pairs[id.x]=t+(t.x-t.y)*vec2<f32>(-{:.9e},{:.9e});
 }}"#,
        transfer / ca,
        transfer / cb
    );
    let instance = Instance::new(&InstanceDescriptor {
        backends: Backends::VULKAN,
        ..Default::default()
    });
    let adapter = wait(instance.request_adapter(&Default::default()))?;
    println!("{:?}", adapter.get_info());
    let (device, queue) = wait(adapter.request_device(&Default::default()))?;
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("heat"),
        compilation_options: Default::default(),
        cache: None,
    });
    let input = [100f32, 20., 20., 100., 20., 20.];
    let bytes: Vec<_> = input.iter().flat_map(|x| x.to_le_bytes()).collect();
    let buffer = device.create_buffer_init(&util::BufferInitDescriptor {
        label: None,
        contents: &bytes,
        usage: BufferUsages::VERTEX | BufferUsages::STORAGE | BufferUsages::COPY_SRC,
    });
    let output = device.create_buffer(&BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&buffer, 0, &output, 0, buffer.size());
    // Draw the same buffer as six one-pixel points without a CPU round trip.
    let shader = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(
            r#"
struct Point {
    @builtin(position) pos: vec4<f32>,
    @location(0) heat: f32,
}
@vertex fn vertex(@builtin(vertex_index) i:u32,@location(0) t:f32)->Point {
    return Point(vec4<f32>((f32(i)+0.5)/3.0-1.0,0.,0.,1.),t/100.);
}
@fragment fn fragment(p:Point)->@location(0) vec4<f32>{
    return vec4<f32>(p.heat,0.,1.-p.heat,1.);
}
"#
            .into(),
        ),
    });
    let format = TextureFormat::Rgba8Unorm;
    let render = device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[VertexBufferLayout {
                array_stride: 4,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32],
            }],
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::PointList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview: None,
        cache: None,
    });
    let size = Extent3d {
        width: 6,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&render);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, 0..1);
    }
    let pixels = device.create_buffer(&BufferDescriptor {
        label: None,
        size: 24,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &pixels,
            layout: Default::default(),
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    output
        .slice(..)
        .map_async(MapMode::Read, move |r| tx.send(r).unwrap());
    device.poll(PollType::Wait)?;
    rx.recv()??;
    let (tx, rx) = std::sync::mpsc::channel();
    pixels
        .slice(..)
        .map_async(MapMode::Read, move |r| tx.send(r).unwrap());
    device.poll(PollType::Wait)?;
    rx.recv()??;
    let colors = pixels.slice(..).get_mapped_range();
    println!("RGBA {:?}", &colors[..]);
    let mut world = MaterialWorld::new(2, 9, catalog)?;
    for (i, t) in input.iter().enumerate() {
        world.place(
            i % 2,
            i / 2 * 4,
            if i % 2 == 0 { left } else { right },
            *t as f64,
        )?;
    }
    world.step();
    for (i, raw) in output
        .slice(..)
        .get_mapped_range()
        .chunks_exact(4)
        .enumerate()
    {
        let gpu = f32::from_le_bytes(raw.try_into()?) as f64;
        let cpu = world
            .field(i % 2, i / 2 * 4, "core:temperatureC")
            .unwrap()
            .as_f64()
            .unwrap();
        println!("GPU {gpu} CPU {cpu}");
        let red = (cpu * 2.55).round() as u8;
        assert!(colors[i * 4].abs_diff(red) <= 1);
        assert!(colors[i * 4 + 2].abs_diff(255 - red) <= 1);
        assert_eq!(colors[i * 4 + 3], 255);
        assert!((gpu - cpu).abs() < 0.00001);
    }
    Ok(())
}
