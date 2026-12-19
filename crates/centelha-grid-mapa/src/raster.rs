//! O tamanho da imagem do mapa (passo 1 da S4): até `MAX_SIDE` px no lado maior e de 100 a 150 px por metro.

/// O maior lado aceito, em px.
pub const MAX_SIDE: u32 = 4096;

/// A densidade máxima, em px por metro.
pub const MAX_DENSITY: f64 = 150.0;

/// A densidade mínima recomendada, em px por metro.
pub const MIN_DENSITY: f64 = 100.0;

/// O lado de saída para caber em `MAX_SIDE` e, com `max_px_per_cm` dado, na densidade máxima.
pub fn target_size(w: u32, h: u32, cm_per_px: Option<f64>) -> (u32, u32) {
    let mut f = (f64::from(MAX_SIDE) / f64::from(w.max(h).max(1))).min(1.0);
    if let Some(c) = cm_per_px {
        // px por metro = 100 / c
        let density = 100.0 / c;
        if density > MAX_DENSITY {
            f = f.min(MAX_DENSITY / density);
        }
    }
    (
        ((f64::from(w) * f).round() as u32).max(1),
        ((f64::from(h) * f).round() as u32).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_fits_the_side_and_the_density() {
        assert_eq!(target_size(8192, 4096, None), (4096, 2048));
        assert_eq!(target_size(2000, 1000, None), (2000, 1000));
        // 1 px por cm é 100 px/m: fica; 0,5 cm por px é 200 px/m: vai a 150
        assert_eq!(target_size(2000, 1000, Some(1.0)), (2000, 1000));
        assert_eq!(target_size(2000, 1000, Some(0.5)), (1500, 750));
    }
}
