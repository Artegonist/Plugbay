//! Iced-native mesh widget. Static geometry is uploaded once. Each visible
//! pose has a depth-tested MSAA render target, reused across unrelated redraws.
use super::*;
use iced::{
    Rectangle, Renderer,
    advanced::{self, Layout, Widget, layout, mouse, widget::Tree},
    wgpu::{self as gpu, util::DeviceExt},
    widget::shader,
};
use iced_renderer::wgpu::primitive::Renderer as _;
use std::{collections::HashMap, io::Read};

// Models in one family share GPU geometry and the matching software poster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Art {
    Redmi,
    Freebuds,
    Cmf,
    Sony,
    Watch,
    Ear2,
    EarA,
    Ear,
    CmfPair,
    Buds,
    Galaxy,
    Blade,
    Clip,
    Neckband,
    Headset,
}
impl From<Model> for Art {
    fn from(model: Model) -> Self {
        use Model::*;
        match model {
            RedmiBuds8Pro => Self::Redmi,
            CmfWatch2Pro => Self::Watch,
            CmfBuds2Pro => Self::Cmf,
            CmfBuds | CmfBudsPro | CmfBuds2 => Self::CmfPair,
            SonyXm4 | SonyXm5 | SonyXm6 | SonyCh520 | SonyCh720N => Self::Sony,
            NothingEar2 => Self::Ear2,
            NothingEarA => Self::EarA,
            NothingEar2024 => Self::Ear,
            HuaweiFreeBuds5i | HuaweiFreeBuds4i | HuaweiFreeBuds6i | HuaweiFreeBuds7i => {
                Self::Freebuds
            }
            HuaweiFreeClip | HuaweiFreeClip2 => Self::Clip,
            JblWaveBuds2 | TozoNc9Pro | GalaxyBuds | GalaxyOn | GalaxyLive | GalaxyPro
            | Galaxy2 | Galaxy2Pro | GalaxyFe | GalaxyCore => Self::Galaxy,
            Galaxy3 | Galaxy3Pro | Galaxy3Fe | Galaxy4 | Galaxy4Pro => Self::Blade,
            _ => match model.form() {
                plugbay_core::Form::Neckband => Self::Neckband,
                plugbay_core::Form::Headphones => Self::Headset,
                _ => Self::Buds,
            },
        }
    }
}
impl Art {
    fn mesh(self) -> &'static [u8] {
        match self {
            Self::Redmi => include_bytes!("../../assets/devices/redmi.mesh"),
            Self::Freebuds => include_bytes!("../../assets/devices/freebuds.mesh"),
            Self::Cmf => include_bytes!("../../assets/devices/cmf.mesh"),
            Self::Sony => include_bytes!("../../assets/devices/sony.mesh"),
            Self::Watch => include_bytes!("../../assets/devices/watch.mesh"),
            Self::Ear2 => include_bytes!("../../assets/devices/ear2.mesh"),
            Self::EarA => include_bytes!("../../assets/devices/ear-a.mesh"),
            Self::Ear => include_bytes!("../../assets/devices/ear.mesh"),
            Self::CmfPair => include_bytes!("../../assets/devices/cmf-pair.mesh"),
            Self::Buds => include_bytes!("../../assets/devices/buds.mesh"),
            Self::Galaxy => include_bytes!("../../assets/devices/galaxy.mesh"),
            Self::Blade => include_bytes!("../../assets/devices/blade.mesh"),
            Self::Clip => include_bytes!("../../assets/devices/clip.mesh"),
            Self::Neckband => include_bytes!("../../assets/devices/neckband.mesh"),
            Self::Headset => include_bytes!("../../assets/devices/headset.mesh"),
        }
    }
    pub(super) fn poster(self, finish: Finish) -> &'static advanced::image::Handle {
        macro_rules! poster {
            ($file:literal) => {{
                static IMAGE: std::sync::LazyLock<advanced::image::Handle> =
                    std::sync::LazyLock::new(|| {
                        advanced::image::Handle::from_bytes(
                            include_bytes!(concat!("../../assets/devices/", $file, ".webp"))
                                .as_slice(),
                        )
                    });
                &IMAGE
            }};
        }
        match self {
            Self::Redmi if finish == Finish::Obsidian => poster!("redmi-black"),
            Self::Redmi if finish == Finish::Cloud => poster!("redmi-white"),
            Self::Redmi => poster!("redmi-blue"),
            Self::Watch if finish == Finish::Ash => poster!("watch-ash"),
            Self::Watch if finish == Finish::Orange => poster!("watch-orange"),
            Self::Freebuds => poster!("freebuds"),
            Self::Cmf => poster!("cmf"),
            Self::Sony => poster!("sony"),
            Self::Watch => poster!("watch-graphite"),
            Self::Ear2 => poster!("ear2"),
            Self::EarA => poster!("ear-a"),
            Self::Ear => poster!("ear"),
            Self::CmfPair => poster!("cmf-pair"),
            Self::Buds => poster!("buds"),
            Self::Galaxy => poster!("galaxy"),
            Self::Blade => poster!("blade"),
            Self::Clip => poster!("clip"),
            Self::Neckband => poster!("neckband"),
            Self::Headset => poster!("headset"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pose {
    pub id: DeviceId,
    pub model: Art,
    pub size: f32,
    pub matrices: [[f32; 16]; 4],
    pub opacity: [f32; 4],
    pub strap: [f32; 4],
    pub finish: Finish,
    pub interactive: bool,
    pub software: bool,
}
impl Widget<Message, IcedTheme, Renderer> for Pose {
    fn size(&self) -> Size<iced::Length> {
        Size::new(self.size.into(), self.size.into())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
    }
    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &IcedTheme,
        _: &advanced::renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        match renderer {
            Renderer::Primary(r) => r.draw_primitive(bounds, self.clone()),
            Renderer::Secondary(r) => {
                use advanced::image::{Image, Renderer as _};
                r.draw_image(Image::new(self.model.poster(self.finish)), bounds, bounds);
            }
        }
    }
    fn update(
        &mut self,
        _: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        _: &mut dyn advanced::Clipboard,
        shell: &mut advanced::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.software {
            return;
        }
        if matches!(renderer, Renderer::Secondary(_)) {
            shell.publish(Message::Software);
            return;
        }
        if !self.interactive {
            return;
        }
        if let iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && cursor.is_over(*viewport)
            && let Some(pos) = cursor.position_over(layout.bounds())
        {
            shell.publish(Message::Grab(pos));
            shell.capture_event();
        }
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.interactive && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}
struct Mesh {
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
    count: u32,
}
impl Mesh {
    fn load(device: &gpu::Device, model: Art) -> Self {
        let bytes = model.mesh();
        let mut raw = Vec::new();
        // These immutable include_bytes! assets are checked against the GPU
        // layout by bundled_assets_match_the_gpu_layout, without a GPU.
        flate2::read::ZlibDecoder::new(bytes)
            .read_to_end(&mut raw)
            .expect("bundled mesh");
        let n = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
        let (points, triangles) = raw[4..].split_at(n * 16);
        let buffer = |contents, usage| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(points, gpu::BufferUsages::VERTEX),
            indices: buffer(triangles, gpu::BufferUsages::INDEX),
            count: triangles.len() as u32 / 4,
        }
    }
}
struct Target {
    size: u32,
    depth: gpu::TextureView,
    color: gpu::TextureView,
    resolved: gpu::TextureView,
    uniforms: gpu::Buffer,
    bind: gpu::BindGroup,
    display: gpu::BindGroup,
    pose: Option<Pose>,
    used: bool,
}
pub(super) struct Studio {
    scene: gpu::RenderPipeline,
    display: gpu::RenderPipeline,
    dial: gpu::TextureView,
    sampler: gpu::Sampler,
    meshes: HashMap<Art, Mesh>,
    targets: HashMap<(DeviceId, u32), Target>,
}
const COLOR: gpu::TextureFormat = gpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth24Plus;
const SAMPLES: u32 = 4;
fn texture(
    size: u32,
    height: u32,
    format: gpu::TextureFormat,
    sample_count: u32,
    usage: gpu::TextureUsages,
) -> gpu::TextureDescriptor<'static> {
    gpu::TextureDescriptor {
        label: None,
        size: gpu::Extent3d {
            width: size,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: gpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    }
}
impl shader::Pipeline for Studio {
    fn new(device: &gpu::Device, queue: &gpu::Queue, format: gpu::TextureFormat) -> Self {
        let module = device.create_shader_module(gpu::include_wgsl!("studio.wgsl"));
        let attributes = gpu::vertex_attr_array![0=>Sint16x4,1=>Sint8x4,2=>Unorm16x2];
        let layout = [gpu::VertexBufferLayout {
            array_stride: 16,
            step_mode: gpu::VertexStepMode::Vertex,
            attributes: &attributes,
        }];
        let pipeline = |is_scene: bool| {
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: gpu::VertexState {
                    module: &module,
                    entry_point: Some(if is_scene { "mesh" } else { "quad" }),
                    compilation_options: Default::default(),
                    buffers: if is_scene { &layout } else { &[] },
                },
                primitive: Default::default(),
                depth_stencil: is_scene.then_some(gpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: gpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: gpu::MultisampleState {
                    count: if is_scene { SAMPLES } else { 1 },
                    ..Default::default()
                },
                fragment: Some(gpu::FragmentState {
                    module: &module,
                    entry_point: Some(if is_scene { "studio" } else { "compose" }),
                    compilation_options: Default::default(),
                    targets: &[Some(gpu::ColorTargetState {
                        format: if is_scene { COLOR } else { format },
                        // Keep only the closest surface while a part fades;
                        // blending its triangles exposes internal faces.
                        blend: (!is_scene).then_some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        // The same asset test decodes this immutable image with our enabled codecs.
        let image = image::load_from_memory(include_bytes!("../../assets/devices/dial.webp"))
            .expect("bundled dial")
            .to_rgba8();
        let dial = device
            .create_texture_with_data(
                queue,
                &texture(
                    image.width(),
                    image.height(),
                    COLOR,
                    1,
                    gpu::TextureUsages::TEXTURE_BINDING,
                ),
                gpu::util::TextureDataOrder::LayerMajor,
                &image,
            )
            .create_view(&Default::default());
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            min_filter: gpu::FilterMode::Linear,
            mag_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            scene: pipeline(true),
            display: pipeline(false),
            dial,
            sampler,
            meshes: HashMap::new(),
            targets: HashMap::new(),
        }
    }
    fn trim(&mut self) {
        self.targets.retain(|_, t| std::mem::take(&mut t.used));
    }
}
impl Studio {
    fn target(&self, device: &gpu::Device, size: u32) -> Target {
        use gpu::{BindGroupEntry as Entry, BindingResource as Resource, TextureUsages as Usage};
        let view = |format, samples, usage| {
            device
                .create_texture(&texture(size, size, format, samples, usage))
                .create_view(&Default::default())
        };
        let depth = view(DEPTH, SAMPLES, Usage::RENDER_ATTACHMENT);
        let color = view(COLOR, SAMPLES, Usage::RENDER_ATTACHMENT);
        let resolved = view(COLOR, 1, Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING);
        let uniforms = device.create_buffer(&gpu::BufferDescriptor {
            label: None,
            size: 288,
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let sampler = Entry {
            binding: 1,
            resource: Resource::Sampler(&self.sampler),
        };
        let bind = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &self.scene.get_bind_group_layout(0),
            entries: &[
                Entry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                sampler.clone(),
                Entry {
                    binding: 2,
                    resource: Resource::TextureView(&self.dial),
                },
            ],
        });
        let display = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &self.display.get_bind_group_layout(0),
            entries: &[
                sampler,
                Entry {
                    binding: 2,
                    resource: Resource::TextureView(&resolved),
                },
            ],
        });
        Target {
            size,
            depth,
            color,
            resolved,
            uniforms,
            bind,
            display,
            pose: None,
            used: true,
        }
    }
}
impl shader::Primitive for Pose {
    type Pipeline = Studio;
    fn prepare(
        &self,
        p: &mut Studio,
        device: &gpu::Device,
        queue: &gpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        let size = (bounds.height * viewport.scale_factor())
            .round()
            .clamp(32., 1024.) as u32;
        let key = (self.id.clone(), self.size.to_bits());
        if p.targets.get(&key).is_none_or(|target| target.size != size) {
            p.targets.insert(key.clone(), p.target(device, size));
        }
        let Some(target) = p.targets.get_mut(&key) else {
            return;
        };
        target.used = true;
        if target.pose.as_ref() == Some(self) {
            return;
        }
        target.pose = Some(self.clone());
        let mesh = p
            .meshes
            .entry(self.model)
            .or_insert_with(|| Mesh::load(device, self.model));
        queue.write_buffer(&target.uniforms, 0, bytemuck::cast_slice(&self.matrices));
        queue.write_buffer(&target.uniforms, 256, bytemuck::cast_slice(&self.strap));
        queue.write_buffer(&target.uniforms, 272, bytemuck::cast_slice(&self.opacity));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved),
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                        store: gpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&p.scene);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), gpu::IndexFormat::Uint32);
            pass.set_bind_group(0, &target.bind, &[]);
            pass.draw_indexed(0..mesh.count, 0, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
    fn draw(&self, p: &Studio, pass: &mut gpu::RenderPass<'_>) -> bool {
        let target = &p.targets[&(self.id.clone(), self.size.to_bits())];
        pass.set_pipeline(&p.display);
        pass.set_bind_group(0, &target.display, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_assets_match_the_gpu_layout() {
        let models: std::collections::HashSet<_> = Model::CATALOG
            .iter()
            .map(|(_, model)| Art::from(*model))
            .collect();
        assert_eq!(models.len(), 15);
        for model in models {
            let mut raw = Vec::new();
            flate2::read::ZlibDecoder::new(model.mesh())
                .read_to_end(&mut raw)
                .unwrap();
            let n = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
            assert!(n > 0, "{model:?}");
            let (points, triangles) = raw[4..].split_at(n.checked_mul(16).unwrap());
            assert_eq!(points.len(), n * 16);
            for point in points.as_chunks::<16>().0 {
                assert!(
                    (0..4).contains(&i16::from_le_bytes([point[6], point[7]])),
                    "{model:?}"
                );
            }
            assert!(!triangles.is_empty(), "{model:?}");
            assert_eq!(triangles.len() % 12, 0, "{model:?}");
            assert!(u32::try_from(triangles.len()).is_ok(), "{model:?}");
            for index in triangles.as_chunks::<4>().0 {
                assert!((u32::from_le_bytes(*index) as usize) < n, "{model:?}");
            }
        }
        let dial = image::load_from_memory(include_bytes!("../../assets/devices/dial.webp"))
            .unwrap()
            .to_rgba8();
        assert!(dial.width() > 0 && dial.height() > 0);
        assert!(dial.width() <= 2048 && dial.height() <= 2048);
    }

    #[cfg(feature = "capture")]
    #[tokio::test]
    async fn component_opacity_renders_independent_parts_on_the_local_gpu() {
        use shader::{Pipeline, Primitive};
        let instance = gpu::Instance::default();
        let adapter = instance
            .request_adapter(&gpu::RequestAdapterOptions::default())
            .await
            .expect("capture verification needs a GPU");
        let (device, queue) = adapter
            .request_device(&gpu::DeviceDescriptor::default())
            .await
            .unwrap();
        let mut studio = Studio::new(&device, &queue, COLOR);
        let size = 256;
        let viewport = shader::Viewport::with_physical_size(Size::new(size, size), 1.);
        let bounds = Rectangle::with_size(Size::new(size as f32, size as f32));
        let output = device.create_texture(&texture(
            size,
            size,
            COLOR,
            1,
            gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
        ));
        let view = output.create_view(&Default::default());
        let readback = device.create_buffer(&gpu::BufferDescriptor {
            label: None,
            size: u64::from(size * size * 4),
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut frames = Vec::new();
        for (name, opacity) in [
            ("open", [1.; 4]),
            ("case-fading", [0.5, 0.5, 1., 1.]),
            ("closed", [0., 0., 1., 1.]),
            ("right", [0., 0., 0., 1.]),
            ("reopened", [1.; 4]),
        ] {
            let pose = Pose {
                id: DeviceId("gpu-tws".into()),
                model: Art::Freebuds,
                size: size as f32,
                matrices: visuals::transforms(Art::Freebuds, 1., 0.),
                opacity,
                strap: [0.22, 0.23, 0.25, 0.],
                finish: Finish::Graphite,
                interactive: false,
                software: false,
            };
            pose.prepare(&mut studio, &device, &queue, &bounds, &viewport);
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                    color_attachments: &[Some(gpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: gpu::Operations {
                            load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                            store: gpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                Primitive::draw(&pose, &studio, &mut pass);
            }
            encoder.copy_texture_to_buffer(
                output.as_image_copy(),
                gpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: gpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size * 4),
                        rows_per_image: None,
                    },
                },
                gpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            readback
                .slice(..)
                .map_async(gpu::MapMode::Read, move |result| {
                    tx.send(result).unwrap();
                });
            device.poll(gpu::PollType::wait_indefinitely()).unwrap();
            rx.recv().unwrap().unwrap();
            let pixels = readback.slice(..).get_mapped_range().to_vec();
            readback.unmap();
            if let Some(dir) = std::env::var_os("PLUGBAY_TWS_GPU_DUMP") {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{name}.rgba")),
                    &pixels,
                )
                .unwrap();
            }
            frames.push(pixels);
        }
        let visible = |frame: &[u8]| frame.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        assert!(visible(&frames[0]) > visible(&frames[2]));
        assert!(visible(&frames[2]) > visible(&frames[3]));
        assert!(visible(&frames[3]) > 0);
        assert!(
            frames[1]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| (1..255).contains(&p[3]))
        );
        assert_eq!(frames[0], frames[4]);
    }
}
