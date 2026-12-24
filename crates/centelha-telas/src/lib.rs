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

pub mod admin;
pub mod arquivos;
pub mod bestiario_mesa;
pub mod combates;
pub mod conta;
pub mod criaturas;
pub mod diario;
#[cfg(target_arch = "wasm32")]
mod dom;
pub mod escudo;
pub mod mesa;
pub mod mesas;
pub mod personagem;
pub mod preferencias;
#[cfg(target_arch = "wasm32")]
mod ui_dialog;

// ------------------------------------------------------------ as peças comuns das telas

/// A sessão guardada venceu e a rede não deixou renová-la.
pub const UNREACHABLE_TEXT: &str =
    "Não deu para falar com o servidor. Confira a conexão e tente de novo.";

/// O texto escapado para o HTML, como o `esc` do site atual (`&`, `<`, `>` e `"`).
#[must_use]
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// O texto com os caracteres fora de `A-Z a-z 0-9 - _ . ! ~ * ' ( )` em `%XX` (UTF-8), como o
/// `encodeURIComponent` do navegador.
#[must_use]
pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A entrada com a volta para esta página: `entrar/?proximo=<caminho com a consulta>`, como o
/// `exigirLogin` do site atual e o `account.js`.
#[must_use]
pub fn login_url(base: &str, here: &str) -> String {
    format!("{base}entrar/?proximo={}", encode_component(here))
}
