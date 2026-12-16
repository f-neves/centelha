//! O motor do tabuleiro da mesa (Grid).
//!
//! Só inteiros: posição, altura e distância em centímetros (`i32`), contas intermediárias em `i64` e `i128`,
//! raiz quadrada inteira. Nenhum ponto flutuante, nenhum `HashMap` no estado, nenhuma conta que possa estourar
//! sem `checked_*`: o mesmo estado dá o mesmo resultado no nativo, no navegador e no Deno, conferido por hash.
//! O teste `tests/travas.rs` varre o código-fonte do crate e reprova `f32`, `f64`, `HashMap` e `HashSet`.
//!
//! As regras do campo de batalha que este crate aplica citam o seu número (CB1...) no comentário da função.
//! Elas ficam em `docs/grid/campo-de-batalha.md`; o motor só aplica regra que está lá ou no livro.

#![deny(clippy::float_arithmetic)]

pub mod area;
pub mod error;
pub mod geometry;
pub mod hash;
pub mod path;
pub mod rules;

pub use error::GridError;
pub use geometry::{Dir, Frac, Point, Shape, Side};
