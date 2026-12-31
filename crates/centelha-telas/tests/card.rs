//! O card da criatura (F7b) contra o que o site atual escreve: `card_casos.json` é uma amostra dos casos que o
//! `tools/parity/creature-card.mjs` tira do `cardCriaturaHTML` do `mesa-bestiario.ts` (a criatura magra e a
//! inteira, numa forma, com e sem o equipamento, e os casos de borda: duas imagens, Penalidade no pool,
//! incorpóreo, a massa nas viradas de g, kg e t e nas pontas de uma zona de transição, Aparência nula). O HTML tem de ser o mesmo, byte a byte.
//!
//! As tabelas do card (`dados/mesa-card.json`) são as que o gerador escreve do `content/`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::Path;

use centelha_telas::criaturas::Choices;
use centelha_telas::criaturas::card::{CardTables, CardView, card_alone, creature_card};
use serde_json::{Value, json};

fn cases() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/card_casos.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    // a amostra saiu da fonte no commit do content/, sem mudança local (o gerador confere e anota)
    let source = &v["source"];
    assert_eq!(source["forced"], false, "{source}");
    assert_eq!(source["commit"], source["contentCommit"], "{source}");
    assert_eq!(source["generator"], "tools/parity/creature-card.mjs");
    let origin = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/ORIGEM.txt"),
    )
    .unwrap();
    let commit = source["commit"].as_str().unwrap();
    assert!(
        origin.contains(&format!("commit: {commit}")),
        "a amostra é de {commit}, o content/ é de outro commit"
    );
    v["cases"].as_array().unwrap().clone()
}

/// As tabelas como o gerador as escreve (o nome de cada Arte e a Vida pela massa), tiradas do `content/`.
fn tables() -> CardTables {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |f: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(repo.join("content/data").join(f)).unwrap())
            .unwrap()
    };
    let (arts, rules) = (read("artes.json"), read("regras.json"));
    let names: serde_json::Map<String, Value> = arts
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["id"].as_str().unwrap().to_owned(), a["nome"].clone()))
        .collect();
    CardTables::parse(
        &json!({
            "artes": names,
            "linhasPV": rules["derivados"]["pv"]["massa"]["conta"],
            "densidadeIncorporeoKgM3": rules["criatura"]["faixaMassa"]["densidadeIncorporeoKgM3"],
        })
        .to_string(),
    )
}

fn render(c: &Value, t: &CardTables) -> String {
    let choices = Choices::stored(c["worn"].as_str().unwrap(), c["images"].as_str().unwrap());
    let v = CardView {
        base: "/centelha/",
        choices: &choices,
        tables: t,
        still: false,
    };
    creature_card(&c["m"], &v)
}

#[test]
fn the_card_is_the_one_the_current_site_writes() {
    let t = tables();
    let cases = cases();
    assert!(cases.len() >= 10, "{}", cases.len());
    for c in &cases {
        let got = render(c, &t);
        let want = c["html"].as_str().unwrap();
        if got != want {
            let i = got
                .bytes()
                .zip(want.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let from = i.saturating_sub(80);
            panic!(
                "{}\n  rust: {}\n  site: {}",
                c["label"],
                got.get(from..(i + 120).min(got.len())).unwrap_or("?"),
                want.get(from..(i + 120).min(want.len())).unwrap_or("?")
            );
        }
    }
}

#[test]
fn without_the_tables_the_card_still_opens() {
    // a nota da linha de PV some e a Arte sai pelo id, como quando o arquivo das tabelas não chega
    let t = CardTables::default();
    for c in cases() {
        let got = render(&c, &t);
        assert!(
            got.starts_with("<article class=\"besta cc-besta\">"),
            "{}",
            c["label"]
        );
        assert!(!got.contains("zona de transição"), "{}", c["label"]);
    }
}

#[test]
fn the_text_and_the_links_are_escaped() {
    let m = json!({"id": "x\"y", "nome": "<Ogro>", "nomeIngles": "<Ogre &>", "ameaca": 2,
                   "imagens": ["bestiario/a\".webp", "bestiario/b.webp"],
                   "tecnicas": [{"id": "t\"1", "nome": "<T>", "caminho": "c<"}],
                   "artes": [{"id": "a\"", "nivel": 1}],
                   "combate": {"pv": 5, "defesa": 3, "iniciativa": "<1>"}});
    let choices = Choices::stored("{}", "{}");
    let t = CardTables::default();
    let html = creature_card(
        &m,
        &CardView {
            base: "/centelha/",
            choices: &choices,
            tables: &t,
            still: false,
        },
    );
    assert!(html.contains("<img src=\"/centelha/bestiario/a&quot;.webp\" alt=\"&lt;Ogro&gt;\" data-troca=\"x&quot;y\" />"), "{html}");
    assert!(html.contains("<span class=\"besta-nome-en\">(&lt;Ogre &amp;&gt;)</span>"));
    assert!(html.contains("<a href=\"/centelha/caminhos/c&lt;#t&quot;1\">&lt;T&gt;</a>"));
    assert!(html.contains("<a href=\"/centelha/arcano#a&quot;\">a&quot;</a> 1"));
    assert!(html.contains("<dt>Iniciativa</dt><dd>&lt;1&gt;</dd>"));
    // sem a Defesa, o traço (o site atual escreve "undefined")
    let m = json!({"id": "y", "nome": "Y", "combate": {"pv": 1}});
    let html = creature_card(
        &m,
        &CardView {
            base: "/centelha/",
            choices: &choices,
            tables: &t,
            still: false,
        },
    );
    assert!(html.contains("<dt>Defesa</dt><dd>-</dd>"), "{html}");
}

/// O card de leitura, na caixa do combate: o mesmo da página, sem o que se troca nele.
#[test]
fn the_card_alone_has_nothing_to_press() {
    let m = json!({"id": "x", "nome": "Orc", "imagens": ["a/1.webp", "a/2.webp"], "artes": [{"id": "fogo", "nivel": 1}],
                   "combate": {"pv": 5, "defesa": 3, "vestida": {"defesa": 5, "esquiva": 4}}})
    .to_string();
    let tables = r#"{"artes": {"fogo": "Fogo"}}"#;
    let card = |image: &str, worn: &str| card_alone(&m, tables, "/centelha/", image, worn).unwrap();
    let html = card("", "");
    assert!(
        html.contains("src=\"/centelha/a/1.webp\"") && html.contains(">Fogo</a> 1"),
        "{html}"
    );
    for gone in ["<button", "data-troca", "arte-selo", "trocar"] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    assert!(
        html.contains("A mesa usa: com o equipamento.</p>"),
        "{html}"
    );
    // a escolha deste aparelho, e a imagem da peça
    let html = card("/centelha/g/orc_mini.webp", r#"{"x": "sem"}"#);
    assert!(
        html.contains("A mesa usa: sem o equipamento.</p>"),
        "{html}"
    );
    assert!(
        html.contains("src=\"/centelha/g/orc_mini.webp\"") && !html.contains("a/1.webp"),
        "{html}"
    );
    // sem as tabelas abre; sem a criatura, não
    assert!(card_alone(&m, "", "/", "", "").is_some());
    for bad in ["", "[]", "null"] {
        assert_eq!(card_alone(bad, tables, "/", "", ""), None);
    }
}
