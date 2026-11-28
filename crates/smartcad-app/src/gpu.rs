//! GPU drawing of the drawing (wgpu, through an egui paint callback).
//!
//! The lines and fills of the display list are uploaded once to GPU buffers, in
//! world coordinates; every frame only the view transform (a few bytes) changes,
//! so panning, zooming, moving the cursor or a window costs the same whatever the
//! size of the drawing. Lines are instanced quads widened in the vertex shader
//! (screen width in points, or drawing units for wide polylines) with an
//! antialiased edge; fills are triangles. The draw order of the entities is kept
//! by drawing alternating runs of lines and fills. Texts, points and infinite
//! lines stay with egui (`Raster::draw_overlay`).
//!
//! An edit does not rebuild the whole scene: the edited entities are hidden in the
//! base scene (their bytes in the GPU buffers are zeroed) and drawn by a small
//! delta scene; the base is rebuilt when the delta grows large.

use crate::raster::{Cached, RenderCache, Style, color32, stroke_width};
use smartcad_core::EntityId;
use std::collections::{HashMap, HashSet};
use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{self, wgpu};
use eframe::wgpu::util::DeviceExt;
use egui::Color32;
use smartcad_core::render::{MASK_RGB, Prim, dash_polyline};
use smartcad_geom::{BBox, Point2};
use std::ops::Range;
use std::sync::Arc;

/// Dashes per path above which a linetype is drawn continuous.
const MAX_DASHES: usize = 20_000;

/// A line segment: end points relative to the scene origin, premultiplied colour,
/// width in points and in drawing units (the larger one is used).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Seg {
    a: [f32; 2],
    b: [f32; 2],
    color: [u8; 4],
    width: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vtx {
    pos: [f32; 2],
    color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, PartialEq)]
struct Uniforms {
    /// View center relative to the scene origin.
    center: [f32; 2],
    /// Points per drawing unit.
    scale: f32,
    /// One physical pixel in points (antialiasing width).
    feather: f32,
    /// Size of the drawing area in points.
    size: [f32; 2],
    /// 1 when the target is an sRGB format (colours converted to linear).
    srgb: f32,
    _pad: f32,
    /// Highlight: colour replacing the line colours (alpha 0 = none) and extra
    /// width in points.
    over: [f32; 4],
    extra: f32,
    _pad2: [f32; 3],
}

#[derive(Clone, Debug)]
enum Run {
    Segs(Range<u32>),
    Tris(Range<u32>),
}

/// Line and fill ranges of an entity in a scene.
#[derive(Clone, Debug)]
pub struct Parts {
    segs: Range<u32>,
    tris: Range<u32>,
}

/// The drawing as GPU geometry: the whole cache (base scene) or only the entities
/// edited since it was built (delta scene, drawn over the base where they are hidden).
#[derive(Default)]
pub struct Scene {
    pub origin: Point2,
    segs: Vec<Seg>,
    tris: Vec<Vtx>,
    runs: Vec<Run>,
    /// Lines and fills of each entity.
    parts: HashMap<EntityId, Parts>,
    /// Unique number of the scene: its GPU buffers are uploaded once.
    generation: u64,
}

/// Source of unique scene numbers.
static SCENES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Scene {
    /// The base scene of the whole display list cache.
    pub fn build(cache: &RenderCache, style: &Style) -> Self {
        let mut bb = BBox::default();
        for c in &cache.entries {
            if !c.bbox.is_empty() {
                bb = bb.union(&c.bbox);
            }
        }
        let origin = if bb.is_empty() { Point2::ZERO } else { bb.center() };
        Self::of(cache.entries.iter(), origin, style)
    }

    /// The delta scene: the entries of `ids`, in the coordinates of the base scene.
    pub fn build_subset(cache: &RenderCache, style: &Style, ids: &HashSet<EntityId>, origin: Point2) -> Self {
        Self::of(cache.entries.iter().filter(|c| ids.contains(&c.id)), origin, style)
    }

    fn of<'a>(entries: impl Iterator<Item = &'a Cached>, origin: Point2, style: &Style) -> Self {
        let generation = SCENES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let rel = |p: &Point2| [(p.x - origin.x) as f32, (p.y - origin.y) as f32];
        let mut s = Scene { origin, generation, ..Default::default() };
        for c in entries {
            let (seg0, tri0) = (s.segs.len() as u32, s.tris.len() as u32);
            for (it, mesh) in c.items.iter().zip(&c.meshes) {
                let color = if it.color == MASK_RGB { style.mask } else { color32(it.color, style.light_bg) }.to_array();
                match &it.prim {
                    Prim::Path { pts, closed, width } => {
                        let w = [stroke_width(style, it), *width as f32];
                        let start = s.segs.len();
                        let dashes = it.pattern.as_ref().filter(|p| p.iter().map(|v| v.abs()).sum::<f64>() > 0.0).map(|p| dash_polyline(pts, p, *closed));
                        match dashes.filter(|d| d.iter().map(|x| x.len()).sum::<usize>() <= MAX_DASHES) {
                            Some(dashes) => {
                                for d in dashes {
                                    if d.len() == 2 && d[0] == d[1] {
                                        // A dot of the linetype.
                                        let p = rel(&d[0]);
                                        s.segs.push(Seg { a: p, b: p, color, width: [w[0] * 1.2, 0.0] });
                                    } else {
                                        for k in d.windows(2) {
                                            s.segs.push(Seg { a: rel(&k[0]), b: rel(&k[1]), color, width: w });
                                        }
                                    }
                                }
                            }
                            None => {
                                for k in pts.windows(2) {
                                    s.segs.push(Seg { a: rel(&k[0]), b: rel(&k[1]), color, width: w });
                                }
                                if *closed && pts.len() > 2 {
                                    s.segs.push(Seg { a: rel(&pts[pts.len() - 1]), b: rel(&pts[0]), color, width: w });
                                }
                            }
                        }
                        s.push_run(true, start, s.segs.len());
                    }
                    Prim::Fill { loops } => {
                        let start = s.tris.len();
                        let owned;
                        let (v, t) = match mesh {
                            Some(m) => (&m.0, &m.1),
                            None => {
                                owned = smartcad_geom::triangulate::triangulate(loops);
                                (&owned.0, &owned.1)
                            }
                        };
                        for tri in t {
                            for &k in tri {
                                s.tris.push(Vtx { pos: rel(&v[k as usize]), color });
                            }
                        }
                        s.push_run(false, start, s.tris.len());
                    }
                    // Texts, points and infinite lines are drawn by egui.
                    Prim::Text { .. } | Prim::Dot { .. } | Prim::Infinite { .. } => {}
                }
            }
            s.parts.insert(c.id, Parts { segs: seg0..s.segs.len() as u32, tris: tri0..s.tris.len() as u32 });
        }
        s
    }

    /// Whether an entity is in this scene.
    pub fn has(&self, id: EntityId) -> bool {
        self.parts.contains_key(&id)
    }

    /// Line ranges of some entities, sorted and merged (few draw calls even when
    /// the whole drawing is selected).
    pub fn ranges_of<'a>(&self, ids: impl Iterator<Item = &'a EntityId>) -> Vec<Range<u32>> {
        let mut v: Vec<Range<u32>> = ids.filter_map(|id| self.parts.get(id)).map(|p| p.segs.clone()).filter(|r| !r.is_empty()).collect();
        v.sort_by_key(|r| r.start);
        let mut out: Vec<Range<u32>> = Vec::with_capacity(v.len());
        for r in v {
            match out.last_mut() {
                Some(last) if last.end >= r.start => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }

    /// Lines and fills of some entities (to hide them in the base scene).
    pub fn parts_of(&self, ids: &[EntityId]) -> Vec<Parts> {
        ids.iter().filter_map(|id| self.parts.get(id)).filter(|p| !p.segs.is_empty() || !p.tris.is_empty()).cloned().collect()
    }

    fn push_run(&mut self, segs: bool, start: usize, end: usize) {
        if start == end {
            return;
        }
        let r = start as u32..end as u32;
        match (self.runs.last_mut(), segs) {
            (Some(Run::Segs(last)), true) if last.end == r.start => last.end = r.end,
            (Some(Run::Tris(last)), false) if last.end == r.start => last.end = r.end,
            _ => self.runs.push(if segs { Run::Segs(r) } else { Run::Tris(r) }),
        }
    }
}

const SHADER: &str = r#"
struct U {
    center: vec2<f32>,
    scale: f32,
    feather: f32,
    size: vec2<f32>,
    srgb: f32,
    pad: f32,
    over: vec4<f32>,
    extra: f32,
};
@group(0) @binding(0) var<uniform> u: U;

// World (relative to the scene origin) -> points from the center of the area, y down.
fn to_pt(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>((p.x - u.center.x) * u.scale, -(p.y - u.center.y) * u.scale);
}

fn to_clip(s: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(s.x * 2.0 / u.size.x, -s.y * 2.0 / u.size.y, 0.0, 1.0);
}

fn out_color(c: vec4<f32>) -> vec4<f32> {
    if (u.srgb > 0.5) {
        let a = max(c.a, 0.0001);
        let lin = pow(c.rgb / a, vec3<f32>(2.2)) * a;
        return vec4<f32>(lin, c.a);
    }
    return c;
}

struct SegOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Distance from the center line and half of the line width, in points.
    @location(1) d: f32,
    @location(2) half: f32,
};

@vertex
fn vs_seg(@builtin(vertex_index) vi: u32,
          @location(0) a: vec2<f32>, @location(1) b: vec2<f32>,
          @location(2) color: vec4<f32>, @location(3) w: vec2<f32>) -> SegOut {
    let sa = to_pt(a);
    let sb = to_pt(b);
    var dir = sb - sa;
    let len = length(dir);
    if (len < 0.000001) {
        dir = vec2<f32>(1.0, 0.0);
    } else {
        dir = dir / len;
    }
    let n = vec2<f32>(-dir.y, dir.x);
    let width = max(w.x, w.y * u.scale) + u.extra;
    let half = width * 0.5;
    let reach = half + u.feather;
    // Thick lines get square caps so that the segments of a polyline join.
    var ext = u.feather;
    if (width > 1.5 || len < 0.000001) {
        ext = reach;
    }
    let side = select(-1.0, 1.0, (vi & 1u) == 1u);
    var p = sa - dir * ext;
    if ((vi & 2u) == 2u) {
        p = sb + dir * ext;
    }
    p = p + n * side * reach;
    var o: SegOut;
    o.pos = to_clip(p);
    o.color = color;
    if (u.over.a > 0.0) {
        o.color = u.over;
    }
    o.d = side * reach;
    o.half = half;
    return o;
}

@fragment
fn fs_seg(i: SegOut) -> @location(0) vec4<f32> {
    // Coverage of the pixel: full inside the line, fading over one pixel.
    let k = clamp((i.half + u.feather * 0.5 - abs(i.d)) / u.feather, 0.0, 1.0);
    return out_color(i.color * k);
}

struct TriOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_tri(@location(0) p: vec2<f32>, @location(1) color: vec4<f32>) -> TriOut {
    var o: TriOut;
    o.pos = to_clip(to_pt(p));
    o.color = color;
    return o;
}

@fragment
fn fs_tri(i: TriOut) -> @location(0) vec4<f32> {
    return out_color(i.color);
}
"#;

/// The GPU buffers of a scene.
struct Buffers {
    generation: u64,
    segs: Option<wgpu::Buffer>,
    tris: Option<wgpu::Buffer>,
    runs: Vec<Run>,
    last_use: u64,
    /// Number of hidden parts already zeroed in the buffers.
    hidden: usize,
}

/// Scenes kept on the GPU (drawing, model of the layout viewports, a previous one).
const KEEP_SCENES: usize = 4;

/// GPU objects, kept in the egui renderer's callback resources.
struct Gpu {
    seg_pipe: wgpu::RenderPipeline,
    tri_pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// Uniforms of each pass of a frame (see [`Slot`]), created on demand.
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    srgb: bool,
    scenes: Vec<Buffers>,
    uses: u64,
}

impl Gpu {
    fn slot(&mut self, device: &wgpu::Device, i: usize) -> &wgpu::Buffer {
        while self.slots.len() <= i {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("smartcad view"),
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let g = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smartcad view"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
            });
            self.slots.push((b, g));
        }
        &self.slots[i].0
    }
}

/// Creates the pipelines; false when wgpu is not the renderer.
pub fn init(cc: &eframe::CreationContext<'_>) -> bool {
    let Some(rs) = cc.wgpu_render_state.as_ref() else {
        return false;
    };
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("smartcad drawing"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });

    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("smartcad view"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });

    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("smartcad drawing"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let target = [Some(wgpu::ColorTargetState {
        format: rs.target_format,
        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    let pipeline = |vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], topology| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("smartcad drawing"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &target }),
            primitive: wgpu::PrimitiveState { topology, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    let seg_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32x2];
    let seg_pipe = pipeline(
        "vs_seg",
        "fs_seg",
        &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Seg>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &seg_attrs })],
        wgpu::PrimitiveTopology::TriangleStrip,
    );
    let tri_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
    let tri_pipe = pipeline(
        "vs_tri",
        "fs_tri",
        &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vtx>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &tri_attrs })],
        wgpu::PrimitiveTopology::TriangleList,
    );
    let gpu = Gpu { seg_pipe, tri_pipe, layout, slots: vec![], srgb: rs.target_format.is_srgb(), scenes: vec![], uses: 0 };
    rs.renderer.write().callback_resources.insert(gpu);
    true
}

/// Pass of a frame: each one has its own uniforms (view and highlight).
#[derive(Clone, Copy)]
pub struct Slot(pub usize);

impl Slot {
    pub const DRAWING: Slot = Slot(0);
    pub const SELECTION: Slot = Slot(1);
    pub const HOVER: Slot = Slot(2);
    pub const GRIP: Slot = Slot(3);
    /// First slot of the layout viewports on the canvas.
    pub const VIEWPORTS: usize = 4;
    /// First slot of the plot preview.
    pub const PREVIEW: usize = 100;
}

/// The paint callback of one frame.
pub struct Draw {
    scene: Arc<Scene>,
    uniforms: Uniforms,
    /// Highlight pass: the line ranges drawn again with the highlight colour.
    highlight: Option<Vec<Range<u32>>>,
    slot: Slot,
    /// Parts of the scene hidden (edited entities drawn by the delta scene); the
    /// list only grows for a scene.
    hide: Option<Arc<Vec<Parts>>>,
}

impl Draw {
    pub fn new(scene: Arc<Scene>, view: &crate::view::View, pixels_per_point: f32) -> Self {
        let uniforms = Uniforms {
            center: [(view.center.x - scene.origin.x) as f32, (view.center.y - scene.origin.y) as f32],
            scale: view.scale as f32,
            feather: 1.0 / pixels_per_point.max(0.1),
            size: [view.rect.width().max(1.0), view.rect.height().max(1.0)],
            srgb: 0.0,
            _pad: 0.0,
            over: [0.0; 4],
            extra: 0.0,
            _pad2: [0.0; 3],
        };
        Self { scene, uniforms, highlight: None, slot: Slot::DRAWING, hide: None }
    }

    /// The highlight pass of `ranges` (see [`Scene::ranges_of`]).
    pub fn highlight(mut self, slot: Slot, ranges: Vec<Range<u32>>, color: Color32, extra: f32) -> Self {
        self.slot = slot;
        self.uniforms.over = color.to_normalized_gamma_f32();
        self.uniforms.extra = extra;
        self.highlight = Some(ranges);
        self
    }

    pub fn hide(mut self, parts: Arc<Vec<Parts>>) -> Self {
        self.hide = Some(parts);
        self
    }

    pub fn slot(mut self, slot: Slot) -> Self {
        self.slot = slot;
        self
    }

    pub fn shape(self, rect: egui::Rect) -> egui::Shape {
        egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, self))
    }
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = resources.get_mut::<Gpu>() else { return vec![] };
        let s = &self.scene;
        g.uses += 1;
        let uses = g.uses;
        match g.scenes.iter_mut().find(|b| b.generation == s.generation) {
            Some(b) => b.last_use = uses,
            None => {
                if g.scenes.len() >= KEEP_SCENES
                    && let Some(i) = g.scenes.iter().enumerate().min_by_key(|(_, b)| b.last_use).map(|(i, _)| i)
                {
                    g.scenes.swap_remove(i);
                }
                let buffer = |label, contents: &[u8]| {
                    (!contents.is_empty()).then(|| {
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some(label),
                            contents,
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        })
                    })
                };
                g.scenes.push(Buffers {
                    generation: s.generation,
                    segs: buffer("smartcad lines", bytemuck::cast_slice(&s.segs)),
                    tris: buffer("smartcad fills", bytemuck::cast_slice(&s.tris)),
                    runs: s.runs.clone(),
                    last_use: uses,
                    hidden: 0,
                });
            }
        }
        // Hide the parts added to the list since the last frame: zeroed lines and
        // triangles draw nothing.
        if let (Some(hide), Some(b)) = (&self.hide, g.scenes.iter_mut().find(|b| b.generation == s.generation)) {
            for p in hide.iter().skip(b.hidden) {
                if let (Some(buf), false) = (&b.segs, p.segs.is_empty()) {
                    let size = std::mem::size_of::<Seg>() as u64;
                    queue.write_buffer(buf, p.segs.start as u64 * size, &vec![0u8; p.segs.len() * size as usize]);
                }
                if let (Some(buf), false) = (&b.tris, p.tris.is_empty()) {
                    let size = std::mem::size_of::<Vtx>() as u64;
                    queue.write_buffer(buf, p.tris.start as u64 * size, &vec![0u8; p.tris.len() * size as usize]);
                }
            }
            b.hidden = hide.len();
        }
        let mut u = self.uniforms;
        u.srgb = if g.srgb { 1.0 } else { 0.0 };
        queue.write_buffer(g.slot(device, self.slot.0), 0, bytemuck::bytes_of(&u));
        vec![]
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &egui_wgpu::CallbackResources) {
        let Some(g) = resources.get::<Gpu>() else { return };
        let Some(sb) = g.scenes.iter().find(|b| b.generation == self.scene.generation) else { return };
        let Some((_, bind)) = g.slots.get(self.slot.0) else { return };
        pass.set_bind_group(0, bind, &[]);
        if let Some(ranges) = &self.highlight {
            if let Some(b) = &sb.segs {
                pass.set_pipeline(&g.seg_pipe);
                pass.set_vertex_buffer(0, b.slice(..));
                for r in ranges {
                    pass.draw(0..4, r.clone());
                }
            }
            return;
        }
        for run in &sb.runs {
            match run {
                Run::Segs(r) => {
                    if let Some(b) = &sb.segs {
                        pass.set_pipeline(&g.seg_pipe);
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..4, r.clone());
                    }
                }
                Run::Tris(r) => {
                    if let Some(b) = &sb.tris {
                        pass.set_pipeline(&g.tri_pipe);
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(r.clone(), 0..1);
                    }
                }
            }
        }
    }
}

/// Key of the scene: cache rebuild and the style values baked into the colours
/// and widths.
#[derive(Clone, Copy, PartialEq)]
pub struct SceneKey {
    pub generation: u64,
    pub lineweight: bool,
    pub light_bg: bool,
    pub mask: Color32,
}
