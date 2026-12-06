//! A pílula de uma Técnica na ficha (`renderCaminhos` do site atual), num
//! lugar só: o gerador a escreve no estado da ficha nova
//! (`site::sheet_page::techniques_html`) e a ilha da ficha
//! (`crate::sheet_editor`) a reescreve quando o estado muda. O estado vem do
//! motor (`technique_status`); aqui só o texto e a classe.

use centelha_engine::js::number_to_string as num;
use centelha_engine::sheet::TechniqueStatus;

/// A classe (`tpill`, `on`, `locked`, `invalid`) e o motivo do bloqueio para
/// o `title` ("Requer Centelha 2 · pré: Golpe Pesado", sem aspas), se há.
pub fn pill_state(
    st: &TechniqueStatus,
    level: f64,
    name_of: &dyn Fn(&str) -> String,
) -> (String, Option<String>) {
    let mut class = String::from("tpill");
    if st.owned {
        class.push_str(" on");
    }
    if !st.owned && !st.ok {
        class.push_str(" locked");
    }
    if st.owned && !st.ok {
        class.push_str(" invalid");
    }
    let mut reasons = Vec::new();
    if !st.spark_ok {
        reasons.push(format!("Centelha {}", num(level)));
    }
    if !st.missing.is_empty() {
        let names: Vec<String> = st.missing.iter().map(|p| name_of(p)).collect();
        reasons.push(format!("pré: {}", names.join(", ")));
    }
    let title = (!reasons.is_empty())
        .then(|| format!("Requer {}", reasons.join(" \u{b7} ")).replace('"', ""));
    (class, title)
}

/// O conteúdo da pílula: o cadeado se está bloqueada, o nome, o nível e o
/// custo em XP.
pub fn pill_inner(name: &str, level: f64, cost: f64, st: &TechniqueStatus) -> String {
    format!(
        "{}{name} <small>N{} \u{b7} {}</small>",
        if !st.owned && !st.ok { "🔒 " } else { "" },
        num(level),
        num(cost)
    )
}
