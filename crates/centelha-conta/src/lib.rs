//! A conta no navegador: entrar por link no e-mail e sair (tarefa 081, ADR 0009).
//!
//! É o **segundo pacote WebAssembly** do site, sem Leptos, com o cliente do
//! Supabase dentro. O pacote comum (que todas as páginas baixam) não leva o
//! cliente: a barra do site lê a sessão gravada no navegador com código mínimo
//! e só carrega este pacote (por `import()`) quando a pessoa clica em "Sair";
//! a página `entrar/` o carrega ao abrir. O estudo que mediu a opção está no
//! relatório 077b; a decisão, na ADR 0009.
//!
//! Os passos e a sessão estão no `centelha-conta-api` (ADR 0010), que o pacote das Criaturas da mesa também usa.
//! Aqui ficam só as entradas que o JavaScript chama (`browser`, no alvo wasm32): entrar, sair, `mesas/`, as
//! páginas da mesa e `personagem/`.
//!
//! A interface do pacote (`conta_montar_entrada`, `conta_sair`) é estável entre
//! versões: os arquivos não têm hash no nome, e quem deixou a aba aberta antes
//! de uma publicação pode chamar o pacote novo a partir de uma ilha velha.

#[cfg(target_arch = "wasm32")]
pub mod browser;
