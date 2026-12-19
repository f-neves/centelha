//! Sonda S4 do Grid (tarefa G004): o editor de mapas e a compilação, fora do `main`.
//!
//! - `geom`: contas em inteiros (área, distância a segmento).
//! - `brush`: o pincel que vira polígono.
//! - `codec`: o compilado em binário e em JSON, e o hash.
//! - `editor`: o estado do editor e o desfazer.
//! - `cut`: cortar porta ou janela num trecho de muro.
//! - `sample`: os mapas sintéticos das medidas.
//! - `snap`: o encaixe do ponteiro.
//! - `uvtt`: a importação UVTT.
//! - `compile`: regiões limpas por camada, muros inflados por raio de peça, triangulação.

pub mod brush;
pub mod codec;
pub mod compile;
pub mod cut;
pub mod editor;
pub mod geom;
pub mod sample;
pub mod snap;
pub mod uvtt;
