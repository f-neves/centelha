//! O gerador do site estático (feature `ssr`): lê `content/`, desenha cada
//! página em HTML e grava `dist/`.
//!
//! O WebAssembly (as ilhas) e o script de carga entram em `dist/pkg/`, gravados
//! pelo `cargo xtask site` depois do gerador.

pub mod account_pages;
pub mod arcane_page;
pub mod armorium;
pub mod arts;
pub mod arts_pages;
pub mod arts_rules;
mod backdrop;
pub mod bestiary;
mod cell_spacing;
pub mod combat_page;
pub mod creature_art;
pub mod creature_files;
pub mod drawer;
pub mod editor_data;
pub mod editor_page;
pub mod entrar_page;
pub mod equipment;
pub mod fita_page;
pub mod grid_page;
pub mod heading_ids;
pub mod links;
mod map_plan;
pub mod maps_page;
pub mod markdown;
pub mod marker_data;
pub mod markers_page;
pub mod master_page;
pub mod mesas_page;
pub mod nav;
pub mod pages;
pub mod paths_pages;
pub mod personagem_page;
pub mod player_page;
pub mod preferences_page;
mod ready_maps;
pub mod ref_index;
pub mod refs;
pub mod reward_page;
pub mod roller;
pub mod sheet_page;
pub mod sheet_traits;
pub mod shield_reference;
mod slug;
mod slug_table;
pub mod table_bestiary;
pub mod table_page;
pub mod techniques;
pub mod text;
pub mod tree_page;
mod typography;

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use centelha_data::{Chapter, DataError, GlossaryEntry, load_chapters, load_glossary};
use hydration_context::SsrSharedContext;
use leptos::config::LeptosOptions;
use leptos::hydration::HydrationScripts;
use leptos::prelude::*;
use leptos::reactive::owner::Owner;

use crate::armorium_viewer::ArmoriumViewer;

use markdown::{Diagrams, DiagramsError, Markdown};
use pages::{
    ChapterPage, EquipmentPage, GlossaryPage, HomeCounts, HomePage, IslandsTestPage, Layout,
    Neighbor, NotFoundPage, PageInfo,
};

/// O caminho base de quem não diz outro (a prévia no GitHub Pages).
pub const DEFAULT_BASE: &str = "/centelha/";

mod pkg_names;
pub use pkg_names::{
    BESTIARY_EDITOR_PKG_NAME, BESTIARY_PKG_NAME, CONTA_PKG_NAME, CRIATURAS_PKG_NAME,
    ESCUDO_PKG_NAME, FICHA_CARD_PKG_NAME, GRID_PKG_NAME, GRUPO_PKG_NAME, MAPAS_PKG_NAME,
    MESA_COMBATE_PKG_NAME, MESA_JOGADOR_PKG_NAME, PKG_NAME, PKG_VERSION_MARK,
    PREFERENCIAS_PKG_NAME, REWARD_PKG_NAME, SHEET_PKG_NAME,
};

/// O pacote que a página carrega: o da ficha em `ficha/`, o do bestiário em
/// `bestiario/`, o comum no resto.
pub fn pkg_for(path: &str) -> &'static str {
    match path {
        "ficha" | personagem_page::PATH => SHEET_PKG_NAME,
        "bestiario" => BESTIARY_PKG_NAME,
        "bestiario/editor" => BESTIARY_EDITOR_PKG_NAME,
        reward_page::PATH => REWARD_PKG_NAME,
        grid_page::PATH => GRID_PKG_NAME,
        _ => PKG_NAME,
    }
}

/// A folha de estilo do site, gravada em `dist/assets/site.css`.
const STYLESHEET: &str = include_str!("../../style/site.css");

/// As fontes, gravadas em `dist/assets/fonts/` byte a byte (a folha de estilo
/// aponta para elas com caminho relativo, que já leva o caminho base).
const FONTS: &[(&str, &[u8])] = &[
    (
        "cinzel-latin-wght-normal.woff2",
        include_bytes!("../../fonts/cinzel/cinzel-latin-wght-normal.woff2"),
    ),
    (
        "eb-garamond-latin-400-normal.woff2",
        include_bytes!("../../fonts/eb-garamond/eb-garamond-latin-400-normal.woff2"),
    ),
    (
        "eb-garamond-latin-400-italic.woff2",
        include_bytes!("../../fonts/eb-garamond/eb-garamond-latin-400-italic.woff2"),
    ),
    (
        "eb-garamond-latin-600-normal.woff2",
        include_bytes!("../../fonts/eb-garamond/eb-garamond-latin-600-normal.woff2"),
    ),
];

/// As folhas da arte das armas e dos escudos, gravadas em
/// `dist/assets/equipamento/` byte a byte (as classes `.arte-<id>` da folha de
/// estilo recortam cada peça delas). As da armadura entram com a fatia 8.
const EQUIPMENT_ART: &[(&str, &[u8])] = &[
    (
        "laminas.webp",
        include_bytes!("../../art/equipamento/laminas.webp"),
    ),
    (
        "haste.webp",
        include_bytes!("../../art/equipamento/haste.webp"),
    ),
    (
        "distancia.webp",
        include_bytes!("../../art/equipamento/distancia.webp"),
    ),
    (
        "escudos.webp",
        include_bytes!("../../art/equipamento/escudos.webp"),
    ),
    (
        "armaduras.webp",
        include_bytes!("../../art/equipamento/armaduras.webp"),
    ),
];

/// As fontes pré-carregadas: as quatro, todas da primeira tela (o texto
/// corrido, o negrito, o itálico da marca e a Cinzel dos títulos, botões e
/// números da ficha). Sem a pré-carga, a fonte chegava depois da primeira
/// pintura, e a troca da fonte de reserva quebrava as linhas de outro jeito:
/// os botões do tema, o negrito do primeiro parágrafo dos capítulos e os
/// números da barra de XP empurravam a página (diferença de propósito: o site
/// atual só pré-carrega a do texto). Juntas somam uns 98 KB.
const PRELOADED_FONTS: [&str; 4] = [
    "eb-garamond-latin-400-normal.woff2",
    "eb-garamond-latin-600-normal.woff2",
    "eb-garamond-latin-400-italic.woff2",
    "cinzel-latin-wght-normal.woff2",
];

/// O script do `<head>`, antes da primeira pintura: tema, barra lateral
/// recolhida e preferências de diagramação (veja o comentário em `head.js`).
const HEAD_SCRIPT: &str = include_str!("head.js");
/// A cor da barra do navegador antes de o `head.js` ler a da paleta em uso: o `--bg-soft` do tema de quem nunca escolheu.
const DEFAULT_THEME_COLOR: &str = "#201f2b";

/// O script da conta (tarefa 081, ADR 0009), gravado em `dist/assets/account.js` e carregado por toda página
/// com `defer`: o link "Entrar" do menu vira "Sair · nome" com sessão guardada, e a página que exige login
/// manda para `entrar/` (veja `account.js`). Sem o Supabase configurado na página não faz nada.
const ACCOUNT_SCRIPT: &str = include_str!("account.js");

/// As páginas que exigem login (`exigirLogin`), por caminho: levam `<meta name="centelha-exige-login">`.
/// As páginas da fase 3 entram aqui (`mesas/` na tarefa 068; a ficha salva depois), e a prova de hidratação falha
/// se uma marcada ficar sem as entradas de login.
pub const LOGIN_REQUIRED: &[&str] = &[
    mesas_page::PATH,
    account_pages::ACCOUNT_PATH,
    account_pages::ADMIN_PATH,
    personagem_page::PATH,
    table_page::PAGES[0].path,
    table_page::PAGES[1].path,
    table_page::PAGES[2].path,
    table_page::PAGES[3].path,
    table_page::PAGES[4].path,
    combat_page::PATH,
    player_page::PATH,
    maps_page::PAGE.path,
];

/// O caminho base com `/` no começo e no fim (`centelha` vira `/centelha/`;
/// vazio vira `/`).
pub fn normalize_base(raw: &str) -> String {
    let inner = raw.trim().trim_matches('/');
    if inner.is_empty() {
        "/".to_string()
    } else {
        format!("/{inner}/")
    }
}

/// O que pode dar errado ao gerar o site.
#[derive(Debug)]
pub enum SiteError {
    /// Um capítulo não se leu.
    Data(DataError),
    /// `diagramas.json` não se leu.
    Diagrams(DiagramsError),
    /// O catálogo de equipamento não se montou.
    Equipment(centelha_engine::sheet::SheetError),
    /// Um arquivo não se leu ou não se gravou.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// O bestiário não se montou (uma fonte, um card do motor ou uma imagem).
    Bestiary(String),
    /// Uma página não se montou com o dado (uma Arte sem resumo em `arcano/`, por exemplo).
    Page(String),
}

impl fmt::Display for SiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SiteError::Data(e) => write!(f, "{e}"),
            SiteError::Page(e) => write!(f, "{e}"),
            SiteError::Diagrams(e) => write!(f, "{e}"),
            SiteError::Equipment(e) => write!(f, "{e}"),
            SiteError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            SiteError::Bestiary(e) => write!(f, "bestiário: {e}"),
        }
    }
}

impl std::error::Error for SiteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SiteError::Data(e) => Some(e),
            SiteError::Diagrams(e) => Some(e),
            SiteError::Equipment(e) => Some(e),
            SiteError::Io { source, .. } => Some(source),
            SiteError::Bestiary(_) | SiteError::Page(_) => None,
        }
    }
}

impl From<DataError> for SiteError {
    fn from(e: DataError) -> Self {
        SiteError::Data(e)
    }
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> SiteError + '_ {
    move |e| SiteError::Io {
        path: path.to_path_buf(),
        source: e,
    }
}

/// Uma página pronta: o caminho dentro de `dist/` e o HTML.
#[derive(Debug, Clone)]
pub struct Page {
    pub path: String,
    pub html: String,
}

/// O site lido de `content/`.
pub struct Site {
    base: String,
    chapters: Vec<Chapter>,
    glossary: Vec<GlossaryEntry>,
    counts: HomeCounts,
    equipment: equipment::Equipment,
    arts: arts::Arts,
    techniques: techniques::Techniques,
    /// Os catálogos da ficha, como vão para a página.
    sheet_data: Vec<(&'static str, String)>,
    /// As Proezas e as Técnicas da ficha nova (`sheet_page::techniques_html`).
    sheet_techniques: String,
    /// O teto e os dados do Desgaste (`acoes.desgaste`), na ficha.
    strain: centelha_data::StrainRules,
    /// As peças do ofício (`oficio.json`), na ficha.
    craft: centelha_data::craft::CraftData,
    paths: paths_pages::Paths,
    /// O bestiário: o topo de cada card, na ordem da página.
    bestiary: bestiary::Bestiary,
    /// O índice das imagens do Armorium (ADR 0014).
    armorium: armorium::Armorium,
    /// O miolo da página `armorium/`.
    armorium_html: String,
    /// Os blocos de dados da página do editor do bestiário.
    editor_data: Vec<(&'static str, String)>,
    /// O índice de referências (o cartão, a marcação e o `ref-index.json`).
    ref_targets: Vec<ref_index::RefTarget>,
    /// O ramo `arcano` das regras, para `artes/regras` (sem ele, a página não sai).
    arts_rules: Option<arts_rules::RulesData>,
    /// `arcano/`: a nota da fronteira e o resumo das Artes.
    arcane: arcane_page::Arcane,
    /// `mestre/`: os degraus de `regras.dificuldade`.
    master: master_page::Master,
    /// `marcadores/`: os dois blocos de dados enxutos da lista.
    marker_data: Vec<(&'static str, String)>,
    /// `recompensa/`: `recompensas.json` e as faixas de `renda.json`.
    reward: reward_page::Reward,
    /// `grid/`: o bloco de dados (o mapa de teste e as ilustrações das peças).
    grid_data: grid_page::GridData,
    /// `mesa/combate/`: as armas do livro para o painel da ação.
    combat_data: grid_page::GridData,
    /// O miolo da Referência relâmpago do Escudo (`mesa`), de `regras.json`.
    shield_reference: String,
    diagrams: Diagrams,
    content_dir: PathBuf,
}

// À mão: as tabelas de dentro não têm Debug (nem precisam); o nome basta.
impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site").finish_non_exhaustive()
    }
}

impl Site {
    /// Lê os capítulos, o glossário, os diagramas e os números da página
    /// inicial. `base` passa por [`normalize_base`].
    pub fn load(content_dir: &Path, base: &str) -> Result<Site, SiteError> {
        let chapters = load_chapters(content_dir)?;
        let glossary_source = load_glossary(content_dir)?;
        let mut glossary = glossary_source.clone();
        glossary.sort_by(|a, b| centelha_engine::collate::compare(&a.term, &b.term));
        let diagrams_path = content_dir.join("data").join("diagramas.json");
        let json = std::fs::read_to_string(&diagrams_path).map_err(io_error(&diagrams_path))?;
        let diagrams = Diagrams::parse(&json).map_err(SiteError::Diagrams)?;
        let rules = centelha_data::load_rules(content_dir)?;
        let arts = arts::load(content_dir, &rules)?;
        let frontier = rules
            .arcane_full
            .as_ref()
            .and_then(|a| a.get("efeitos.fronteira"))
            .and_then(|n| match n {
                centelha_data::Node::Text(t) => Some(t.as_str()),
                _ => None,
            });
        let arcane = arcane_page::build(&arts, frontier).map_err(SiteError::Page)?;
        let master = master_page::Master {
            steps: centelha_data::load_difficulty(content_dir)?,
        };
        let arts_rules = rules
            .arcane_full
            .clone()
            .map(|arcane| arts_rules::RulesData::new(arcane, &rules, &arts));
        let base = normalize_base(base);
        let scales = glossary_scales(content_dir)?;
        let paths = paths_pages::load(content_dir, &rules)?;
        let ref_targets = ref_index::build(
            content_dir,
            &ref_index::Sources {
                base: &base,
                glossary: &glossary_source,
                glossary_scales: &scales,
                skill_scale: skill_scale(content_dir)?.as_ref(),
                paths: &paths.refs,
            },
        )?;
        // Os catálogos da ficha e, no fim, o bloco do modal do traço (que leva a base).
        let bestiary = bestiary::load(content_dir, &base)?;
        let mut sheet_data = sheet_page::load_data(content_dir)?;
        let spark_text = glossary_source
            .iter()
            .find(|entry| entry.id == "centelha")
            .map_or("O nível de poder pessoal.", |entry| {
                entry.definition.as_str()
            });
        sheet_data.push((
            "ficha-traco",
            sheet_traits::trait_data(content_dir, &base, spark_text)?,
        ));
        let grid_data = grid_page::data_json(content_dir, &base, &bestiary.cards)?;
        let combat_data = combat_page::data(content_dir)?;
        let armorium = armorium::Armorium::load(content_dir)?;
        sheet_data.push(("ficha-armorium", armorium.sheet_json(&base)));
        let armorium_html = armorium::gallery_html(
            &base,
            content_dir,
            &armorium,
            &armorium::groups(content_dir, &armorium)?,
        )?;
        Ok(Site {
            base,
            chapters,
            glossary,
            counts: home_counts(content_dir)?,
            equipment: equipment::load(content_dir, &skill_names(content_dir)?)?,
            arts,
            arts_rules,
            arcane,
            master,
            marker_data: marker_data::load_data(content_dir)?,
            reward: reward_page::load(content_dir)?,
            grid_data,
            combat_data,
            shield_reference: shield_reference::inner_html(&rules_json(content_dir)?),
            techniques: techniques::load(content_dir, &rules)?,
            sheet_data,
            sheet_techniques: sheet_page::techniques_html(content_dir, &rules)?,
            strain: centelha_data::load_strain(content_dir)?,
            craft: centelha_data::craft::load_craft(content_dir)?,
            paths,
            bestiary,
            armorium,
            armorium_html,
            editor_data: editor_data::load_data(content_dir)?,
            ref_targets,
            diagrams,
            content_dir: content_dir.to_path_buf(),
        })
    }

    /// Os termos do glossário, na ordem da página.
    pub fn glossary(&self) -> &[GlossaryEntry] {
        &self.glossary
    }

    /// Os números da página inicial.
    pub fn counts(&self) -> HomeCounts {
        self.counts
    }

    /// O caminho base, normalizado.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Os capítulos, em ordem.
    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    /// A conversão de Markdown deste site.
    pub fn markdown(&self) -> Markdown<'_> {
        Markdown {
            base: &self.base,
            diagrams: &self.diagrams,
        }
    }

    /// Todas as páginas: a inicial, uma por capítulo e o glossário.
    #[expect(
        clippy::too_many_lines,
        reason = "a lista de páginas do site, uma por linha: quebrar só pela lint espalharia a lista"
    )]
    pub fn pages(&self) -> Vec<Page> {
        let mut pages = Vec::with_capacity(self.chapters.len() + 2);
        let base = self.base.clone();
        let counts = self.counts;
        let home = PageInfo {
            path: String::new(),
            title: "Início".to_string(),
            wide: true,
            toc: Vec::new(),
            refs: true,
        };
        pages.push(Page {
            path: "index.html".to_string(),
            html: self.document_with_headings(home, None, move || {
                view! { <HomePage base=base.clone() counts/> }.into_any()
            }),
        });
        for (i, chapter) in self.chapters.iter().enumerate() {
            pages.push(self.chapter_page(i, chapter));
        }
        let entries = self.glossary.clone();
        let glossary = PageInfo {
            path: "glossario".to_string(),
            title: "Glossário".to_string(),
            wide: false,
            toc: Vec::new(),
            refs: true,
        };
        pages.push(Page {
            path: "glossario/index.html".to_string(),
            html: self.document(
                glossary,
                Some("Os termos-chave do sistema, com sinônimos e definições."),
                move || view! { <GlossaryPage entries/> }.into_any(),
            ),
        });
        let equipment = self.equipment.clone();
        let base = self.base.clone();
        let equipment_page = PageInfo {
            path: "equipamentos".to_string(),
            title: "Equipamentos".to_string(),
            wide: true,
            toc: Vec::new(),
            refs: true,
        };
        pages.push(Page {
            path: "equipamentos/index.html".to_string(),
            html: self.document_with_headings(
                equipment_page,
                Some("Catálogo filtrável de armas, armaduras e escudos, com dano, Absorção e os trade-offs."),
                move || view! { <EquipmentPage base=base.clone() equipment=equipment.clone()/> }.into_any(),
            ),
        });
        // A galeria do Armorium (ADR 0014).
        let armorium_html = self.armorium_html.clone();
        let armorium_page = PageInfo {
            path: "armorium".to_string(),
            title: "Armorium".to_string(),
            wide: true,
            toc: Vec::new(),
            refs: false,
        };
        pages.push(Page {
            path: "armorium/index.html".to_string(),
            html: self.document_with_headings(
                armorium_page,
                Some("As imagens das armas, armaduras e escudos, na versão comum, na Relíquia e no estilo de cada povo."),
                move || {
                    let html = armorium_html.clone();
                    view! {
                        <h1>"Armorium"</h1>
                        <p class="lead">
                            "As armas, armaduras e escudos do Centelha. A versão comum é a padrão; a Relíquia e o estilo de cada povo são alternativas de aparência e não mudam regra nenhuma. Na ficha, cada peça guarda a versão escolhida."
                        </p>
                        <div inner_html=html></div>
                        // o visor da peça, como o do bestiário (a ilha o liga)
                        <dialog class="lightbox" id="av-visor" aria-labelledby="av-visor-cap">
                            <button class="lb-fechar" aria-label="Fechar">"✕"</button>
                            <figure>
                                <span class="lb-moldura"><img id="av-visor-img" alt=""/></span>
                                <figcaption id="av-visor-cap" class="cinzel lb-cap" aria-live="polite"></figcaption>
                            </figure>
                        </dialog>
                        <ArmoriumViewer/>
                    }
                    .into_any()
                },
            ),
        });
        // O rolador de dados.
        let base = self.base.clone();
        pages.push(Page {
            path: "rolador/index.html".to_string(),
            html: self.document(
                PageInfo {
                    path: "rolador".to_string(),
                    title: "Rolador de Dados".to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("Monta o pool pela regra e rola: total e Margens."),
                move || view! { <roller::RollerPage base/> }.into_any(),
            ),
        });
        // A ficha (fatia 1): a casca, o XP, o Perfil e guardar. O `body`
        // ganha a classe `page-ficha`, como no site atual (o véu e a textura
        // vão para as folhas). O script logo depois do `<body>` põe o modo de
        // abas (`ficha-abas`) antes da primeira pintura, em vez de esperar a
        // ilha: no celular a página nasce já em abas, na aba Atributos, e não
        // se rearruma quando a ilha chega (o layout-shift era 0,98 em 375px).
        // As regras de `ficha-abas` só valem até 900px, e a ilha segue dona
        // da classe e da troca de abas. Sem JavaScript o script não roda e a
        // ficha fica empilhada, como antes.
        let (base, data, techniques) = (
            self.base.clone(),
            self.sheet_data.clone(),
            self.sheet_techniques.clone(),
        );
        let (strain, craft) = (self.strain, self.craft.clone());
        let html = self.document(
            PageInfo {
                path: "ficha".to_string(),
                title: "Ficha de Personagem".to_string(),
                wide: true,
                // O "Nesta página" das seções (no celular as abas o escondem).
                toc: sheet_page::SECTIONS
                    .iter()
                    .map(|&(id, text)| crate::toc::TocEntry {
                        id: id.to_string(),
                        level: 2,
                        text: text.to_string(),
                    })
                    .collect(),
                refs: true,
            },
            Some("Monte um personagem com XP ao vivo: atributos, habilidades, secundárias, Técnicas e Artes: tudo por bolinhas, com os derivados calculados."),
            move || view! { <sheet_page::SheetPage base data techniques strain craft/> }.into_any(),
        );
        pages.push(Page {
            path: "ficha/index.html".to_string(),
            html: html.replacen(
                "<body>",
                "<body class=\"page-ficha\">\n<script>document.body.classList.add('ficha-abas')</script>",
                1,
            ),
        });
        // O bestiário (fatia 1): a lista e o topo de cada card.
        let data = self.bestiary.clone();
        pages.push(Page {
            path: "bestiario/index.html".to_string(),
            html: self.document(
                PageInfo {
                    path: "bestiario".to_string(),
                    title: "Bestiário & NPCs".to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("Adversários prontos para o Mestre, do goblin ao dragão ancião, com blocos de combate calculados, arte de referência e poderes naturais ou Artes de verdade, conforme cada criatura."),
                move || view! { <bestiary::BestiaryPage data=data.clone()/> }.into_any(),
            ),
        });
        // O editor do bestiário (tarefa 059), sem link que leve a ele até a
        // fase 3, fora da busca e com `noindex`.
        let (base, data) = (self.base.clone(), self.editor_data.clone());
        pages.push(Page {
            path: format!("{}/index.html", editor_page::PATH),
            html: self.document(
                PageInfo {
                    path: editor_page::PATH.to_string(),
                    title: editor_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some("O editor das criaturas do bestiário: a fonte em JSON, os valores calculados e o rascunho guardado neste navegador."),
                move || view! { <editor_page::EditorPage base data/> }.into_any(),
            ),
        });
        // A entrada por link no e-mail (tarefa 081, R41): fora da busca e com `noindex`.
        let base = self.base.clone();
        pages.push(Page {
            path: format!("{}/index.html", entrar_page::PATH),
            html: self.document(
                PageInfo {
                    path: entrar_page::PATH.to_string(),
                    title: entrar_page::TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: false,
                },
                Some("Entrar no Centelha por um link enviado ao seu e-mail ou com e-mail e senha."),
                move || view! { <entrar_page::EntrarPage base/> }.into_any(),
            ),
        });
        // O guia do bestiário, "Como ler as fichas" (`bestiario/guia.astro`): o
        // texto que saiu do topo do bestiário na fonte nova (tarefa 055).
        let (base, top) = (self.base.clone(), self.bestiary.top.clone());
        pages.push(Page {
            path: "bestiario/guia/index.html".to_string(),
            html: self.document(
                PageInfo {
                    path: "bestiario/guia".to_string(),
                    title: "Como ler as fichas do Bestiário".to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("O que as fichas do Bestiário mostram e como lê-las: ataque e dano prontos, poderes, dano e sopro, valores médios, fraqueza e resistência, regra de Horda."),
                move || bestiary::top::guide_view(&base, top.weak, top.total),
            ),
        });
        // As páginas sem ilha da tarefa 060: as Árvores, o Arcano e a Área do Mestre.
        let (base, paths) = (self.base.clone(), self.paths.clone());
        pages.push(Page {
            path: format!("{}/index.html", tree_page::PATH),
            html: self.document_with_headings(
                PageInfo {
                    path: tree_page::PATH.to_string(),
                    title: tree_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(tree_page::DESCRIPTION),
                move || {
                    view! { <tree_page::TreePage base=base.clone() paths=paths.clone()/> }
                        .into_any()
                },
            ),
        });
        let (base, arcane) = (self.base.clone(), self.arcane.clone());
        pages.push(Page {
            path: format!("{}/index.html", arcane_page::PATH),
            html: self.document_with_headings(
                PageInfo {
                    path: arcane_page::PATH.to_string(),
                    title: arcane_page::TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(arcane_page::DESCRIPTION),
                move || {
                    view! { <arcane_page::ArcanePage base=base.clone() arcane=arcane.clone()/> }
                        .into_any()
                },
            ),
        });
        let (base, master) = (self.base.clone(), self.master.clone());
        pages.push(Page {
            path: format!("{}/index.html", master_page::PATH),
            html: self.document_with_headings(
                PageInfo {
                    path: master_page::PATH.to_string(),
                    title: master_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(master_page::DESCRIPTION),
                move || {
                    view! { <master_page::MasterPage base=base.clone() master=master.clone()/> }
                        .into_any()
                },
            ),
        });
        // As duas últimas páginas públicas da fase 2 (tarefa 067): os Marcadores e a Recompensa.
        let (base, data) = (self.base.clone(), self.marker_data.clone());
        pages.push(Page {
            path: format!("{}/index.html", markers_page::PATH),
            html: self.document(
                PageInfo {
                    path: markers_page::PATH.to_string(),
                    title: markers_page::TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(markers_page::DESCRIPTION),
                move || {
                    view! { <markers_page::MarkersPage base=base.clone() data=data.clone()/> }
                        .into_any()
                },
            ),
        });
        let (base, reward) = (self.base.clone(), self.reward.clone());
        pages.push(Page {
            path: format!("{}/index.html", reward_page::PATH),
            html: self.document_with_headings(
                PageInfo {
                    path: reward_page::PATH.to_string(),
                    title: reward_page::TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(reward_page::DESCRIPTION),
                move || {
                    view! { <reward_page::RewardPage base=base.clone() reward=reward.clone()/> }
                        .into_any()
                },
            ),
        });
        // O Grid local (tarefa G003): fora do menu e da busca, com `noindex`, sem link de nenhuma página.
        let (base, data) = (self.base.clone(), self.grid_data.clone());
        pages.push(Page {
            path: format!("{}/index.html", grid_page::PATH),
            html: self.document(
                PageInfo {
                    path: grid_page::PATH.to_string(),
                    title: grid_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(grid_page::DESCRIPTION),
                move || {
                    view! { <grid_page::GridPage base=base.clone() data=data.clone()/> }.into_any()
                },
            ),
        });
        // A mesa de verdade do Mestre (tarefa 135): pede login, fora do menu e da busca; a tela vem no pacote próprio.
        let (base, data) = (self.base.clone(), self.combat_data.clone());
        pages.push(Page {
            path: format!("{}/index.html", combat_page::PATH),
            html: self.document(
                PageInfo {
                    path: combat_page::PATH.to_string(),
                    title: combat_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(combat_page::DESCRIPTION),
                move || {
                    view! { <combat_page::CombatPage base=base.clone() data=data.clone()/> }
                        .into_any()
                },
            ),
        });
        // O mesmo combate do lado do jogador (tarefa 145): pede login, fora do menu e da busca; o pacote é outro.
        let base = self.base.clone();
        pages.push(Page {
            path: format!("{}/index.html", player_page::PATH),
            html: self.document(
                PageInfo {
                    path: player_page::PATH.to_string(),
                    title: player_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(player_page::DESCRIPTION),
                move || view! { <player_page::PlayerPage base=base.clone()/> }.into_any(),
            ),
        });
        // O ensaio de papel da fita do tempo (tarefa G006): estático, fora do menu e da busca, com `noindex`; só
        // a página `grid/` leva a ele.
        pages.push(Page {
            path: format!("{}/index.html", fita_page::PATH),
            html: self.document(
                PageInfo {
                    path: fita_page::PATH.to_string(),
                    title: fita_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(fita_page::DESCRIPTION),
                move || view! { <fita_page::FitaPage/> }.into_any(),
            ),
        });
        // Mesas / Fichas (fase 3, tarefa 068): o HTML fixo; as listas e as ações vêm com o pacote da conta.
        let (base, accounts) = (self.base.clone(), !supabase_meta_from_env().is_empty());
        pages.push(Page {
            path: format!("{}/index.html", mesas_page::PATH),
            html: self.document(
                PageInfo {
                    path: mesas_page::PATH.to_string(),
                    title: mesas_page::TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(mesas_page::DESCRIPTION),
                move || view! { <mesas_page::MesasPage base=base.clone() accounts/> }.into_any(),
            ),
        });
        // As preferências de leitura (F12, tarefa 105): o HTML fixo; a tela vem com o pacote da conta. Com as marcas
        // do glossário no `<main>`, como o atual faz no texto de exemplo e na tabela de exemplo (tarefa 130).
        let base = self.base.clone();
        pages.push(Page {
            path: format!("{}/index.html", preferences_page::PATH),
            html: self.document(
                PageInfo {
                    path: preferences_page::PATH.to_string(),
                    title: preferences_page::TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: true,
                },
                Some(preferences_page::DESCRIPTION),
                move || view! { <preferences_page::PreferencesPage base=base.clone()/> }.into_any(),
            ),
        });
        // Minha Conta (F2) e Administração (F11), tarefa 106: o HTML fixo; a conta e a lista vêm com o pacote da conta.
        let (base, accounts) = (self.base.clone(), !supabase_meta_from_env().is_empty());
        pages.push(Page {
            path: format!("{}/index.html", account_pages::ACCOUNT_PATH),
            html: self.document(
                PageInfo {
                    path: account_pages::ACCOUNT_PATH.to_string(),
                    title: account_pages::ACCOUNT_TITLE.to_string(),
                    wide: false,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(account_pages::ACCOUNT_DESCRIPTION),
                move || {
                    view! { <account_pages::AccountPage base=base.clone() accounts/> }.into_any()
                },
            ),
        });
        let (base, accounts) = (self.base.clone(), !supabase_meta_from_env().is_empty());
        pages.push(Page {
            path: format!("{}/index.html", account_pages::ADMIN_PATH),
            html: self.document(
                PageInfo {
                    path: account_pages::ADMIN_PATH.to_string(),
                    title: account_pages::ADMIN_TITLE.to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: false,
                },
                Some(account_pages::ADMIN_DESCRIPTION),
                move || view! { <account_pages::AdminPage base=base.clone() accounts/> }.into_any(),
            ),
        });
        // As páginas da mesa (F5): o cabeçalho e as abas; o pacote da conta abre a mesa e liga os botões. A dos mapas do Mestre
        // (ADR 0023) tem a mesma casca, sem aba que leve a ela.
        for page in table_page::PAGES.into_iter().chain([maps_page::PAGE]) {
            let (base, accounts) = (self.base.clone(), !supabase_meta_from_env().is_empty());
            let reference = self.shield_reference.clone();
            pages.push(Page {
                path: format!("{}/index.html", page.path),
                html: self.document(
                    PageInfo {
                        path: page.path.to_string(),
                        title: page.title.to_string(),
                        wide: true,
                        toc: Vec::new(),
                        refs: true,
                    },
                    Some(page.description),
                    move || {
                        view! { <table_page::TablePageView base=base.clone() accounts page reference=reference.clone()/> }
                            .into_any()
                    },
                ),
            });
        }
        // A ficha salva (F4a, tarefa 071): o HTML fixo e o esqueleto da ficha; a ficha vem com o pacote da conta e
        // o painel é a ilha da ficha (`data-ficha="salva"`). O `body` é o da ficha, como em `ficha/`.
        let (base, accounts, data, techniques) = (
            self.base.clone(),
            !supabase_meta_from_env().is_empty(),
            self.sheet_data.clone(),
            self.sheet_techniques.clone(),
        );
        let (strain, craft) = (self.strain, self.craft.clone());
        let html = self.document(
            PageInfo {
                path: personagem_page::PATH.to_string(),
                title: personagem_page::TITLE.to_string(),
                wide: true,
                toc: Vec::new(),
                refs: true,
            },
            Some(personagem_page::DESCRIPTION),
            move || {
                view! { <personagem_page::CharacterPage base=base.clone() accounts data=data.clone() techniques=techniques.clone() strain craft=craft.clone()/> }
                    .into_any()
            },
        );
        pages.push(Page {
            path: format!("{}/index.html", personagem_page::PATH),
            html: html.replacen(
                "<body>",
                "<body class=\"page-ficha\">\n<script>document.body.classList.add('ficha-abas')</script>",
                1,
            ),
        });
        // As Proezas: o índice e uma página por Proeza.
        let (base, paths) = (self.base.clone(), self.paths.clone());
        pages.push(Page {
            path: "caminhos/index.html".to_string(),
            html: self.document_with_headings(
                PageInfo {
                    path: "caminhos".to_string(),
                    title: "As Proezas".to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("As Proezas e suas Técnicas, do mundano ao divino."),
                move || {
                    view! { <paths_pages::PathsIndexPage base=base.clone() paths=paths.clone()/> }
                        .into_any()
                },
            ),
        });
        for page in &self.paths.pages {
            let (base, page) = (self.base.clone(), page.clone());
            let description = page.description.clone();
            pages.push(Page {
                path: format!("caminhos/{}/index.html", page.id),
                html: self.document_with_headings(
                    PageInfo {
                        path: format!("caminhos/{}", page.id),
                        title: page.title.clone(),
                        wide: true,
                        toc: Vec::new(),
                        refs: true,
                    },
                    Some(&description),
                    move || {
                        view! { <paths_pages::PathPageView base=base.clone() page=page.clone()/> }
                            .into_any()
                    },
                ),
            });
        }
        // As Técnicas.
        let (base, data) = (self.base.clone(), self.techniques.clone());
        pages.push(Page {
            path: "tecnicas/index.html".to_string(),
            html: self.document(
                PageInfo {
                    path: "tecnicas".to_string(),
                    title: "Técnicas".to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("Todas as Técnicas das Proezas, com filtros por atributo, caminho, nível, tipo e custo."),
                move || view! { <techniques::TechniquesPage base data/> }.into_any(),
            ),
        });
        // As Artes: `artes/` leva às regras; o catálogo e os Efeitos.
        pages.push(Page {
            path: "artes/index.html".to_string(),
            html: arts_pages::redirect_html(&self.base),
        });
        if let Some(data) = self.arts_rules.clone() {
            let base = self.base.clone();
            pages.push(Page {
                path: "artes/regras/index.html".to_string(),
                html: self.document_with_headings(
                    PageInfo {
                        path: "artes/regras".to_string(),
                        title: "Regras das Artes".to_string(),
                        wide: true,
                        toc: Vec::new(),
                        refs: true,
                    },
                    Some("Como se conjura no Centelha: parâmetros, custo em Mana, a fonte do elemento, esticar, Rituais e o que o alvo opõe."),
                    move || view! { <arts_rules::ArtsRulesPage base=base.clone() data=data.clone()/> }.into_any(),
                ),
            });
        }
        let (base, arts) = (self.base.clone(), self.arts.clone());
        let title = format!("As {} Artes", arts.art_count);
        pages.push(Page {
            path: "artes/catalogo/index.html".to_string(),
            html: self.document_with_headings(
                PageInfo {
                    path: "artes/catalogo".to_string(),
                    title,
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("O catálogo das Artes da feitiçaria: os seis níveis de cada uma, com exemplos do que aquele patamar alcança."),
                move || view! { <arts_pages::ArtsCatalogPage base=base.clone() arts=arts.clone()/> }.into_any(),
            ),
        });
        let (base, arts) = (self.base.clone(), self.arts.clone());
        pages.push(Page {
            path: "artes/efeitos/index.html".to_string(),
            html: self.document_with_headings(
                PageInfo {
                    path: "artes/efeitos".to_string(),
                    title: "Efeitos Especiais".to_string(),
                    wide: true,
                    toc: Vec::new(),
                    refs: true,
                },
                Some("Os Efeitos Especiais das Artes: o que cada um faz, o que custa e quais parâmetros o jogador escolhe na hora de conjurar."),
                move || view! { <arts_pages::ArtsEffectsPage base=base.clone() arts=arts.clone()/> }.into_any(),
            ),
        });
        // A página de "não encontrada", na raiz de `dist/` (o GitHub Pages a
        // serve para qualquer endereço sem página). Todos os endereços dela
        // são absolutos, com o caminho base, para valer de qualquer pasta.
        let base = self.base.clone();
        let not_found = PageInfo {
            path: "404".to_string(),
            title: "Página não encontrada".to_string(),
            wide: false,
            toc: Vec::new(),
            refs: false,
        };
        pages.push(Page {
            path: "404.html".to_string(),
            html: self.document(not_found, None, move || {
                view! { <NotFoundPage base/> }.into_any()
            }),
        });
        pages
    }

    fn chapter_page(&self, i: usize, chapter: &Chapter) -> Page {
        let prev = i
            .checked_sub(1)
            .map(|p| Neighbor::new(&self.base, chapter, &self.chapters[p]));
        let next = self
            .chapters
            .get(i + 1)
            .map(|n| Neighbor::new(&self.base, chapter, n));
        let markdown = self.markdown();
        let body_html = markdown.to_html(&chapter.body);
        let numeral = chapter.numeral.clone();
        let title = chapter.title.clone();
        let info = PageInfo {
            path: format!("regras/{}", chapter.slug),
            title: chapter.title.clone(),
            wide: false,
            toc: markdown.headings(&chapter.body),
            refs: true,
        };
        Page {
            path: format!("regras/{}/index.html", chapter.slug),
            html: self.document(info, Some(&chapter.summary), move || {
                view! { <ChapterPage numeral title body_html prev next/> }.into_any()
            }),
        }
    }

    /// O documento inteiro de uma página. O corpo é desenhado num contexto de
    /// ilhas: só o que é `#[island]` leva marcas de hidratação.
    /// Como [`Site::document`], para as páginas que não vêm do Markdown: dá
    /// `id` aos títulos que não têm e monta o "Nesta página" com eles, como o
    /// `NestaPagina.astro` do site atual faz no navegador
    /// (`heading_ids`). O conteúdo é desenhado duas vezes: a primeira só
    /// para achar os títulos.
    fn document_with_headings(
        &self,
        mut page: PageInfo,
        description: Option<&str>,
        content: impl Fn() -> AnyView + Send + Clone + 'static,
    ) -> String {
        let draft = content.clone();
        let owner = Owner::new_root(Some(Arc::new(SsrSharedContext::new_islands())));
        let html = owner.with(move || draft().to_html());
        page.toc = heading_ids::add_ids(&html).1;
        let doc = self.document(page, description, content);
        let (Some(start), Some(end)) = (doc.find("<main"), doc.find("</main>")) else {
            return doc;
        };
        let main = heading_ids::add_ids(&doc[start..end]).0;
        format!("{}{}{}", &doc[..start], main, &doc[end..])
    }

    fn document(
        &self,
        page: PageInfo,
        description: Option<&str>,
        content: impl FnOnce() -> AnyView + Send + 'static,
    ) -> String {
        let base = self.base.clone();
        let root = base.trim_end_matches('/').to_string();
        let full_title = if page.path.is_empty() {
            "Centelha".to_string()
        } else {
            format!("{} · Centelha", page.title)
        };
        let has_refs = page.refs;
        let page_path = page.path.clone();
        let pkg = pkg_for(&page.path);
        let owner = Owner::new_root(Some(Arc::new(SsrSharedContext::new_islands())));
        let (scripts, mut body) = owner.with(move || {
            let options = LeptosOptions::builder()
                .output_name(pkg)
                .site_pkg_dir("pkg")
                .build();
            let scripts = view! { <HydrationScripts options islands=true root/> }.to_html();
            let scripts = load_islands_now(&without_wasm_preload(&scripts));
            let body = view! { <Layout base page>{content()}</Layout> }.to_html();
            (scripts, body)
        });
        if has_refs {
            body = self.mark_refs(&body);
        }
        // o espaço entre células, termos e opções que o `view!` não deixa (tarefa 109), só no `<main>`, que é o que
        // a busca indexa
        if let (Some(start), Some(end)) = (body.find("<main"), body.find("</main>")) {
            body = format!(
                "{}{}{}",
                &body[..start],
                cell_spacing::space_cells(&body[start..end]),
                &body[end..]
            );
        }
        let description =
            description.unwrap_or("Centelha: sistema de RPG de mesa em d6, do mortal ao semideus.");
        let b = &self.base;
        let supabase = supabase_meta_from_env();
        let conta = login_required_meta(&page_path);
        let bar = account_script(b);
        let mut preloads = String::new();
        for f in PRELOADED_FONTS {
            let _ = fmt::Write::write_fmt(
                &mut preloads,
                format_args!(
                    "<link rel=\"preload\" href=\"{b}assets/fonts/{f}\" as=\"font\" type=\"font/woff2\" crossorigin>\n"
                ),
            );
        }
        format!(
            "<!DOCTYPE html>\n\
<html lang=\"pt-BR\" data-theme=\"escuro\">\n\
<head>\n\
<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{title}</title>\n\
<meta name=\"description\" content=\"{description}\">\n\
{robots}<link rel=\"icon\" href=\"{b}favicon.ico\" sizes=\"any\">\n\
<link rel=\"icon\" href=\"{b}favicon.svg\" type=\"image/svg+xml\">\n\
<link rel=\"icon\" href=\"{b}favicon-32.png\" type=\"image/png\" sizes=\"32x32\">\n\
<link rel=\"icon\" href=\"{b}favicon-16.png\" type=\"image/png\" sizes=\"16x16\">\n\
<link rel=\"manifest\" href=\"{b}manifest.webmanifest\">\n\
<link rel=\"apple-touch-icon\" href=\"{b}icon-192-v2.png\">\n\
<meta name=\"theme-color\" content=\"{DEFAULT_THEME_COLOR}\">\n\
<script>{HEAD_SCRIPT}</script>\n\
{preloads}<link rel=\"stylesheet\" href=\"{b}assets/site.css\">\n\
<meta name=\"centelha-ref-index\" content=\"{b}ref-index.json\">\n\
{supabase}{conta}{scripts}\n{bar}\
</head>\n\
<body>\n{body}\n</body>\n\
</html>\n",
            title = escape_html(&full_title),
            description = escape_html(description),
            robots = if out_of_search(&page_path) {
                "<meta name=\"robots\" content=\"noindex\">\n"
            } else {
                ""
            },
        )
    }

    /// Grava as páginas, a folha de estilo, as fontes e os ícones em `out_dir`. Devolve
    /// as páginas gravadas.
    pub fn write(&self, out_dir: &Path) -> Result<Vec<Page>, SiteError> {
        let pages = self.pages();
        for page in &pages {
            let path = out_dir.join(&page.path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(io_error(parent))?;
            }
            std::fs::write(&path, &page.html).map_err(io_error(&path))?;
        }
        let assets = out_dir.join("assets");
        std::fs::create_dir_all(&assets).map_err(io_error(&assets))?;
        let css = assets.join("site.css");
        std::fs::write(&css, STYLESHEET).map_err(io_error(&css))?;
        let account = assets.join("account.js");
        std::fs::write(&account, ACCOUNT_SCRIPT).map_err(io_error(&account))?;
        let fonts = assets.join("fonts");
        std::fs::create_dir_all(&fonts).map_err(io_error(&fonts))?;
        for (name, bytes) in FONTS {
            let path = fonts.join(name);
            std::fs::write(&path, bytes).map_err(io_error(&path))?;
        }
        let art = assets.join("equipamento");
        std::fs::create_dir_all(&art).map_err(io_error(&art))?;
        for (name, bytes) in EQUIPMENT_ART {
            let path = art.join(name);
            std::fs::write(&path, bytes).map_err(io_error(&path))?;
        }
        let map = out_dir.join(grid_page::MAP_FILE);
        if let Some(dir) = map.parent() {
            std::fs::create_dir_all(dir).map_err(io_error(dir))?;
        }
        std::fs::write(&map, grid_page::MAP_BYTES).map_err(io_error(&map))?;
        let ready = assets.join("grid/mapas");
        std::fs::create_dir_all(&ready).map_err(io_error(&ready))?;
        for m in ready_maps::all() {
            let path = ready.join(format!("{}.json", m.id));
            std::fs::write(&path, m.text).map_err(io_error(&path))?;
            if let Some(plan) = map_plan::svg(m.text, m.name) {
                let path = ready.join(format!("{}.svg", m.id));
                std::fs::write(&path, plan).map_err(io_error(&path))?;
            }
        }
        let index = out_dir.join("ref-index.json");
        std::fs::write(&index, self.ref_index_json()).map_err(io_error(&index))?;
        self.copy_public_files(out_dir)?;
        self.copy_bestiary_images(out_dir)?;
        self.copy_armorium_images(out_dir)?;
        // o card completo de cada criatura, que o editor do bestiário busca ao abrir uma
        creature_files::write_creature_files(&self.content_dir, out_dir)?;
        // o bestiário magro que a aba Criaturas da mesa busca ao abrir
        table_bestiary::write_table_bestiary(&self.content_dir, out_dir)?;
        // a imagem da peça de cada criatura, que as duas páginas do combate buscam depois do primeiro quadro
        creature_art::write_piece_art(&self.content_dir, &self.base, out_dir)?;
        // as tabelas do card da criatura da mesa (F7b): o nome das Artes e a Vida pela massa
        table_bestiary::write_card_tables(&self.content_dir, out_dir)?;
        // os nomes, as regras e o equipamento da ficha resumida, que o pacote dela busca no primeiro clique
        let card = out_dir.join(centelha_ficha_card::DATA_FILE);
        if let Some(parent) = card.parent() {
            std::fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        let json = centelha_ficha_card::data_json(&self.content_dir)
            .map_err(|e| SiteError::Page(format!("dados da ficha resumida: {e}")))?;
        std::fs::write(&card, json).map_err(io_error(&card))?;
        Ok(pages)
    }

    /// A marcação das referências.
    pub fn refs(&self) -> refs::Refs<'_> {
        refs::Refs::new(&self.ref_targets)
    }

    /// O índice de referências, na ordem do site atual.
    pub fn ref_targets(&self) -> &[ref_index::RefTarget] {
        &self.ref_targets
    }

    /// Marca as referências no `<main>` da página pronta (como o site
    /// atual, que varre o `<main>` inteiro: a trilha e o numeral do capítulo
    /// entram, e a ordem do "uma vez por bloco" fica a mesma) e grava os dados
    /// do cartão no `<script>` que a casca deixou vazio.
    fn mark_refs(&self, body: &str) -> String {
        let (Some(start), Some(end)) = (body.find("<main"), body.find("</main>")) else {
            return body.to_string();
        };
        // Na ficha, o texto que a ilha escreve depois entra na regra
        // (`sheet_page::island_texts`).
        let islands = if body.contains("id=\"ficha-atributos\"") {
            sheet_page::island_texts(&self.sheet_data)
        } else {
            Vec::new()
        };
        let marked = self.refs().mark_with_islands(&body[start..end], &islands);
        let json = self.refs_json(&marked).unwrap_or_else(|| "[]".to_string());
        let mut out = String::with_capacity(body.len() + marked.html.len());
        out.push_str(&body[..start]);
        out.push_str(&marked.html);
        out.push_str(&body[end..].replacen(pages::REF_DATA_SLOT, &json, 1));
        out
    }

    /// O `ref-index.json`, no mesmo endereço e no mesmo formato do site atual
    /// (`src/pages/ref-index.json.ts`): o índice inteiro (`ref_index`). O
    /// painel dos fixados (`crate::bookmarks`) o baixa sob demanda.
    pub fn ref_index_json(&self) -> String {
        let items: Vec<leptos::serde_json::Value> = self
            .ref_targets
            .iter()
            .map(ref_index::RefTarget::to_json)
            .collect();
        leptos::serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string())
    }

    /// Uma página de teste das ilhas que ainda não têm página portada (o
    /// cartão das formas e o voltar ao topo, das páginas das Artes). Não vai
    /// para o `dist/`: o binário só a grava com `--test-page`.
    pub fn test_page(&self) -> Page {
        let info = PageInfo {
            path: "teste-ilhas".to_string(),
            title: "Teste das ilhas".to_string(),
            wide: false,
            toc: Vec::new(),
            refs: false,
        };
        Page {
            path: "teste-ilhas/index.html".to_string(),
            html: self.document(info, None, move || view! { <IslandsTestPage/> }.into_any()),
        }
    }

    /// Os dados do cartão para a página, num JSON para o
    /// `<script type="application/json">` que a ilha lê. `None` sem nada.
    ///
    /// O cartão acha o item de um elemento como o `entityFor` do site atual,
    /// e cada item vai com o caminho por onde é achado (`via`):
    /// - `ref`: um termo marcado (`data-ref`); vale o último item de
    ///   auto-link com o id (a Integridade marcada mostra a Habilidade);
    /// - `hash`: o `#id` de um link ou o `data-id` de um nó da árvore; vale o
    ///   último termo, Técnica ou Arte com o id;
    /// - `path`: o último trecho do caminho de um link (`caminhos/vento/`);
    ///   vale a Proeza com o id.
    fn refs_json(&self, marked: &refs::Marked) -> Option<String> {
        let last =
            |pred: &dyn Fn(&ref_index::RefTarget) -> bool| self.ref_targets.iter().rposition(pred);
        let by_hash = |id: &str| {
            last(&|t| matches!(t.kind.as_str(), "termo" | "técnica" | "arte") && t.id == id)
        };
        let mut found: Vec<(&str, usize)> = Vec::new();
        let mut add = |via: &'static str, i: usize| {
            if !found.contains(&(via, i)) {
                found.push((via, i));
            }
        };
        for id in marked.ids() {
            if let Some(i) = last(&|t| t.autolink && t.id == id) {
                add("ref", i);
            }
        }
        let html = &marked.html;
        for href in attr_values(html, "href") {
            if !href.starts_with('/') && !href.starts_with('#') {
                continue;
            }
            let (path, fragment) = href.split_once('#').unwrap_or((href, ""));
            if let Some(i) = Some(fragment).filter(|f| !f.is_empty()).and_then(by_hash) {
                add("hash", i);
                continue;
            }
            let segment = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            if let Some(i) = last(&|t| t.kind == "caminho" && t.id == segment) {
                add("path", i);
            }
        }
        for id in attr_values(html, "data-id") {
            if let Some(i) = by_hash(id) {
                add("hash", i);
            }
        }
        if found.is_empty() {
            return None;
        }
        let items: Vec<leptos::serde_json::Value> = found
            .iter()
            .map(|&(via, i)| {
                let t = &self.ref_targets[i];
                let mut item = leptos::serde_json::json!({
                    "id": t.id,
                    "via": via,
                    "kind": t.kind,
                    "name": t.name,
                    "url": t.url,
                    "summary": t.summary,
                });
                if let Some(levels) = t.detail.as_ref().and_then(|d| d.levels.as_ref()) {
                    item["levels"] = levels.clone();
                }
                item
            })
            .collect();
        let json = leptos::serde_json::to_string(&items).ok()?;
        // Dentro de <script>, `</` fecharia a etiqueta.
        Some(json.replace("</", "<\\/"))
    }

    /// Os links internos das páginas que não têm destino no site gerado (as
    /// páginas ainda não portadas), com quantas vezes cada um aparece.
    pub fn missing_links(&self, pages: &[Page]) -> Result<Vec<links::MissingLink>, SiteError> {
        let mut files: Vec<String> = pages.iter().map(|p| p.path.clone()).collect();
        files.push("assets/site.css".to_string());
        files.push("assets/account.js".to_string());
        files.extend(FONTS.iter().map(|(name, _)| format!("assets/fonts/{name}")));
        files.extend(
            EQUIPMENT_ART
                .iter()
                .map(|(name, _)| format!("assets/equipamento/{name}")),
        );
        files.push(grid_page::MAP_FILE.to_string());
        files.extend(ready_maps::all().flat_map(|m| {
            ["json", "svg"].map(|kind| format!("assets/grid/mapas/{}.{kind}", m.id))
        }));
        let public = self.content_dir.join("public");
        for entry in std::fs::read_dir(&public).map_err(io_error(&public))? {
            let entry = entry.map_err(io_error(&public))?;
            if entry.path().is_file() {
                files.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        files.extend(
            self.armorium
                .files()
                .into_iter()
                .map(|f| format!("{}/{f}", armorium::IMAGE_DIR)),
        );
        for dir in bestiary::IMAGE_DIRS {
            let folder = public.join(dir);
            for entry in std::fs::read_dir(&folder).map_err(io_error(&folder))? {
                let entry = entry.map_err(io_error(&folder))?;
                files.push(format!("{dir}/{}", entry.file_name().to_string_lossy()));
            }
        }
        Ok(links::missing_links(&self.base, pages, &files))
    }

    /// Copia as imagens do bestiário (`content/public/bestiario/` e
    /// `content/public/bestiario-galeria/`), byte a byte.
    fn copy_bestiary_images(&self, out_dir: &Path) -> Result<(), SiteError> {
        for dir in bestiary::IMAGE_DIRS {
            let from = self.content_dir.join("public").join(dir);
            let to = out_dir.join(dir);
            std::fs::create_dir_all(&to).map_err(io_error(&to))?;
            for entry in std::fs::read_dir(&from).map_err(io_error(&from))? {
                let entry = entry.map_err(io_error(&from))?;
                if entry.path().is_file() {
                    let target = to.join(entry.file_name());
                    std::fs::copy(entry.path(), &target).map_err(io_error(&target))?;
                }
            }
        }
        Ok(())
    }

    /// Copia as imagens do Armorium que o índice lista, byte a byte.
    fn copy_armorium_images(&self, out_dir: &Path) -> Result<(), SiteError> {
        let from = self.content_dir.join("public").join(armorium::IMAGE_DIR);
        let to = out_dir.join(armorium::IMAGE_DIR);
        for file in self.armorium.files() {
            let target = to.join(&file);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(io_error(parent))?;
            }
            std::fs::copy(from.join(&file), &target).map_err(io_error(&target))?;
        }
        Ok(())
    }

    /// Copia os arquivos soltos de `content/public/` (ícones e manifesto)
    /// como estão, byte a byte. As pastas (imagens do bestiário) entram com as
    /// páginas que as usam.
    fn copy_public_files(&self, out_dir: &Path) -> Result<(), SiteError> {
        let public = self.content_dir.join("public");
        for entry in std::fs::read_dir(&public).map_err(io_error(&public))? {
            let entry = entry.map_err(io_error(&public))?;
            let path = entry.path();
            if path.is_file() {
                let target = out_dir.join(entry.file_name());
                std::fs::copy(&path, &target).map_err(io_error(&target))?;
            }
        }
        Ok(())
    }
}

/// Os nomes das Habilidades por id (a coluna Habilidade de Equipamentos),
/// pelo leitor do `centelha-data`.
fn skill_names(content_dir: &Path) -> Result<Vec<(String, String)>, SiteError> {
    Ok(centelha_data::load_skills(content_dir)?
        .into_iter()
        .map(|h| (h.id, h.name))
        .collect())
}

/// Os valores de um atributo (`href`, `data-id`) num trecho de HTML, entre
/// aspas duplas, como o gerador escreve.
fn attr_values<'h>(html: &'h str, name: &str) -> Vec<&'h str> {
    let needle = format!(" {name}=\"");
    html.split(needle.as_str())
        .skip(1)
        .filter_map(|r| r.split('"').next())
        .collect()
}

/// `escalaHabilidade` de `regras.json`: a escala das Habilidades que não
/// trazem a própria, no cartão (como no índice do site atual).
fn skill_scale(content_dir: &Path) -> Result<Option<leptos::serde_json::Value>, SiteError> {
    Ok(rules_json(content_dir)?.get("escalaHabilidade").cloned())
}

/// `regras.json` inteiro, como JSON solto.
fn rules_json(content_dir: &Path) -> Result<leptos::serde_json::Value, SiteError> {
    let path = content_dir.join("data").join("regras.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    leptos::serde_json::from_str(&text).map_err(|e| {
        SiteError::Data(DataError::Json {
            file: Some("data/regras.json".to_string()),
            path: String::new(),
            reason: e.to_string(),
        })
    })
}

/// As escalas que o cartão do glossário mostra em dois termos (Centelha e
/// Força de Vontade), como no índice de referências do site atual
/// (`src/pages/ref-index.json.ts`): `escalaCentelha` e `escalaVontade` de
/// `regras.json`.
///
/// Provisório, como a contagem da página inicial: o `centelha-data` ainda não
/// expõe essas escalas.
fn glossary_scales(
    content_dir: &Path,
) -> Result<HashMap<String, leptos::serde_json::Value>, SiteError> {
    let rules = rules_json(content_dir)?;
    let mut scales = HashMap::new();
    for (id, key) in [("centelha", "escalaCentelha"), ("vontade", "escalaVontade")] {
        if let Some(scale) = rules.get(key) {
            scales.insert(id.to_string(), scale.clone());
        }
    }
    Ok(scales)
}

/// As páginas fora da busca e com `noindex`: o editor do bestiário (tarefa 059), a entrada (tarefa 081), o Grid
/// local (tarefa G003), o ensaio da fita (tarefa G006) e as que
/// exigem login e só têm texto útil depois da sessão (`mesas/`, tarefa 068, `personagem/`, tarefa 071, as da mesa, F5, F7, F9 e F10,
/// e `conta/` e `admin/`, tarefa 106).
/// O `<main>` leva `data-pagefind-ignore="all"`, sem `data-pagefind-body`.
pub(crate) fn out_of_search(path: &str) -> bool {
    [
        editor_page::PATH,
        entrar_page::PATH,
        mesas_page::PATH,
        account_pages::ACCOUNT_PATH,
        account_pages::ADMIN_PATH,
        personagem_page::PATH,
        grid_page::PATH,
        fita_page::PATH,
        table_page::PAGES[0].path,
        table_page::PAGES[1].path,
        table_page::PAGES[2].path,
        table_page::PAGES[3].path,
        table_page::PAGES[4].path,
        combat_page::PATH,
        player_page::PATH,
        maps_page::PAGE.path,
    ]
    .contains(&path)
}

/// Os números da página inicial, contados como o site atual conta: as
/// Técnicas de `tecnicas.json`, os Caminhos distintos delas (as Proezas) e as
/// Artes de `artes.json`.
///
/// Por enquanto a contagem lê os dois arquivos aqui, só pelo tamanho e pelo
/// campo `caminho`: o `centelha-data` ainda não tem os módulos de Técnicas e
/// Artes (entram na fase 2). Quando entrarem, a contagem passa a usá-los.
fn home_counts(content_dir: &Path) -> Result<HomeCounts, SiteError> {
    let read = |name: &str| -> Result<Vec<leptos::serde_json::Value>, SiteError> {
        let path = content_dir.join("data").join(name);
        let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
        leptos::serde_json::from_str(&text).map_err(|e| {
            SiteError::Data(DataError::Json {
                file: Some(format!("data/{name}")),
                path: String::new(),
                reason: e.to_string(),
            })
        })
    };
    let techniques = read("tecnicas.json")?;
    let feats: std::collections::BTreeSet<String> = techniques
        .iter()
        .filter_map(|t| match &t["caminho"] {
            leptos::serde_json::Value::String(id) => Some(id.clone()),
            other => other["id"].as_str().map(str::to_string),
        })
        .collect();
    Ok(HomeCounts {
        feats: feats.len(),
        techniques: techniques.len(),
        arts: read("artes.json")?.len(),
    })
}

/// Escapa texto para dentro de HTML (conteúdo ou atributo entre aspas).
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Os dois `<meta>` que levam o endereço do projeto Supabase e a chave `anon` ao
/// navegador (`<head>` de toda página). Vazio quando falta uma das duas, ou a
/// uma está em branco, ou o endereço não é `http(s)://`: a página sai como
/// sempre, sem o cliente. As duas são públicas por desenho (a segurança é a RLS).
pub fn supabase_meta(url: Option<&str>, anon: Option<&str>) -> String {
    let (Some(url), Some(anon)) = (url.map(str::trim), anon.map(str::trim)) else {
        return String::new();
    };
    let valid_url = url.starts_with("https://") || url.starts_with("http://");
    if !valid_url || anon.is_empty() {
        return String::new();
    }
    format!(
        "<meta name=\"{}\" content=\"{}\">\n<meta name=\"{}\" content=\"{}\">\n",
        crate::SUPABASE_META_URL,
        escape_html(url),
        crate::SUPABASE_META_ANON,
        escape_html(anon)
    )
}

/// O `<script>` da conta: o arquivo à parte, com `defer`.
#[must_use]
pub fn account_script(base: &str) -> String {
    format!("<script src=\"{base}assets/account.js\" defer></script>\n")
}

/// O `<meta>` que marca a página que exige login, ou nada.
#[must_use]
pub fn login_required_meta(path: &str) -> String {
    login_required_meta_in(LOGIN_REQUIRED, path)
}

/// [`login_required_meta`] sobre uma lista dada (a de verdade está vazia até a fase 3 trazer páginas).
#[must_use]
pub fn login_required_meta_in(list: &[&str], path: &str) -> String {
    if list.contains(&path) {
        format!(
            "<meta name=\"{}\" content=\"1\">
",
            crate::account_link::REQUIRE_LOGIN_META
        )
    } else {
        String::new()
    }
}

/// [`supabase_meta`] com as variáveis de build `PUBLIC_SUPABASE_URL` e
/// `PUBLIC_SUPABASE_ANON_KEY`.
fn supabase_meta_from_env() -> String {
    let url = std::env::var(crate::SUPABASE_ENV_URL).ok();
    let anon = std::env::var(crate::SUPABASE_ENV_ANON).ok();
    supabase_meta(url.as_deref(), anon.as_deref())
}

/// O carregador das ilhas do Leptos (`island_script.js`) só pede a cola e o `.wasm` num
/// `requestIdleCallback` sem prazo. Numa página que nunca fica ociosa (CPU lenta e o fundo animado
/// repintando a cada quadro), o pacote não era pedido e nada hidratava (tarefa 069). Aqui o pedido sai
/// direto, quando o script de módulo roda (depois de lido o documento, como todo script de módulo).
/// Medido no bestiário recarregado, 3 a 5 rodadas: a primeira pintura não muda (0,2 s com a CPU 1x,
/// 0,5 a 0,6 s com 4x); as ilhas chegam no mesmo tempo com 1x (0,3 s), antes com 4x (1,5 a 1,7 s,
/// contra 2,0 a 2,3 s com o prazo de 2 s) e com 6x (2,6 a 3,2 s, contra 4,5 a 4,8 s com o prazo e
/// nunca sem ele). Sem fork da biblioteca; se o Leptos mudar o carregador e a troca não achar o trecho,
/// a geração para em vez de seguir com o pedido preso ao ocioso.
fn load_islands_now(scripts: &str) -> String {
    const IDLE: &str = "window.requestIdleCallback(c);";
    assert!(
        scripts.matches(IDLE).count() == 1,
        "o carregador das ilhas do Leptos mudou: sem `{IDLE}` para trocar (tarefa 069)"
    );
    scripts.replace(IDLE, "c();")
}

/// O `HydrationScripts` do Leptos põe um `<link rel="preload">` do `.wasm`, mas
/// no modo de ilhas o carregador só pede o arquivo num `requestIdleCallback`:
/// numa máquina lenta a pré-carga fica segundos sem uso, e o Chrome avisa no
/// console ("preloaded using link preload but not used within a few seconds").
/// A pré-carga sai; o `modulepreload` da cola fica, e a abertura não muda.
/// Desde a tarefa 069 o carregador pede o `.wasm` sem esperar o ocioso ([`load_islands_now`]); devolver
/// a pré-carga ficou como proposta à parte, a medir.
fn without_wasm_preload(scripts: &str) -> String {
    let mut out = String::with_capacity(scripts.len());
    let mut rest = scripts;
    while let Some(i) = rest.find("<link rel=\"preload\"") {
        let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
        let tag = &rest[i..end];
        out.push_str(&rest[..i]);
        if !tag.contains(".wasm\"") {
            out.push_str(tag);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_is_normalized() {
        assert_eq!(normalize_base("/centelha/"), "/centelha/");
        assert_eq!(normalize_base("centelha"), "/centelha/");
        assert_eq!(normalize_base("/"), "/");
        assert_eq!(normalize_base(""), "/");
    }

    #[test]
    fn the_first_browser_bar_color_is_the_default_theme_s() {
        let dark = STYLESHEET.split("[data-theme='escuro'] {").nth(1).unwrap();
        let block = dark.split('}').next().unwrap();
        assert!(block.contains(&format!("--bg-soft: {DEFAULT_THEME_COLOR};")));
        // o site instalado abre com as mesmas cores: a barra e o fundo
        let manifest = include_str!("../../../../content/public/manifest.webmanifest");
        let manifest: leptos::serde_json::Value = leptos::serde_json::from_str(manifest).unwrap();
        assert_eq!(manifest["theme_color"], DEFAULT_THEME_COLOR);
        let bg = manifest["background_color"].as_str().unwrap();
        assert!(block.contains(&format!("--bg: {bg};")));
    }

    #[test]
    fn the_island_loader_does_not_wait_for_idle() {
        let s = "function idle(c) { if (x) { window.requestIdleCallback(c); } else { c(); } }";
        assert_eq!(
            load_islands_now(s),
            "function idle(c) { if (x) { c(); } else { c(); } }"
        );
    }

    #[test]
    #[should_panic(expected = "o carregador das ilhas do Leptos mudou")]
    fn a_changed_loader_stops_the_generator() {
        let _ = load_islands_now("requestIdleCallback(go)");
    }

    #[test]
    fn only_the_wasm_preload_goes() {
        let head = "<link rel=\"modulepreload\" href=\"/pkg/a.js\"><link rel=\"preload\" href=\"/pkg/a_bg.wasm\" as=\"fetch\" type=\"application/wasm\" crossorigin=\"\"><link rel=\"preload\" href=\"/f.woff2\" as=\"font\"><script type=\"module\">x</script>";
        assert_eq!(
            without_wasm_preload(head),
            "<link rel=\"modulepreload\" href=\"/pkg/a.js\"><link rel=\"preload\" href=\"/f.woff2\" as=\"font\"><script type=\"module\">x</script>"
        );
    }
}
