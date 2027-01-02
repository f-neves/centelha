//! Os mapas do Mestre (ADR 0023): o desenho que ele edita, sem a tela.
//!
//! O **desenho** ([`Drawing`]) é o que se guarda e se edita, e pode estar incompleto. O **mapa** é o `mapa.json` que o combate
//! usa, e sai do desenho já conferido pelo motor ([`make::combat_text`]). No `mapa.json` a porta é um pedaço do muro; no
//! desenho o muro é um só, com as aberturas dentro dele, para a porta poder andar.
//!
//! - [`drawing`]: o desenho e as partes dele.
//! - [`file`](mod@file): o texto do desenho, ida e volta. O que o editor não conhece tranca o desenho: abre só para ver.
//! - [`make`]: do desenho para o `mapa.json`, e de volta.
//! - [`check`](mod@check): o que está errado, e em que parte.
//! - [`edit`]: o que as ferramentas fazem.
//! - [`objects`]: a mesa, o caixote e os outros, e o tamanho de cada um.
//! - [`snap`](mod@snap): o encaixe do ponteiro.
//! - [`editor`]: o desenho aberto, com desfazer, refazer e a tranca.
//! - [`guide`]: a imagem do Mestre por baixo do desenho.
//! - [`hit`]: o que está sob o ponteiro.
//! - [`board`]: a ferramenta na mão e o gesto pela metade.
//! - [`view`]: a câmera.
//!
//! **Sigilo:** o nome do mapa vai ao navegador do jogador. Por isso o texto do combate não leva o nome do desenho, nem a fonte,
//! nem a licença: quem o faz nem recebe o nome. A imagem do Mestre também não vai.

pub mod board;
pub mod check;
pub mod drawing;
pub mod edit;
pub mod editor;
pub mod file;
pub mod guide;
pub mod hit;
pub mod make;
pub mod objects;
pub mod snap;
pub mod view;

pub use board::{Board, Shown, Tool};
pub use check::{Problem, Trouble, Warning, check};
pub use drawing::{Drawing, DrawnWall, Gap, Part};
pub use editor::Editor;
pub use file::{Opened, Unreadable};
pub use guide::Guide;
