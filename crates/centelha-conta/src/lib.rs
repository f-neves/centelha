//! SONDA da tarefa 077 (parte B): o que o botão "Adicionar à Mesa" do bestiário precisa da conta, em
//! um pacote WebAssembly só dele, que a página baixa no clique. Descartável: não vai ao `main`.
//!
//! A mesma conta do `bestiario.astro:846-945` da fonte: quem está logado, as mesas em que a pessoa é
//! Mestre, quais já têm a criatura, e marcar e desmarcar (inserir e apagar em `mesa_criaturas`).

use wasm_bindgen::prelude::wasm_bindgen;

/// Prova que o módulo carregou e respondeu: o valor não importa.
#[wasm_bindgen]
pub fn conta_ping() -> u32 {
    42
}

#[cfg(not(feature = "vazio"))]
pub mod account;
