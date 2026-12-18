//! wgpu (Vulkan) renderer for the immediate-mode UI.
//!
//! Everything is drawn as textured or solid rounded quads. A single WGSL
//! pipeline handles:
//!  - solid fills with SDF rounded corners + anti-aliasing
//!  - textured quads (images, glyphs from the font atlas)
//!  - rotated quads (the UI passes pre-rotated corners)
//!
//! Textures are referenced by `TexId`; the UI builds a `DrawList` per frame
//! and the renderer batches consecutive quads that share texture + clip rect.

use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

pub fn block_on<F: Future>(fut: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut fut = Box::pin(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park(),
        }
    }
}

pub type TexId = u32;

#[inline]
fn nz(v: u32) -> Option<std::num::NonZeroU32> {
    std::num::NonZeroU32::new(v)
}

#[inline]
fn is_srgb_format(f: wgpu::TextureFormat) -> bool {
    matches!(
        f,
        wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}
pub const TEX_WHITE: TexId = 0;
pub const TEX_ATLAS: TexId = 1;

/// Vertex laid out for the ui.wgsl shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// Clip-space position (x, y)
    pub pos: [f32; 2],
    /// Texture coordinates
    pub uv: [f32; 2],
    /// Pixel offset inside the rect, for the rounded-corner SDF
    pub local: [f32; 2],
    /// RGBA color (linear if rendering to an sRGB target)
    pub color: [f32; 4],
    /// rect = [w, h, corner_radius, textured(0/1)]
    pub rect: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub tex: TexId,
    /// Optional clip rect in logical pixels [x, y, w, h]
    pub clip: Option<[f32; 4]>,
    pub verts: [Vertex; 6],
}

#[derive(Default)]
pub struct DrawList {
    pub quads: Vec<Quad>,
}

impl DrawList {
    pub fn new() -> Self {
        DrawList { quads: Vec::new() }
    }
    pub fn clear(&mut self) {
        self.quads.clear();
    }
    pub fn push(&mut self, tex: TexId, clip: Option<[f32; 4]>, verts: [Vertex; 6]) {
        self.quads.push(Quad { tex, clip, verts });
    }
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }
}

const SHADER: &str = r#"
struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) local: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) rect: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) rect: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = vec4<f32>(in.pos, 0.0, 1.0);
    out.uv = in.uv;
    out.local = in.local;
    out.color = in.color;
    out.rect = in.rect;
    return out;
}

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var c = in.color;
    let mode = in.rect.w;
    let texel = textureSample(tex, samp, in.uv);
    if (mode > 0.5) {
        c = c * texel;
    }
    let r = in.rect.z;
    if (r > 0.01) {
        let halfs = in.rect.xy * 0.5;
        let rr = min(r, min(halfs.x, halfs.y));
        let p = in.local - halfs;
        let q = abs(p) - halfs + vec2<f32>(rr, rr);
        let d = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - rr;
        let aa = clamp(0.5 - d, 0.0, 1.0);
        c.a = c.a * aa;
    }
    if (c.a <= 0.002) {
        discard;
    }
    return c;
}
"#;

struct GpuTex {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub surface: wgpu::Surface,
    pub config: wgpu::SurfaceConfiguration,
    pub srgb_target: bool,
    adapter_name: String,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    vbuf: wgpu::Buffer,
    vbuf_cap: u64,
    textures: Vec<Option<GpuTex>>,
    free_ids: Vec<TexId>,
    clear: wgpu::Color,
    pub frames_rendered: u64,
}

impl Renderer {
    pub fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no compatible Vulkan adapter found".to_string())?;
        let info = adapter.get_info();
        log::info!(
            "wgpu adapter: {} ({:?}, {:?})",
            info.name,
            info.backend,
            info.device_type
        );
        let adapter_name = info.name.clone();
        let limits = adapter.limits();
        let (device, queue) = block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("openseed-device"),
                features: wgpu::Features::empty(),
                limits,
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        if caps.formats.is_empty() {
            return Err("surface has no supported formats".into());
        }
        // Prefer a non-sRGB surface format and run the whole UI in gamma space.
        // wgpu-hal's GLES backend renders into an offscreen sRGB texture and
        // blits it to the EGL window in `present()`, which drops the sRGB encode
        // on this virgl/Mesa setup (linear values would be written as-is).
        // With a plain UNORM target, specified sRGB colors, uploaded images and
        // font coverage all pass through untouched.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm))
            .unwrap_or(caps.formats[0]);
        let alpha_mode = caps
            .alpha_modes
            .iter()
            .copied()
            .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
            .unwrap_or(caps.alpha_modes[0]);
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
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
        });

        const ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x2,
            3 => Float32x4,
            4 => Float32x4
        ];

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui-pipeline-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: ATTRS,
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            lod_min_clamp: 0.0,
            lod_max_clamp: 0.0,
            compare: None,
            anisotropy_clamp: std::num::NonZeroU8::new(1),
            border_color: None,
        });

        let vbuf_cap = 64 * 1024; // vertices
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui-vbuf"),
            size: vbuf_cap * std::mem::size_of::<Vertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let srgb_target = is_srgb_format(format);
        let mut r = Renderer {
            device,
            queue,
            surface,
            config,
            srgb_target,
            adapter_name,
            pipeline,
            bgl,
            sampler,
            vbuf,
            vbuf_cap,
            textures: Vec::new(),
            free_ids: Vec::new(),
            clear: wgpu::Color::BLACK,
            frames_rendered: 0,
        };

        // Slot 0: 1x1 opaque white (used for all solid quads)
        let white = r.alloc_texture(1, 1, wgpu::TextureFormat::Rgba8Unorm, &[255, 255, 255, 255]);
        r.textures.push(Some(white));
        // Slot 1: 2048x2048 font coverage atlas
        let atlas = r.alloc_texture(
            crate::text::ATLAS_SIZE,
            crate::text::ATLAS_SIZE,
            wgpu::TextureFormat::Rgba8Unorm,
            &vec![0u8; (crate::text::ATLAS_SIZE * crate::text::ATLAS_SIZE * 4) as usize],
        );
        r.textures.push(Some(atlas));
        debug_assert_eq!(TEX_WHITE, 0);
        debug_assert_eq!(TEX_ATLAS, 1);
        r.clear_rgb(0, 0, 0);
        Ok(r)
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    fn alloc_texture(&self, w: u32, h: u32, format: wgpu::TextureFormat, data: &[u8]) -> GpuTex {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui-texture"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: nz(w * 4),
                rows_per_image: nz(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui-tex-bind-group"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        GpuTex {
            texture,
            bind_group,
            width: w,
            height: h,
        }
    }

    /// Reserve a texture slot for an RGBA8 image.
    pub fn create_texture_slot(&mut self) -> TexId {
        if let Some(id) = self.free_ids.pop() {
            id
        } else {
            self.textures.push(None);
            (self.textures.len() - 1) as TexId
        }
    }

    pub fn destroy_texture(&mut self, id: TexId) {
        if id <= TEX_ATLAS {
            return;
        }
        if let Some(slot) = self.textures.get_mut(id as usize) {
            if slot.take().is_some() {
                self.free_ids.push(id);
            }
        }
    }

    fn image_format(&self) -> wgpu::TextureFormat {
        if self.srgb_target {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        }
    }

    /// Upload (or replace) RGBA8 image data at the given slot.
    pub fn upload_rgba(&mut self, id: TexId, w: u32, h: u32, data: &[u8]) {
        if w == 0 || h == 0 {
            return;
        }
        debug_assert!(data.len() >= (w * h * 4) as usize);
        let need_recreate = match self.textures.get(id as usize).and_then(|t| t.as_ref()) {
            Some(t) => t.width != w || t.height != h,
            None => true,
        };
        if need_recreate {
            let t = self.alloc_texture(w, h, self.image_format(), data);
            if (id as usize) < self.textures.len() {
                self.textures[id as usize] = Some(t);
            }
        } else if let Some(Some(t)) = self.textures.get(id as usize) {
            self.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &t.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: nz(w * 4),
                    rows_per_image: nz(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Upload the font atlas into the dedicated slot.
    pub fn upload_atlas(&mut self, data: &[u8]) {
        let size = crate::text::ATLAS_SIZE;
        if let Some(Some(t)) = self.textures.get(TEX_ATLAS as usize) {
            self.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &t.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: nz(size * 4),
                    rows_per_image: nz(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        if self.config.width != w || self.config.height != h {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn width(&self) -> u32 {
        self.config.width
    }
    pub fn height(&self) -> u32 {
        self.config.height
    }

    pub fn clear_rgb(&mut self, r: u8, g: u8, b: u8) {
        let f = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if self.srgb_target {
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            } else {
                s
            }
        };
        self.clear = wgpu::Color {
            r: f(r),
            g: f(g),
            b: f(b),
            a: 1.0,
        };
    }

    /// Render one frame. Returns Ok(false) if the frame was skipped.
    pub fn render(&mut self, draw: &DrawList) -> Result<bool, String> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Outdated) | Err(wgpu::SurfaceError::Lost) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(false),
            Err(wgpu::SurfaceError::OutOfMemory) => return Err("surface out of memory".into()),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // Build staging vertices + batches
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let mut verts: Vec<Vertex> = Vec::with_capacity(draw.quads.len() * 6);
        // batch: (first_vertex, vertex_count, tex, scissor [x,y,w,h])
        let mut batches: Vec<(u32, u32, TexId, [u32; 4])> = Vec::new();
        for q in &draw.quads {
            let sc = match q.clip {
                Some([cx, cy, cw, ch]) => {
                    let x0 = cx.max(0.0).min(w);
                    let y0 = cy.max(0.0).min(h);
                    let x1 = (cx + cw).max(0.0).min(w);
                    let y1 = (cy + ch).max(0.0).min(h);
                    if x1 - x0 < 0.5 || y1 - y0 < 0.5 {
                        continue;
                    }
                    [
                        x0.floor() as u32,
                        y0.floor() as u32,
                        (x1 - x0).ceil() as u32,
                        (y1 - y0).ceil() as u32,
                    ]
                }
                None => [0, 0, self.config.width, self.config.height],
            };
            let start = verts.len() as u32;
            verts.extend_from_slice(&q.verts);
            if let Some(last) = batches.last_mut() {
                if last.2 == q.tex && last.3 == sc && last.0 + last.1 == start {
                    last.1 += 6;
                    continue;
                }
            }
            batches.push((start, 6, q.tex, sc));
        }

        let bytes = bytemuck::cast_slice::<Vertex, u8>(&verts);
        if bytes.len() as u64 > self.vbuf_cap * std::mem::size_of::<Vertex>() as u64 {
            while self.vbuf_cap * (std::mem::size_of::<Vertex>() as u64) < bytes.len() as u64 {
                self.vbuf_cap *= 2;
            }
            self.vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui-vbuf"),
                size: self.vbuf_cap * std::mem::size_of::<Vertex>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.vbuf, 0, bytes);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ui-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear),
                        store: true,
                    },
                })],
                depth_stencil_attachment: None,
            });
            if !batches.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(
                    0,
                    self.vbuf.slice(0..bytes.len() as u64),
                );
                for (start, count, tex, sc) in batches {
                    let t = match self.textures.get(tex as usize).and_then(|t| t.as_ref()) {
                        Some(t) => t,
                        None => continue,
                    };
                    pass.set_scissor_rect(sc[0], sc[1], sc[2], sc[3]);
                    pass.set_bind_group(0, &t.bind_group, &[]);
                    pass.draw(start..start + count, 0..1);
                }
            }
        }
        self.queue.submit(Some(encoder.finish()));
        frame.present();
        self.frames_rendered += 1;
        Ok(true)
    }
}
