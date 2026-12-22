//! TH09 ANM script VM (`AnmManager::ExecuteScript` / `AnmVm`).
//!
//! Faithful translation of `AnmVmExecute.cpp` from N0zoM1z0/th09 on the
//! format-identical TH08/TH09 ANM container: 90 opcodes, interpolation slots,
//! interrupts, ZunTimer-based clocks and the TH09-only RNG variable IDs.

use std::sync::Arc;

use crate::core::spriteengine::matrix::Mat4;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float2, Float3, PI, wrap_add};
use crate::formats::anm::{AnmOff, Ins, Script};

// Flag bits of `flagsWord` (+0x1F8).
pub const F_VISIBLE: u32 = 1 << 0;
pub const F_DRAW_ENABLED: u32 = 1 << 1;
pub const F_UPDATE_ROT: u32 = 1 << 2;
pub const F_UPDATE_SCALE: u32 = 1 << 3;
pub const F_BLEND_MASK: u32 = 3 << 4;
pub const F_USE_POS_OFFSET: u32 = 1 << 8;
pub const F_FLIP_X: u32 = 1 << 9;
pub const F_FLIP_Y: u32 = 1 << 10;
pub const F_ANCHOR_MASK: u32 = 3 << 11;
pub const F_DISABLE_ZWRITE: u32 = 1 << 13;
pub const F_STOPPED: u32 = 1 << 14;
pub const F_FLAG15: u32 = 1 << 15;
pub const F_FLAG16: u32 = 1 << 16;
pub const F_FLAG17: u32 = 1 << 17;
pub const F_FLAG18: u32 = 1 << 18;
pub const F_FLAG19: u32 = 1 << 19;

// Variable IDs.
pub const VAR_I0: i32 = 10000;
pub const VAR_I1: i32 = 10001;
pub const VAR_I2: i32 = 10002;
pub const VAR_I3: i32 = 10003;
pub const VAR_F0: i32 = 10004;
pub const VAR_F1: i32 = 10005;
pub const VAR_F2: i32 = 10006;
pub const VAR_F3: i32 = 10007;
pub const VAR_IC0: i32 = 10008;
pub const VAR_IC1: i32 = 10009;
pub const VAR_RANDOM_ANGLE: i32 = 10010;
pub const VAR_RANDOM_F32: i32 = 10011;
pub const VAR_RANDOM_SIGNED: i32 = 10012;

// Interpolation slots.
pub const SLOT_POS: usize = 0;
pub const SLOT_RGB1: usize = 1;
pub const SLOT_ALPHA1: usize = 2;
pub const SLOT_ROTATE: usize = 3;
pub const SLOT_SCALE: usize = 4;
pub const SLOT_RGB2: usize = 5;
pub const SLOT_ALPHA2: usize = 6;
pub const INTERP_SLOTS: usize = 7;

// BGRA byte indices of the D3DCOLOR words.
pub const B: usize = 0;
pub const G: usize = 1;
pub const R: usize = 2;
pub const A: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnmSprite {
    pub tex_entry: usize,
    pub uv: [f32; 4],
    pub width_px: f32,
    pub height_px: f32,
    pub texture_width: f32,
    pub texture_height: f32,
    /// Loaded sprite pixel coordinates (`AnmLoadedSprite::startPixelX/Y`).
    pub start_x: f32,
    pub start_y: f32,
    /// Surface-size / logical-size scale (`AnmLoadedSprite::scaleX/Y`).
    pub scale_x: f32,
    pub scale_y: f32,
}

#[derive(Clone, Debug)]
pub struct AnmRuntimeFile {
    pub name: String,
    pub sprites: Vec<AnmSprite>,
    pub scripts: Vec<Arc<Script>>,
}

impl AnmRuntimeFile {
    pub fn from_chunks(name: &str, chunks: &[crate::formats::anm::Chunk]) -> Self {
        let sizes: Vec<(u32, u32)> = chunks.iter().map(|c| (c.width, c.height)).collect();
        Self::from_chunks_with_texture_sizes(name, chunks, &sizes)
    }

    /// Build the loaded-file sprite table using the actual surface dimensions
    /// (THTX or empty '@' render-target sizes), matching `LoadTextureData`.
    pub fn from_chunks_with_texture_sizes(
        name: &str,
        chunks: &[crate::formats::anm::Chunk],
        texture_sizes: &[(u32, u32)],
    ) -> Self {
        let mut sprites = Vec::new();
        let mut scripts = Vec::new();
        for (entry, c) in chunks.iter().enumerate() {
            let raw_w = c.width.max(1) as f32;
            let raw_h = c.height.max(1) as f32;
            let (tw_u, th_u) = texture_sizes
                .get(entry)
                .copied()
                .unwrap_or((c.width.max(1), c.height.max(1)));
            let (tw, th) = (tw_u as f32, th_u as f32);
            let scale_x = tw / raw_w;
            let scale_y = th / raw_h;
            for s in &c.sprites {
                let start_x = s.x * scale_x;
                let start_y = s.y * scale_y;
                let end_x = (s.x + s.w) * scale_x;
                let end_y = (s.y + s.h) * scale_y;
                sprites.push(AnmSprite {
                    tex_entry: entry,
                    uv: [start_x / tw, start_y / th, end_x / tw, end_y / th],
                    width_px: (end_x - start_x) / scale_x,
                    height_px: (end_y - start_y) / scale_y,
                    texture_width: tw,
                    texture_height: th,
                    start_x,
                    start_y,
                    scale_x,
                    scale_y,
                });
            }
            for script in &c.scripts {
                scripts.push(Arc::new(script.clone()));
            }
        }
        Self {
            name: name.to_owned(),
            sprites,
            scripts,
        }
    }
}

/// Runtime VM state. Fields mirror `AnmVmBase`/`AnmVm` semantics without
/// reproducing the native byte layout.
#[derive(Clone, Debug, PartialEq)]
pub struct AnmVm {
    pub rotation: Float3,
    pub angle_vel: Float3,
    pub scale: Float2,
    pub scale_growth: Float2,
    pub sprite_size: Float2,
    pub uv_scroll_pos: Float2,
    pub current_time: ZunTimer,
    pub wait_timer: ZunTimer,
    pub interp_current: [ZunTimer; INTERP_SLOTS],
    pub interp_end: [ZunTimer; INTERP_SLOTS],
    pub interp_mode: [u8; INTERP_SLOTS],
    pub int_vars: [i32; 4],
    pub float_vars: [f32; 4],
    pub counter_vars: [i32; 2],
    pub uv_scroll_vel: Float2,
    /// Native `matrix1`/`matrix2`/`matrix3` slots (0x130/0x170/0x1B0).
    /// Boxed to keep `AnmVm` compact on the stack in large VM arrays.
    pub matrix1: Box<Mat4>,
    pub matrix2: Box<Mat4>,
    pub matrix3: Box<Mat4>,
    pub color1: [u8; 4],
    pub color2: [u8; 4],
    pub flags: u32,
    /// `type` u16/short at +0x1FC, written by op 25 and read by owners.
    pub vm_type: i16,
    pub pending_interrupt: i16,
    /// Draw mode for player-bullet hit animation (op 83).
    pub player_bullet_hit_animation_type: i32,
    pub pos: Float3,
    pub active_sprite_index: i16,
    pub anm_file_index: i16,
    pub base_sprite_index: i16,
    pub script_index: i16,
    /// Current instruction offset into the active script (`None` = finished).
    pub ip: Option<AnmOff>,
    pub has_sprite: bool,
    pub loaded_sprite: Option<AnmSprite>,

    // Tail state (+0x228..+0x29A).
    pub interrupt_return_time: ZunTimer,
    pub interrupt_return_ip: Option<AnmOff>,
    pub pos_initial: Float3,
    pub pos_final: Float3,
    pub rotate_initial: Float3,
    pub rotate_final: Float3,
    pub scale_initial: Float2,
    pub scale_final: Float2,
    pub color1_initial: [u8; 4],
    pub color1_final: [u8; 4],
    pub color2_initial: [u8; 4],
    pub color2_final: [u8; 4],
    pub pos2: Float3,
    pub time_of_last_sprite_set: i32,
    pub font_width: u8,
    pub font_height: u8,
}

impl Default for AnmVm {
    fn default() -> Self {
        Self {
            rotation: Float3::default(),
            angle_vel: Float3::default(),
            scale: Float2::new(1.0, 1.0),
            scale_growth: Float2::default(),
            sprite_size: Float2::default(),
            uv_scroll_pos: Float2::default(),
            current_time: ZunTimer::new(),
            wait_timer: ZunTimer::new(),
            interp_current: [ZunTimer::new(); INTERP_SLOTS],
            interp_end: [ZunTimer::new(); INTERP_SLOTS],
            interp_mode: [0; INTERP_SLOTS],
            int_vars: [0; 4],
            float_vars: [0.0; 4],
            counter_vars: [0; 2],
            uv_scroll_vel: Float2::default(),
            matrix1: Box::new(Mat4::zero()),
            matrix2: Box::new(Mat4::zero()),
            matrix3: Box::new(Mat4::zero()),
            color1: [255; 4],
            color2: [0; 4],
            flags: 0,
            vm_type: 0,
            pending_interrupt: 0,
            player_bullet_hit_animation_type: 0,
            pos: Float3::default(),
            active_sprite_index: -1,
            anm_file_index: 0,
            base_sprite_index: 0,
            script_index: -1,
            ip: None,
            has_sprite: false,
            loaded_sprite: None,
            interrupt_return_time: ZunTimer::new(),
            interrupt_return_ip: None,
            pos_initial: Float3::default(),
            pos_final: Float3::default(),
            rotate_initial: Float3::default(),
            rotate_final: Float3::default(),
            scale_initial: Float2::default(),
            scale_final: Float2::default(),
            color1_initial: [0; 4],
            color1_final: [0; 4],
            color2_initial: [0; 4],
            color2_final: [0; 4],
            pos2: Float3::default(),
            time_of_last_sprite_set: 0,
            font_width: 0,
            font_height: 0,
        }
    }
}

impl AnmVm {
    pub fn visible(&self) -> bool {
        self.flags & F_VISIBLE != 0
    }

    /// `AnmVm::SetInvisible`: clear the visible flag bit.
    pub fn set_invisible(&mut self) {
        self.flags &= !F_VISIBLE;
    }

    /// `AnmVm::Initialize`: zero/initialize the first 0x208 bytes. Position,
    /// sprite/script pointers and tail fields survive because the original
    /// clears only that native byte span.
    pub fn initialize(&mut self) {
        self.rotation = Float3::default();
        self.angle_vel = Float3::default();
        self.scale = Float2::new(1.0, 1.0);
        self.scale_growth = Float2::default();
        self.sprite_size = Float2::default();
        self.uv_scroll_pos = Float2::default();
        self.current_time.initialize();
        self.wait_timer.initialize();
        self.interp_current = [ZunTimer::new(); INTERP_SLOTS];
        self.interp_end = [ZunTimer::new(); INTERP_SLOTS];
        self.interp_mode = [0; INTERP_SLOTS];
        self.int_vars = [0; 4];
        self.float_vars = [0.0; 4];
        self.counter_vars = [0; 2];
        self.uv_scroll_vel = Float2::default();
        *self.matrix1 = Mat4::identity();
        *self.matrix2 = Mat4::zero();
        *self.matrix3 = Mat4::zero();
        self.color1 = [255; 4];
        self.color2 = [0; 4];
        self.flags = F_VISIBLE | F_DRAW_ENABLED | F_UPDATE_ROT;
        self.vm_type = 0;
        self.pending_interrupt = 0;
        self.player_bullet_hit_animation_type = 0;
    }

    pub fn set_sprite(&mut self, sprites: &[AnmSprite], index: i32) {
        self.active_sprite_index = index as i16;
        if let Some(s) = usize::try_from(index).ok().and_then(|i| sprites.get(i)) {
            self.loaded_sprite = Some(*s);
            self.sprite_size = Float2::new(s.width_px, s.height_px);
            self.has_sprite = true;
            // `AnmLoaded::SetSprite`: matrix1 scales the 256-unit quad to the
            // sprite size, matrix3 maps unit UVs to the sprite's texel span and
            // matrix2 starts as the unscaled/rotated copy of matrix1.
            *self.matrix1 = Mat4::identity();
            *self.matrix3 = Mat4::identity();
            self.matrix1.m[0][0] = self.sprite_size.x / 256.0;
            self.matrix1.m[1][1] = self.sprite_size.y / 256.0;
            let texture_width = s.texture_width.max(1.0);
            let texture_height = s.texture_height.max(1.0);
            self.matrix3.m[0][0] = s.scale_x / texture_width * self.sprite_size.x;
            self.matrix3.m[1][1] = s.scale_y / texture_height * self.sprite_size.y;
            *self.matrix2 = *self.matrix1;
        } else {
            self.has_sprite = false;
        }
    }

    /// Common 3D world-matrix cache update shared by `Draw3D` and
    /// `Project3DQuad`: scale/rotation flags rebuild `matrix2` from `matrix1`
    /// unless flag16 (bit 16) forces the caller-managed matrix.
    pub fn update_3d_matrix(&mut self) {
        if self.flags & F_FLAG16 == 0 && self.flags & (F_UPDATE_ROT | F_UPDATE_SCALE) != 0 {
            *self.matrix2 = *self.matrix1;
            self.matrix2.m[0][0] *= self.scale.x;
            self.matrix2.m[1][1] *= self.scale.y;
            self.flags &= !F_UPDATE_SCALE;
            if self.rotation.x != 0.0 {
                *self.matrix2 = self
                    .matrix2
                    .multiply(Mat4::rotation_x(self.rotation.x));
            }
            if self.rotation.y != 0.0 {
                *self.matrix2 = self
                    .matrix2
                    .multiply(Mat4::rotation_y(self.rotation.y));
            }
            if self.rotation.z != 0.0 {
                *self.matrix2 = self
                    .matrix2
                    .multiply(Mat4::rotation_z(self.rotation.z));
            }
            self.flags &= !F_UPDATE_ROT;
        }
    }

    /// World transform carrying position, anchor adjustment and optional
    /// screen-shake offset (`Project3DQuad` / `Draw3D`).
    pub fn world_matrix(&self, shakes: [f32; 2]) -> Mat4 {
        let mut world = *self.matrix2;
        let anchor = self.flags >> 11;
        if anchor & 1 == 0 {
            world.m[3][0] = self.pos.x;
        } else {
            world.m[3][0] = crate::core::unsorted::fmath::anm_projection_abs(
                self.sprite_size.x * self.scale.x / 2.0,
            ) + self.pos.x;
        }
        if anchor & 2 == 0 {
            world.m[3][1] = self.pos.y;
        } else {
            world.m[3][1] = crate::core::unsorted::fmath::anm_projection_abs(
                self.sprite_size.y * self.scale.y / 2.0,
            ) + self.pos.y;
        }
        world.m[3][0] += shakes[0];
        world.m[3][1] += shakes[1];
        world.m[3][2] = self.pos.z;
        world
    }

    /// `AnmVm::SetZRotation` / `PlayerAnmVm::SetZRotation`: store Z rotation
    /// and enable the VM's rotation update flag (bit 2).
    pub fn set_z_rotation(&mut self, angle: f32) {
        self.rotation.z = angle;
        self.flags |= F_UPDATE_ROT;
    }

    pub fn set_interrupt(&mut self, id: i16) {
        self.pending_interrupt = id;
    }

    /// `AnmLoaded::SetAndExecuteScript`: initialize prefix, bind the script
    /// and run its frame-0 wedge immediately.
    pub fn set_and_execute_script(
        &mut self,
        file: &mut AnmRuntimeFile,
        script_index: usize,
        rng: &mut Rng,
        game_speed: f32,
        volatile_flags: u32,
    ) -> bool {
        self.set_and_execute_script_for(file, 0, script_index, rng, game_speed, volatile_flags)
    }

    /// `AnmLoaded::SetAndExecuteScriptIdx`: bind the owning ANM slot and run
    /// the script's frame-0 instructions.
    pub fn set_and_execute_script_for(
        &mut self,
        file: &mut AnmRuntimeFile,
        anm_file_index: i16,
        script_index: usize,
        rng: &mut Rng,
        game_speed: f32,
        volatile_flags: u32,
    ) -> bool {
        if script_index >= file.scripts.len() {
            return true;
        }
        self.initialize();
        self.script_index = script_index as i16;
        self.anm_file_index = anm_file_index;
        self.flags &= !(F_FLIP_X | F_FLIP_Y);
        self.current_time.set_current(0);
        self.ip = Some(AnmOff(0));
        self.flags &= !F_VISIBLE;
        self.execute_script(file, rng, game_speed, volatile_flags)
    }

    /// `AnmLoaded::ExecuteAnmIdx`: reset the script position/font probes and
    /// start the given script without touching the base sprite index.
    pub fn execute_anm_idx(
        &mut self,
        file: &mut AnmRuntimeFile,
        anm_file_index: i16,
        script_index: usize,
        rng: &mut Rng,
        game_speed: f32,
        volatile_flags: u32,
    ) -> bool {
        self.script_index = script_index as i16;
        self.pos = Float3::default();
        self.pos2 = Float3::default();
        self.font_height = 15;
        self.font_width = 15;
        self.set_and_execute_script_for(
            file,
            anm_file_index,
            script_index,
            rng,
            game_speed,
            volatile_flags,
        )
    }

    /// `AnmLoaded::SetSprite` on an existing VM without resetting its script.
    pub fn bind_sprite(&mut self, file: &AnmRuntimeFile, index: i32) {
        self.set_sprite(&file.sprites, index);
    }

    /// `AnmLoaded::SetSprite` bound to a specific manager slot.
    pub fn bind_sprite_for(&mut self, file: &AnmRuntimeFile, anm_file_index: i16, index: i32) {
        self.anm_file_index = anm_file_index;
        self.set_sprite(&file.sprites, index);
    }

    fn get_int_var(&self, id: i32) -> i32 {
        match id {
            VAR_I0 => self.int_vars[0],
            VAR_I1 => self.int_vars[1],
            VAR_I2 => self.int_vars[2],
            VAR_I3 => self.int_vars[3],
            VAR_F0 => self.float_vars[0] as i32,
            VAR_F1 => self.float_vars[1] as i32,
            VAR_F2 => self.float_vars[2] as i32,
            VAR_F3 => self.float_vars[3] as i32,
            VAR_IC0 => self.counter_vars[0],
            VAR_IC1 => self.counter_vars[1],
            _ => id,
        }
    }

    fn get_float_var(&self, id: f32, rng: &mut Rng) -> f32 {
        match id as i32 {
            VAR_I0 => self.int_vars[0] as f32,
            VAR_I1 => self.int_vars[1] as f32,
            VAR_I2 => self.int_vars[2] as f32,
            VAR_I3 => self.int_vars[3] as f32,
            VAR_F0 => self.float_vars[0],
            VAR_F1 => self.float_vars[1],
            VAR_F2 => self.float_vars[2],
            VAR_F3 => self.float_vars[3],
            VAR_IC0 => self.counter_vars[0] as f32,
            VAR_IC1 => self.counter_vars[1] as f32,
            VAR_RANDOM_F32 => rng.next_f32(),
            VAR_RANDOM_SIGNED => rng.next_f32_signed(),
            VAR_RANDOM_ANGLE => rng.f32_signed_in_range(PI),
            _ => id,
        }
    }

    fn int_arg(&self, args: &[u32; 8], mask: u16, k: usize) -> i32 {
        let raw = args[k];
        if mask & (1 << k) != 0 {
            self.get_int_var(raw.cast_signed())
        } else {
            raw.cast_signed()
        }
    }

    fn float_arg(&self, args: &[u32; 8], mask: u16, k: usize, rng: &mut Rng) -> f32 {
        let lit = f32::from_bits(args[k]);
        if mask & (1 << k) != 0 {
            self.get_float_var(lit, rng)
        } else {
            lit
        }
    }

    fn float_vec3(&self, args: &[u32; 8], mask: u16, k: usize, rng: &mut Rng) -> Float3 {
        Float3::new(
            self.float_arg(args, mask, k, rng),
            self.float_arg(args, mask, k + 1, rng),
            self.float_arg(args, mask, k + 2, rng),
        )
    }

    fn float_vec2(&self, args: &[u32; 8], mask: u16, k: usize, rng: &mut Rng) -> Float2 {
        Float2::new(
            self.float_arg(args, mask, k, rng),
            self.float_arg(args, mask, k + 1, rng),
        )
    }

    fn set_int_dest(
        &mut self,
        args: &mut [u32; 8],
        mask: u16,
        k: usize,
        value: i32,
        data: &mut [u8],
        base: usize,
    ) {
        if mask & (1 << k) != 0 {
            match args[k].cast_signed() {
                10000 => return self.int_vars[0] = value,
                10001 => return self.int_vars[1] = value,
                10002 => return self.int_vars[2] = value,
                10003 => return self.int_vars[3] = value,
                10008 => return self.counter_vars[0] = value,
                10009 => return self.counter_vars[1] = value,
                _ => {}
            }
        }
        args[k] = value.cast_unsigned();
        let o = base + 8 + 4 * k;
        if let Some(b) = data.get_mut(o..o + 4) {
            b.copy_from_slice(&value.to_le_bytes());
        }
    }

    fn read_int_dest(&self, args: &[u32; 8], mask: u16, k: usize) -> i32 {
        if mask & (1 << k) != 0 {
            match args[k].cast_signed() {
                10000 => return self.int_vars[0],
                10001 => return self.int_vars[1],
                10002 => return self.int_vars[2],
                10003 => return self.int_vars[3],
                10008 => return self.counter_vars[0],
                10009 => return self.counter_vars[1],
                _ => {}
            }
        }
        args[k].cast_signed()
    }

    fn set_float_dest(
        &mut self,
        args: &mut [u32; 8],
        mask: u16,
        k: usize,
        value: f32,
        data: &mut [u8],
        base: usize,
    ) {
        let bits = value.to_bits();
        if mask & (1 << k) != 0 {
            match f32::from_bits(args[k]) as i32 {
                10004 => return self.float_vars[0] = value,
                10005 => return self.float_vars[1] = value,
                10006 => return self.float_vars[2] = value,
                10007 => return self.float_vars[3] = value,
                _ => {}
            }
        }
        args[k] = bits;
        let o = base + 8 + 4 * k;
        if let Some(b) = data.get_mut(o..o + 4) {
            b.copy_from_slice(&bits.to_le_bytes());
        }
    }

    fn read_float_dest(&self, args: &[u32; 8], mask: u16, k: usize) -> f32 {
        if mask & (1 << k) != 0 {
            match f32::from_bits(args[k]) as i32 {
                10004 => return self.float_vars[0],
                10005 => return self.float_vars[1],
                10006 => return self.float_vars[2],
                10007 => return self.float_vars[3],
                _ => {}
            }
        }
        f32::from_bits(args[k])
    }

    fn start_interp(&mut self, slot: usize, duration: i32, mode: i32) {
        self.interp_current[slot].set_current(0);
        self.interp_end[slot].set_current(duration);
        self.interp_mode[slot] = mode.to_le_bytes()[0];
    }

    /// `AnmManager::ExecuteScript`: run due instructions, then POST. Returns
    /// true when the script has ended (`currentInstruction == NULL`).
    pub fn execute_script(
        &mut self,
        file: &mut AnmRuntimeFile,
        rng: &mut Rng,
        game_speed: f32,
        volatile_flags: u32,
    ) -> bool {
        if self.ip.is_none() {
            return true;
        }
        if self.flags & F_FLAG19 != 0 {
            return false;
        }
        let script_idx = self.script_index;
        if script_idx < 0 {
            self.ip = None;
            return true;
        }
        let Some(script) = file.scripts.get_mut(script_idx as usize) else {
            self.ip = None;
            return true;
        };
        // Keep script bytes mutable; Arc::make_mut matches the original's
        // shared file-backed mutable buffer semantics for literal writes.
        let script_data = Arc::make_mut(script);
        let data: &mut Vec<u8> = &mut script_data.data;
        let sprites = &file.sprites;

        let mut ip = self.ip.unwrap_or_default();
        loop {
            if self.pending_interrupt != 0 {
                match self.handle_interrupt(data, ip) {
                    Some(next_ip) => {
                        ip = next_ip;
                        self.ip = Some(ip);
                        continue;
                    }
                    None => {
                        self.current_time
                            .decrement_i(1, game_speed, volatile_flags);
                        break;
                    }
                }
            }
            let Some(ins) = Ins::read(data, ip) else {
                self.ip = None;
                return true;
            };
            if i32::from(ins.time) > self.current_time.current {
                break;
            }
            let n = ins.nargs().min(8);
            let mut args = [0u32; 8];
            for (k, slot) in args.iter_mut().enumerate().take(n) {
                *slot = ins.raw(data, k);
            }
            let mask = ins.mask;
            let base = ip.at();
            let mut advance = true;
            match ins.op {
                -1 | 1 => {
                    self.flags &= !F_VISIBLE;
                    self.ip = None;
                    return true;
                }
                2 => {
                    self.ip = None;
                    return true;
                }
                0 | 21 => {}
                3 => {
                    self.flags |= F_VISIBLE;
                    let idx = self.int_arg(&args, mask, 0);
                    self.set_sprite(sprites, idx);
                    self.time_of_last_sprite_set = self.current_time.current;
                }
                4 => {
                    self.current_time.set_current(args[1].cast_signed());
                    ip = AnmOff(args[0]);
                    self.ip = Some(ip);
                    continue;
                }
                5 => {
                    let cur = self.read_int_dest(&args, mask, 0);
                    let new = cur.wrapping_sub(1);
                    self.set_int_dest(&mut args, mask, 0, new, data, base);
                    let check = self.int_arg(&args, mask, 0);
                    if check > 0 {
                        self.current_time.set_current(args[2].cast_signed());
                        ip = AnmOff(args[1]);
                        self.ip = Some(ip);
                        continue;
                    }
                }
                6 => {
                    let p = self.float_vec3(&args, mask, 0, rng);
                    if self.flags & F_USE_POS_OFFSET == 0 {
                        self.pos = p;
                    } else {
                        self.pos2 = p;
                    }
                }
                7 => {
                    let s = self.float_vec2(&args, mask, 0, rng);
                    self.scale = s;
                    self.flags |= F_UPDATE_SCALE;
                }
                8 => {
                    self.color1[A] = self.int_arg(&args, mask, 0) as u8;
                }
                9 => {
                    self.color1[R] = self.int_arg(&args, mask, 0) as u8;
                    self.color1[G] = self.int_arg(&args, mask, 1) as u8;
                    self.color1[B] = self.int_arg(&args, mask, 2) as u8;
                }
                10 => {
                    self.flags ^= F_FLIP_X;
                    self.scale.x *= -1.0;
                    self.flags |= F_UPDATE_SCALE;
                }
                11 => {
                    self.flags ^= F_FLIP_Y;
                    self.scale.y *= -1.0;
                    self.flags |= F_UPDATE_SCALE;
                }
                12 => {
                    self.rotation = self.float_vec3(&args, mask, 0, rng);
                    self.flags |= F_UPDATE_ROT;
                }
                13 => {
                    self.angle_vel = self.float_vec3(&args, mask, 0, rng);
                    self.flags |= F_UPDATE_ROT;
                }
                14 => {
                    self.scale_growth = self.float_vec2(&args, mask, 0, rng);
                }
                15 => {
                    self.color1_initial[A] = self.color1[A];
                    self.color1_final[A] = args[0] as u8;
                    self.start_interp(SLOT_ALPHA1, self.int_arg(&args, mask, 1), 0);
                }
                16 => {
                    let b = u32::from(args[0] != 0);
                    self.flags = (self.flags & !F_BLEND_MASK) | (b << 4);
                }
                17..=19 => {
                    let mode: u8 = match ins.op {
                        17 => 0,
                        18 => 4,
                        _ => 6,
                    };
                    self.interp_mode[SLOT_POS] = mode;
                    self.pos_initial = if self.flags & F_USE_POS_OFFSET == 0 {
                        self.pos
                    } else {
                        self.pos2
                    };
                    self.pos_final = self.float_vec3(&args, mask, 0, rng);
                    self.start_interp(SLOT_POS, self.int_arg(&args, mask, 3), i32::from(mode));
                }
                20 | 23 => {
                    if ins.op == 23 {
                        self.flags &= !F_VISIBLE;
                    }
                    if self.pending_interrupt == 0 {
                        self.flags |= F_STOPPED;
                        self.current_time
                            .decrement_i(1, game_speed, volatile_flags);
                        break;
                    }
                    match self.handle_interrupt(data, ip) {
                        Some(next_ip) => {
                            ip = next_ip;
                            self.ip = Some(ip);
                            continue;
                        }
                        None => {
                            self.current_time
                                .decrement_i(1, game_speed, volatile_flags);
                            break;
                        }
                    }
                }
                22 => self.flags |= F_ANCHOR_MASK,
                24 => {
                    let on = args[0] & 1 != 0;
                    if on {
                        self.flags |= F_USE_POS_OFFSET;
                    } else {
                        self.flags &= !F_USE_POS_OFFSET;
                    }
                }
                25 => self.vm_type = args[0] as u16 as i16,
                26 | 27 => {
                    let axis = usize::from(ins.op == 27);
                    let delta = self.float_arg(&args, mask, 0, rng);
                    let v = if axis == 0 {
                        &mut self.uv_scroll_pos.x
                    } else {
                        &mut self.uv_scroll_pos.y
                    };
                    *v = wrap_uv(*v + delta);
                }
                28 => {
                    if args[0] & 1 != 0 {
                        self.flags |= F_VISIBLE;
                    } else {
                        self.flags &= !F_VISIBLE;
                    }
                }
                29 => {
                    self.interp_current[SLOT_SCALE].set_current(0);
                    self.interp_end[SLOT_SCALE].set_current(self.int_arg(&args, mask, 2));
                    self.interp_mode[SLOT_SCALE] = 0;
                    self.scale_initial = self.scale;
                    self.scale_final = self.float_vec2(&args, mask, 0, rng);
                }
                30 => {
                    if args[0] & 1 != 0 {
                        self.flags |= F_DISABLE_ZWRITE;
                    } else {
                        self.flags &= !F_DISABLE_ZWRITE;
                    }
                }
                31 => {
                    if args[0] & 1 != 0 {
                        self.flags |= F_FLAG15;
                    } else {
                        self.flags &= !F_FLAG15;
                    }
                }
                32 => {
                    self.interp_current[SLOT_POS].set_current(0);
                    self.interp_end[SLOT_POS].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_POS] = args[1] as u8;
                    self.pos_initial = if self.flags & F_USE_POS_OFFSET == 0 {
                        self.pos
                    } else {
                        self.pos2
                    };
                    self.pos_final = self.float_vec3(&args, mask, 2, rng);
                }
                33 => {
                    self.interp_current[SLOT_RGB1].set_current(0);
                    self.interp_end[SLOT_RGB1].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_RGB1] = args[1] as u8;
                    self.color1_initial[R] = self.color1[R];
                    self.color1_initial[G] = self.color1[G];
                    self.color1_initial[B] = self.color1[B];
                    self.color1_final[R] = self.int_arg(&args, mask, 2) as u8;
                    self.color1_final[G] = self.int_arg(&args, mask, 3) as u8;
                    self.color1_final[B] = self.int_arg(&args, mask, 4) as u8;
                }
                34 => {
                    self.interp_current[SLOT_ALPHA1].set_current(0);
                    self.interp_end[SLOT_ALPHA1].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_ALPHA1] = args[1] as u8;
                    self.color1_initial[A] = self.color1[A];
                    self.color1_final[A] = self.int_arg(&args, mask, 2) as u8;
                }
                35 => {
                    self.interp_current[SLOT_ROTATE].set_current(0);
                    self.interp_end[SLOT_ROTATE].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_ROTATE] = args[1] as u8;
                    self.rotate_initial = self.rotation;
                    self.rotate_final = self.float_vec3(&args, mask, 2, rng);
                    self.flags |= F_UPDATE_ROT;
                }
                36 => {
                    self.interp_current[SLOT_SCALE].set_current(0);
                    self.interp_end[SLOT_SCALE].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_SCALE] = args[1] as u8;
                    self.scale_initial = self.scale;
                    self.scale_final = self.float_vec2(&args, mask, 2, rng);
                    self.flags |= F_UPDATE_SCALE;
                }
                37..=58 => {
                    self.exec_arith(ins.op, &mut args, mask, data, base, rng);
                }
                59 => {
                    let n = self.int_arg(&args, mask, 1);
                    let v = if n == 0 {
                        0
                    } else {
                        rng.u32_mod(n.cast_unsigned()).cast_signed()
                    };
                    self.set_int_dest(&mut args, mask, 0, v, data, base);
                }
                60 => {
                    let x = self.float_arg(&args, mask, 1, rng);
                    let v = rng.f32_in_range(x);
                    self.set_float_dest(&mut args, mask, 0, v, data, base);
                }
                61..=65 => {
                    let x = self.float_arg(&args, mask, 1, rng);
                    let v = match ins.op {
                        61 => crate::core::unsorted::fmath::sin_f(x),
                        62 => crate::core::unsorted::fmath::cos_f(x),
                        63 => crate::core::unsorted::fmath::tan_f(x),
                        64 => crate::core::unsorted::fmath::acos_f(x),
                        _ => crate::core::unsorted::fmath::atan_f(x),
                    };
                    self.set_float_dest(&mut args, mask, 0, v, data, base);
                }
                66 => {
                    let x = self.float_arg(&args, mask, 0, rng);
                    let v = wrap_add(x, 0.0);
                    self.set_float_dest(&mut args, mask, 0, v, data, base);
                }
                67..=78 => {
                    let cond = if ins.op & 1 != 0 {
                        let a = self.int_arg(&args, mask, 0);
                        let b = self.int_arg(&args, mask, 1);
                        compare_ord((ins.op - 67) / 2, a, b)
                    } else {
                        let a = self.float_arg(&args, mask, 0, rng);
                        let b = self.float_arg(&args, mask, 1, rng);
                        compare_ord((ins.op - 67) / 2, a, b)
                    };
                    if cond {
                        self.current_time.set_current(args[3].cast_signed());
                        ip = AnmOff(args[2]);
                        self.ip = Some(ip);
                        continue;
                    }
                }
                79 => {
                    if self.wait_timer.current == 0 {
                        self.wait_timer
                            .set_current(self.int_arg(&args, mask, 0));
                    } else {
                        self.wait_timer
                            .decrement_i(1, game_speed, volatile_flags);
                    }
                    if self.wait_timer.current <= 0 {
                        self.wait_timer.set_current(0);
                    } else {
                        self.current_time
                            .decrement_i(1, game_speed, volatile_flags);
                        advance = false;
                    }
                }
                80 => {
                    self.uv_scroll_vel.x = self.float_arg(&args, mask, 0, rng);
                }
                81 => {
                    self.uv_scroll_vel.y = self.float_arg(&args, mask, 0, rng);
                }
                82 => {
                    let b = args[0] & 3;
                    self.flags = (self.flags & !F_BLEND_MASK) | (b << 4);
                }
                83 => {
                    self.player_bullet_hit_animation_type = args[0].cast_signed();
                }
                84 => {
                    self.color2[R] = self.int_arg(&args, mask, 0) as u8;
                    self.color2[G] = self.int_arg(&args, mask, 1) as u8;
                    self.color2[B] = self.int_arg(&args, mask, 2) as u8;
                }
                85 => {
                    self.color2[A] = self.int_arg(&args, mask, 0) as u8;
                }
                86 => {
                    self.interp_current[SLOT_RGB2].set_current(0);
                    self.interp_end[SLOT_RGB2].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_RGB2] = args[1] as u8;
                    self.color2_initial[R] = self.color2[R];
                    self.color2_initial[G] = self.color2[G];
                    self.color2_initial[B] = self.color2[B];
                    self.color2_final[R] = self.int_arg(&args, mask, 2) as u8;
                    self.color2_final[G] = self.int_arg(&args, mask, 3) as u8;
                    self.color2_final[B] = self.int_arg(&args, mask, 4) as u8;
                }
                87 => {
                    self.interp_current[SLOT_ALPHA2].set_current(0);
                    self.interp_end[SLOT_ALPHA2].set_current(self.int_arg(&args, mask, 0));
                    self.interp_mode[SLOT_ALPHA2] = args[1] as u8;
                    self.color2_initial[A] = self.color2[A];
                    self.color2_final[A] = self.int_arg(&args, mask, 2) as u8;
                }
                88 => {
                    // Reads byteArgs[1]: bit 8 of the first argument.
                    if args[0] >> 8 & 1 != 0 {
                        self.flags |= F_FLAG17;
                    } else {
                        self.flags &= !F_FLAG17;
                    }
                }
                89 => {
                    self.current_time = self.interrupt_return_time;
                    if let Some(ret_ip) = self.interrupt_return_ip {
                        ip = ret_ip;
                        self.ip = Some(ip);
                        continue;
                    }
                    self.ip = None;
                    return true;
                }
                other => {
                    log::warn!("anm: unknown opcode {other}");
                }
            }
            if !advance {
                break;
            }
            let step = usize::from(ins.size).max(8);
            ip = ip.add(step);
            self.ip = Some(ip);
        }
        self.ip = Some(ip);

        // POST: angular velocities.
        if self.angle_vel.x != 0.0 {
            self.rotation.x = wrap_add(self.rotation.x, game_speed * self.angle_vel.x);
            self.flags |= F_UPDATE_ROT;
        }
        if self.angle_vel.y != 0.0 {
            self.rotation.y = wrap_add(self.rotation.y, game_speed * self.angle_vel.y);
            self.flags |= F_UPDATE_ROT;
        }
        if self.angle_vel.z != 0.0 {
            self.rotation.z = wrap_add(self.rotation.z, game_speed * self.angle_vel.z);
            self.flags |= F_UPDATE_ROT;
        }

        // Seven interpolation slots.
        for i in 0..INTERP_SLOTS {
            if self.interp_end[i].current > 0 {
                self.interp_current[i].tick(game_speed);
                let interp = if self.interp_current[i].current >= self.interp_end[i].current {
                    self.interp_end[i].set_current(0);
                    1.0
                } else {
                    self.interp_current[i].value_f32() / self.interp_end[i].value_f32()
                };
                let interp = ease(self.interp_mode[i], interp);
                match i {
                    SLOT_POS => {
                        let p = Float3::new(
                            interp * (self.pos_final.x - self.pos_initial.x) + self.pos_initial.x,
                            interp * (self.pos_final.y - self.pos_initial.y) + self.pos_initial.y,
                            interp * (self.pos_final.z - self.pos_initial.z) + self.pos_initial.z,
                        );
                        if self.flags & F_USE_POS_OFFSET == 0 {
                            self.pos = p;
                        } else {
                            self.pos2 = p;
                        }
                    }
                    SLOT_RGB1 => {
                        for c in [R, G, B] {
                            self.color1[c] = (interp
                                * (f32::from(self.color1_final[c])
                                    - f32::from(self.color1_initial[c]))
                                + f32::from(self.color1_initial[c]))
                                as u8;
                        }
                    }
                    SLOT_ALPHA1 => {
                        self.color1[A] = (interp
                            * (f32::from(self.color1_final[A]) - f32::from(self.color1_initial[A]))
                            + f32::from(self.color1_initial[A])) as u8;
                    }
                    SLOT_RGB2 => {
                        for c in [R, G, B] {
                            self.color2[c] = (interp
                                * (f32::from(self.color2_final[c])
                                    - f32::from(self.color2_initial[c]))
                                + f32::from(self.color2_initial[c]))
                                as u8;
                        }
                    }
                    SLOT_ALPHA2 => {
                        self.color2[A] = (interp
                            * (f32::from(self.color2_final[A]) - f32::from(self.color2_initial[A]))
                            + f32::from(self.color2_initial[A])) as u8;
                    }
                    SLOT_ROTATE => {
                        self.rotation.x = wrap_add(
                            (self.rotate_final.x - self.rotate_initial.x) * interp,
                            self.rotate_initial.x,
                        );
                        self.rotation.y = wrap_add(
                            (self.rotate_final.y - self.rotate_initial.y) * interp,
                            self.rotate_initial.y,
                        );
                        self.rotation.z = wrap_add(
                            (self.rotate_final.z - self.rotate_initial.z) * interp,
                            self.rotate_initial.z,
                        );
                        self.flags |= F_UPDATE_ROT;
                    }
                    SLOT_SCALE => {
                        self.scale.x = interp * (self.scale_final.x - self.scale_initial.x)
                            + self.scale_initial.x;
                        self.scale.y = interp * (self.scale_final.y - self.scale_initial.y)
                            + self.scale_initial.y;
                        self.flags |= F_UPDATE_SCALE;
                    }
                    _ => {}
                }
            }
        }

        if self.scale_growth.y != 0.0 {
            self.scale.y += game_speed * self.scale_growth.y;
            self.flags |= F_UPDATE_SCALE;
        }
        if self.scale_growth.x != 0.0 {
            self.scale.x += game_speed * self.scale_growth.x;
            self.flags |= F_UPDATE_SCALE | F_UPDATE_ROT;
        }

        self.uv_scroll_pos.x = wrap_uv(self.uv_scroll_pos.x + self.uv_scroll_vel.x);
        self.uv_scroll_pos.y = wrap_uv(self.uv_scroll_pos.y + self.uv_scroll_vel.y);

        self.current_time.tick(game_speed);
        false
    }

    fn exec_arith(
        &mut self,
        op: i16,
        args: &mut [u32; 8],
        mask: u16,
        data: &mut [u8],
        base: usize,
        rng: &mut Rng,
    ) {
        match op {
            37 => {
                let v = self.int_arg(args, mask, 1);
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            38 => {
                let v = self.float_arg(args, mask, 1, rng);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            39 => {
                let cur = self.read_int_dest(args, mask, 0);
                let v = cur.wrapping_add(self.int_arg(args, mask, 1));
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            40 => {
                let cur = self.read_float_dest(args, mask, 0);
                let v = cur + self.float_arg(args, mask, 1, rng);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            41 => {
                let cur = self.read_int_dest(args, mask, 0);
                let v = cur.wrapping_sub(self.int_arg(args, mask, 1));
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            42 => {
                let cur = self.read_float_dest(args, mask, 0);
                let v = cur - self.float_arg(args, mask, 1, rng);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            43 => {
                let cur = self.read_int_dest(args, mask, 0);
                let v = cur.wrapping_mul(self.int_arg(args, mask, 1));
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            44 => {
                let cur = self.read_float_dest(args, mask, 0);
                let v = cur * self.float_arg(args, mask, 1, rng);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            45 => {
                let cur = self.read_int_dest(args, mask, 0);
                let d = self.int_arg(args, mask, 1);
                let v = if d == 0 { 0 } else { cur.wrapping_div(d) };
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            46 => {
                let cur = self.read_float_dest(args, mask, 0);
                let v = cur / self.float_arg(args, mask, 1, rng);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            47 => {
                let cur = self.read_int_dest(args, mask, 0);
                let d = self.int_arg(args, mask, 1);
                let v = if d == 0 { 0 } else { cur.wrapping_rem(d) };
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            48 => {
                let a = self.float_arg(args, mask, 0, rng);
                let b = self.float_arg(args, mask, 1, rng);
                let v = fmodf(a, b);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
            49 => {
                let a = self.int_arg(args, mask, 1);
                let b = self.int_arg(args, mask, 2);
                self.set_int_dest(args, mask, 0, a.wrapping_add(b), data, base);
            }
            50 => {
                let a = self.float_arg(args, mask, 1, rng);
                let b = self.float_arg(args, mask, 2, rng);
                self.set_float_dest(args, mask, 0, a + b, data, base);
            }
            51 => {
                let a = self.int_arg(args, mask, 1);
                let b = self.int_arg(args, mask, 2);
                self.set_int_dest(args, mask, 0, a.wrapping_sub(b), data, base);
            }
            52 => {
                let a = self.float_arg(args, mask, 1, rng);
                let b = self.float_arg(args, mask, 2, rng);
                self.set_float_dest(args, mask, 0, a - b, data, base);
            }
            53 => {
                let a = self.int_arg(args, mask, 1);
                let b = self.int_arg(args, mask, 2);
                self.set_int_dest(args, mask, 0, a.wrapping_mul(b), data, base);
            }
            54 => {
                let a = self.float_arg(args, mask, 1, rng);
                let b = self.float_arg(args, mask, 2, rng);
                self.set_float_dest(args, mask, 0, a * b, data, base);
            }
            55 => {
                let a = self.int_arg(args, mask, 1);
                let b = self.int_arg(args, mask, 2);
                let v = if b == 0 { 0 } else { a.wrapping_div(b) };
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            56 => {
                let a = self.float_arg(args, mask, 1, rng);
                let b = self.float_arg(args, mask, 2, rng);
                self.set_float_dest(args, mask, 0, a / b, data, base);
            }
            57 => {
                let a = self.int_arg(args, mask, 1);
                let b = self.int_arg(args, mask, 2);
                let v = if b == 0 { 0 } else { a.wrapping_rem(b) };
                self.set_int_dest(args, mask, 0, v, data, base);
            }
            _ => {
                let a = self.float_arg(args, mask, 1, rng);
                let b = self.float_arg(args, mask, 2, rng);
                let v = fmodf(a, b);
                self.set_float_dest(args, mask, 0, v, data, base);
            }
        }
    }

    /// Interrupt label dispatch (`handleInterrupt`). Returns the next
    /// instruction after the matching label, or None when no label exists.
    fn handle_interrupt(&mut self, data: &[u8], current_ip: AnmOff) -> Option<AnmOff> {
        let pending = self.pending_interrupt;
        let mut ip = AnmOff(0);
        let mut catch_all: Option<AnmOff> = None;
        let mut found: Option<AnmOff> = None;
        while let Some(ins) = Ins::read(data, ip) {
            if ins.op == -1 {
                break;
            }
            if ins.op == 21 {
                let arg = ins.raw(data, 0).cast_signed();
                if arg == i32::from(pending) {
                    found = Some(ip.add(usize::from(ins.size)));
                    break;
                }
                if arg == -1 {
                    catch_all = Some(ip.add(usize::from(ins.size)));
                }
            }
            if ins.size == 0 {
                break;
            }
            ip = ip.add(usize::from(ins.size));
        }
        self.pending_interrupt = 0;
        self.flags &= !F_STOPPED;
        let target = found.or(catch_all)?;
        self.interrupt_return_time = self.current_time;
        self.interrupt_return_ip = Some(current_ip);
        let time = Ins::read(data, target).map_or(0, |i| i.time);
        self.current_time.set_current(i32::from(time));
        self.flags |= F_VISIBLE;
        Some(target)
    }
}

fn wrap_uv(v: f32) -> f32 {
    if v >= 1.0 {
        v - 1.0
    } else if v < 0.0 {
        v + 1.0
    } else {
        v
    }
}

fn ease(mode: u8, t: f32) -> f32 {
    match mode {
        1 => t * t,
        2 => t * t * t,
        3 => {
            let t2 = t * t;
            t2 * t2
        }
        4 => {
            let t = 1.0 - t;
            1.0 - t * t
        }
        5 => {
            let t = 1.0 - t;
            1.0 - t * t * t
        }
        6 => {
            let t = 1.0 - t;
            1.0 - t * t * t * t
        }
        _ => t,
    }
}

fn compare_ord<T: PartialOrd>(kind: i16, a: T, b: T) -> bool {
    match kind {
        0 => a == b,
        1 => a != b,
        2 => a < b,
        3 => a <= b,
        4 => a > b,
        _ => a >= b,
    }
}

fn fmodf(a: f32, b: f32) -> f32 {
    libm::fmodf(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::anm::{Arg, Chunk, Ins, Script, Sprite, decode_thtx};

    fn mk_script(ins: &[(i16, i16, u16, &[u32])]) -> Vec<u8> {
        let mut v = Vec::new();
        for &(op, time, mask, args) in ins {
            v.extend_from_slice(&op.to_le_bytes());
            v.extend_from_slice(&((8 + 4 * args.len()) as u16).to_le_bytes());
            v.extend_from_slice(&time.to_le_bytes());
            v.extend_from_slice(&mask.to_le_bytes());
            for a in args {
                v.extend_from_slice(&a.to_le_bytes());
            }
        }
        v
    }

    fn fb(x: f32) -> u32 {
        x.to_bits()
    }

    fn file_with(script: Vec<u8>) -> AnmRuntimeFile {
        let chunk = Chunk {
            name: "test.anm".into(),
            width: 256,
            height: 256,
            sprites: vec![Sprite {
                id: 0,
                x: 0.0,
                y: 0.0,
                w: 32.0,
                h: 16.0,
            }],
            scripts: vec![Script { id: 0, data: script }],
            has_texture: false,
        };
        AnmRuntimeFile::from_chunks("test.anm", &[chunk])
    }

    #[test]
    fn loaded_sprite_uvs_use_exact_source_rect_without_inset() {
        let chunk = Chunk {
            name: "sub.anm".into(),
            width: 4,
            height: 4,
            sprites: vec![Sprite {
                id: 0,
                x: 1.0,
                y: 1.0,
                w: 2.0,
                h: 2.0,
            }],
            scripts: Vec::new(),
            has_texture: true,
        };
        let file = AnmRuntimeFile::from_chunks_with_texture_sizes("sub.anm", &[chunk], &[(4, 4)]);
        let sprite = file.sprites[0];
        assert_eq!(sprite.uv, [0.25, 0.25, 0.75, 0.75]);
        assert_eq!((sprite.start_x, sprite.start_y), (1.0, 1.0));
        assert_eq!((sprite.width_px, sprite.height_px), (2.0, 2.0));

        // A texture larger than the logical record still yields the exact
        // scaled source rectangle, with no half-texel inset.
        let scaled = Chunk {
            name: "scaled.anm".into(),
            width: 2,
            height: 2,
            sprites: vec![Sprite {
                id: 0,
                x: 0.5,
                y: 0.5,
                w: 1.0,
                h: 1.0,
            }],
            scripts: Vec::new(),
            has_texture: true,
        };
        let file =
            AnmRuntimeFile::from_chunks_with_texture_sizes("scaled.anm", &[scaled], &[(4, 4)]);
        let sprite = file.sprites[0];
        assert_eq!(sprite.uv, [0.25, 0.25, 0.75, 0.75]);
        assert_eq!((sprite.start_x, sprite.start_y), (1.0, 1.0));
        assert_eq!((sprite.width_px, sprite.height_px), (1.0, 1.0));
    }

    #[test]
    fn sprite_alpha_pos_and_interpolation() {
        let script = mk_script(&[
            (3, 0, 0, &[0]),
            (34, 0, 0, &[4, 0, 100]),
            (8, 0, 0, &[0]),
            (6, 0, 0, &[fb(10.0), fb(20.0), fb(0.0)]),
            (20, 0, 0, &[]),
            (21, 0, 0, &[7]),
            (6, 0, 0, &[fb(1.0), fb(2.0), fb(3.0)]),
            (89, 0, 0, &[]),
        ]);
        let mut file = file_with(script);
        let mut vm = AnmVm::default();
        let mut rng = Rng::new(0);
        vm.set_and_execute_script(&mut file, 0, &mut rng, 1.0, 0);
        assert!(vm.visible());
        assert_eq!((vm.sprite_size.x, vm.sprite_size.y), (32.0, 16.0));
        assert_eq!(vm.color1[A], ((255.0f32 - 155.0 * 0.25) as u8));
        // Advance to frame where Wait starts, then interrupt it.
        for _ in 0..6 {
            vm.execute_script(&mut file, &mut rng, 1.0, 0);
        }
        assert_eq!(vm.pos, Float3::new(10.0, 20.0, 0.0));
        assert_eq!(vm.color1[A], 100);
        assert!(vm.flags & F_STOPPED != 0);
        vm.pending_interrupt = 7;
        vm.execute_script(&mut file, &mut rng, 1.0, 0);
        assert_eq!(vm.pos, Float3::new(1.0, 2.0, 3.0));
        assert!(vm.ip.is_some());
    }

    #[test]
    fn arithmetic_loop_and_th09_rng_vars() {
        let mut s = Vec::new();
        // Set counter0 = 3 (ISet dest var IC0 = literal 3: op37 args[0]=10008 var, args[1]=3)
        s.extend_from_slice(&mk_script(&[(
            37,
            0,
            1,
            &[VAR_IC0.cast_unsigned(), 3],
        )]));
        let body = s.len() as u32;
        // FAdd F0 += 1.5 (op40 args[0]=F0 var, args[1]=1.5f)
        s.extend_from_slice(&mk_script(&[(
            40,
            0,
            1,
            &[fb(VAR_F0 as f32), fb(1.5)],
        )]));
        // ISetRand I1 = random(100) (op59)
        s.extend_from_slice(&mk_script(&[(
            59,
            0,
            1,
            &[VAR_I1.cast_unsigned(), 100],
        )]));
        // LoopDec counter0, jump body, time0 (op5 args var counter0, offset body, time0)
        s.extend_from_slice(&mk_script(&[(
            5,
            0,
            1,
            &[VAR_IC0.cast_unsigned(), body, 0],
        )]));
        // FSet F1 = GetFloatVar(10011) (random unit) (op38 args[0]=F1 var, args[1]=10011 float)
        s.extend_from_slice(&mk_script(&[(
            38,
            0,
            3,
            &[fb(VAR_F1 as f32), fb(VAR_RANDOM_F32 as f32)],
        )]));
        // FSet F2 = GetFloatVar(10010) (signed pi) (op38 args[0]=F2 var, args[1]=10010 float)
        s.extend_from_slice(&mk_script(&[(
            38,
            0,
            3,
            &[fb(VAR_F2 as f32), fb(VAR_RANDOM_ANGLE as f32)],
        )]));
        // End
        s.extend_from_slice(&mk_script(&[(-1, 0, 0, &[])]));
        let mut file = file_with(s);
        let mut vm = AnmVm::default();
        let mut rng = Rng::new(123);
        // SetAndExecute runs op37/op40/op59/op5 then waits in loop until counter reaches 0?
        // Each run executes 3 iterations in one frame when time doesn't advance (all time 0),
        // so loop finishes in the first call.
        assert!(vm.set_and_execute_script(&mut file, 0, &mut rng, 1.0, 0));
        assert_eq!(vm.counter_vars[0], 0);
        assert!((vm.float_vars[0] - 4.5).abs() < 1e-6);
        assert!((0.0..=1.0).contains(&vm.float_vars[1]));
        assert!((-PI..=PI).contains(&vm.float_vars[2]));
        assert!(vm.ip.is_none());
    }

    #[test]
    fn anim_format_ins_api_is_exercised() {
        // Keep format/decode surface compiling: a minimal non-empty script.
        let script = mk_script(&[(0, 0, 0, &[])]);
        let ins = Ins::read(&script, AnmOff(0)).expect("ins");
        assert_eq!(ins.op, 0);
        let arg = Arg { raw: 1, var: false };
        assert_eq!(arg.raw, 1);
        let _ = (decode_thtx(b"THTX"),);
    }
}
