use crate::workspace::{Rect, Workspace};
use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer as TextBuffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent,
};
use hterminal_core::{ColorPalette, CursorShape, Rgb, TerminalColor, TerminalTheme};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

pub const TAB_BAR_HEIGHT: f32 = 38.0;
pub const STATUS_BAR_HEIGHT: f32 = 26.0;
pub const OVERLAY_BAR_HEIGHT: f32 = 34.0;
pub const ATLAS_SIZE: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    viewport_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct QuadInstance {
    pos: [f32; 2],
    size: [f32; 2],
    uv_pos: [f32; 2],
    uv_size: [f32; 2],
    color: [f32; 4],
    mode: f32,
    radius: f32,
}

#[derive(Clone, Copy)]
struct AtlasEntry {
    uv_pos: [f32; 2],
    uv_size: [f32; 2],
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    is_color: bool,
}

struct GlyphAtlas {
    texture: wgpu::Texture,
    entries: HashMap<cosmic_text::CacheKey, AtlasEntry>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
}

impl GlyphAtlas {
    fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hterminal-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self {
            texture,
            entries: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
        }
    }

    fn reset(&mut self) {
        self.entries.clear();
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.shelf_h = 0;
    }

    fn insert(
        &mut self,
        queue: &wgpu::Queue,
        key: cosmic_text::CacheKey,
        w: u32,
        h: u32,
        left: i32,
        top: i32,
        rgba: &[u8],
        is_color: bool,
    ) -> Option<AtlasEntry> {
        if w == 0 || h == 0 || w > ATLAS_SIZE - 2 || h > ATLAS_SIZE - 2 {
            return None;
        }
        if self.cursor_x + w + 1 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 1;
            self.shelf_h = 0;
        }
        if self.cursor_y + h + 1 >= ATLAS_SIZE {
            self.reset();
        }
        let x = self.cursor_x;
        let y = self.cursor_y;
        self.cursor_x += w + 1;
        self.shelf_h = self.shelf_h.max(h);

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        let inv = 1.0 / ATLAS_SIZE as f32;
        let entry = AtlasEntry {
            uv_pos: [x as f32 * inv, y as f32 * inv],
            uv_size: [w as f32 * inv, h as f32 * inv],
            width: w,
            height: h,
            left,
            top,
            is_color,
        };
        self.entries.insert(key, entry);
        Some(entry)
    }
}

pub struct UiOverlays<'a> {
    pub search_active: bool,
    pub search_query: &'a str,
    pub palette_active: bool,
    pub palette_query: &'a str,
    pub status_hint: Option<&'a str>,
    pub cursor_shape: CursorShape,
    pub cursor_blink_on: bool,
}

pub struct GpuRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    atlas_bind_group: wgpu::BindGroup,
    atlas: GlyphAtlas,
    font_system: FontSystem,
    swash_cache: SwashCache,
    pub cell_width: f32,
    pub cell_height: f32,
    pub font_size: f32,
    pub scale_factor: f32,
}

impl GpuRenderer {
    pub fn new(window: Arc<Window>, font_size: f32) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = window.scale_factor() as f32;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("Failed to create wgpu surface: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("hterminal-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .map_err(|e| format!("Failed to request GPU device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hterminal-quad-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let uniforms = Uniforms {
            viewport_size: [config.width as f32, config.height as f32],
            _pad: [0.0, 0.0],
        };
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("hterminal-uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("uniform-bg"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let atlas = GlyphAtlas::new(&device);
        let atlas_view = atlas
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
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

        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas-bg"),
            layout: &atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad-pipeline-layout"),
            bind_group_layouts: &[&uniform_layout, &atlas_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quad-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<QuadInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 8,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 16,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 24,
                            shader_location: 3,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 4,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                        wgpu::VertexAttribute {
                            offset: 48,
                            shader_location: 5,
                            format: wgpu::VertexFormat::Float32,
                        },
                        wgpu::VertexAttribute {
                            offset: 52,
                            shader_location: 6,
                            format: wgpu::VertexFormat::Float32,
                        },
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let mut font_system = FontSystem::new();
        let swash_cache = SwashCache::new();
        let px_size = (font_size * scale_factor).max(10.0);
        let (cell_width, cell_height) = measure_cell(&mut font_system, px_size);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            uniform_buffer,
            uniform_bind_group,
            atlas_bind_group,
            atlas,
            font_system,
            swash_cache,
            cell_width,
            cell_height,
            font_size,
            scale_factor,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32, scale_factor: f32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.scale_factor = scale_factor;
        self.surface.configure(&self.device, &self.config);
        let uniforms = Uniforms {
            viewport_size: [width as f32, height as f32],
            _pad: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        let px_size = (self.font_size * self.scale_factor).max(10.0);
        let (cw, ch) = measure_cell(&mut self.font_system, px_size);
        self.cell_width = cw;
        self.cell_height = ch;
    }

    pub fn set_font_size(&mut self, font_size: f32) {
        self.font_size = font_size.clamp(9.0, 42.0);
        let px_size = (self.font_size * self.scale_factor).max(10.0);
        let (cw, ch) = measure_cell(&mut self.font_system, px_size);
        self.cell_width = cw;
        self.cell_height = ch;
        self.atlas.reset();
    }

    pub fn content_area(&self, overlays_active: bool) -> Rect {
        let s = self.scale_factor;
        let top = (TAB_BAR_HEIGHT + if overlays_active { OVERLAY_BAR_HEIGHT } else { 0.0 }) * s;
        let bottom = STATUS_BAR_HEIGHT * s;
        let w = self.config.width as f32;
        let h = (self.config.height as f32 - top - bottom).max(self.cell_height);
        Rect { x: 0.0, y: top, w, h }
    }

    pub fn grid_size_for_rect(&self, rect: Rect) -> (u16, u16) {
        let pad_x = 12.0 * self.scale_factor;
        let pad_y = 8.0 * self.scale_factor;
        let cols = ((rect.w - pad_x * 2.0).max(self.cell_width) / self.cell_width).floor() as u16;
        let rows = ((rect.h - pad_y * 2.0).max(self.cell_height) / self.cell_height).floor() as u16;
        (cols.max(10), rows.max(4))
    }

    pub fn render(
        &mut self,
        workspace: &Workspace,
        theme: &TerminalTheme,
        overlays: &UiOverlays<'_>,
    ) -> Result<(), wgpu::SurfaceError> {
        let frame = self.surface.get_current_texture()?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let s = self.scale_factor;
        let w = self.config.width as f32;
        let h = self.config.height as f32;

        let palette = palette_from_theme(theme);
        let chrome_rgb = parse_hex_rgb(&theme.chrome_hex, Rgb::new(10, 15, 28));
        let surface_rgb = parse_hex_rgb(&theme.surface_hex, Rgb::new(19, 28, 49));
        let border_rgb = parse_hex_rgb(&theme.border_hex, Rgb::new(30, 41, 59));
        let accent_rgb = parse_hex_rgb(&theme.accent_hex, Rgb::new(56, 189, 248));
        let fg_rgb = parse_hex_rgb(&theme.foreground_hex, Rgb::new(248, 250, 252));
        let muted_rgb = parse_hex_rgb(&theme.muted_foreground_hex, Rgb::new(148, 163, 184));

        let mut quads: Vec<QuadInstance> = Vec::with_capacity(4096);

        // 1. Tab bar background & divider
        let tab_h = TAB_BAR_HEIGHT * s;
        push_rect(&mut quads, 0.0, 0.0, w, tab_h, chrome_rgb.to_wgpu_rgba(1.0));
        push_rect(
            &mut quads,
            0.0,
            tab_h - s,
            w,
            s,
            border_rgb.to_wgpu_rgba(1.0),
        );

        let ui_font_px = (12.5 * s).max(10.0);
        let mut tx = 10.0 * s;
        for (i, tab) in workspace.tabs.iter().enumerate() {
            let is_active = i == workspace.active_tab;
            let tw = (176.0 * s).min((w - 120.0 * s).max(96.0 * s));
            let th = 28.0 * s;
            let ty = (tab_h - th) * 0.5;
            if is_active {
                push_rounded_rect(
                    &mut quads,
                    tx,
                    ty,
                    tw,
                    th,
                    6.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                // Active accent bottom bar
                push_rect(
                    &mut quads,
                    tx + 12.0 * s,
                    ty + th - 2.0 * s,
                    (tw - 24.0 * s).max(8.0),
                    2.0 * s,
                    accent_rgb.to_wgpu_rgba(1.0),
                );
            }
            let title_color = if is_active { fg_rgb } else { muted_rgb };
            let label = format!("{}  {}", if tab.pinned { "•" } else { "›" }, tab.title);
            self.draw_ui_text(
                &mut quads,
                &label,
                tx + 10.0 * s,
                ty + 6.0 * s,
                ui_font_px,
                title_color.to_wgpu_rgba(1.0),
                tw - 28.0 * s,
            );
            self.draw_ui_text(
                &mut quads,
                "×",
                tx + tw - 20.0 * s,
                ty + 5.0 * s,
                ui_font_px,
                muted_rgb.to_wgpu_rgba(1.0),
                18.0 * s,
            );
            tx += tw + 6.0 * s;
        }
        // New tab '+' button
        push_rounded_rect(
            &mut quads,
            tx,
            (tab_h - 26.0 * s) * 0.5,
            26.0 * s,
            26.0 * s,
            6.0 * s,
            surface_rgb.to_wgpu_rgba(0.85),
        );
        self.draw_ui_text(
            &mut quads,
            "+",
            tx + 8.5 * s,
            (tab_h - 18.0 * s) * 0.5,
            ui_font_px + 2.0,
            accent_rgb.to_wgpu_rgba(1.0),
            20.0 * s,
        );

        // Theme chip on right side of tab bar
        let chip_w = 128.0 * s;
        let chip_x = (w - chip_w - 10.0 * s).max(tx + 40.0 * s);
        push_rounded_rect(
            &mut quads,
            chip_x,
            (tab_h - 24.0 * s) * 0.5,
            chip_w,
            24.0 * s,
            6.0 * s,
            surface_rgb.to_wgpu_rgba(0.9),
        );
        self.draw_ui_text(
            &mut quads,
            &theme.name,
            chip_x + 8.0 * s,
            (tab_h - 15.0 * s) * 0.5,
            (11.0 * s).max(9.0),
            accent_rgb.to_wgpu_rgba(1.0),
            chip_w - 16.0 * s,
        );

        // 2. Optional Search / Command Palette bar
        let overlay_active = overlays.search_active || overlays.palette_active;
        if overlay_active {
            let oy = tab_h;
            let oh = OVERLAY_BAR_HEIGHT * s;
            push_rect(&mut quads, 0.0, oy, w, oh, surface_rgb.to_wgpu_rgba(1.0));
            push_rect(
                &mut quads,
                0.0,
                oy + oh - s,
                w,
                s,
                accent_rgb.to_wgpu_rgba(0.65),
            );
            let label = if overlays.palette_active {
                format!("⌘  Command Palette: {}", overlays.palette_query)
            } else {
                format!("⌕  Search: {}", overlays.search_query)
            };
            self.draw_ui_text(
                &mut quads,
                &label,
                14.0 * s,
                oy + 8.0 * s,
                ui_font_px,
                fg_rgb.to_wgpu_rgba(1.0),
                w - 28.0 * s,
            );
        }

        // 3. Active tab panes with seamless merged full-height row backgrounds
        let area = self.content_area(overlay_active);
        let mut pane_rects = Vec::new();
        let mut dividers = Vec::new();
        if let Some(tab) = workspace.active_tab() {
            tab.root.layout(area, &mut pane_rects, &mut dividers);
            for div in dividers {
                push_rect(
                    &mut quads,
                    div.x,
                    div.y,
                    div.w,
                    div.h,
                    border_rgb.to_wgpu_rgba(1.0),
                );
            }

            let term_font_px = (self.font_size * s).max(10.0);
            let cell_w = self.cell_width;
            let cell_h = self.cell_height;
            let pad_x = 12.0 * s;
            let pad_y = 8.0 * s;

            for (pane_id, rect) in pane_rects {
                let is_focused = pane_id == tab.active_pane_id;
                if is_focused && tab.root.first_pane_id() != pane_id || is_focused {
                    // Subtle top accent hairline on focused pane
                    push_rect(
                        &mut quads,
                        rect.x,
                        rect.y,
                        rect.w,
                        2.0 * s,
                        accent_rgb.to_wgpu_rgba(if is_focused { 0.85 } else { 0.0 }),
                    );
                }

                if let Some(pane) = tab.root.find_pane(pane_id) {
                    let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                    let lines = term.visible_lines(pane.scroll_offset);
                    let search_matches = if overlays.search_active && !overlays.search_query.is_empty() {
                        term.active_buffer().search(overlays.search_query, false)
                    } else {
                        Vec::new()
                    };

                    // Pass A: Seamless merged full-height cell backgrounds (eliminates progress bar stripes & seams!)
                    let mut text_rows: Vec<(f32, String, Vec<Rgb>)> = Vec::with_capacity(lines.len());
                    for (row_idx, line) in lines.iter().enumerate() {
                        let y = rect.y + pad_y + row_idx as f32 * cell_h;
                        if y > rect.y + rect.h {
                            break;
                        }
                        let mut run_start: Option<usize> = None;
                        let mut run_rgb = palette.background;
                        let mut row_text = String::with_capacity(line.cells.len());
                        let mut row_fg = Vec::with_capacity(line.cells.len());

                        for (col_idx, cell) in line.cells.iter().enumerate() {
                            let inv = cell.attrs.contains(hterminal_engine::CellAttributes::INVERSE);
                            let mut fg = cell.fg.resolve(&palette, true);
                            let mut bg = cell.bg.resolve(&palette, false);
                            if inv {
                                std::mem::swap(&mut fg, &mut bg);
                            }

                            let has_bg = cell.bg != TerminalColor::DEFAULT || inv;
                            if has_bg {
                                if let Some(start) = run_start {
                                    if bg != run_rgb {
                                        let rx = rect.x + pad_x + start as f32 * cell_w;
                                        let rw = (col_idx - start) as f32 * cell_w;
                                        push_rect(
                                            &mut quads,
                                            rx,
                                            y,
                                            rw + 0.5,
                                            cell_h + 0.5,
                                            run_rgb.to_wgpu_rgba(1.0),
                                        );
                                        run_start = Some(col_idx);
                                        run_rgb = bg;
                                    }
                                } else {
                                    run_start = Some(col_idx);
                                    run_rgb = bg;
                                }
                            } else if let Some(start) = run_start.take() {
                                let rx = rect.x + pad_x + start as f32 * cell_w;
                                let rw = (col_idx - start) as f32 * cell_w;
                                push_rect(
                                    &mut quads,
                                    rx,
                                    y,
                                    rw + 0.5,
                                    cell_h + 0.5,
                                    run_rgb.to_wgpu_rgba(1.0),
                                );
                            }

                            if !cell.is_wide_continuation() {
                                row_text.push(if cell.ch == '\0' { ' ' } else { cell.ch });
                                if !cell.combining.is_empty() {
                                    row_text.push_str(&cell.combining);
                                }
                                row_fg.push(fg);
                            }
                        }
                        if let Some(start) = run_start {
                            let rx = rect.x + pad_x + start as f32 * cell_w;
                            let rw = (line.cells.len() - start) as f32 * cell_w;
                            push_rect(
                                &mut quads,
                                rx,
                                y,
                                rw + 0.5,
                                cell_h + 0.5,
                                run_rgb.to_wgpu_rgba(1.0),
                            );
                        }

                        // Highlight search matches on this row
                        for m in &search_matches {
                            let abs_top = term
                                .active_buffer()
                                .total_lines()
                                .saturating_sub(term.rows() + pane.scroll_offset);
                            if m.abs_row == abs_top + row_idx {
                                let mx = rect.x + pad_x + m.col_start as f32 * cell_w;
                                let mw = m.col_len as f32 * cell_w;
                                push_rect(
                                    &mut quads,
                                    mx,
                                    y,
                                    mw,
                                    cell_h,
                                    [0.96, 0.62, 0.04, 0.35],
                                );
                            }
                        }

                        // Selection overlay
                        if let Some(((r0, c0), (r1, c1))) = pane.selection {
                            let (sr, sc, er, ec) = if (r0, c0) <= (r1, c1) {
                                (r0, c0, r1, c1)
                            } else {
                                (r1, c1, r0, c0)
                            };
                            if row_idx >= sr && row_idx <= er {
                                let start_c = if row_idx == sr { sc } else { 0 };
                                let end_c = if row_idx == er { ec } else { line.cells.len() };
                                if end_c > start_c {
                                    push_rect(
                                        &mut quads,
                                        rect.x + pad_x + start_c as f32 * cell_w,
                                        y,
                                        (end_c - start_c) as f32 * cell_w,
                                        cell_h,
                                        palette.selection.to_wgpu_rgba(0.45),
                                    );
                                }
                            }
                        }

                        text_rows.push((y, row_text, row_fg));
                    }

                    // Cursor rendering
                    if is_focused
                        && pane.scroll_offset == 0
                        && term.cursor_visible
                        && overlays.cursor_blink_on
                    {
                        let cx = rect.x + pad_x + term.cursor_col as f32 * cell_w;
                        let cy = rect.y + pad_y + term.cursor_row as f32 * cell_h;
                        let cursor_rgba = palette.cursor.to_wgpu_rgba(0.95);
                        match overlays.cursor_shape {
                            CursorShape::Bar => {
                                push_rect(&mut quads, cx, cy, (2.2 * s).max(2.0), cell_h, cursor_rgba);
                            }
                            CursorShape::Block => {
                                push_rect(&mut quads, cx, cy, cell_w, cell_h, palette.cursor.to_wgpu_rgba(0.45));
                            }
                            CursorShape::Underline => {
                                push_rect(&mut quads, cx, cy + cell_h - 2.5 * s, cell_w, (2.5 * s).max(2.0), cursor_rgba);
                            }
                        }
                    }

                    drop(term);

                    // Pass B: Shaped Arabic/BiDi + monospace glyphs via cosmic-text
                    for (y, row_text, row_fg) in text_rows {
                        if row_text.trim().is_empty() {
                            continue;
                        }
                        self.draw_terminal_row(
                            &mut quads,
                            &row_text,
                            &row_fg,
                            rect.x + pad_x,
                            y,
                            term_font_px,
                            rect.w - pad_x * 2.0,
                            fg_rgb,
                        );
                    }
                }
            }
        }

        // 4. Bottom status bar
        let status_h = STATUS_BAR_HEIGHT * s;
        let status_y = h - status_h;
        push_rect(&mut quads, 0.0, status_y, w, status_h, chrome_rgb.to_wgpu_rgba(1.0));
        push_rect(&mut quads, 0.0, status_y, w, s, border_rgb.to_wgpu_rgba(1.0));

        let status_text = if let Some(hint) = overlays.status_hint {
            hint.to_string()
        } else if let Some(pane) = workspace.active_pane() {
            let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
            format!(
                "  {}  |  {}×{}  |  UTF-8  |  BiDi/Arabic ON  |  Theme: {}  |  Ctrl+Shift+T New  •  Alt+Shift+D Split  •  Ctrl+Shift+F Search",
                pane.shell_name,
                term.cols(),
                term.rows(),
                theme.name
            )
        } else {
            "  H-TerminalRust v3.0.0".to_string()
        };
        self.draw_ui_text(
            &mut quads,
            &status_text,
            6.0 * s,
            status_y + 5.0 * s,
            (11.5 * s).max(9.0),
            muted_rgb.to_wgpu_rgba(1.0),
            w - 16.0 * s,
        );

        let instance_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("quad-instances"),
                contents: bytemuck::cast_slice(&quads),
                usage: wgpu::BufferUsages::VERTEX,
            });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("hterminal-encoder"),
            });

        {
            let clear = palette.background.to_wgpu_rgba(1.0);
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hterminal-rpass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &self.uniform_bind_group, &[]);
            rpass.set_bind_group(1, &self.atlas_bind_group, &[]);
            rpass.set_vertex_buffer(0, instance_buf.slice(..));
            rpass.draw(0..6, 0..quads.len() as u32);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    fn draw_ui_text(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        text: &str,
        x: f32,
        y: f32,
        font_px: f32,
        color: [f32; 4],
        max_w: f32,
    ) {
        let mut buf = TextBuffer::new(&mut self.font_system, Metrics::new(font_px, font_px * 1.35));
        buf.set_size(&mut self.font_system, Some(max_w.max(20.0)), Some(font_px * 1.8));
        buf.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(&mut self.font_system, false);

        for run in buf.layout_runs() {
            for glyph in run.glyphs.iter() {
                let phys = glyph.physical((x, y), 1.0);
                if let Some(entry) = self.rasterize_glyph(phys.cache_key) {
                    quads.push(QuadInstance {
                        pos: [
                            phys.x as f32 + entry.left as f32,
                            run.line_y + phys.y as f32 - entry.top as f32,
                        ],
                        size: [entry.width as f32, entry.height as f32],
                        uv_pos: entry.uv_pos,
                        uv_size: entry.uv_size,
                        color,
                        mode: if entry.is_color { 2.0 } else { 1.0 },
                        radius: 0.0,
                    });
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_terminal_row(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        text: &str,
        fg_colors: &[Rgb],
        x: f32,
        y: f32,
        font_px: f32,
        max_w: f32,
        default_fg: Rgb,
    ) {
        let mut buf = TextBuffer::new(&mut self.font_system, Metrics::new(font_px, self.cell_height));
        buf.set_size(&mut self.font_system, Some(max_w.max(20.0)), Some(self.cell_height * 1.5));
        buf.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(Family::Monospace),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(&mut self.font_system, false);

        for run in buf.layout_runs() {
            for glyph in run.glyphs.iter() {
                let phys = glyph.physical((x, y), 1.0);
                if let Some(entry) = self.rasterize_glyph(phys.cache_key) {
                    let char_idx = text[..glyph.start.min(text.len())].chars().count();
                    let rgb = fg_colors.get(char_idx).copied().unwrap_or(default_fg);
                    quads.push(QuadInstance {
                        pos: [
                            phys.x as f32 + entry.left as f32,
                            run.line_y + phys.y as f32 - entry.top as f32,
                        ],
                        size: [entry.width as f32, entry.height as f32],
                        uv_pos: entry.uv_pos,
                        uv_size: entry.uv_size,
                        color: rgb.to_wgpu_rgba(1.0),
                        mode: if entry.is_color { 2.0 } else { 1.0 },
                        radius: 0.0,
                    });
                }
            }
        }
    }

    fn rasterize_glyph(&mut self, key: cosmic_text::CacheKey) -> Option<AtlasEntry> {
        if let Some(&entry) = self.atlas.entries.get(&key) {
            return Some(entry);
        }
        let img = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, key)?;
        let w = img.placement.width;
        let h = img.placement.height;
        if w == 0 || h == 0 {
            return None;
        }
        let (rgba, is_color): (Vec<u8>, bool) = match img.content {
            SwashContent::Mask => {
                let mut out = Vec::with_capacity(img.data.len() * 4);
                for &a in &img.data {
                    out.extend_from_slice(&[a, a, a, a]);
                }
                (out, false)
            }
            SwashContent::Color => (img.data, true),
            SwashContent::SubpixelMask => {
                let mut out = Vec::with_capacity((img.data.len() / 3) * 4);
                for chunk in img.data.chunks_exact(3) {
                    let avg = ((chunk[0] as u16 + chunk[1] as u16 + chunk[2] as u16) / 3) as u8;
                    out.extend_from_slice(&[avg, avg, avg, avg]);
                }
                (out, false)
            }
        };
        self.atlas.insert(
            &self.queue,
            key,
            w,
            h,
            img.placement.left,
            img.placement.top,
            &rgba,
            is_color,
        )
    }
}

fn measure_cell(font_system: &mut FontSystem, px_size: f32) -> (f32, f32) {
    let line_h = (px_size * 1.38).ceil();
    let mut buf = TextBuffer::new(font_system, Metrics::new(px_size, line_h));
    buf.set_size(font_system, Some(px_size * 20.0), Some(line_h * 2.0));
    buf.set_text(
        font_system,
        "MMMMMMMMMM",
        Attrs::new().family(Family::Monospace),
        Shaping::Basic,
    );
    buf.shape_until_scroll(font_system, false);
    let total_w = buf
        .layout_runs()
        .next()
        .map(|r| r.line_w)
        .unwrap_or(px_size * 6.0);
    ((total_w / 10.0).max(6.0), line_h.max(12.0))
}

fn parse_hex_rgb(hex: &str, fallback: Rgb) -> Rgb {
    let c = TerminalColor::from_hex(hex);
    if c.kind == hterminal_core::ColorKind::Rgb {
        Rgb::new(c.r, c.g, c.b)
    } else {
        fallback
    }
}

fn palette_from_theme(theme: &TerminalTheme) -> ColorPalette {
    let mut p = ColorPalette::default();
    p.foreground = parse_hex_rgb(&theme.foreground_hex, p.foreground);
    p.background = parse_hex_rgb(&theme.background_hex, p.background);
    p.cursor = parse_hex_rgb(&theme.cursor_hex, p.cursor);
    p.selection = parse_hex_rgb(&theme.selection_hex, p.selection);
    for (i, hex) in theme.ansi16_hex.iter().enumerate().take(16) {
        p.ansi16[i] = parse_hex_rgb(hex, p.ansi16[i]);
    }
    p
}

fn push_rect(out: &mut Vec<QuadInstance>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(QuadInstance {
        pos: [x, y],
        size: [w, h],
        uv_pos: [0.0, 0.0],
        uv_size: [0.0, 0.0],
        color,
        mode: 0.0,
        radius: 0.0,
    });
}

fn push_rounded_rect(
    out: &mut Vec<QuadInstance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(QuadInstance {
        pos: [x, y],
        size: [w, h],
        uv_pos: [0.0, 0.0],
        uv_size: [0.0, 0.0],
        color,
        mode: 3.0,
        radius,
    });
}
