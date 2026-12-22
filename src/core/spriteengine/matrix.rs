//! Direct3D-style 4×4 matrices and camera projection helpers used by the
//! ANM rendering paths (`D3DXMatrix*`, `D3DXVec3Project`).

use crate::core::unsorted::types::Float3;

/// Row-major matrix in the Direct3D row-vector convention (`v * M`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::zero()
    }
}

impl Mat4 {
    pub const fn zero() -> Self {
        Self { m: [[0.0; 4]; 4] }
    }

    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// `AnmMatrixRuntime::SetIdentity`.
    pub fn set_identity(&mut self) -> &mut Self {
        *self = Self::identity();
        self
    }

    /// `D3DXMatrixMultiply`: row-vector composition `self * rhs`.
    pub fn multiply(self, rhs: Self) -> Self {
        let mut out = Self::zero();
        for row in 0..4 {
            for col in 0..4 {
                out.m[row][col] = self.m[row][0] * rhs.m[0][col]
                    + self.m[row][1] * rhs.m[1][col]
                    + self.m[row][2] * rhs.m[2][col]
                    + self.m[row][3] * rhs.m[3][col];
            }
        }
        out
    }

    /// `D3DXMatrixRotationX`.
    pub fn rotation_x(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, cos, sin, 0.0],
                [0.0, -sin, cos, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// `D3DXMatrixRotationY`.
    pub fn rotation_y(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self {
            m: [
                [cos, 0.0, -sin, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [sin, 0.0, cos, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// `D3DXMatrixRotationZ`.
    pub fn rotation_z(angle: f32) -> Self {
        let (sin, cos) = crate::core::unsorted::fmath::sin_cos_f(angle);
        Self {
            m: [
                [cos, sin, 0.0, 0.0],
                [-sin, cos, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Row-vector transform of a 3D vector (`D3DXVec3Transform` with implicit w = 1).
    pub fn transform_vec4(self, p: Float3) -> [f32; 4] {
        let x = p.x * self.m[0][0]
            + p.y * self.m[1][0]
            + p.z * self.m[2][0]
            + self.m[3][0];
        let y = p.x * self.m[0][1]
            + p.y * self.m[1][1]
            + p.z * self.m[2][1]
            + self.m[3][1];
        let z = p.x * self.m[0][2]
            + p.y * self.m[1][2]
            + p.z * self.m[2][2]
            + self.m[3][2];
        let w = p.x * self.m[0][3]
            + p.y * self.m[1][3]
            + p.z * self.m[2][3]
            + self.m[3][3];
        [x, y, z, w]
    }

    /// `D3DXMatrixLookAtLH` (left-handed, +Z forward).
    pub fn look_at_lh(eye: Float3, at: Float3, up: Float3) -> Self {
        let zaxis = (at - eye).normalize();
        let xaxis = cross(up, zaxis).normalize();
        let yaxis = cross(zaxis, xaxis);
        Self {
            m: [
                [xaxis.x, yaxis.x, zaxis.x, 0.0],
                [xaxis.y, yaxis.y, zaxis.y, 0.0],
                [xaxis.z, yaxis.z, zaxis.z, 0.0],
                [-dot(xaxis, eye), -dot(yaxis, eye), -dot(zaxis, eye), 1.0],
            ],
        }
    }

    /// `D3DXMatrixPerspectiveFovLH`.
    pub fn perspective_fov_lh(fov_y: f32, aspect: f32, zn: f32, zf: f32) -> Self {
        let height = 1.0 / libm::tanf(fov_y * 0.5);
        let width = if aspect != 0.0 { height / aspect } else { 0.0 };
        let range = zf - zn;
        let depth_scale = if range != 0.0 { zf / range } else { 0.0 };
        let depth_bias = if range != 0.0 { -zn * zf / range } else { 0.0 };
        Self {
            m: [
                [width, 0.0, 0.0, 0.0],
                [0.0, height, 0.0, 0.0],
                [0.0, 0.0, depth_scale, 1.0],
                [0.0, 0.0, depth_bias, 0.0],
            ],
        }
    }
}

fn dot(a: Float3, b: Float3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub fn cross(a: Float3, b: Float3) -> Float3 {
    Float3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// `D3DVIEWPORT8`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

impl Viewport {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            min_z: 0.0,
            max_z: 1.0,
        }
    }
}

/// The three native Supervisor viewports:
/// `[0]=(16,16,288,448)`, `[1]=(336,16,288,448)`, `[2]=(0,0,640,480)`.
pub const ANM_VIEWPORTS: [Viewport; 3] = [
    Viewport::new(16, 16, 288, 448),
    Viewport::new(336, 16, 288, 448),
    Viewport::new(0, 0, 640, 480),
];

/// `D3DXVec3Project`: project `point` through `world * view * projection`
/// and map clip coordinates into `viewport`.
pub fn project_vec3(
    point: Float3,
    viewport: &Viewport,
    projection: &Mat4,
    view: &Mat4,
    world: &Mat4,
) -> Float3 {
    let m = world.multiply(*view).multiply(*projection);
    let [x, y, z, w] = m.transform_vec4(point);
    let inv_w = if w != 0.0 { 1.0 / w } else { 1.0 / f32::EPSILON };
    let ndc_x = x * inv_w;
    let ndc_y = y * inv_w;
    let ndc_z = z * inv_w;
    Float3::new(
        (ndc_x + 1.0) * 0.5 * viewport.width as f32 + viewport.x as f32,
        (1.0 - ndc_y) * 0.5 * viewport.height as f32 + viewport.y as f32,
        ndc_z * (viewport.max_z - viewport.min_z) + viewport.min_z,
    )
}

/// Row-vector transform using only the 3×3 linear part (texture transforms).
pub fn transform_uv(matrix: &Mat4, u: f32, v: f32) -> [f32; 2] {
    let x = u * matrix.m[0][0] + v * matrix.m[1][0] + matrix.m[3][0];
    let y = u * matrix.m[0][1] + v * matrix.m[1][1] + matrix.m[3][1];
    [x, y]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    #[test]
    fn identity_and_rotations_match_row_vector_d3d() {
        let p = Float3::new(1.0, 2.0, 3.0);
        let v = Mat4::identity().transform_vec4(p);
        assert_eq!(v, [1.0, 2.0, 3.0, 1.0]);
        let rx = Mat4::rotation_x(std::f32::consts::FRAC_PI_2).transform_vec4(Float3::new(0.0, 1.0, 0.0));
        close(rx[1], 0.0);
        close(rx[2], 1.0);
        let rz = Mat4::rotation_z(std::f32::consts::FRAC_PI_2).transform_vec4(Float3::new(1.0, 0.0, 0.0));
        close(rz[0], 0.0);
        close(rz[1], 1.0);
        let ry = Mat4::rotation_y(std::f32::consts::FRAC_PI_2).transform_vec4(Float3::new(1.0, 0.0, 0.0));
        close(ry[0], 0.0);
        close(ry[2], -1.0);
    }

    #[test]
    fn look_at_and_perspective_project_screen_center() {
        let view = Mat4::look_at_lh(
            Float3::new(0.0, 0.0, -1000.0),
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(0.0, 1.0, 0.0),
        );
        let proj = Mat4::perspective_fov_lh(
            std::f32::consts::FRAC_PI_6,
            640.0 / 480.0,
            30.0,
            1800.0,
        );
        let vp = Viewport::new(0, 0, 640, 480);
        let p = project_vec3(Float3::default(), &vp, &proj, &view, &Mat4::identity());
        close(p.x, 320.0);
        close(p.y, 240.0);
        // View-space z = 1000: perspective depth is f*(z-near)/(z*(far-near)).
        close(
            p.z,
            (1000.0 - 30.0) / 1000.0 * 1800.0 / (1800.0 - 30.0),
        );
        let right = project_vec3(Float3::new(100.0, 0.0, 0.0), &vp, &proj, &view, &Mat4::identity());
        assert!(right.x > p.x);
        let up = project_vec3(Float3::new(0.0, 100.0, 0.0), &vp, &proj, &view, &Mat4::identity());
        assert!(up.y < p.y);
    }

    #[test]
    fn multiply_and_texture_transform() {
        let a = Mat4::rotation_z(std::f32::consts::FRAC_PI_2);
        let b = Mat4::rotation_x(std::f32::consts::FRAC_PI_2);
        let ab = a.multiply(b);
        let expected = b.transform_vec4(Float3::new(
            a.transform_vec4(Float3::new(1.0, 0.0, 0.0))[0],
            a.transform_vec4(Float3::new(1.0, 0.0, 0.0))[1],
            a.transform_vec4(Float3::new(1.0, 0.0, 0.0))[2],
        ));
        let got = ab.transform_vec4(Float3::new(1.0, 0.0, 0.0));
        for i in 0..4 {
            close(got[i], expected[i]);
        }
        let mut tex = Mat4::identity();
        tex.m[0][0] = 0.25;
        tex.m[1][1] = 0.5;
        tex.m[3][0] = 0.125;
        tex.m[3][1] = 0.75;
        let uv = transform_uv(&tex, 1.0, 1.0);
        close(uv[0], 0.375);
        close(uv[1], 1.25);
    }
}
