//! A página das Técnicas (`tecnicas/`): todas as Técnicas das Proezas, em
//! grupos por Proeza, com o filtro.
//!
//! Port de `src/pages/tecnicas.astro` do site atual. Os dados vêm dos
//! leitores do `centelha-data` (Técnicas, Proezas e Atributos) e o
//! modificador de cada Técnica vem do motor
//! (`centelha_engine::technique::technique_modifier`, o `modProeza`). A
//! etiqueta do custo (`custoTagTecnica` de `src/lib/data.ts`) não é conta:
//! junta os números do dado num texto ("5 Energia · +1 Vontade"), e fica
//! aqui como formatação.

use std::path::Path;

use centelha_data::techniques::TechniqueKind;
use centelha_data::{Rules, Technique};
use leptos::prelude::*;

use super::SiteError;
use super::arts::number;
use super::nav;
use crate::technique_filter::TechniqueFilter;

/// Uma linha do catálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechniqueRow {
    pub id: String,
    pub name: String,
    pub path_id: String,
    pub path_name: String,
    pub attribute: String,
    pub level: String,
    pub kind: &'static str,
    pub cost_tag: String,
    /// O modificador do nível e a dica dele.
    pub modifier: Option<(String, String)>,
    /// O texto em HTML (o `**negrito**` vira `<strong>`).
    pub text_html: String,
    pub search_name: String,
    pub search_text: String,
}

/// Um grupo (uma Proeza).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechniqueGroup {
    pub path_id: String,
    pub path_name: String,
    pub rows: Vec<TechniqueRow>,
}

/// O que a página mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Techniques {
    pub count: usize,
    pub groups: Vec<TechniqueGroup>,
    /// `(id, nome)` dos Atributos, na ordem do arquivo.
    pub attributes: Vec<(String, String)>,
    /// `(id, nome, atributo)` das Proezas, pelo nome.
    pub paths: Vec<(String, String, String)>,
    pub max_level: u32,
}

fn kind_id(kind: TechniqueKind) -> &'static str {
    kind.id()
}

/// `custoTagTecnica`: "passiva", ou o custo em Energia e Vontade.
pub fn cost_tag(t: &Technique) -> String {
    if t.kind == TechniqueKind::Passive {
        return "passiva".to_string();
    }
    let mut parts = Vec::new();
    if let Some(e) = t.cost.energy {
        parts.push(format!("{} Energia", number(e)));
    }
    if let Some(w) = t.cost.willpower.filter(|w| *w != 0.0) {
        parts.push(format!("+{} Vontade", number(w)));
    }
    if parts.is_empty() {
        kind_id(t.kind).to_string()
    } else {
        parts.join(" \u{b7} ")
    }
}

/// O `**negrito**` do texto em `<strong>` (o `set:html` do site atual).
pub(super) fn bold(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(start) = rest.find("**") {
        let after = &rest[start + 2..];
        match after.find("**") {
            Some(end) if end > 0 && !after[..end].contains('*') => {
                out.push_str(&rest[..start]);
                out.push_str("<strong>");
                out.push_str(&after[..end]);
                out.push_str("</strong>");
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str(&rest[..start + 2]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Lê as Técnicas, as Proezas e os Atributos e monta a página.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "o nível vem do JSON, inteiro e não negativo"
)]
pub fn load(content_dir: &Path, rules: &Rules) -> Result<Techniques, SiteError> {
    let techniques = centelha_data::load_techniques(content_dir)?;
    let paths = centelha_data::load_paths(content_dir)?;
    let attributes = centelha_data::load_attributes(content_dir)?;
    let path_name = |id: &str| {
        paths
            .iter()
            .find(|p| p.id == id)
            .map_or_else(|| id.to_string(), |p| p.name.clone())
    };
    let mut sorted: Vec<&Technique> = techniques.iter().collect();
    // Pela Proeza (colação `pt`) e depois pelo nível; o empate fica na ordem
    // do arquivo, como no `sort` do site atual.
    sorted.sort_by(|a, b| {
        centelha_engine::collate::compare(&path_name(&a.path), &path_name(&b.path)).then(
            a.level
                .partial_cmp(&b.level)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    let mut groups: Vec<TechniqueGroup> = Vec::new();
    for t in sorted {
        let row = TechniqueRow {
            id: t.id.clone(),
            name: t.name.clone(),
            path_id: t.path.clone(),
            path_name: path_name(&t.path),
            attribute: t.attribute.clone(),
            level: number(t.level),
            kind: kind_id(t.kind),
            cost_tag: cost_tag(t),
            modifier: centelha_engine::technique::technique_modifier(rules, &t.effect, t.level)
                .map(|m| (m.value, m.title)),
            text_html: bold(&t.text),
            search_name: t.name.to_lowercase(),
            search_text: t.text.to_lowercase(),
        };
        match groups.last_mut() {
            Some(g) if g.path_id == t.path => g.rows.push(row),
            _ => groups.push(TechniqueGroup {
                path_id: t.path.clone(),
                path_name: path_name(&t.path),
                rows: vec![row],
            }),
        }
    }
    let mut path_list: Vec<(String, String, String)> = paths
        .iter()
        .map(|p| (p.id.clone(), p.name.clone(), p.attribute.clone()))
        .collect();
    path_list.sort_by(|a, b| centelha_engine::collate::compare(&a.1, &b.1));
    let max_level = techniques.iter().map(|t| t.level).fold(0.0, f64::max) as u32;
    Ok(Techniques {
        count: techniques.len(),
        groups,
        attributes: attributes.into_iter().map(|a| (a.id, a.name)).collect(),
        paths: path_list,
        max_level,
    })
}

/// O texto do contador ("461 Técnicas").
pub fn count_text(n: usize) -> String {
    format!("{n} Técnica{}", if n == 1 { "" } else { "s" })
}

/// `tecnicas/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn TechniquesPage(base: String, data: Techniques) -> impl IntoView {
    let attributes = data
        .attributes
        .iter()
        .map(|(id, name)| view! { <option value=id.clone()>{name.clone()}</option> })
        .collect_view();
    let paths = data
        .paths
        .iter()
        .map(|(id, name, attr)| view! { <option value=id.clone() data-atr=attr.clone()>{name.clone()}</option> })
        .collect_view();
    let levels = (1..=data.max_level)
        .map(|b| {
            view! { <label class="chk"><input type="checkbox" data-f="nivel" value=b.to_string()/>{b}</label> }
        })
        .collect_view();
    let kinds = ["passiva", "ativa", "reflexiva"]
        .into_iter()
        .map(|t| view! { <label class="chk"><input type="checkbox" data-f="tipo" value=t/>{t}</label> })
        .collect_view();
    let groups = data
        .groups
        .into_iter()
        .map(|g| {
            let count = format!("{} Técnicas", g.rows.len());
            let rows = g
                .rows
                .into_iter()
                .map(|t| {
                    let href = format!("{}#{}", nav::url(&base, &format!("caminhos/{}", t.path_id)), t.id);
                    let modifier = t
                        .modifier
                        .map(|(v, title)| view! { <span class="badge mod" title=title>{v}</span> });
                    view! {
                        <a class="tec-row" href=href data-atributo=t.attribute data-caminho=t.path_id
                            data-nivel=t.level.clone() data-tipo=t.kind data-nome=t.search_name data-texto=t.search_text>
                            // os espaços não aparecem (a linha é grade ou flex), mas separam as palavras no índice
                            // da busca, como os do site atual (tarefa 109)
                            <span class="tr-nome cinzel">{t.name}</span>
                            " " <span class="tr-cam muted">{t.path_name}</span>
                            " " <span class="badge banda">{format!("N{}", t.level)}</span>
                            " " <span class=format!("badge {}", t.kind)>{t.cost_tag}</span>
                            " " {modifier}
                            " " <span class="tr-eff" inner_html=t.text_html></span>
                            " "
                        </a>
                    }
                })
                .collect_view();
            view! {
                <details class="tec-grupo" data-grupo=g.path_id>
                    <summary class="tg-sum">
                        <span class="cinzel tg-nome">{g.path_name}</span>
                        " " <span class="tg-count muted">{count}</span>
                        " "
                    </summary>
                    {rows}
                </details>
            }
        })
        .collect_view();
    view! {
        <h1>"Técnicas"</h1>
        <p class="lead">
            {format!(
                "As {} Técnicas de todas as Proezas. Filtre por atributo, caminho, nível ou tipo, ou busque pelo nome.",
                data.count
            )}
        </p>
        <div class="filtros panel" role="region" aria-label="Filtros">
            <div class="f-row">
                <label>"Buscar" <input type="search" data-f="q" placeholder="nome ou efeito…"/></label>
                <label>"Atributo" <select data-f="atributo"><option value="">"todos"</option>{attributes}</select></label>
                <label>"Proeza" <select data-f="caminho"><option value="">"todos"</option>{paths}</select></label>
            </div>
            <div class="f-row">
                <fieldset><legend>"Nível"</legend>{levels}</fieldset>
                <fieldset><legend>"Tipo"</legend>{kinds}</fieldset>
                <button class="btn" data-f="clear">"Limpar"</button>
            </div>
            // O gerador já escreve o contador: o texto não muda na hidratação.
            <p class="muted f-count" data-f="count" aria-live="polite">{count_text(data.count)}</p>
        </div>
        <div class="tec-list">{groups}</div>
        <TechniqueFilter/>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn technique(kind: &str, cost: &str) -> Technique {
        let json = format!(
            r#"[{{"id":"t","nome":"T","caminho":"c","atributo":"a","tipo":"{kind}","custo":{cost},"texto":"x","nivel":1,"efeito":"estado"}}]"#
        );
        centelha_data::parse_techniques(&json)
            .expect("técnica")
            .remove(0)
    }

    #[test]
    fn cost_tag_like_the_current_site() {
        assert_eq!(
            cost_tag(&technique("passiva", r#"{"energia":3}"#)),
            "passiva"
        );
        assert_eq!(
            cost_tag(&technique("ativa", r#"{"energia":5,"vontade":1}"#)),
            "5 Energia \u{b7} +1 Vontade"
        );
        assert_eq!(
            cost_tag(&technique("ativa", r#"{"energia":2,"vontade":0}"#)),
            "2 Energia"
        );
        assert_eq!(cost_tag(&technique("reflexiva", "{}")), "reflexiva");
    }

    /// A página inteira: as 480 linhas e os 51 grupos do site atual.
    #[test]
    fn page_has_every_technique_and_group() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let rules = centelha_data::load_rules(&dir).expect("regras");
        let data = load(&dir, &rules).expect("Técnicas");
        let html = view! { <TechniquesPage base="/b/".to_string() data/> }.to_html();
        assert_eq!(html.matches("class=\"tec-row\"").count(), 480);
        assert_eq!(html.matches("class=\"tec-grupo\"").count(), 51);
    }

    #[test]
    fn bold_marks_become_strong() {
        assert_eq!(
            bold("um **dois** e **três**"),
            "um <strong>dois</strong> e <strong>três</strong>"
        );
        assert_eq!(bold("sem nada"), "sem nada");
    }
}
