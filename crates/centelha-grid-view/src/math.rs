//! A matemática do desenho, em `f32`: vetor de três, matriz 4 × 4 (colunas em sequência, como o WebGL lê),
//! perspectiva, olhar para um ponto, produto e inversa. Seno, cosseno e tangente pela `libm`.
//!
//! Com a feature `glam`, a perspectiva, o olhar, o produto e a inversa passam pelo `glam` (tarefa G003, item 9),
//! com a mesma interface: só para comparar o tamanho do pacote. O resto do crate não sabe qual das duas roda.
//!
//! Nada daqui entra no motor: o ponto do chão sai do clique em `f32` e é arredondado para centímetro antes.

use core::ops::{Add, Mul, Neg, Sub};

/// Um vetor de três `f32` (metros no mundo: x para o leste, y para cima, z para o sul).
/// `v` preso entre `lo` e `hi`, sem o pânico de `f32::clamp` (que formata os limites com `Debug` e traz a
/// formatação de ponto flutuante para o WebAssembly). Com `lo > hi`, fica `hi`.
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f32 {
        libm::sqrtf(self.dot(self))
    }

    /// O vetor com comprimento 1 (o nulo fica nulo).
    pub fn normalize(self) -> Self {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

pub fn sin(a: f32) -> f32 {
    libm::sinf(a)
}

pub fn cos(a: f32) -> f32 {
    libm::cosf(a)
}

pub fn atan2(y: f32, x: f32) -> f32 {
    libm::atan2f(y, x)
}

pub fn sqrt(v: f32) -> f32 {
    libm::sqrtf(v)
}

/// Uma matriz 4 × 4 com as colunas em sequência (`m[coluna * 4 + linha]`), como o `uniformMatrix4fv` lê.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [f32; 16]);

impl Mat4 {
    pub const IDENTITY: Self = Self([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// O ponto `(x, y, z, w)` multiplicado pela matriz.
    pub fn transform(&self, v: [f32; 4]) -> [f32; 4] {
        let m = &self.0;
        let mut out = [0.0; 4];
        for (r, o) in out.iter_mut().enumerate() {
            *o = m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r] * v[3];
        }
        out
    }
}

#[cfg(not(feature = "glam"))]
impl Mat4 {
    /// A perspectiva do OpenGL (profundidade de -1 a 1), com o campo vertical em radianos.
    pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / libm::tanf(fovy * 0.5);
        let mut m = [0.0; 16];
        m[0] = f / aspect;
        m[5] = f;
        m[10] = (far + near) / (near - far);
        m[11] = -1.0;
        m[14] = 2.0 * far * near / (near - far);
        Self(m)
    }

    /// A vista de quem está em `eye` olhando para `target`, com `up` para cima.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let f = (target - eye).normalize();
        let s = f.cross(up).normalize();
        let u = s.cross(f);
        Self([
            s.x,
            u.x,
            -f.x,
            0.0,
            s.y,
            u.y,
            -f.y,
            0.0,
            s.z,
            u.z,
            -f.z,
            0.0,
            -s.dot(eye),
            -u.dot(eye),
            f.dot(eye),
            1.0,
        ])
    }

    /// `self × o`.
    pub fn mul(&self, o: &Self) -> Self {
        let (a, b) = (&self.0, &o.0);
        let mut m = [0.0; 16];
        for c in 0..4 {
            for r in 0..4 {
                m[c * 4 + r] = a[r] * b[c * 4]
                    + a[4 + r] * b[c * 4 + 1]
                    + a[8 + r] * b[c * 4 + 2]
                    + a[12 + r] * b[c * 4 + 3];
            }
        }
        Self(m)
    }

    /// A inversa, pelos cofatores; `None` se a matriz não tem inversa.
    pub fn inverse(&self) -> Option<Self> {
        let m = &self.0;
        let mut inv = [0.0f32; 16];
        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
            + m[9] * m[7] * m[14]
            + m[13] * m[6] * m[11]
            - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
            - m[8] * m[7] * m[14]
            - m[12] * m[6] * m[11]
            + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
            + m[8] * m[7] * m[13]
            + m[12] * m[5] * m[11]
            - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
            - m[8] * m[6] * m[13]
            - m[12] * m[5] * m[10]
            + m[12] * m[6] * m[9];
        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
            - m[9] * m[3] * m[14]
            - m[13] * m[2] * m[11]
            + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
            + m[8] * m[3] * m[14]
            + m[12] * m[2] * m[11]
            - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
            - m[8] * m[3] * m[13]
            - m[12] * m[1] * m[11]
            + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
            + m[8] * m[2] * m[13]
            + m[12] * m[1] * m[10]
            - m[12] * m[2] * m[9];
        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
            + m[5] * m[3] * m[14]
            + m[13] * m[2] * m[7]
            - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
            - m[4] * m[3] * m[14]
            - m[12] * m[2] * m[7]
            + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
            + m[4] * m[3] * m[13]
            + m[12] * m[1] * m[7]
            - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
            - m[4] * m[2] * m[13]
            - m[12] * m[1] * m[6]
            + m[12] * m[2] * m[5];
        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
            - m[5] * m[3] * m[10]
            - m[9] * m[2] * m[7]
            + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
            + m[4] * m[3] * m[10]
            + m[8] * m[2] * m[7]
            - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
            - m[4] * m[3] * m[9]
            - m[8] * m[1] * m[7]
            + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
            + m[4] * m[2] * m[9]
            + m[8] * m[1] * m[6]
            - m[8] * m[2] * m[5];
        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let k = 1.0 / det;
        for v in &mut inv {
            *v *= k;
        }
        Some(Self(inv))
    }
}

#[cfg(feature = "glam")]
impl Mat4 {
    fn g(&self) -> glam::Mat4 {
        glam::Mat4::from_cols_array(&self.0)
    }

    fn v(v: Vec3) -> glam::Vec3 {
        glam::Vec3::new(v.x, v.y, v.z)
    }

    pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self(glam::camera::rh::proj::opengl::perspective(fovy, aspect, near, far).to_cols_array())
    }

    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        Self(
            glam::camera::rh::view::look_at_mat4(Self::v(eye), Self::v(target), Self::v(up))
                .to_cols_array(),
        )
    }

    pub fn mul(&self, o: &Self) -> Self {
        Self((self.g() * o.g()).to_cols_array())
    }

    pub fn inverse(&self) -> Option<Self> {
        let g = self.g();
        let det = g.determinant();
        (det != 0.0 && det.is_finite()).then(|| Self(g.inverse().to_cols_array()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn inverse_times_matrix_is_identity() {
        let p = Mat4::perspective(0.8, 1.5, 0.5, 200.0);
        let v = Mat4::look_at(
            Vec3::new(3.0, 9.0, 12.0),
            Vec3::new(10.0, 0.0, 5.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let m = p.mul(&v);
        // Sem inversa, NaN em tudo: a comparação abaixo reprova.
        let i = m.inverse().map_or(Mat4([f32::NAN; 16]), |inv| inv.mul(&m));
        for (k, (a, b)) in i.0.iter().zip(Mat4::IDENTITY.0.iter()).enumerate() {
            assert!((a - b).abs() < 1e-3, "posição {k}: {a} contra {b}");
        }
    }

    #[test]
    fn look_at_puts_the_target_in_front() {
        let v = Mat4::look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::default(),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let p = v.transform([0.0, 0.0, 0.0, 1.0]);
        assert!(close(p[0], 0.0) && close(p[1], 0.0) && close(p[2], -5.0));
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        assert_eq!(Mat4([0.0; 16]).inverse(), None);
    }
}
