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
}

impl fmt::Display for GridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfMap => "fora do mapa",
            Self::BadRadius => "raio fora do limite",
            Self::BadReach => "alcance fora do limite",
            Self::ZeroDirection => "direção sem sentido",
            Self::Overflow => "conta fora do limite",
        })
    }
}

impl std::error::Error for GridError {}
