//! Shared TH09 value types: vectors, colours, angles, modes and difficulty.

pub use std::f32::consts::PI;

pub const TWO_PI: f32 = 6.283_185_5;

pub const fn wrap_add(mut a: f32, b: f32) -> f32 {
    a += b;
    let mut i = 0;
    while a > PI {
        a -= TWO_PI;
        if i > 16 {
            break;
        }
        i += 1;
    }
    while a < -PI {
        a += TWO_PI;
        if i > 16 {
            break;
        }
        i += 1;
    }
    a
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Angle(pub f32);

impl Angle {
    #[must_use]
    pub fn wrap_add(self, d: f32) -> Self {
        Self(wrap_add(self.0, d))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float2 {
    pub x: f32,
    pub y: f32,
}

impl Float2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Float3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub const fn from_array(v: [f32; 3]) -> Self {
        Self {
            x: v[0],
            y: v[1],
            z: v[2],
        }
    }
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn length(self) -> f32 {
        libm::sqrtf(self.length_sq())
    }
    pub fn normalize(self) -> Self {
        let len = self.length();
        if len == 0.0 {
            self
        } else {
            let inv = 1.0 / len;
            Self::new(self.x * inv, self.y * inv, self.z * inv)
        }
    }
    pub fn from_angle_magnitude(angle: f32, magnitude: f32) -> Self {
        Self::new(
            libm::cosf(angle) * magnitude,
            libm::sinf(angle) * magnitude,
            0.0,
        )
    }
}

impl std::ops::Add for Float3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}
impl std::ops::Sub for Float3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}
impl std::ops::Mul<f32> for Float3 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}
impl std::ops::Div<f32> for Float3 {
    type Output = Self;
    fn div(self, s: f32) -> Self {
        let inv = 1.0 / s;
        Self::new(self.x * inv, self.y * inv, self.z * inv)
    }
}
impl std::ops::AddAssign for Float3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}
impl std::ops::SubAssign for Float3 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

/// D3DCOLOR 0xAARRGGBB stored little-endian B,G,R,A.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct D3dColor(pub u32);

impl D3dColor {
    pub const fn from_bgra(c: [u8; 4]) -> Self {
        Self(u32::from_le_bytes(c))
    }
    pub const fn to_bgra(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }
    pub const fn a(self) -> u8 {
        self.0.to_le_bytes()[3]
    }
    pub const fn r(self) -> u8 {
        self.0.to_le_bytes()[2]
    }
    pub const fn g(self) -> u8 {
        self.0.to_le_bytes()[1]
    }
    pub const fn b(self) -> u8 {
        self.0.to_le_bytes()[0]
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Difficulty {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
}

impl TryFrom<i32> for Difficulty {
    type Error = i32;
    fn try_from(v: i32) -> Result<Self, i32> {
        Ok(match v {
            0 => Self::Easy,
            1 => Self::Normal,
            2 => Self::Hard,
            3 => Self::Lunatic,
            4 => Self::Extra,
            _ => return Err(v),
        })
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SupervisorState {
    Exit = -1,
    Init = 0,
    MainMenu = 1,
    GameManager = 2,
    GameManagerReinit = 3,
    RestartApp = 4,
    ReturnToTitle5 = 5,
    MainMenuReload = 6,
    GameToMainMenuReload = 7,
    ReturnToTitle8 = 8,
    Ending = 9,
    GameStageTransition10 = 10,
    GameStageTransition11 = 11,
    GameStageTransition12 = 12,
    GameStageTransition13 = 13,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameMode {
    Story = 0,
    Extra = 1,
    Match = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_and_vectors() {
        let a = wrap_add(PI, 0.5);
        assert!((a - (-PI + 0.5)).abs() < 0.001, "{a}");
        let v = Float3::new(3.0, 4.0, 0.0);
        assert_eq!(v.length(), 5.0);
        let n = Float3::new(0.0, 2.0, 0.0).normalize();
        assert_eq!(n, Float3::new(0.0, 1.0, 0.0));
        let c = D3dColor::from_bgra([0x11, 0x22, 0x33, 0x44]);
        assert_eq!((c.b(), c.g(), c.r(), c.a()), (0x11, 0x22, 0x33, 0x44));
    }
}
