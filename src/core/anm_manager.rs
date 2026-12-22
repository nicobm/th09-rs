//! ANM resource slots, script-array execution, 2D/rotated sprite drawing and
//! text-strip rendering (TH09 `AnmManager` subset used by the menus).
//!
//! Platform-free: textures are created through [`Recorder`] resource
//! commands and geometry is emitted as draw commands. Resource bytes come
//! from an [`Archive`] supplied by the app layer.

use anyhow::{Result, bail};

use crate::core::anmvm::{
    AnmRuntimeFile, AnmVm, A, B, F_BLEND_MASK, F_DRAW_ENABLED, F_FLAG17, F_VISIBLE, G, R,
};
use crate::core::fmath::sin_cos_f;
use crate::core::rng::Rng;
use crate::formats::anm;
use crate::formats::archive::Archive;
use crate::out::drawlist::{Blend, Recorder, SCREEN_W, TexId, TextCmd};

pub const ANM_SLOT_COUNT: usize = 256;
pub const SURFACE_SLOT_COUNT: usize = 32;

/// One loaded ANM slot: runtime sprites/scripts plus the texture created for
/// each entry (`None` only for entries whose resource failed to load).
pub struct AnmSlot {
    pub file: AnmRuntimeFile,
    pub textures: Vec<Option<TexId>>,
}

/// One preloaded/LoadSurface image (screens, results).
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub tex: TexId,
    pub width: u32,
    pub height: u32,
}

pub struct AnmManager {
    slots: Vec<Option<AnmSlot>>,
    surfaces: [Option<Surface>; SURFACE_SLOT_COUNT],
}

impl Default for AnmManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AnmManager {
    pub fn new() -> Self {
        Self {
            slots: (0..ANM_SLOT_COUNT).map(|_| None).collect(),
            surfaces: [None; SURFACE_SLOT_COUNT],
        }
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
        let file = AnmRuntimeFile::from_chunks_with_texture_sizes(path, &chunks, &sizes);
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

    /// `AnmManager::ReleaseAnm`: drop a loaded ANM slot.
    pub fn release_anm(&mut self, slot: usize) {
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = None;
        }
    }

    /// `AnmManager::ReleaseSurface`: drop a standalone image surface.
    pub fn release_surface(&mut self, slot: usize) {
        if let Some(entry) = self.surfaces.get_mut(slot) {
            *entry = None;
        }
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

    /// `CopySurfaceToBackbuffer`: draw the whole surface at `(x, y)`.
    pub fn draw_surface(&self, slot: usize, rec: &mut Recorder) {
        if let Some(s) = self.surface(slot) {
            let dst = crate::out::drawlist::Rect::new(0.0, 0.0, s.width as f32, s.height as f32);
            rec.sprite(s.tex, Blend::Alpha, dst, [0.0, 0.0, 1.0, 1.0], [255; 4]);
        }
    }

    pub fn has_anm(&self, slot: usize) -> bool {
        self.slots.get(slot).is_some_and(Option::is_some)
    }

    pub fn set_sprite(&mut self, slot: usize, vm: &mut AnmVm, index: i32) -> bool {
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
        vm: &mut AnmVm,
        sprite_index: i32,
    ) -> bool {
        vm.initialize();
        self.set_sprite(slot, vm, sprite_index)
    }

    pub fn sprite_has_texture(&self, vm: &AnmVm) -> bool {
        let Some(slot) = self.vm_slot(vm) else { return false };
        let Some(loaded) = vm.loaded_sprite else { return false };
        slot.textures
            .get(loaded.tex_entry)
            .is_some_and(Option::is_some)
    }

    /// Texture bound to a VM's currently loaded sprite, for custom 3D/stage
    /// quad projection paths.
    pub fn vm_texture(&self, vm: &AnmVm) -> Option<TexId> {
        self.texture_for_vm(vm)
    }

    pub fn execute_anm_idx_array(
        &mut self,
        slot: usize,
        vms: &mut [AnmVm],
        first_script: usize,
        rng: &mut Rng,
    ) {
        let Some(anm_slot) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        let anm_idx = slot as i16;
        for (i, vm) in vms.iter_mut().enumerate() {
            vm.execute_anm_idx(
                &mut anm_slot.file,
                anm_idx,
                first_script + i,
                rng,
                1.0,
                0,
            );
            vm.base_sprite_index = vm.active_sprite_index;
        }
    }

    pub fn set_and_execute_script_idx(
        &mut self,
        slot: usize,
        vm: &mut AnmVm,
        script_index: usize,
        rng: &mut Rng,
    ) -> bool {
        let Some(anm_slot) = self.slots.get_mut(slot).and_then(Option::as_mut) else {
            return true;
        };
        vm.set_and_execute_script_for(
            &mut anm_slot.file,
            slot as i16,
            script_index,
            rng,
            1.0,
            0,
        )
    }

    pub fn set_interrupt_array(&self, vms: &mut [AnmVm], id: i16) {
        for vm in vms {
            if self.sprite_has_texture(vm) {
                vm.pending_interrupt = id;
            }
        }
    }

    pub fn execute_script_array(&mut self, vms: &mut [AnmVm], rng: &mut Rng) {
        for vm in vms {
            if vm.script_index >= 0 {
                self.execute_script(vm, rng);
            }
        }
    }

    pub fn execute_script(&mut self, vm: &mut AnmVm, rng: &mut Rng) -> bool {
        self.execute_script_with_timing(vm, rng, 1.0, 0)
    }

    /// `AnmManager::ExecuteScript` with explicit Supervisor game speed and
    /// volatile flags. Returns true when the script has ended (native 1).
    pub fn execute_script_with_timing(
        &mut self,
        vm: &mut AnmVm,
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
        vm.execute_script(&mut anm_slot.file, rng, game_speed, volatile_flags)
    }

    /// Unit-test helper: install an in-memory runtime ANM slot without
    /// textures, mirroring a preloaded `etama.anm` script/sprite table.
    #[cfg(test)]
    pub(crate) fn install_test_file(&mut self, slot: usize, file: AnmRuntimeFile) {
        let texture_count = file.sprites.iter().map(|s| s.tex_entry + 1).max().unwrap_or(0);
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = Some(AnmSlot {
                file,
                textures: vec![None; texture_count],
            });
        }
    }

    fn vm_slot_index(&self, vm: &AnmVm) -> Option<usize> {
        let idx = usize::try_from(vm.anm_file_index).ok()?;
        self.slots.get(idx).and_then(Option::as_ref)?;
        Some(idx)
    }

    fn vm_slot(&self, vm: &AnmVm) -> Option<&AnmSlot> {
        let idx = self.vm_slot_index(vm)?;
        self.slots.get(idx).and_then(Option::as_ref)
    }

    fn texture_for_vm(&self, vm: &AnmVm) -> Option<TexId> {
        let slot = self.vm_slot(vm)?;
        let loaded = vm.loaded_sprite?;
        slot.textures.get(loaded.tex_entry).and_then(|t| *t)
    }

    fn color_for_vm(vm: &AnmVm) -> [u8; 4] {
        let c = if vm.flags & F_FLAG17 != 0 {
            vm.color2
        } else {
            vm.color1
        };
        [c[R], c[G], c[B], c[A]]
    }

    fn blend_for_vm(vm: &AnmVm) -> Blend {
        match (vm.flags & F_BLEND_MASK) >> 4 {
            1 => Blend::Add,
            _ => Blend::Alpha,
        }
    }

    fn can_draw(vm: &AnmVm, color: [u8; 4]) -> bool {
        vm.flags & F_VISIBLE != 0
            && vm.flags & F_DRAW_ENABLED != 0
            && color[3] != 0
            && vm.loaded_sprite.is_some()
    }

    /// `AnmManager::DrawNoRotation` (frndint + half-pixel offset, axis-aligned).
    pub fn draw_no_rotation(&self, vm: &AnmVm, rec: &mut Recorder) {
        let color = Self::color_for_vm(vm);
        if !Self::can_draw(vm, color) {
            return;
        }
        let (Some(loaded), Some(tex)) = (vm.loaded_sprite, self.texture_for_vm(vm)) else {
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
        let rnd = |v: f32| v.round_ties_even() - 0.5;
        let (x0, x1, y0, y1) = (rnd(x0), rnd(x1), rnd(y0), rnd(y1));
        let (u0, u1) = (loaded.uv[0] + vm.uv_scroll_pos.x, loaded.uv[2] + vm.uv_scroll_pos.x);
        let (v0, v1) = (loaded.uv[1] + vm.uv_scroll_pos.y, loaded.uv[3] + vm.uv_scroll_pos.y);
        let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
        let uvs = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
        rec.quad(tex, Self::blend_for_vm(vm), corners, uvs, color);
    }

    /// `AnmManager::DrawNoRotationFlippedX`: axis-aligned sprite with reversed
    /// horizontal UVs (used by the right-side portrait copies).
    pub fn draw_no_rotation_flipped_x(&self, vm: &AnmVm, rec: &mut Recorder) {
        let color = Self::color_for_vm(vm);
        if !Self::can_draw(vm, color) {
            return;
        }
        let (Some(loaded), Some(tex)) = (vm.loaded_sprite, self.texture_for_vm(vm)) else {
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
        let rnd = |v: f32| v.round_ties_even() - 0.5;
        let (x0, x1, y0, y1) = (rnd(x0), rnd(x1), rnd(y0), rnd(y1));
        let (u0, u1) = (loaded.uv[0] + vm.uv_scroll_pos.x, loaded.uv[2] + vm.uv_scroll_pos.x);
        let (v0, v1) = (loaded.uv[1] + vm.uv_scroll_pos.y, loaded.uv[3] + vm.uv_scroll_pos.y);
        let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
        let uvs = [[u1, v0], [u0, v0], [u1, v1], [u0, v1]];
        rec.quad(tex, Self::blend_for_vm(vm), corners, uvs, color);
    }

    /// `AnmManager::Draw2D`: rotation around Z with top-left anchor offset.
    pub fn draw_2d(&self, vm: &AnmVm, rec: &mut Recorder) {
        if vm.rotation.z == 0.0 {
            self.draw_no_rotation(vm, rec);
            return;
        }
        let color = Self::color_for_vm(vm);
        if !Self::can_draw(vm, color) {
            return;
        }
        let (Some(loaded), Some(tex)) = (vm.loaded_sprite, self.texture_for_vm(vm)) else {
            return;
        };
        let (sin, cos) = sin_cos_f(vm.rotation.z);
        let x = vm.sprite_size.x * vm.scale.x * 0.5;
        let y = vm.sprite_size.y * vm.scale.y * 0.5;
        let tp = |px: f32, py: f32| -> [f32; 2] {
            [
                px * cos - py * sin + vm.pos.x,
                px * sin + py * cos + vm.pos.y,
            ]
        };
        let mut corners = [tp(-x, -y), tp(x, -y), tp(-x, y), tp(x, y)];
        if vm.flags & (1 << 11) != 0 {
            for c in &mut corners {
                c[0] += x;
            }
        }
        if vm.flags & (1 << 12) != 0 {
            for c in &mut corners {
                c[1] += y;
            }
        }
        let (u0, u1) = (loaded.uv[0] + vm.uv_scroll_pos.x, loaded.uv[2] + vm.uv_scroll_pos.x);
        let (v0, v1) = (loaded.uv[1] + vm.uv_scroll_pos.y, loaded.uv[3] + vm.uv_scroll_pos.y);
        let uvs = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
        rec.quad(tex, Self::blend_for_vm(vm), corners, uvs, color);
    }

    /// Draw like `TitleDrawCallback`: add `pos2`, choose rotated/unrotated
    /// path by `rotation.z`, restore `pos`.
    pub fn draw_vm_with_offset(&self, vm: &mut AnmVm, rec: &mut Recorder) {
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

    /// `AnmManager::DrawTextLeft` / `DrawTextCentered` (RenderTextToTextureBold).
    /// `text_color`/`shadow_color` are GDI COLORREF values (0x00BBGGRR).
    pub fn draw_text_left(
        &self,
        vm: &mut AnmVm,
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
        vm: &mut AnmVm,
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

    fn vm_text_layout(&self, vm: &AnmVm) -> Option<(TexId, crate::core::anmvm::AnmSprite)> {
        let tex = self.texture_for_vm(vm)?;
        let loaded = vm.loaded_sprite?;
        Some((tex, loaded))
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_text(
        &self,
        vm: &mut AnmVm,
        tex: TexId,
        loaded: crate::core::anmvm::AnmSprite,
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

impl AnmManager {
    /// Draw one ASCII font glyph (`largeText` with anchor 3 / DrawNoRotation
    /// rounding) from `ascii.anm` entry 0 at a screen position.
    pub fn draw_ascii_glyph(
        &self,
        slot: usize,
        sprite_index: usize,
        pos: crate::core::types::Float3,
        scale: crate::core::types::Float2,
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

impl std::fmt::Debug for AnmManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnmManager")
            .field("loaded_slots", &self.slots.iter().filter(|s| s.is_some()).count())
            .finish()
    }
}
