//! A ficha e o Armorium (ADR 0014): a imagem da peça do catálogo na versão
//! que o jogador escolheu, e a escolha da versão no painel de ajuste.
//!
//! O gerador põe o índice no bloco `ficha-armorium` (a pasta com a base, os
//! estilos e, por item, os estilos com imagem). A versão comum é a padrão;
//! a Relíquia e o estilo de cada povo são alternativas, todas iguais, e a
//! raça não escolhe nada. A peça guarda a escolha em `versao`; a foto do
//! jogador continua na frente (R32). Sem imagem no Armorium, a peça fica com
//! a arte antiga (as folhas recortadas).

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use centelha_engine::sheet::set_piece_version;
use leptos::serde_json::Value;
use wasm_bindgen::JsCast;
use web_sys::Element;

use super::{Editor, escape, listen};

/// O que a ficha lê do índice, uma vez só.
struct Data {
    /// A pasta das imagens, com a base (`/centelha/armorium/`).
    folder: String,
    /// Os estilos, o comum primeiro: `(id, nome)`.
    styles: Vec<(String, String)>,
    /// Por item, os estilos com imagem.
    items: HashMap<String, Vec<String>>,
}

thread_local! {
    static DATA: OnceCell<Option<Data>> = const { OnceCell::new() };
}

fn load() -> Option<Data> {
    let text = web_sys::window()?
        .document()?
        .get_element_by_id("ficha-armorium")?
        .text_content()?;
    let v: Value = leptos::serde_json::from_str(&text).ok()?;
    let folder = v.get("pasta")?.as_str()?.to_owned();
    let styles = v
        .get("estilos")?
        .as_array()?
        .iter()
        .filter_map(|s| {
            Some((
                s.get("id")?.as_str()?.to_owned(),
                s.get("nome")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    let items = v
        .get("itens")?
        .as_object()?
        .iter()
        .map(|(k, list)| {
            let list = list.as_array().map_or_else(Vec::new, |a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            });
            (k.clone(), list)
        })
        .collect();
    Some(Data {
        folder,
        styles,
        items,
    })
}

fn with_data<R>(f: impl FnOnce(&Data) -> R) -> Option<R> {
    DATA.with(|c| c.get_or_init(load).as_ref().map(f))
}

/// O estilo e a Relíquia de um id de versão (`nordico-reliquia`).
fn split_version(v: &str) -> (&str, bool) {
    match v.strip_suffix("-reliquia") {
        Some(style) => (style, true),
        None => (v, false),
    }
}

/// O caminho de uma imagem dentro da pasta.
fn file(style: &str, item: &str, relic: bool, mini: bool) -> String {
    format!(
        "{style}/{item}{}{}.webp",
        if relic { "-reliquia" } else { "" },
        if mini { ".mini" } else { "" }
    )
}

/// O nome de uma versão, para o `title` e o texto alternativo.
fn version_label(d: &Data, style: &str, relic: bool) -> String {
    let name = d
        .styles
        .iter()
        .find(|(id, _)| id == style)
        .map_or(style, |(_, n)| n.as_str());
    if relic {
        format!("{name}, Relíquia")
    } else {
        name.to_owned()
    }
}

/// A imagem que a peça mostra: `(miniatura, imagem inteira, nome da versão)`,
/// com a versão guardada na peça (a que o item não tem cai na comum). `None`
/// quando o item não tem imagem no Armorium.
pub(super) fn image(item: &str, piece: Option<&Value>) -> Option<(String, String, String)> {
    if item.is_empty() {
        return None;
    }
    with_data(|d| {
        let own = d.items.get(item)?;
        let chosen = piece
            .and_then(|p| p.get("versao"))
            .and_then(Value::as_str)
            .unwrap_or("comum");
        let (style, relic) = split_version(chosen);
        let (style, relic) = if own.iter().any(|s| s == style) {
            (style, relic)
        } else {
            ("comum", false)
        };
        Some((
            format!("{}{}", d.folder, file(style, item, relic, true)),
            format!("{}{}", d.folder, file(style, item, relic, false)),
            version_label(d, style, relic),
        ))
    })
    .flatten()
}

/// A escolha da versão, no painel de ajuste: uma miniatura por versão (cada
/// estilo do item, comum e Relíquia), a escolhida marcada. Nada na ficha
/// salva (`ro`) nem na peça sem imagem no Armorium.
pub(super) fn version_block(key: &str, piece: &Value, item: &str, ro: bool) -> String {
    if ro || item.is_empty() {
        return String::new();
    }
    with_data(|d| {
        let own = d.items.get(item)?;
        let chosen = piece
            .get("versao")
            .and_then(Value::as_str)
            .filter(|v| {
                let (s, _) = split_version(v);
                own.iter().any(|x| x == s)
            })
            .unwrap_or("comum");
        let k = escape(key);
        let mut ops = String::new();
        for (style, _) in d.styles.iter().filter(|(s, _)| own.contains(s)) {
            for relic in [false, true] {
                let v = if relic {
                    format!("{style}-reliquia")
                } else {
                    style.clone()
                };
                let on = v == chosen;
                let label = escape(&version_label(d, style, relic));
                let _ = write!(
                    ops,
                    "<button type=\"button\" class=\"eqv-op{}\" data-eq-ver=\"{k}\" data-v=\"{}\" aria-pressed=\"{on}\" title=\"{label}\" aria-label=\"{label}\"><img src=\"{}{}\" alt=\"\" loading=\"lazy\" /></button>",
                    if on { " on" } else { "" },
                    escape(&v),
                    escape(&d.folder),
                    escape(&file(style, item, relic, true)),
                );
            }
        }
        Some(format!(
            "<div class=\"eqv\"><span class=\"eqm-enq-rot\">Versão da imagem</span><div class=\"eqv-lista\">{ops}</div></div>"
        ))
    })
    .flatten()
    .unwrap_or_default()
}

/// O clique numa versão: guarda na peça, grava e desenha de novo o quadro da
/// peça (o painel continua aberto).
pub(super) fn bind(ed: &Rc<Editor>) {
    if ed.read_only {
        return;
    }
    let e = ed.clone();
    listen(&ed.document, "click", move |ev| {
        let Some(b) = ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest("[data-eq-ver]").ok().flatten())
        else {
            return;
        };
        let key = b.get_attribute("data-eq-ver").unwrap_or_default();
        let v = b.get_attribute("data-v").unwrap_or_default();
        set_piece_version(&mut e.sheet.borrow_mut(), &key, &v);
        e.save();
        if key.starts_with("arm:") {
            e.render_armor();
        } else {
            e.render_arsenal();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_names() {
        assert_eq!(split_version("nordico-reliquia"), ("nordico", true));
        assert_eq!(split_version("comum"), ("comum", false));
        assert_eq!(
            file("comum", "adaga", true, true),
            "comum/adaga-reliquia.mini.webp"
        );
    }
}
