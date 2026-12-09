//! As telas das páginas da conta (fase 3, ADR 0009), sem Leptos.
//!
//! O gerador escreve o HTML fixo de cada página; o pacote da conta (`centelha-conta`) é carregado por
//! `import()` só nessas páginas e chama a tela com o valor que fala com o Supabase (um `MesasApi`, por
//! exemplo). A tela não conhece o Supabase: recebe as respostas já em cartões e textos, desenha e liga os
//! botões. Fica fora do pacote comum, que todas as páginas baixam.
//!
//! Cada tela tem duas metades:
//! - o desenho e o fluxo (o HTML dos cartões, o que fazer com cada resposta), puros e testados no nativo
//!   com uma página e um `MesasApi` de mentira;
//! - a ligação ao navegador (`montar`), só no alvo `wasm32`, que só acha os elementos e repassa os
//!   eventos.

pub mod mesas;
