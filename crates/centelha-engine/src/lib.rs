//! Regras puras do jogo: ficha, criaturas, combate, tempo, Artes e a lógica do Grid. Sem IO.
//!
//! Mesma entrada, mesma saída que o motor TypeScript do site atual (paridade).
//! As referências de paridade moram em `tests/parity/` na raiz do repositório.

// Etapa 3 dos lints (ADR 0008): o grupo `pedantic` do clippy vale neste crate,
// com as quatro lints que a ADR deixa de fora. O grupo é ligado aqui porque o
// `[lints] workspace = true` do Cargo.toml não aceita acréscimo por crate.
// Paridade: nenhuma correção muda uma conta; o que repete o JavaScript leva
// `#[expect(lint, reason)]` com o motivo, e nunca `mul_add`.
#![deny(clippy::pedantic)]
#![allow(
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

pub mod arts_fmt;
pub mod bestiary_card;
pub mod bestiary_editor;
pub mod bestiary_page;
mod bestiary_powers;
pub mod bestiary_source;
pub mod body;
pub mod card_text;
pub mod casting;
pub mod character;
pub mod collate;
pub mod creature;
pub mod dice;
pub mod fall;
pub mod js;
pub mod js_regex;
pub mod markers;
pub mod probabilities;
pub mod pt_number;
pub mod reach;
pub mod reward;
pub mod rng;
pub mod sheet;
mod small_sort;
pub mod strike;
pub mod technique;
pub mod ticks;
pub mod timeline;
mod zod_like;
