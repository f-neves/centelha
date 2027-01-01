//! Prova 1 do ADR 0003: cada página gravada tem o texto inteiro sem
//! WebAssembly.
//!
//! Gera o site numa pasta temporária e, para cada capítulo, compara o texto do
//! HTML gravado (sem etiquetas) com o texto que os eventos do Markdown de
//! origem dizem, depois das mesmas trocas (diagramas, caminho base,
//! pontuação). Na página inicial, confere numeral, título e resumo de cada
//! capítulo, em ordem. Roda com os dois caminhos base (`/centelha/` e `/`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_web::site::Site;
use centelha_web::site::nav::{NAV, TOOLS};
use centelha_web::site::text::{events_to_text, html_to_text};

fn content_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn temp_out(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("centelha-full-text-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Onde o texto da página deixa de seguir o esperado: o trecho do esperado a
/// partir do ponto em que falta, e o que a página tem no lugar.
fn first_gap(expected: &str, page: &str) -> String {
    // A posição na página onde o esperado começaria (o título vem antes).
    let probe: String = expected.chars().take(40).collect();
    let start = page.find(&probe).unwrap_or(0);
    let tail = &page[start..];
    let common = expected
        .char_indices()
        .zip(tail.chars())
        .find(|((_, a), b)| a != b)
        .map(|((i, _), _)| i)
        .unwrap_or_else(|| expected.len().min(tail.len()));
    let from = expected[..common]
        .char_indices()
        .rev()
        .nth(30)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let wanted: String = expected[from..].chars().take(120).collect();
    let found: String = tail[from.min(tail.len())..].chars().take(120).collect();
    format!("falta a partir de: {wanted:?}\n   a página tem: {found:?}")
}

/// Confere que cada trecho está no texto, na ordem dada.
fn check_in_order(path: &Path, text: &str, parts: &[String], failures: &mut Vec<String>) {
    let mut rest = text;
    for part in parts {
        match rest.find(part.as_str()) {
            Some(pos) => rest = &rest[pos + part.len()..],
            None => failures.push(format!("{}: falta, em ordem, {part:?}", path.display())),
        }
    }
}

fn check_site(base: &str) {
    let content = content_dir();
    let site = Site::load(&content, base).expect("o site se lê");
    let out = temp_out(base.trim_matches('/'));
    let pages = site.write(&out).expect("o site se grava");
    // A inicial, os capítulos, o glossário, Equipamentos, as quatro das Artes
    // (o redirecionamento, as regras, o catálogo e os Efeitos), as Técnicas, o rolador, o índice das
    // Proezas, as 51 Proezas, a ficha, o bestiário, o guia do bestiário, o
    // editor do bestiário, a de não encontrada, e as Árvores, o Arcano e a
    // Área do Mestre (tarefa 060), os Marcadores e a Recompensa (tarefa 067), a de entrar (tarefa 081) e
    // Mesas / Fichas (fase 3), Personagem (tarefa 071), as cinco da mesa, Escudo e Grupo (F5), Criaturas (F7), Diário (F10) e Arquivos (F9),
    // as Configurações (tarefa 105), Minha conta e Administração (F2/F11, tarefa 106), o Armorium (ADR 0014) e o
    // Grid local (tarefa G003) com o ensaio da fita do tempo (tarefa G006), o combate da mesa (tarefa 135), o do jogador (tarefa 145)
    // e os mapas do Mestre (ADR 0023).
    assert_eq!(pages.len(), site.chapters().len() + 36 + 52);
    // Os Efeitos saem inteiros no HTML, sem WebAssembly: os 189 cartões.
    let effects = std::fs::read_to_string(out.join("artes/efeitos/index.html")).expect("Efeitos");
    assert_eq!(effects.matches("class=\"panel efeito\"").count(), 189);
    assert_eq!(site.chapters().len(), 28);

    let mut failures = Vec::new();
    let markdown = site.markdown();
    for chapter in site.chapters() {
        let path = out.join("regras").join(&chapter.slug).join("index.html");
        let html = std::fs::read_to_string(&path).expect("a página foi gravada");
        let page = html_to_text(&html);
        let expected = events_to_text(&markdown.events(&chapter.body));
        assert!(expected.len() > 200, "{}: texto curto demais", chapter.slug);
        let heading = format!("Capítulo {} {}", chapter.numeral, chapter.title);
        if !page.contains(&heading) {
            failures.push(format!("{}: falta o cabeçalho {heading:?}", path.display()));
        }
        if !page.contains(&expected) {
            failures.push(format!(
                "{}: {}",
                path.display(),
                first_gap(&expected, &page)
            ));
        }
    }

    let home_path = out.join("index.html");
    // O `<head>` não pré-carrega o `.wasm` (o carregador das ilhas só o pede
    // no ocioso) e ainda pré-carrega a cola.
    let home_head = std::fs::read_to_string(&home_path).expect("início");
    let home_head = &home_head[..home_head.find("</head>").expect("o <head> fecha")];
    assert!(
        !home_head.contains(".wasm\" as=\"fetch\""),
        "pré-carga do .wasm no <head>"
    );
    assert!(
        home_head.contains("rel=\"modulepreload\""),
        "sem o modulepreload da cola"
    );
    let home = html_to_text(&std::fs::read_to_string(&home_path).expect("a página inicial existe"));
    let counts = site.counts();
    let mut home_parts = vec![
        format!("{} Proezas", counts.feats),
        format!("{} Técnicas", counts.techniques),
        format!("{} Artes", counts.arts),
    ];
    home_parts.extend(
        NAV.iter()
            .filter(|n| !n.numeral.is_empty())
            .map(|n| format!("Capítulo {} {}", n.numeral, n.title)),
    );
    home_parts.extend(TOOLS.iter().map(|t| t.title.to_string()));
    check_in_order(&home_path, &home, &home_parts, &mut failures);

    let glossary_path = out.join("glossario").join("index.html");
    let glossary =
        html_to_text(&std::fs::read_to_string(&glossary_path).expect("o glossário existe"));
    let mut glossary_parts = Vec::new();
    for entry in site.glossary() {
        glossary_parts.push(format!("{} {}", entry.term, entry.definition));
        if !entry.aliases.is_empty() {
            glossary_parts.push(format!("· também: {}", entry.aliases.join(", ")));
        }
    }
    check_in_order(&glossary_path, &glossary, &glossary_parts, &mut failures);

    let not_found_path = out.join("404.html");
    let not_found_html = std::fs::read_to_string(&not_found_path).expect("a 404 existe");
    let not_found = html_to_text(&not_found_html);
    let not_found_parts = [
        "404".to_string(),
        "Este caminho não leva a lugar nenhum… ainda.".to_string(),
        "Voltar ao início".to_string(),
        "As Proezas".to_string(),
    ];
    check_in_order(&not_found_path, &not_found, &not_found_parts, &mut failures);
    // Os endereços da 404 são absolutos, com o caminho base: ela é servida
    // de qualquer pasta.
    if !not_found_html.contains(&format!("href=\"{}assets/site.css\"", site.base())) {
        failures.push(format!(
            "{}: a folha de estilo sem o caminho base",
            not_found_path.display()
        ));
    }

    let _ = std::fs::remove_dir_all(&out);
    assert!(
        failures.is_empty(),
        "{} página(s) sem o texto inteiro (base {base}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn every_page_has_the_full_text_with_base() {
    check_site("/centelha/");
}

#[test]
fn every_page_has_the_full_text_without_base() {
    check_site("/");
}

#[test]
fn every_diagram_has_a_drawing() {
    let site = Site::load(&content_dir(), "/").unwrap();
    let markdown = site.markdown();
    let mut figures = 0;
    for chapter in site.chapters() {
        let html = markdown.to_html(&chapter.body);
        assert!(
            !html.contains("class=\"erro\""),
            "{}: diagrama sem desenho",
            chapter.slug
        );
        figures += html.matches("<figure class=\"diagrama-caixa\">").count();
    }
    assert_eq!(figures, 6, "o livro tem seis diagramas (qual-sistema)");
}

#[test]
fn no_link_to_the_source_site_is_left() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    for page in site.pages() {
        assert!(
            !page.html.contains("/centelha-rpg"),
            "{}: link para o site atual",
            page.path
        );
    }
}

/// As fontes saem em `assets/fonts/` byte a byte, cada `url()` da folha de
/// estilo tem o seu arquivo, e as quatro fontes, todas da primeira tela, são
/// pré-carregadas, com o caminho base.
#[test]
fn fonts_are_copied_as_is_and_preloaded() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    let out = temp_out("fontes");
    site.write(&out).unwrap();
    let fonts_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");

    let css = std::fs::read_to_string(out.join("assets/site.css")).unwrap();
    let urls: Vec<&str> = css
        .split("url(fonts/")
        .skip(1)
        .map(|rest| &rest[..rest.find(')').unwrap()])
        .collect();
    assert_eq!(urls.len(), 4, "quatro arquivos de fonte na folha de estilo");
    for name in &urls {
        let copied = std::fs::read(out.join("assets/fonts").join(name)).unwrap();
        let family = if name.starts_with("cinzel") {
            "cinzel"
        } else {
            "eb-garamond"
        };
        let original = std::fs::read(fonts_src.join(family).join(name)).unwrap();
        assert!(copied == original, "{name}: o arquivo mudou na cópia");
    }

    let home = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert_eq!(home.matches("as=\"font\"").count(), 4);
    for font in [
        "eb-garamond-latin-400-normal.woff2",
        "eb-garamond-latin-600-normal.woff2",
        "eb-garamond-latin-400-italic.woff2",
        "cinzel-latin-wght-normal.woff2",
    ] {
        assert!(home.contains(&format!(
            "<link rel=\"preload\" href=\"/centelha/assets/fonts/{font}\" as=\"font\" type=\"font/woff2\" crossorigin>"
        )));
    }
    let _ = std::fs::remove_dir_all(&out);
}

/// Cada capítulo de `content/chapters` está na barra lateral (como capítulo
/// ou como página de um capítulo), e o numeral bate.
#[test]
fn every_chapter_is_in_the_sidebar() {
    let site = Site::load(&content_dir(), "/").unwrap();
    for chapter in site.chapters() {
        let path = format!("regras/{}", chapter.slug);
        let item = NAV
            .iter()
            .find(|n| n.slug == path || n.sub.iter().any(|s| s.slug == path));
        let item = item.unwrap_or_else(|| panic!("{}: fora da barra lateral", chapter.slug));
        assert_eq!(item.numeral, chapter.numeral, "{}", chapter.slug);
    }
}

/// O bestiário (ADR 0006, item 2): cada `<img>` da página (as abertas e as das
/// `<template>`) tem `width` e `height` iguais aos do arquivo, que o gerador
/// copiou; o quadro é 3:2 e a imagem fica inteira (`object-fit: contain`, a
/// altura do quadro), nunca `cover` nem `height: auto`. As sete criaturas sem
/// imagem ficam com o capitular.
#[test]
fn bestiary_art_has_its_size_and_is_never_cut() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    let out = temp_out("bestiario");
    site.write(&out).unwrap();
    let html = std::fs::read_to_string(out.join("bestiario/index.html")).unwrap();
    let attr = |tag: &str, name: &str| -> Option<String> {
        let key = format!(" {name}=\"");
        let start = tag.find(&key)? + key.len();
        Some(tag[start..start + tag[start..].find('"')?].to_string())
    };
    let mut images = 0;
    for piece in html.split("<img ").skip(1) {
        let tag = format!(" {}", &piece[..piece.find('>').unwrap()]);
        let tag = tag.as_str();
        // o visor e o cartão flutuante (fatia 7) começam sem imagem
        if [" id=\"lb-img\"", " id=\"ib-art\""]
            .iter()
            .any(|id| tag.contains(id))
        {
            continue;
        }
        let src = attr(tag, "src").unwrap();
        let file = out.join(src.trim_start_matches("/centelha/"));
        let size = centelha_web::site::bestiary::webp_size(&std::fs::read(&file).unwrap()).unwrap();
        let w: u32 = attr(tag, "width").expect("sem width").parse().unwrap();
        let h: u32 = attr(tag, "height").expect("sem height").parse().unwrap();
        assert_eq!((w, h), size, "{src}");
        images += 1;
    }
    assert_eq!(images, 326, "as criaturas com imagem");
    assert_eq!(html.matches("class=\"capitular cinzel\"").count(), 7);
    // O selo `.sem-regra` (o `BestaCard.astro`): um por Sentido ou Poder de criatura ou forma cuja
    // classe é "sem regra ainda", com o `title` da fonte, e nenhuma linha que termine no texto "(sem regra ainda)".
    let monsters: Vec<leptos::serde_json::Value> = leptos::serde_json::from_str(
        &std::fs::read_to_string(content_dir().join("data/monsters.json")).unwrap(),
    )
    .unwrap();
    let pending = |c: &leptos::serde_json::Value| {
        ["sentidos", "habilidadesEspeciais"]
            .iter()
            .filter_map(|k| c[k].as_array())
            .flatten()
            .filter(|x| x["classe"] == "sem regra ainda")
            .count()
    };
    let seals: usize = monsters
        .iter()
        .map(|c| {
            pending(c)
                + c["formas"]
                    .as_array()
                    .map_or(0, |f| f.iter().map(|f| pending(&f["criatura"])).sum())
        })
        .sum();
    assert_eq!(seals, 10, "a fonte tem 10 itens sem regra ainda");
    let seal = format!(
        "title=\"{}\" class=\"sem-regra\">sem regra ainda</span>",
        centelha_engine::card_text::NO_RULE_TITLE
    );
    assert_eq!(html.matches(&seal).count(), seals);
    assert_eq!(html.matches("(sem regra ainda)</li>").count(), 0);
    assert_eq!(html.matches("<article class=\"besta\" ").count(), 333);
    assert_eq!(
        html.matches("<template class=\"besta-adiada\">").count(),
        333 - 40
    );

    let css = std::fs::read_to_string(out.join("assets/site.css")).unwrap();
    let rule = |selector: &str| -> String {
        let start = css
            .find(&format!("{selector} {{"))
            .unwrap_or_else(|| panic!("sem {selector}"));
        css[start..start + css[start..].find('}').unwrap()].to_string()
    };
    let frame = rule(".besta .arte");
    assert!(frame.contains("aspect-ratio: 3 / 2"), "{frame}");
    let img = rule(".besta .arte img");
    assert!(
        img.contains("object-fit: contain") && img.contains("height: 100%"),
        "{img}"
    );
    for bad in ["object-fit: cover", "height: auto"] {
        assert!(
            !frame.contains(bad) && !img.contains(bad),
            "{bad} no quadro"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}
