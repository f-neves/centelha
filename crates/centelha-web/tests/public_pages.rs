//! As páginas sem ilha da tarefa 060 (`arvore/`, `arcano/` e `mestre/`), no
//! HTML que o gerador escreve: as contagens saem do dado e do motor, e não de
//! número fixo.
//! - `arvore/`: um cartão por Proeza do `caminhos.json`, cada um com o link da
//!   Proeza e "N Técnicas" igual às Técnicas dela no `tecnicas.json`;
//! - `arcano/`: um resumo por Arte do `artes.json`, com o link do catálogo, e
//!   a frase com os totais; a geração falha, dizendo qual, se uma Arte fica
//!   sem resumo ou se um resumo fica sem Arte;
//! - `mestre/`: as linhas de cada tabela iguais às do motor
//!   (`centelha_engine::probabilities`) e dos degraus de `regras.dificuldade`,
//!   e cada célula do mapa com o número e a cor do motor.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use centelha_engine::probabilities;
use centelha_web::site::arcane_page::{self, SUMMARIES};
use centelha_web::site::{Page, Site, arts};

fn content_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn pages() -> &'static [Page] {
    static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
    PAGES.get_or_init(|| Site::load(&content_dir(), "/centelha/").unwrap().pages())
}

fn page(path: &str) -> &'static str {
    &pages()
        .iter()
        .find(|p| p.path == path)
        .unwrap_or_else(|| panic!("sem a página {path}"))
        .html
}

/// O `<main>` da página.
fn main_of(html: &str) -> &str {
    let a = html.find("<main").unwrap();
    let b = html.find("</main>").unwrap();
    &html[a..b]
}

/// O texto sem as etiquetas (a marca do glossário parte as frases em `span`).
fn strip(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// O trecho entre `from` e o primeiro `to` depois dele.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let a = html.find(from).unwrap_or_else(|| panic!("sem {from}")) + from.len();
    let b = html[a..].find(to).unwrap() + a;
    &html[a..b]
}

#[test]
fn tree_has_one_card_per_path_with_its_technique_count() {
    let main = main_of(page("arvore/index.html"));
    let paths = centelha_data::load_paths(&content_dir()).unwrap();
    let techniques = centelha_data::load_techniques(&content_dir()).unwrap();
    assert_eq!(main.matches("class=\"panel pa-card\"").count(), paths.len());
    for p in &paths {
        let href = format!("href=\"/centelha/caminhos/{}/\"", p.id);
        let card = between(main, &href, "</a>");
        let n = techniques.iter().filter(|t| t.path == p.id).count();
        assert!(card.contains(&format!("{n} Técnicas")), "{}: {card}", p.id);
        assert!(strip(card).contains(&p.name), "{}: {card}", p.id);
    }
    for track in ["Trilha Corpo", "Trilha Voz", "Trilha Mente"] {
        assert!(main.contains(track), "{track}");
    }
}

#[test]
fn arcane_has_a_summary_per_art() {
    let main = main_of(page("arcano/index.html"));
    let text = strip(main);
    let data = centelha_data::load_arts(&content_dir()).unwrap();
    assert_eq!(main.matches("class=\"ra-nome\"").count(), data.len());
    for a in &data {
        let href = format!("href=\"/centelha/artes/catalogo/#{}\"", a.id);
        assert!(main.contains(&href), "{}", a.id);
        let (_, summary) = SUMMARIES.iter().find(|(id, _)| *id == a.id).unwrap();
        assert!(text.contains(summary), "{}", a.id);
    }
    let rules = centelha_data::load_rules(&content_dir()).unwrap();
    let elem = arts::load(&content_dir(), &rules).unwrap().elemental.len();
    let line = format!("São {} linhas de feitiçaria: {elem} ", data.len());
    assert!(text.contains(&line), "{line}");
    let univ = data.len() - elem;
    assert!(text.contains(&format!(" (os elementos crus do mundo) e {univ} ")));
}

#[test]
fn arcane_fails_naming_the_art_without_summary() {
    let rules = centelha_data::load_rules(&content_dir()).unwrap();
    let mut all = arts::load(&content_dir(), &rules).unwrap();
    assert!(arcane_page::build(&all, Some("nota")).is_ok());
    assert!(
        arcane_page::build(&all, None)
            .unwrap_err()
            .contains("fronteira")
    );
    all.universal[0].id = "arte-nova".into();
    all.universal[0].name = "Arte Nova".into();
    let e = arcane_page::build(&all, Some("nota")).unwrap_err();
    assert!(e.contains("Arte Nova (arte-nova) não tem resumo"), "{e}");
    let rules = centelha_data::load_rules(&content_dir()).unwrap();
    let mut all = arts::load(&content_dir(), &rules).unwrap();
    let gone = all.elemental.remove(0).id;
    let e = arcane_page::build(&all, Some("nota")).unwrap_err();
    assert!(e.contains(&format!("o resumo de {gone} ")), "{e}");
}

/// As linhas do `<tbody>` da tabela que o título `labelled` nomeia.
fn body_rows<'a>(main: &'a str, labelled: &str) -> Vec<&'a str> {
    let table = between(main, &format!("aria-labelledby=\"{labelled}\""), "</table>");
    between(table, "<tbody>", "</tbody>")
        .split("<tr>")
        .skip(1)
        .collect()
}

#[test]
fn master_tables_match_the_engine() {
    let main = main_of(page("mestre/index.html"));
    let prob = probabilities::probability_rows();
    let rows = body_rows(main, "probabilidades-das-jogadas");
    assert_eq!(rows.len(), prob.len());
    for (r, p) in rows.iter().zip(&prob) {
        assert!(
            r.contains(&format!("<th scope=\"row\" class=\"c\">{}</th>", p.sum)),
            "{r}"
        );
        for t in [p.p80, p.p50, p.p25] {
            assert!(
                r.contains(&format!("<b>{}</b>", t.x)) && r.contains(&format!("({}%)", t.percent)),
                "{r}"
            );
        }
    }
    let heat = probabilities::heat_rows();
    let rows = body_rows(main, "mapa-de-sucesso-soma-dificuldade");
    assert_eq!(rows.len(), heat.len());
    for (r, h) in rows.iter().zip(&heat) {
        assert_eq!(
            r.matches("<td ").count(),
            probabilities::DIFFICULTIES.count()
        );
        for c in &h.cells {
            assert!(
                r.contains(&format!(
                    "<td style=\"background:{};\">{}</td>",
                    c.color, c.percent
                )),
                "{r}"
            );
        }
    }
    let legend = between(
        main,
        "aria-hidden=\"true\" class=\"grad\">",
        "</span><span class=\"cap\">",
    );
    assert_eq!(
        legend.matches("<span style=").count(),
        probabilities::legend().len()
    );
    let ruler = probabilities::ruler_rows();
    let rows = body_rows(main, "escolhendo-a-dificuldade");
    assert_eq!(rows.len(), ruler.len());
    for (r, g) in rows.iter().zip(&ruler) {
        for c in [g.easy, g.medium, g.hard] {
            assert!(
                r.contains(&format!("<b>{}</b>", c.difficulty))
                    && r.contains(&format!("({}%)", c.percent)),
                "{r}"
            );
        }
    }
    let steps =
        probabilities::difficulty_rows(&centelha_data::load_difficulty(&content_dir()).unwrap());
    let rows = body_rows(main, "os-degraus-em-palavras");
    assert_eq!(rows.len(), steps.len());
    for (r, s) in rows.iter().zip(&steps) {
        assert!(
            r.contains(&format!("<b>{}</b>", s.difficulty)) && r.contains(&s.name),
            "{r}"
        );
    }
    assert_eq!(
        body_rows(main, "tarefas-fisicas-e-de-habilidade").len(),
        probabilities::PHYSICAL_EXAMPLES.len()
    );
    assert_eq!(
        body_rows(main, "situacoes-sociais-comuns").len(),
        probabilities::SOCIAL_EXAMPLES.len()
    );
    // cada tabela tem nome (o título) e cabeçalho com escopo
    assert_eq!(
        main.matches("<table").count(),
        main.matches("aria-labelledby=").count()
    );
    assert!(!main.contains("<th>"), "th sem scope");
}

#[test]
fn the_three_pages_are_in_the_menu_and_use_the_common_package() {
    for path in ["arvore", "arcano", "mestre"] {
        let html = page(&format!("{path}/index.html"));
        assert!(
            html.contains("centelha_web_bg.wasm") || html.contains("/pkg/centelha_web"),
            "{path}"
        );
        assert!(
            !html.contains("centelha_ficha") && !html.contains("centelha_bestiario"),
            "{path}"
        );
        assert!(html.contains("data-pagefind-body"), "{path}");
    }
}

// ------------------------------------------------------------ as páginas da tarefa 067

/// `recompensa/`: o pacote próprio, os dados para a ilha, a tabela de cada faixa de `renda.json` (com
/// `caption` e `th scope`) e o resultado dos valores iniciais já escrito, igual ao da ilha.
#[test]
fn the_reward_page_brings_its_package_the_table_and_the_initial_result() {
    use centelha_web::reward_calc::{Output, initial_fields, update};
    let html = page("recompensa/index.html");
    assert!(html.contains("centelha_recompensa"), "o pacote da página");
    assert!(!html.contains("pkg/centelha_web.js"), "o comum não entra");
    let main = main_of(html);
    assert!(main.contains("id=\"recompensa-dados\""));
    let p = centelha_data::load_reward_params(&content_dir()).unwrap();
    let income = centelha_data::load_income(&content_dir()).unwrap();
    assert_eq!(main.matches("<th scope=\"row\">").count(), income.len());
    assert!(main.contains("<caption"));
    assert!(main.contains("data-rc-so=\"pericia\" hidden"));
    let Output::Purse { line, receipt } = update(&initial_fields(&p), &p) else {
        panic!("os valores iniciais sem bolsa");
    };
    let text = strip(main);
    assert!(text.contains(&line), "{line}");
    for item in &receipt {
        assert!(text.contains(item.as_str()), "{item}");
    }
    assert_eq!(main.matches("class=\"rc-item\"").count(), receipt.len());
}

/// `marcadores/`: o pacote comum (a lista mora na ilha `Markers`), os dois blocos de dados com os ids que a
/// ilha lê, e a frase da lista vazia.
#[test]
fn the_markers_page_brings_the_two_blocks_and_the_empty_sentence() {
    use centelha_web::markers::{ARTS_ID, LIST_ID, TECHNIQUES_ID};
    use centelha_web::site::marker_data;
    assert_eq!(TECHNIQUES_ID, marker_data::TECHNIQUES_ID);
    assert_eq!(ARTS_ID, marker_data::ARTS_ID);
    let html = page("marcadores/index.html");
    assert!(html.contains("pkg/centelha_web.js"), "o pacote comum");
    let main = main_of(html);
    assert!(main.contains(&format!("id=\"{LIST_ID}\"")));
    assert!(main.contains(&format!("id=\"{TECHNIQUES_ID}\"")));
    assert!(main.contains(&format!("id=\"{ARTS_ID}\"")));
    assert!(main.contains("data-component=\"Markers_"));
    assert!(strip(main).contains(centelha_engine::markers::NOTHING_MARKED));
}

/// Nenhuma página espera o navegador ficar ocioso para pedir o pacote das ilhas (tarefa 069).
#[test]
fn no_page_waits_for_idle_to_load_the_islands() {
    for p in pages() {
        assert!(!p.html.contains("requestIdleCallback(c)"), "{}", p.path);
        if p.html.contains("leptos-island") {
            assert!(
                p.html.contains("import(`${root}/${pkg_path}/"),
                "{}",
                p.path
            );
        }
    }
}

// ------------------------------------------------------------ o Grid local (tarefa G003)

/// `grid/`: o pacote próprio, `noindex` e fora da busca, o canvas e o bloco de dados (o mapa de teste e 60
/// ilustrações do bestiário, cada uma com o arquivo em `content/public/` e o tamanho dele); nenhuma outra
/// página leva a ela.
#[test]
fn the_grid_page_brings_its_package_and_data_and_no_page_links_to_it() {
    use centelha_grid_view::ids;
    use centelha_web::site::grid_page::{ARTS, MAP_FILE, PATH};
    use leptos::serde_json::Value;
    let html = page(&format!("{PATH}/index.html"));
    assert!(html.contains("pkg/centelha_grid.js"), "o pacote da página");
    assert!(!html.contains("pkg/centelha_web.js"), "o comum não entra");
    assert!(html.contains("<meta name=\"robots\" content=\"noindex\">"));
    assert!(html.contains("data-pagefind-ignore=\"all\""));
    assert!(html.contains(&format!("id=\"{}\"", ids::CANVAS)));
    // G008: a área olha muro e o Leque nasce na frente de quem lança; os avisos provisórios saíram
    assert!(!html.contains("ainda não olha muro") && !html.contains("atravessa muro"));
    assert!(html.contains("começam na frente de quem lança"));
    // G009: a altura na sala (a mureta, o palco, o custo de subir e a recusa da descida)
    assert!(html.contains("a mureta esconde quem está caído atrás dela"));
    assert!(html.contains("cada metro subido conta 2, ou 1,5 para o quadrúpede"));
    let start = format!("id=\"{}\">", ids::DATA);
    let data = html
        .split_once(&start)
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    let data: Value = leptos::serde_json::from_str(data).unwrap();
    assert_eq!(data["mapa"], format!("/centelha/{MAP_FILE}"));
    let arts = data["artes"].as_array().unwrap();
    assert_eq!(arts.len(), ARTS);
    for a in arts {
        let src = a["src"].as_str().unwrap();
        let file = content_dir()
            .join("public")
            .join(src.trim_start_matches("/centelha/"));
        let bytes = std::fs::read(&file).unwrap_or_else(|_| panic!("sem o arquivo de {src}"));
        let size = centelha_web::site::bestiary::webp_size(&bytes).unwrap();
        assert_eq!(
            (a["w"].as_u64().unwrap(), a["h"].as_u64().unwrap()),
            (u64::from(size.0), u64::from(size.1)),
            "{src}"
        );
        assert!(!a["nome"].as_str().unwrap().is_empty(), "{src}");
        // a galeria nova, na miniatura; só quem não tem galeria fica com a antiga
        assert!(
            src.ends_with("_01_mini.webp") || src.contains("cao-de-guerra-nessiano"),
            "{src}"
        );
    }
    // o Grid leva só ao ensaio da fita (tarefa G006); nenhuma outra página leva ao Grid nem ao ensaio
    assert!(html.contains(&format!(
        "href=\"/centelha/{}/\"",
        centelha_web::site::fita_page::PATH
    )));
    let link = format!("href=\"/centelha/{PATH}/");
    for p in pages()
        .iter()
        .filter(|p| p.path != format!("{PATH}/index.html"))
    {
        assert!(!p.html.contains(&link), "{} leva ao Grid", p.path);
    }
}

/// `grid/fita/` (tarefa G006): estática, com `noindex` e fora da busca, sem o pacote do Grid; os quatro quadros
/// prontos, cada um com a fila e as três variações, e o primeiro marcado.
#[test]
fn the_time_strip_rehearsal_is_static_and_has_its_frames() {
    use centelha_web::site::fita_page::{PATH, TICKS};
    let html = page(&format!("{PATH}/index.html"));
    assert!(html.contains("<meta name=\"robots\" content=\"noindex\">"));
    assert!(html.contains("data-pagefind-ignore=\"all\""));
    assert!(
        !html.contains("centelha_grid"),
        "o pacote do Grid não entra"
    );
    assert!(!html.contains("<img"), "sem ilustração");
    for t in TICKS {
        assert!(
            html.contains(&format!("id=\"fita-t{t}\"")),
            "o botão do Tick {t}"
        );
        let frame = html
            .split_once(&format!("data-t=\"{t}\""))
            .unwrap_or_else(|| panic!("o quadro do Tick {t}"))
            .1;
        let frame = frame.split("data-t=\"").next().unwrap();
        assert!(
            frame.contains(&format!("Tick {t}: quem declara")),
            "a fila do {t}"
        );
        for v in ["a", "b", "c"] {
            assert!(
                frame.contains(&format!("data-variacao=\"{v}\"")),
                "a variação {v} no {t}"
            );
        }
        assert!(frame.contains("Tudo começa junto; resolve na ordem inversa da declaração"));
    }
    assert_eq!(
        html.matches("\" checked class=\"fita-radio\"").count(),
        1,
        "um quadro marcado"
    );
    assert!(
        html.contains(&format!("id=\"fita-t{}\" checked", TICKS[0])),
        "o primeiro"
    );
}
