//! Regras puras do jogo: ficha, criaturas, combate, tempo, Artes e a lógica do Grid. Sem IO.
//!
//! Mesma entrada, mesma saída que o motor TypeScript do site atual (paridade).
//! As referências de paridade moram em `tests/parity/` na raiz do repositório.

pub mod arts_fmt;
pub mod bestiary_card;
pub mod bestiary_editor;
pub mod bestiary_page;
mod bestiary_powers;
pub mod bestiary_source;
pub mod card_text;
pub mod casting;
pub mod character;
pub mod collate;
pub mod creature;
pub mod dice;
pub mod js;
pub mod js_regex;
pub mod rng;
pub mod sheet;
pub mod strike;
pub mod technique;
pub mod timeline;
mod zod_like;
