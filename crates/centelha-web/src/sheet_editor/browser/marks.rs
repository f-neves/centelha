//! A ficha, fatia 11 (parte 1): os nomes dos traços como marca do glossário.
//!
//! No site atual quem marca é o auto-link de `Referencias.astro`, que varre o
//! `<main>` uma vez, no ocioso, já com o HTML que o motor da ficha montou: os
//! nomes dos Atributos, de Centelha e das Virtudes, das Habilidades e das
//! Secundárias, o "Mana" dos vitais, o "Virtudes" e o "Vontade" do detalhe de
//! XP e o "Velocidade" do cabeçalho da tabela de deslocamento viram
//! `<a class="ref">`.
//!
//! Aqui quem decide é o gerador (`site::refs`, `IslandText`): ao passar pela
//! raiz de cada trecho que a ilha preenche, ele gasta os ids com a mesma regra
//! (uma vez por bloco, na posição da raiz) e escreve na raiz, em `data-refs`,
//! a lista do que marcar: `[[texto, id, endereço], ...]`. A ilha só embrulha
//! o texto que está na lista, e o cartão e o diálogo comuns (`crate::cards`)
//! tratam a marca pela classe.
//!
//! Diferença de propósito: a ilha marca toda vez que desenha, e a marca
//! sobrevive ao redesenho. No site atual o auto-link roda uma vez só, e o que
//! o motor redesenha depois (os vitais, o detalhe de XP, a tabela de força)
//! perde a marca no primeiro clique.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use leptos::serde_json::{self, Value};

use super::{Editor, escape};

/// As marcas que o gerador reservou para uma raiz.
pub(super) struct RootRefs(Vec<(String, String, String)>);

impl Editor {
    /// O `data-refs` da raiz `root` (vazio se a raiz não tiver).
    pub(super) fn root_refs(&self, root: &str) -> RootRefs {
        let raw = self
            .el(root)
            .and_then(|e| e.get_attribute("data-refs"))
            .unwrap_or_default();
        let list = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        RootRefs(
            list.iter()
                .filter_map(|x| {
                    let s = |i: usize| x.get(i).and_then(Value::as_str).map(str::to_owned);
                    Some((s(0)?, s(1)?, s(2)?))
                })
                .collect(),
        )
    }
}

impl RootRefs {
    /// `text` escapado, com a marca em volta do primeiro trecho da lista que
    /// aparece nele como palavra inteira.
    pub(super) fn link(&self, text: &str) -> String {
        for (needle, id, href) in &self.0 {
            if let Some(at) = word_at(text, needle) {
                let end = at + needle.len();
                return format!(
                    "{}<a class=\"ref\" href=\"{}\" data-ref=\"{}\">{}</a>{}",
                    escape(&text[..at]),
                    escape(href),
                    escape(id),
                    escape(needle),
                    escape(&text[end..])
                );
            }
        }
        escape(text)
    }
}

/// Onde `needle` aparece em `text` sem letra nem algarismo colado.
fn word_at(text: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let mut from = 0;
    while let Some(i) = text[from..].find(needle) {
        let at = from + i;
        let end = at + needle.len();
        let before = text[..at].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) {
            return Some(at);
        }
        from = at + needle.chars().next().map_or(1, char::len_utf8);
    }
    None
}
