//! A minimal real 3D mesh viewport (TOR-02-Yo3vqyT) — flat-shaded triangles, one directional
//! light, a basic orbit camera (drag to orbit, scroll to zoom), and per-triangle recoloring for
//! highlighted cells. No prior epic built any 3D mesh-rendering viewport (`mVeMcNZ` only wired
//! `wgpu` as `eframe`'s window backend); this epic's own scope decision was to build exactly
//! enough to satisfy the Then clause literally, not a polished viewport — later epics (e.g.
//! jNF7Dy7's cut-plane viewport) can extend this rather than duplicate it.
//!
//! Pixel-level rendering correctness has no automated check (there is no way to assert GPU
//! output in this test setup) — it is confirmed by the user's own manual `cargo run` per
//! `CLAUDE.md`'s established UI verification convention. The orbit-camera math and the
//! per-triangle highlight computation (the parts that can be asserted) have unit tests below.

use geometry::mesh::TriangleMesh;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) color: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    /// GEO-14: the clip plane as `(nx, ny, nz, d)`; a point `p` with `dot(n, p) > d` is not drawn.
    /// All zero draws everything.
    clip: [f32; 4],
}

/// GEO-14: a clipping plane perpendicular to one axis. Everything on its upper side (larger
/// coordinate) is not drawn, or on the lower side when `flip` is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipPlane {
    pub axis: usize,
    pub offset: f32,
    pub flip: bool,
}

impl ClipPlane {
    /// The plane as the shader reads it: `(nx, ny, nz, d)`, a point `p` is cut away when
    /// `dot(n, p) > d`.
    pub fn uniform(plane: Option<ClipPlane>) -> [f32; 4] {
        let Some(plane) = plane else {
            return [0.0; 4];
        };
        let sign = if plane.flip { -1.0 } else { 1.0 };
        let mut v = [0.0, 0.0, 0.0, sign * plane.offset];
        v[plane.axis.min(2)] = sign;
        v
    }

    /// Whether the plane cuts `point` away (what the shader decides per fragment).
    pub fn cuts(plane: Option<ClipPlane>, point: [f32; 3]) -> bool {
        let u = Self::uniform(plane);
        u[0] * point[0] + u[1] * point[1] + u[2] * point[2] > u[3]
    }
}

const SHADER_SOURCE: &str = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
    clip: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: CameraUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) world_position: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.world_position = in.position;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (dot(camera.clip.xyz, in.world_position) > camera.clip.w) {
        discard;
    }
    let light_dir = normalize(vec3<f32>(0.4, 0.8, 0.5));
    let brightness = max(dot(normalize(in.normal), light_dir), 0.15);
    return vec4<f32>(in.color * brightness, 1.0);
}
"#;

struct GpuResources {
    pipeline: wgpu::RenderPipeline,
    /// Each viewport's own vertex buffer and vertex count, keyed by its id.
    vertex_buffers: std::collections::HashMap<u64, (wgpu::Buffer, u32)>,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl GpuResources {
    fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mesh_viewport_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SOURCE.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mesh_viewport_bind_group_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh_viewport_camera_uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh_viewport_bind_group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh_viewport_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x3,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh_viewport_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                compilation_options: Default::default(),
                buffers: &[vertex_layout],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            // No depth-stencil attachment: the paint callback draws into egui's own shared,
            // color-only render pass (there's no separate pass/attachment this callback could
            // give a depth buffer to), so depth testing isn't available here. Documented
            // simplification for this minimal viewport — a concave or self-occluding mesh may
            // show triangles in submission order rather than true visibility order.
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        Self {
            pipeline,
            vertex_buffers: std::collections::HashMap::new(),
            uniform_buffer,
            bind_group,
        }
    }
}

/// The camera's vertical field of view.
const FOV_Y_RADIANS: f32 = std::f32::consts::FRAC_PI_4;

/// The orbit camera's state: yaw/pitch around a fixed pivot (the mesh's center), and distance.
#[derive(Clone, Copy, Debug)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub pivot: [f32; 3],
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.5,
            distance: 5.0,
            pivot: [0.0, 0.0, 0.0],
        }
    }
}

impl OrbitCamera {
    /// TOR-02-Yo3vqyT (camera math): a drag of `delta` (screen pixels) updates yaw/pitch,
    /// clamping pitch so the camera can't flip past straight up/down.
    pub fn orbit(&mut self, delta: egui::Vec2) {
        const SENSITIVITY: f32 = 0.01;
        self.yaw -= delta.x * SENSITIVITY;
        self.pitch = (self.pitch + delta.y * SENSITIVITY).clamp(-1.5, 1.5);
    }

    pub fn zoom(&mut self, scroll_delta: f32) {
        const SENSITIVITY: f32 = 0.002;
        self.distance = (self.distance * (1.0 - scroll_delta * SENSITIVITY)).max(0.01);
    }

    /// F15 (full-app test): zooms toward the point under the pointer (at `screen_pos` in
    /// `rect`), so a small body away from the view's centre can be zoomed into: that point stays
    /// under the pointer while the rest of the view grows around it.
    pub fn zoom_at(&mut self, scroll_delta: f32, screen_pos: egui::Pos2, rect: egui::Rect) {
        let before = self.distance;
        let (origin, direction) = self.screen_to_ray(screen_pos, rect);
        let (origin, direction) = (glam::Vec3::from(origin), glam::Vec3::from(direction));
        let pivot = glam::Vec3::from(self.pivot);
        let normal = (origin - pivot).normalize_or_zero();
        self.zoom(scroll_delta);
        let denom = direction.dot(normal);
        if denom.abs() < 1e-6 || before <= 0.0 {
            return;
        }
        // Where the pointer's ray meets the plane through the pivot, facing the camera.
        let t = (pivot - origin).dot(normal) / denom;
        if !t.is_finite() || t <= 0.0 {
            return;
        }
        let target = origin + direction * t;
        let factor = self.distance / before;
        self.pivot = (pivot + (target - pivot) * (1.0 - factor)).into();
    }

    fn eye(&self) -> glam::Vec3 {
        let pivot = glam::Vec3::from(self.pivot);
        let offset = glam::Vec3::new(
            self.distance * self.pitch.cos() * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * self.pitch.cos() * self.yaw.cos(),
        );
        pivot + offset
    }

    fn view(&self) -> glam::Mat4 {
        glam::Mat4::look_at_rh(self.eye(), glam::Vec3::from(self.pivot), glam::Vec3::Y)
    }

    fn view_proj(&self, aspect: f32) -> glam::Mat4 {
        // The depth range follows the distance to the model: a fixed far plane of 1000 units cut
        // away every model larger than about 400 units (any part in millimetres), so the view
        // drew nothing.
        let near = (self.distance * 0.01).max(1e-4);
        let far = (self.distance * 100.0).max(1.0);
        let proj = glam::Mat4::perspective_rh(FOV_Y_RADIANS, aspect.max(0.01), near, far);
        proj * self.view()
    }

    /// TOR-05-z7SkUGs: unprojects a screen-space position (in `rect`'s own coordinates) into a
    /// world-space ray through the same camera (field of view, aspect, view) the renderer uses
    /// — Post-Processing intersects this ray with its analytic cut plane, never with mesh
    /// triangles directly. Computed from the view-space direction rather than by inverting the
    /// full projection, whose 0.01..1000 depth range would cost `f32` precision.
    pub fn screen_to_ray(&self, screen_pos: egui::Pos2, rect: egui::Rect) -> ([f32; 3], [f32; 3]) {
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.01);
        let ndc_x = ((screen_pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((screen_pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
        let t = (FOV_Y_RADIANS / 2.0).tan();
        let direction_view = glam::Vec3::new(ndc_x * t * aspect, ndc_y * t, -1.0);
        let direction = self
            .view()
            .inverse()
            .transform_vector3(direction_view)
            .normalize();
        (self.eye().into(), direction.into())
    }

    /// TOR-05-z7SkUGs: the inverse of `screen_to_ray` — where world `point` appears in `rect`
    /// through the same camera the renderer uses. `None` when the point is behind the camera.
    pub fn world_to_screen(&self, point: [f32; 3], rect: egui::Rect) -> Option<egui::Pos2> {
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.01);
        let v = self.view().transform_point3(glam::Vec3::from(point));
        if v.z >= 0.0 {
            return None;
        }
        let t = (FOV_Y_RADIANS / 2.0).tan();
        let ndc_x = (v.x / -v.z) / (t * aspect);
        let ndc_y = (v.y / -v.z) / t;
        Some(egui::pos2(
            rect.left() + (ndc_x + 1.0) / 2.0 * rect.width(),
            rect.top() + (1.0 - ndc_y) / 2.0 * rect.height(),
        ))
    }
}

/// A minimal 3D mesh view. `set_mesh`/`set_highlighted_cells` are cheap to call every frame;
/// the GPU-side vertex buffer is only rebuilt when the mesh or the highlight set actually
/// changes, tracked via `dirty`. Each viewport keeps its own GPU vertex buffer (keyed by `id`),
/// so the Mesh Workspace's and Post-Processing's viewports never draw each other's mesh.
pub struct MeshViewport {
    id: u64,
    camera: OrbitCamera,
    vertex_data: Vec<Vertex>,
    dirty: bool,
    /// GEO-13: refinement shapes drawn as lines over the mesh (each a polyline in world
    /// coordinates, with its colour), painted with egui on top of the GPU image.
    outlines: Vec<(Vec<[f32; 3]>, egui::Color32)>,
    /// UIX-36: what the view can pick from, the mode a click picks in, and the last pick.
    pick: PickState,
    /// GEO-14: the clipping plane, if one is on.
    clip: Option<ClipPlane>,
    /// When set, the view takes the height left in its panel minus this much for what is drawn
    /// under it (never less than `VIEWPORT_HEIGHT`).
    pub reserve_below: Option<f32>,
    /// When set, the view is exactly this tall (a screen that lays the view beside its tools).
    pub fixed_height: Option<f32>,
    /// UIX-34: the camera as `fit_camera` left it, for "Reset view" and "Zoom to fit".
    home: Option<OrbitCamera>,
    /// UIX-34: what the last right-click met; the menu lists commands for it.
    context_object: crate::view_menu::ViewObject,
}

/// UIX-36: one view's picking state.
#[derive(Default)]
struct PickState {
    scene: Option<std::sync::Arc<crate::picking::PickScene>>,
    mode: Option<crate::picking::PickMode>,
    selection: Option<crate::picking::Selection>,
    /// Set by a pick; taken (once) by the screen that owns the view.
    fresh: bool,
    message: Option<String>,
    box_start: Option<egui::Pos2>,
}

static NEXT_VIEWPORT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The viewport's on-screen height.
pub const VIEWPORT_HEIGHT: f32 = 280.0;

impl MeshViewport {
    pub fn new() -> Self {
        Self {
            id: NEXT_VIEWPORT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            camera: OrbitCamera::default(),
            vertex_data: Vec::new(),
            dirty: true,
            outlines: Vec::new(),
            pick: PickState::default(),
            clip: None,
            reserve_below: None,
            fixed_height: None,
            home: None,
            context_object: crate::view_menu::ViewObject::Background,
        }
    }

    /// UIX-36: what clicks in this view pick from. `None` turns picking off. Keeps the
    /// current selection (its highlight is drawn from its own geometry).
    pub fn set_pick_scene(&mut self, scene: Option<std::sync::Arc<crate::picking::PickScene>>) {
        self.pick.scene = scene;
    }

    pub fn pick_scene(&self) -> Option<&std::sync::Arc<crate::picking::PickScene>> {
        self.pick.scene.as_ref()
    }

    /// UIX-36: the mode a click (or, for `BoxRegion`, a drag) picks in; `None` turns picking
    /// off, and dragging then turns the view as before.
    pub fn set_pick_mode(&mut self, mode: Option<crate::picking::PickMode>) {
        if self.pick.mode != mode {
            self.pick.box_start = None;
            self.pick.message = None;
        }
        self.pick.mode = mode;
    }

    pub fn pick_mode(&self) -> Option<crate::picking::PickMode> {
        self.pick.mode
    }

    /// The last pick, highlighted in the view.
    pub fn selection(&self) -> Option<&crate::picking::Selection> {
        self.pick.selection.as_ref()
    }

    /// Why the last click picked nothing.
    pub fn pick_message(&self) -> Option<&str> {
        self.pick.message.as_deref()
    }

    /// The selection a click made since the last call, once.
    pub fn take_new_selection(&mut self) -> Option<crate::picking::Selection> {
        if std::mem::take(&mut self.pick.fresh) {
            self.pick.selection.clone()
        } else {
            None
        }
    }

    pub fn clear_selection(&mut self) {
        self.pick.selection = None;
        self.pick.fresh = false;
        self.pick.message = None;
    }

    /// The view's camera (tests point it at a known spot).
    pub fn camera_mut(&mut self) -> &mut OrbitCamera {
        &mut self.camera
    }

    pub fn camera(&self) -> &OrbitCamera {
        &self.camera
    }

    fn set_pick_result(&mut self, result: Result<crate::picking::Selection, String>) -> bool {
        match result {
            Ok(selection) => {
                self.pick.selection = Some(selection);
                self.pick.fresh = true;
                self.pick.message = None;
                true
            }
            Err(message) => {
                self.pick.message = Some(message);
                false
            }
        }
    }

    /// UIX-36: picks at screen position `pos` of a view drawn in `rect`, in the current mode
    /// (what a click does). True when something was picked.
    pub fn pick_at(&mut self, pos: egui::Pos2, rect: egui::Rect) -> bool {
        let (Some(mode), Some(scene)) = (self.pick.mode, self.pick.scene.clone()) else {
            return false;
        };
        let (origin, direction) = self.camera.screen_to_ray(pos, rect);
        let result = scene.pick_ray(mode, origin, direction);
        self.set_pick_result(result)
    }

    /// UIX-36: the box region between screen corners `a` and `b` (what a drag does in
    /// `BoxRegion` mode). True when something was picked.
    pub fn pick_box(&mut self, a: egui::Pos2, b: egui::Pos2, rect: egui::Rect) -> bool {
        let Some(scene) = self.pick.scene.clone() else {
            return false;
        };
        let result = scene.pick_box(&self.camera, rect, a, b);
        self.set_pick_result(result)
    }

    /// UIX-36: the row of pick-mode buttons over the view (one per mode in `modes`, plus
    /// "Off"), with what to do next once a mode is on.
    pub fn pick_toolbar(&mut self, ui: &mut egui::Ui, modes: &[crate::picking::PickMode]) {
        let mut mode = self.pick.mode;
        ui.horizontal_wrapped(|ui| {
            ui.label(ui_text::tr!("viewport.pick"));
            crate::widgets::selectable::wrap_row_before(ui, ui_text::tr!("viewport.off"));
            crate::widgets::selectable::selectable_value(
                ui,
                &mut mode,
                None,
                ui_text::tr!("viewport.off"),
            )
            .on_hover_text(ui_text::tr!("viewport.do_not_pick_in_the_3d"));
            for &m in modes {
                crate::widgets::selectable::wrap_row_before(ui, m.label());
                crate::widgets::selectable::selectable_value(ui, &mut mode, Some(m), m.label())
                    .on_hover_text(m.hint());
            }
        });
        self.set_pick_mode(mode);
    }

    /// The text under the view: the mode's hint, the selection, or why nothing was picked.
    pub fn pick_status_ui(&self, ui: &mut egui::Ui) {
        if let Some(message) = &self.pick.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        } else if let Some(selection) = &self.pick.selection {
            ui.label(ui_text::tr!(
                "viewport.selected",
                description = selection.description
            ));
        } else if let Some(mode) = self.pick.mode {
            ui.label(mode.hint());
        }
    }

    /// UIX-36: draws the selection over the view through the renderer's camera, on the same
    /// frame as the click.
    fn paint_selection(&self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
        let Some(selection) = &self.pick.selection else {
            return;
        };
        let fill = color.gamma_multiply(0.55);
        let mut mesh = egui::Mesh::default();
        for tri in &selection.triangles {
            let projected: Option<Vec<egui::Pos2>> = tri
                .iter()
                .map(|&p| self.camera.world_to_screen(p, rect))
                .collect();
            if let Some(points) = projected {
                let base = mesh.vertices.len() as u32;
                for p in points {
                    mesh.colored_vertex(p, fill);
                }
                mesh.add_triangle(base, base + 1, base + 2);
            }
        }
        if !mesh.is_empty() {
            painter.add(egui::Shape::mesh(mesh));
        }
        let stroke = egui::Stroke::new(3.0_f32, color);
        for [a, b] in &selection.lines {
            if let (Some(a), Some(b)) = (
                self.camera.world_to_screen(*a, rect),
                self.camera.world_to_screen(*b, rect),
            ) {
                painter.line_segment([a, b], stroke);
            }
        }
        for p in &selection.points {
            if let Some(p) = self.camera.world_to_screen(*p, rect) {
                painter.circle_stroke(p, 5.0, stroke);
            }
        }
    }

    /// Points the orbit camera at the centre of `mesh` from a distance that frames it.
    /// Only the points the triangles use count: a surface drawn from part of a mesh's points
    /// (F10: the body alone, not the outer boundary) is framed, not the whole domain.
    fn fit_camera(&mut self, mesh: &TriangleMesh) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for &i in mesh.triangles.iter().flatten() {
            if let Some(v) = mesh.vertices.get(i as usize) {
                for axis in 0..3 {
                    min[axis] = min[axis].min(v[axis]);
                    max[axis] = max[axis].max(v[axis]);
                }
            }
        }
        if min[0] <= max[0] {
            self.fit_camera_to(geometry::mesh::BoundingBox { min, max });
        } else {
            self.fit_camera_to(mesh.bounding_box());
        }
    }

    fn fit_camera_to(&mut self, bbox: geometry::mesh::BoundingBox) {
        self.camera.pivot = bbox.center();
        let extent = bbox.extent(0).max(bbox.extent(1)).max(bbox.extent(2));
        // A model of any size is framed from twice its largest extent: a floor of one unit made
        // every model smaller than about half a unit (a case in metres: a 0.1 m wedge) draw as a
        // dot.
        self.camera.distance = if extent > 0.0 { extent * 2.0 } else { 1.0 };
        self.home = Some(self.camera);
    }

    /// Tests (ADV-04/06/11 checks): draws what the view holds with ORION's own mesh pipeline
    /// into the probe's 1920 x 1080 target, seen from `yaw` and `pitch` (radians), and reads the
    /// picture back. `None` when there is no Vulkan adapter (lavapipe in the cloud container).
    #[cfg(test)]
    pub(crate) fn render_image(&mut self, yaw: f32, pitch: f32) -> Option<egui::ColorImage> {
        let probe = crate::gpu_probe::GpuProbe::new()?;
        let resources = GpuResources::new(&probe.device, crate::gpu_probe::FORMAT);
        let [w, h] = crate::gpu_probe::TARGET;
        self.camera.yaw = yaw;
        self.camera.pitch = pitch;
        probe.queue.write_buffer(
            &resources.uniform_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform {
                view_proj: self
                    .camera
                    .view_proj(w as f32 / h as f32)
                    .to_cols_array_2d(),
                clip: [0.0; 4],
            }),
        );
        let vertices = probe
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("render_image_vertices"),
                contents: bytemuck::cast_slice(&self.vertex_data),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let readback = probe.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("render_image_readback"),
            size: u64::from(w) * u64::from(h) * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = probe
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("render_image"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &probe.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.05,
                            g: 0.06,
                            b: 0.08,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&resources.pipeline);
            pass.set_bind_group(0, &resources.bind_group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.draw(0..self.vertex_data.len() as u32, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: probe.target_texture(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        probe.queue.submit(std::iter::once(encoder.finish()));
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        probe.wait();
        let data = slice.get_mapped_range();
        let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
        drop(data);
        readback.unmap();
        let mut image = image;
        // The outlines are painted by egui over the picture in the app; here they are drawn into
        // it, two pixels wide.
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        for (points, color) in &self.outlines {
            for pair in points.windows(2) {
                let (Some(a), Some(b)) = (
                    self.camera.world_to_screen(pair[0], rect),
                    self.camera.world_to_screen(pair[1], rect),
                ) else {
                    continue;
                };
                let steps = ((b - a).length().ceil() as usize).max(1);
                for i in 0..=steps {
                    let p = a + (b - a) * (i as f32 / steps as f32);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let (x, y) = (p.x as i32 + dx, p.y as i32 + dy);
                        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                            image.pixels[y as usize * w as usize + x as usize] = *color;
                        }
                    }
                }
            }
        }
        Some(image)
    }

    /// UIX-34: what the last right-click met.
    pub fn context_object(&self) -> crate::view_menu::ViewObject {
        self.context_object
    }

    /// UIX-34: a right-click at `pos` of a view drawn in `rect`: picks the object under the
    /// pointer (in the pick mode when one is on, else a cell when the view has a mesh, else a
    /// face), makes it the selection, and records what it met. A miss meets empty space.
    pub fn context_pick(
        &mut self,
        pos: egui::Pos2,
        rect: egui::Rect,
    ) -> crate::view_menu::ViewObject {
        use crate::picking::PickMode;
        use crate::view_menu::ViewObject;
        let object = match self.pick.scene.clone() {
            None => ViewObject::Background,
            Some(scene) => {
                let mode = match self.pick.mode {
                    Some(m) if m != PickMode::BoxRegion => m,
                    _ if scene.cells.is_some() => PickMode::Cell,
                    _ => PickMode::Face,
                };
                let (origin, direction) = self.camera.screen_to_ray(pos, rect);
                match scene.pick_ray(mode, origin, direction) {
                    Ok(selection) => {
                        let object = ViewObject::of_picked(&selection.picked);
                        self.set_pick_result(Ok(selection));
                        // A right-click only selects: it never fills an input that is waiting
                        // for a pick, and opens no query panel.
                        self.pick.fresh = false;
                        object
                    }
                    Err(_) => ViewObject::Background,
                }
            }
        };
        self.context_object = object;
        object
    }

    /// UIX-34: carries out a menu command. Returns the text to copy for `CopyCoordinates`.
    pub fn run_view_command(&mut self, command: crate::view_menu::ViewCommand) -> Option<String> {
        use crate::view_menu::ViewCommand;
        match command {
            ViewCommand::ZoomToSelection => {
                if let Some((lo, hi)) = self
                    .pick
                    .selection
                    .as_ref()
                    .and_then(crate::view_menu::bounds_of)
                {
                    self.camera.pivot = [
                        (lo[0] + hi[0]) / 2.0,
                        (lo[1] + hi[1]) / 2.0,
                        (lo[2] + hi[2]) / 2.0,
                    ];
                    let extent = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max);
                    let home_extent = self.home.map_or(1.0, |h| h.distance / 2.0);
                    self.camera.distance = (extent * 2.0).max(home_extent * 0.01).max(0.01);
                }
                None
            }
            ViewCommand::CopyCoordinates => self
                .pick
                .selection
                .as_ref()
                .and_then(crate::view_menu::coordinates_of)
                .map(crate::picking::format_point),
            ViewCommand::ClearSelection => {
                self.clear_selection();
                None
            }
            ViewCommand::ZoomToFit => {
                if let Some(home) = self.home {
                    self.camera.pivot = home.pivot;
                    self.camera.distance = home.distance;
                }
                None
            }
            ViewCommand::ResetView => {
                if let Some(home) = self.home {
                    self.camera = home;
                }
                None
            }
        }
    }

    /// UIX-34: the right-click menu over the view.
    fn view_context_menu(&mut self, ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
        if response.secondary_clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.context_pick(pos, rect);
            }
        }
        let object = self.context_object;
        let mut chosen = None;
        let commands = crate::view_menu::commands(object, self.pick.selection.as_ref());
        response.context_menu(|ui| {
            ui.label(egui::RichText::new(object.label()).strong());
            for command in &commands {
                if ui.button(command.label()).clicked() {
                    chosen = Some(*command);
                    ui.close_menu();
                }
            }
        });
        if let Some(command) = chosen {
            if let Some(text) = self.run_view_command(command) {
                ui.ctx().copy_text(text);
            }
        }
    }

    pub fn set_mesh(&mut self, mesh: &TriangleMesh) {
        self.vertex_data = build_surface_vertices(mesh);
        self.fit_camera(mesh);
        self.dirty = true;
    }

    /// GEO-16: like `set_mesh`, for vertex data a background thread already built with
    /// `build_surface_vertices` (that build is the slow part for a large model).
    /// The camera fits `bbox`, the model's box: walking a large model again for it would stall
    /// the screen (BAS-08).
    pub(crate) fn set_prepared_surface(
        &mut self,
        vertex_data: Vec<Vertex>,
        bbox: geometry::mesh::BoundingBox,
    ) {
        self.vertex_data = vertex_data;
        self.fit_camera_to(bbox);
        self.dirty = true;
    }

    /// TOR-05-jOrfkkV: draws `mesh` with one colour per triangle (`triangle_colors`, linear
    /// 0-1 RGB — S-05 passes the selected field mapped through `theme::colormap`) and fits the
    /// camera to it. A triangle with no colour given is drawn in the plain surface colour.
    pub fn set_colored_mesh(&mut self, mesh: &TriangleMesh, triangle_colors: &[[f32; 3]]) {
        let surface = crate::theme::rgb_f32(crate::theme::DARK.mesh_surface);
        let mut out = Vec::with_capacity(mesh.triangles.len() * 3);
        for (i, tri) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = tri.map(|idx| mesh.vertices[idx as usize]);
            let normal = flat_normal(a, b, c);
            let color = triangle_colors.get(i).copied().unwrap_or(surface);
            for v in [a, b, c] {
                out.push(Vertex {
                    position: v,
                    normal,
                    color,
                });
            }
        }
        self.vertex_data = out;
        self.fit_camera(mesh);
        self.dirty = true;
    }

    /// How many triangles the viewport currently draws.
    pub fn triangle_count(&self) -> usize {
        self.vertex_data.len() / 3
    }

    /// The colour of drawn triangle `index`, if it exists.
    pub fn triangle_color(&self, index: usize) -> Option<[f32; 3]> {
        self.vertex_data.get(index * 3).map(|v| v.color)
    }

    /// TOR-02-Yo3vqyT: draws `mesh` normally plus `highlight` (the faces of exactly the cells
    /// that failed the selected Mesh Check row, from `meshing::poly_topology`) highlighted on
    /// top. `None` clears the highlight. Does not move the camera.
    pub fn set_highlight_overlay(&mut self, mesh: &TriangleMesh, highlight: Option<&TriangleMesh>) {
        self.vertex_data = build_vertex_data_with_overlay(mesh, highlight);
        self.dirty = true;
    }

    /// MSH-33: the mesh with several highlighted overlays, each in its own colour (the failed
    /// cells coloured by check).
    pub fn set_highlight_overlays(
        &mut self,
        mesh: &TriangleMesh,
        overlays: &[(&TriangleMesh, [f32; 3])],
    ) {
        self.vertex_data = build_vertex_data_with_overlays(mesh, overlays);
        self.dirty = true;
    }

    /// GEO-13: the refinement shapes to draw over the mesh, as world-space polylines with their
    /// colour. Replaces the previous set; an empty list draws none.
    pub fn set_outlines(&mut self, outlines: Vec<(Vec<[f32; 3]>, egui::Color32)>) {
        self.outlines = outlines;
    }

    /// GEO-14: cuts the model away on one side of a plane (`None` shows all of it again).
    pub fn set_clip_plane(&mut self, plane: Option<ClipPlane>) {
        self.clip = plane;
    }

    pub fn clip_plane(&self) -> Option<ClipPlane> {
        self.clip
    }

    /// GEO-13: the outlines `set_outlines` last set.
    pub fn outlines(&self) -> &[(Vec<[f32; 3]>, egui::Color32)] {
        &self.outlines
    }

    /// GEO-13: paints every outline into `rect` through the renderer's own camera.
    fn paint_outlines(&self, painter: &egui::Painter, rect: egui::Rect) {
        for (points, color) in &self.outlines {
            let stroke = egui::Stroke::new(1.5_f32, *color);
            for pair in points.windows(2) {
                if let (Some(a), Some(b)) = (
                    self.camera.world_to_screen(pair[0], rect),
                    self.camera.world_to_screen(pair[1], rect),
                ) {
                    painter.line_segment([a, b], stroke);
                }
            }
        }
    }

    /// TOR-05-z7SkUGs: passes through to the camera's own unprojection — Post-Processing turns
    /// a click into a world-space ray without needing access to the camera itself.
    pub fn screen_to_ray(&self, screen_pos: egui::Pos2, rect: egui::Rect) -> ([f32; 3], [f32; 3]) {
        self.camera.screen_to_ray(screen_pos, rect)
    }

    /// TOR-05-z7SkUGs: where a world point appears in `rect` through the same camera the mesh
    /// is drawn with — Post-Processing draws the cut plane and the picked point here.
    pub fn world_to_screen(&self, point: [f32; 3], rect: egui::Rect) -> Option<egui::Pos2> {
        self.camera.world_to_screen(point, rect)
    }

    /// Allocates the viewport's screen space, updates the camera from drag/scroll input, and
    /// (when a real `wgpu` render state is available) registers the paint callback that
    /// actually draws the mesh.
    pub fn ui(&mut self, ui: &mut egui::Ui, render_state: Option<&egui_wgpu::RenderState>) {
        self.ui_with_response(ui, render_state);
    }

    /// TOR-05-z7SkUGs: the same rendering `ui` does, but senses clicks too and returns the
    /// `Response` so a caller (Post-Processing) can turn a click into a point-pick. `ui()` is
    /// an unchanged wrapper around this that discards the response — `MeshWorkspace`'s existing
    /// drag-to-orbit/scroll-to-zoom behavior is identical either way.
    pub fn ui_with_response(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) -> egui::Response {
        let height = match self.reserve_below {
            _ if self.fixed_height.is_some() => self.fixed_height.unwrap_or(VIEWPORT_HEIGHT),
            // The height still visible in the panel (a scroll area gives its content no limit).
            Some(reserve) => (ui.clip_rect().max.y - ui.cursor().min.y - reserve)
                .min(ui.available_width() * 0.8)
                .max(VIEWPORT_HEIGHT),
            None => VIEWPORT_HEIGHT,
        };
        let desired_size = egui::vec2(ui.available_width(), height);
        let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click_and_drag());
        crate::widgets::a11y::name_control(
            &response,
            egui::accesskit::Role::Canvas,
            ui_text::tr!("viewport.n_3d_view"),
        );

        let picking = self.pick.mode.is_some() && self.pick.scene.is_some();
        let box_mode = picking && self.pick.mode == Some(crate::picking::PickMode::BoxRegion);
        if box_mode && response.drag_started_by(egui::PointerButton::Primary) {
            self.pick.box_start = ui
                .input(|i| i.pointer.press_origin())
                .or(response.interact_pointer_pos());
        }
        let drawing_box = box_mode && self.pick.box_start.is_some();
        if response.dragged() && !(drawing_box && response.dragged_by(egui::PointerButton::Primary))
        {
            self.camera.orbit(response.drag_delta());
        }
        if drawing_box && response.drag_stopped() {
            if let (Some(start), Some(end)) =
                (self.pick.box_start.take(), response.interact_pointer_pos())
            {
                self.pick_box(start, end, rect);
            }
        }
        if picking && !box_mode && response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.pick_at(pos, rect);
            }
        }
        if picking && response.hovered() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.set_pick_mode(None);
        }
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 && response.hovered() {
            match response.hover_pos() {
                Some(pos) => self.camera.zoom_at(scroll, pos, rect),
                None => self.camera.zoom(scroll),
            }
        }

        let tokens = crate::theme::tokens_for(ui.visuals());
        ui.painter()
            .rect_filled(rect, 0.0, crate::theme::color32(tokens.viewport_bg));
        let Some(render_state) = render_state else {
            let galley = ui.painter().layout(
                ui_text::tr!("viewport.n_3d_viewport_no_gpu_render_state").to_string(),
                egui::FontId::default(),
                crate::theme::color32(tokens.viewport_text),
                (rect.width() - 16.0).max(40.0),
            );
            ui.painter().galley(
                rect.center() - galley.size() / 2.0,
                galley,
                crate::theme::color32(tokens.viewport_text),
            );
            self.paint_outlines(&ui.painter_at(rect), rect);
            self.paint_pick_overlay(ui, rect, &response, &tokens);
            self.view_context_menu(ui, rect, &response);
            return response;
        };

        let aspect = rect.width() / rect.height().max(1.0);
        let view_proj = self.camera.view_proj(aspect).to_cols_array_2d();
        let vertex_data = if self.dirty {
            self.dirty = false;
            Some(self.vertex_data.clone())
        } else {
            None
        };

        let callback = MeshPaintCallback {
            viewport_id: self.id,
            view_proj,
            clip: ClipPlane::uniform(self.clip),
            vertex_data,
            target_format: render_state.target_format,
        };
        ui.painter()
            .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
        self.paint_outlines(&ui.painter_at(rect), rect);
        self.paint_pick_overlay(ui, rect, &response, &tokens);
        self.view_context_menu(ui, rect, &response);
        response
    }

    fn paint_pick_overlay(
        &self,
        ui: &egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
        tokens: &crate::theme::Tokens,
    ) {
        let painter = ui.painter_at(rect);
        let color = crate::theme::color32(tokens.mesh_highlight);
        self.paint_selection(&painter, rect, color);
        if let (Some(start), Some(now)) = (self.pick.box_start, response.interact_pointer_pos()) {
            painter.rect_stroke(
                egui::Rect::from_two_pos(start, now),
                0.0,
                egui::Stroke::new(1.5_f32, color),
            );
        }
    }
}

/// The per-frame data the paint callback needs. `prepare`/`paint` take `&self` (the trait is
/// `Send + Sync`), so GPU resources that must persist across frames (the pipeline, buffers) live
/// in `CallbackResources` instead, keyed by `GpuResources`'s type — inserted once; a
/// viewport's own vertex buffer is replaced every frame its `vertex_data` is `Some`.
struct MeshPaintCallback {
    viewport_id: u64,
    view_proj: [[f32; 4]; 4],
    clip: [f32; 4],
    vertex_data: Option<Vec<Vertex>>,
    target_format: wgpu::TextureFormat,
}

impl egui_wgpu::CallbackTrait for MeshPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if !callback_resources.contains::<GpuResources>() {
            callback_resources.insert(GpuResources::new(device, self.target_format));
        }
        let Some(resources) = callback_resources.get_mut::<GpuResources>() else {
            return Vec::new();
        };
        queue.write_buffer(
            &resources.uniform_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform {
                view_proj: self.view_proj,
                clip: self.clip,
            }),
        );
        if let Some(data) = &self.vertex_data {
            let data = fit_to_buffer(data, device.limits().max_buffer_size);
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh_viewport_vertex_buffer"),
                contents: bytemuck::cast_slice(&data),
                usage: wgpu::BufferUsages::VERTEX,
            });
            resources
                .vertex_buffers
                .insert(self.viewport_id, (buffer, data.len() as u32));
        }
        Vec::new()
    }

    fn paint<'a>(
        &'a self,
        _info: egui::epaint::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'a>,
        callback_resources: &'a egui_wgpu::CallbackResources,
    ) {
        let Some(resources) = callback_resources.get::<GpuResources>() else {
            return;
        };
        let Some((buffer, count)) = resources.vertex_buffers.get(&self.viewport_id) else {
            return;
        };
        if *count == 0 {
            return;
        }
        render_pass.set_pipeline(&resources.pipeline);
        render_pass.set_bind_group(0, &resources.bind_group, &[]);
        render_pass.set_vertex_buffer(0, buffer.slice(..));
        render_pass.draw(0..*count, 0..1);
    }
}

impl Default for MeshViewport {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds a flat (non-indexed, 3 verts per triangle) vertex buffer with a per-triangle flat
/// normal: every triangle of `mesh` in the plain surface colour, then every triangle of
/// `overlay` (if any) in the highlight colour (theme tokens `mesh_surface`/`mesh_highlight`,
/// identical in both themes since the viewport canvas is).
pub(crate) fn build_vertex_data_with_overlay(
    mesh: &TriangleMesh,
    overlay: Option<&TriangleMesh>,
) -> Vec<Vertex> {
    let highlight = crate::theme::rgb_f32(crate::theme::DARK.mesh_highlight);
    let overlays: Vec<(&TriangleMesh, [f32; 3])> =
        overlay.into_iter().map(|o| (o, highlight)).collect();
    build_vertex_data_with_overlays(mesh, &overlays)
}

/// GEO-16: the most triangles the viewport draws for one surface (the 5 million the viewport is
/// required to hold at 30 frames per second). A bigger model is drawn from an even sample of its
/// triangles; every triangle is still in the model, in the checks and in the files.
pub const VIEW_TRIANGLE_CAP: usize = 5_000_000;

/// The graphics setup the window runs with: eframe's own, asking for the largest buffer the
/// adapter allows. eframe's default limit (256 MiB) holds 2.4 million triangles, fewer than
/// `VIEW_TRIANGLE_CAP` (ARC-04), and a buffer over the limit is an error that ends the program.
pub(crate) fn wgpu_configuration() -> egui_wgpu::WgpuConfiguration {
    let mut configuration = egui_wgpu::WgpuConfiguration {
        device_descriptor: std::sync::Arc::new(|adapter| {
            let describe = egui_wgpu::WgpuConfiguration::default().device_descriptor;
            let mut descriptor = describe(adapter);
            descriptor.required_limits.max_buffer_size = adapter.limits().max_buffer_size;
            descriptor
        }),
        ..Default::default()
    };
    let chosen = std::env::var_os(BACKEND_VARIABLE).is_some();
    if let Some(backends) = window_backends(cfg!(windows), chosen) {
        configuration.supported_backends = backends;
    }
    configuration
}

/// The variable that names the graphics interface to use (`dx12`, `vulkan`, `gl`).
pub(crate) const BACKEND_VARIABLE: &str = "WGPU_BACKEND";

/// ARC-03: on Windows the window asks for Direct3D 12 alone, which every Windows 11 computer
/// has: also starting Vulkan and OpenGL took about 0.3 s longer to the first frame. `None`
/// (elsewhere, or when `BACKEND_VARIABLE` has chosen): eframe's default.
fn window_backends(windows: bool, chosen: bool) -> Option<wgpu::Backends> {
    (windows && !chosen).then_some(wgpu::Backends::DX12)
}

/// `data` (a triangle list) as it fits one buffer of at most `max_bytes`: itself, or an even
/// sample of its triangles on a graphics card too small for the whole model.
fn fit_to_buffer(data: &[Vertex], max_bytes: u64) -> std::borrow::Cow<'_, [Vertex]> {
    let triangle_bytes = 3 * std::mem::size_of::<Vertex>() as u64;
    let room = usize::try_from(max_bytes / triangle_bytes).unwrap_or(usize::MAX);
    let triangles = data.len() / 3;
    if triangles <= room {
        return std::borrow::Cow::Borrowed(data);
    }
    let stride = triangles.div_ceil(room.max(1));
    std::borrow::Cow::Owned(
        data.as_chunks::<3>()
            .0
            .iter()
            .step_by(stride)
            .flatten()
            .copied()
            .collect(),
    )
}

/// The surface in the plain colour, thinned to `VIEW_TRIANGLE_CAP` triangles when it has more.
pub(crate) fn build_surface_vertices(mesh: &TriangleMesh) -> Vec<Vertex> {
    let n = mesh.triangles.len();
    if n <= VIEW_TRIANGLE_CAP {
        return build_vertex_data_with_overlay(mesh, None);
    }
    let surface = crate::theme::rgb_f32(crate::theme::DARK.mesh_surface);
    let stride = n.div_ceil(VIEW_TRIANGLE_CAP);
    let mut out = Vec::with_capacity(n.div_ceil(stride) * 3);
    for tri in mesh.triangles.iter().step_by(stride) {
        let [a, b, c] = tri.map(|idx| mesh.vertices[idx as usize]);
        let normal = flat_normal(a, b, c);
        for v in [a, b, c] {
            out.push(Vertex {
                position: v,
                normal,
                color: surface,
            });
        }
    }
    out
}

/// MSH-33: the mesh surface, then each overlay in its own colour.
pub(crate) fn build_vertex_data_with_overlays(
    mesh: &TriangleMesh,
    overlays: &[(&TriangleMesh, [f32; 3])],
) -> Vec<Vertex> {
    let surface = crate::theme::rgb_f32(crate::theme::DARK.mesh_surface);
    let overlay_len: usize = overlays.iter().map(|(o, _)| o.triangles.len()).sum();
    let mut out = Vec::with_capacity((mesh.triangles.len() + overlay_len) * 3);
    let sources = std::iter::once((mesh, surface)).chain(overlays.iter().copied());
    for (source, color) in sources {
        for tri in &source.triangles {
            let [a, b, c] = tri.map(|idx| source.vertices[idx as usize]);
            let normal = flat_normal(a, b, c);
            for v in [a, b, c] {
                out.push(Vertex {
                    position: v,
                    normal,
                    color,
                });
            }
        }
    }
    out
}

fn flat_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ab = glam::Vec3::from(b) - glam::Vec3::from(a);
    let ac = glam::Vec3::from(c) - glam::Vec3::from(a);
    ab.cross(ac).normalize_or_zero().to_array()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The surface of an `n` x `n` x `n` block of cells (six faces of `n` x `n` quads, two
    /// triangles each) and the mid-plane slice, as one mesh; with `keep_every` above 1 only
    /// every that-many-th quad is kept, the way the live view's low-quality mode keeps cells.
    fn block_surface_and_slice(n: usize, keep_every: usize) -> TriangleMesh {
        let mut mesh = TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        };
        let mut quad_index = 0usize;
        let mut add_plane = |origin: [f32; 3], du: [f32; 3], dv: [f32; 3]| {
            for i in 0..n {
                for j in 0..n {
                    quad_index += 1;
                    if keep_every > 1 && !quad_index.is_multiple_of(keep_every) {
                        continue;
                    }
                    let at = |a: usize, b: usize| {
                        [
                            origin[0] + du[0] * a as f32 + dv[0] * b as f32,
                            origin[1] + du[1] * a as f32 + dv[1] * b as f32,
                            origin[2] + du[2] * a as f32 + dv[2] * b as f32,
                        ]
                    };
                    let base = mesh.vertices.len() as u32;
                    mesh.vertices
                        .extend([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
                    mesh.triangles
                        .extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
                }
            }
        };
        let m = n as f32;
        let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        add_plane([0.0, 0.0, 0.0], x, y);
        add_plane([0.0, 0.0, m], x, y);
        add_plane([0.0, 0.0, 0.0], x, z);
        add_plane([0.0, m, 0.0], x, z);
        add_plane([0.0, 0.0, 0.0], y, z);
        add_plane([m, 0.0, 0.0], y, z);
        add_plane([0.0, 0.0, m / 2.0], x, y); // the cut plane
        mesh
    }

    /// The mesh pipeline builds on a real `wgpu` device (validation errors, such as a uniform the
    /// fragment shader reads but the bind group layout hides from that stage, panic only there).
    /// Skipped where there is no Vulkan adapter (lavapipe in the cloud container).
    #[test]
    fn test_mesh_pipeline_builds_on_a_real_device() {
        let Some(probe) = crate::gpu_probe::GpuProbe::new() else {
            eprintln!("skipped: no Vulkan adapter");
            return;
        };
        let _ = GpuResources::new(&probe.device, crate::gpu_probe::FORMAT);
    }

    /// MON-20.2, opt-in (`ORION_REAL_GPU=1`, release build, `cargo test --release -p app --lib
    /// -- mon_20_gpu --nocapture`): the 3D view of a 10-million-cell block (215 cells a side) at
    /// full quality and in low quality, drawn by ORION's own mesh pipeline on a real `wgpu`
    /// device into a 1920 x 1080 target, orbiting, and waited for each frame. The device here
    /// is the lavapipe software rasteriser (no GPU in the cloud container), slower than any
    /// GPU: at least 30 frames per second here in low quality means at least 30 on a GPU.
    #[test]
    fn test_mon_20_gpu_frame_rate_of_a_10_million_cell_view() {
        if std::env::var("ORION_REAL_GPU").as_deref() != Ok("1") {
            return;
        }
        let probe = crate::gpu_probe::GpuProbe::new().expect("a Vulkan adapter (lavapipe)");
        let n = 215usize; // 215^3 = 9.94 million cells
        let mut rates = Vec::new();
        for (label, keep_every) in [("full quality", 1usize), ("low quality", 4)] {
            let data =
                build_vertex_data_with_overlay(&block_surface_and_slice(n, keep_every), None);
            let mean = orbit_frame_time(&probe, &data, n);
            let fps = 1.0 / mean.as_secs_f64();
            eprintln!(
                "MON-20.2 on {}, {label}: {} triangles, {mean:?} per frame, {fps:.0} frames per second",
                probe.adapter_name,
                data.len() / 3
            );
            rates.push((label, fps, data.len() / 3));
        }
        // Low quality keeps a quarter of the triangles.
        assert!(rates[1].2 * 3 < rates[0].2 + rates[0].2 / 4 * 3);
        if !cfg!(debug_assertions) {
            assert!(rates[1].1 >= 30.0, "{:?}", rates[1]);
        }
    }

    /// ARC-03: Direct3D 12 alone on Windows, unless the variable has chosen.
    #[test]
    fn test_arc_03_windows_asks_for_direct3d_12_alone() {
        assert_eq!(window_backends(true, false), Some(wgpu::Backends::DX12));
        assert_eq!(window_backends(true, true), None);
        assert_eq!(window_backends(false, false), None);
    }

    /// ARC-04: a buffer too small for the model takes an even sample of whole triangles.
    #[test]
    fn test_arc_04_a_model_too_big_for_one_buffer_is_drawn_from_a_sample() {
        let data: Vec<Vertex> = (0..30)
            .map(|i| Vertex {
                position: [i as f32, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                color: [1.0; 3],
            })
            .collect();
        let triangle = 3 * std::mem::size_of::<Vertex>() as u64;

        assert_eq!(fit_to_buffer(&data, 10 * triangle).len(), 30);
        let sampled = fit_to_buffer(&data, 4 * triangle);
        // Every third triangle of ten: the first, fourth, seventh and tenth.
        let firsts: Vec<f32> = sampled.iter().step_by(3).map(|v| v.position[0]).collect();
        assert_eq!(firsts, [0.0, 9.0, 18.0, 27.0]);
        assert!(sampled.len() as u64 / 3 * triangle <= 4 * triangle);
    }

    /// ARC-04.1, opt-in (`ORION_REAL_GPU=1`): a 5-million-triangle surface, uploaded to a device
    /// made with the window's own limits and orbited in a 1920 x 1080 target, holds 30 frames
    /// per second.
    #[test]
    fn test_arc_04_gpu_frame_rate_of_a_5_million_triangle_surface() {
        if std::env::var("ORION_REAL_GPU").as_deref() != Ok("1") {
            return;
        }
        let probe = crate::gpu_probe::GpuProbe::new().expect("a Vulkan adapter");
        let n = 598usize; // 7 planes of 598 x 598 quads: 5,006,456 triangles
        let data = build_vertex_data_with_overlay(&block_surface_and_slice(n, 1), None);
        assert!(data.len() / 3 >= VIEW_TRIANGLE_CAP);
        let mean = orbit_frame_time(&probe, &data, n);
        let fps = 1.0 / mean.as_secs_f64();
        eprintln!(
            "ARC-04.1 on {}: {} triangles, {mean:?} per frame, {fps:.0} frames per second",
            probe.adapter_name,
            data.len() / 3
        );
        assert!(fps >= 30.0, "{fps}");
    }

    /// The mean time of 60 orbiting frames of `data`, a block of `n` units a side, drawn by
    /// ORION's mesh pipeline and waited for.
    fn orbit_frame_time(
        probe: &crate::gpu_probe::GpuProbe,
        data: &[Vertex],
        n: usize,
    ) -> std::time::Duration {
        let resources = GpuResources::new(&probe.device, crate::gpu_probe::FORMAT);
        let aspect = crate::gpu_probe::TARGET[0] as f32 / crate::gpu_probe::TARGET[1] as f32;
        let vertex_buffer = probe
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("orbit_vertices"),
                contents: bytemuck::cast_slice(data),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let mut camera = OrbitCamera {
            yaw: 0.6,
            pitch: 0.4,
            distance: n as f32 * 2.6,
            pivot: [n as f32 / 2.0; 3],
        };
        let mut frame = || {
            let started = std::time::Instant::now();
            camera.orbit(egui::vec2(3.0, 0.0));
            probe.queue.write_buffer(
                &resources.uniform_buffer,
                0,
                bytemuck::bytes_of(&CameraUniform {
                    view_proj: camera.view_proj(aspect).to_cols_array_2d(),
                    clip: [0.0; 4],
                }),
            );
            let mut encoder = probe
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("orbit"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &probe.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&resources.pipeline);
                pass.set_bind_group(0, &resources.bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.draw(0..data.len() as u32, 0..1);
            }
            probe.queue.submit(std::iter::once(encoder.finish()));
            probe.wait();
            started.elapsed()
        };
        frame();
        frame();
        (0..60).map(|_| frame()).sum::<std::time::Duration>() / 60
    }

    /// TOR-02-Yo3vqyT (camera math): a known drag delta produces the expected yaw/pitch change,
    /// with pitch clamped so the camera can't flip past straight up/down.
    #[test]
    fn test_orbit_updates_yaw_and_pitch_within_clamp() {
        let mut camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 5.0,
            pivot: [0.0, 0.0, 0.0],
        };
        camera.orbit(egui::vec2(100.0, 0.0));
        assert!(camera.yaw < 0.0, "dragging right should decrease yaw");

        camera.pitch = 1.49;
        camera.orbit(egui::vec2(0.0, 1000.0));
        assert!(camera.pitch <= 1.5, "pitch must stay clamped");
    }

    /// F15: zooming in at a point off the centre keeps that point under the pointer.
    #[test]
    fn test_f15_zoom_follows_the_pointer() {
        let mut camera = OrbitCamera {
            yaw: 0.3,
            pitch: 0.2,
            distance: 30.0,
            pivot: [0.0, 0.0, 0.0],
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let pointer = egui::pos2(620.0, 180.0);
        // The point under the pointer on the plane through the pivot.
        let (o, d) = camera.screen_to_ray(pointer, rect);
        let (o, d) = (glam::Vec3::from(o), glam::Vec3::from(d));
        let n = o.normalize();
        let t = (-o).dot(n) / d.dot(n);
        let target: [f32; 3] = (o + d * t).into();
        for _ in 0..10 {
            camera.zoom_at(120.0, pointer, rect);
        }
        assert!(camera.distance < 10.0, "zoomed in: {}", camera.distance);
        let seen = camera.world_to_screen(target, rect).expect("in front");
        assert!(
            (seen - pointer).length() < 1.0,
            "the point moved from {pointer:?} to {seen:?}"
        );
    }

    #[test]
    fn test_zoom_never_goes_non_positive() {
        let mut camera = OrbitCamera::default();
        for _ in 0..10_000 {
            camera.zoom(1000.0);
        }
        assert!(camera.distance > 0.0);
    }

    /// TOR-05-z7SkUGs: a click at the exact center of the viewport rect produces a ray pointing
    /// from the camera's eye straight at its pivot (the point the camera is looking at).
    #[test]
    fn test_screen_to_ray_through_a_known_point_hits_that_point_on_the_near_plane() {
        let camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 5.0,
            pivot: [0.0, 0.0, 0.0],
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let (origin, direction) = camera.screen_to_ray(rect.center(), rect);

        let eye = camera.eye();
        assert!((origin[0] - eye.x).abs() < 1e-4);
        assert!((origin[1] - eye.y).abs() < 1e-4);
        assert!((origin[2] - eye.z).abs() < 1e-4);

        let expected_dir = (glam::Vec3::from(camera.pivot) - eye).normalize();
        let dot = direction[0] * expected_dir.x
            + direction[1] * expected_dir.y
            + direction[2] * expected_dir.z;
        assert!(
            dot > 0.999,
            "a center-screen ray should point almost exactly at the pivot, got dot={dot}"
        );
    }

    /// TOR-02-Yo3vqyT: the geometry's triangles are drawn unflagged and exactly the overlay's
    /// (failed-cell) triangles are flagged highlighted; no overlay flags nothing.
    #[test]
    fn test_overlay_triangles_are_exactly_the_highlighted_ones() {
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1]],
        };
        let overlay = TriangleMesh {
            vertices: vec![[5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [5.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let surface = crate::theme::rgb_f32(crate::theme::DARK.mesh_surface);
        let highlight = crate::theme::rgb_f32(crate::theme::DARK.mesh_highlight);
        let data = build_vertex_data_with_overlay(&mesh, Some(&overlay));
        assert_eq!(data.len(), 12);
        assert!(data[0..9].iter().all(|v| v.color == surface));
        assert!(data[9..12].iter().all(|v| v.color == highlight));
        assert_eq!(data[9].position, [5.0, 0.0, 0.0]);

        let plain = build_vertex_data_with_overlay(&mesh, None);
        assert!(plain.iter().all(|v| v.color == surface));
    }

    /// TOR-05-z7SkUGs: `world_to_screen` and `screen_to_ray` are inverses — the ray through a
    /// projected point passes through that point.
    #[test]
    fn test_world_to_screen_round_trips_through_screen_to_ray() {
        let camera = OrbitCamera {
            yaw: 0.6,
            pitch: 0.5,
            distance: 10.0,
            pivot: [2.5, 1.0, 0.5],
        };
        let rect = egui::Rect::from_min_size(egui::pos2(30.0, 200.0), egui::vec2(900.0, 280.0));
        let point = glam::Vec3::new(3.25, 1.5, 0.5);
        let screen = camera.world_to_screen(point.into(), rect).unwrap();
        assert!(rect.contains(screen));
        let (origin, direction) = camera.screen_to_ray(screen, rect);
        let to_point = point - glam::Vec3::from(origin);
        let along = to_point.dot(glam::Vec3::from(direction));
        let closest = glam::Vec3::from(origin) + glam::Vec3::from(direction) * along;
        assert!((closest - point).length() < 1e-3);
    }

    /// Each triangle takes its own colour; a missing colour falls back to the plain surface
    /// token (drawn, not hidden), and the camera is fitted.
    #[test]
    fn test_set_colored_mesh_colours_each_triangle() {
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        };
        let mut viewport = MeshViewport::new();
        viewport.set_colored_mesh(&mesh, &[[1.0, 0.0, 0.0]]);
        assert_eq!(viewport.triangle_count(), 2);
        assert_eq!(viewport.triangle_color(0), Some([1.0, 0.0, 0.0]));
        assert_eq!(
            viewport.triangle_color(1),
            Some(crate::theme::rgb_f32(crate::theme::DARK.mesh_surface))
        );
        assert_eq!(viewport.camera.pivot, [0.5, 0.5, 0.5]);
    }

    /// GEO-13: each outline segment in front of the camera is painted over the viewport.
    #[test]
    fn test_geo_13_outlines_are_painted_over_the_viewport() {
        let mut viewport = MeshViewport::new();
        let red = egui::Color32::RED;
        let outlines = meshing::zone_outline::box_outline([-0.5; 3], [0.5; 3])
            .into_iter()
            .map(|l| (l.iter().map(|p| p.map(|v| v as f32)).collect(), red))
            .collect();
        viewport.set_outlines(outlines);
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| viewport.ui(ui, None));
        });
        let segments = output
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == egui::epaint::ColorMode::Solid(red)))
            .count();
        assert_eq!(segments, 12, "a box draws its 12 edges");
    }
    /// UIX-30: the 3D view's canvas follows the theme — switching the visuals repaints it in the
    /// light theme's canvas colour and back, on the very next frame (well under 1 s).
    #[test]
    fn test_uix_30_canvas_follows_the_theme() {
        use crate::theme::{color32, egui_visuals, Mode};
        let mut viewport = MeshViewport::new();
        let ctx = egui::Context::default();
        let mut canvas_after = |mode: Mode| {
            ctx.set_visuals(egui_visuals(mode.tokens(), mode));
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| viewport.ui(ui, None));
            });
            let want = color32(mode.tokens().viewport_bg);
            output.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want && r.rect.width() > 100.0),
            )
        };
        assert!(canvas_after(Mode::Dark), "dark canvas painted");
        assert!(canvas_after(Mode::Light), "light canvas painted");
        assert!(canvas_after(Mode::Dark), "and back to dark");
        assert_ne!(
            crate::theme::DARK.viewport_bg,
            crate::theme::LIGHT.viewport_bg
        );
    }
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    /// A model of any size, framed by `fit_camera`, lies inside the depth range of the
    /// projection. A fixed far plane of 1000 units hid every model over about 400 units, so a
    /// part in millimetres showed an empty view.
    #[test]
    fn test_the_framed_model_is_inside_the_depth_range_at_any_size() {
        for size in [0.001_f32, 1.0, 100.0, 1000.0, 50_000.0, 1.0e6] {
            let mesh = TriangleMesh {
                vertices: vec![
                    [0.0, 0.0, 0.0],
                    [size, 0.0, 0.0],
                    [0.0, size / 10.0, 0.0],
                    [0.0, 0.0, size / 5.0],
                ],
                triangles: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]],
            };
            let mut view = MeshViewport::new();
            view.fit_camera(&mesh);
            let m = view.camera.view_proj(1.5);
            for v in &mesh.vertices {
                let clip = m * glam::Vec4::new(v[0], v[1], v[2], 1.0);
                let z = clip.z / clip.w;
                assert!(
                    (0.0..=1.0).contains(&z),
                    "a vertex of a {size}-unit model is outside the depth range (z = {z})"
                );
            }
        }
    }

    /// GEO-14: the viewport's shader, with the clip plane, is valid WGSL (a mistake there would
    /// only show when a GPU builds the pipeline).
    #[test]
    fn test_geo_14_the_viewport_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(SHADER_SOURCE).expect("the shader parses");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shader validates");
    }

    #[test]
    fn test_geo_14_clip_plane_cuts_one_side_and_off_cuts_nothing() {
        let up = Some(ClipPlane {
            axis: 1,
            offset: 2.0,
            flip: false,
        });
        assert!(ClipPlane::cuts(up, [0.0, 3.0, 0.0]));
        assert!(!ClipPlane::cuts(up, [0.0, 1.0, 0.0]));
        assert!(!ClipPlane::cuts(up, [9.0, 2.0, 9.0]), "on the plane stays");
        let down = Some(ClipPlane {
            axis: 1,
            offset: 2.0,
            flip: true,
        });
        assert!(ClipPlane::cuts(down, [0.0, 1.0, 0.0]));
        assert!(!ClipPlane::cuts(down, [0.0, 3.0, 0.0]));
        assert_eq!(ClipPlane::uniform(None), [0.0; 4]);
        assert!(!ClipPlane::cuts(None, [1e9, -1e9, 1e9]));
    }

    /// The uniform block is 80 bytes: the matrix, then the plane (std140 needs the vec4 on 16).
    #[test]
    fn test_geo_14_camera_uniform_layout_matches_the_shader() {
        assert_eq!(std::mem::size_of::<CameraUniform>(), 80);
    }
}
