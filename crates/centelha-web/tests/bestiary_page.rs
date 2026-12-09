//! A página do bestiário sem WebAssembly (Prova 1 do ADR 0003, tarefa 050).
//!
//! Gera o site numa pasta temporária e confere, no HTML gravado:
//! - as 40 primeiras fichas abertas, com o texto inteiro de cada uma, e as 286
//!   outras em `<template class="besta-adiada">`, cada uma com o card inteiro;
//! - que o corpo da página tem uma ilha só, a da montagem (fatia 5), e que a
//!   página carrega o WebAssembly do bestiário, e não o da ficha nem o comum;
//! - o bloco dos ids antigos igual ao `content/data/ids-antigos.json`, e cada id
//!   antigo levando, pelo `OldIds::resolve`, a um card da página;
//! - os `data-ord-*` de cada card contra o `sort_ranks` do motor, refeito a
//!   partir dos atributos que o card escreve (nome, nome em inglês, PV, Defesa,
//!   Centelha e Ameaça), na ordem da página.
//!
//! A imagem nunca cortada continua no `full_text.rs`
//! (`bestiary_art_has_its_size_and_is_never_cut`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_engine::bestiary_page::{CardRanks, sort_ranks};
use centelha_web::site::Site;
use centelha_web::site::bestiary::OPEN_CARDS;
use centelha_web::site::text::html_to_text;
use leptos::serde_json::{Value, json};

fn content_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

/// As entidades que o gerador escreve nos atributos.
fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Os atributos de uma etiqueta de abertura (o texto depois do nome), em ordem.
fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tag.trim_start();
    while !rest.is_empty() && !rest.starts_with('>') {
        let end = rest
            .find(|c: char| c == '=' || c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        let name = rest[..end].to_string();
        rest = &rest[end..];
        let value = if let Some(after) = rest.strip_prefix("=\"") {
            let close = after.find('"').unwrap();
            let v = unescape(&after[..close]);
            rest = &after[close + 1..];
            v
        } else {
            String::new()
        };
        out.push((name, value));
        rest = rest.trim_start();
    }
    out
}

/// O fim da etiqueta de abertura que começa em `html[0..]` (o `>` fora das aspas).
fn tag_end(html: &str) -> usize {
    let mut quoted = false;
    for (i, c) in html.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '>' if !quoted => return i,
            _ => {}
        }
    }
    panic!("etiqueta sem fim");
}

/// Um card da página: os atributos, o HTML inteiro e se está adiado.
type Card = (Vec<(String, String)>, String, bool);

/// Cada `<article class="besta">` da página, em ordem: os atributos e o HTML do
/// card inteiro, e se ele está em `<template class="besta-adiada">`.
fn cards(html: &str) -> Vec<Card> {
    const OPEN: &str = "<article class=\"besta\" ";
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = html[at..].find(OPEN) {
        let start = at + i;
        let head_end = start + tag_end(&html[start..]);
        let attrs = attributes(&html[start + OPEN.len()..head_end]);
        // o card termina no `</article>` do mesmo nível (não há `<article>` dentro)
        let end = head_end + html[head_end..].find("</article>").unwrap() + "</article>".len();
        let deferred = html[..start].ends_with("<template class=\"besta-adiada\">");
        out.push((attrs, html[start..end].to_string(), deferred));
        at = end;
    }
    out
}

fn get<'a>(attrs: &'a [(String, String)], name: &str) -> &'a str {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map_or_else(|| panic!("sem {name}"), |(_, v)| v.as_str())
}

#[test]
fn bestiary_page_has_every_card_without_webassembly() {
    let content = content_dir();
    let site = Site::load(&content, "/centelha/").unwrap();
    let out = std::env::temp_dir().join(format!("centelha-bestiary-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    site.write(&out).unwrap();
    let html = std::fs::read_to_string(out.join("bestiario/index.html")).unwrap();
    let data = centelha_web::site::bestiary::load(&content, "/centelha/").unwrap();
    let list = cards(&html);
    assert_eq!(list.len(), data.cards.len(), "um card por criatura");
    assert_eq!(list.len(), 333);

    // As 40 abertas, com o texto inteiro; as outras, cada uma no seu template,
    // com o card inteiro (o painel e o rodapé com os cartões).
    for (n, ((attrs, card, deferred), want)) in list.iter().zip(&data.cards).enumerate() {
        assert_eq!(get(attrs, "id"), want.id, "a ordem da página, posição {n}");
        assert_eq!(*deferred, n >= OPEN_CARDS, "{}: aberta ou adiada", want.id);
        let text = html_to_text(card);
        assert!(text.contains(&want.name), "{}: sem o nome", want.id);
        if let Some(d) = &want.description {
            assert!(text.contains(d.as_str()), "{}: sem a descrição", want.id);
        }
        for part in ["besta-stats", "besta-foot", "treino-tpl"] {
            assert!(card.contains(part), "{}: sem {part}", want.id);
        }
    }
    let open_part = &html[..html.find("<template class=\"besta-adiada\">").unwrap()];
    assert_eq!(
        open_part.matches("<article class=\"besta\" ").count(),
        OPEN_CARDS
    );

    // Uma ilha só no corpo, a da montagem, e o WebAssembly do bestiário.
    let main = &html[html.find("<main").unwrap()..html.find("</main>").unwrap()];
    assert_eq!(
        main.matches("<leptos-island").count(),
        1,
        "uma ilha no corpo"
    );
    assert!(main.contains("<leptos-island data-component=\"BestiaryMount_"));
    assert!(
        html.contains("/pkg/centelha_bestiario.js"),
        "o WebAssembly do bestiário"
    );
    assert!(!html.contains("centelha_ficha"), "o WebAssembly da ficha");
    assert!(
        !html.contains("/pkg/centelha_web.js"),
        "o WebAssembly comum"
    );

    // Os ids antigos: o bloco é o arquivo, e cada id antigo cai num card.
    let open_tag = "<script type=\"application/json\" id=\"ids-antigos\">";
    let block = &html[html.find(open_tag).unwrap() + open_tag.len()..];
    let block = &block[..block.find("</script>").unwrap()];
    let ids = centelha_data::load_old_ids(&content).unwrap();
    assert_eq!(centelha_data::parse_old_ids(block).unwrap(), ids);
    assert_eq!(ids.len(), 304, "o arquivo inteiro");
    let page_ids: std::collections::HashSet<&str> =
        list.iter().map(|(a, _, _)| get(a, "id")).collect();
    for (old, new) in ids.iter() {
        assert!(!page_ids.contains(old), "{old}: id antigo que ainda é card");
        assert_eq!(
            ids.resolve(old, |id| page_ids.contains(id)),
            Some(new),
            "{old}"
        );
    }

    // Os `data-ord-*` contra o `sort_ranks`, refeito dos atributos do card.
    let number = |v: &str| -> Value { v.parse::<f64>().map_or(Value::Null, |x| json!(x)) };
    let rebuilt: Vec<Value> = list
        .iter()
        .map(|(a, _, _)| {
            json!({
                "nome": get(a, "data-nome"),
                "nomeIngles": get(a, "data-en"),
                "combate": {"pv": number(get(a, "data-pv")), "defesa": number(get(a, "data-defesa"))},
                "centelha": number(get(a, "data-centelha")),
                "ameaca": number(get(a, "data-ameaca")),
            })
        })
        .collect();
    let ranks = sort_ranks(&rebuilt.iter().collect::<Vec<_>>());
    for ((attrs, _, _), want) in list.iter().zip(&ranks) {
        let got = CardRanks::from_attributes(
            attrs
                .iter()
                .filter(|(n, _)| n.starts_with("data-ord-"))
                .map(|(n, v)| (n.as_str(), v.as_str())),
        );
        assert_eq!(&got, want, "{}: os data-ord-*", get(attrs, "id"));
        for name in CardRanks::ATTRIBUTES {
            get(attrs, name);
        }
    }
    // Os ranks não são todos iguais (a prova não passa em branco).
    assert!(ranks.iter().any(|r| r.by_key[2] > 0) && ranks.iter().any(|r| r.tie > 300));
    let _ = std::fs::remove_dir_all(&out);
}

/// As chaves do objeto de texto para texto do `ids-antigos.json`, na ordem do
/// arquivo, com as repetidas (o `serde_json` guardaria só uma).
fn object_keys(json: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut chars = json.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => s.extend(chars.next()),
                _ => s.push(c),
            }
        }
        strings.push(s);
    }
    strings.into_iter().step_by(2).collect()
}

/// A nota da Justificativa do ataque não aparece mais no Bestiário que o jogador vê (D-520, T153): só no editor e
/// na conferência. Os dados continuam trazendo a justificativa (331 criaturas), então a página que a escrevesse
/// teria o que mostrar; o `bestiary-top.json` do site atual não tem mais nenhuma `atk-just`.
#[test]
fn the_card_never_writes_the_attack_justification() {
    let content = content_dir();
    let with_text = std::fs::read_dir(content.join("data/bestiario"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("\"justificativa")))
        .count();
    assert!(
        with_text > 300,
        "os dados trazem a justificativa ({with_text})"
    );
    let site = Site::load(&content, "/centelha/").unwrap();
    let out = std::env::temp_dir().join(format!("centelha-bestiary-just-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    site.write(&out).unwrap();
    let html = std::fs::read_to_string(out.join("bestiario/index.html")).unwrap();
    assert!(html.contains("atk-nome"), "os ataques estão na página");
    assert!(
        !html.contains("atk-just"),
        "o card do jogador não escreve a justificativa do ataque"
    );
    assert!(
        !html.contains("class=\"atk-nota atk-just"),
        "nem com a classe de nota"
    );
}

/// A regra do alvo da ilha da montagem (`resolve_target`) contra o
/// `OldIds::resolve`, com os ids da página e o arquivo dos ids antigos.
#[test]
fn the_island_target_rule_is_old_ids_resolve() {
    use centelha_web::bestiary_mount::resolve_target;
    let content = content_dir();
    let ids = centelha_data::load_old_ids(&content).unwrap();
    let data = centelha_web::site::bestiary::load(&content, "/centelha/").unwrap();
    let page: std::collections::HashSet<String> = data.cards.iter().map(|c| c.id.clone()).collect();
    let both = |requested: &str, exists: &dyn Fn(&str) -> bool| {
        let island = resolve_target(requested, exists, |old| ids.new_id(old).map(String::from));
        let engine = ids.resolve(requested, exists).map(String::from);
        assert_eq!(island, engine, "{requested}");
        island
    };
    let on_page = |id: &str| page.contains(id);

    // Os 304 pares: cada id antigo cai no novo.
    assert_eq!(ids.len(), 304);
    for (old, new) in ids.iter() {
        assert_eq!(both(old, &on_page).as_deref(), Some(new), "{old}");
    }
    // Um id que existe na página e também é antigo vale por si.
    let with_old = |id: &str| id == "mon-aasimar" || page.contains(id);
    assert_eq!(
        both("mon-aasimar", &with_old).as_deref(),
        Some("mon-aasimar")
    );
    // Um id que existe e não é antigo, e um que não existe.
    assert_eq!(both("aasimar", &on_page).as_deref(), Some("aasimar"));
    assert_eq!(both("nao-existe-criatura", &on_page), None);
    // Um id antigo cujo novo não existe na página.
    let without_new = |id: &str| id != "aasimar" && page.contains(id);
    assert_eq!(both("mon-aasimar", &without_new), None);

    // As chaves são únicas: o `new_id` do motor pega o primeiro par, e o
    // `JSON.parse` do navegador, o último.
    let text = std::fs::read_to_string(content.join("data/ids-antigos.json")).unwrap();
    let keys = object_keys(&text);
    assert_eq!(keys.len(), 304);
    let unique: std::collections::HashSet<&String> = keys.iter().collect();
    assert_eq!(
        unique.len(),
        keys.len(),
        "chave repetida no ids-antigos.json"
    );
}
