//! As páginas das Proezas: `caminhos/` (as 50 Proezas por trilha e Atributo) e
//! `caminhos/<proeza>/` (a árvore das Técnicas e as Técnicas por nível).
//!
//! Port de `src/pages/caminhos/index.astro`, `src/pages/caminhos/[id].astro`,
//! `src/components/TecnicaItem.astro`, `src/components/ArvoreTecnicas.astro` e
//! `src/components/Icone.astro` do site atual. Os dados vêm dos leitores do
//! `centelha-data` (Proezas, Técnicas, Atributos); o modificador, o XP de cada
//! Técnica, o fecho dos pré-requisitos e o XP da cadeia vêm do motor
//! (`centelha_engine::technique`, `centelha_engine::character::feat_cost`).
//!
//! A árvore: o site atual monta os nós e o painel no navegador, a partir do
//! JSON das Técnicas. Aqui o gerador desenha as faixas, os nós (botões com os
//! pré-requisitos e a cadeia em `data-*`) e o painel de cada nó, já pronto e
//! escondido; a ilha (`crate::feat_tree`) só desenha as setas, mostra o painel
//! e realça a cadeia. Sem script, a árvore e as Técnicas aparecem do mesmo
//! jeito, só sem as setas.

use std::collections::HashMap;
use std::path::Path;

use centelha_data::{Rules, Technique};
use leptos::prelude::*;

use super::SiteError;
use super::arts::number;
use super::nav;
use super::techniques::cost_tag;
use crate::feat_tree::FeatTree;
use crate::markers::Markers;

/// O nome de cada faixa (`TIER_NOME`).
pub const TIER_NAMES: [&str; 6] = [
    "Tocado",
    "Desperto",
    "Herói",
    "Campeão",
    "Lendário",
    "Semideus",
];

/// As Proezas de nome feminino ("Proeza da ..."), como `caminhoComArtigo`.
const FEMININE: &[&str] = &[
    "Pele de Pedra",
    "Dança da Lâmina",
    "Voz de Mel",
    "Lenda Viva",
    "Mente Afiada",
    "Máscara",
    "Sombra",
    "Teia",
    "Serpente das Palavras",
    "Marionete",
    "Beleza Cativante",
    "Aura",
    "Máscara Impassível",
    "Comunhão",
    "Leitura Fria",
    "Mente Serena",
    "Musa",
    "Brasa",
    "Mão Veloz",
    "Carne Teimosa",
];

/// `caminhoComArtigo`: "Proeza do X" ou "Proeza da X".
pub fn with_article(name: &str) -> String {
    let article = if FEMININE.contains(&name) { "da" } else { "do" };
    format!("Proeza {article} {name}")
}

pub(super) fn track_label(id: &str) -> &'static str {
    match id {
        "corpo" => "Corpo",
        "voz" => "Voz",
        _ => "Mente",
    }
}

fn track_sub(id: &str) -> &'static str {
    match id {
        "corpo" => "força, agilidade e resiliência do corpo",
        "voz" => "a alma social: inspirar, dobrar e encantar",
        _ => "perceber, saber e reagir",
    }
}

/// O desenho de cada ícone (`Icone.astro`), por Atributo e trilha.
fn icon_path(name: &str) -> Option<&'static str> {
    Some(match name {
        "forca" => r#"<path d="M4 9v6M7 7v10M17 7v10M20 9v6M7 12h10"/>"#,
        "destreza" => r#"<path d="M5 5l7 7-7 7M12 5l7 7-7 7"/>"#,
        "vigor" => {
            r#"<path d="M12 20s-7-4.4-7-10a3.6 3.6 0 0 1 7-1.3A3.6 3.6 0 0 1 19 10c0 5.6-7 10-7 10z"/>"#
        }
        "influencia" => {
            r#"<circle cx="12" cy="12" r="3.6"/><path d="M12 2.5v2.6M12 18.9v2.6M2.5 12h2.6M18.9 12h2.6M5.2 5.2l1.8 1.8M17 17l1.8 1.8M18.8 5.2L17 7M7 17l-1.8 1.8"/>"#
        }
        "perspicacia" => r#"<circle cx="9" cy="12" r="4.6"/><circle cx="15" cy="12" r="4.6"/>"#,
        "compostura" => {
            r#"<path d="M6 4h12l3 5-9 11L3 9z"/><path d="M3 9h18M9 4L6 9l6 11 6-11-3-5"/>"#
        }
        "percepcao" => {
            r#"<path d="M2 12s3.8-6.5 10-6.5S22 12 22 12s-3.8 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="2.8"/>"#
        }
        "inteligencia" => {
            r#"<path d="M12 5.5C9.5 3.8 6 3.8 3.5 4.8v13.4c2.5-1 6-1 8.5.7 2.5-1.7 6-1.7 8.5-.7V4.8C18 3.8 14.5 3.8 12 5.5zM12 5.5v13.6"/>"#
        }
        "raciocinio" => r#"<path d="M13 2.5L4.5 13.5H11l-2 8 9-11.5H11l2-7.5z"/>"#,
        "corpo" => {
            r#"<circle cx="12" cy="4.6" r="2.4"/><path d="M12 8v6.5M6.5 11l5.5-2.5L17.5 11M8.5 21l3.5-6 3.5 6"/>"#
        }
        "voz" => {
            r#"<path d="M4 9.5v5h3.5L13 19V5L7.5 9.5H4z"/><path d="M16.5 8.5a5 5 0 0 1 0 7M19 6.5a8 8 0 0 1 0 11"/>"#
        }
        "mente" => {
            r#"<path d="M8 20.5v-2.2C6.2 17 5 14.7 5 12a7 7 0 0 1 14 0c0 2.7-1.2 5-3 6.3v2.2"/><path d="M9.5 11.5a2.5 2.5 0 0 1 5 0"/>"#
        }
        _ => return None,
    })
}

/// O SVG de um ícone (`Icone.astro`), ou nada.
pub fn icon(name: &str, size: u32) -> String {
    icon_path(name)
        .map_or_default(|p| {
            format!(
                r#"<svg class="icone" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{p}</svg>"#
            )
        })
}

/// O `**negrito**` em `<strong>`.
fn bold(text: &str) -> String {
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

/// Um link para uma Técnica (o nome, e a Proeza se for de outra).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechLink {
    pub href: String,
    pub name: String,
    /// A Proeza, quando o link sai da Proeza da página (só no painel da árvore).
    pub other_path: Option<String>,
}

/// Uma Técnica na página da Proeza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechItem {
    pub id: String,
    pub name: String,
    pub level: String,
    pub xp: String,
    pub kind: &'static str,
    pub cost_tag: String,
    /// O modificador: o valor, o `title` da lista (`modProeza`, com a
    /// unidade) e o do painel da árvore (`modOf`, `rótulo: valor`).
    pub modifier: Option<(String, String, String)>,
    pub pending: bool,
    pub text_html: String,
    pub requires: Vec<TechLink>,
    pub unlocks: Vec<TechLink>,
}

/// Um nó da árvore, com o painel dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    /// Os pré-requisitos dentro da Proeza (as setas).
    pub prereq: String,
    /// A cadeia (o fecho) inteira, para o realce.
    pub chain: String,
    pub panel: TreePanel,
}

/// O painel de um nó (o `select` do `ArvoreTecnicas.astro`, pronto).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePanel {
    pub item: TechItem,
    pub prerequisites: Vec<TechLink>,
    pub unlocks: Vec<TechLink>,
    pub chain_xp: String,
    pub chain_size: usize,
    pub chain_names: String,
}

/// Uma Proeza, com tudo o que a página dela mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPage {
    pub id: String,
    pub name: String,
    pub title: String,
    pub track: &'static str,
    pub attribute_id: String,
    pub attribute_name: String,
    pub anchor_skill: String,
    pub description: String,
    pub note_html: Option<String>,
    /// As faixas com Técnicas: o nível e as Técnicas.
    pub levels: Vec<(u32, Vec<TechItem>)>,
    pub tree: Vec<(u32, Vec<TreeNode>)>,
}

/// Um cartão do índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathCard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub count: usize,
}

/// Uma entrada do índice dos fixados (`ref-index.json`), no formato do site
/// atual (`src/pages/ref-index.json.ts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefEntry {
    pub id: String,
    /// `caminho` ou `técnica`.
    pub kind: &'static str,
    pub name: String,
    /// O caminho da página, sem base (`caminhos/x`, `caminhos/x#t`).
    pub page: String,
    pub summary: String,
    pub path: String,
    pub autolink: bool,
}

/// `short`: até 170 caracteres, com reticências.
pub(super) fn short(s: &str) -> String {
    if s.chars().count() > 170 {
        let cut: String = s.chars().take(169).collect();
        format!("{cut}\u{2026}")
    } else {
        s.to_string()
    }
}

/// As Proezas de um Atributo no índice: o id e o nome dele, e os cartões.
pub type AttributeGroup = (String, String, Vec<PathCard>);

/// As duas páginas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Trilha, e por Atributo (id, nome) os cartões, na ordem do arquivo.
    pub index: Vec<(&'static str, Vec<AttributeGroup>)>,
    pub pages: Vec<PathPage>,
    /// As Proezas e as Técnicas no índice dos fixados, nessa ordem.
    pub refs: Vec<RefEntry>,
    /// O preço dos pontos sobrenaturais 7, 8 e 9 de Atributo (o degrau da
    /// trilha `atributo` mais 1 XP), já escrito para o item de cada Atributo.
    pub supernatural_prices: String,
}

#[expect(
    clippy::too_many_lines,
    reason = "lê as trilhas passo a passo, na ordem do script do site atual"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    reason = "os níveis são poucos e inteiros: a conversão é exata e a igualdade exata é a do site atual"
)]
pub fn load(content_dir: &Path, rules: &Rules) -> Result<Paths, SiteError> {
    let paths = centelha_data::load_paths(content_dir)?;
    let techniques = centelha_data::load_techniques(content_dir)?;
    let attributes = centelha_data::load_attributes(content_dir)?;
    let attr_name = |id: &str| {
        attributes
            .iter()
            .find(|a| a.id == id)
            .map_or_else(|| id.to_string(), |a| a.name.clone())
    };
    let by_id: HashMap<&str, &Technique> = techniques.iter().map(|t| (t.id.as_str(), t)).collect();
    let path_name = |id: &str| {
        paths
            .iter()
            .find(|p| p.id == id)
            .map_or_default(|p| p.name.clone())
    };
    // `destrava`: o que cada Técnica destrava, na ordem do arquivo.
    let mut unlocks: HashMap<&str, Vec<&str>> = HashMap::new();
    for t in &techniques {
        for p in &t.prereq {
            unlocks.entry(p.as_str()).or_default().push(t.id.as_str());
        }
    }
    let link = |id: &str, from_path: Option<&str>| {
        let t = by_id.get(id);
        let path = t.map_or("", |t| t.path.as_str());
        TechLink {
            href: format!("{}#{id}", nav_path(path)),
            name: t.map_or_else(|| id.to_string(), |t| t.name.clone()),
            other_path: from_path
                .filter(|p| t.is_some() && *p != path)
                .map(|_| path_name(path)),
        }
    };
    let item = |t: &Technique| TechItem {
        id: t.id.clone(),
        name: t.name.clone(),
        level: number(t.level),
        xp: number(centelha_engine::character::feat_cost(rules, t.level)),
        kind: t.kind.id(),
        cost_tag: cost_tag(t),
        modifier: centelha_engine::technique::technique_modifier(rules, &t.effect, t.level).map(
            |m| {
                let label = rules
                    .feat_scales
                    .as_ref()
                    .and_then(|f| f.tracks.get(&t.effect))
                    .map_or("", |tr| tr.label.as_str());
                let panel = format!("{label}: {}", m.value);
                (m.value, m.title, panel)
            },
        ),
        pending: t.pending,
        text_html: bold(&t.text),
        requires: t.prereq.iter().map(|p| link(p, None)).collect(),
        unlocks: unlocks
            .get(t.id.as_str())
            .map_or_default(|l| l.iter().map(|d| link(d, None)).collect()),
    };

    let mut index: Vec<(&'static str, Vec<AttributeGroup>)> = Vec::new();
    let mut pages = Vec::new();
    for p in &paths {
        let mine: Vec<&Technique> = {
            let mut l: Vec<&Technique> = techniques.iter().filter(|t| t.path == p.id).collect();
            l.sort_by(|a, b| {
                a.level
                    .partial_cmp(&b.level)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            l
        };
        let track = p.track.id();
        let card = PathCard {
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            count: mine.len(),
        };
        let at = if let Some(i) = index.iter().position(|(t, _)| *t == track) {
            i
        } else {
            index.push((track, Vec::new()));
            index.len() - 1
        };
        let group = &mut index[at];
        match group.1.iter_mut().find(|(a, _, _)| *a == p.attribute) {
            Some(a) => a.2.push(card),
            None => group
                .1
                .push((p.attribute.clone(), attr_name(&p.attribute), vec![card])),
        }

        let mut levels = Vec::new();
        let mut tree = Vec::new();
        for b in 1..=TIER_NAMES.len() as u32 {
            let list: Vec<&Technique> = mine
                .iter()
                .copied()
                .filter(|t| t.level == f64::from(b))
                .collect();
            if list.is_empty() {
                continue;
            }
            levels.push((b, list.iter().map(|t| item(t)).collect()));
            let nodes = list
                .iter()
                .map(|t| {
                    let closure =
                        centelha_engine::technique::prerequisite_closure(&techniques, &t.id);
                    let chain: Vec<&str> = std::iter::once(t.id.as_str())
                        .chain(closure.iter().copied())
                        .collect();
                    // Pré-requisitos, pelo nível e depois pelo número de pré-requisitos.
                    let mut pre: Vec<&Technique> = closure
                        .iter()
                        .filter_map(|c| by_id.get(c).copied())
                        .collect();
                    pre.sort_by(|a, b| {
                        a.level
                            .partial_cmp(&b.level)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then(a.prereq.len().cmp(&b.prereq.len()))
                    });
                    let chain_set = chain.join(" ");
                    let mut ordered: Vec<&Technique> =
                        chain.iter().filter_map(|c| by_id.get(c).copied()).collect();
                    ordered.sort_by(|a, b| {
                        a.level
                            .partial_cmp(&b.level)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let chain_names = ordered
                        .iter()
                        .map(|c| c.name.clone())
                        .collect::<Vec<_>>()
                        .join(" \u{2192} ");
                    TreeNode {
                        id: t.id.clone(),
                        name: t.name.clone(),
                        kind: t.kind.id(),
                        prereq: t
                            .prereq
                            .iter()
                            .filter(|q| mine.iter().any(|m| m.id == **q))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" "),
                        chain: chain_set,
                        panel: TreePanel {
                            item: item(t),
                            prerequisites: pre.iter().map(|c| link(&c.id, Some(&p.id))).collect(),
                            unlocks: unlocks.get(t.id.as_str()).map_or_default(|l| {
                                l.iter().map(|d| link(d, Some(&p.id))).collect()
                            }),
                            chain_xp: number(centelha_engine::technique::chain_xp(
                                rules,
                                &techniques,
                                &t.id,
                            )),
                            chain_size: chain.len(),
                            chain_names,
                        },
                    }
                })
                .collect();
            tree.push((b, nodes));
        }
        pages.push(PathPage {
            id: p.id.clone(),
            name: p.name.clone(),
            title: with_article(&p.name),
            track,
            attribute_id: p.attribute.clone(),
            attribute_name: attr_name(&p.attribute),
            anchor_skill: p.anchor_skill.clone(),
            description: p.description.clone(),
            note_html: p.note.as_deref().filter(|n| !n.is_empty()).map(bold),
            levels,
            tree,
        });
    }
    // O índice dos fixados: as Proezas (auto-link só no nome de mais de uma
    // palavra) e as Técnicas (sem auto-link), como o site atual.
    let multi_word = |n: &str| n.contains([' ', '-']);
    let mut refs: Vec<RefEntry> = paths
        .iter()
        .map(|p| RefEntry {
            id: p.id.clone(),
            kind: "caminho",
            name: p.name.clone(),
            page: nav_path(&p.id),
            summary: short(&format!(
                "{} \u{b7} {}",
                attr_name(&p.attribute),
                p.description
            )),
            path: p.id.clone(),
            autolink: multi_word(&p.name),
        })
        .collect();
    refs.extend(techniques.iter().map(|t| RefEntry {
        id: t.id.clone(),
        kind: "técnica",
        name: t.name.clone(),
        page: format!("{}#{}", nav_path(&t.path), t.id),
        summary: short(&format!(
            "Nível {} \u{b7} {} \u{2014} {}",
            number(t.level),
            cost_tag(t),
            t.text.replace("**", "")
        )),
        path: t.path.clone(),
        autolink: false,
    }));
    // O preço do ponto sobrenatural sai da trilha de XP `atributo`: sem ela, o
    // gerador para com a mensagem, em vez de escrever um preço inventado.
    let price = |n: f64| {
        centelha_engine::character::level_price(rules, "atributo", n)
            .map(|p| number(p + centelha_engine::sheet::SUPERNATURAL_EXTRA_XP))
            .ok_or_else(|| {
                SiteError::Page(
                    "regras.json sem a trilha de XP `atributo`: o preço do ponto sobrenatural sai dela"
                        .to_string(),
                )
            })
    };
    let supernatural_prices = format!(
        "o 7 custa {} XP, o 8, {}, e o 9, {}",
        price(7.0)?,
        price(8.0)?,
        price(9.0)?
    );
    Ok(Paths {
        index,
        pages,
        refs,
        supernatural_prices,
    })
}

/// O caminho (sem base) da página de uma Proeza; `nav::url` põe a base.
fn nav_path(path: &str) -> String {
    format!("caminhos/{path}")
}

/// A URL de um link, com a base.
fn resolve(base: &str, href: &str) -> String {
    nav::url(base, href)
}

const KICKER_STYLE: &str =
    "letter-spacing:.3em;text-transform:uppercase;font-size: var(--fs-micro);margin:0";

/// `caminhos/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn PathsIndexPage(base: String, paths: Paths) -> impl IntoView {
    let numeral = nav::NAV
        .iter()
        .find(|n| n.slug == "caminhos")
        .map_or("", |n| n.numeral);
    let u = |p: &str| nav::url(&base, p);
    let prices = paths.supernatural_prices;
    let sections = paths
        .index
        .into_iter()
        .map(|(track, groups)| {
            let title = format!(
                "{} Trilha {}",
                icon(track, 26),
                track_label(track)
            );
            let groups = groups
                .into_iter()
                .map(|(attr_id, attr_name, cards)| {
                    let heading = format!("{} {attr_name}", icon(&attr_id, 18));
                    let supernatural = format!(
                        "{attr_name} sobrenatural: acima do teto natural, até 3 + Centelha (7 com Centelha 4, 9 com Centelha 6), pelo degrau do Atributo mais 1 XP: {prices}."
                    );
                    let cards = cards
                        .into_iter()
                        .map(|c| {
                            view! {
                                <a class="panel cam-card" href=u(&format!("caminhos/{}", c.id))>
                                    <div class="cinzel cam-nome">{c.name}</div>
                                    <div class="muted-em cam-desc">{c.description}</div>
                                    <div class="cam-meta">{format!("{} Técnicas", c.count)}</div>
                                </a>
                            }
                        })
                        .collect_view();
                    view! {
                        <h3 style="text-align:center" inner_html=heading></h3>
                        <p class="muted" style="text-align:center">{supernatural}</p>
                        <div class="grid-cards">{cards}</div>
                    }
                })
                .collect_view();
            view! {
                <section>
                    <h2
                        style="text-align:center;border:none;display:flex;align-items:center;justify-content:center;gap:.5rem"
                        inner_html=title
                    ></h2>
                    <p class="muted" style="text-align:center;margin-top:-.4rem">{track_sub(track)}</p>
                    {groups}
                </section>
            }
        })
        .collect_view();
    view! {
        <p class="muted cinzel" style=KICKER_STYLE>"Capítulo " {numeral}</p>
        <h1>"As Proezas"</h1>
        <p class="lead">
            "Tudo o que um personagem aprende de extraordinário (uma manobra marcial, um dom social, um sentido sobre-humano) é uma "
            <a href=u("glossario#tecnica") class="no-gloss">"Técnica"</a> " de uma " <strong>"Proeza"</strong>
            ". Cada Proeza é uma árvore temática que cresce do mundano ao divino, e só floresce em quem tem "
            <strong>"Centelha"</strong> "."
        </p>
        <div class="callout regra">
            <span class="lbl">"Atributo sobrenatural"</span>
            "Cada ponto sobrenatural de Atributo é uma Proeza daquele Atributo. O teto dele é "
            <strong>"3 + Centelha"</strong>
            ", e o teto do Atributo é o maior entre o natural (6, ou o da raça) e 3 + Centelha, também na criação. O preço é o do degrau do Atributo mais 1 XP, sem outro preço de Proeza. Em toda conta, o ponto sobrenatural vale o mesmo que o natural: muda só o que se vê. Se a Centelha baixa, os pontos acima do novo teto ficam apagados até ela voltar, sem perder o XP. A regra completa está em "
            <a href=u("regras/atributos")>"Atributos"</a>
            "."
        </div>
        <div class="callout regra">
            <span class="lbl">"Como ler"</span>
            "Cada Técnica traz o nível (1 a 6, a faixa de poder), o tipo (passiva, ativa, reflexiva) e o custo em Energia ou Força de Vontade. Uma Técnica de nível "
            <em>"N"</em> " exige Centelha ≥ " <em>"N"</em>
            ". Ative pagando o custo em Energia indicado; passivas são grátis. O custo em Energia segue o nível: a Técnica ativa ou reflexiva de nível "
            <em>"N"</em> " custa " <em>"N"</em>
            " de Energia, e a de nível 5 soma 1 de Força de Vontade, e a de nível 6, 2. Dezessete Técnicas têm outro custo, de propósito, e cada uma o diz na própria linha: Salto do Grilo (2 de Energia); Corrida Vertical (3 de Energia); Ataque Relâmpago (5 de Energia); Passo do Trovão (5 de Energia); Cavalgar o Vento (6 de Energia); Velocidade Divina (6 de Energia e 1 de Vontade); Quebra-Montanhas (5 de Energia); Onda de Choque (5 de Energia); Punho do Cataclismo (6 de Energia e 1 de Vontade); Comando Irresistível (4 de Energia e 1 de Vontade); Ler o Fio (5 de Energia); Levantamento Poderoso (2 de Energia); Brecha Emocional (4 de Energia); Antecipar o Gesto (5 de Energia e 1 de Vontade); Coração Aberto (6 de Energia e 1 de Vontade); Inabalável (5 de Energia e 1 de Vontade); Arranhão que Conta (5 de Energia). A Técnica ativa que diz "
            <em>"contra a Defesa"</em>
            " de alguém se rola com o Atributo do Caminho mais a Habilidade-âncora dele (onde a âncora é dupla, a que a cena pede), contra a Defesa escrita, salvo a Técnica que escreve a própria jogada; a que não diz "
            <em>"contra"</em>
            " é estado ou capacidade: sai ao pagar a Energia, e em disputa vale o nível dela. Quando uma Técnica diz \"contra\" uma Proeza ou uma Arte, ela vale contra quem usa uma Técnica daquela Proeza ou um Efeito daquela Arte, e a disputa é de nível: o efeito só cede a nível efetivamente maior. Contra quem não usa nada disso, vale a Defesa da regra comum. Mundano é o que não vem de Técnica, de Efeito de Arte, de feitiçaria, de poder de criatura nem de item Nomeado. A Centelha de quem age, sozinha, não tira o mundano: o soco de quem tem Centelha 3 é mundano, o Golpe do Titã não é. A estrela "
            <strong>"☆"</strong> " ao lado de cada uma é o botão de " <a href=u("marcadores")>"marcador"</a>
            ", para guardar as que interessam. A duração de uma Técnica, quando o texto a dá, lê-se na régua de Duração do "
            <a href=u("regras/centelha")>"Cap. V"</a>
            ": 1 ação, 6 Ticks, 1 cena, várias cenas, horas, 1 dia ou mais. Toda Técnica que impõe algo à mente (as de Comando e de Marionete e as outras que impõem medo, obediência, emoção ou pedido ao alvo, como Campo Emocional, Encanto Irresistível, Coro de Sussurros, Semblante de Deus, Majestade, Presença Avassaladora e Aura Avassaladora) também se recusa pagando 1 + Margem de Força de Vontade, com teto de 4, fora do limite de 1 ponto por ação; a Técnica que escreve outro preço de resistir (Comando Irresistível, Palavra de Lei) cobra o que escreve (a Palavra de Lei: 2 + Margem de Força de Vontade, com teto de 6, a única recusa acima do teto de 4). Com Margem 1 ou mais, quem paga só 1 deixa a Técnica pegar, mas a duração dela desce um grau na régua de Duração das Proezas (1 ação, 6 Ticks, 1 cena, várias cenas, horas, 1 dia ou mais); na Técnica que já está em 1 ação, pagar 1 a anula. O Requer de uma Técnica pode ser de outra Proeza, e cada Técnica da cadeia se compra pelo preço do próprio nível. Quando uma Técnica diz \"Substitui\" outra, o bônus da nova toma o lugar do da antiga na hora de somar, e o custo em Energia é o da Técnica que se ativa. O \"Substitui\" não cria pré-requisito: a Técnica pede o que está no Requer dela, e quando a antiga não está lá, quem não a tem usa a nova do mesmo jeito, sem nada a substituir. O bônus de Defesa de uma Técnica reflexiva entra no teto de +6 dos bônus de Defesa ("
            <a href=u("regras/combate")>"Cap. IX"</a>
            "). Técnicas de Proezas diferentes que dão o mesmo efeito não somam: vale a maior."
        </div>
        {sections}
    }
}

fn links(base: &str, list: Vec<TechLink>, sep: &'static str) -> impl IntoView + use<> {
    list.into_iter()
        .enumerate()
        .map(|(i, l)| {
            let other = l
                .other_path
                .map(|p| view! { " " <span class="muted">{format!("({p})")}</span> });
            view! {
                {(i > 0).then_some(sep)}
                <a href=resolve(base, &l.href)>{l.name}{other}</a>
            }
        })
        .collect_view()
}

/// As etiquetas de uma Técnica na lista (`TecnicaItem`): Nível, XP,
/// tipo/custo, modificador, Rascunho.
fn badges(t: &TechItem) -> impl IntoView + use<> {
    let modifier = t
        .modifier
        .clone()
        .map(|(v, title, _)| view! { " " <span class="badge mod" title=title>{v}</span> });
    let pending = t
        .pending
        .then(|| view! { " " <span class="badge pendente" title="Texto provisório: revisar">"Rascunho"</span> });
    // Os espaços entre as etiquetas não aparecem (a linha é flex), mas separam as palavras no índice da busca
    // ("Fole Nível 1 10 XP", e não "FoleNível 110 XP"), como os do site atual. Tarefa 109.
    view! {
        " " <span class="badge banda">{format!("Nível {}", t.level)}</span>
        " " <span class="badge" title="Custo em XP para comprar esta Técnica">{format!("{} XP", t.xp)}</span>
        " " <span class=format!("badge {}", t.kind)>{t.cost_tag.clone()}</span>
        {modifier}
        {pending}
        " "
    }
}

/// As etiquetas no painel da árvore (o `select()` de `ArvoreTecnicas.astro`):
/// Nível, modificador (`rótulo: valor`), tipo/custo, Rascunho, sem XP.
fn panel_badges(t: &TechItem) -> impl IntoView + use<> {
    let modifier = t
        .modifier
        .clone()
        .map(|(v, _, title)| view! { <span class="badge mod" title=title>{v}</span> " " });
    let pending = t
        .pending
        .then(|| view! { " " <span class="badge pendente">"Rascunho"</span> });
    // separadas por espaço, como no site atual: "Nível 1" e "1 Energia" não ficam coladas (tarefa 109)
    view! {
        <span class="badge banda">{format!("Nível {}", t.level)}</span>
        " "
        {modifier}
        <span class=format!("badge {}", t.kind)>{t.cost_tag.clone()}</span>
        {pending}
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "no molde dos componentes da página: o dado entra por valor no view!"
)]
fn tech_item(base: &str, t: TechItem) -> impl IntoView + use<> {
    let requires = (!t.requires.is_empty()).then(|| {
        view! { <p class="tec-meta">"Requer: " {links(base, t.requires.clone(), " + ")}</p> }
    });
    let unlocks = (!t.unlocks.is_empty()).then(|| {
        view! { <p class="tec-meta">"Destrava: " {links(base, t.unlocks.clone(), " \u{b7} ")}</p> }
    });
    let mark = format!("tecnica:{}", t.id);
    let label = format!("Marcar {}", t.name);
    view! {
        <div class="tec" id=t.id.clone() data-permalink="">
            <div class="tec-head">
                <span class="tec-nome cinzel">{t.name.clone()}</span>
                {badges(&t)}
                <button class="bm" data-bm=mark title="Marcar" aria-label=label>"☆"</button>
            </div>
            <p class="tec-eff" inner_html=t.text_html.clone()></p>
            {requires}
            {unlocks}
        </div>
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "no molde dos componentes da página: o dado entra por valor no view!"
)]
fn tree_panel(base: &str, id: &str, p: TreePanel) -> impl IntoView + use<> {
    let requires = (!p.prerequisites.is_empty()).then(|| {
        view! { <p class="tec-meta"><strong>"Pré-Requisitos:"</strong> " " {links(base, p.prerequisites.clone(), " \u{b7} ")}</p> }
    });
    let unlocks = (!p.unlocks.is_empty()).then(|| {
        view! { <p class="tec-meta">"Destrava: " {links(base, p.unlocks.clone(), " \u{b7} ")}</p> }
    });
    view! {
        <div class="arv-detalhe panel no-gloss" data-for=id.to_string() hidden=true data-pagefind-ignore="">
            <button class="x" aria-label="Fechar">"✕"</button>
            <div class="cinzel" style="color: var(--accent-texto);font-size: var(--fs-corpo)">{p.item.name.clone()}</div>
            <div style="margin:.2rem 0">{panel_badges(&p.item)}</div>
            <p inner_html=p.item.text_html.clone()></p>
            {requires}
            {unlocks}
            <hr/>
            <p class="tec-meta">
                <strong>"Planejador:"</strong> " a cadeia completa de pré-requisitos custa "
                <strong>{format!("{} XP", p.chain_xp)}</strong>
                {format!(" em Técnicas ({} no total).", p.chain_size)}
            </p>
            <p class="tec-meta">{p.chain_names.clone()}</p>
        </div>
    }
}

/// `caminhos/<proeza>/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn PathPageView(base: String, page: PathPage) -> impl IntoView {
    let kicker = format!(
        "Trilha {} \u{b7} {}{}",
        page.track,
        page.attribute_name,
        if page.anchor_skill.is_empty() {
            String::new()
        } else {
            format!(" \u{b7} âncora {}", page.anchor_skill)
        }
    );
    let title = format!("{} {}", icon(&page.attribute_id, 28), page.title);
    let note = page
        .note_html
        .clone()
        .map(|n| view! { <p inner_html=n></p> });
    let mut panels = Vec::new();
    let rows = page
        .tree
        .into_iter()
        .map(|(b, nodes)| {
            let nodes = nodes
                .into_iter()
                .map(|n| {
                    panels.push((n.id.clone(), n.panel));
                    view! {
                        <button class="arv-node" type="button" data-id=n.id data-tipo=n.kind data-prereq=n.prereq
                            data-chain=n.chain aria-pressed="false">{n.name}</button>
                    }
                })
                .collect_view();
            view! {
                <div class="arv-row">
                    <div class="arv-rowlbl">{format!("N{b} \u{b7} {}", TIER_NAMES[b as usize - 1])}</div>
                    {nodes}
                </div>
            }
        })
        .collect_view();
    let panels = panels
        .into_iter()
        .map(|(id, p)| tree_panel(&base, &id, p))
        .collect_view();
    let sections = page
        .levels
        .into_iter()
        .map(|(b, list)| {
            let items = list.into_iter().map(|t| tech_item(&base, t)).collect_view();
            view! {
                <section>
                    <h2>{format!("Nível {b} \u{b7} {}", TIER_NAMES[b as usize - 1])}</h2>
                    {items}
                </section>
            }
        })
        .collect_view();
    // A árvore e os painéis nascem no navegador no site atual e não entram
    // na busca; aqui saem do índice (`data-pagefind-ignore`).
    view! {
        <p class="muted">
            <a href=nav::url(&base, "caminhos")>"← As Proezas"</a>
            " · Use ☆ para guardar uma Técnica em " <a href=nav::url(&base, "marcadores")>"Meus Marcadores"</a> "."
        </p>
        <p class="muted cinzel" style="letter-spacing:.2em;text-transform:uppercase;font-size: var(--fs-micro);margin:0">
            {kicker}
        </p>
        <h1 style="margin-bottom:.1em;display:flex;align-items:center;gap:.5rem" inner_html=title></h1>
        <p class="lead" style="font-style:italic">{page.description}</p>
        {note}
        <section class="arvore" aria-label="Árvore de Técnicas">
            <h2>"Árvore de Técnicas"</h2>
            <p class="muted" style="margin-top:-.3rem;font-size: var(--fs-rotulo)">
                "Cada linha é uma faixa de poder. As setas seguem os pré-requisitos. Clique num nó para ver o efeito e a cadeia de XP até ele."
            </p>
            <div class="arv-wrap" data-pagefind-ignore="">
                <svg class="arv-edges" aria-hidden="true"></svg>
                <div class="arv-grid" data-caminho=page.id>{rows}</div>
            </div>
            {panels}
        </section>
        {sections}
        <FeatTree/>
        <Markers/>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_follows_the_name() {
        assert_eq!(with_article("Sombra"), "Proeza da Sombra");
        assert_eq!(with_article("Agarrão do Urso"), "Proeza do Agarrão do Urso");
    }
}
