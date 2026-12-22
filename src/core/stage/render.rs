//! Real `.std` stage background renderer: executes the world ANM scripts for
//! each stage quad and projects the stage objects/instances with the current
//! background camera through the 2D recorder.

use std::cmp::Ordering;

use crate::core::spriteengine::SpriteEngine;
use crate::core::sprite::{Sprite, F_BLEND_MASK, F_FLAG17, F_VISIBLE};
use crate::core::stage::{CameraState, StageScriptState};
use crate::core::gamemanager::gameplay::{PLAYFIELD_H, PLAYFIELD_W, WORLD_ANM_SLOT};
use crate::core::player::PlayerRenderOrigin;
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::{Float2, Float3};
use crate::formats::std::{QuadKind, Std};
use crate::out::drawlist::{Blend, Recorder, TexId};

const SPRITE_CORNER: f32 = 128.0;
const NEAR_CLIP: f32 = 1.0;

#[derive(Clone, Copy, Debug)]
struct StageVertex {
    world: Float3,
    uv: Float2,
}

#[derive(Clone, Copy, Debug)]
struct ProjectedVertex {
    screen: Float2,
    uv: Float2,
    depth: f32,
}

#[derive(Clone, Debug)]
struct StageDraw {
    tex: TexId,
    blend: Blend,
    corners: [[f32; 2]; 4],
    uvs: [[f32; 2]; 4],
    color: [u8; 4],
    depth: f32,
}

#[derive(Clone, Copy, Debug)]
struct Mat3([[f32; 3]; 3]);

impl Mat3 {
    fn mul(self, rhs: Self) -> Self {
        let mut out = [[0.0f32; 3]; 3];
        for row in 0..3 {
            for col in 0..3 {
                out[row][col] = self.0[row][0] * rhs.0[0][col]
                    + self.0[row][1] * rhs.0[1][col]
                    + self.0[row][2] * rhs.0[2][col];
            }
        }
        Self(out)
    }

    fn transform(self, point: Float3) -> Float3 {
        Float3::new(
            point.x * self.0[0][0] + point.y * self.0[1][0] + point.z * self.0[2][0],
            point.x * self.0[0][1] + point.y * self.0[1][1] + point.z * self.0[2][1],
            point.x * self.0[0][2] + point.y * self.0[1][2] + point.z * self.0[2][2],
        )
    }

    fn rotation_x(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self([[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos]])
    }

    fn rotation_y(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self([[cos, 0.0, -sin], [0.0, 1.0, 0.0], [sin, 0.0, cos]])
    }

    fn rotation_z(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self([[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]])
    }
}

#[derive(Clone, Copy, Debug)]
struct ViewProjection {
    eye: Float3,
    right: Float3,
    up: Float3,
    forward: Float3,
    origin: Float2,
    fov_scale: f32,
    aspect: f32,
}

impl ViewProjection {
    fn from_camera(camera: &CameraState, origin: PlayerRenderOrigin) -> Self {
        let eye = camera.position + camera.position_offset;
        let look_at = camera.position + camera.look_at_offset;
        let mut forward = look_at - eye;
        let len = forward.length();
        if len <= 0.0001 {
            forward = Float3::new(0.0, 0.0, 1.0);
        } else {
            forward = forward / len;
        }
        let mut up = camera.up;
        let mut right = cross(up, forward);
        if right.length() <= 0.0001 {
            up = Float3::new(0.0, 1.0, 0.0);
            right = cross(up, forward);
            if right.length() <= 0.0001 {
                right = Float3::new(1.0, 0.0, 0.0);
            }
        }
        let right = right.normalize();
        let up = cross(forward, right).normalize();
        let fov = if camera.fov > 0.01 && camera.fov < 3.0 {
            camera.fov
        } else {
            std::f32::consts::FRAC_PI_6
        };
        let tan_half = libm::tanf(fov * 0.5).max(0.001);
        Self {
            eye,
            right,
            up,
            forward,
            origin: Float2::new(origin.x as f32, origin.y as f32),
            fov_scale: 1.0 / tan_half,
            aspect: PLAYFIELD_W / PLAYFIELD_H,
        }
    }

    fn project(&self, world: Float3) -> Option<ProjectedVertex> {
        let delta = world - self.eye;
        let view_x = dot(delta, self.right);
        let view_y = dot(delta, self.up);
        let view_z = dot(delta, self.forward);
        if view_z <= NEAR_CLIP {
            return None;
        }
        let ndc_x = view_x * self.fov_scale / self.aspect / view_z;
        let ndc_y = view_y * self.fov_scale / view_z;
        let screen = Float2::new(
            self.origin.x + (ndc_x + 1.0) * 0.5 * PLAYFIELD_W,
            self.origin.y + (1.0 - ndc_y) * 0.5 * PLAYFIELD_H,
        );
        Some(ProjectedVertex {
            screen,
            uv: Float2::default(),
            depth: view_z,
        })
    }

    fn project_vertex(&self, vertex: StageVertex) -> Option<ProjectedVertex> {
        let mut projected = self.project(vertex.world)?;
        projected.uv = vertex.uv;
        Some(projected)
    }
}

fn dot(a: Float3, b: Float3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn cross(a: Float3, b: Float3) -> Float3 {
    Float3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn bgra_to_rgba(color: [u8; 4]) -> [u8; 4] {
    [color[2], color[1], color[0], color[3]]
}

fn d3d_to_rgba(color: u32) -> [u8; 4] {
    let b = color.to_le_bytes();
    [b[2], b[1], b[0], b[3]]
}

fn apply_fog(
    color: [u8; 4],
    depth: f32,
    fog_color: u32,
    fog_near: f32,
    fog_far: f32,
) -> [u8; 4] {
    if fog_far <= fog_near || depth <= fog_near {
        return color;
    }
    let mut ratio = (fog_near - depth) / (fog_near - fog_far);
    if ratio >= 1.0 {
        return [0, 0, 0, 0];
    }
    if ratio < 0.0 {
        ratio = 0.0;
    }
    let fog = d3d_to_rgba(fog_color);
    let mut out = [0u8; 4];
    for i in 0..3usize {
        let value = f32::from(color[i])
            - (f32::from(color[i]) - f32::from(fog[i])) * ratio;
        out[i] = value.clamp(0.0, 255.0) as u8;
    }
    out[3] = (f32::from(color[3]) * (1.0 - ratio)).clamp(0.0, 255.0) as u8;
    out
}

fn blend_for_vm(vm: &Sprite) -> Blend {
    if (vm.flags & F_BLEND_MASK) >> 4 == 1 {
        Blend::Add
    } else {
        Blend::Alpha
    }
}

fn vm_color(vm: &Sprite) -> [u8; 4] {
    if vm.flags & F_FLAG17 != 0 {
        bgra_to_rgba(vm.color2)
    } else {
        bgra_to_rgba(vm.color1)
    }
}

fn vm_can_draw(vm: &Sprite, color: [u8; 4]) -> bool {
    vm.flags & F_VISIBLE != 0 && vm.flags & 2 != 0 && color[3] != 0
}

/// Per-session stage background scripts (one VM per `.std` quad) and the
/// projected quad draw path.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub vms: Vec<Sprite>,
}

impl Stage {
    pub fn new(stage: &Std, anm: &mut SpriteEngine, rng: &mut Rng) -> Self {
        let max_vm = stage
            .objects
            .iter()
            .flat_map(|object| object.quads.iter())
            .map(|quad| quad.vm)
            .max();
        let count = max_vm.map_or(0, |index| index.saturating_add(1)).max(stage.quad_count);
        let mut vms = vec![Sprite::default(); count];
        if anm.has_anm(WORLD_ANM_SLOT) {
            for object in &stage.objects {
                for quad in &object.quads {
                    if quad.script < 0 {
                        continue;
                    }
                    let Some(vm) = vms.get_mut(quad.vm) else {
                        continue;
                    };
                    let _ = anm.set_and_execute_script_idx(
                        WORLD_ANM_SLOT,
                        vm,
                        quad.script as usize,
                        rng,
                    );
                }
            }
        }
        Self { vms }
    }

    pub fn on_update(&mut self, anm: &mut SpriteEngine, rng: &mut Rng, speed: f32) {
        for vm in &mut self.vms {
            if vm.script_index >= 0 && vm.ip.is_some() {
                anm.execute_script_with_timing(vm, rng, speed, 0);
            }
        }
    }

    pub fn on_draw(
        &self,
        stage: &Std,
        anm: &SpriteEngine,
        camera: &CameraState,
        stage_script: &StageScriptState,
        origin: PlayerRenderOrigin,
        rec: &mut Recorder,
    ) {
        let view = ViewProjection::from_camera(camera, origin);
        let clear = if stage_script.clear_color & 0xFF00_0000 == 0xFF00_0000 {
            d3d_to_rgba(stage_script.clear_color)
        } else {
            d3d_to_rgba(stage_script.fog.color)
        };
        rec.rect(origin.x as f32, origin.y as f32, PLAYFIELD_W, PLAYFIELD_H, clear);

        let fog_color = stage_script.fog.color;
        let fog_near = stage_script.fog.near;
        let fog_far = stage_script.fog.far;
        let stage_position = stage_script.stage_position;

        for z_level in 0..4i8 {
            let mut draws: Vec<StageDraw> = Vec::new();
            for instance in &stage.instances {
                let Some(object) = stage.objects.get(instance.object) else {
                    continue;
                };
                if object.z_level != z_level {
                    continue;
                }
                let offset = Float3::from_array(instance.pos) - stage_position;
                for quad in &object.quads {
                    let Some(vm) = self.vms.get(quad.vm) else {
                        continue;
                    };
                    let Some(sprite) = vm.loaded_sprite else {
                        continue;
                    };
                    let Some(tex) = anm.vm_texture(vm) else {
                        continue;
                    };
                    let color = vm_color(vm);
                    if !vm_can_draw(vm, color) {
                        continue;
                    }
                    match quad.kind {
                        QuadKind::Sprite { pos, w, h } => {
                            if let Some(draw) = build_sprite_draw(
                                vm,
                                tex,
                                color,
                                pos,
                                w,
                                h,
                                offset,
                                &view,
                                fog_color,
                                fog_near,
                                fog_far,
                            ) {
                                draws.push(draw);
                            }
                        }
                        QuadKind::Ribbon { a, b, w } => {
                            if let Some(draw) = build_ribbon_draw(
                                vm,
                                tex,
                                color,
                                a,
                                b,
                                w,
                                sprite.width_px,
                                offset,
                                &view,
                                fog_color,
                                fog_near,
                                fog_far,
                            ) {
                                draws.push(draw);
                            }
                        }
                    }
                }
            }
            draws.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(Ordering::Equal));
            for draw in draws {
                rec.quad(draw.tex, draw.blend, draw.corners, draw.uvs, draw.color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_sprite_draw(
    vm: &Sprite,
    tex: TexId,
    color: [u8; 4],
    pos: [f32; 3],
    width_override: f32,
    height_override: f32,
    offset: Float3,
    view: &ViewProjection,
    fog_color: u32,
    fog_near: f32,
    fog_far: f32,
) -> Option<StageDraw> {
    let sprite = vm.loaded_sprite?;
    let width = if width_override != 0.0 {
        width_override
    } else {
        sprite.width_px * vm.scale.x
    };
    let height = if height_override != 0.0 {
        height_override
    } else {
        sprite.height_px * vm.scale.y
    };
    if width.abs() < 0.0001 || height.abs() < 0.0001 {
        return None;
    }
    let rotation = Mat3::rotation_x(vm.rotation.x)
        .mul(Mat3::rotation_y(vm.rotation.y))
        .mul(Mat3::rotation_z(vm.rotation.z));
    let scale = Mat3([
        [width / 256.0, 0.0, 0.0],
        [0.0, height / 256.0, 0.0],
        [0.0, 0.0, 1.0],
    ]);
    let transform = scale.mul(rotation);
    let center = Float3::new(
        pos[0] + offset.x + vm.pos2.x,
        pos[1] + offset.y + vm.pos2.y,
        pos[2] + offset.z + vm.pos2.z,
    );
    let mut translation = center;
    if vm.flags & (1 << 11) != 0 {
        translation.x += (width * 0.5).abs();
    }
    if vm.flags & (1 << 12) != 0 {
        translation.y += (height * 0.5).abs();
    }
    let local = [
        Float3::new(-SPRITE_CORNER, -SPRITE_CORNER, 0.0),
        Float3::new(SPRITE_CORNER, -SPRITE_CORNER, 0.0),
        Float3::new(-SPRITE_CORNER, SPRITE_CORNER, 0.0),
        Float3::new(SPRITE_CORNER, SPRITE_CORNER, 0.0),
    ];
    let u0 = sprite.uv[0] + vm.uv_scroll_pos.x;
    let v0 = sprite.uv[1] + vm.uv_scroll_pos.y;
    let u1 = sprite.uv[2] + vm.uv_scroll_pos.x;
    let v1 = sprite.uv[3] + vm.uv_scroll_pos.y;
    let uv = [
        Float2::new(u0, v0),
        Float2::new(u1, v0),
        Float2::new(u0, v1),
        Float2::new(u1, v1),
    ];
    let mut projected = [ProjectedVertex::default(); 4];
    for index in 0..4usize {
        let world = transform.transform(local[index]) + translation;
        projected[index] = view.project_vertex(StageVertex {
            world,
            uv: uv[index],
        })?;
    }
    let depth = (projected[0].depth + projected[1].depth + projected[2].depth + projected[3].depth)
        * 0.25;
    let center_distance = (center - view.eye).length();
    let color = apply_fog(color, center_distance, fog_color, fog_near, fog_far);
    if color[3] == 0 {
        return None;
    }
    Some(StageDraw {
        tex,
        blend: blend_for_vm(vm),
        corners: [
            [projected[0].screen.x, projected[0].screen.y],
            [projected[1].screen.x, projected[1].screen.y],
            [projected[2].screen.x, projected[2].screen.y],
            [projected[3].screen.x, projected[3].screen.y],
        ],
        uvs: [
            [projected[0].uv.x, projected[0].uv.y],
            [projected[1].uv.x, projected[1].uv.y],
            [projected[2].uv.x, projected[2].uv.y],
            [projected[3].uv.x, projected[3].uv.y],
        ],
        color,
        depth,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_ribbon_draw(
    vm: &Sprite,
    tex: TexId,
    color: [u8; 4],
    a: [f32; 3],
    b: [f32; 3],
    ribbon_width: f32,
    sprite_width: f32,
    offset: Float3,
    view: &ViewProjection,
    fog_color: u32,
    fog_near: f32,
    fog_far: f32,
) -> Option<StageDraw> {
    let world_a = Float3::new(a[0] + offset.x, a[1] + offset.y, a[2] + offset.z);
    let world_b = Float3::new(b[0] + offset.x, b[1] + offset.y, b[2] + offset.z);
    let pa = view.project(world_a)?;
    let pb = view.project(world_b)?;
    let width = if ribbon_width != 0.0 {
        ribbon_width
    } else {
        sprite_width
    };
    if width.abs() < 0.0001 {
        return None;
    }
    let right_vec = view.right * width;
    let pa_offset = view.project(world_a + right_vec)?;
    let pb_offset = view.project(world_b + right_vec)?;
    let half_a = ((pa_offset.screen.x - pa.screen.x).powi(2)
        + (pa_offset.screen.y - pa.screen.y).powi(2))
    .sqrt()
        * 0.5;
    let half_b = ((pb_offset.screen.x - pb.screen.x).powi(2)
        + (pb_offset.screen.y - pb.screen.y).powi(2))
    .sqrt()
        * 0.5;
    let dx = pb.screen.x - pa.screen.x;
    let dy = pb.screen.y - pa.screen.y;
    let segment = (dx * dx + dy * dy).sqrt();
    if segment < 0.00001 {
        return None;
    }
    let dir_x = dx / segment;
    let dir_y = dy / segment;
    let corners = [
        [pa.screen.x + dir_y * half_a, pa.screen.y - dir_x * half_a],
        [pa.screen.x - dir_y * half_a, pa.screen.y + dir_x * half_a],
        [pb.screen.x + dir_y * half_b, pb.screen.y - dir_x * half_b],
        [pb.screen.x - dir_y * half_b, pb.screen.y + dir_x * half_b],
    ];
    let sprite = vm.loaded_sprite?;
    let u0 = sprite.uv[0] + vm.uv_scroll_pos.x;
    let v0 = sprite.uv[1] + vm.uv_scroll_pos.y;
    let u1 = sprite.uv[2] + vm.uv_scroll_pos.x;
    let v1 = sprite.uv[3] + vm.uv_scroll_pos.y;
    let uvs = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
    let depth = (pa.depth + pb.depth) * 0.5;
    let center_distance = ((world_a + world_b) * 0.5 - view.eye).length();
    let color = apply_fog(color, center_distance, fog_color, fog_near, fog_far);
    if color[3] == 0 {
        return None;
    }
    Some(StageDraw {
        tex,
        blend: blend_for_vm(vm),
        corners,
        uvs,
        color,
        depth,
    })
}

impl Default for ProjectedVertex {
    fn default() -> Self {
        Self {
            screen: Float2::default(),
            uv: Float2::default(),
            depth: 0.0,
        }
    }
}
