use crate::palette::{filter_palette_entries, PaletteEntry};
use crate::ui_state::{
    ContextAction, HitRegion, HitTarget, ModalState, SettingsAction, SettingsField,
};
use crate::workspace::{DividerInfo, Rect, Workspace};
use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Align, Attrs, Buffer as TextBuffer, Family, FontSystem, Metrics, Shaping, SwashCache,
    SwashContent, Weight, Wrap,
};
use hterminal_arabic::contains_rtl_or_bidi_trigger;
use hterminal_core::{
    AppMetadata, AppSettings, ColorKind, ColorPalette, CursorShape, Rgb, SecurityGuard,
    TerminalColor, TerminalTheme, ThemeCatalog, UiLanguage,
};
use hterminal_engine::CellAttributes;
use hterminal_platform::PlatformCapabilityReport;
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

pub const TAB_BAR_HEIGHT: f32 = 40.0;
pub const STATUS_BAR_HEIGHT: f32 = 26.0;
pub const OVERLAY_BAR_HEIGHT: f32 = 34.0;
pub const QUICK_BAR_HEIGHT: f32 = 38.0;
pub const ATLAS_SIZE: u32 = 1024;
const MAX_SHAPED_ROW_CACHE: usize = 512;

static EMBEDDED_LOGO_PNG: &[u8] =
    include_bytes!("../../../assets/branding/icons/h-terminal-64.png");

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

    #[allow(clippy::too_many_arguments)]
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
        if w == 0 || h == 0 || w > ATLAS_SIZE - 4 || h > ATLAS_SIZE - 4 {
            return None;
        }
        if self.cursor_x + w + 2 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 2;
            self.shelf_h = 0;
        }
        if self.cursor_y + h + 2 >= ATLAS_SIZE {
            self.reset();
        }
        let x = self.cursor_x;
        let y = self.cursor_y;
        self.cursor_x += w + 2;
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

#[derive(Hash, PartialEq, Eq)]
struct RowCacheKey {
    pane_id: u64,
    row_idx: usize,
    revision: u64,
    font_px_bits: u32,
    cell_w_bits: u32,
    font_sig: u64,
}

#[derive(Clone)]
struct CachedGlyph {
    cache_key: cosmic_text::CacheKey,
    rel_x: f32,
    rel_y: f32,
    width: f32,
    cell_col: usize,
}

struct CachedRow {
    glyphs: Vec<CachedGlyph>,
    last_tick: u64,
}

pub struct UiOverlays<'a> {
    pub settings: &'a AppSettings,
    pub profiles_list: &'a [hterminal_core::TerminalProfile],
    pub caps: &'a PlatformCapabilityReport,
    pub search_active: bool,
    pub search_query: &'a str,
    pub search_case_sensitive: bool,
    pub search_current: usize,
    pub search_total: usize,
    pub palette_active: bool,
    pub palette_query: &'a str,
    pub palette_selected: usize,
    pub palette_entries: &'a [PaletteEntry],
    pub quick_bar_focused: bool,
    pub quick_bar_text: &'a str,
    pub quick_suggestions: &'a [String],
    pub status_hint: Option<&'a str>,
    pub cursor_blink_on: bool,
    pub modal: &'a ModalState,
}

pub struct RenderOutput {
    pub hits: Vec<HitRegion>,
    pub dividers: Vec<DividerInfo>,
    pub pane_rects: Vec<(u64, Rect)>,
    pub content_area: Rect,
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
    extra_layout: wgpu::BindGroupLayout,
    extra_sampler: wgpu::Sampler,
    logo_bind_group: wgpu::BindGroup,
    bg_bind_group: Option<wgpu::BindGroup>,
    loaded_bg_path: Option<String>,
    atlas: GlyphAtlas,
    font_system: FontSystem,
    swash_cache: SwashCache,
    row_cache: HashMap<RowCacheKey, CachedRow>,
    frame_tick: u64,
    primary_font_name: Option<String>,
    arabic_font_name: Option<String>,
    pub cell_width: f32,
    pub cell_height: f32,
    pub font_size: f32,
    pub line_height_mult: f32,
    pub scale_factor: f32,
}

impl GpuRenderer {
    pub fn new(window: Arc<Window>, settings: &AppSettings) -> Result<Self, String> {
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
        .or_else(|| {
            log::warn!("No hardware GPU adapter found; retrying with fallback software adapter");
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
            }))
        })
        .ok_or_else(|| "No compatible GPU or software adapter found".to_string())?;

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

        let tex_layout = |label| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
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
            })
        };

        let atlas_layout = tex_layout("atlas-layout");
        let extra_layout = tex_layout("extra-layout");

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

        let extra_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("extra-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let logo_bind_group = upload_rgba_bind_group(
            &device,
            &queue,
            &extra_layout,
            &extra_sampler,
            EMBEDDED_LOGO_PNG,
        )
        .unwrap_or_else(|| create_1x1_bind_group(&device, &queue, &extra_layout, &extra_sampler));

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad-pipeline-layout"),
            bind_group_layouts: &[&uniform_layout, &atlas_layout, &extra_layout],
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
        let primary_font_name = resolve_font_family(&font_system, &settings.font_family);
        let arabic_font_name =
            resolve_font_family(&font_system, &settings.arabic_fallback_font_family);
        let font_size = settings.font_size.clamp(8.0, 48.0);
        let line_height_mult = settings.line_height_multiplier.clamp(1.0, 2.0);
        let px_size = (font_size * scale_factor).max(10.0);
        let (cell_width, cell_height) = measure_cell(
            &mut font_system,
            px_size,
            line_height_mult,
            primary_font_name.as_deref(),
        );

        let mut this = Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            uniform_buffer,
            uniform_bind_group,
            atlas_bind_group,
            extra_layout,
            extra_sampler,
            logo_bind_group,
            bg_bind_group: None,
            loaded_bg_path: None,
            atlas,
            font_system,
            swash_cache,
            row_cache: HashMap::new(),
            frame_tick: 0,
            primary_font_name,
            arabic_font_name,
            cell_width,
            cell_height,
            font_size,
            line_height_mult,
            scale_factor,
        };
        this.sync_background_image(settings.background_image_path.as_deref());
        Ok(this)
    }

    pub fn apply_settings(&mut self, settings: &AppSettings) {
        let next_primary = resolve_font_family(&self.font_system, &settings.font_family);
        let next_arabic =
            resolve_font_family(&self.font_system, &settings.arabic_fallback_font_family);
        let next_size = settings.font_size.clamp(8.0, 48.0);
        let next_lh = settings.line_height_multiplier.clamp(1.0, 2.0);
        let changed = next_primary != self.primary_font_name
            || next_arabic != self.arabic_font_name
            || (next_size - self.font_size).abs() > 0.01
            || (next_lh - self.line_height_mult).abs() > 0.01;
        if changed {
            self.primary_font_name = next_primary;
            self.arabic_font_name = next_arabic;
            self.font_size = next_size;
            self.line_height_mult = next_lh;
            self.remeasure();
            self.atlas.reset();
            self.row_cache.clear();
        }
        self.sync_background_image(settings.background_image_path.as_deref());
    }

    fn sync_background_image(&mut self, path: Option<&str>) {
        let normalized = path
            .map(str::trim)
            .filter(|s| !s.is_empty() && SecurityGuard::is_safe_background_image_path(s))
            .map(str::to_string);
        if normalized == self.loaded_bg_path {
            return;
        }
        self.loaded_bg_path = normalized.clone();
        self.bg_bind_group = normalized.and_then(|p| {
            let bytes = std::fs::read(p).ok()?;
            upload_rgba_bind_group(
                &self.device,
                &self.queue,
                &self.extra_layout,
                &self.extra_sampler,
                &bytes,
            )
        });
    }

    fn remeasure(&mut self) {
        let px_size = (self.font_size * self.scale_factor).max(10.0);
        let (cw, ch) = measure_cell(
            &mut self.font_system,
            px_size,
            self.line_height_mult,
            self.primary_font_name.as_deref(),
        );
        self.cell_width = cw;
        self.cell_height = ch;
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
        self.remeasure();
        self.row_cache.clear();
    }

    pub fn content_area(&self, search_active: bool, quick_bar: bool) -> Rect {
        let s = self.scale_factor;
        let top = (TAB_BAR_HEIGHT
            + if search_active {
                OVERLAY_BAR_HEIGHT
            } else {
                0.0
            })
            * s;
        let bottom = (STATUS_BAR_HEIGHT + if quick_bar { QUICK_BAR_HEIGHT } else { 0.0 }) * s;
        let w = self.config.width as f32;
        let h = (self.config.height as f32 - top - bottom).max(self.cell_height);
        Rect {
            x: 0.0,
            y: top,
            w,
            h,
        }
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
        ov: &UiOverlays<'_>,
    ) -> Result<RenderOutput, wgpu::SurfaceError> {
        self.frame_tick = self.frame_tick.wrapping_add(1);
        let frame = self.surface.get_current_texture()?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let s = self.scale_factor;
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let ar = ov.settings.ui_language == UiLanguage::Arabic;
        let palette = palette_from_theme(theme);
        let chrome_rgb = parse_hex_rgb(&theme.chrome_hex, Rgb::new(10, 15, 28));
        let surface_rgb = parse_hex_rgb(&theme.surface_hex, Rgb::new(19, 28, 49));
        let border_rgb = parse_hex_rgb(&theme.border_hex, Rgb::new(30, 41, 59));
        let accent_rgb = parse_hex_rgb(&theme.accent_hex, Rgb::new(56, 189, 248));
        let fg_rgb = parse_hex_rgb(&theme.foreground_hex, Rgb::new(248, 250, 252));
        let muted_rgb = parse_hex_rgb(&theme.muted_foreground_hex, Rgb::new(148, 163, 184));
        let danger_rgb = Rgb::new(248, 113, 113);
        let success_rgb = Rgb::new(34, 197, 94);

        let mut quads: Vec<QuadInstance> = Vec::with_capacity(4096);
        let mut logo_quads: Vec<QuadInstance> = Vec::new();
        let mut bg_quads: Vec<QuadInstance> = Vec::new();
        let mut hits: Vec<HitRegion> = Vec::with_capacity(64);

        // Optional background image quad behind terminal surface.
        let content_area = self.content_area(ov.search_active, ov.settings.show_quick_command_bar);
        if self.bg_bind_group.is_some() {
            let alpha = ov.settings.background_image_opacity.clamp(0.05, 0.9);
            bg_quads.push(QuadInstance {
                pos: [content_area.x, content_area.y],
                size: [content_area.w, content_area.h],
                uv_pos: [0.0, 0.0],
                uv_size: [1.0, 1.0],
                color: [1.0, 1.0, 1.0, alpha],
                mode: 4.0,
                radius: 0.0,
            });
        }

        let ui_px = (12.0 * s).max(10.0);

        // 1. Tab bar + brand mark + customizable toolbar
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

        // Brand logo mark
        let logo_sz = 22.0 * s;
        logo_quads.push(QuadInstance {
            pos: [10.0 * s, (tab_h - logo_sz) * 0.5],
            size: [logo_sz, logo_sz],
            uv_pos: [0.0, 0.0],
            uv_size: [1.0, 1.0],
            color: [1.0, 1.0, 1.0, 1.0],
            mode: 4.0,
            radius: 0.0,
        });

        // Compute right-hand toolbar items first so tabs never overlap them.
        let toolbar_defs = [
            ("Search", "⌕"),
            ("Palette", "⌘"),
            ("SplitV", "◫"),
            ("SplitH", "⬓"),
            ("NewWindow", "❐"),
            ("Settings", "⚙"),
            ("About", "ℹ"),
        ];
        let mut right_x = w - 8.0 * s;
        // Theme quick chip on far right
        let chip_font_px = (10.5 * s).max(9.0);
        let measured_chip_w = self.measure_ui_text_width(&theme.name, chip_font_px);
        let chip_w = (measured_chip_w + 20.0 * s).clamp(112.0 * s, 224.0 * s);
        let chip_rect = Rect {
            x: right_x - chip_w,
            y: (tab_h - 24.0 * s) * 0.5,
            w: chip_w,
            h: 24.0 * s,
        };
        if chip_rect.x > 260.0 * s {
            push_rounded_rect(
                &mut quads,
                chip_rect.x,
                chip_rect.y,
                chip_rect.w,
                chip_rect.h,
                6.0 * s,
                surface_rgb.to_wgpu_rgba(0.95),
            );
            self.draw_ui_text_aligned(
                &mut quads,
                &theme.name,
                chip_rect.x + 8.0 * s,
                chip_rect.y + 4.5 * s,
                chip_font_px,
                accent_rgb.to_wgpu_rgba(1.0),
                chip_rect.w - 16.0 * s,
                Some(Align::Center),
            );
            hits.push(HitRegion {
                rect: chip_rect,
                target: HitTarget::ThemeChip,
            });
            right_x = chip_rect.x - 6.0 * s;
        }

        // Toolbar buttons (right to left)
        for (id, icon) in toolbar_defs.iter().rev() {
            if !ov
                .settings
                .visible_toolbar_items
                .iter()
                .any(|x| x.eq_ignore_ascii_case(id))
            {
                continue;
            }
            let bw = 28.0 * s;
            let bx = right_x - bw;
            if bx < 220.0 * s {
                break;
            }
            let rect = Rect {
                x: bx,
                y: (tab_h - 26.0 * s) * 0.5,
                w: bw,
                h: 26.0 * s,
            };
            push_rounded_rect(
                &mut quads,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0 * s,
                surface_rgb.to_wgpu_rgba(0.65),
            );
            self.draw_ui_text(
                &mut quads,
                icon,
                rect.x + 7.5 * s,
                rect.y + 5.0 * s,
                (12.0 * s).max(10.0),
                fg_rgb.to_wgpu_rgba(0.92),
                bw - 4.0 * s,
            );
            hits.push(HitRegion {
                rect,
                target: HitTarget::Toolbar((*id).to_string()),
            });
            right_x = bx - 4.0 * s;
        }

        // Tabs + '+' + '▾' profile button
        let tabs_left = 40.0 * s;
        let add_controls_w = 64.0 * s;
        let avail_tabs_w = (right_x - tabs_left - add_controls_w - 8.0 * s).max(90.0 * s);
        let tab_count = workspace.tabs.len().max(1);
        let tw = ((avail_tabs_w / tab_count as f32) - 5.0 * s).clamp(72.0 * s, 180.0 * s);
        let mut tx = tabs_left;
        for (i, tab) in workspace.tabs.iter().enumerate() {
            let is_active = i == workspace.active_tab;
            let th = 28.0 * s;
            let ty = (tab_h - th) * 0.5;
            let tab_rect = Rect {
                x: tx,
                y: ty,
                w: tw,
                h: th,
            };
            if is_active {
                push_rounded_rect(
                    &mut quads,
                    tab_rect.x,
                    tab_rect.y,
                    tab_rect.w,
                    tab_rect.h,
                    6.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                push_rect(
                    &mut quads,
                    tab_rect.x + 10.0 * s,
                    tab_rect.y + tab_rect.h - 2.0 * s,
                    (tab_rect.w - 20.0 * s).max(6.0),
                    2.0 * s,
                    accent_rgb.to_wgpu_rgba(1.0),
                );
            }
            let title_color = if is_active { fg_rgb } else { muted_rgb };
            let prefix = if tab.pinned { "📌 " } else { "" };
            let label = format!("{prefix}{}", tab.title);
            self.draw_ui_text(
                &mut quads,
                &label,
                tab_rect.x + 9.0 * s,
                tab_rect.y + 6.0 * s,
                ui_px,
                title_color.to_wgpu_rgba(1.0),
                (tab_rect.w - 28.0 * s).max(20.0),
            );
            let close_rect = Rect {
                x: tab_rect.x + tab_rect.w - 22.0 * s,
                y: tab_rect.y + 2.0 * s,
                w: 20.0 * s,
                h: th - 4.0 * s,
            };
            self.draw_ui_text(
                &mut quads,
                "×",
                close_rect.x + 5.0 * s,
                close_rect.y + 4.0 * s,
                ui_px,
                muted_rgb.to_wgpu_rgba(1.0),
                16.0 * s,
            );
            hits.push(HitRegion {
                rect: tab_rect,
                target: HitTarget::TabSelect(i),
            });
            hits.push(HitRegion {
                rect: close_rect,
                target: HitTarget::TabClose(i),
            });
            tx += tw + 5.0 * s;
        }
        let plus_rect = Rect {
            x: tx,
            y: (tab_h - 26.0 * s) * 0.5,
            w: 26.0 * s,
            h: 26.0 * s,
        };
        push_rounded_rect(
            &mut quads,
            plus_rect.x,
            plus_rect.y,
            plus_rect.w,
            plus_rect.h,
            6.0 * s,
            surface_rgb.to_wgpu_rgba(0.9),
        );
        self.draw_ui_text(
            &mut quads,
            "+",
            plus_rect.x + 8.0 * s,
            plus_rect.y + 4.0 * s,
            ui_px + 2.0,
            accent_rgb.to_wgpu_rgba(1.0),
            18.0 * s,
        );
        hits.push(HitRegion {
            rect: plus_rect,
            target: HitTarget::NewTab,
        });

        let drop_rect = Rect {
            x: plus_rect.x + plus_rect.w + 4.0 * s,
            y: plus_rect.y,
            w: 24.0 * s,
            h: plus_rect.h,
        };
        push_rounded_rect(
            &mut quads,
            drop_rect.x,
            drop_rect.y,
            drop_rect.w,
            drop_rect.h,
            6.0 * s,
            surface_rgb.to_wgpu_rgba(0.9),
        );
        self.draw_ui_text(
            &mut quads,
            "▾",
            drop_rect.x + 7.5 * s,
            drop_rect.y + 5.0 * s,
            ui_px,
            fg_rgb.to_wgpu_rgba(0.9),
            16.0 * s,
        );
        hits.push(HitRegion {
            rect: drop_rect,
            target: HitTarget::ProfileDropdown,
        });

        // 2. Collapsible Search Bar
        if ov.search_active {
            let oy = tab_h;
            let oh = OVERLAY_BAR_HEIGHT * s;
            push_rect(&mut quads, 0.0, oy, w, oh, surface_rgb.to_wgpu_rgba(1.0));
            push_rect(
                &mut quads,
                0.0,
                oy + oh - s,
                w,
                s,
                accent_rgb.to_wgpu_rgba(0.7),
            );
            let q_label = if ar {
                format!("⌕  بحث: {}", ov.search_query)
            } else {
                format!("⌕  Search: {}", ov.search_query)
            };
            self.draw_ui_text(
                &mut quads,
                &q_label,
                12.0 * s,
                oy + 8.0 * s,
                ui_px,
                fg_rgb.to_wgpu_rgba(1.0),
                (w - 280.0 * s).max(120.0),
            );
            let count_txt = if ov.search_total > 0 {
                format!("{} / {}", ov.search_current + 1, ov.search_total)
            } else {
                "0 / 0".into()
            };
            let mut bx = w - 12.0 * s;
            let mut add_btn = |label: &str, bw: f32, active: bool, target: HitTarget| {
                bx -= bw;
                let r = Rect {
                    x: bx,
                    y: oy + 5.0 * s,
                    w: bw,
                    h: oh - 10.0 * s,
                };
                push_rounded_rect(
                    &mut quads,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    4.0 * s,
                    if active {
                        accent_rgb.to_wgpu_rgba(0.35)
                    } else {
                        chrome_rgb.to_wgpu_rgba(0.85)
                    },
                );
                self.draw_ui_text(
                    &mut quads,
                    label,
                    r.x + 8.0 * s,
                    r.y + 4.5 * s,
                    (11.0 * s).max(9.0),
                    fg_rgb.to_wgpu_rgba(1.0),
                    bw - 10.0 * s,
                );
                hits.push(HitRegion { rect: r, target });
                bx -= 6.0 * s;
            };
            add_btn("×", 28.0 * s, false, HitTarget::SearchClose);
            add_btn("▼", 28.0 * s, false, HitTarget::SearchNext);
            add_btn("▲", 28.0 * s, false, HitTarget::SearchPrev);
            add_btn(
                "Aa",
                34.0 * s,
                ov.search_case_sensitive,
                HitTarget::SearchCaseToggle,
            );
            self.draw_ui_text(
                &mut quads,
                &count_txt,
                bx - 64.0 * s,
                oy + 9.0 * s,
                (11.0 * s).max(9.0),
                muted_rgb.to_wgpu_rgba(1.0),
                60.0 * s,
            );
        }

        // 3. Active tab split panes + terminal cells
        let mut pane_rects = Vec::new();
        let mut dividers = Vec::new();
        if let Some(tab) = workspace.active_tab() {
            tab.root
                .layout(content_area, &mut pane_rects, &mut dividers);
            for div in &dividers {
                push_rect(
                    &mut quads,
                    div.rect.x,
                    div.rect.y,
                    div.rect.w,
                    div.rect.h,
                    border_rgb.to_wgpu_rgba(1.0),
                );
            }

            let term_font_px = (self.font_size * s).max(10.0);
            let cell_w = self.cell_width;
            let cell_h = self.cell_height;
            let pad_x = 12.0 * s;
            let pad_y = 8.0 * s;
            let font_sig = self.font_signature(ov.settings);

            for &(pane_id, rect) in &pane_rects {
                let is_focused = pane_id == tab.active_pane_id;
                if is_focused {
                    push_rect(
                        &mut quads,
                        rect.x,
                        rect.y,
                        rect.w,
                        2.0 * s,
                        accent_rgb.to_wgpu_rgba(0.9),
                    );
                }

                if let Some(pane) = tab.root.find_pane(pane_id) {
                    let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
                    let lines = term.visible_lines(pane.scroll_offset);
                    let search_matches = if ov.search_active && !ov.search_query.is_empty() {
                        term.active_buffer()
                            .search(ov.search_query, ov.search_case_sensitive)
                    } else {
                        Vec::new()
                    };
                    let abs_top = term
                        .active_buffer()
                        .total_lines()
                        .saturating_sub(term.rows() + pane.scroll_offset);
                    let effective_cursor_shape = term
                        .preferred_cursor_shape
                        .unwrap_or(ov.settings.cursor_shape);

                    struct RowSnapshot {
                        row_idx: usize,
                        y: f32,
                        revision: u64,
                        text: String,
                        byte_to_cell: Vec<usize>,
                        fg_colors: Vec<Rgb>,
                        attrs: Vec<CellAttributes>,
                        url_cols: Vec<bool>,
                        search_hits: Vec<(usize, usize, f32)>,
                        is_pure_ascii: bool,
                    }

                    let mut rows_to_draw: Vec<RowSnapshot> = Vec::with_capacity(lines.len());
                    let mut deco_quads: Vec<QuadInstance> = Vec::new();
                    let mut row_deco_quads: Vec<QuadInstance> = Vec::new();
                    for (row_idx, line) in lines.iter().enumerate() {
                        let y = rect.y + pad_y + row_idx as f32 * cell_h;
                        if y > rect.y + rect.h {
                            break;
                        }
                        row_deco_quads.clear();
                        let mut run_start: Option<usize> = None;
                        let mut run_rgb = palette.background;
                        let mut row_text = String::with_capacity(line.cells.len());
                        let mut byte_to_cell = Vec::with_capacity(line.cells.len());
                        let mut row_fg = Vec::with_capacity(line.cells.len());
                        let mut row_attrs = Vec::with_capacity(line.cells.len());
                        let mut row_urls = Vec::with_capacity(line.cells.len());
                        let mut pure_ascii = true;

                        for (col_idx, cell) in line.cells.iter().enumerate() {
                            let inv = cell.attrs.contains(CellAttributes::INVERSE);
                            let mut fg = cell.fg.resolve(&palette, true);
                            let mut bg = cell.bg.resolve(&palette, false);
                            if inv {
                                std::mem::swap(&mut fg, &mut bg);
                            }
                            if cell.attrs.contains(CellAttributes::BOLD) {
                                fg = brighten_rgb(fg);
                            }
                            if cell.attrs.contains(CellAttributes::DIM) {
                                fg = dim_rgb(fg, palette.background);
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

                            // Cell-grid decoration lines (applied in Pass A only for pure ASCII rows;
                            // shaped/Arabic rows emit glyph-aligned decorations in draw_terminal_row_cached).
                            let cx = rect.x + pad_x + col_idx as f32 * cell_w;
                            let fg_rgba = fg.to_wgpu_rgba(1.0);
                            if cell.hyperlink_id != 0
                                || cell.attrs.contains(CellAttributes::UNDERLINE)
                            {
                                push_rect(
                                    &mut row_deco_quads,
                                    cx,
                                    y + cell_h - 2.0 * s,
                                    cell_w + 0.5,
                                    (1.2 * s).max(1.0),
                                    if cell.hyperlink_id != 0 {
                                        accent_rgb.to_wgpu_rgba(0.85)
                                    } else {
                                        fg_rgba
                                    },
                                );
                            } else if cell.attrs.contains(CellAttributes::DOUBLE_UNDERLINE) {
                                push_rect(
                                    &mut row_deco_quads,
                                    cx,
                                    y + cell_h - 3.5 * s,
                                    cell_w + 0.5,
                                    1.0 * s,
                                    fg_rgba,
                                );
                                push_rect(
                                    &mut row_deco_quads,
                                    cx,
                                    y + cell_h - 1.5 * s,
                                    cell_w + 0.5,
                                    1.0 * s,
                                    fg_rgba,
                                );
                            } else if cell.attrs.contains(CellAttributes::CURLY_UNDERLINE) {
                                let wave = if col_idx % 2 == 0 { 0.0 } else { 1.5 * s };
                                push_rect(
                                    &mut row_deco_quads,
                                    cx,
                                    y + cell_h - 2.5 * s + wave * 0.5,
                                    cell_w + 0.5,
                                    (1.4 * s).max(1.0),
                                    danger_rgb.to_wgpu_rgba(0.9),
                                );
                            }
                            if cell.attrs.contains(CellAttributes::STRIKETHROUGH) {
                                push_rect(
                                    &mut row_deco_quads,
                                    cx,
                                    y + cell_h * 0.52,
                                    cell_w + 0.5,
                                    (1.1 * s).max(1.0),
                                    fg_rgba,
                                );
                            }

                            row_fg.push(fg);
                            row_attrs.push(cell.attrs);
                            row_urls.push(cell.hyperlink_id != 0);

                            if !cell.is_wide_continuation() {
                                let ch = if cell.ch == '\0' { ' ' } else { cell.ch };
                                if !ch.is_ascii() || !cell.combining.is_empty() {
                                    pure_ascii = false;
                                }
                                row_text.push(ch);
                                if !cell.combining.is_empty() {
                                    row_text.push_str(&cell.combining);
                                }
                                let end_b = row_text.len();
                                byte_to_cell.resize(end_b, col_idx);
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

                        // Collect search matches for this row (drawn at cell grid for pure ASCII,
                        // and at shaped glyph spans inside draw_terminal_row_cached for mixed/Arabic rows).
                        let mut search_hits: Vec<(usize, usize, f32)> = Vec::new();
                        for (mi, m) in search_matches.iter().enumerate() {
                            if m.abs_row == abs_top + row_idx {
                                let alpha = if mi == pane.search_idx { 0.65 } else { 0.28 };
                                search_hits.push((m.col_start, m.col_len, alpha));
                                if pure_ascii {
                                    let mx = rect.x + pad_x + m.col_start as f32 * cell_w;
                                    let mw = m.col_len as f32 * cell_w;
                                    push_rect(
                                        &mut quads,
                                        mx,
                                        y,
                                        mw,
                                        cell_h,
                                        [0.96, 0.62, 0.04, alpha],
                                    );
                                }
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

                        if pure_ascii {
                            deco_quads.append(&mut row_deco_quads);
                        }

                        rows_to_draw.push(RowSnapshot {
                            row_idx,
                            y,
                            revision: line.revision,
                            text: row_text,
                            byte_to_cell,
                            fg_colors: row_fg,
                            attrs: row_attrs,
                            url_cols: row_urls,
                            search_hits,
                            is_pure_ascii: pure_ascii,
                        });
                    }

                    // Cursor
                    if is_focused
                        && pane.scroll_offset == 0
                        && term.cursor_visible
                        && ov.cursor_blink_on
                    {
                        let cx = rect.x + pad_x + term.cursor_col as f32 * cell_w;
                        let cy = rect.y + pad_y + term.cursor_row as f32 * cell_h;
                        let cursor_rgba = palette.cursor.to_wgpu_rgba(0.95);
                        match effective_cursor_shape {
                            CursorShape::Bar => {
                                push_rect(
                                    &mut quads,
                                    cx,
                                    cy,
                                    (2.2 * s).max(2.0),
                                    cell_h,
                                    cursor_rgba,
                                );
                            }
                            CursorShape::Block => {
                                push_rect(
                                    &mut quads,
                                    cx,
                                    cy,
                                    cell_w,
                                    cell_h,
                                    palette.cursor.to_wgpu_rgba(0.45),
                                );
                            }
                            CursorShape::Underline => {
                                push_rect(
                                    &mut quads,
                                    cx,
                                    cy + cell_h - 2.5 * s,
                                    cell_w,
                                    (2.5 * s).max(2.0),
                                    cursor_rgba,
                                );
                            }
                        }
                    }

                    drop(term);
                    quads.extend(deco_quads);

                    // Pass B: Cell-aligned ASCII or cached HarfBuzz/OpenType RTL shaped glyphs
                    for row in rows_to_draw {
                        if row.text.trim().is_empty() {
                            continue;
                        }
                        self.draw_terminal_row_cached(
                            &mut quads,
                            pane_id,
                            row.row_idx,
                            row.revision,
                            &row.text,
                            &row.byte_to_cell,
                            &row.fg_colors,
                            &row.attrs,
                            &row.url_cols,
                            &row.search_hits,
                            row.is_pure_ascii,
                            rect.x + pad_x,
                            row.y,
                            term_font_px,
                            rect.w - pad_x * 2.0,
                            fg_rgb,
                            accent_rgb,
                            danger_rgb,
                            s,
                            font_sig,
                            ov.cursor_blink_on,
                            ov.settings.enable_arabic_shaping,
                        );
                    }
                }
            }
        }

        // 4. Optional Quick Command Assist bar
        let status_h = STATUS_BAR_HEIGHT * s;
        if ov.settings.show_quick_command_bar {
            let qy = h - status_h - QUICK_BAR_HEIGHT * s;
            let qh = QUICK_BAR_HEIGHT * s;
            push_rect(&mut quads, 0.0, qy, w, qh, surface_rgb.to_wgpu_rgba(0.98));
            push_rect(&mut quads, 0.0, qy, w, s, border_rgb.to_wgpu_rgba(1.0));

            let mut rx = w - 8.0 * s;
            let mut qbtn = |label: &str, bw: f32, col: Rgb, target: HitTarget| {
                rx -= bw;
                let r = Rect {
                    x: rx,
                    y: qy + 6.0 * s,
                    w: bw,
                    h: qh - 12.0 * s,
                };
                push_rounded_rect(
                    &mut quads,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    5.0 * s,
                    chrome_rgb.to_wgpu_rgba(0.95),
                );
                self.draw_ui_text(
                    &mut quads,
                    label,
                    r.x + 8.0 * s,
                    r.y + 5.0 * s,
                    (11.0 * s).max(9.0),
                    col.to_wgpu_rgba(1.0),
                    bw - 10.0 * s,
                );
                hits.push(HitRegion { rect: r, target });
                rx -= 5.0 * s;
            };
            qbtn(
                if ar { "إيقاف" } else { "Kill" },
                50.0 * s,
                danger_rgb,
                HitTarget::QuickKill,
            );
            qbtn(
                if ar { "تصدير" } else { "Export" },
                56.0 * s,
                fg_rgb,
                HitTarget::QuickExport,
            );
            qbtn(
                if ar { "مسح" } else { "Clear" },
                50.0 * s,
                fg_rgb,
                HitTarget::QuickClear,
            );
            qbtn("Ctrl+C", 54.0 * s, accent_rgb, HitTarget::QuickCtrlC);
            qbtn(
                if ar { "إرسال" } else { "Send" },
                52.0 * s,
                success_rgb,
                HitTarget::QuickSend,
            );

            let input_w = (rx - 14.0 * s).min(460.0 * s).max(140.0 * s);
            let input_rect = Rect {
                x: 10.0 * s,
                y: qy + 6.0 * s,
                w: input_w,
                h: qh - 12.0 * s,
            };
            push_rounded_rect(
                &mut quads,
                input_rect.x,
                input_rect.y,
                input_rect.w,
                input_rect.h,
                5.0 * s,
                chrome_rgb.to_wgpu_rgba(1.0),
            );
            if ov.quick_bar_focused {
                push_rect(
                    &mut quads,
                    input_rect.x + 2.0 * s,
                    input_rect.y + input_rect.h - 2.0 * s,
                    input_rect.w - 4.0 * s,
                    2.0 * s,
                    accent_rgb.to_wgpu_rgba(1.0),
                );
            }
            let prompt = if ov.quick_bar_text.is_empty() {
                if ar {
                    "أمر سريع ❯  (انقر للكتابة)"
                } else {
                    "Quick cmd ❯  (click to type)"
                }
                .to_string()
            } else {
                format!("❯ {}", ov.quick_bar_text)
            };
            self.draw_ui_text(
                &mut quads,
                &prompt,
                input_rect.x + 8.0 * s,
                input_rect.y + 5.0 * s,
                (11.0 * s).max(9.0),
                if ov.quick_bar_text.is_empty() {
                    muted_rgb.to_wgpu_rgba(0.9)
                } else {
                    fg_rgb.to_wgpu_rgba(1.0)
                },
                input_rect.w - 16.0 * s,
            );
            hits.push(HitRegion {
                rect: input_rect,
                target: HitTarget::QuickInputFocus,
            });

            // History suggestion chips next to quick input (never auto-executed)
            let mut sx = input_rect.x + input_rect.w + 8.0 * s;
            for sug in ov.quick_suggestions.iter().take(4) {
                let sw = ((sug.chars().count() as f32 * 6.8 + 18.0) * s).clamp(50.0 * s, 140.0 * s);
                if sx + sw > rx - 6.0 * s {
                    break;
                }
                let sr = Rect {
                    x: sx,
                    y: qy + 8.0 * s,
                    w: sw,
                    h: qh - 16.0 * s,
                };
                push_rounded_rect(
                    &mut quads,
                    sr.x,
                    sr.y,
                    sr.w,
                    sr.h,
                    4.0 * s,
                    chrome_rgb.to_wgpu_rgba(0.8),
                );
                self.draw_ui_text(
                    &mut quads,
                    sug,
                    sr.x + 6.0 * s,
                    sr.y + 3.5 * s,
                    (10.0 * s).max(9.0),
                    accent_rgb.to_wgpu_rgba(0.9),
                    sr.w - 12.0 * s,
                );
                hits.push(HitRegion {
                    rect: sr,
                    target: HitTarget::QuickSuggestion(sug.clone()),
                });
                sx += sw + 5.0 * s;
            }
        }

        // 5. Status bar
        let status_y = h - status_h;
        push_rect(
            &mut quads,
            0.0,
            status_y,
            w,
            status_h,
            chrome_rgb.to_wgpu_rgba(1.0),
        );
        push_rect(
            &mut quads,
            0.0,
            status_y,
            w,
            s,
            border_rgb.to_wgpu_rgba(1.0),
        );
        let status_text = if let Some(hint) = ov.status_hint {
            format!("  {hint}")
        } else if let Some(pane) = workspace.active_pane() {
            let term = pane.session.state.lock().unwrap_or_else(|e| e.into_inner());
            let cwd = term.current_working_dir.as_deref().unwrap_or("");
            let bidi_lbl = if ov.settings.enable_arabic_shaping && ov.settings.enable_bidi_layout {
                "AR/BiDi ON"
            } else {
                "AR/BiDi OFF"
            };
            format!(
                "  {}  |  {}  |  {}  |  {}×{}  |  {:.0}pt  |  {}",
                pane.shell_name,
                ov.caps.release_name,
                bidi_lbl,
                term.cols(),
                term.rows(),
                self.font_size,
                cwd
            )
        } else {
            format!("  {} v{}", AppMetadata::PRODUCT_NAME, AppMetadata::VERSION)
        };
        self.draw_ui_text(
            &mut quads,
            &status_text,
            6.0 * s,
            status_y + 5.0 * s,
            (11.0 * s).max(9.0),
            muted_rgb.to_wgpu_rgba(1.0),
            w - 16.0 * s,
        );

        // 6. Floating Command Palette overlay
        if ov.palette_active {
            let pw = (580.0 * s).min(w - 40.0 * s);
            let px = (w - pw) * 0.5;
            let py = tab_h + 24.0 * s;
            let filtered = filter_palette_entries(ov.palette_entries, ov.palette_query);
            let visible_count = filtered.len().min(10);
            let row_h = 28.0 * s;
            let ph = 54.0 * s + visible_count as f32 * row_h + 12.0 * s;
            push_rounded_rect(
                &mut quads,
                px - 2.0 * s,
                py - 2.0 * s,
                pw + 4.0 * s,
                ph + 4.0 * s,
                10.0 * s,
                accent_rgb.to_wgpu_rgba(0.65),
            );
            push_rounded_rect(
                &mut quads,
                px,
                py,
                pw,
                ph,
                9.0 * s,
                surface_rgb.to_wgpu_rgba(0.98),
            );
            push_rounded_rect(
                &mut quads,
                px + 12.0 * s,
                py + 12.0 * s,
                pw - 24.0 * s,
                32.0 * s,
                6.0 * s,
                chrome_rgb.to_wgpu_rgba(1.0),
            );
            let p_prompt = format!("⌘  {}", ov.palette_query);
            self.draw_ui_text(
                &mut quads,
                &p_prompt,
                px + 20.0 * s,
                py + 20.0 * s,
                (12.5 * s).max(10.0),
                fg_rgb.to_wgpu_rgba(1.0),
                pw - 40.0 * s,
            );
            let scroll_start = ov.palette_selected.saturating_sub(9);
            for (slot, (orig_idx, entry)) in filtered.iter().skip(scroll_start).take(10).enumerate()
            {
                let ry = py + 52.0 * s + slot as f32 * row_h;
                let selected = scroll_start + slot == ov.palette_selected;
                let r = Rect {
                    x: px + 10.0 * s,
                    y: ry,
                    w: pw - 20.0 * s,
                    h: row_h - 2.0 * s,
                };
                if selected {
                    push_rounded_rect(
                        &mut quads,
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        5.0 * s,
                        accent_rgb.to_wgpu_rgba(0.28),
                    );
                }
                self.draw_ui_text(
                    &mut quads,
                    &entry.label,
                    r.x + 10.0 * s,
                    r.y + 5.5 * s,
                    (11.5 * s).max(10.0),
                    if selected {
                        fg_rgb.to_wgpu_rgba(1.0)
                    } else {
                        muted_rgb.to_wgpu_rgba(1.0)
                    },
                    r.w - 20.0 * s,
                );
                hits.push(HitRegion {
                    rect: r,
                    target: HitTarget::PaletteItem(*orig_idx),
                });
            }
        }

        // 7. Modals, Settings, About, Context Menus
        self.render_modal(
            &mut quads,
            &mut logo_quads,
            &mut hits,
            workspace,
            ov,
            w,
            h,
            s,
            chrome_rgb,
            surface_rgb,
            border_rgb,
            accent_rgb,
            fg_rgb,
            muted_rgb,
            danger_rgb,
            success_rgb,
        );

        // Trim shaping cache periodically
        if self.row_cache.len() > MAX_SHAPED_ROW_CACHE {
            let cutoff = self.frame_tick.saturating_sub(120);
            self.row_cache.retain(|_, v| v.last_tick >= cutoff);
            if self.row_cache.len() > MAX_SHAPED_ROW_CACHE {
                self.row_cache.clear();
            }
        }

        // Upload & render layers (bg image -> ui/terminal quads -> logo)
        let mut all_quads = Vec::with_capacity(bg_quads.len() + quads.len() + logo_quads.len());
        let bg_len = bg_quads.len() as u32;
        let main_len = quads.len() as u32;
        let logo_len = logo_quads.len() as u32;
        all_quads.extend(bg_quads);
        all_quads.extend(quads);
        all_quads.extend(logo_quads);

        let instance_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("quad-instances"),
                contents: bytemuck::cast_slice(&all_quads),
                usage: wgpu::BufferUsages::VERTEX,
            });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("hterminal-encoder"),
            });

        {
            let clear = palette
                .background
                .to_wgpu_rgba(ov.settings.background_opacity.clamp(0.3, 1.0));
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
                            a: clear[3] as f64,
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

            if bg_len > 0 {
                if let Some(ref bg_group) = self.bg_bind_group {
                    rpass.set_bind_group(2, bg_group, &[]);
                    rpass.draw(0..6, 0..bg_len);
                }
            }
            if main_len > 0 {
                rpass.set_bind_group(2, &self.logo_bind_group, &[]);
                rpass.draw(0..6, bg_len..(bg_len + main_len));
            }
            if logo_len > 0 {
                rpass.set_bind_group(2, &self.logo_bind_group, &[]);
                rpass.draw(0..6, (bg_len + main_len)..(bg_len + main_len + logo_len));
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(RenderOutput {
            hits,
            dividers,
            pane_rects,
            content_area,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_modal(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        logo_quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        workspace: &Workspace,
        ov: &UiOverlays<'_>,
        w: f32,
        h: f32,
        s: f32,
        chrome_rgb: Rgb,
        surface_rgb: Rgb,
        border_rgb: Rgb,
        accent_rgb: Rgb,
        fg_rgb: Rgb,
        muted_rgb: Rgb,
        danger_rgb: Rgb,
        success_rgb: Rgb,
    ) {
        let ar = ov.settings.ui_language == UiLanguage::Arabic;
        match ov.modal {
            ModalState::None => {}
            ModalState::PasteConfirm { warning, text } => {
                push_rect(quads, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.55]);
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = (520.0 * s).min(w - 32.0 * s);
                let mh = 210.0 * s;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                push_rounded_rect(
                    quads,
                    mx - 2.0 * s,
                    my - 2.0 * s,
                    mw + 4.0 * s,
                    mh + 4.0 * s,
                    10.0 * s,
                    danger_rgb.to_wgpu_rgba(0.8),
                );
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    9.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                let title = if ar {
                    "⚠ تحذير أمان اللصق (Paste Guard)"
                } else {
                    "⚠ Paste Security Guard"
                };
                self.draw_ui_text(
                    quads,
                    title,
                    mx + 18.0 * s,
                    my + 16.0 * s,
                    14.0 * s,
                    danger_rgb.to_wgpu_rgba(1.0),
                    mw - 36.0 * s,
                );
                self.draw_ui_text(
                    quads,
                    warning,
                    mx + 18.0 * s,
                    my + 50.0 * s,
                    12.0 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 36.0 * s,
                );
                let preview: String = text.replace(['\r', '\n'], " ↵ ").chars().take(68).collect();
                push_rounded_rect(
                    quads,
                    mx + 18.0 * s,
                    my + 98.0 * s,
                    mw - 36.0 * s,
                    36.0 * s,
                    5.0 * s,
                    chrome_rgb.to_wgpu_rgba(1.0),
                );
                self.draw_ui_text(
                    quads,
                    &preview,
                    mx + 26.0 * s,
                    my + 109.0 * s,
                    11.0 * s,
                    muted_rgb.to_wgpu_rgba(1.0),
                    mw - 52.0 * s,
                );

                let cancel_r = Rect {
                    x: mx + mw - 270.0 * s,
                    y: my + mh - 48.0 * s,
                    w: 100.0 * s,
                    h: 32.0 * s,
                };
                let ok_r = Rect {
                    x: mx + mw - 158.0 * s,
                    y: my + mh - 48.0 * s,
                    w: 140.0 * s,
                    h: 32.0 * s,
                };
                self.draw_button(
                    quads,
                    hits,
                    cancel_r,
                    if ar { "إلغاء" } else { "Cancel" },
                    chrome_rgb,
                    fg_rgb,
                    HitTarget::PasteConfirmCancel,
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    ok_r,
                    if ar {
                        "تنقية ولصق"
                    } else {
                        "Sanitize & Paste"
                    },
                    danger_rgb,
                    Rgb::new(15, 23, 42),
                    HitTarget::PasteConfirmProceed,
                    s,
                );
            }
            ModalState::About { show_notices } => {
                push_rect(quads, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.55]);
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = (560.0 * s).min(w - 32.0 * s);
                let mh = 340.0 * s;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                push_rounded_rect(
                    quads,
                    mx - 2.0 * s,
                    my - 2.0 * s,
                    mw + 4.0 * s,
                    mh + 4.0 * s,
                    10.0 * s,
                    accent_rgb.to_wgpu_rgba(0.7),
                );
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    9.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                let lsz = 48.0 * s;
                logo_quads.push(QuadInstance {
                    pos: [mx + 20.0 * s, my + 20.0 * s],
                    size: [lsz, lsz],
                    uv_pos: [0.0, 0.0],
                    uv_size: [1.0, 1.0],
                    color: [1.0, 1.0, 1.0, 1.0],
                    mode: 4.0,
                    radius: 0.0,
                });
                self.draw_ui_text(
                    quads,
                    &format!("{} v{}", AppMetadata::PRODUCT_NAME, AppMetadata::VERSION),
                    mx + 82.0 * s,
                    my + 22.0 * s,
                    16.0 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 110.0 * s,
                );
                self.draw_ui_text(
                    quads,
                    AppMetadata::SUBTITLE,
                    mx + 82.0 * s,
                    my + 48.0 * s,
                    11.5 * s,
                    muted_rgb.to_wgpu_rgba(1.0),
                    mw - 110.0 * s,
                );

                if *show_notices {
                    let notices = [
                        "Third-Party Open Source Notices (Rust-native, zero .NET):",
                        "• winit / wgpu / pollster / bytemuck (MIT / Apache-2.0)",
                        "• cosmic-text / rustybuzz / swash (MIT / Apache-2.0)",
                        "• unicode-bidi / unicode-segmentation / unicode-normalization",
                        "• portable-pty / arboard / image / sha2 / chrono / serde",
                        "• Full details: see THIRD_PARTY_NOTICES.md",
                    ];
                    for (i, line) in notices.iter().enumerate() {
                        self.draw_ui_text(
                            quads,
                            line,
                            mx + 24.0 * s,
                            my + 90.0 * s + i as f32 * 26.0 * s,
                            11.5 * s,
                            fg_rgb.to_wgpu_rgba(1.0),
                            mw - 48.0 * s,
                        );
                    }
                } else {
                    let rows = [
                        format!(
                            "Developer: {}  •  License: {}",
                            AppMetadata::DEVELOPER,
                            AppMetadata::LICENSE
                        ),
                        format!("OS: {} ({})", ov.caps.release_name, ov.caps.architecture),
                        format!(
                            "Desktop: {} • Display: {}",
                            ov.caps.desktop_environment, ov.caps.display_server
                        ),
                        format!("PTY Backend: {}", ov.caps.pty_backend_name),
                        "Arabic Engine: UAX #9 + cosmic-text (HarfBuzz/rustybuzz)".to_string(),
                        AppMetadata::COPYRIGHT_NOTICE_FULL.to_string(),
                    ];
                    for (i, line) in rows.iter().enumerate() {
                        self.draw_ui_text(
                            quads,
                            line,
                            mx + 24.0 * s,
                            my + 90.0 * s + i as f32 * 28.0 * s,
                            12.0 * s,
                            if i == 5 {
                                muted_rgb.to_wgpu_rgba(1.0)
                            } else {
                                fg_rgb.to_wgpu_rgba(1.0)
                            },
                            mw - 48.0 * s,
                        );
                    }
                }
                let n_r = Rect {
                    x: mx + 20.0 * s,
                    y: my + mh - 48.0 * s,
                    w: 180.0 * s,
                    h: 32.0 * s,
                };
                let c_r = Rect {
                    x: mx + mw - 110.0 * s,
                    y: my + mh - 48.0 * s,
                    w: 90.0 * s,
                    h: 32.0 * s,
                };
                self.draw_button(
                    quads,
                    hits,
                    n_r,
                    if *show_notices {
                        if ar {
                            "معلومات النظام"
                        } else {
                            "System Info"
                        }
                    } else if ar {
                        "إشعارات الطرف الثالث"
                    } else {
                        "Third-Party Notices"
                    },
                    chrome_rgb,
                    accent_rgb,
                    HitTarget::AboutToggleNotices,
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    c_r,
                    if ar { "إغلاق" } else { "Close" },
                    accent_rgb,
                    Rgb::new(10, 15, 28),
                    HitTarget::ModalClose,
                    s,
                );
            }
            ModalState::ExportPicker => {
                push_rect(quads, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.5]);
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = 380.0 * s;
                let mh = 160.0 * s;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    9.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                self.draw_ui_text(
                    quads,
                    if ar {
                        "تصدير مخرجات الجلسة"
                    } else {
                        "Export Terminal Output"
                    },
                    mx + 20.0 * s,
                    my + 16.0 * s,
                    14.0 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 40.0 * s,
                );
                let bw = 104.0 * s;
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + 20.0 * s,
                        y: my + 68.0 * s,
                        w: bw,
                        h: 36.0 * s,
                    },
                    "TXT",
                    chrome_rgb,
                    fg_rgb,
                    HitTarget::ExportFormat("txt"),
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + 138.0 * s,
                        y: my + 68.0 * s,
                        w: bw,
                        h: 36.0 * s,
                    },
                    "HTML",
                    chrome_rgb,
                    accent_rgb,
                    HitTarget::ExportFormat("html"),
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + 256.0 * s,
                        y: my + 68.0 * s,
                        w: bw,
                        h: 36.0 * s,
                    },
                    "Markdown",
                    chrome_rgb,
                    success_rgb,
                    HitTarget::ExportFormat("md"),
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + mw - 104.0 * s,
                        y: my + mh - 40.0 * s,
                        w: 84.0 * s,
                        h: 28.0 * s,
                    },
                    if ar { "إغلاق" } else { "Cancel" },
                    chrome_rgb,
                    muted_rgb,
                    HitTarget::ModalClose,
                    s,
                );
            }
            ModalState::RenameTab { text, .. } => {
                push_rect(quads, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.5]);
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = 380.0 * s;
                let mh = 150.0 * s;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    9.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );
                self.draw_ui_text(
                    quads,
                    if ar {
                        "إعادة تسمية التبويب"
                    } else {
                        "Rename Tab"
                    },
                    mx + 20.0 * s,
                    my + 16.0 * s,
                    14.0 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 40.0 * s,
                );
                push_rounded_rect(
                    quads,
                    mx + 20.0 * s,
                    my + 52.0 * s,
                    mw - 40.0 * s,
                    32.0 * s,
                    5.0 * s,
                    chrome_rgb.to_wgpu_rgba(1.0),
                );
                self.draw_ui_text(
                    quads,
                    text,
                    mx + 28.0 * s,
                    my + 60.0 * s,
                    12.5 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 56.0 * s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + mw - 196.0 * s,
                        y: my + mh - 44.0 * s,
                        w: 84.0 * s,
                        h: 30.0 * s,
                    },
                    if ar { "إلغاء" } else { "Cancel" },
                    chrome_rgb,
                    muted_rgb,
                    HitTarget::ModalClose,
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + mw - 104.0 * s,
                        y: my + mh - 44.0 * s,
                        w: 84.0 * s,
                        h: 30.0 * s,
                    },
                    if ar { "حفظ" } else { "Save" },
                    accent_rgb,
                    Rgb::new(10, 15, 28),
                    HitTarget::RenameConfirm,
                    s,
                );
            }
            ModalState::ProfileMenu => {
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = 260.0 * s;
                let row_h = 28.0 * s;
                let count = ov.profiles_list.len().max(1);
                let mh = count as f32 * row_h + 12.0 * s;
                let mx = 80.0 * s;
                let my = TAB_BAR_HEIGHT * s + 4.0 * s;
                push_rounded_rect(
                    quads,
                    mx - 1.0 * s,
                    my - 1.0 * s,
                    mw + 2.0 * s,
                    mh + 2.0 * s,
                    8.0 * s,
                    accent_rgb.to_wgpu_rgba(0.6),
                );
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    7.0 * s,
                    surface_rgb.to_wgpu_rgba(0.98),
                );
                for (i, prof) in ov.profiles_list.iter().enumerate() {
                    let r = Rect {
                        x: mx + 6.0 * s,
                        y: my + 6.0 * s + i as f32 * row_h,
                        w: mw - 12.0 * s,
                        h: row_h - 2.0 * s,
                    };
                    self.draw_ui_text(
                        quads,
                        &format!("▸  {}", prof.name),
                        r.x + 8.0 * s,
                        r.y + 5.0 * s,
                        11.5 * s,
                        fg_rgb.to_wgpu_rgba(1.0),
                        r.w - 16.0 * s,
                    );
                    hits.push(HitRegion {
                        rect: r,
                        target: HitTarget::ProfileMenuItem(prof.id.clone()),
                    });
                }
            }
            ModalState::TabContextMenu { tab_idx, x, y } => {
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let pinned = workspace.tabs.get(*tab_idx).is_some_and(|t| t.pinned);
                let items = [
                    (
                        if ar {
                            "إعادة تسمية"
                        } else {
                            "Rename"
                        },
                        ContextAction::TabRename(*tab_idx),
                    ),
                    (
                        if pinned {
                            if ar {
                                "إلغاء التثبيت"
                            } else {
                                "Unpin Tab"
                            }
                        } else if ar {
                            "تثبيت التبويب"
                        } else {
                            "Pin Tab"
                        },
                        ContextAction::TabTogglePin(*tab_idx),
                    ),
                    (
                        if ar {
                            "نسخ التبويب"
                        } else {
                            "Duplicate Tab"
                        },
                        ContextAction::TabDuplicate(*tab_idx),
                    ),
                    (
                        if ar {
                            "تقسيم عمودي"
                        } else {
                            "Split Vertical"
                        },
                        ContextAction::TabSplitV(*tab_idx),
                    ),
                    (
                        if ar {
                            "تقسيم أفقي"
                        } else {
                            "Split Horizontal"
                        },
                        ContextAction::TabSplitH(*tab_idx),
                    ),
                    (
                        if ar {
                            "إغلاق الأخرى"
                        } else {
                            "Close Others"
                        },
                        ContextAction::TabCloseOthers(*tab_idx),
                    ),
                    (
                        if ar {
                            "إغلاق التبويب"
                        } else {
                            "Close Tab"
                        },
                        ContextAction::TabClose(*tab_idx),
                    ),
                ];
                self.draw_context_menu(
                    quads,
                    hits,
                    *x,
                    *y,
                    w,
                    h,
                    s,
                    surface_rgb,
                    border_rgb,
                    fg_rgb,
                    &items,
                );
            }
            ModalState::PaneContextMenu { x, y } => {
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let items = [
                    (
                        if ar { "نسخ التحديد" } else { "Copy" },
                        ContextAction::PaneCopy,
                    ),
                    (
                        if ar { "لصق آمن" } else { "Paste" },
                        ContextAction::PanePaste,
                    ),
                    (
                        if ar { "مسح الشاشة" } else { "Clear" },
                        ContextAction::PaneClear,
                    ),
                    (
                        if ar {
                            "تقسيم عمودي"
                        } else {
                            "Split Vertical"
                        },
                        ContextAction::PaneSplitV,
                    ),
                    (
                        if ar {
                            "تقسيم أفقي"
                        } else {
                            "Split Horizontal"
                        },
                        ContextAction::PaneSplitH,
                    ),
                    (
                        if ar {
                            "تصدير المخرجات"
                        } else {
                            "Export..."
                        },
                        ContextAction::PaneExport,
                    ),
                    (
                        if ar {
                            "إغلاق اللوحة"
                        } else {
                            "Close Pane"
                        },
                        ContextAction::PaneClose,
                    ),
                ];
                self.draw_context_menu(
                    quads,
                    hits,
                    *x,
                    *y,
                    w,
                    h,
                    s,
                    surface_rgb,
                    border_rgb,
                    fg_rgb,
                    &items,
                );
            }
            ModalState::Settings {
                active_tab,
                draft,
                focused_field,
                selected_profile_idx,
                theme_draft,
                profile_draft,
                feedback,
            } => {
                push_rect(quads, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.6]);
                hits.push(HitRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    target: HitTarget::ModalBackdrop,
                });
                let mw = (800.0 * s).min(w - 28.0 * s);
                let mh = (600.0 * s).min(h - 24.0 * s);
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                push_rounded_rect(
                    quads,
                    mx - 2.0 * s,
                    my - 2.0 * s,
                    mw + 4.0 * s,
                    mh + 4.0 * s,
                    10.0 * s,
                    accent_rgb.to_wgpu_rgba(0.65),
                );
                push_rounded_rect(
                    quads,
                    mx,
                    my,
                    mw,
                    mh,
                    9.0 * s,
                    surface_rgb.to_wgpu_rgba(1.0),
                );

                self.draw_ui_text(
                    quads,
                    if ar {
                        "⚙ إعدادات H-TerminalRust"
                    } else {
                        "⚙ H-TerminalRust Settings"
                    },
                    mx + 20.0 * s,
                    my + 14.0 * s,
                    15.0 * s,
                    fg_rgb.to_wgpu_rgba(1.0),
                    mw - 40.0 * s,
                );

                let tabs = if ar {
                    [
                        "المظهر والخطوط",
                        "العربية والسلوك",
                        "ملفات Shell",
                        "الاختصارات والشريط",
                    ]
                } else {
                    [
                        "Appearance & Fonts",
                        "Arabic & Behavior",
                        "Shell Profiles",
                        "Shortcuts & Toolbar",
                    ]
                };
                for (i, t) in tabs.iter().enumerate() {
                    let tw = (mw - 40.0 * s) / 4.0 - 4.0 * s;
                    let r = Rect {
                        x: mx + 20.0 * s + i as f32 * (tw + 4.0 * s),
                        y: my + 48.0 * s,
                        w: tw,
                        h: 30.0 * s,
                    };
                    let active = i == *active_tab;
                    self.draw_button(
                        quads,
                        hits,
                        r,
                        t,
                        if active { accent_rgb } else { chrome_rgb },
                        if active { Rgb::new(10, 15, 28) } else { fg_rgb },
                        HitTarget::SettingsTab(i),
                        s,
                    );
                }

                let by = my + 90.0 * s;
                let lx = mx + 24.0 * s;
                let col_w = mw - 48.0 * s;

                match *active_tab {
                    0 => {
                        let active_theme =
                            ThemeCatalog::resolve(&draft.active_theme_id, &draft.custom_themes);
                        self.draw_setting_row(
                            quads,
                            hits,
                            lx,
                            by,
                            col_w,
                            &format!(
                                "{}: {}",
                                if ar { "السمة" } else { "Theme" },
                                active_theme.name
                            ),
                            if ar { "تبديل" } else { "Cycle" },
                            SettingsAction::CycleTheme,
                            chrome_rgb,
                            fg_rgb,
                            accent_rgb,
                            s,
                        );
                        self.draw_setting_row(
                            quads,
                            hits,
                            lx,
                            by + 30.0 * s,
                            col_w,
                            &format!(
                                "{}: {:?}",
                                if ar {
                                    "خلفية النظام"
                                } else {
                                    "Backdrop"
                                },
                                draft.backdrop
                            ),
                            if ar { "تغيير" } else { "Cycle" },
                            SettingsAction::CycleBackdrop,
                            chrome_rgb,
                            fg_rgb,
                            accent_rgb,
                            s,
                        );
                        self.draw_setting_row(
                            quads,
                            hits,
                            lx,
                            by + 60.0 * s,
                            col_w,
                            &format!(
                                "{}: {:?}",
                                if ar { "شكل المؤشر" } else { "Cursor" },
                                draft.cursor_shape
                            ),
                            if ar { "تغيير" } else { "Cycle" },
                            SettingsAction::CycleCursorShape,
                            chrome_rgb,
                            fg_rgb,
                            accent_rgb,
                            s,
                        );
                        self.draw_setting_row(
                            quads,
                            hits,
                            lx,
                            by + 90.0 * s,
                            col_w,
                            &format!(
                                "{}: {:?}",
                                if ar { "اللغة" } else { "UI Language" },
                                draft.ui_language
                            ),
                            if ar { "تبديل" } else { "Toggle" },
                            SettingsAction::CycleLanguage,
                            chrome_rgb,
                            fg_rgb,
                            accent_rgb,
                            s,
                        );

                        // Stepper controls: Font size, Line height, Opacity, Scrollback
                        self.draw_stepper(
                            quads,
                            hits,
                            lx,
                            by + 124.0 * s,
                            col_w,
                            &format!(
                                "{}: {:.1}pt",
                                if ar { "حجم الخط" } else { "Font Size" },
                                draft.font_size
                            ),
                            SettingsAction::FontSizeDelta(-1),
                            SettingsAction::FontSizeDelta(1),
                            chrome_rgb,
                            fg_rgb,
                            s,
                        );
                        self.draw_stepper(
                            quads,
                            hits,
                            lx,
                            by + 154.0 * s,
                            col_w,
                            &format!(
                                "{}: {:.2}x",
                                if ar {
                                    "تباعد الأسطر"
                                } else {
                                    "Line Height"
                                },
                                draft.line_height_multiplier
                            ),
                            SettingsAction::LineHeightDelta(-5),
                            SettingsAction::LineHeightDelta(5),
                            chrome_rgb,
                            fg_rgb,
                            s,
                        );
                        self.draw_stepper(
                            quads,
                            hits,
                            lx,
                            by + 184.0 * s,
                            col_w,
                            &format!(
                                "{}: {:.0}%",
                                if ar {
                                    "شفافية الخلفية"
                                } else {
                                    "Opacity"
                                },
                                draft.background_opacity * 100.0
                            ),
                            SettingsAction::OpacityDelta(-5),
                            SettingsAction::OpacityDelta(5),
                            chrome_rgb,
                            fg_rgb,
                            s,
                        );
                        self.draw_stepper(
                            quads,
                            hits,
                            lx,
                            by + 214.0 * s,
                            col_w,
                            &format!(
                                "{}: {}",
                                if ar {
                                    "سجل التمرير"
                                } else {
                                    "Scrollback"
                                },
                                draft.scrollback_lines
                            ),
                            SettingsAction::ScrollbackDelta(-1000),
                            SettingsAction::ScrollbackDelta(1000),
                            chrome_rgb,
                            fg_rgb,
                            s,
                        );

                        // Editable font & background image fields
                        let bg_img_val = draft.background_image_path.as_deref().unwrap_or("");
                        self.draw_field(
                            quads,
                            hits,
                            lx,
                            by + 250.0 * s,
                            col_w,
                            if ar {
                                "الخط الأساسي"
                            } else {
                                "Font Family"
                            },
                            &draft.font_family,
                            *focused_field == Some(SettingsField::FontFamily),
                            SettingsField::FontFamily,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            lx,
                            by + 284.0 * s,
                            col_w,
                            if ar {
                                "خط العربية الاحتياطي"
                            } else {
                                "Arabic Fallback"
                            },
                            &draft.arabic_fallback_font_family,
                            *focused_field == Some(SettingsField::ArabicFont),
                            SettingsField::ArabicFont,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            lx,
                            by + 318.0 * s,
                            col_w,
                            if ar {
                                "صورة الخلفية"
                            } else {
                                "Background Image"
                            },
                            bg_img_val,
                            *focused_field == Some(SettingsField::BgImagePath),
                            SettingsField::BgImagePath,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );

                        // Custom theme creator with name, background hex, and accent hex
                        let name_w = col_w * 0.28;
                        let hex_w = col_w * 0.19;
                        let btn_w = ((col_w - name_w - hex_w * 2.0 - 28.0 * s) * 0.5).max(86.0 * s);
                        let bg_x = lx + name_w + 6.0 * s;
                        let ac_x = bg_x + hex_w + 6.0 * s;
                        let save_x = ac_x + hex_w + 8.0 * s;
                        self.draw_field(
                            quads,
                            hits,
                            lx,
                            by + 354.0 * s,
                            name_w,
                            if ar { "السمة" } else { "Theme" },
                            &theme_draft.name,
                            *focused_field == Some(SettingsField::CustomThemeName),
                            SettingsField::CustomThemeName,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            bg_x,
                            by + 354.0 * s,
                            hex_w,
                            "BG",
                            &theme_draft.bg_hex,
                            *focused_field == Some(SettingsField::CustomThemeBg),
                            SettingsField::CustomThemeBg,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            ac_x,
                            by + 354.0 * s,
                            hex_w,
                            "Accent",
                            &theme_draft.accent_hex,
                            *focused_field == Some(SettingsField::CustomThemeAccent),
                            SettingsField::CustomThemeAccent,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: save_x,
                                y: by + 354.0 * s,
                                w: btn_w,
                                h: 28.0 * s,
                            },
                            if ar { "حفظ" } else { "Save" },
                            accent_rgb,
                            Rgb::new(10, 15, 28),
                            HitTarget::SettingsAction(SettingsAction::SaveCustomTheme),
                            s,
                        );
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: save_x + btn_w + 6.0 * s,
                                y: by + 354.0 * s,
                                w: btn_w,
                                h: 28.0 * s,
                            },
                            if ar { "حذف" } else { "Delete" },
                            chrome_rgb,
                            danger_rgb,
                            HitTarget::SettingsAction(SettingsAction::DeleteCustomTheme),
                            s,
                        );

                        push_rounded_rect(
                            quads,
                            lx,
                            by + 394.0 * s,
                            col_w,
                            34.0 * s,
                            5.0 * s,
                            chrome_rgb.to_wgpu_rgba(1.0),
                        );
                        self.draw_ui_text(
                            quads,
                            "معاينة: مرحباً بالعالم | السَّلَامُ عَلَيْكُمْ | Hello 123 | ~/projects",
                            lx + 10.0 * s,
                            by + 404.0 * s,
                            12.0 * s,
                            accent_rgb.to_wgpu_rgba(1.0),
                            col_w - 20.0 * s,
                        );
                    }
                    1 => {
                        let toggles = [
                            (
                                if ar {
                                    "تشكيل الحروف العربية (Arabic Shaping)"
                                } else {
                                    "Arabic Contextual Shaping"
                                },
                                draft.enable_arabic_shaping,
                                SettingsAction::ToggleArabicShaping,
                            ),
                            (
                                if ar {
                                    "تخطيط ثنائي الاتجاه (UAX #9 BiDi)"
                                } else {
                                    "Unicode BiDi Layout (UAX #9)"
                                },
                                draft.enable_bidi_layout,
                                SettingsAction::ToggleBidi,
                            ),
                            (
                                if ar {
                                    "النسخ التلقائي عند التحديد"
                                } else {
                                    "Copy on Select"
                                },
                                draft.copy_on_select,
                                SettingsAction::ToggleCopyOnSelect,
                            ),
                            (
                                if ar {
                                    "تحذير اللصق متعدد الأسطر"
                                } else {
                                    "Warn on Multi-Line Paste"
                                },
                                draft.warn_on_multi_line_paste,
                                SettingsAction::ToggleMultiLineWarn,
                            ),
                            (
                                if ar {
                                    "تحذير اللصق الكبير"
                                } else {
                                    "Warn on Large Paste"
                                },
                                draft.warn_on_large_paste,
                                SettingsAction::ToggleLargePasteWarn,
                            ),
                            (
                                if ar {
                                    "تفعيل الروابط القابلة للنقر (OSC 8)"
                                } else {
                                    "Clickable URLs & OSC 8"
                                },
                                draft.enable_clickable_urls,
                                SettingsAction::ToggleClickableUrls,
                            ),
                            (
                                if ar {
                                    "اقتراحات الأوامر المحلية"
                                } else {
                                    "Local Command Suggestions"
                                },
                                draft.enable_command_suggestions,
                                SettingsAction::ToggleCommandSuggestions,
                            ),
                            (
                                if ar {
                                    "إظهار شريط الأوامر السريع"
                                } else {
                                    "Show Quick Command Bar"
                                },
                                draft.show_quick_command_bar,
                                SettingsAction::ToggleQuickBar,
                            ),
                            (
                                if ar {
                                    "استعادة الجلسات عند التشغيل"
                                } else {
                                    "Restore Sessions on Startup"
                                },
                                draft.restore_sessions_on_startup,
                                SettingsAction::ToggleRestoreSessions,
                            ),
                        ];
                        for (i, (label, on, act)) in toggles.iter().enumerate() {
                            self.draw_toggle(
                                quads,
                                hits,
                                lx,
                                by + i as f32 * 36.0 * s,
                                col_w,
                                label,
                                *on,
                                act.clone(),
                                chrome_rgb,
                                fg_rgb,
                                success_rgb,
                                muted_rgb,
                                s,
                            );
                        }
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: lx,
                                y: by + 340.0 * s,
                                w: 220.0 * s,
                                h: 32.0 * s,
                            },
                            if ar {
                                "مسح سجل الأوامر المحلي"
                            } else {
                                "Clear Local History"
                            },
                            chrome_rgb,
                            danger_rgb,
                            HitTarget::SettingsAction(SettingsAction::ClearHistory),
                            s,
                        );
                    }
                    2 => {
                        self.draw_ui_text(
                            quads,
                            if ar {
                                "ملفات Shell المخصصة:"
                            } else {
                                "Custom Shell Profiles:"
                            },
                            lx,
                            by,
                            12.0 * s,
                            muted_rgb.to_wgpu_rgba(1.0),
                            220.0 * s,
                        );
                        for (i, p) in draft.profiles.iter().take(6).enumerate() {
                            let r = Rect {
                                x: lx,
                                y: by + 26.0 * s + i as f32 * 30.0 * s,
                                w: 220.0 * s,
                                h: 26.0 * s,
                            };
                            let sel = i == *selected_profile_idx;
                            self.draw_button(
                                quads,
                                hits,
                                r,
                                &format!("{}{}", if p.is_default { "★ " } else { "" }, p.name),
                                if sel { accent_rgb } else { chrome_rgb },
                                if sel { Rgb::new(10, 15, 28) } else { fg_rgb },
                                HitTarget::SettingsAction(SettingsAction::SelectProfile(i)),
                                s,
                            );
                        }
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: lx,
                                y: by + 220.0 * s,
                                w: 220.0 * s,
                                h: 28.0 * s,
                            },
                            if ar {
                                "تعيين كافتراضي ★"
                            } else {
                                "Set Default ★"
                            },
                            chrome_rgb,
                            accent_rgb,
                            HitTarget::SettingsAction(SettingsAction::SetDefaultProfile),
                            s,
                        );
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: lx,
                                y: by + 256.0 * s,
                                w: 220.0 * s,
                                h: 28.0 * s,
                            },
                            if ar {
                                "حذف الملف المحدد"
                            } else {
                                "Delete Selected"
                            },
                            chrome_rgb,
                            danger_rgb,
                            HitTarget::SettingsAction(SettingsAction::DeleteProfile),
                            s,
                        );

                        let fx = lx + 240.0 * s;
                        let fw = col_w - 240.0 * s;
                        self.draw_field(
                            quads,
                            hits,
                            fx,
                            by + 26.0 * s,
                            fw,
                            "Name",
                            &profile_draft.name,
                            *focused_field == Some(SettingsField::ProfileName),
                            SettingsField::ProfileName,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            fx,
                            by + 64.0 * s,
                            fw,
                            "Exec",
                            &profile_draft.cmd,
                            *focused_field == Some(SettingsField::ProfileCmd),
                            SettingsField::ProfileCmd,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            fx,
                            by + 102.0 * s,
                            fw,
                            "Args",
                            &profile_draft.args,
                            *focused_field == Some(SettingsField::ProfileArgs),
                            SettingsField::ProfileArgs,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_field(
                            quads,
                            hits,
                            fx,
                            by + 140.0 * s,
                            fw,
                            "CWD",
                            &profile_draft.dir,
                            *focused_field == Some(SettingsField::ProfileDir),
                            SettingsField::ProfileDir,
                            chrome_rgb,
                            accent_rgb,
                            fg_rgb,
                            muted_rgb,
                            s,
                        );
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: fx,
                                y: by + 186.0 * s,
                                w: 180.0 * s,
                                h: 32.0 * s,
                            },
                            if ar {
                                "إضافة ملف Shell جديد"
                            } else {
                                "Add Profile"
                            },
                            accent_rgb,
                            Rgb::new(10, 15, 28),
                            HitTarget::SettingsAction(SettingsAction::AddProfileFromDraft),
                            s,
                        );
                    }
                    _ => {
                        let tb_items = [
                            "Search",
                            "Palette",
                            "SplitV",
                            "SplitH",
                            "NewWindow",
                            "Settings",
                            "About",
                        ];
                        self.draw_ui_text(
                            quads,
                            if ar {
                                "عناصر شريط الأدوات:"
                            } else {
                                "Visible Toolbar Items:"
                            },
                            lx,
                            by,
                            12.0 * s,
                            fg_rgb.to_wgpu_rgba(1.0),
                            col_w,
                        );
                        for (i, item) in tb_items.iter().enumerate() {
                            let col = i % 4;
                            let row = i / 4;
                            let on = draft
                                .visible_toolbar_items
                                .iter()
                                .any(|x| x.eq_ignore_ascii_case(item));
                            self.draw_toggle(
                                quads,
                                hits,
                                lx + col as f32 * 175.0 * s,
                                by + 28.0 * s + row as f32 * 34.0 * s,
                                165.0 * s,
                                item,
                                on,
                                SettingsAction::ToggleToolbarItem((*item).to_string()),
                                chrome_rgb,
                                fg_rgb,
                                success_rgb,
                                muted_rgb,
                                s,
                            );
                        }
                        self.draw_ui_text(
                            quads,
                            if ar {
                                "الاختصارات النشطة:"
                            } else {
                                "Active Keybindings:"
                            },
                            lx,
                            by + 114.0 * s,
                            12.0 * s,
                            fg_rgb.to_wgpu_rgba(1.0),
                            col_w,
                        );
                        for (i, kb) in draft.key_bindings.iter().take(10).enumerate() {
                            let col = i % 2;
                            let row = i / 2;
                            self.draw_ui_text(
                                quads,
                                &format!("{}  →  {}", kb.action, kb.gesture),
                                lx + col as f32 * 340.0 * s,
                                by + 142.0 * s + row as f32 * 24.0 * s,
                                11.0 * s,
                                muted_rgb.to_wgpu_rgba(1.0),
                                320.0 * s,
                            );
                        }
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: lx,
                                y: by + 300.0 * s,
                                w: 190.0 * s,
                                h: 32.0 * s,
                            },
                            if ar {
                                "استعادة الاختصارات"
                            } else {
                                "Reset Shortcuts"
                            },
                            chrome_rgb,
                            fg_rgb,
                            HitTarget::SettingsAction(SettingsAction::ResetShortcuts),
                            s,
                        );
                        self.draw_button(
                            quads,
                            hits,
                            Rect {
                                x: lx + 206.0 * s,
                                y: by + 300.0 * s,
                                w: 220.0 * s,
                                h: 32.0 * s,
                            },
                            if ar {
                                "تصدير الإعدادات JSON"
                            } else {
                                "Export Settings JSON"
                            },
                            chrome_rgb,
                            accent_rgb,
                            HitTarget::SettingsAction(SettingsAction::ExportSettingsJson),
                            s,
                        );
                    }
                }

                if let Some(msg) = feedback {
                    self.draw_ui_text(
                        quads,
                        msg,
                        lx,
                        my + mh - 42.0 * s,
                        11.0 * s,
                        success_rgb.to_wgpu_rgba(1.0),
                        mw - 270.0 * s,
                    );
                }
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + mw - 220.0 * s,
                        y: my + mh - 46.0 * s,
                        w: 94.0 * s,
                        h: 32.0 * s,
                    },
                    if ar { "إلغاء" } else { "Cancel" },
                    chrome_rgb,
                    fg_rgb,
                    HitTarget::SettingsCancel,
                    s,
                );
                self.draw_button(
                    quads,
                    hits,
                    Rect {
                        x: mx + mw - 116.0 * s,
                        y: my + mh - 46.0 * s,
                        w: 96.0 * s,
                        h: 32.0 * s,
                    },
                    if ar { "حفظ وتطبيق" } else { "Save" },
                    accent_rgb,
                    Rgb::new(10, 15, 28),
                    HitTarget::SettingsSave,
                    s,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_context_menu(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s: f32,
        surface_rgb: Rgb,
        border_rgb: Rgb,
        fg_rgb: Rgb,
        items: &[(&str, ContextAction)],
    ) {
        let mw = 190.0 * s;
        let row_h = 26.0 * s;
        let mh = items.len() as f32 * row_h + 10.0 * s;
        let mx = x.min((w - mw - 6.0 * s).max(4.0 * s));
        let my = y.min((h - mh - 6.0 * s).max(4.0 * s));
        push_rounded_rect(
            quads,
            mx - 1.0 * s,
            my - 1.0 * s,
            mw + 2.0 * s,
            mh + 2.0 * s,
            7.0 * s,
            border_rgb.to_wgpu_rgba(1.0),
        );
        push_rounded_rect(
            quads,
            mx,
            my,
            mw,
            mh,
            6.0 * s,
            surface_rgb.to_wgpu_rgba(0.99),
        );
        for (i, (label, act)) in items.iter().enumerate() {
            let r = Rect {
                x: mx + 5.0 * s,
                y: my + 5.0 * s + i as f32 * row_h,
                w: mw - 10.0 * s,
                h: row_h - 2.0 * s,
            };
            self.draw_ui_text(
                quads,
                label,
                r.x + 10.0 * s,
                r.y + 4.5 * s,
                11.5 * s,
                fg_rgb.to_wgpu_rgba(1.0),
                r.w - 16.0 * s,
            );
            hits.push(HitRegion {
                rect: r,
                target: HitTarget::ContextItem(act.clone()),
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        rect: Rect,
        label: &str,
        bg: Rgb,
        fg: Rgb,
        target: HitTarget,
        s: f32,
    ) {
        push_rounded_rect(
            quads,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0 * s,
            bg.to_wgpu_rgba(1.0),
        );
        self.draw_ui_text_aligned(
            quads,
            label,
            rect.x + 6.0 * s,
            rect.y + (rect.h - 14.0 * s) * 0.5,
            (11.5 * s).max(9.5),
            fg.to_wgpu_rgba(1.0),
            (rect.w - 12.0 * s).max(16.0),
            Some(Align::Center),
        );
        hits.push(HitRegion { rect, target });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_setting_row(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        btn: &str,
        act: SettingsAction,
        chrome_rgb: Rgb,
        fg_rgb: Rgb,
        accent_rgb: Rgb,
        s: f32,
    ) {
        self.draw_ui_text(
            quads,
            label,
            x,
            y + 5.0 * s,
            12.0 * s,
            fg_rgb.to_wgpu_rgba(1.0),
            w - 120.0 * s,
        );
        self.draw_button(
            quads,
            hits,
            Rect {
                x: x + w - 104.0 * s,
                y,
                w: 104.0 * s,
                h: 26.0 * s,
            },
            btn,
            chrome_rgb,
            accent_rgb,
            HitTarget::SettingsAction(act),
            s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        dec: SettingsAction,
        inc: SettingsAction,
        chrome_rgb: Rgb,
        fg_rgb: Rgb,
        s: f32,
    ) {
        self.draw_ui_text(
            quads,
            label,
            x,
            y + 5.0 * s,
            12.0 * s,
            fg_rgb.to_wgpu_rgba(1.0),
            w - 90.0 * s,
        );
        self.draw_button(
            quads,
            hits,
            Rect {
                x: x + w - 76.0 * s,
                y,
                w: 34.0 * s,
                h: 26.0 * s,
            },
            "−",
            chrome_rgb,
            fg_rgb,
            HitTarget::SettingsAction(dec),
            s,
        );
        self.draw_button(
            quads,
            hits,
            Rect {
                x: x + w - 36.0 * s,
                y,
                w: 34.0 * s,
                h: 26.0 * s,
            },
            "+",
            chrome_rgb,
            fg_rgb,
            HitTarget::SettingsAction(inc),
            s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        enabled: bool,
        act: SettingsAction,
        chrome_rgb: Rgb,
        fg_rgb: Rgb,
        success_rgb: Rgb,
        muted_rgb: Rgb,
        s: f32,
    ) {
        let r = Rect {
            x,
            y,
            w,
            h: 28.0 * s,
        };
        push_rounded_rect(
            quads,
            r.x,
            r.y,
            r.w,
            r.h,
            5.0 * s,
            chrome_rgb.to_wgpu_rgba(0.65),
        );
        let mark = if enabled { "☑ " } else { "☐ " };
        self.draw_ui_text(
            quads,
            &format!("{mark}{label}"),
            r.x + 8.0 * s,
            r.y + 6.0 * s,
            11.5 * s,
            if enabled {
                fg_rgb.to_wgpu_rgba(1.0)
            } else {
                muted_rgb.to_wgpu_rgba(1.0)
            },
            w - 16.0 * s,
        );
        if enabled {
            push_rect(
                quads,
                r.x + r.w - 6.0 * s,
                r.y + 5.0 * s,
                3.0 * s,
                r.h - 10.0 * s,
                success_rgb.to_wgpu_rgba(0.9),
            );
        }
        hits.push(HitRegion {
            rect: r,
            target: HitTarget::SettingsAction(act),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_field(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        hits: &mut Vec<HitRegion>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        val: &str,
        focused: bool,
        field: SettingsField,
        chrome_rgb: Rgb,
        accent_rgb: Rgb,
        fg_rgb: Rgb,
        muted_rgb: Rgb,
        s: f32,
    ) {
        let r = Rect {
            x,
            y,
            w,
            h: 28.0 * s,
        };
        push_rounded_rect(
            quads,
            r.x,
            r.y,
            r.w,
            r.h,
            5.0 * s,
            chrome_rgb.to_wgpu_rgba(1.0),
        );
        if focused {
            push_rect(
                quads,
                r.x + 2.0 * s,
                r.y + r.h - 2.0 * s,
                r.w - 4.0 * s,
                2.0 * s,
                accent_rgb.to_wgpu_rgba(1.0),
            );
        }
        self.draw_ui_text(
            quads,
            &format!("{label}: {val}"),
            r.x + 8.0 * s,
            r.y + 6.0 * s,
            11.0 * s,
            if focused {
                fg_rgb.to_wgpu_rgba(1.0)
            } else {
                muted_rgb.to_wgpu_rgba(1.0)
            },
            w - 16.0 * s,
        );
        hits.push(HitRegion {
            rect: r,
            target: HitTarget::SettingsAction(SettingsAction::FocusField(field)),
        });
    }

    #[allow(clippy::too_many_arguments)]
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
        self.draw_ui_text_aligned(quads, text, x, y, font_px, color, max_w, None);
    }

    fn measure_ui_text_width(&mut self, text: &str, font_px: f32) -> f32 {
        let mut buf = TextBuffer::new(&mut self.font_system, Metrics::new(font_px, font_px * 1.35));
        buf.set_wrap(&mut self.font_system, Wrap::None);
        buf.set_size(&mut self.font_system, None, None);
        let family = if contains_rtl_or_bidi_trigger(text) {
            self.arabic_font_name
                .as_deref()
                .map(Family::Name)
                .unwrap_or(Family::SansSerif)
        } else {
            Family::SansSerif
        };
        buf.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(family),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(&mut self.font_system, false);
        buf.layout_runs().map(|r| r.line_w).fold(0.0_f32, f32::max)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ui_text_aligned(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        text: &str,
        x: f32,
        y: f32,
        font_px: f32,
        color: [f32; 4],
        max_w: f32,
        align: Option<Align>,
    ) {
        let mut buf = TextBuffer::new(&mut self.font_system, Metrics::new(font_px, font_px * 1.35));
        buf.set_wrap(&mut self.font_system, Wrap::None);
        buf.set_size(
            &mut self.font_system,
            Some(max_w.max(20.0)),
            Some(font_px * 1.9),
        );
        let family = if contains_rtl_or_bidi_trigger(text) {
            self.arabic_font_name
                .as_deref()
                .map(Family::Name)
                .unwrap_or(Family::SansSerif)
        } else {
            Family::SansSerif
        };
        buf.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(family),
            Shaping::Advanced,
        );
        if let Some(a) = align {
            for line in &mut buf.lines {
                line.set_align(Some(a));
            }
        }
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

    fn font_signature(&self, settings: &AppSettings) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.primary_font_name.hash(&mut h);
        self.arabic_font_name.hash(&mut h);
        settings.enable_arabic_shaping.hash(&mut h);
        settings.enable_bidi_layout.hash(&mut h);
        h.finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_terminal_row_cached(
        &mut self,
        quads: &mut Vec<QuadInstance>,
        pane_id: u64,
        row_idx: usize,
        revision: u64,
        text: &str,
        byte_to_cell: &[usize],
        fg_colors: &[Rgb],
        attrs: &[CellAttributes],
        url_cols: &[bool],
        search_hits: &[(usize, usize, f32)],
        is_pure_ascii: bool,
        x: f32,
        y: f32,
        font_px: f32,
        _max_w: f32,
        default_fg: Rgb,
        accent_rgb: Rgb,
        danger_rgb: Rgb,
        s: f32,
        font_sig: u64,
        blink_on: bool,
        arabic_shaping: bool,
    ) {
        let key = RowCacheKey {
            pane_id,
            row_idx,
            revision,
            font_px_bits: font_px.to_bits(),
            cell_w_bits: self.cell_width.to_bits(),
            font_sig,
        };

        let cached_glyphs: Vec<CachedGlyph> = if let Some(entry) = self.row_cache.get_mut(&key) {
            entry.last_tick = self.frame_tick;
            entry.glyphs.clone()
        } else {
            let trimmed_text = text.trim_end_matches(' ');
            let mut glyphs = Vec::new();
            let family = if !is_pure_ascii && contains_rtl_or_bidi_trigger(trimmed_text) {
                self.arabic_font_name
                    .as_deref()
                    .map(Family::Name)
                    .unwrap_or(Family::Monospace)
            } else {
                self.primary_font_name
                    .as_deref()
                    .map(Family::Name)
                    .unwrap_or(Family::Monospace)
            };

            if is_pure_ascii {
                // Cell-aligned LTR fast path: disable auto-wrap so cosmic-text emits a single run.
                // Note: cosmic-text 0.12.1 Shaping::Basic resets `g.start` to 0 at every word boundary,
                // so we map pure ASCII glyphs sequentially by index (1 glyph == 1 byte == 1 cell).
                let mut buf = TextBuffer::new(
                    &mut self.font_system,
                    Metrics::new(font_px, self.cell_height),
                );
                buf.set_wrap(&mut self.font_system, Wrap::None);
                buf.set_size(&mut self.font_system, None, None);
                buf.set_text(
                    &mut self.font_system,
                    trimmed_text,
                    Attrs::new().family(family),
                    Shaping::Basic,
                );
                buf.shape_until_scroll(&mut self.font_system, false);
                let mut seq_idx = 0usize;
                for run in buf.layout_runs() {
                    for g in run.glyphs.iter() {
                        let cell_col = byte_to_cell.get(seq_idx).copied().unwrap_or(seq_idx);
                        seq_idx += 1;
                        let phys = g.physical((0.0, run.line_y), 1.0);
                        glyphs.push(CachedGlyph {
                            cache_key: phys.cache_key,
                            rel_x: (cell_col as f32 * self.cell_width).round(),
                            rel_y: phys.y as f32,
                            width: self.cell_width,
                            cell_col,
                        });
                    }
                }
            } else {
                // Full OpenType HarfBuzz/rustybuzz shaping path for Arabic, diacritics, ligatures, and emoji.
                let mut buf = TextBuffer::new(
                    &mut self.font_system,
                    Metrics::new(font_px, self.cell_height),
                );
                buf.set_wrap(&mut self.font_system, Wrap::None);
                buf.set_size(&mut self.font_system, None, None);
                let shaping = if arabic_shaping {
                    Shaping::Advanced
                } else {
                    Shaping::Basic
                };
                buf.set_text(
                    &mut self.font_system,
                    trimmed_text,
                    Attrs::new().family(family),
                    shaping,
                );
                buf.shape_until_scroll(&mut self.font_system, false);
                for run in buf.layout_runs() {
                    for (gi, g) in run.glyphs.iter().enumerate() {
                        let byte_idx = if arabic_shaping { g.start } else { gi };
                        let cell_col = byte_to_cell
                            .get(byte_idx.min(byte_to_cell.len().saturating_sub(1)))
                            .copied()
                            .unwrap_or(0);
                        let phys = g.physical((0.0, run.line_y), 1.0);
                        glyphs.push(CachedGlyph {
                            cache_key: phys.cache_key,
                            rel_x: phys.x as f32,
                            rel_y: phys.y as f32,
                            width: g.w.max(0.0),
                            cell_col,
                        });
                    }
                }
            }
            self.row_cache.insert(
                key,
                CachedRow {
                    glyphs: glyphs.clone(),
                    last_tick: self.frame_tick,
                },
            );
            glyphs
        };

        let cell_h = self.cell_height;
        for cg in cached_glyphs {
            let cell_attr = attrs
                .get(cg.cell_col)
                .copied()
                .unwrap_or(CellAttributes::NONE);
            if cell_attr.contains(CellAttributes::HIDDEN) {
                continue;
            }
            let alpha = if cell_attr.contains(CellAttributes::BLINK) && !blink_on {
                0.2
            } else {
                1.0
            };
            let is_url = url_cols.get(cg.cell_col).copied().unwrap_or(false);
            let rgb = if is_url {
                accent_rgb
            } else {
                fg_colors.get(cg.cell_col).copied().unwrap_or(default_fg)
            };
            let fg_rgba = rgb.to_wgpu_rgba(alpha);

            if !is_pure_ascii && cg.width > 0.0 {
                let mut hit_alpha = 0.0_f32;
                for &(col_start, col_len, a) in search_hits {
                    if cg.cell_col >= col_start && cg.cell_col < col_start + col_len {
                        hit_alpha = hit_alpha.max(a);
                    }
                }
                if hit_alpha > 0.0 {
                    push_rect(
                        quads,
                        x + cg.rel_x,
                        y,
                        cg.width + 0.6,
                        cell_h,
                        [0.96, 0.62, 0.04, hit_alpha],
                    );
                }

                let gx = x + cg.rel_x;
                let gw = cg.width + 0.6;
                if is_url || cell_attr.contains(CellAttributes::UNDERLINE) {
                    push_rect(
                        quads,
                        gx,
                        y + cell_h - 2.0 * s,
                        gw,
                        (1.2 * s).max(1.0),
                        if is_url {
                            accent_rgb.to_wgpu_rgba(0.85)
                        } else {
                            fg_rgba
                        },
                    );
                } else if cell_attr.contains(CellAttributes::DOUBLE_UNDERLINE) {
                    push_rect(quads, gx, y + cell_h - 3.5 * s, gw, 1.0 * s, fg_rgba);
                    push_rect(quads, gx, y + cell_h - 1.5 * s, gw, 1.0 * s, fg_rgba);
                } else if cell_attr.contains(CellAttributes::CURLY_UNDERLINE) {
                    let wave_idx = (cg.rel_x / (4.5 * s).max(3.0)).floor() as i32;
                    let wave = if wave_idx.rem_euclid(2) == 0 {
                        0.0
                    } else {
                        1.5 * s
                    };
                    push_rect(
                        quads,
                        gx,
                        y + cell_h - 2.5 * s + wave * 0.5,
                        gw,
                        (1.4 * s).max(1.0),
                        danger_rgb.to_wgpu_rgba(0.9),
                    );
                }
            }

            if let Some(entry) = self.rasterize_glyph(cg.cache_key) {
                quads.push(QuadInstance {
                    pos: [
                        x + cg.rel_x + entry.left as f32,
                        y + cg.rel_y - entry.top as f32,
                    ],
                    size: [entry.width as f32, entry.height as f32],
                    uv_pos: entry.uv_pos,
                    uv_size: entry.uv_size,
                    color: fg_rgba,
                    mode: if entry.is_color { 2.0 } else { 1.0 },
                    radius: 0.0,
                });
            }

            if !is_pure_ascii && cg.width > 0.0 && cell_attr.contains(CellAttributes::STRIKETHROUGH)
            {
                push_rect(
                    quads,
                    x + cg.rel_x,
                    y + cell_h * 0.52,
                    cg.width + 0.6,
                    (1.1 * s).max(1.0),
                    fg_rgba,
                );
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
                for chunk in img.data.as_chunks::<3>().0 {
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

fn resolve_font_family(font_system: &FontSystem, comma_list: &str) -> Option<String> {
    let db = font_system.db();
    for raw in comma_list.split(',') {
        let name = raw.trim().trim_matches('"').trim_matches('\'');
        if name.is_empty()
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "monospace" | "sans-serif" | "serif"
            )
        {
            continue;
        }
        if db.faces().any(|f| {
            f.families
                .iter()
                .any(|(fam, _)| fam.eq_ignore_ascii_case(name))
        }) {
            return Some(name.to_string());
        }
    }
    None
}

fn measure_cell(
    font_system: &mut FontSystem,
    px_size: f32,
    line_height_mult: f32,
    family_name: Option<&str>,
) -> (f32, f32) {
    let line_h = (px_size * line_height_mult.clamp(1.0, 2.0) * 1.1).ceil();
    let mut buf = TextBuffer::new(font_system, Metrics::new(px_size, line_h));
    buf.set_size(font_system, Some(px_size * 20.0), Some(line_h * 2.0));
    let fam = family_name.map(Family::Name).unwrap_or(Family::Monospace);
    buf.set_text(
        font_system,
        "MMMMMMMMMM",
        Attrs::new().family(fam).weight(Weight::NORMAL),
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

fn upload_rgba_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    bytes: &[u8],
) -> Option<wgpu::BindGroup> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hterminal-extra-tex"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        img.as_raw(),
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
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hterminal-extra-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    }))
}

fn create_1x1_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hterminal-1x1"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[0, 0, 0, 0],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hterminal-1x1-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn brighten_rgb(c: Rgb) -> Rgb {
    Rgb::new(
        c.r.saturating_add(18),
        c.g.saturating_add(18),
        c.b.saturating_add(18),
    )
}

fn dim_rgb(c: Rgb, bg: Rgb) -> Rgb {
    let mix = |a: u8, b: u8| ((a as f32 * 0.58) + (b as f32 * 0.42)) as u8;
    Rgb::new(mix(c.r, bg.r), mix(c.g, bg.g), mix(c.b, bg.b))
}

fn parse_hex_rgb(hex: &str, fallback: Rgb) -> Rgb {
    let c = TerminalColor::from_hex(hex);
    if c.kind == ColorKind::Rgb {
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
