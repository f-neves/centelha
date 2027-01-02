//! A câmera do Grid: gira em volta de um ponto do chão, inclina de 20° a 75° (plano §6.5: sem olhar reto de
//! cima, onde o cartão em pé vira um risco) e aproxima com limites. Dá a matriz do desenho, o vetor da direita
//! (o giro dos cartões) e o raio de um ponto da tela (o clique).

use crate::math::{Mat4, Vec3, clamp, cos, sin};

/// A menor e a maior inclinação, em graus (plano §6.5).
pub const PITCH_MIN_DEG: f32 = 20.0;
pub const PITCH_MAX_DEG: f32 = 75.0;
/// A menor e a maior distância até o ponto olhado, em metros.
pub const DISTANCE_MIN: f32 = 3.0;
pub const DISTANCE_MAX: f32 = 45.0;
/// O campo de visão vertical, em graus.
pub const FOV_DEG: f32 = 45.0;
/// Os planos de corte, em metros (o próximo o mais longe possível: menos briga de profundidade).
pub const NEAR: f32 = 0.5;
pub const FAR: f32 = 200.0;

pub fn radians(deg: f32) -> f32 {
    deg * core::f32::consts::PI / 180.0
}

/// Um raio no mundo: a origem e a direção, de comprimento 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// O ponto olhado, no chão.
    pub target: Vec3,
    /// O giro em volta do eixo vertical, em radianos.
    pub yaw: f32,
    /// A inclinação, em radianos, sempre entre [`PITCH_MIN_DEG`] e [`PITCH_MAX_DEG`].
    pub pitch: f32,
    /// A distância até o ponto olhado, em metros.
    pub distance: f32,
    /// Largura sobre altura da tela.
    pub aspect: f32,
    /// Até onde o ponto olhado pode ir: (x mínimo, z mínimo, x máximo, z máximo), em metros.
    pub bounds: [f32; 4],
}

impl Camera {
    /// Põe a câmera onde ela estava, dentro dos limites. Um número que não é número não muda nada.
    pub fn restore(&mut self, x: f32, z: f32, yaw: f32, pitch: f32, distance: f32) {
        if ![x, z, yaw, pitch, distance].iter().all(|v| v.is_finite()) {
            return;
        }
        let [x0, z0, x1, z1] = self.bounds;
        self.target.x = clamp(x, x0, x1);
        self.target.z = clamp(z, z0, z1);
        self.yaw = yaw;
        self.pitch = clamp(pitch, radians(PITCH_MIN_DEG), radians(PITCH_MAX_DEG));
        self.distance = clamp(distance, DISTANCE_MIN, DISTANCE_MAX);
    }

    /// A câmera inicial, olhando o centro do mapa de `w` × `h` metros.
    pub fn new(w: f32, h: f32, aspect: f32) -> Self {
        Self {
            target: Vec3::new(w * 0.5, 0.0, h * 0.5),
            yaw: 0.5,
            pitch: radians(50.0),
            distance: 24.0,
            aspect,
            bounds: [0.0, 0.0, w, h],
        }
    }

    /// Onde a câmera está.
    pub fn eye(&self) -> Vec3 {
        let (cp, sp) = (cos(self.pitch), sin(self.pitch));
        self.target + Vec3::new(sin(self.yaw) * cp, sp, cos(self.yaw) * cp) * self.distance
    }

    /// A direção da direita na tela, no plano do chão: é o giro dos cartões em pé. Sai do giro, e não da matriz
    /// de visão, para continuar definida em qualquer inclinação.
    pub fn right(&self) -> Vec3 {
        Vec3::new(cos(self.yaw), 0.0, -sin(self.yaw))
    }

    /// De onde ela olha, para os cartões.
    pub fn sight(&self) -> crate::perch::Eye {
        crate::perch::Eye {
            at: self.eye(),
            right: self.right(),
        }
    }

    /// A frente no plano do chão (para onde a câmera olha, sem a inclinação).
    pub fn forward(&self) -> Vec3 {
        Vec3::new(-sin(self.yaw), 0.0, -cos(self.yaw))
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at(self.eye(), self.target, Vec3::new(0.0, 1.0, 0.0))
    }

    pub fn projection(&self) -> Mat4 {
        Mat4::perspective(radians(FOV_DEG), self.aspect, NEAR, FAR)
    }

    /// Projeção vezes vista: a matriz do desenho.
    pub fn view_proj(&self) -> Mat4 {
        self.projection().mul(&self.view())
    }

    /// Gira e inclina, presa aos limites.
    pub fn orbit(&mut self, dyaw: f32, dpitch: f32) {
        self.yaw = (self.yaw + dyaw) % core::f32::consts::TAU;
        self.pitch = clamp(
            self.pitch + dpitch,
            radians(PITCH_MIN_DEG),
            radians(PITCH_MAX_DEG),
        );
    }

    /// Aproxima (`factor` < 1) ou afasta (`factor` > 1), presa aos limites.
    pub fn zoom(&mut self, factor: f32) {
        self.distance = clamp(self.distance * factor, DISTANCE_MIN, DISTANCE_MAX);
    }

    /// Arrasta o chão: `dx` e `dy` em pixels da tela, de altura `screen_h`.
    pub fn pan(&mut self, dx: f32, dy: f32, screen_h: f32) {
        let k = self.distance / screen_h.max(1.0);
        let moved = self.target - self.right() * (dx * k) + self.forward() * (dy * k);
        let [x0, z0, x1, z1] = self.bounds;
        self.target = Vec3::new(
            clamp(moved.x, x0, x1),
            self.target.y,
            clamp(moved.z, z0, z1),
        );
    }

    /// Leva o ponto `p` para dentro da tela, se ele está fora dela ou na beira, sem andar mais que isso. Diz se andou.
    #[cfg(feature = "mesa")]
    pub fn bring(&mut self, p: Vec3) -> bool {
        // o que ainda se vê bem, e onde o ponto fica quando a câmera anda
        const SEEN: f32 = 0.9;
        const EDGE: f32 = 0.85;
        let by = match self.project(p) {
            Some((x, y)) if x.abs() <= SEEN && y.abs() <= SEEN => return false,
            // o ponto do mundo que está agora onde `p` deve ficar, na altura dele
            Some((x, y)) => self
                .ray(clamp(x, -EDGE, EDGE), clamp(y, -EDGE, EDGE))
                .filter(|r| r.dir.y < 0.0)
                .map(|r| p - r.at((p.y - r.origin.y) / r.dir.y)),
            None => None,
        };
        let to = by.map_or(p, |by| self.target + by);
        let was = self.target;
        let [x0, z0, x1, z1] = self.bounds;
        self.target.x = clamp(to.x, x0, x1);
        self.target.z = clamp(to.z, z0, z1);
        self.target != was
    }

    /// A pinça: um dedo parado em `still` e o outro indo de `from` a `to`, em pixels da tela de altura `screen_h`. A distância
    /// entre os dois aproxima ou afasta, e o meio deles arrasta o chão.
    pub fn pinch(&mut self, still: (f64, f64), from: (f64, f64), to: (f64, f64), screen_h: f32) {
        // dois dedos quase juntos não dão um salto
        let apart = |p: (f64, f64)| libm::hypot(p.0 - still.0, p.1 - still.1).max(24.0);
        self.zoom((apart(from) / apart(to)) as f32);
        let half = |a: f64, b: f64| ((b - a) * 0.5) as f32;
        self.pan(half(from.0, to.0), half(from.1, to.1), screen_h);
    }

    /// O raio que sai do ponto da tela em coordenadas normalizadas (-1 a 1, y para cima).
    pub fn ray(&self, ndc_x: f32, ndc_y: f32) -> Option<Ray> {
        let inv = self.view_proj().inverse()?;
        let a = inv.transform([ndc_x, ndc_y, -1.0, 1.0]);
        let b = inv.transform([ndc_x, ndc_y, 1.0, 1.0]);
        if a[3] == 0.0 || b[3] == 0.0 {
            return None;
        }
        let near = Vec3::new(a[0] / a[3], a[1] / a[3], a[2] / a[3]);
        let far = Vec3::new(b[0] / b[3], b[1] / b[3], b[2] / b[3]);
        Some(Ray {
            origin: near,
            dir: (far - near).normalize(),
        })
    }

    /// O ponto do mundo na tela, em coordenadas normalizadas, e se está na frente da câmera.
    pub fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        let c = self.view_proj().transform([p.x, p.y, p.z, 1.0]);
        (c[3] > 0.0).then(|| (c[0] / c[3], c[1] / c[3]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "mesa")]
    #[test]
    fn a_piece_out_of_sight_comes_to_the_edge_and_no_further() {
        // a tela em pé corta os lados do mapa
        let start = Camera::new(20.0, 15.0, 0.5);
        let mut c = start;
        assert!(!c.bring(start.target));
        assert_eq!(c, start);
        for (x, z) in [(1.0, 14.0), (19.0, 1.0), (19.0, 14.0), (1.0, 1.0)] {
            let p = Vec3::new(x, 0.9, z);
            let out = |c: &Camera| {
                let (x, y) = c.project(p).unwrap();
                x.abs().max(y.abs())
            };
            let mut c = start;
            let was = out(&c);
            assert_eq!(c.bring(p), was > 0.9, "{p:?}");
            if was > 0.9 {
                assert!((out(&c) - 0.85).abs() < 1e-3, "{p:?}: {}", out(&c));
            }
            // só o ponto olhado anda
            assert_eq!(
                Camera {
                    target: start.target,
                    ..c
                },
                start
            );
            assert!(!c.bring(p));
        }
    }

    #[test]
    fn two_fingers_zoom_by_their_distance_and_drag_by_their_middle() {
        let start = Camera::new(20.0, 15.0, 1.0);
        // afastar os dedos ao dobro aproxima à metade da distância
        let mut c = start;
        c.pinch((0.0, 0.0), (100.0, 0.0), (200.0, 0.0), 400.0);
        assert!((c.distance - start.distance / 2.0).abs() < 1e-3);
        // o dedo que gira em volta do outro não aproxima, e o meio leva o chão
        let mut c = start;
        c.pinch((0.0, 0.0), (100.0, 0.0), (0.0, 100.0), 400.0);
        assert!((c.distance - start.distance).abs() < 1e-3);
        let mut by_hand = start;
        by_hand.pan(-50.0, 50.0, 400.0);
        assert_eq!(c.target, by_hand.target);
        // quase juntos, contam como a 24 pixels: nada de salto
        let mut c = start;
        c.pinch((0.0, 0.0), (0.0, 0.0), (30.0, 0.0), 400.0);
        assert!((c.distance - start.distance * 0.8).abs() < 1e-3);
    }

    #[test]
    fn the_saved_camera_comes_back_inside_the_limits() {
        let mut c = Camera::new(10.0, 10.0, 1.6);
        c.orbit(0.3, 0.1);
        c.zoom(0.5);
        let was = c;
        let mut d = Camera::new(10.0, 10.0, 1.6);
        d.restore(c.target.x, c.target.z, c.yaw, c.pitch, c.distance);
        assert_eq!(d, was);
        d.restore(f32::NAN, 1.0, 0.0, 1.0, 5.0);
        assert_eq!(d, was);
        d.restore(1e9, -1e9, 0.0, 9.0, 1e9);
        assert_eq!(d.distance, DISTANCE_MAX);
        assert_eq!(d.pitch, radians(PITCH_MAX_DEG));
        assert_eq!((d.target.x, d.target.z), (d.bounds[2], d.bounds[1]));
    }

    #[test]
    fn pitch_stays_between_20_and_75_degrees() {
        let mut c = Camera::new(30.0, 20.0, 1.5);
        c.orbit(0.0, 10.0);
        assert!((c.pitch - radians(PITCH_MAX_DEG)).abs() < 1e-6);
        c.orbit(0.0, -10.0);
        assert!((c.pitch - radians(PITCH_MIN_DEG)).abs() < 1e-6);
        c.zoom(100.0);
        assert!((c.distance - DISTANCE_MAX).abs() < 1e-6);
        c.zoom(0.001);
        assert!((c.distance - DISTANCE_MIN).abs() < 1e-6);
    }

    #[test]
    fn the_center_ray_hits_the_target() {
        let c = Camera::new(30.0, 20.0, 1.5);
        let r = c.ray(0.0, 0.0);
        let Some(r) = r else {
            return assert!(r.is_some(), "o raio do centro existe");
        };
        // O raio do centro passa pelo ponto olhado.
        let t = (c.target - r.origin).dot(r.dir);
        let gap = (r.at(t) - c.target).length();
        assert!(gap < 1e-3, "o raio do centro passa a {gap} m do alvo");
    }

    #[test]
    fn right_matches_the_screen_right() {
        let c = Camera::new(30.0, 20.0, 1.5);
        let p = c.target + c.right();
        let s = c.project(p);
        assert!(s.is_some_and(|(x, y)| x > 0.0 && y.abs() < 1e-3), "{s:?}");
    }
}
