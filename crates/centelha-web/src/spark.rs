//! A geometria da faísca da marca, num lugar só (`src/lib/centelha-spark.ts`
//! do site atual): o gerador a desenha no topo das páginas
//! (`site::pages::Spark`). O símbolo da ficha é o do `centelha-simbolo`.
//!
//! Seis losangos em torno de (512, 512), respirando entre o anel fechado
//! (`VALE`) e as pétalas soltas (`PICO`), com os mesmos extremos.

/// Gap 50, curta 100: anel sólido, pétalas encostadas.
pub const VALE: &str = "M 512.00 462.00 L 627.47 262.00 L 512.00 62.00 L 396.53 262.00 Z \
M 555.30 487.00 L 786.24 487.00 L 901.71 287.00 L 670.77 287.00 Z \
M 555.30 537.00 L 670.77 737.00 L 901.71 737.00 L 786.24 537.00 Z \
M 512.00 562.00 L 396.53 762.00 L 512.00 962.00 L 627.47 762.00 Z \
M 468.70 537.00 L 237.76 537.00 L 122.29 737.00 L 353.23 737.00 Z \
M 468.70 487.00 L 353.23 287.00 L 122.29 287.00 L 237.76 487.00 Z";

/// Gap 100, curta 70: pétalas soltas e afiladas.
pub const PICO: &str = "M 512.00 412.00 L 582.73 237.00 L 512.00 62.00 L 441.27 237.00 Z \
M 598.60 462.00 L 785.52 435.75 L 901.71 287.00 L 714.79 313.25 Z \
M 598.60 562.00 L 714.79 710.75 L 901.71 737.00 L 785.52 588.25 Z \
M 512.00 612.00 L 441.27 787.00 L 512.00 962.00 L 582.73 787.00 Z \
M 425.40 562.00 L 238.48 588.25 L 122.29 737.00 L 309.21 710.75 Z \
M 425.40 462.00 L 309.21 313.25 L 122.29 287.00 L 238.48 435.75 Z";

pub const VIEWBOX: &str = "122.29 62 779.42 900";

/// Um par de tempos só, para a forma e para a escala.
pub const DUR: &str = "5s";
pub const KEY_TIMES: &str = "0;0.5;1";
pub const KEY_SPLINES: &str = "0.4 0 0.6 1;0.4 0 0.6 1";
