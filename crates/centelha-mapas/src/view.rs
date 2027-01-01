//! A câmera do editor: o mapa visto de cima, em cm, na tela, em pixels.

/// O zoom, em pixels por cm, de longe e de perto.
const SCALE_MIN: f64 = 0.02;
const SCALE_MAX: f64 = 4.0;
/// A borda em volta do mapa quando ele cabe inteiro na tela, em pixels.
const MARGIN: f64 = 24.0;

/// Onde o mapa está na tela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Pixels por cm.
    pub scale: f64,
    /// Onde cai o canto (0, 0) do mapa, em pixels.
    pub x: f64,
    pub y: f64,
}

impl View {
    /// O mapa inteiro, no meio da tela de `screen` pixels.
    pub fn fit(map: (i32, i32), screen: (f64, f64)) -> Self {
        let (w, h) = (f64::from(map.0.max(1)), f64::from(map.1.max(1)));
        let room = |s: f64, size: f64| (s - 2.0 * MARGIN).max(1.0) / size;
        let scale = room(screen.0, w)
            .min(room(screen.1, h))
            .clamp(SCALE_MIN, SCALE_MAX);
        Self {
            scale,
            x: (screen.0 - w * scale) / 2.0,
            y: (screen.1 - h * scale) / 2.0,
        }
    }

    /// O ponto do mapa, em cm, sob o pixel.
    pub fn map(&self, (x, y): (f64, f64)) -> (f64, f64) {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }

    /// Anda com o mapa, em pixels.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }

    /// Aproxima (`by` maior que 1) ou afasta, com o ponto do mapa sob o pixel `at` parado.
    pub fn zoom(&mut self, at: (f64, f64), by: f64) {
        let (mx, my) = self.map(at);
        self.scale = (self.scale * by).clamp(SCALE_MIN, SCALE_MAX);
        self.x = at.0 - mx * self.scale;
        self.y = at.1 - my * self.scale;
    }

    /// Quantos cm do mapa há em `px` pixels.
    pub fn reach(&self, px: f64) -> f64 {
        px / self.scale
    }
}
