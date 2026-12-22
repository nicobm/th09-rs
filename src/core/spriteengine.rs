//! ANM resource slots, script-array execution, 2D/3D sprite drawing,
//! primitives, captures and text-strip rendering (TH09 `SpriteEngine`).
//!
//! Platform-free: textures are created through [`Recorder`] resource
//! commands and geometry is emitted as draw commands. Resource bytes come
//! from an [`Archive`] supplied by the app layer.

use std::cell::RefCell;

use anyhow::{Result, bail};

use crate::core::sprite::{
    AnmLoaded, AnmSprite, Sprite, A, B, F_BLEND_MASK, F_DISABLE_ZWRITE, F_DRAW_ENABLED,
    F_FLAG17, F_VISIBLE, G, R,
};
use crate::core::stage::CameraState;
use crate::core::unsorted::fmath::sin_cos_f;
use crate::core::spriteengine::matrix::{ANM_VIEWPORTS, Mat4, Viewport, cross, project_vec3};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;
use crate::formats::anm;
use crate::formats::archive::Archive;
use crate::out::drawlist::{Blend, Recorder, SCREEN_W, TexId, TextCmd, Vertex};

pub const ANM_SLOT_COUNT: usize = 256;
pub const SURFACE_SLOT_COUNT: usize = 32;

/// D3D texture-format table index mapping (formats 1..=5 match THTX).
pub const ANM_TEXTURE_FORMATS: [u8; 6] = [0, 1, 2, 3, 4, 5];
pub const ANM_TEXTURE_BYTES_PER_PIXEL: [u8; 6] = [4, 4, 2, 2, 3, 2];

/// `AnmGetFormat`: with the 16-bit texture option forced, A8R8G8B8 and
/// unknown formats become A4R4G4B4 (5), and R8G8B8 becomes R5G6B5 (3).
pub fn anm_get_format(format: usize, force_16bit: bool) -> usize {
    if force_16bit {
        match format {
            0 | 1 => return 5,
            4 => return 3,
            _ => {}
        }
    }
    format
}

/// A D3D `VertexTex1DiffuseXyzrhw` / `VertexDiffuseXyzrhw`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnmVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: u32,
    pub u: f32,
    pub v: f32,
}

fn d3d_color_to_rgba(color: u32) -> [u8; 4] {
    let b = color.to_le_bytes();
    [b[2], b[1], b[0], b[3]]
}

fn bgra_to_rgba(c: [u8; 4]) -> [u8; 4] {
    [c[R], c[G], c[B], c[A]]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct DrawVertex {
    x: f32,
    y: f32,
    z: f32,
    rhw: f32,
    u: f32,
    v: f32,
    color: [u8; 4],
}

impl DrawVertex {
    fn from_anm(a: &AnmVertex) -> Self {
        Self {
            x: a.x,
            y: a.y,
            z: a.z,
            rhw: if a.rhw == 0.0 { 1.0 } else { a.rhw },
            u: a.u,
            v: a.v,
            color: d3d_color_to_rgba(a.diffuse),
        }
    }

    fn to_recorder(self) -> Vertex {
        Vertex::screen(self.x, self.y, self.z, [self.u, self.v], self.color)
    }
}

/// One loaded ANM slot: runtime sprites/scripts plus the texture created for
/// each entry (`None` only for entries whose resource failed to load).
pub struct AnmSlot {
    pub file: AnmLoaded,
    pub textures: Vec<Option<TexId>>,
}

/// One preloaded/LoadSurface image (screens, results).
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub tex: TexId,
    pub width: u32,
    pub height: u32,
}

/// The projection context aliased by `Supervisor.anmProjectionContext`: the
/// fields of the currently selected `SupervisorCtorArrayElement` camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnmProjectionContext {
    pub camera_position: Float3,
    pub camera_look_at_offset: Float3,
    pub camera_up: Float3,
    pub camera_forward: Float3,
    pub camera_right: Float3,
    pub camera_position_offset: Float3,
    pub field_of_view: f32,
    pub view_matrix: Mat4,
    pub projection_matrix: Mat4,
    pub viewport: Viewport,
    pub screen_shake: [f32; 2],
}

impl AnmProjectionContext {
    pub fn new(viewport: Viewport) -> Self {
        Self {
            camera_position: Float3::new(0.0, 0.0, 1000.0),
            camera_look_at_offset: Float3::default(),
            camera_up: Float3::new(0.0, 1.0, 0.0),
            camera_forward: Float3::default(),
            camera_right: Float3::default(),
            camera_position_offset: Float3::default(),
            field_of_view: std::f32::consts::FRAC_PI_6,
            view_matrix: Mat4::identity(),
            projection_matrix: Mat4::identity(),
            viewport,
            screen_shake: [0.0; 2],
        }
    }

    /// Copy the live gameplay `CameraState` into this camera record.
    pub fn set_camera(&mut self, camera: &CameraState) {
        self.camera_position = camera.position;
        self.camera_look_at_offset = camera.look_at_offset;
        self.camera_up = camera.up;
        self.camera_forward = camera.forward;
        self.camera_right = camera.right;
        self.camera_position_offset = camera.position_offset;
        self.field_of_view = camera.fov;
    }

    /// `SupervisorViewportView::ApplyScreenCamera`.
    pub fn apply_screen(&mut self) {
        let viewport_middle_width = self.viewport.width as f32 / 2.0;
        let viewport_middle_height = self.viewport.height as f32 / 2.0;
        let aspect_ratio = self.viewport.width as f32 / self.viewport.height as f32;
        let fov = std::f32::consts::PI / 10.0;
        let eye = Float3::new(
            viewport_middle_width,
            viewport_middle_height,
            viewport_middle_height / libm::tanf(fov / 2.0),
        );
        let at = Float3::new(viewport_middle_width, viewport_middle_height, 0.0);
        let up = Float3::new(0.0, -1.0, 0.0);
        self.view_matrix = Mat4::look_at_lh(eye, at, up);
        self.projection_matrix = Mat4::perspective_fov_lh(fov, aspect_ratio, 1.0, 10_000.0);
    }

    /// `SupervisorViewportView::ApplyGameplayViewport`.
    pub fn apply_gameplay(&mut self) {
        let look_at = self.camera_look_at_offset + self.camera_position;
        let eye = self.camera_position_offset + self.camera_position;
        self.view_matrix = Mat4::look_at_lh(eye, look_at, self.camera_up);
        let aspect = self.viewport.width as f32 / self.viewport.height as f32;
        self.projection_matrix =
            Mat4::perspective_fov_lh(self.field_of_view, aspect, 30.0, 1800.0);
        self.camera_right = cross(self.camera_look_at_offset, self.camera_up).normalize();
    }

    /// `D3DXVec3Project` with this context's viewport/view/projection.
    pub fn project(&self, world: Mat4, point: Float3) -> Float3 {
        project_vec3(
            point,
            &self.viewport,
            &self.projection_matrix,
            &self.view_matrix,
            &world,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaptureRequest {
    capture_index: i32,
    src_x: i32,
    src_y: i32,
    src_w: i32,
    src_h: i32,
    dst_x: i32,
    dst_y: i32,
    dst_w: i32,
    dst_h: i32,
}

#[derive(Clone, Debug)]
struct AnmDrawState {
    current_texture_factor: u32,
    current_texture: Option<TexId>,
    current_blend_mode: u8,
    current_color_op: u8,
    current_vertex_shader: u8,
    disable_z_write: u8,
    camera_mode: u8,
    current_sprite: Option<AnmSprite>,
    texture_matrix: Mat4,
    use_mix_color: u8,
    mix_color: [u8; 4],
    frame_shake: [f32; 2],
    sprites_to_draw: i32,
    batch: Vec<[DrawVertex; 4]>,
    batch_texture: Option<TexId>,
    batch_blend: Blend,
    batch_viewport: Option<crate::out::drawlist::Rect>,
    scripts_started_this_frame: u32,
    scripts_executed_this_frame: u32,
    render_state_changes_this_frame: u32,
    flushes_this_frame: u32,
    untextured_vector: [AnmVertex; 4],
    vertex_buffer_created: bool,
    render_quad: [DrawVertex; 4],
    cached_world_matrix: Mat4,
    pending_surface_capture: Option<CaptureRequest>,
    pending_texture_capture: Option<CaptureRequest>,
}

impl Default for AnmDrawState {
    fn default() -> Self {
        Self {
            current_texture_factor: 1,
            current_texture: None,
            current_blend_mode: 0,
            current_color_op: 0,
            current_vertex_shader: 0,
            disable_z_write: 0,
            camera_mode: 0xff,
            current_sprite: None,
            texture_matrix: Mat4::zero(),
            use_mix_color: 0,
            mix_color: [0; 4],
            frame_shake: [0.0; 2],
            sprites_to_draw: 0,
            batch: Vec::new(),
            batch_texture: None,
            batch_blend: Blend::Alpha,
            batch_viewport: None,
            scripts_started_this_frame: 0,
            scripts_executed_this_frame: 0,
            render_state_changes_this_frame: 0,
            flushes_this_frame: 0,
            untextured_vector: [AnmVertex::default(); 4],
            vertex_buffer_created: false,
            render_quad: [DrawVertex::default(); 4],
            cached_world_matrix: Mat4::zero(),
            pending_surface_capture: None,
            pending_texture_capture: None,
        }
    }
}

fn blend_from_mode(mode: u8) -> Blend {
    if mode == 1 {
        Blend::Add
    } else {
        Blend::Alpha
    }
}

fn mix_render_color(first: u8, second: u8) -> u8 {
    let color = u32::from(first) * u32::from(second) / 128;
    if color >= 256 {
        255
    } else {
        color as u8
    }
}

#[derive(Clone, Debug)]
struct AnmRuntime {
    draw: AnmDrawState,
    cameras: [AnmProjectionContext; 3],
    current_camera: usize,
}

impl Default for AnmRuntime {
    fn default() -> Self {
        Self {
            draw: AnmDrawState::default(),
            cameras: [
                AnmProjectionContext::new(ANM_VIEWPORTS[0]),
                AnmProjectionContext::new(ANM_VIEWPORTS[1]),
                AnmProjectionContext::new(ANM_VIEWPORTS[2]),
            ],
            current_camera: 2,
        }
    }
}

impl AnmRuntime {
    fn current_projection(&self) -> AnmProjectionContext {
        self.cameras
            .get(self.current_camera)
            .copied()
            .unwrap_or_else(|| AnmProjectionContext::new(ANM_VIEWPORTS[2]))
    }

    fn apply_screen_camera(&mut self, index: usize) -> bool {
        let Some(camera) = self.cameras.get_mut(index) else {
            return false;
        };
        camera.apply_screen();
        let shake = camera.screen_shake;
        self.current_camera = index;
        self.draw.frame_shake = shake;
        true
    }

    fn apply_gameplay_camera(&mut self, index: usize) -> bool {
        let Some(camera) = self.cameras.get_mut(index) else {
            return false;
        };
        camera.apply_gameplay();
        let shake = camera.screen_shake;
        self.current_camera = index;
        self.draw.frame_shake = shake;
        true
    }

    fn flush(&mut self, rec: &mut Recorder) {
        if self.draw.sprites_to_draw == 0 {
            return;
        }
        let batch = std::mem::take(&mut self.draw.batch);
        let texture = self.draw.batch_texture;
        let blend = self.draw.batch_blend;
        let test = rec.state.depth_test;
        // The native Supervisor flushes the buffer before changing the
        // viewport; a Rust `Recorder::set_viewport` may already have been
        // issued since the sprites were queued, so temporarily restore the
        // batch viewport for the draw commands and then restore the caller's.
        let current_viewport = rec.viewport();
        let batch_viewport = self.draw.batch_viewport.unwrap_or(current_viewport);
        let restore = batch_viewport != current_viewport;
        if restore {
            rec.set_viewport(batch_viewport);
        }
        for quad in batch {
            let tex = texture.unwrap_or(TexId::WHITE);
            let v = quad.map(DrawVertex::to_recorder);
            rec.draw_raw(Some(tex), blend, test, false, v);
        }
        if restore {
            rec.set_viewport(current_viewport);
        }
        self.draw.sprites_to_draw = 0;
        self.draw.batch_texture = None;
        self.draw.batch_viewport = None;
        self.draw.flushes_this_frame = self.draw.flushes_this_frame.wrapping_add(1);
    }

    fn add_sprite(&mut self, quad: [DrawVertex; 4], rec: &mut Recorder) {
        let viewport = rec.viewport();
        if self.draw.sprites_to_draw != 0 && self.draw.batch_viewport != Some(viewport) {
            self.flush(rec);
        }
        if self.draw.batch.is_empty() {
            self.draw.batch_texture = self.draw.current_texture;
            self.draw.batch_blend = blend_from_mode(self.draw.current_blend_mode);
            self.draw.batch_viewport = Some(viewport);
        }
        self.draw.batch.push(quad);
        self.draw.sprites_to_draw = self.draw.sprites_to_draw.wrapping_add(1);
    }

    fn vm_color_bgra(&self, vm: &Sprite) -> [u8; 4] {
        let mut color = if vm.flags & F_FLAG17 != 0 {
            vm.color2
        } else {
            vm.color1
        };
        if self.draw.use_mix_color != 0 {
            for (channel, mix) in color.iter_mut().zip(self.draw.mix_color.iter()) {
                *channel = mix_render_color(*channel, *mix);
            }
        }
        color
    }

    fn render_color_u32(&self, vm: &Sprite) -> u32 {
        u32::from_le_bytes(self.vm_color_bgra(vm))
    }

    fn set_render_state_for_vm(&mut self, vm: &Sprite, rec: &mut Recorder) {
        let blend = ((vm.flags & F_BLEND_MASK) >> 4) as u8;
        if self.draw.current_blend_mode != blend {
            self.flush(rec);
            self.draw.current_blend_mode = blend;
        }
        let disable = u8::from(vm.flags & F_DISABLE_ZWRITE != 0);
        if self.draw.disable_z_write != disable {
            self.draw.disable_z_write = disable;
        }
        self.draw.render_state_changes_this_frame = self
            .draw
            .render_state_changes_this_frame
            .wrapping_add(1);
    }

    fn set_render_state_for_vm3d(&mut self, vm: &Sprite, rec: &mut Recorder) {
        let blend = ((vm.flags & F_BLEND_MASK) >> 4) as u8;
        if self.draw.current_blend_mode != blend {
            self.flush(rec);
            self.draw.current_blend_mode = blend;
        }
        let color = self.render_color_u32(vm);
        if self.draw.current_texture_factor != color {
            self.flush(rec);
            self.draw.current_texture_factor = color;
        }
        let disable = u8::from(vm.flags & F_DISABLE_ZWRITE != 0);
        if self.draw.disable_z_write != disable {
            self.flush(rec);
            self.draw.disable_z_write = disable;
        }
        let camera_mode = ((vm.flags >> 15) & 1) as u8;
        if self.draw.camera_mode != camera_mode {
            self.flush(rec);
            self.draw.camera_mode = camera_mode;
            let index = self.current_camera;
            if camera_mode == 0 {
                self.apply_screen_camera(index);
            } else {
                self.apply_gameplay_camera(index);
            }
        }
        self.draw.render_state_changes_this_frame = self
            .draw
            .render_state_changes_this_frame
            .wrapping_add(1);
    }

    /// `SpriteEngine::DrawInner` / `DrawInnerFlippedX` operating on the global
    /// `g_AnmRenderQuad`-equivalent stored in `self.draw.render_quad`.
    fn draw_inner(
        &mut self,
        vm: &Sprite,
        tex: TexId,
        flags: u32,
        flipped_x: bool,
        rec: &mut Recorder,
    ) -> i32 {
        let shake = self.draw.frame_shake;
        for vertex in &mut self.draw.render_quad {
            vertex.x += shake[0];
            vertex.y += shake[1];
        }
        if flags & 1 != 0 {
            for vertex in &mut self.draw.render_quad {
                vertex.x = vertex.x.round_ties_even() - 0.5;
                vertex.y = vertex.y.round_ties_even() - 0.5;
            }
        }
        let Some(sprite) = vm.loaded_sprite else {
            return -1;
        };
        let u_start = sprite.uv[0] + vm.uv_scroll_pos.x;
        let u_end = sprite.uv[2] + vm.uv_scroll_pos.x;
        let v_start = sprite.uv[1] + vm.uv_scroll_pos.y;
        let v_end = sprite.uv[3] + vm.uv_scroll_pos.y;
        let (u_left, u_right) = if flipped_x {
            (u_end, u_start)
        } else {
            (u_start, u_end)
        };
        let uvs = [
            [u_left, v_start],
            [u_right, v_start],
            [u_left, v_end],
            [u_right, v_end],
        ];
        for (vertex, uv) in self.draw.render_quad.iter_mut().zip(uvs.iter()) {
            vertex.u = uv[0];
            vertex.v = uv[1];
            vertex.rhw = 1.0;
        }

        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        for vertex in &self.draw.render_quad {
            max_x = max_x.max(vertex.x);
            max_y = max_y.max(vertex.y);
            min_x = min_x.min(vertex.x);
            min_y = min_y.min(vertex.y);
        }
        let vp = rec.viewport();
        if max_x < vp.x || max_y < vp.y || min_x > vp.x + vp.w || min_y > vp.y + vp.h {
            return 0;
        }

        if self.draw.current_texture != Some(tex) {
            self.draw.current_texture = Some(tex);
            self.flush(rec);
        }
        if self.draw.current_vertex_shader != 1 {
            self.flush(rec);
            self.draw.current_vertex_shader = 1;
        }
        if flags & 2 == 0 {
            let color = bgra_to_rgba(self.vm_color_bgra(vm));
            for vertex in &mut self.draw.render_quad {
                vertex.color = color;
            }
        }
        let quad = self.draw.render_quad;
        self.set_render_state_for_vm(vm, rec);
        self.add_sprite(quad, rec);
        0
    }
}

pub struct SpriteEngine {
    slots: Vec<Option<AnmSlot>>,
    surfaces: [Option<Surface>; SURFACE_SLOT_COUNT],
    runtime: RefCell<Box<AnmRuntime>>,
}

impl Default for SpriteEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SpriteEngine {
    pub fn new() -> Self {
        let runtime = AnmRuntime::default();
        let mut manager = Self {
            slots: (0..ANM_SLOT_COUNT).map(|_| None).collect(),
            surfaces: [None; SURFACE_SLOT_COUNT],
            runtime: RefCell::new(Box::new(runtime)),
        };
        manager.configure_screen_viewport(2);
        manager
    }

    /// `ReadAnmEntries` + `LoadTextureData`: parse all chained entries,
    /// upload each THTX (or empty `@` render target / external image) and
    /// build the cumulative sprite/script tables with real surface sizes.
    pub fn load_anm(
        &mut self,
        slot: usize,
        path: &str,
        bytes: &[u8],
        archive: &Archive,
        rec: &mut Recorder,
    ) -> Result<()> {
        if slot >= self.slots.len() {
            bail!("ANM slot {slot} out of range");
        }
        let chunks = anm::parse(bytes).map_err(|e| anyhow::anyhow!("{path}: {e}"))?;
        let textures = anm::textures(bytes).map_err(|e| anyhow::anyhow!("{path}: {e}"))?;
        let mut tex_ids = Vec::with_capacity(chunks.len());
        let mut sizes = Vec::with_capacity(chunks.len());
        for (i, (chunk, tex)) in chunks.iter().zip(textures.iter()).enumerate() {
            match tex {
                Some(t) => {
                    let id = rec.create_anm_texture(path, i as u32, t.width, t.height, &t.rgba);
                    tex_ids.push(Some(id));
                    sizes.push((t.width, t.height));
                }
                None if chunk.name.starts_with('@') => {
                    let w = chunk.width.max(1);
                    let h = chunk.height.max(1);
                    let zeros = vec![0u8; (w as usize) * (h as usize) * 4];
                    let id = rec.create_anm_texture(path, i as u32, w, h, &zeros);
                    tex_ids.push(Some(id));
                    sizes.push((w, h));
                }
                None => {
                    let data = archive
                        .read(&chunk.name)
                        .map_err(|e| anyhow::anyhow!("{path}: external texture {}: {e}", chunk.name))?;
                    let id = rec.load_image(&chunk.name, &data)?;
                    let info = rec.texture(id);
                    tex_ids.push(Some(id));
                    sizes.push((info.width, info.height));
                }
            }
        }
        let file = AnmLoaded::from_chunks_with_texture_sizes(path, &chunks, &sizes);
        self.slots[slot] = Some(AnmSlot {
            file,
            textures: tex_ids,
        });
        Ok(())
    }

    /// `PreloadSurface`/`LoadSurface`: decode a standalone image into a
    /// surface slot (screens are 640×480 full-backbuffer copies).
    pub fn load_surface(&mut self, slot: usize, name: &str, bytes: &[u8], rec: &mut Recorder) -> Result<()> {
        if slot >= self.surfaces.len() {
            bail!("surface slot {slot} out of range");
        }
        let id = rec.load_image(name, bytes)?;
        let info = rec.texture(id);
        self.surfaces[slot] = Some(Surface {
            tex: id,
            width: info.width,
            height: info.height,
        });
        Ok(())
    }

    pub fn surface(&self, slot: usize) -> Option<Surface> {
        self.surfaces.get(slot).and_then(|s| *s)
    }

    /// `SpriteEngine::ReleaseAnm`: drop a loaded ANM slot.
    pub fn release_anm(&mut self, slot: usize) {
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = None;
        }
    }

    /// `SpriteEngine::ReleaseSurface`: drop a standalone image surface.
    pub fn release_surface(&mut self, slot: usize) {
        if let Some(entry) = self.surfaces.get_mut(slot) {
            *entry = None;
        }
    }

    /// `SpriteEngine::ReleaseSurfaces`: release every surface slot (device reset).
    pub fn release_surfaces(&mut self) {
        self.surfaces.fill(None);
    }

    /// `SpriteEngine::ServicePreloadedAnims`: the Rust loader is synchronous,
    /// so there are no pending postload/release-pending slots to service.
    pub fn service_preloaded_anims(&mut self) -> i32 {
        0
    }

    /// `CopySurfaceToBackbuffer`: copy `[left..width, top..height]` of a
    /// surface to `(x, y)` on the 640×480 frame.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_surface_to_backbuffer(
        &self,
        slot: usize,
        left: i32,
        top: i32,
        x: i32,
        y: i32,
        rec: &mut Recorder,
    ) {
        let Some(surface) = self.surface(slot) else {
            return;
        };
        let width = surface.width as i32 - left;
        let height = surface.height as i32 - top;
        self.copy_surface_to_backbuffer2(slot, x, y, left, top, width, height, rec);
    }

    /// `CopySurfaceToBackbuffer2`: copy the clipped source rectangle
    /// `(rect_left, rect_top, width, height)` of a surface to
    /// `(rect_x, rect_y)` on the 640×480 frame.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_surface_to_backbuffer2(
        &self,
        slot: usize,
        rect_x: i32,
        rect_y: i32,
        rect_left: i32,
        rect_top: i32,
        width: i32,
        height: i32,
        rec: &mut Recorder,
    ) {
        let Some(surface) = self.surface(slot) else {
            return;
        };
        let (sw, sh) = (surface.width as i32, surface.height as i32);
        if sw <= 0 || sh <= 0 || width <= 0 || height <= 0 {
            return;
        }
        let x0 = rect_left.max(0).min(sw);
        let y0 = rect_top.max(0).min(sh);
        let x1 = rect_left.saturating_add(width).max(0).min(sw);
        let y1 = rect_top.saturating_add(height).max(0).min(sh);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let dst_x = rect_x + (x0 - rect_left);
        let dst_y = rect_y + (y0 - rect_top);
        let dst_w = x1 - x0;
        let dst_h = y1 - y0;
        let u0 = x0 as f32 / surface.width as f32;
        let v0 = y0 as f32 / surface.height as f32;
        let u1 = x1 as f32 / surface.width as f32;
        let v1 = y1 as f32 / surface.height as f32;
        rec.sprite(
            surface.tex,
            Blend::Alpha,
            crate::out::drawlist::Rect::new(
                dst_x as f32,
                dst_y as f32,
                dst_w as f32,
                dst_h as f32,
            ),
            [u0, v0, u1, v1],
            [255; 4],
        );
    }

    /// `CopySurfaceToBackbuffer` at `(0, 0)` (whole surface; title screens).
    pub fn draw_surface(&self, slot: usize, rec: &mut Recorder) {
        self.copy_surface_to_backbuffer(slot, 0, 0, 0, 0, rec);
    }

    pub fn has_anm(&self, slot: usize) -> bool {
        self.slots.get(slot).is_some_and(Option::is_some)
    }

    pub fn set_sprite(&mut self, slot: usize, vm: &mut Sprite, index: i32) -> bool {
        let Some(anm_slot) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return false;
        };
        vm.bind_sprite_for(&anm_slot.file, slot as i16, index);
        true
    }

    /// `AnmLoaded::InitializeAndSetSprite`: reset the VM prefix and bind a sprite.
    pub fn initialize_and_set_sprite(
        &mut self,
        slot: usize,
        vm: &mut Sprite,
        sprite_index: i32,
    ) -> bool {
        vm.initialize();
        self.set_sprite(slot, vm, sprite_index)
    }

    pub fn sprite_has_texture(&self, vm: &Sprite) -> bool {
        let Some(slot) = self.vm_slot(vm) else { return false };
        let Some(loaded) = vm.loaded_sprite else { return false };
        slot.textures
            .get(loaded.tex_entry)
            .is_some_and(Option::is_some)
    }

    /// Texture bound to a VM's currently loaded sprite, for custom 3D/stage
    /// quad projection paths.
    pub fn vm_texture(&self, vm: &Sprite) -> Option<TexId> {
        self.texture_for_vm(vm)
    }

    pub fn execute_anm_idx_array(
        &mut self,
        slot: usize,
        vms: &mut [Sprite],
        first_script: usize,
        rng: &mut Rng,
    ) {
        let Some(anm_slot) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        let anm_idx = slot as i16;
        let script_count = anm_slot.file.scripts.len();
        let mut started = 0u32;
        for (i, vm) in vms.iter_mut().enumerate() {
            let script_index = first_script + i;
            vm.execute_anm_idx(
                &mut anm_slot.file,
                anm_idx,
                script_index,
                rng,
                1.0,
                0,
            );
            vm.base_sprite_index = vm.active_sprite_index;
            if script_index < script_count {
                started = started.wrapping_add(1);
            }
        }
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.scripts_started_this_frame = runtime
            .draw
            .scripts_started_this_frame
            .wrapping_add(started);
    }

    pub fn set_and_execute_script_idx(
        &mut self,
        slot: usize,
        vm: &mut Sprite,
        script_index: usize,
        rng: &mut Rng,
    ) -> bool {
        let Some(anm_slot) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return true;
        };
        let has_script = script_index < anm_slot.file.scripts.len();
        let ended = vm.set_and_execute_script_for(
            &mut anm_slot.file,
            slot as i16,
            script_index,
            rng,
            1.0,
            0,
        );
        if has_script {
            let mut runtime = self.runtime.borrow_mut();
            runtime.draw.scripts_started_this_frame = runtime
                .draw
                .scripts_started_this_frame
                .wrapping_add(1);
        }
        ended
    }

    pub fn set_interrupt_array(&self, vms: &mut [Sprite], id: i16) {
        for vm in vms {
            if self.sprite_has_texture(vm) {
                vm.pending_interrupt = id;
            }
        }
    }

    pub fn execute_script_array(&mut self, vms: &mut [Sprite], rng: &mut Rng) {
        for vm in vms {
            if vm.script_index >= 0 {
                self.execute_script(vm, rng);
            }
        }
    }

    pub fn execute_script(&mut self, vm: &mut Sprite, rng: &mut Rng) -> bool {
        self.execute_script_with_timing(vm, rng, 1.0, 0)
    }

    /// `SpriteEngine::ExecuteScript` with explicit Supervisor game speed and
    /// volatile flags. Returns true when the script has ended (native 1).
    pub fn execute_script_with_timing(
        &mut self,
        vm: &mut Sprite,
        rng: &mut Rng,
        game_speed: f32,
        volatile_flags: u32,
    ) -> bool {
        let Some(slot_idx) = self.vm_slot_index(vm) else {
            return true;
        };
        let Some(anm_slot) = self.slots.get_mut(slot_idx).and_then(Option::as_mut) else {
            return true;
        };
        let ended = vm.execute_script(&mut anm_slot.file, rng, game_speed, volatile_flags);
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.scripts_executed_this_frame = runtime
            .draw
            .scripts_executed_this_frame
            .wrapping_add(1);
        ended
    }

    /// Unit-test helper: install an in-memory runtime ANM slot without
    /// textures, mirroring a preloaded `etama.anm` script/sprite table.
    #[cfg(test)]
    pub(crate) fn install_test_file(&mut self, slot: usize, file: AnmLoaded) {
        let texture_count = file.sprites.iter().map(|s| s.tex_entry + 1).max().unwrap_or(0);
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = Some(AnmSlot {
                file,
                textures: vec![None; texture_count],
            });
        }
    }

    fn vm_slot_index(&self, vm: &Sprite) -> Option<usize> {
        let idx = usize::try_from(vm.anm_file_index).ok()?;
        self.slots.get(idx).and_then(Option::as_ref)?;
        Some(idx)
    }

    fn vm_slot(&self, vm: &Sprite) -> Option<&AnmSlot> {
        let idx = self.vm_slot_index(vm)?;
        self.slots.get(idx).and_then(Option::as_ref)
    }

    fn texture_for_vm(&self, vm: &Sprite) -> Option<TexId> {
        let slot = self.vm_slot(vm)?;
        let loaded = vm.loaded_sprite?;
        slot.textures.get(loaded.tex_entry).and_then(|t| *t)
    }

    fn can_draw_raw(vm: &Sprite) -> bool {
        vm.flags & F_VISIBLE != 0
            && vm.flags & F_DRAW_ENABLED != 0
            && vm.color1[A] != 0
            && vm.loaded_sprite.is_some()
    }

    fn can_draw_with_texture(&self, vm: &Sprite) -> Option<TexId> {
        if !Self::can_draw_raw(vm) {
            return None;
        }
        self.texture_for_vm(vm)
    }

    // --- projection / camera configuration ---

    pub fn configure_screen_viewport(&mut self, index: usize) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.apply_screen_camera(index);
    }

    pub fn configure_gameplay_viewport(&mut self, index: usize) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.apply_gameplay_camera(index);
    }

    pub fn apply_camera_mode0(&mut self) {
        let mut runtime = self.runtime.borrow_mut();
        let index = runtime.current_camera;
        runtime.apply_screen_camera(index);
    }

    pub fn apply_camera_mode1(&mut self) {
        let mut runtime = self.runtime.borrow_mut();
        let index = runtime.current_camera;
        runtime.apply_gameplay_camera(index);
    }

    pub fn current_projection(&self) -> AnmProjectionContext {
        self.runtime.borrow().current_projection()
    }

    pub fn camera_context(&self, index: usize) -> Option<AnmProjectionContext> {
        self.runtime.borrow().cameras.get(index).copied()
    }

    pub fn camera_context_mut(&mut self, index: usize) -> Option<AnmProjectionContext> {
        self.runtime.borrow().cameras.get(index).copied()
    }

    pub fn set_camera_source(&mut self, index: usize, camera: &CameraState) {
        if let Some(slot) = self.runtime.borrow_mut().cameras.get_mut(index) {
            slot.set_camera(camera);
        }
    }

    pub fn set_all_camera_sources(&mut self, camera: &CameraState) {
        let mut runtime = self.runtime.borrow_mut();
        for slot in &mut runtime.cameras {
            slot.set_camera(camera);
        }
    }

    pub fn set_screen_shake(&mut self, offset: [f32; 2]) {
        let mut runtime = self.runtime.borrow_mut();
        let index = runtime.current_camera;
        if let Some(camera) = runtime.cameras.get_mut(index) {
            camera.screen_shake = offset;
        }
        runtime.draw.frame_shake = offset;
    }

    pub fn set_frame_shake(&mut self, offset: [f32; 2]) {
        self.runtime.borrow_mut().draw.frame_shake = offset;
    }

    // --- render state / frame reset ---

    pub fn setup_vertex_buffer(&self) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.untextured_vector = [
            AnmVertex {
                x: -128.0,
                y: -128.0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0,
                u: 0.0,
                v: 0.0,
            },
            AnmVertex {
                x: 128.0,
                y: -128.0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0,
                u: 1.0,
                v: 0.0,
            },
            AnmVertex {
                x: -128.0,
                y: 128.0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0,
                u: 0.0,
                v: 1.0,
            },
            AnmVertex {
                x: 128.0,
                y: 128.0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0,
                u: 1.0,
                v: 1.0,
            },
        ];
        runtime.draw.vertex_buffer_created = true;
    }

    pub fn release_vertex_buffer(&self) {
        self.runtime.borrow_mut().draw.vertex_buffer_created = false;
    }

    pub fn untextured_vertices(&self) -> [AnmVertex; 4] {
        self.runtime.borrow().draw.untextured_vector
    }

    pub fn vertex_buffer_created(&self) -> bool {
        self.runtime.borrow().draw.vertex_buffer_created
    }

    pub fn clear_blend_mode(&self) {
        self.runtime.borrow_mut().draw.current_blend_mode = 3;
    }

    pub fn clear_color_op(&self) {
        self.runtime.borrow_mut().draw.current_color_op = 0xff;
    }

    pub fn clear_texture(&self) {
        self.runtime.borrow_mut().draw.current_texture = None;
    }

    pub fn clear_sprite(&self) {
        self.runtime.borrow_mut().draw.current_sprite = None;
    }

    pub fn clear_vertex_shader(&self) {
        self.runtime.borrow_mut().draw.current_vertex_shader = 0xff;
    }

    pub fn clear_z_write(&self) {
        self.runtime.borrow_mut().draw.disable_z_write = 0xff;
    }

    pub fn set_camera_mode(&self, mode: i32) {
        self.runtime.borrow_mut().draw.camera_mode = mode as u8;
    }

    pub fn set_mix_color_default(&self) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.use_mix_color = 0;
        runtime.draw.mix_color = [0x80; 4];
    }

    pub fn set_mix_color(&self, color: u32) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.use_mix_color = 1;
        runtime.draw.mix_color = color.to_le_bytes();
    }

    pub fn clear_camera_settings(&self) {
        self.runtime.borrow_mut().draw.camera_mode = 0xff;
    }

    pub fn reset_frame_debug_info(&self) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.draw.scripts_executed_this_frame = 0;
        runtime.draw.render_state_changes_this_frame = 0;
        runtime.draw.scripts_started_this_frame = 0;
        runtime.draw.flushes_this_frame = 0;
    }

    pub fn reset_for_supervisor_frame(&self) {
        self.clear_vertex_shader();
        self.clear_sprite();
        self.clear_texture();
        self.clear_color_op();
        self.clear_blend_mode();
        self.clear_z_write();
        self.reset_frame_debug_info();
        self.clear_camera_settings();
        self.set_mix_color_default();
        self.runtime.borrow_mut().draw.frame_shake = [0.0; 2];
    }

    pub fn flush_vertex_buffer(&self, rec: &mut Recorder) {
        self.runtime.borrow_mut().flush(rec);
    }

    pub fn render_state_snapshot(&self) -> (Option<TexId>, u8, u8, u8, u8) {
        let runtime = self.runtime.borrow();
        (
            runtime.draw.current_texture,
            runtime.draw.current_blend_mode,
            runtime.draw.current_vertex_shader,
            runtime.draw.disable_z_write,
            runtime.draw.camera_mode,
        )
    }

    pub fn sprites_to_draw(&self) -> i32 {
        self.runtime.borrow().draw.sprites_to_draw
    }

    pub fn render_counter(&self) -> (u32, u32, u32, u32) {
        let runtime = self.runtime.borrow();
        (
            runtime.draw.scripts_started_this_frame,
            runtime.draw.scripts_executed_this_frame,
            runtime.draw.render_state_changes_this_frame,
            runtime.draw.flushes_this_frame,
        )
    }

    pub fn mix_color_state(&self) -> (bool, [u8; 4]) {
        let runtime = self.runtime.borrow();
        (runtime.draw.use_mix_color != 0, runtime.draw.mix_color)
    }

    pub fn render_quad_xyz(&self) -> [[f32; 3]; 4] {
        let runtime = self.runtime.borrow();
        std::array::from_fn(|i| {
            let q = runtime.draw.render_quad[i];
            [q.x, q.y, q.z]
        })
    }

    pub fn render_quad_uv(&self) -> [[f32; 2]; 4] {
        let runtime = self.runtime.borrow();
        std::array::from_fn(|i| {
            let q = runtime.draw.render_quad[i];
            [q.u, q.v]
        })
    }

    pub fn cached_world_matrix(&self) -> Mat4 {
        self.runtime.borrow().draw.cached_world_matrix
    }

    // --- drawing ---

    /// `SpriteEngine::TranslateRotation`.
    #[allow(clippy::too_many_arguments)]
    pub fn translate_rotation(
        &self,
        vertex: &mut AnmVertex,
        x: f32,
        y: f32,
        sine: f32,
        cosine: f32,
        x_offset: f32,
        y_offset: f32,
    ) {
        vertex.x = x * cosine - y * sine + x_offset;
        vertex.y = x * sine + y * cosine + y_offset;
    }

    fn rotated_quad(
        vm: &Sprite,
        half_width: f32,
        half_height: f32,
        sine: f32,
        cosine: f32,
        anchor_x: bool,
        anchor_y: bool,
    ) -> [[f32; 2]; 4] {
        let x_offset = vm.pos.x;
        let y_offset = vm.pos.y;
        let point = |x: f32, y: f32| -> [f32; 2] {
            let mut px = x * cosine - y * sine + x_offset;
            let mut py = x * sine + y * cosine + y_offset;
            if anchor_x {
                px += half_width;
            }
            if anchor_y {
                py += half_height;
            }
            [px, py]
        };
        [
            point(-half_width, -half_height),
            point(half_width, -half_height),
            point(-half_width, half_height),
            point(half_width, half_height),
        ]
    }

    fn set_render_quad_geometry(&self, corners: [[f32; 3]; 4]) {
        let mut runtime = self.runtime.borrow_mut();
        for (q, p) in runtime.draw.render_quad.iter_mut().zip(corners.iter()) {
            q.x = p[0];
            q.y = p[1];
            q.z = p[2];
        }
    }

    /// `SpriteEngine::DrawNoRotation` (frndint + half-pixel offset, axis-aligned).
    pub fn draw_no_rotation(&self, vm: &Sprite, rec: &mut Recorder) {
        let Some(tex) = self.can_draw_with_texture(vm) else {
            return;
        };
        let half_w = (vm.sprite_size.x * vm.scale.x) / 2.0;
        let half_h = (vm.sprite_size.y * vm.scale.y) / 2.0;
        let (x0, x1) = if vm.flags & (1 << 11) == 0 {
            (vm.pos.x - half_w, vm.pos.x + half_w)
        } else {
            (vm.pos.x, vm.pos.x + half_w + half_w)
        };
        let (y0, y1) = if vm.flags & (1 << 12) == 0 {
            (vm.pos.y - half_h, vm.pos.y + half_h)
        } else {
            (vm.pos.y, vm.pos.y + half_h + half_h)
        };
        let z = vm.pos.z;
        self.set_render_quad_geometry([[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]]);
        self.runtime
            .borrow_mut()
            .draw_inner(vm, tex, 1, false, rec);
    }

    /// `SpriteEngine::DrawNoRotationFlippedX`: axis-aligned sprite with reversed
    /// horizontal UVs (used by the right-side portrait copies).
    pub fn draw_no_rotation_flipped_x(&self, vm: &Sprite, rec: &mut Recorder) {
        let Some(tex) = self.can_draw_with_texture(vm) else {
            return;
        };
        let half_w = (vm.sprite_size.x * vm.scale.x) / 2.0;
        let half_h = (vm.sprite_size.y * vm.scale.y) / 2.0;
        let (x0, x1) = if vm.flags & (1 << 11) == 0 {
            (vm.pos.x - half_w, vm.pos.x + half_w)
        } else {
            (vm.pos.x, vm.pos.x + half_w + half_w)
        };
        let (y0, y1) = if vm.flags & (1 << 12) == 0 {
            (vm.pos.y - half_h, vm.pos.y + half_h)
        } else {
            (vm.pos.y, vm.pos.y + half_h + half_h)
        };
        let z = vm.pos.z;
        self.set_render_quad_geometry([[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]]);
        self.runtime
            .borrow_mut()
            .draw_inner(vm, tex, 1, true, rec);
    }

    /// `SpriteEngine::DrawNoRotationNoRound`: axis-aligned without rounding.
    pub fn draw_no_rotation_no_round(&self, vm: &Sprite, rec: &mut Recorder) {
        let Some(tex) = self.can_draw_with_texture(vm) else {
            return;
        };
        let half_w = (vm.sprite_size.x * vm.scale.x) / 2.0;
        let half_h = (vm.sprite_size.y * vm.scale.y) / 2.0;
        let (x0, x1) = if vm.flags & (1 << 11) == 0 {
            (vm.pos.x - half_w, vm.pos.x + half_w)
        } else {
            (vm.pos.x, vm.pos.x + half_w + half_w)
        };
        let (y0, y1) = if vm.flags & (1 << 12) == 0 {
            (vm.pos.y - half_h, vm.pos.y + half_h)
        } else {
            (vm.pos.y, vm.pos.y + half_h + half_h)
        };
        let z = vm.pos.z;
        self.set_render_quad_geometry([[x0, y0, z], [x1, y0, z], [x0, y1, z], [x1, y1, z]]);
        self.runtime
            .borrow_mut()
            .draw_inner(vm, tex, 0, false, rec);
    }

    /// `SpriteEngine::Draw2D`: rotation around Z with top-left anchor offset.
    pub fn draw_2d(&self, vm: &Sprite, rec: &mut Recorder) {
        if vm.rotation.z == 0.0 {
            self.draw_no_rotation(vm, rec);
            return;
        }
        let Some(tex) = self.can_draw_with_texture(vm) else {
            return;
        };
        let (sin, cos) = sin_cos_f(vm.rotation.z);
        let half_w = vm.sprite_size.x * vm.scale.x * 0.5;
        let half_h = vm.sprite_size.y * vm.scale.y * 0.5;
        let corners = Self::rotated_quad(
            vm,
            half_w,
            half_h,
            sin,
            cos,
            vm.flags & (1 << 11) != 0,
            vm.flags & (1 << 12) != 0,
        );
        let z = vm.pos.z;
        let corners = corners.map(|[x, y]| [x, y, z]);
        self.set_render_quad_geometry(corners);
        self.runtime.borrow_mut().draw_inner(vm, tex, 0, false, rec);
    }

    /// `SpriteEngine::Draw2DRotatedOrAxisAligned`: rotated path or axis-aligned
    /// path without rounding; the axis-aligned branch preserves the previous
    /// global quad z values.
    pub fn draw_2d_rotated_or_axis_aligned(&self, vm: &Sprite, rec: &mut Recorder) {
        let Some(tex) = self.can_draw_with_texture(vm) else {
            return;
        };
        if vm.rotation.z == 0.0 {
            let half_w = (vm.sprite_size.x * vm.scale.x) / 2.0;
            let half_h = (vm.sprite_size.y * vm.scale.y) / 2.0;
            let (x0, x1) = if vm.flags & (1 << 11) == 0 {
                (vm.pos.x - half_w, vm.pos.x + half_w)
            } else {
                (vm.pos.x, vm.pos.x + half_w + half_w)
            };
            let (y0, y1) = if vm.flags & (1 << 12) == 0 {
                (vm.pos.y - half_h, vm.pos.y + half_h)
            } else {
                (vm.pos.y, vm.pos.y + half_h + half_h)
            };
            let mut runtime = self.runtime.borrow_mut();
            runtime.draw.render_quad[0].x = x0;
            runtime.draw.render_quad[0].y = y0;
            runtime.draw.render_quad[2].x = x0;
            runtime.draw.render_quad[2].y = y1;
            runtime.draw.render_quad[3].x = x1;
            runtime.draw.render_quad[3].y = y1;
            runtime.draw.render_quad[1].x = x1;
            runtime.draw.render_quad[1].y = y0;
            runtime.draw_inner(vm, tex, 0, false, rec);
        } else {
            let (sin, cos) = sin_cos_f(vm.rotation.z);
            let half_w = vm.sprite_size.x * vm.scale.x * 0.5;
            let half_h = (vm.sprite_size.y * vm.scale.y) / 2.0;
            let corners = Self::rotated_quad(
                vm,
                half_w,
                half_h,
                sin,
                cos,
                vm.flags & (1 << 11) != 0,
                vm.flags & (1 << 12) != 0,
            );
            let z = vm.pos.z;
            let corners = corners.map(|[x, y]| [x, y, z]);
            self.set_render_quad_geometry(corners);
            self.runtime.borrow_mut().draw_inner(vm, tex, 0, false, rec);
        }
    }

    /// `SpriteEngine::Draw2DAndFlush`.
    pub fn draw_2d_and_flush(&self, vm: &Sprite, rec: &mut Recorder) {
        self.draw_2d(vm, rec);
        self.flush_vertex_buffer(rec);
    }

    /// Draw like `TitleDrawCallback`: add `pos2`, choose rotated/unrotated
    /// path by `rotation.z`, restore `pos`.
    pub fn draw_vm_with_offset(&self, vm: &mut Sprite, rec: &mut Recorder) {
        if !self.sprite_has_texture(vm) {
            return;
        }
        let saved = vm.pos;
        vm.pos += vm.pos2;
        if vm.rotation.z != 0.0 {
            self.draw_2d(vm, rec);
        } else {
            self.draw_no_rotation(vm, rec);
        }
        vm.pos = saved;
    }

    /// `SpriteEngine::Project3DQuad`.
    pub fn project_3d_quad(&self, vm: &mut Sprite) {
        vm.update_3d_matrix();
        let world = vm.world_matrix([0.0, 0.0]);
        let mut runtime = self.runtime.borrow_mut();
        let context = runtime.current_projection();
        let source = runtime.draw.untextured_vector;
        for (q, v) in runtime.draw.render_quad.iter_mut().zip(source.iter()) {
            let projected = context.project(world, Float3::new(v.x, v.y, v.z));
            q.x = projected.x;
            q.y = projected.y;
            q.z = projected.z;
        }
        runtime.draw.cached_world_matrix = world;
    }

    /// `SpriteEngine::ProjectCameraFacingQuad` (the inlined helper).
    pub fn project_camera_facing_quad(&self, vm: &Sprite) -> i32 {
        let (sin, cos) = sin_cos_f(vm.rotation.z);
        let mut world = Mat4::identity();
        world.m[3][0] = vm.pos.x;
        world.m[3][1] = vm.pos.y;
        world.m[3][2] = vm.pos.z;
        let mut runtime = self.runtime.borrow_mut();
        let context = runtime.current_projection();
        let projected_position = context.project(world, Float3::default());
        if projected_position.z < 0.0 || projected_position.z > 1.0 {
            return -1;
        }
        let reference = context.project(world, context.camera_right);
        let delta = reference - projected_position;
        let x_offset = delta.length() * 0.5;
        let half_width = x_offset * vm.sprite_size.x * vm.scale.x;
        let half_height = x_offset * vm.sprite_size.y * vm.scale.y;
        let x_offset = projected_position.x;
        let y_offset = projected_position.y;
        let corners = Self::rotated_quad(
            vm,
            half_width,
            half_height,
            sin,
            cos,
            false,
            false,
        );
        let _ = (x_offset, y_offset);
        let anchor_x = vm.flags & (1 << 11) != 0;
        let anchor_y = vm.flags & (1 << 12) != 0;
        for (q, corner) in runtime.draw.render_quad.iter_mut().zip(corners.iter()) {
            let mut x = x_offset + (corner[0] - vm.pos.x);
            let mut y = y_offset + (corner[1] - vm.pos.y);
            if anchor_x {
                x += half_width;
            }
            if anchor_y {
                y += half_height;
            }
            q.x = x;
            q.y = y;
            q.z = projected_position.z;
        }
        0
    }

    /// `SpriteEngine::DrawCameraFacingQuad`.
    pub fn draw_camera_facing_quad(&self, vm: &Sprite, rec: &mut Recorder) -> i32 {
        if !Self::can_draw_raw(vm) {
            return -1;
        }
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        if !Self::can_draw_raw(vm) || vm.color1[A] == 0 {
            return -1;
        }
        if self.project_camera_facing_quad(vm) != 0 {
            return -1;
        }
        self.runtime.borrow_mut().draw_inner(vm, tex, 0, false, rec)
    }

    /// `SpriteEngine::DrawProjected3DQuad`.
    pub fn draw_projected_3d_quad(&self, vm: &mut Sprite, rec: &mut Recorder) -> i32 {
        if !Self::can_draw_raw(vm) {
            return -1;
        }
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        self.project_3d_quad(vm);
        self.runtime.borrow_mut().draw_inner(vm, tex, 0, false, rec)
    }

    /// `SpriteEngine::Draw3D`.
    pub fn draw_3d(&self, vm: &mut Sprite, rec: &mut Recorder) -> i32 {
        if !Self::can_draw_raw(vm) {
            return -1;
        }
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        let Some(sprite) = vm.loaded_sprite else {
            return -1;
        };
        {
            let mut runtime = self.runtime.borrow_mut();
            if runtime.draw.sprites_to_draw != 0 {
                runtime.flush(rec);
            }
        }
        vm.update_3d_matrix();
        let mut runtime = self.runtime.borrow_mut();
        let shake = runtime.draw.frame_shake;
        let world = vm.world_matrix(shake);
        runtime.set_render_state_for_vm3d(vm, rec);
        let context = runtime.current_projection();
        if runtime.draw.current_sprite != Some(sprite)
            || vm.uv_scroll_pos.x != 0.0
            || vm.uv_scroll_pos.x != 0.0
        {
            runtime.draw.current_sprite = Some(sprite);
            let mut texture_matrix = *vm.matrix3;
            texture_matrix.m[2][0] = sprite.uv[0] + vm.uv_scroll_pos.x;
            texture_matrix.m[2][1] = sprite.uv[1] + vm.uv_scroll_pos.y;
            runtime.draw.texture_matrix = texture_matrix;
        }
        if runtime.draw.current_texture != Some(tex) {
            runtime.draw.current_texture = Some(tex);
        }
        if runtime.draw.current_vertex_shader != 2 {
            runtime.draw.current_vertex_shader = 2;
        }
        let texture_matrix = runtime.draw.texture_matrix;
        let factor = runtime.render_color_u32(vm);
        let color = d3d_color_to_rgba(factor);
        let blend = blend_from_mode(runtime.draw.current_blend_mode);
        let write = runtime.draw.disable_z_write == 0;
        let source = runtime.draw.untextured_vector;
        let mut vertices = [Vertex::screen(0.0, 0.0, 0.0, [0.0, 0.0], color); 4];
        for (i, source_vertex) in source.iter().enumerate() {
            let point = Float3::new(source_vertex.x, source_vertex.y, source_vertex.z);
            let projected = context.project(world, point);
            let u = source_vertex.u * texture_matrix.m[0][0]
                + source_vertex.v * texture_matrix.m[1][0]
                + texture_matrix.m[2][0];
            let v = source_vertex.u * texture_matrix.m[0][1]
                + source_vertex.v * texture_matrix.m[1][1]
                + texture_matrix.m[2][1];
            vertices[i] = Vertex::screen(projected.x, projected.y, projected.z, [u, v], color);
        }
        let test = rec.state.depth_test;
        rec.draw_raw(Some(tex), blend, test, write, vertices);
        0
    }

    /// `SpriteEngine::DrawPlayerBullet`: dispatch on the VM's draw-mode field.
    pub fn draw_player_bullet(&self, vm: &mut Sprite, rec: &mut Recorder) {
        match vm.player_bullet_hit_animation_type {
            0 => self.draw_no_rotation(vm, rec),
            1 => self.draw_no_rotation_no_round(vm, rec),
            2 => self.draw_2d(vm, rec),
            3 => self.draw_2d_rotated_or_axis_aligned(vm, rec),
            4 => {
                let _ = self.draw_camera_facing_quad(vm, rec);
            }
            5 => {
                let _ = self.draw_projected_3d_quad(vm, rec);
            }
            _ => {}
        }
    }

    // --- primitives ---

    fn strip_quads(vertices: &[AnmVertex]) -> Vec<[DrawVertex; 4]> {
        let mut out = Vec::new();
        if vertices.len() < 3 {
            return out;
        }
        let mut index = 0usize;
        while index + 3 < vertices.len() {
            out.push([
                DrawVertex::from_anm(&vertices[index]),
                DrawVertex::from_anm(&vertices[index + 1]),
                DrawVertex::from_anm(&vertices[index + 2]),
                DrawVertex::from_anm(&vertices[index + 3]),
            ]);
            index += 2;
        }
        if index + 2 < vertices.len() {
            let last = DrawVertex::from_anm(&vertices[index + 2]);
            out.push([
                DrawVertex::from_anm(&vertices[index]),
                DrawVertex::from_anm(&vertices[index + 1]),
                last,
                last,
            ]);
        }
        out
    }

    fn textured_fan_triangles(vertices: &[AnmVertex]) -> Vec<[DrawVertex; 4]> {
        let mut out = Vec::new();
        if vertices.len() < 3 {
            return out;
        }
        let center = DrawVertex::from_anm(&vertices[0]);
        for pair in vertices[1..].windows(2) {
            let b = DrawVertex::from_anm(&pair[0]);
            let c = DrawVertex::from_anm(&pair[1]);
            out.push([center, b, c, c]);
        }
        out
    }

    /// `SpriteEngine::DrawVertices`: draw a pre-transformed triangle strip.
    pub fn draw_vertices(
        &self,
        vm: &Sprite,
        vertices: &[AnmVertex],
        rec: &mut Recorder,
    ) -> i32 {
        if !Self::can_draw_raw(vm) {
            return -1;
        }
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.sprites_to_draw != 0 {
            runtime.flush(rec);
        }
        if runtime.draw.current_texture != Some(tex) {
            runtime.draw.current_texture = Some(tex);
        }
        if runtime.draw.current_vertex_shader != 3 {
            runtime.draw.current_vertex_shader = 3;
        }
        runtime.set_render_state_for_vm(vm, rec);
        let blend = blend_from_mode(runtime.draw.current_blend_mode);
        let write = runtime.draw.disable_z_write == 0;
        let test = rec.state.depth_test;
        for quad in Self::strip_quads(vertices) {
            rec.draw_raw(
                Some(tex),
                blend,
                test,
                write,
                quad.map(DrawVertex::to_recorder),
            );
        }
        0
    }

    /// `SpriteEngine::QueueSpriteQuad`: append four textured screen vertices to
    /// the sprite batching buffer.
    pub fn queue_sprite_quad(
        &self,
        vm: &Sprite,
        vertices: &[AnmVertex; 4],
        rec: &mut Recorder,
    ) -> i32 {
        if !Self::can_draw_raw(vm) {
            return -1;
        }
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.current_texture != Some(tex) {
            runtime.draw.current_texture = Some(tex);
            runtime.flush(rec);
        }
        if runtime.draw.current_vertex_shader != 1 {
            runtime.flush(rec);
            runtime.draw.current_vertex_shader = 1;
        }
        runtime.set_render_state_for_vm(vm, rec);
        let quad = vertices.map(|v| DrawVertex::from_anm(&v));
        runtime.add_sprite(quad, rec);
        0
    }

    /// `SpriteEngine::DrawTriangleStrip` (untextured diffuse strip).
    pub fn draw_triangle_strip(
        &self,
        vm: &Sprite,
        vertices: &[AnmVertex],
        rec: &mut Recorder,
    ) -> i32 {
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.sprites_to_draw != 0 {
            runtime.flush(rec);
        }
        if runtime.draw.current_vertex_shader != 4 {
            runtime.draw.current_vertex_shader = 4;
        }
        runtime.set_render_state_for_vm(vm, rec);
        let blend = blend_from_mode(runtime.draw.current_blend_mode);
        let test = rec.state.depth_test;
        for quad in Self::strip_quads(vertices) {
            rec.draw_raw(
                Some(TexId::WHITE),
                blend,
                test,
                false,
                quad.map(DrawVertex::to_recorder),
            );
        }
        runtime.draw.current_vertex_shader = 0xff;
        runtime.draw.current_color_op = 0xff;
        runtime.draw.current_blend_mode = 3;
        runtime.draw.disable_z_write = 0xff;
        0
    }

    /// `SpriteEngine::DrawTriangleFan` (untextured diffuse fan).
    pub fn draw_triangle_fan(
        &self,
        vm: &Sprite,
        vertices: &[AnmVertex],
        rec: &mut Recorder,
    ) -> i32 {
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.sprites_to_draw != 0 {
            runtime.flush(rec);
        }
        if runtime.draw.current_vertex_shader != 4 {
            runtime.draw.current_vertex_shader = 4;
        }
        runtime.set_render_state_for_vm(vm, rec);
        let blend = blend_from_mode(runtime.draw.current_blend_mode);
        let converted: Vec<Vertex> = vertices
            .iter()
            .map(|v| DrawVertex::from_anm(v).to_recorder())
            .collect();
        rec.fan(blend, &converted);
        runtime.draw.current_vertex_shader = 0xff;
        runtime.draw.current_color_op = 0xff;
        runtime.draw.current_blend_mode = 3;
        runtime.draw.disable_z_write = 0xff;
        0
    }

    /// `SpriteEngine::DrawTexturedTriangleFan`.
    pub fn draw_textured_triangle_fan(
        &self,
        vm: &Sprite,
        vertices: &[AnmVertex],
        rec: &mut Recorder,
    ) -> i32 {
        let Some(tex) = self.texture_for_vm(vm) else {
            return -1;
        };
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.sprites_to_draw != 0 {
            runtime.flush(rec);
        }
        if runtime.draw.current_vertex_shader != 3 {
            runtime.draw.current_vertex_shader = 3;
        }
        runtime.set_render_state_for_vm(vm, rec);
        if runtime.draw.current_texture != Some(tex) {
            runtime.draw.current_texture = Some(tex);
        }
        let blend = blend_from_mode(runtime.draw.current_blend_mode);
        let test = rec.state.depth_test;
        for quad in Self::textured_fan_triangles(vertices) {
            rec.draw_raw(
                Some(tex),
                blend,
                test,
                false,
                quad.map(DrawVertex::to_recorder),
            );
        }
        0
    }

    /// `SpriteEngine::InitializeHorizontalTextureStrip`.
    pub fn initialize_horizontal_texture_strip(
        &self,
        vm: &Sprite,
        vertices: &mut [AnmVertex],
        vertex_count: i32,
    ) -> i32 {
        if vertex_count < 3 {
            return -1;
        }
        let Some(sprite) = vm.loaded_sprite else {
            return -1;
        };
        let x = sprite.uv[2] + vm.uv_scroll_pos.x;
        let x_span = sprite.uv[2] - sprite.uv[0];
        let y = sprite.uv[1] + vm.uv_scroll_pos.y;
        let half_count = (vertex_count + 1) / 2;
        if half_count <= 1 {
            return -1;
        }
        let step = x_span / (half_count - 1) as f32;
        let diffuse = u32::from_le_bytes(vm.color1);
        let count = (vertex_count as usize).min(vertices.len());
        let mut current_x = x;
        let mut index = 0usize;
        while index < count {
            let vertex = &mut vertices[index];
            vertex.u = current_x;
            vertex.v = y;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
            index += 2;
            current_x -= step;
        }
        let y = sprite.uv[3] + vm.uv_scroll_pos.y;
        let mut current_x = x;
        let mut index = 1usize;
        while index < count {
            let vertex = &mut vertices[index];
            vertex.u = current_x;
            vertex.v = y;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
            index += 2;
            current_x -= step;
        }
        0
    }

    /// `SpriteEngine::InitializeVerticalTextureStrip`.
    pub fn initialize_vertical_texture_strip(
        &self,
        vm: &Sprite,
        vertices: &mut [AnmVertex],
        vertex_count: i32,
    ) -> i32 {
        if vertex_count < 3 {
            return -1;
        }
        let Some(sprite) = vm.loaded_sprite else {
            return -1;
        };
        let y = sprite.uv[3] + vm.uv_scroll_pos.y;
        let y_span = sprite.uv[3] - sprite.uv[1];
        let x = sprite.uv[0] + vm.uv_scroll_pos.x;
        let half_count = (vertex_count + 1) / 2;
        if half_count <= 1 {
            return -1;
        }
        let step = y_span / (half_count - 1) as f32;
        let diffuse = u32::from_le_bytes(vm.color1);
        let count = (vertex_count as usize).min(vertices.len());
        let mut current_y = y;
        let mut index = 0usize;
        while index < count {
            let vertex = &mut vertices[index];
            vertex.v = current_y;
            vertex.u = x;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
            index += 2;
            current_y -= step;
        }
        let x = sprite.uv[2] + vm.uv_scroll_pos.x;
        let mut current_y = y;
        let mut index = 1usize;
        while index < count {
            let vertex = &mut vertices[index];
            vertex.v = current_y;
            vertex.u = x;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
            index += 2;
            current_y -= step;
        }
        0
    }

    // --- captures ---

    #[allow(clippy::too_many_arguments)]
    pub fn queue_capture_request(
        &self,
        capture_index: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
    ) -> i32 {
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.pending_surface_capture.is_some() {
            return -1;
        }
        runtime.draw.pending_surface_capture = Some(CaptureRequest {
            capture_index,
            src_x,
            src_y,
            src_w,
            src_h,
            dst_x,
            dst_y,
            dst_w,
            dst_h,
        });
        0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn queue_texture_capture_request(
        &self,
        capture_index: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
    ) -> i32 {
        let mut runtime = self.runtime.borrow_mut();
        if runtime.draw.pending_texture_capture.is_some() {
            return -1;
        }
        runtime.draw.pending_texture_capture = Some(CaptureRequest {
            capture_index,
            src_x,
            src_y,
            src_w,
            src_h,
            dst_x,
            dst_y,
            dst_w,
            dst_h,
        });
        0
    }

    pub fn service_capture_requests(&mut self, rec: &mut Recorder) {
        let (texture, surface) = {
            let mut runtime = self.runtime.borrow_mut();
            (
                runtime.draw.pending_texture_capture.take(),
                runtime.draw.pending_surface_capture.take(),
            )
        };
        if let Some(request) = texture {
            self.capture_to_texture(
                request.capture_index,
                request.src_x,
                request.src_y,
                request.src_w,
                request.src_h,
                request.dst_x,
                request.dst_y,
                request.dst_w,
                request.dst_h,
                rec,
            );
        }
        if let Some(request) = surface {
            self.capture_to_surface(
                request.capture_index,
                request.src_x,
                request.src_y,
                request.src_w,
                request.src_h,
                request.dst_x,
                request.dst_y,
                request.dst_w,
                request.dst_h,
                rec,
            );
        }
    }

    /// `SpriteEngine::CaptureToTexture`: copy a backbuffer rectangle into the
    /// first texture of an ANM slot.
    #[allow(clippy::too_many_arguments)]
    pub fn capture_to_texture(
        &self,
        capture_anm_index: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
        rec: &mut Recorder,
    ) {
        let Some(slot_index) = usize::try_from(capture_anm_index).ok() else {
            return;
        };
        let Some(tex) = self
            .slots
            .get(slot_index)
            .and_then(Option::as_ref)
            .and_then(|slot| slot.textures.first())
            .copied()
            .flatten()
        else {
            return;
        };
        self.flush_vertex_buffer(rec);
        let nonneg = |v: i32| u32::try_from(v).unwrap_or(0);
        rec.capture_rect(
            tex,
            [nonneg(src_x), nonneg(src_y)],
            [nonneg(src_w), nonneg(src_h)],
            [nonneg(dst_x), nonneg(dst_y)],
            [nonneg(dst_w), nonneg(dst_h)],
        );
    }

    /// `SpriteEngine::CaptureToSurface`: copy a backbuffer rectangle into a new
    /// captured surface texture. The native twin `surfaces`/`surfacesBis` is
    /// represented by one core texture with the same logical size.
    #[allow(clippy::too_many_arguments)]
    pub fn capture_to_surface(
        &mut self,
        capture_surface_index: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
        rec: &mut Recorder,
    ) {
        self.flush_vertex_buffer(rec);
        let Ok(surface_index) = usize::try_from(capture_surface_index) else {
            return;
        };
        if surface_index >= self.surfaces.len() {
            return;
        }
        if let Some(old) = self.surfaces[surface_index].take() {
            rec.free_texture(old.tex);
        }
        if dst_w <= 0 || dst_h <= 0 || src_w <= 0 || src_h <= 0 {
            return;
        }
        let width = dst_w as u32;
        let height = dst_h as u32;
        let zeros = vec![0u8; width as usize * height as usize * 4];
        let tex = rec.create_texture(width, height, &zeros);
        let nonneg = |v: i32| u32::try_from(v).unwrap_or(0);
        rec.capture_rect(
            tex,
            [nonneg(src_x), nonneg(src_y)],
            [nonneg(src_w), nonneg(src_h)],
            [nonneg(dst_x), nonneg(dst_y)],
            [nonneg(dst_w), nonneg(dst_h)],
        );
        self.surfaces[surface_index] = Some(Surface {
            tex,
            width,
            height,
        });
    }

    // --- text ---

    /// `SpriteEngine::DrawTextLeft` / `DrawTextCentered` (RenderTextToTextureBold).
    /// `text_color`/`shadow_color` are GDI COLORREF values (0x00BBGGRR).
    pub fn draw_text_left(
        &self,
        vm: &mut Sprite,
        text_color: u32,
        shadow_color: u32,
        text: &[u8],
        rec: &mut Recorder,
    ) {
        let font_width = if vm.font_width == 0 { 15 } else { vm.font_width };
        let Some((tex, loaded)) = self.vm_text_layout(vm) else { return };
        let x = loaded.start_x as i32 as f32;
        self.emit_text(vm, tex, loaded, font_width, x, text_color, shadow_color, text, rec);
    }

    pub fn draw_text_centered(
        &self,
        vm: &mut Sprite,
        text_color: u32,
        shadow_color: u32,
        text: &[u8],
        rec: &mut Recorder,
    ) {
        let font_width = if vm.font_width == 0 { 15 } else { vm.font_width };
        let Some((tex, loaded)) = self.vm_text_layout(vm) else { return };
        let x = loaded.start_x + loaded.width_px * loaded.scale_x / 2.0
            - text.len() as f32 * f32::from(font_width) * loaded.scale_x / 4.0;
        let x = x as i32 as f32;
        self.emit_text(vm, tex, loaded, font_width, x, text_color, shadow_color, text, rec);
    }

    fn vm_text_layout(&self, vm: &Sprite) -> Option<(TexId, AnmSprite)> {
        let tex = self.texture_for_vm(vm)?;
        let loaded = vm.loaded_sprite?;
        Some((tex, loaded))
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_text(
        &self,
        vm: &mut Sprite,
        tex: TexId,
        loaded: AnmSprite,
        font_width: u8,
        x: f32,
        text_color: u32,
        shadow_color: u32,
        text: &[u8],
        rec: &mut Recorder,
    ) {
        let font_height = if vm.font_height == 0 { 15 } else { vm.font_height };
        let width = loaded.texture_width.max(1.0) as u32;
        let size = ((f32::from(font_height) * loaded.scale_y).max(1.0)) as u32;
        let y = loaded.start_y as i32;
        if y < 0 {
            return;
        }
        let color = [
            (text_color & 0xFF) as u8,
            ((text_color >> 8) & 0xFF) as u8,
            ((text_color >> 16) & 0xFF) as u8,
        ];
        // `DrawTextInner` defaults fontWidth <= 0 to 15 and uses the bold
        // (Shadow) variant whenever fontWidth > 8.
        let bold = font_width > 8;
        let outline = if shadow_color == 0xFFFF_FFFF { -1 } else { 0 };
        let size = if bold { size } else { 8 };
        rec.text(TextCmd {
            dst: tex,
            y: y as u32,
            w: width,
            size,
            text: text.to_vec().into(),
            color,
            x,
            edge: SCREEN_W,
            outline,
        });
        vm.flags |= F_VISIBLE;
    }
}

impl SpriteEngine {
    /// Draw one ASCII font glyph (`largeText` with anchor 3 / DrawNoRotation
    /// rounding) from `ascii.anm` entry 0 at a screen position.
    pub fn draw_ascii_glyph(
        &self,
        slot: usize,
        sprite_index: usize,
        pos: crate::core::unsorted::types::Float3,
        scale: crate::core::unsorted::types::Float2,
        color: u32,
        rec: &mut Recorder,
    ) {
        let alpha = ((color >> 24) & 0xFF) as u8;
        if alpha == 0 {
            return;
        }
        let Some(anm_slot) = self.slots.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let Some(sprite) = anm_slot.file.sprites.get(sprite_index) else {
            return;
        };
        let Some(tex) = anm_slot.textures.get(sprite.tex_entry).and_then(|t| *t) else {
            return;
        };
        let rgba = [
            ((color >> 16) & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            (color & 0xFF) as u8,
            alpha,
        ];
        let half_w = sprite.width_px * scale.x;
        let half_h = sprite.height_px * scale.y;
        let rnd = |v: f32| v.round_ties_even() - 0.5;
        let (x0, x1, y0, y1) = (
            rnd(pos.x),
            rnd(pos.x + half_w),
            rnd(pos.y),
            rnd(pos.y + half_h),
        );
        let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
        let (u0, u1, v0, v1) = (sprite.uv[0], sprite.uv[2], sprite.uv[1], sprite.uv[3]);
        let uvs = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
        rec.quad(tex, Blend::Alpha, corners, uvs, rgba);
    }
}

impl std::fmt::Debug for SpriteEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpriteEngine")
            .field("loaded_slots", &self.slots.iter().filter(|s| s.is_some()).count())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sprite::{
        F_ANCHOR_MASK, F_FLAG15, F_FLAG16, F_UPDATE_ROT, F_UPDATE_SCALE,
    };
    use crate::core::unsorted::types::Float2;
    use crate::formats::anm::Script;
    use crate::out::drawlist::{DrawCmd, FULLSCREEN, ResCmd};
    use std::sync::Arc;

    fn test_sprite(width: f32, height: f32, uv: [f32; 4]) -> AnmSprite {
        AnmSprite {
            tex_entry: 0,
            uv,
            width_px: width,
            height_px: height,
            texture_width: 64.0,
            texture_height: 64.0,
            start_x: uv[0] * 64.0,
            start_y: uv[1] * 64.0,
            scale_x: (uv[2] - uv[0]) * 64.0 / width.max(1.0),
            scale_y: (uv[3] - uv[1]) * 64.0 / height.max(1.0),
        }
    }

    fn setup_anm(sprite: AnmSprite) -> (SpriteEngine, Sprite, Recorder, TexId) {
        let mut anm = SpriteEngine::new();
        anm.setup_vertex_buffer();
        let mut rec = Recorder::new();
        let tex = rec.create_texture(64, 64, &vec![255u8; 64 * 64 * 4]);
        let file = AnmLoaded {
            name: "test.anm".into(),
            sprites: vec![sprite],
            scripts: vec![Arc::new(Script {
                id: 0,
                data: Vec::new(),
            })],
        };
        anm.install_test_file(1, file);
        if let Some(slot) = anm.slots.get_mut(1).and_then(Option::as_mut) {
            slot.textures[0] = Some(tex);
        }
        let mut vm = Sprite::default();
        vm.initialize();
        anm.set_sprite(1, &mut vm, 0);
        (anm, vm, rec, tex)
    }

    fn gameplay_camera() -> CameraState {
        CameraState {
            position: Float3::new(0.0, 0.0, 1000.0),
            look_at_offset: Float3::new(0.0, 0.0, -1000.0),
            up: Float3::new(0.0, 1.0, 0.0),
            ..CameraState::default()
        }
    }

    fn configure_test_gameplay(anm: &mut SpriteEngine) {
        anm.set_all_camera_sources(&gameplay_camera());
        anm.configure_gameplay_viewport(0);
    }

    fn assert_close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn anm_vm_matrices_follow_initialize_and_set_sprite() {
        let mut vm = Sprite::default();
        assert_eq!(*vm.matrix1, Mat4::zero());
        vm.initialize();
        assert_eq!(*vm.matrix1, Mat4::identity());
        assert_eq!(*vm.matrix2, Mat4::zero());
        assert_eq!(*vm.matrix3, Mat4::zero());
        assert_eq!(vm.scale, Float2::new(1.0, 1.0));
        assert_eq!(vm.flags, F_VISIBLE | F_DRAW_ENABLED | F_UPDATE_ROT);

        let sprite = AnmSprite {
            tex_entry: 2,
            uv: [0.25, 0.5, 0.75, 1.0],
            width_px: 32.0,
            height_px: 16.0,
            texture_width: 64.0,
            texture_height: 64.0,
            start_x: 16.0,
            start_y: 32.0,
            scale_x: 1.0,
            scale_y: 2.0,
        };
        vm.set_sprite(&[sprite], 0);
        assert_close(vm.matrix1.m[0][0], 32.0 / 256.0);
        assert_close(vm.matrix1.m[1][1], 16.0 / 256.0);
        assert_eq!(vm.matrix1.m[2][2], 1.0);
        assert_close(vm.matrix3.m[0][0], 0.5);
        assert_close(vm.matrix3.m[1][1], 0.5);
        assert_eq!(vm.matrix2, vm.matrix1);

        *vm.matrix1 = Mat4::identity();
        vm.scale = Float2::new(2.0, 3.0);
        vm.rotation = Float3::new(0.0, 0.0, std::f32::consts::FRAC_PI_2);
        vm.flags |= F_UPDATE_SCALE | F_UPDATE_ROT;
        vm.update_3d_matrix();
        assert_eq!(vm.flags & (F_UPDATE_ROT | F_UPDATE_SCALE), 0);
        assert_close(vm.matrix2.m[0][0], 0.0);
        assert_close(vm.matrix2.m[0][1], 2.0);
        assert_close(vm.matrix2.m[1][0], -3.0);
        assert_close(vm.matrix2.m[1][1], 0.0);

        let saved = *vm.matrix2;
        vm.flags |= F_FLAG16 | F_UPDATE_SCALE | F_UPDATE_ROT;
        vm.scale = Float2::new(9.0, 9.0);
        vm.update_3d_matrix();
        assert_eq!(*vm.matrix2, saved);
        assert_ne!(vm.flags & (F_UPDATE_ROT | F_UPDATE_SCALE), 0);
    }

    #[test]
    fn project_3d_quad_matches_d3dx_vec3project_and_updates_cache() {
        let (mut anm, mut vm, _rec, _tex) =
            setup_anm(test_sprite(256.0, 256.0, [0.0, 0.0, 1.0, 1.0]));
        configure_test_gameplay(&mut anm);
        vm.pos = Float3::new(0.0, 0.0, 0.0);
        vm.flags |= F_UPDATE_SCALE | F_UPDATE_ROT;
        anm.project_3d_quad(&mut vm);
        assert_eq!(vm.flags & (F_UPDATE_ROT | F_UPDATE_SCALE), 0);
        let quad = anm.render_quad_xyz();
        let context = anm.current_projection();
        let world = *vm.matrix2;
        let expected = [
            context.project(world, Float3::new(-128.0, -128.0, 0.0)),
            context.project(world, Float3::new(128.0, -128.0, 0.0)),
            context.project(world, Float3::new(-128.0, 128.0, 0.0)),
            context.project(world, Float3::new(128.0, 128.0, 0.0)),
        ];
        for (got, want) in quad.iter().zip(expected.iter()) {
            assert_close(got[0], want.x);
            assert_close(got[1], want.y);
            assert_close(got[2], want.z);
        }
        // Centered sprite stays centered in viewport 0 (x 16..304, y 16..464).
        assert_close((quad[0][0] + quad[3][0]) * 0.5, 160.0);
        assert_close((quad[0][1] + quad[3][1]) * 0.5, 240.0);
        assert!(quad[0][0] > quad[1][0]);
        assert!(quad[2][1] < quad[0][1]);
        assert_eq!(anm.cached_world_matrix(), world);

        // Anchor 1/2 moves the world translation by |spriteSize * scale / 2|.
        vm.flags = (vm.flags & !F_ANCHOR_MASK) | F_ANCHOR_MASK;
        vm.pos = Float3::new(10.0, 20.0, 5.0);
        anm.project_3d_quad(&mut vm);
        let anchored_world = anm.cached_world_matrix();
        assert_close(anchored_world.m[3][0], 138.0);
        assert_close(anchored_world.m[3][1], 148.0);
        assert_close(anchored_world.m[3][2], 5.0);
    }

    #[test]
    fn camera_facing_projection_uses_camera_right_and_depth_rejection() {
        let (mut anm, vm, _rec, _tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        configure_test_gameplay(&mut anm);
        let mut vm = vm;
        vm.pos = Float3::new(0.0, 0.0, 0.0);
        vm.rotation.z = 0.0;
        assert_eq!(anm.project_camera_facing_quad(&vm), 0);
        let context = anm.current_projection();
        let world = Mat4::identity();
        let center = context.project(world, Float3::default());
        let right = context.project(world, context.camera_right);
        let half_scale = (right - center).length() * 0.5;
        let half_w = half_scale * 16.0;
        let half_h = half_scale * 8.0;
        let quad = anm.render_quad_xyz();
        assert_close(quad[0][0], center.x - half_w);
        assert_close(quad[0][1], center.y - half_h);
        assert_close(quad[3][0], center.x + half_w);
        assert_close(quad[3][1], center.y + half_h);
        for q in quad {
            assert_close(q[2], center.z);
        }
        assert!(quad[3][0] - quad[0][0] > 0.0);

        // Behind the camera: projected z > 1, rejected before writing quad.
        vm.pos = Float3::new(0.0, 0.0, 2000.0);
        let before = anm.render_quad_xyz();
        assert_eq!(anm.project_camera_facing_quad(&vm), -1);
        assert_eq!(anm.render_quad_xyz(), before);

        // Anchor bits shift by half-width/height in screen space.
        vm.pos = Float3::new(0.0, 0.0, 0.0);
        vm.flags |= F_ANCHOR_MASK;
        assert_eq!(anm.project_camera_facing_quad(&vm), 0);
        let anchored = anm.render_quad_xyz();
        assert_close(anchored[0][0], quad[0][0] + half_w);
        assert_close(anchored[0][1], quad[0][1] + half_h);
    }

    #[test]
    fn no_rotation_rounding_no_round_axis_aligned_and_rotation_paths() {
        let (anm, mut vm, mut rec, tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.25, 0.5, 0.75, 1.0]));
        vm.pos = Float3::new(10.3, 20.7, 0.4);
        vm.rotation.z = 0.0;
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;

        anm.draw_no_rotation(&vm, &mut rec);
        let rounded = anm.render_quad_xyz();
        assert_close(rounded[0][0], 1.5);
        assert_close(rounded[1][0], 17.5);
        assert_close(rounded[0][1], 16.5);
        assert_close(rounded[2][1], 24.5);
        assert_close(rounded[0][2], 0.4);
        let uv = anm.render_quad_uv();
        assert_close(uv[0][0], 0.25);
        assert_close(uv[1][0], 0.75);
        assert_close(uv[0][1], 0.5);
        assert_close(uv[2][1], 1.0);
        anm.flush_vertex_buffer(&mut rec);
        let (draws, _) = rec.take();
        assert_eq!(draws.len(), 1);
        match &draws[0] {
            DrawCmd::Raw { tex: got, blend, .. } => {
                assert_eq!(*got, Some(tex));
                assert_eq!(*blend, Blend::Alpha);
            }
            other => panic!("unexpected draw {other:?}"),
        }

        // DrawNoRotationNoRound keeps exact fractional edges.
        anm.draw_no_rotation_no_round(&vm, &mut rec);
        let exact = anm.render_quad_xyz();
        assert_close(exact[0][0], 2.3);
        assert_close(exact[1][0], 18.3);
        assert_close(exact[0][1], 16.7);
        assert_close(exact[2][1], 24.7);

        // Axis-aligned branch of Draw2DRotatedOrAxisAligned is also unrounded
        // and preserves the previous per-vertex z values.
        let mut saved_z = [0.0f32; 4];
        for (i, q) in exact.iter().enumerate() {
            saved_z[i] = q[2];
        }
        vm.flags |= F_ANCHOR_MASK;
        anm.draw_2d_rotated_or_axis_aligned(&vm, &mut rec);
        let axis = anm.render_quad_xyz();
        assert_close(axis[0][0], vm.pos.x);
        assert_close(axis[1][0], vm.pos.x + 16.0);
        assert_close(axis[0][1], vm.pos.y);
        assert_close(axis[2][1], vm.pos.y + 8.0);
        for (i, q) in axis.iter().enumerate() {
            assert_close(q[2], saved_z[i]);
        }
        vm.flags &= !F_ANCHOR_MASK;

        // Rotated Draw2D: 90 degrees around Z turns the 16x8 rectangle.
        vm.rotation.z = std::f32::consts::FRAC_PI_2;
        anm.draw_2d(&vm, &mut rec);
        let rotated = anm.render_quad_xyz();
        assert_close(rotated[0][0] - rotated[1][0], 0.0);
        assert_close(rotated[1][1] - rotated[0][1], 16.0);
        assert_close(rotated[0][0] - rotated[2][0], 8.0);
        assert_close(rotated[2][1] - rotated[0][1], 0.0);
        for q in rotated {
            assert_close(q[2], 0.4);
        }

        // DrawNoRotationFlippedX reverses horizontal UVs.
        vm.rotation.z = 0.0;
        anm.draw_no_rotation_flipped_x(&vm, &mut rec);
        let flipped_uv = anm.render_quad_uv();
        assert_close(flipped_uv[0][0], 0.75);
        assert_close(flipped_uv[1][0], 0.25);
    }

    #[test]
    fn translate_rotation_and_player_bullet_dispatch_modes() {
        let (anm, mut vm, mut rec, _tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        let mut vertex = AnmVertex {
            x: 9.0,
            y: 9.0,
            z: 3.0,
            rhw: 1.0,
            diffuse: 0,
            u: 0.2,
            v: 0.3,
        };
        anm.translate_rotation(&mut vertex, 2.0, 3.0, 1.0, 0.0, 10.0, 20.0);
        assert_close(vertex.x, 7.0);
        assert_close(vertex.y, 22.0);
        assert_eq!(vertex.z, 3.0);
        assert_eq!(vertex.u, 0.2);

        vm.pos = Float3::new(10.3, 20.7, 0.0);
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        vm.player_bullet_hit_animation_type = 0;
        anm.draw_player_bullet(&mut vm, &mut rec);
        let mode0 = anm.render_quad_xyz();
        assert_close(mode0[0][0], 1.5);

        vm.player_bullet_hit_animation_type = 1;
        anm.draw_player_bullet(&mut vm, &mut rec);
        let mode1 = anm.render_quad_xyz();
        assert_close(mode1[0][0], 2.3);

        vm.rotation.z = std::f32::consts::FRAC_PI_2;
        vm.player_bullet_hit_animation_type = 2;
        anm.draw_player_bullet(&mut vm, &mut rec);
        let mode2 = anm.render_quad_xyz();
        assert_close(mode2[0][0], 14.3);
        assert_close(mode2[0][1], 12.7);

        vm.rotation.z = 0.0;
        vm.flags |= F_ANCHOR_MASK;
        vm.player_bullet_hit_animation_type = 3;
        anm.draw_player_bullet(&mut vm, &mut rec);
        let mode3 = anm.render_quad_xyz();
        assert_close(mode3[0][0], 10.3);
        assert_close(mode3[0][1], 20.7);

        // Unknown mode leaves the last quad untouched.
        vm.player_bullet_hit_animation_type = 99;
        anm.draw_player_bullet(&mut vm, &mut rec);
        assert_eq!(anm.render_quad_xyz(), mode3);
    }

    #[test]
    fn sprite_batch_flushes_on_texture_blend_and_viewport_changes() {
        let (anm, mut vm, mut rec, tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        let mut vm2 = vm.clone();
        vm.pos = Float3::new(40.0, 40.0, 0.0);
        vm2.pos = Float3::new(80.0, 40.0, 0.0);
        anm.draw_no_rotation(&vm, &mut rec);
        anm.draw_no_rotation(&vm2, &mut rec);
        assert_eq!(anm.sprites_to_draw(), 2);
        assert!(rec.draws.is_empty());
        anm.flush_vertex_buffer(&mut rec);
        assert_eq!(anm.sprites_to_draw(), 0);
        assert_eq!(rec.draws.len(), 2);
        assert_eq!(anm.render_counter().3, 1);

        // Blend-mode change flushes the previous batch with its old blend.
        rec.draws.clear();
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        vm2.flags = F_VISIBLE | F_DRAW_ENABLED | (1 << 4);
        anm.draw_no_rotation(&vm, &mut rec);
        anm.draw_no_rotation(&vm2, &mut rec);
        assert_eq!(rec.draws.len(), 1);
        anm.flush_vertex_buffer(&mut rec);
        assert_eq!(rec.draws.len(), 2);
        match (&rec.draws[0], &rec.draws[1]) {
            (
                DrawCmd::Raw { blend: first, .. },
                DrawCmd::Raw { blend: second, .. },
            ) => {
                assert_eq!(*first, Blend::Alpha);
                assert_eq!(*second, Blend::Add);
            }
            other => panic!("unexpected draws {other:?}"),
        }
        let (_, blend_mode, shader, _, _) = anm.render_state_snapshot();
        assert_eq!(blend_mode, 1);
        assert_eq!(shader, 1);

        // Viewport change forces the pending batch out before the next quad.
        rec.draws.clear();
        anm.flush_vertex_buffer(&mut rec);
        rec.draws.clear();
        rec.set_viewport(crate::out::drawlist::Rect::new(
            16.0, 16.0, 288.0, 448.0,
        ));
        let mut vm3 = vm.clone();
        vm3.pos = Float3::new(100.0, 100.0, 0.0);
        vm3.flags = F_VISIBLE | F_DRAW_ENABLED;
        anm.draw_no_rotation(&vm, &mut rec);
        rec.set_viewport(FULLSCREEN);
        anm.draw_no_rotation(&vm3, &mut rec);
        let raw_count = |rec: &Recorder| {
            rec.draws
                .iter()
                .filter(|d| matches!(d, DrawCmd::Raw { .. }))
                .count()
        };
        assert_eq!(raw_count(&rec), 1);
        assert_eq!(anm.sprites_to_draw(), 1);
        anm.flush_vertex_buffer(&mut rec);
        assert_eq!(raw_count(&rec), 2);

        // Sprite entirely outside the viewport is clipped and never queued.
        let before_sprites = anm.sprites_to_draw();
        let mut outside = vm.clone();
        outside.pos = Float3::new(-200.0, -200.0, 0.0);
        outside.flags = F_VISIBLE | F_DRAW_ENABLED;
        anm.draw_no_rotation(&outside, &mut rec);
        assert_eq!(anm.sprites_to_draw(), before_sprites);

        // Texture identity is reflected in the snapshot.
        assert_eq!(anm.render_state_snapshot().0, Some(tex));
    }

    #[test]
    fn mix_color_render_state_defaults_and_reset_for_supervisor_frame() {
        let (mut anm, mut vm, mut rec, _tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        anm.set_mix_color(0x8040_80FF);
        assert_eq!(anm.mix_color_state(), (true, [0xFF, 0x80, 0x40, 0x80]));
        vm.pos = Float3::new(40.0, 40.0, 0.0);
        vm.color1 = [200, 100, 100, 255]; // B,G,R,A
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        assert!(anm.sprite_has_texture(&vm) || anm.texture_for_vm(&vm).is_some());
        anm.draw_no_rotation(&vm, &mut rec);
        anm.flush_vertex_buffer(&mut rec);
        let (draws, _) = rec.take();
        let DrawCmd::Raw { v, .. } = &draws[0] else {
            panic!("expected raw quad");
        };
        // MixRenderColor(first, second) = min((first*second)/128, 255).
        let mix = |first: u32, second: u32| ((first * second) / 128).min(255) as u8;
        let expected = [
            mix(100, 0x40),
            mix(100, 0x80),
            mix(200, 0xFF),
            mix(255, 0x80),
        ];
        for vertex in v {
            assert_eq!(vertex.color, expected);
        }

        // 3D render state folds color2 (flag17), mixes it and tracks factor.
        let mut runtime = anm.runtime.borrow_mut();
        vm.flags = F_VISIBLE | F_DRAW_ENABLED | F_FLAG17 | F_DISABLE_ZWRITE;
        vm.color2 = [10, 20, 30, 40];
        runtime.set_render_state_for_vm3d(&vm, &mut rec);
        let expected_u32 = u32::from_le_bytes([
            mix(10, 0xFF),
            mix(20, 0x80),
            mix(30, 0x40),
            mix(40, 0x80),
        ]);
        assert_eq!(runtime.draw.current_texture_factor, expected_u32);
        assert_eq!(runtime.draw.disable_z_write, 1);
        assert_eq!(runtime.draw.camera_mode, 0);
        drop(runtime);

        anm.set_camera_mode(3);
        anm.set_screen_shake([1.5, -2.5]);
        anm.setup_vertex_buffer();
        assert!(anm.vertex_buffer_created());
        anm.reset_for_supervisor_frame();
        assert_eq!(anm.mix_color_state(), (false, [0x80; 4]));
        assert_eq!(anm.render_counter(), (0, 0, 0, 0));
        let (tex, blend, shader, disable, camera_mode) = anm.render_state_snapshot();
        assert_eq!(tex, None);
        assert_eq!(blend, 3);
        assert_eq!(shader, 0xff);
        assert_eq!(disable, 0xff);
        assert_eq!(camera_mode, 0xff);
        assert_eq!(anm.runtime.borrow().draw.frame_shake, [0.0, 0.0]);
        anm.release_vertex_buffer();
        assert!(!anm.vertex_buffer_created());
    }

    #[test]
    fn setup_vertex_buffer_and_texture_strip_initialization() {
        let (anm, mut vm, _rec, _tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.25, 0.5, 0.75, 1.0]));
        let untextured = anm.untextured_vertices();
        assert_eq!(
            [
                untextured[0].x,
                untextured[0].y,
                untextured[0].z,
                untextured[0].u,
                untextured[0].v,
            ],
            [-128.0, -128.0, 0.0, 0.0, 0.0]
        );
        assert_eq!(
            [
                untextured[3].x,
                untextured[3].y,
                untextured[3].u,
                untextured[3].v,
            ],
            [128.0, 128.0, 1.0, 1.0]
        );
        assert_eq!(untextured[1].rhw, 1.0);

        vm.uv_scroll_pos = Float2::new(0.1, 0.2);
        vm.color1 = [0x11, 0x22, 0x33, 0x44];
        let diffuse = u32::from_le_bytes(vm.color1);
        let mut horizontal = [AnmVertex {
            x: 7.0,
            y: 8.0,
            z: 9.0,
            ..AnmVertex::default()
        }; 6];
        assert_eq!(
            anm.initialize_horizontal_texture_strip(&vm, &mut horizontal, 2),
            -1
        );
        assert_eq!(
            anm.initialize_horizontal_texture_strip(&vm, &mut horizontal, 6),
            0
        );
        for (i, v) in horizontal.iter().enumerate() {
            let step = i / 2;
            let expected_u = 0.85 - 0.25 * step as f32;
            assert_close(v.u, expected_u);
            let expected_v = if i % 2 == 0 { 0.7 } else { 1.2 };
            assert_close(v.v, expected_v);
            assert_eq!(v.diffuse, diffuse);
            assert_eq!(v.rhw, 1.0);
            assert_eq!((v.x, v.y, v.z), (7.0, 8.0, 9.0));
        }

        let mut vertical = [AnmVertex::default(); 6];
        assert_eq!(
            anm.initialize_vertical_texture_strip(&vm, &mut vertical, 6),
            0
        );
        for (i, v) in vertical.iter().enumerate() {
            let expected_y = 1.2 - 0.25 * (i / 2) as f32;
            assert_close(v.v, expected_y);
            let expected_u = if i % 2 == 0 { 0.35 } else { 0.85 };
            assert_close(v.u, expected_u);
            assert_eq!(v.diffuse, diffuse);
            assert_eq!(v.rhw, 1.0);
        }
    }

    #[test]
    fn primitives_draw_vertices_sprite_quad_strip_fan_and_textured_fan() {
        let (anm, mut vm, mut rec, tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        let vertex = |x: f32, y: f32, diffuse: u32| AnmVertex {
            x,
            y,
            z: 0.25,
            rhw: 1.0,
            diffuse,
            u: 0.5,
            v: 0.25,
        };
        let strip = [
            vertex(10.0, 20.0, 0xFF00_00FF),
            vertex(30.0, 20.0, 0xFF00_FF00),
            vertex(10.0, 40.0, 0xFFFF_0000),
            vertex(30.0, 40.0, 0xFFFF_FFFF),
        ];
        assert_eq!(anm.draw_vertices(&vm, &strip, &mut rec), 0);
        let (draws, _) = rec.take();
        let DrawCmd::Raw {
            tex: got_tex,
            blend,
            v,
            ..
        } = &draws[0]
        else {
            panic!("expected raw draw");
        };
        assert_eq!(*got_tex, Some(tex));
        assert_eq!(*blend, Blend::Alpha);
        assert_eq!(v[0].color, [0x00, 0x00, 0xFF, 0xFF]);
        assert_eq!(v[1].color, [0x00, 0xFF, 0x00, 0xFF]);
        assert_eq!(v[2].color, [0xFF, 0x00, 0x00, 0xFF]);
        assert_eq!(anm.render_state_snapshot().2, 3);

        // QueueSpriteQuad uses the sprite batch, preserving per-vertex data.
        assert_eq!(anm.queue_sprite_quad(&vm, &strip, &mut rec), 0);
        assert_eq!(anm.sprites_to_draw(), 1);
        assert!(rec.draws.is_empty());
        anm.flush_vertex_buffer(&mut rec);
        let (draws, _) = rec.take();
        let DrawCmd::Raw { v, .. } = &draws[0] else {
            panic!("expected raw batch draw");
        };
        assert_eq!(v[3].color, [0xFF; 4]);
        assert_close(v[1].pos[0], 30.5 / 320.0 - 1.0);

        // Invisible VMs are rejected by the gated primitive paths.
        vm.flags = F_DRAW_ENABLED;
        assert_eq!(anm.draw_vertices(&vm, &strip, &mut rec), -1);
        assert_eq!(anm.queue_sprite_quad(&vm, &strip, &mut rec), -1);
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;

        // Untextured triangle strip clears the primitive override state.
        let strip_result = anm.draw_triangle_strip(&vm, &strip, &mut rec);
        assert_eq!(strip_result, 0);
        assert_eq!(rec.draws.len(), 1);
        assert!(matches!(rec.draws[0], DrawCmd::Raw { tex: Some(TexId::WHITE), .. }));
        assert_eq!(anm.render_state_snapshot().1, 3);
        assert_eq!(anm.render_state_snapshot().2, 0xff);
        rec.draws.clear();

        // Untextured fan goes through Recorder::fan.
        let fan = [
            vertex(50.0, 50.0, 0xFF11_2233),
            vertex(60.0, 50.0, 0xFF11_2233),
            vertex(60.0, 60.0, 0xFF11_2233),
            vertex(50.0, 60.0, 0xFF11_2233),
        ];
        assert_eq!(anm.draw_triangle_fan(&vm, &fan, &mut rec), 0);
        assert!(matches!(rec.draws[0], DrawCmd::Fan { .. }));
        rec.draws.clear();

        // Textured fan splits into triangle draws with vertex colors/UVs.
        assert_eq!(anm.draw_textured_triangle_fan(&vm, &fan, &mut rec), 0);
        assert_eq!(rec.draws.len(), 2);
        match &rec.draws[1] {
            DrawCmd::Raw { tex: got, v, .. } => {
                assert_eq!(*got, Some(tex));
                assert_eq!(v[2].uv, [0.5, 0.25]);
                assert_eq!(v[3].color, [0x11, 0x22, 0x33, 0xFF]);
            }
            other => panic!("unexpected draw {other:?}"),
        }
    }

    #[test]
    fn captures_queue_service_texture_and_surface_rectangles() {
        let (mut anm, _vm, mut rec, tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        assert_eq!(
            anm.queue_capture_request(8, 0, 0, 640, 480, 0, 0, 320, 240),
            0
        );
        assert_eq!(
            anm.queue_capture_request(8, 0, 0, 640, 480, 0, 0, 320, 240),
            -1
        );
        anm.service_capture_requests(&mut rec);
        let surface = anm.surface(8).expect("captured surface");
        assert_eq!((surface.width, surface.height), (320, 240));
        assert_eq!(anm.queue_capture_request(8, 0, 0, 10, 10, 0, 0, 10, 10), 0);
        let mut res_found = false;
        for (_, res) in &rec.res {
            if let ResCmd::CaptureRect {
                dst,
                from,
                size,
                to,
                to_size,
            } = res
            {
                assert_eq!(*dst, surface.tex);
                assert_eq!(*from, [0, 0]);
                assert_eq!(*size, [640, 480]);
                assert_eq!(*to, [0, 0]);
                assert_eq!(*to_size, [320, 240]);
                res_found = true;
            }
        }
        assert!(res_found);

        // CaptureToTexture writes into the first texture of the ANM slot.
        rec.res.clear();
        anm.capture_to_texture(1, 10, 20, 100, 50, 0, 0, 100, 50, &mut rec);
        assert!(rec.res.iter().any(|(_, res)| matches!(
            res,
            ResCmd::CaptureRect { dst, from, size, to_size, .. }
                if *dst == tex
                    && *from == [10, 20]
                    && *size == [100, 50]
                    && *to_size == [100, 50]
        )));

        // Missing texture slot does nothing.
        rec.res.clear();
        anm.capture_to_texture(99, 0, 0, 10, 10, 0, 0, 10, 10, &mut rec);
        assert!(rec.res.is_empty());

        // Capture flushes a pending sprite batch before recording the rect
        // copy at the current draw index.
        rec.draws.clear();
        rec.res.clear();
        let mut vm = Sprite::default();
        vm.initialize();
        anm.set_sprite(1, &mut vm, 0);
        vm.pos = Float3::new(40.0, 40.0, 0.0);
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        anm.draw_no_rotation(&vm, &mut rec);
        assert!(rec.draws.is_empty());
        anm.capture_to_surface(9, 0, 0, 640, 480, 0, 0, 160, 120, &mut rec);
        assert_eq!(rec.draws.len(), 1);
        assert_eq!(anm.surface(9).map(|s| (s.width, s.height)), Some((160, 120)));
        assert!(rec.res.iter().any(|(at, res)| {
            matches!(res, ResCmd::CaptureRect { to_size, .. } if *to_size == [160, 120])
                && *at == 1
        }));
    }

    #[test]
    fn copy_surface_to_backbuffer_and_surface_release() {
        let mut anm = SpriteEngine::new();
        let mut rec = Recorder::new();
        let tex = rec.create_texture(4, 4, &[0; 64]);
        anm.surfaces[0] = Some(Surface {
            tex,
            width: 640,
            height: 480,
        });
        anm.copy_surface_to_backbuffer(0, 0, 0, 0, 0, &mut rec);
        let (draws, _) = rec.take();
        match &draws[0] {
            DrawCmd::Sprite { tex: got, dst, uv, .. } => {
                assert_eq!(*got, tex);
                assert_eq!((dst.x, dst.y, dst.w, dst.h), (0.0, 0.0, 640.0, 480.0));
                assert_eq!(*uv, [0.0, 0.0, 1.0, 1.0]);
            }
            other => panic!("unexpected draw {other:?}"),
        }
        anm.copy_surface_to_backbuffer(0, 10, 20, 100, 50, &mut rec);
        let (draws, _) = rec.take();
        match &draws[0] {
            DrawCmd::Sprite { dst, uv, .. } => {
                assert_eq!((dst.x, dst.y, dst.w, dst.h), (100.0, 50.0, 630.0, 460.0));
                assert_close(uv[0], 10.0 / 640.0);
                assert_close(uv[1], 20.0 / 480.0);
            }
            other => panic!("unexpected draw {other:?}"),
        }
        anm.release_surfaces();
        assert!(anm.surface(0).is_none());
        anm.release_vertex_buffer();
        assert!(!anm.vertex_buffer_created());
        assert_eq!(anm.service_preloaded_anims(), 0);
        assert_eq!(anm_get_format(1, true), 5);
        assert_eq!(anm_get_format(0, true), 5);
        assert_eq!(anm_get_format(4, true), 3);
        assert_eq!(anm_get_format(2, true), 2);
        assert_eq!(anm_get_format(1, false), 1);
        assert_eq!(ANM_TEXTURE_FORMATS, [0, 1, 2, 3, 4, 5]);
        assert_eq!(ANM_TEXTURE_BYTES_PER_PIXEL, [4, 4, 2, 2, 3, 2]);
    }

    #[test]
    fn draw_3d_uses_matrix2_texture_matrix_mix_and_camera_state() {
        let (mut anm, mut vm, mut rec, tex) =
            setup_anm(test_sprite(256.0, 256.0, [0.25, 0.5, 0.75, 1.0]));
        configure_test_gameplay(&mut anm);
        anm.set_camera_mode(1);
        anm.set_mix_color(0xFF80_80FF);
        vm.pos = Float3::new(0.0, 0.0, 0.0);
        vm.scale = Float2::new(1.0, 1.0);
        vm.rotation = Float3::default();
        vm.uv_scroll_pos = Float2::new(0.05, 0.02);
        vm.color1 = [100, 150, 200, 255];
        vm.flags = F_VISIBLE | F_DRAW_ENABLED | F_FLAG15 | F_UPDATE_SCALE;
        assert_eq!(anm.draw_3d(&mut vm, &mut rec), 0);
        let (draws, _) = rec.take();
        let DrawCmd::Raw {
            tex: got,
            blend,
            test,
            write,
            v,
        } = &draws[0]
        else {
            panic!("expected 3d raw quad");
        };
        assert_eq!(*got, Some(tex));
        assert_eq!(*blend, Blend::Alpha);
        assert!(!*test);
        assert!(*write);
        let mix = |first: u32, second: u32| ((first * second) / 128).min(255) as u8;
        let expected_color = [
            mix(200, 0x80),
            mix(150, 0x80),
            mix(100, 0xFF),
            mix(255, 0xFF),
        ];
        let expected_uvs = [
            [0.30, 0.52],
            [0.80, 0.52],
            [0.30, 1.02],
            [0.80, 1.02],
        ];
        for (i, vertex) in v.iter().enumerate() {
            assert_eq!(vertex.color, expected_color);
            assert_close(vertex.uv[0], expected_uvs[i][0]);
            assert_close(vertex.uv[1], expected_uvs[i][1]);
        }
        let (current_tex, _, shader, _, camera_mode) = anm.render_state_snapshot();
        assert_eq!(current_tex, Some(tex));
        assert_eq!(shader, 2);
        assert_eq!(camera_mode, 1);
        let factor = anm.runtime.borrow().draw.current_texture_factor;
        assert_eq!(
            factor,
            u32::from_le_bytes([
                mix(100, 0xFF),
                mix(150, 0x80),
                mix(200, 0x80),
                mix(255, 0xFF)
            ])
        );

        // Camera-mode bit toggles back to screen projection when it changes.
        let gameplay_projection = anm.current_projection().projection_matrix;
        vm.flags &= !F_FLAG15;
        assert_eq!(anm.draw_3d(&mut vm, &mut rec), 0);
        assert_eq!(anm.render_state_snapshot().4, 0);
        assert_eq!(
            anm.current_projection().projection_matrix,
            {
                let mut camera = anm.camera_context(0).unwrap();
                camera.apply_screen();
                camera.projection_matrix
            }
        );
        assert_ne!(anm.current_projection().projection_matrix, gameplay_projection);
    }

    #[test]
    fn draw_2d_paths_round_trip_full_workflow_and_frame_shake() {
        let (mut anm, mut vm, mut rec, _tex) =
            setup_anm(test_sprite(16.0, 8.0, [0.0, 0.0, 1.0, 1.0]));
        vm.pos = Float3::new(100.0, 100.0, 0.0);
        vm.flags = F_VISIBLE | F_DRAW_ENABLED;
        anm.set_frame_shake([3.0, -4.0]);
        anm.draw_no_rotation(&vm, &mut rec);
        let shaken = anm.render_quad_xyz();
        assert_close(shaken[0][0], 91.5 + 3.0);
        assert_close(shaken[0][1], 95.5 - 4.0);
        anm.draw_2d_and_flush(&vm, &mut rec);
        assert_eq!(anm.sprites_to_draw(), 0);
        assert!(!rec.draws.is_empty());
    }
}

pub mod matrix;
