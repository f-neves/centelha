//! O contrato da fonte da criatura contra o Zod do site atual
//! (tests/parity/source-contract.json, de tools/parity/source-contract.mjs): o
//! que é aceito e como volta (as chaves na ordem do contrato, os textos
//! aparados), e o que é recusado (cada problema: código, caminho e mensagem, na
//! mesma ordem), sobre as fontes de `content/` e sobre fontes mudadas (uma
//! recusa por regra, os poderes em combinações e mudanças sorteadas); mais o
//! rascunho (`validarRascunho`) e o `paraJson`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

#[path = "../../../tools/parity/approved-creatures.rs"]
mod approved;
mod common;

use std::collections::BTreeSet;

use centelha_engine::bestiary_source::{
    Issue, PathKey, SourceCatalogs, SourceContract, js_compact,
};
use common::{compare, order_diffs, repo};
use serde_json::{Map, Value, json};

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap()
}

/// Os catálogos pelos leitores do `centelha-data` dão os mesmos que o texto cru dos arquivos.
#[test]
fn the_catalogs_from_the_readers_match_the_raw_files() {
    let content = repo().join("content");
    let raw = SourceCatalogs::from_json(
        &read("content/data/artes.json"),
        &read("content/data/efeitos.json"),
        &read("content/data/elementos-vocab.json"),
    )
    .unwrap();
    let typed = SourceCatalogs::from_catalogs(
        &centelha_data::load_arts(&content).unwrap(),
        &centelha_data::load_effects(&content).unwrap(),
        &centelha_data::load_element_vocabulary(&content).unwrap(),
    );
    assert_eq!(typed, raw);
    assert_eq!(typed.element_words.len(), 16);
    // e o contrato montado de um e de outro devolve o mesmo para uma fonte
    let source = source("aasimar");
    assert_eq!(
        SourceContract::new(&typed).validate_source(&source),
        SourceContract::new(&raw).validate_source(&source)
    );
}

fn contract() -> SourceContract {
    let c = SourceCatalogs::from_json(
        &read("content/data/artes.json"),
        &read("content/data/efeitos.json"),
        &read("content/data/elementos-vocab.json"),
    )
    .unwrap();
    SourceContract::new(&c)
}

fn source(id: &str) -> Value {
    serde_json::from_str(&read(&format!("content/data/bestiario/{id}.json"))).unwrap()
}

fn step<'a>(v: &'a mut Value, k: &Value) -> &'a mut Value {
    match k {
        Value::String(s) => v.get_mut(s.as_str()).unwrap_or_else(|| panic!("sem {s}")),
        Value::Number(n) => &mut v[n.as_u64().unwrap() as usize],
        other => panic!("passo {other}"),
    }
}

fn at<'a>(root: &'a mut Value, path: &[Value]) -> &'a mut Value {
    path.iter().fold(root, |v, k| step(v, k))
}

/// As mudanças do gerador (set, del, rename, reverse, push), refeitas igual.
fn apply(base: &Value, ops: &[Value]) -> Value {
    let mut root = base.clone();
    for o in ops {
        let path = o["path"].as_array().unwrap();
        match o["op"].as_str().unwrap() {
            "set" => {
                let (last, parent) = path.split_last().unwrap();
                let parent = at(&mut root, parent);
                let value = o["value"].clone();
                match (parent, last) {
                    (Value::Array(a), Value::Number(n)) => {
                        let i = n.as_u64().unwrap() as usize;
                        if i == a.len() {
                            a.push(value)
                        } else {
                            a[i] = value
                        }
                    }
                    (Value::Object(m), Value::String(k)) => {
                        m.insert(k.clone(), value);
                    }
                    _ => panic!("set"),
                }
            }
            "push" => at(&mut root, path)
                .as_array_mut()
                .unwrap()
                .push(o["value"].clone()),
            "del" => {
                let (last, parent) = path.split_last().unwrap();
                match (at(&mut root, parent), last) {
                    (Value::Array(a), Value::Number(n)) => {
                        a.remove(n.as_u64().unwrap() as usize);
                    }
                    (Value::Object(m), Value::String(k)) => {
                        m.shift_remove(k.as_str());
                    }
                    _ => panic!("del"),
                }
            }
            "rename" => {
                let (last, parent) = path.split_last().unwrap();
                let (Value::Object(m), Value::String(from)) = (at(&mut root, parent), last) else {
                    panic!("rename")
                };
                let to = o["to"].as_str().unwrap();
                let rebuilt: Map<String, Value> = std::mem::take(m)
                    .into_iter()
                    .map(|(k, v)| (if &k == from { to.to_owned() } else { k }, v))
                    .collect();
                *m = rebuilt;
            }
            "reverse" => {
                let Value::Object(m) = at(&mut root, path) else {
                    panic!("reverse")
                };
                let rebuilt: Map<String, Value> = std::mem::take(m).into_iter().rev().collect();
                *m = rebuilt;
            }
            other => panic!("mudança {other}"),
        }
    }
    root
}

fn issue_json(i: &Issue) -> Value {
    let mut o = Map::new();
    o.insert("code".into(), json!(i.code));
    o.insert(
        "path".into(),
        Value::Array(
            i.path
                .iter()
                .map(|k| match k {
                    PathKey::Key(s) => json!(s),
                    PathKey::Index(n) => json!(n),
                })
                .collect(),
        ),
    );
    o.insert("message".into(), json!(i.message));
    if !i.union_errors.is_empty() {
        o.insert(
            "unionErrors".into(),
            Value::Array(
                i.union_errors
                    .iter()
                    .map(|l| Value::Array(l.iter().map(issue_json).collect()))
                    .collect(),
            ),
        );
    }
    Value::Object(o)
}

fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// A saída do Rust na forma do `out` da referência.
fn out_of(result: Result<Value, Vec<Issue>>, input: &Value) -> Value {
    match result {
        Ok(v) if js_compact(&v) == js_compact(input) => json!({"ok": true, "same": true}),
        Ok(v) => json!({"ok": true, "same": false, "data": v}),
        Err(issues) => {
            json!({"ok": false, "issues": issues.iter().map(issue_json).collect::<Vec<_>>()})
        }
    }
}

fn check(
    group: &str,
    cases: &[Value],
    run: &dyn Fn(&Value) -> Result<Value, Vec<Issue>>,
    bases: &mut std::collections::HashMap<String, Value>,
) -> (usize, Vec<String>, usize) {
    let (mut fields, mut diffs, mut rejected) = (0, Vec::new(), 0);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let id = c["base"].as_str().unwrap();
        let base = bases.entry(id.to_owned()).or_insert_with(|| source(id));
        let input = apply(base, c["ops"].as_array().unwrap());
        let mut got = out_of(run(&input), &input);
        let want = &c["out"];
        if want.get("data").is_none() {
            // o rascunho só diz se passou (e se voltou como veio)
            got.as_object_mut().unwrap().shift_remove("data");
        }
        if want["ok"] == json!(false) {
            rejected += 1;
        }
        fields += compare(&format!("{group}:{name}"), &got, want, &mut diffs);
        // as chaves de `data` na ordem do contrato, e a lista de problemas na ordem do Zod
        if let (Some(g), Some(w)) = (got.get("data"), want.get("data")) {
            order_diffs(g, w, &format!("{group}:{name}.data"), &mut diffs);
        }
    }
    (fields, diffs, rejected)
}

#[test]
fn the_contract_matches_the_zod_of_the_site() {
    let r = common::read_reference("source-contract.json");
    let k = contract();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let changes: Value = serde_json::from_str(approved::CHANGES).unwrap();
    let mut bases = changes["creatures"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, change)| {
            let mut input = source(id);
            assert!(
                k.validate_source(&input).is_ok(),
                "fonte atual inválida: {id}"
            );
            // Os casos e suas mutações partem da fonte do commit de referência.
            approved::restore(id, change, "source", &mut input);
            (id.clone(), input)
        })
        .collect();
    let (fields, diffs, rejected) = check("cases", cases, &|v| k.validate_source(v), &mut bases);
    // o rascunho
    let draft = r["draft"].as_array().unwrap();
    let (f2, d2, _) = check("draft", draft, &|v| k.validate_draft(v), &mut bases);
    // o paraJson
    let (mut f3, mut d3) = (0, Vec::new());
    let json_cases = r["json"].as_array().unwrap();
    for c in json_cases {
        let id = c["base"].as_str().unwrap();
        let base = bases.entry(id.to_owned()).or_insert_with(|| source(id));
        let input = apply(base, c["ops"].as_array().unwrap());
        let text = k
            .to_json(&input)
            .unwrap_or_else(|e| panic!("{}: {e:?}", c["name"]));
        let got = json!({"len": text.len(), "fnv": fnv1a(&text)});
        let want = json!({"len": c["len"], "fnv": c["fnv"]});
        f3 += compare(&format!("json:{}", c["name"]), &got, &want, &mut d3);
        if let Some(t) = c["text"].as_str()
            && t != text
        {
            d3.push(format!("json:{}: o texto difere", c["name"]));
        }
    }
    println!(
        "fonte da criatura: {} casos ({rejected} recusados), {} rascunhos, {} JSON, {} campos comparados, {} diferenças",
        cases.len(),
        draft.len(),
        json_cases.len(),
        fields + f2 + f3,
        diffs.len() + d2.len() + d3.len()
    );
    let all: Vec<String> = diffs.into_iter().chain(d2).chain(d3).collect();
    assert!(
        all.is_empty(),
        "{} diferenças:\n{}",
        all.len(),
        all[..all.len().min(40)].join("\n")
    );
}

#[test]
fn the_reference_covers_every_rule() {
    let r = common::read_reference("source-contract.json");
    let cases = r["cases"].as_array().unwrap();
    let mut messages = BTreeSet::new();
    let mut codes = BTreeSet::new();
    let (mut accepted, mut reordered, mut trimmed, mut unions) = (0, 0, 0, 0);
    for c in cases {
        if c["out"]["ok"] == json!(true) {
            accepted += 1;
            if c["out"]["same"] == json!(false) {
                reordered += 1;
            }
            continue;
        }
        fn walk(
            l: &[Value],
            messages: &mut BTreeSet<String>,
            codes: &mut BTreeSet<String>,
            unions: &mut usize,
        ) {
            for i in l {
                codes.insert(i["code"].as_str().unwrap().to_owned());
                // a mensagem sem os números e os nomes que mudam de caso para caso
                let m = i["message"].as_str().unwrap();
                messages.insert(m.split(':').next().unwrap().chars().take(48).collect());
                if let Some(u) = i["unionErrors"].as_array() {
                    *unions += 1;
                    for e in u {
                        walk(e.as_array().unwrap(), messages, codes, unions);
                    }
                }
            }
        }
        walk(
            c["out"]["issues"].as_array().unwrap(),
            &mut messages,
            &mut codes,
            &mut unions,
        );
        if c["name"].as_str().unwrap().contains("aparada") {
            trimmed += 1;
        }
    }
    let _ = trimmed;
    for code in [
        "invalid_type",
        "too_small",
        "too_big",
        "invalid_string",
        "invalid_enum_value",
        "invalid_literal",
        "unrecognized_keys",
        "invalid_union",
        "custom",
    ] {
        assert!(codes.contains(code), "sem caso do código {code}: {codes:?}");
    }
    assert!(
        accepted > 1000 && reordered > 5 && unions > 20 && messages.len() > 40,
        "{accepted} {reordered} {unions} {}",
        messages.len()
    );
    // cada frase do contrato aparece numa recusa da referência
    let all = serde_json::to_string(&r["cases"]).unwrap();
    for needle in [
        "corpo exige massa ou semMassa",
        "semMassa e volume devem ser declarados juntos",
        "deslocamento precisa declarar ao menos um meio",
        "deslocamento da forma precisa declarar ao menos um meio",
        "interrompe pede a duração, e não se regenera não a tem",
        "regra da ficha exige os oito campos preenchidos",
        "campo de efeito próprio não pertence à classe livro",
        "referência ao livro exige classe livro",
        "sem regra ainda exige efeito",
        "sem regra ainda guarda somente efeito",
        "formaPrincipal e formas devem existir juntas",
        "ids de formas devem ser únicos",
        "Tamanho próprio da forma exige área própria",
        "linhaPVMotivo exige linhaPV",
        "elemento repetido ou conflitante na forma",
        "marca aponta para forma inexistente",
        "sem o perfil (R49): rigida, couro ou mole",
        "da forma sem o perfil (R49)",
        "poder exige categoria",
        "P3 exige magia (constructo não produz substância)",
        "constructo não produz substância (C-002, P3)",
        "recarga em Ticks",
        "fora das substâncias, nenhum uso volta por hora",
        "falta o estoque de doses",
        "falta o tempo de produção de uma dose em horas ou dias",
        "falta o número de usos grátis por cena ou dia",
        "somente magia admite ampliação",
        "falta limite fixo por dia, semana ou história",
        "faltam condições do milagre: pedido, contrapartida ou preparo",
        "milagre não permite uso extra nem ampliação",
        "a categoria não permite custo em Energia",
        "a categoria não permite custo em Mana",
        "Energia exige Centelha",
        "Mana exige Artes na forma que usa o poder",
    ] {
        assert!(
            all.contains(needle),
            "nenhum caso da referência recusa com: {needle}"
        );
    }
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
