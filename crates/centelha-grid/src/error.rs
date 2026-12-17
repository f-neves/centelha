//! Os erros do motor: sempre um `enum`, nunca texto solto.

use std::fmt;

/// O que o motor recusa na entrada ou na conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridError {
    /// Coordenada fora de ±32.767 cm (o mapa vai até 655 m de lado).
    OutOfMap,
    /// Raio acima de 4.096 cm, ou negativo.
    BadRadius,
    /// Alcance negativo ou acima do maior que cabe no mapa.
    BadReach,
    /// Direção com os dois componentes zero.
    ZeroDirection,
    /// Uma conta passaria do tipo dela.
    Overflow,
    /// Muro com a base no topo ou acima dele.
    BadHeight,
    /// O `mapa.json` está errado (`map`).
    Map(crate::map::MapError),
}

impl fmt::Display for GridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfMap => f.write_str("fora do mapa"),
            Self::BadRadius => f.write_str("raio fora do limite"),
            Self::BadReach => f.write_str("alcance fora do limite"),
            Self::ZeroDirection => f.write_str("direção sem sentido"),
            Self::Overflow => f.write_str("conta fora do limite"),
            Self::BadHeight => f.write_str("altura fora do limite"),
            Self::Map(e) => write!(f, "mapa: {e}"),
        }
    }
}

impl std::error::Error for GridError {}
