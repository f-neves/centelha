//! O motor do tabuleiro da mesa (Grid).
//!
//! Só inteiros: posição, altura e distância em centímetros (`i32`), contas intermediárias em `i64` e `i128`,
//! raiz quadrada inteira. Nenhum ponto flutuante, nenhum `HashMap` no estado, nenhuma conta que possa estourar
//! sem `checked_*`: o mesmo estado dá o mesmo resultado no nativo, no navegador e no Deno, conferido por hash.
//! O teste `tests/travas.rs` varre o código-fonte do crate e reprova `f32`, `f64`, `HashMap` e `HashSet`.
//!
//! As regras do campo de batalha (como o tabuleiro mede o que o livro diz, ADR 0015, item 9) citam o seu número
//! (CB1...) no comentário da função que as aplica, com a decisão do autor; o motor só aplica regra decidida.

#![deny(clippy::float_arithmetic)]

pub mod area;
pub mod board;
pub mod climb;
pub mod clock;
mod codec;
pub mod compiled;
pub mod door;
pub mod elevation;
pub mod error;
pub mod geometry;
pub mod ground;
pub mod hash;
mod json;
pub mod known;
pub mod low;
pub mod map;
pub mod path;
pub mod rules;
mod run;
pub mod sight;
pub mod stance;
pub mod tick;
pub mod timing;
pub mod way;
pub mod wounds;

pub use error::GridError;
pub use geometry::{Dir, Frac, Point, Shape, Side};
