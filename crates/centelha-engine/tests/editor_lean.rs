//! Os dados enxutos do editor do bestiário (`centelha_data::editor_data`) contra os arquivos
//! inteiros: os tipos lidos são iguais, e as saídas do editor (a prévia, o card, o contrato da fonte e
//! do rascunho, o JSON e a rolagem de ataque) saem iguais nas fontes todas, na criatura nova e
//! numa grade de peças, massas, Centelhas e Ameaças.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_data::editor_data::{
    EditorBlocks, EditorTexts, editor_blocks, parse_ids, parse_pairs,
};
use centelha_engine::bestiary_card::{CardTables, bestiary_card};
use centelha_engine::bestiary_editor as ed;
use centelha_engine::bestiary_source::{SourceCatalogs, SourceContract};
use centelha_engine::creature::Tables;
use common::repo;
use serde_json::{Value, json};

const FILES: [&str; 9] = [
    "regras",
    "armas",
    "armaduras",
    "escudos",
    "habilidades",
    "tecnicas",
    "artes",
    "efeitos",
    "elementos-vocab",
];

fn texts() -> Vec<String> {
    FILES
        .iter()
        .map(|f| std::fs::read_to_string(repo().join(format!("content/data/{f}.json"))).unwrap())
        .collect()
}

fn blocks_of(t: &[String]) -> EditorBlocks {
    editor_blocks(&EditorTexts {
        rules: &t[0],
        weapons: &t[1],
        armors: &t[2],
        shields: &t[3],
        skills: &t[4],
        techniques: &t[5],
        arts: &t[6],
        effects: &t[7],
        element_vocab: &t[8],
    })
    .unwrap()
}

struct State {
    tables: CardTables,
    contract: SourceContract,
}

/// Os catálogos inteiros, como os testes de paridade os montam.
fn full(t: &[String]) -> State {
    let creature = Tables::new(
        centelha_data::parse_rules(&t[0]).unwrap(),
        centelha_data::parse_weapons(&t[1]).unwrap(),
        centelha_data::parse_armors(&t[2]).unwrap(),
        centelha_data::parse_shields(&t[3]).unwrap(),
    );
    let raw = |s: &str| serde_json::from_str::<Value>(s).unwrap();
    let tables = CardTables::new(
        creature,
        raw(&t[1]),
        raw(&t[0]),
        &raw(&t[4]),
        &centelha_data::parse_techniques(&t[5]).unwrap(),
        &centelha_data::parse_arts(&t[6]).unwrap(),
    )
    .unwrap();
    let contract = SourceContract::new(&SourceCatalogs::from_json(&t[6], &t[7], &t[8]).unwrap());
    State { tables, contract }
}

/// Os dados enxutos, lidos como a página do editor os lê.
fn lean_of(b: &EditorBlocks) -> State {
    let creature = Tables::new(
        centelha_data::parse_rules(&b.rules).unwrap(),
        centelha_data::parse_weapons(&b.weapons).unwrap(),
        centelha_data::parse_armors(&b.armors).unwrap(),
        centelha_data::parse_shields(&b.shields).unwrap(),
    );
    let raw = |s: &str| serde_json::from_str::<Value>(s).unwrap();
    let tables = CardTables::from_lean(
        creature,
        raw(&b.weapons),
        raw(&b.rules),
        parse_ids(&b.skills).unwrap(),
        parse_pairs(&b.techniques).unwrap(),
        parse_pairs(&b.arts).unwrap(),
    )
    .unwrap();
    let contract = SourceContract::new(&SourceCatalogs {
        art_ids: parse_pairs(&b.arts)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
        effect_ids: parse_ids(&b.effects).unwrap(),
        element_words: parse_ids(&b.element_vocab).unwrap(),
    });
    State { tables, contract }
}

/// Tudo o que o editor devolve para uma fonte, num texto só.
fn outputs(s: &State, v: &Value) -> String {
    let mut out = String::new();
    let mut put = |label: &str, x: String| {
        out.push_str(label);
        out.push_str(": ");
        out.push_str(&x);
        out.push('\n');
    };
    put(
        "prévia",
        format!(
            "{:?}",
            ed::derived_preview(&s.tables, v).map(|x| ed::to_json(&x))
        ),
    );
    put(
        "card",
        format!("{:?}", bestiary_card(&s.tables, v).map(|x| ed::to_json(&x))),
    );
    put(
        "fonte",
        format!(
            "{:?}",
            s.contract.validate_source(v).map(|x| ed::to_json(&x))
        ),
    );
    put(
        "rascunho",
        format!(
            "{:?}",
            s.contract.validate_draft(v).map(|x| ed::to_json(&x))
        ),
    );
    put("json", format!("{:?}", s.contract.to_json(v)));
    put("faltas", format!("{:?}", ed::draft_gaps(v)));
    put("marcadores", ed::to_json(&ed::draft_with_placeholders(v)));
    for a in v["ataques"].as_array().into_iter().flatten() {
        if let Some(name) = a["nome"].as_str() {
            put(
                &format!("ataque {name}"),
                format!("{:?}", ed::attack_roll(&s.tables, v, name)),
            );
        }
    }
    out
}

fn sources() -> Vec<Value> {
    let dir = repo().join("content/data/bestiario");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut out: Vec<Value> = files
        .iter()
        .map(|p| serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap())
        .collect();
    out.push(ed::new_creature());
    out
}

#[test]
fn the_types_read_from_the_lean_data_are_the_types_read_from_the_whole_files() {
    let t = texts();
    let b = blocks_of(&t);

    // as regras: o que o motor lê de `Rules` (as outras três, `arcane_full` e as duas escalas, só o
    // gerador do site lê)
    let (a, l) = (
        centelha_data::parse_rules(&t[0]).unwrap(),
        centelha_data::parse_rules(&b.rules).unwrap(),
    );
    assert_eq!(a.sheet, l.sheet);
    assert_eq!(a.creature, l.creature);
    assert_eq!(a.hp_by_mass, l.hp_by_mass);
    assert_eq!(a.scale_by_size, l.scale_by_size);

    // as peças: o que o motor lê de cada uma (`id`, `name`, `tags` e o bloco de números)
    let (a, l) = (
        centelha_data::parse_weapons(&t[1]).unwrap(),
        centelha_data::parse_weapons(&b.weapons).unwrap(),
    );
    assert_eq!(a.len(), l.len());
    for (x, y) in a.iter().zip(&l) {
        assert_eq!(
            (&x.id, &x.name, &x.tags, &x.stats),
            (&y.id, &y.name, &y.tags, &y.stats)
        );
    }
    let (a, l) = (
        centelha_data::parse_armors(&t[2]).unwrap(),
        centelha_data::parse_armors(&b.armors).unwrap(),
    );
    assert_eq!(a.len(), l.len());
    for (x, y) in a.iter().zip(&l) {
        assert_eq!(
            (&x.id, &x.name, &x.tags, &x.stats),
            (&y.id, &y.name, &y.tags, &y.stats)
        );
    }
    let (a, l) = (
        centelha_data::parse_shields(&t[3]).unwrap(),
        centelha_data::parse_shields(&b.shields).unwrap(),
    );
    assert_eq!(a.len(), l.len());
    for (x, y) in a.iter().zip(&l) {
        assert_eq!(
            (&x.id, &x.name, &x.tags, &x.stats),
            (&y.id, &y.name, &y.tags, &y.stats)
        );
    }

    // as listas: na ordem do arquivo
    let skills: Vec<String> = centelha_data::parse_skills(&t[4])
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(skills, parse_ids(&b.skills).unwrap());
    let pairs = |names: Vec<(String, String)>| names;
    assert_eq!(
        pairs(
            centelha_data::parse_techniques(&t[5])
                .unwrap()
                .into_iter()
                .map(|x| (x.id, x.name))
                .collect()
        ),
        parse_pairs(&b.techniques).unwrap()
    );
    assert_eq!(
        pairs(
            centelha_data::parse_arts(&t[6])
                .unwrap()
                .into_iter()
                .map(|x| (x.id, x.name))
                .collect()
        ),
        parse_pairs(&b.arts).unwrap()
    );
    let whole = SourceCatalogs::from_json(&t[6], &t[7], &t[8]).unwrap();
    assert_eq!(whole.effect_ids, parse_ids(&b.effects).unwrap());
    assert_eq!(whole.element_words, parse_ids(&b.element_vocab).unwrap());
}

#[test]
fn the_editor_gives_the_same_outputs_with_lean_and_whole_data_on_every_source() {
    let t = texts();
    let (a, l) = (full(&t), lean_of(&blocks_of(&t)));
    let list = sources();
    assert!(list.len() > 300, "{}", list.len());
    let mut ok_cards = 0;
    for v in &list {
        let (x, y) = (outputs(&a, v), outputs(&l, v));
        assert_eq!(x, y, "{}", v["id"]);
        if x.contains("card: Ok(") {
            ok_cards += 1;
        }
    }
    // as fontes de verdade passam: o teste não é de erro igual a erro
    assert!(ok_cards >= list.len() - 1, "{ok_cards} de {}", list.len());
}

/// Uma fonte de verdade com uma arma do catálogo e uma armadura vestida, para variar.
fn template(list: &[Value]) -> Value {
    list.iter()
        .find(|c| c["id"] == "arconte-trombeta")
        .expect("arconte-trombeta")
        .clone()
}

#[test]
fn the_editor_gives_the_same_outputs_on_a_grid_of_pieces_masses_sparks_and_threats() {
    let t = texts();
    let (a, l) = (full(&t), lean_of(&blocks_of(&t)));
    let list = sources();
    let base = template(&list);
    let ids = |f: usize| -> Vec<String> {
        serde_json::from_str::<Vec<Value>>(&t[f])
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut cases: Vec<Value> = Vec::new();
    // cada arma do catálogo, em cada ataque (a mesma arma como ataque e como peça do arsenal)
    for w in ids(1) {
        let mut v = base.clone();
        v["ataques"] = json!([{"nome": "Golpe", "arma": w, "justificativa": "grade"}]);
        cases.push(v);
    }
    // cada armadura, vestida
    for x in ids(2) {
        let mut v = base.clone();
        v["equipamento"]["armaduras"] = json!([{"base": x, "vestida": true}]);
        cases.push(v);
    }
    // cada escudo, no arsenal, com cada arma (uma e duas mãos mudam a Defesa)
    for s in ids(3) {
        for w in ["montante", "adaga", "espada-curta", "arco-longo"] {
            let mut v = base.clone();
            v["equipamento"]["arsenal"] = json!([{"ref": format!("e:{s}")}]);
            v["ataques"] = json!([{"nome": "Golpe", "arma": w, "justificativa": "grade"}]);
            cases.push(v);
        }
    }
    // a massa (a tabela de Vida e as zonas de transição) e o Tamanho
    for m in [
        0.000_003,
        0.001,
        0.05,
        0.5,
        1.0,
        3.0,
        8.0,
        20.0,
        45.0,
        70.0,
        80.0,
        110.0,
        160.0,
        250.0,
        400.0,
        700.0,
        1_200.0,
        3_000.0,
        8_000.0,
        20_000.0,
        60_000.0,
        200_000.0,
        1_000_000.0,
    ] {
        for (alt, lar) in [(0.02, 0.01), (1.8, 0.45), (6.0, 2.0), (30.0, 10.0)] {
            let mut v = base.clone();
            v["corpo"]["massa"] = json!(m);
            v["corpo"]["altura"] = json!(alt);
            v["corpo"]["largura"] = json!(lar);
            cases.push(v);
        }
    }
    // a Centelha e a Ameaça
    for c in 0..=12 {
        for th in 1..=6 {
            let mut v = base.clone();
            v["centelha"] = json!(c);
            v["ameaca"] = json!(th);
            cases.push(v);
        }
    }
    // a Couraça e o perfil
    for c in 0..=8 {
        let mut v = base.clone();
        v["couraca"] = json!(c);
        cases.push(v);
    }
    assert!(cases.len() > 200, "{}", cases.len());
    let mut ok = 0;
    for (i, v) in cases.iter().enumerate() {
        let (x, y) = (outputs(&a, v), outputs(&l, v));
        assert_eq!(x, y, "caso {i}");
        if x.contains("card: Ok(") {
            ok += 1;
        }
    }
    // a grade exercita as contas, e não só os erros
    assert!(ok > cases.len() * 3 / 4, "{ok} de {}", cases.len());
}

/// Se o dado enxuto perdesse uma chave que o editor lê, o teste das saídas reprovaria: os
/// controles negativos tiram uma chave dos dados enxutos e conferem que alguma saída muda.
#[test]
fn the_comparison_notices_a_key_the_lean_data_lost() {
    let t = texts();
    let good = blocks_of(&t);
    let a = full(&t);
    let list = sources();
    let differs = |b: &EditorBlocks| {
        let l = lean_of(b);
        list.iter().any(|v| outputs(&a, v) != outputs(&l, v))
    };
    assert!(!differs(&good));

    // a tabela da Rajada, que o card lê do JSON cru
    let mut rules: Value = serde_json::from_str(&good.rules).unwrap();
    rules["combate"]["pgr"]["reforma"]
        .as_object_mut()
        .unwrap()
        .shift_remove("rajada")
        .unwrap();
    assert!(differs(&EditorBlocks {
        rules: rules.to_string(),
        ..good.clone()
    }));

    // a classe da peça achatada e as chaves do bloco `arma` que o card e a Defesa leem
    for (what, edit) in [
        ("classe do bloco arma", ("arma", "classe")),
        ("defesaArma", ("arma", "defesaArma")),
        ("maos", ("arma", "maos")),
    ] {
        let mut weapons: Vec<Value> = serde_json::from_str(&good.weapons).unwrap();
        for w in &mut weapons {
            if let Some(m) = w.get_mut(edit.0).and_then(Value::as_object_mut) {
                m.shift_remove(edit.1);
            }
        }
        // `classe` é obrigatória no tipo: sem ela a leitura falha, o que o teste também nota
        let b = EditorBlocks {
            weapons: Value::Array(weapons).to_string(),
            ..good.clone()
        };
        let broke = std::panic::catch_unwind(|| differs(&b)).unwrap_or(true);
        assert!(broke, "{what}");
    }

    // o nome da Técnica, que o card escreve
    let b = EditorBlocks {
        techniques: "[]".to_owned(),
        ..good.clone()
    };
    assert!(differs(&b));
}

/// O card lê o `regras.json` e o `armas.json` crus em pontos contados; se alguém acrescentar uma
/// leitura nova, este teste reprova e pede que o dado enxuto (e a tabela do módulo
/// `editor_data`) a acompanhe.
#[test]
fn the_card_reads_the_raw_files_only_where_the_lean_data_keeps_them() {
    let src = std::fs::read_to_string(repo().join("crates/centelha-engine/src/bestiary_card.rs"))
        .unwrap();
    let count = |needle: &str| src.matches(needle).count();
    // `regras.json` cru: só `combate.pgr.reforma.rajada` (o texto da Rajada e o teto por classe)
    assert_eq!(count("Some(&t.rules)"), 2);
    assert_eq!(count("\"rajada\","), 2);
    // `armas.json` cru: a classe da peça pelo nome (`attack_class`) e o bloco `arma` pelo id
    assert_eq!(count("t.weapons"), 1);
    assert_eq!(count("self.weapons"), 1);
    assert_eq!(count("t.weapon_block("), 2);
    // e as chaves do bloco lidas nesses pontos
    for key in ["\"classe\"", "\"maos\"", "\"defesaArma\"", "\"nome\""] {
        assert!(count(key) > 0, "{key}");
    }
}

/// Com `EDITOR_BLOCKS_OUT=<pasta>` no ambiente, grava os dados enxutos, um arquivo por catálogo
/// (para medir o gzip, como o `tamanho.mjs`); sem a variável, só confere que eles são bem menores
/// que os arquivos inteiros.
#[test]
fn the_lean_data_is_much_smaller_than_the_whole_files() {
    let t = texts();
    let b = blocks_of(&t);
    let all = [
        ("regras", &b.rules),
        ("armas", &b.weapons),
        ("armaduras", &b.armors),
        ("escudos", &b.shields),
        ("habilidades", &b.skills),
        ("tecnicas", &b.techniques),
        ("artes", &b.arts),
        ("efeitos", &b.effects),
        ("elementos-vocab", &b.element_vocab),
    ];
    if let Ok(dir) = std::env::var("EDITOR_BLOCKS_OUT") {
        for (name, text) in all {
            std::fs::write(format!("{dir}/{name}.json"), text).unwrap();
        }
    }
    let whole: usize = t.iter().map(String::len).sum();
    let lean: usize = all.iter().map(|(_, x)| x.len()).sum();
    assert!(lean * 8 < whole, "{lean} de {whole}");
}
