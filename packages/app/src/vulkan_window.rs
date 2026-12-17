//! Vulkan presentation for the v2 host. Physics is still computed by the CPU.
use std::{
    future::Future,
    io,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};
use wgpu::*;
use winit::window::Window;

fn bad(s: impl std::fmt::Display) -> io::Error {
    io::Error::other(s.to_string())
}
struct Thread(std::thread::Thread);
impl Wake for Thread {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}
fn wait<T>(f: impl Future<Output = T>) -> T {
    let w = Waker::from(Arc::new(Thread(std::thread::current())));
    let mut f = std::pin::pin!(f);
    loop {
        match f.as_mut().poll(&mut Context::from_waker(&w)) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}
/// Convert packed 0xRRGGBB pixels to opaque RGBA for texture upload.
pub fn rgba_bytes(width: usize, height: usize, pixels: &[u32]) -> io::Result<Vec<u8>> {
    let count = width
        .checked_mul(height)
        .filter(|n| *n > 0 && *n == pixels.len())
        .ok_or_else(|| bad("invalid frame dimensions"))?;
    let len = count.checked_mul(4).ok_or_else(|| bad("frame too large"))?;
    let mut out = Vec::with_capacity(len);
    for &p in pixels {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
    }
    Ok(out)
}

pub struct VulkanWindow {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    pipeline: RenderPipeline,
    group: BindGroup,
    texture: Texture,
    width: u32,
    height: u32,
}
impl VulkanWindow {
    pub fn new(window: Arc<Window>, width: usize, height: usize) -> io::Result<Self> {
        let width = u32::try_from(width).map_err(bad)?;
        let height = u32::try_from(height).map_err(bad)?;
        if width == 0 || height == 0 {
            return Err(bad("empty frame"));
        }
        let instance = Instance::new(&InstanceDescriptor {
            backends: Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone()).map_err(bad)?;
        let adapter = wait(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(bad)?;
        eprintln!("Vulkan window adapter: {:?}", adapter.get_info());
        let (device, queue) = wait(adapter.request_device(&Default::default())).map_err(bad)?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| bad("no Vulkan surface configuration"))?;
        let caps = surface.get_capabilities(&adapter);
        config.format = caps
            .formats
            .iter()
            .copied()
            .find(TextureFormat::is_srgb)
            .ok_or_else(|| bad("Vulkan surface does not support sRGB"))?;
        surface.configure(&device, &config);
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("mod-frame"),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let shader=device.create_shader_module(ShaderModuleDescriptor{label:Some("mod-blit"),source:ShaderSource::Wgsl(r#"
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var frame_sampler: sampler;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> }
@vertex fn vertex(@builtin(vertex_index) i:u32)->Out {
 var p=array<vec2<f32>,3>(vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
 let v=p[i]; return Out(vec4(v,0.,1.),vec2((v.x+1.)*0.5,(1.-v.y)*0.5));
}
@fragment fn fragment(in:Out)->@location(0) vec4<f32> {return textureSample(frame,frame_sampler,in.uv);}
"#.into())});
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("mod-present"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            multiview: None,
            cache: None,
        });
        let view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            ..Default::default()
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        });
        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            group,
            texture,
            width,
            height,
        })
    }
    pub fn present(&mut self, pixels: &[u32], width: u32, height: u32) -> io::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        if self.config.width != width || self.config.height != height {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
        let bytes = rgba_bytes(self.width as usize, self.height as usize, pixels)?;
        self.queue.write_texture(
            self.texture.as_image_copy(),
            &bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * 4),
                rows_per_image: Some(self.height),
            },
            Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                self.surface.get_current_texture().map_err(bad)?
            }
            Err(e) => return Err(bad(e)),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}
