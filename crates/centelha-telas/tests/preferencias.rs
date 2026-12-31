//! As preferências de leitura contra o site atual (`tests/parity/preferences.json`, de
//! `tools/parity/preferences.mjs`): o `config-site.ts`, o `cores-site.ts` e as funções do `<script>` de
//! `configuracoes.astro` rodando de verdade.
//!
//! Fica de fora, de propósito: o cache que não é objeto (um texto ou uma lista), que o site atual espalhava em
//! chaves `0`, `1`... (regra 9); aqui ele vale como vazio, e o teste confere isso.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_cmp,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_telas::preferencias::{
    self as p, Config, GROUPS, PAIRS, contrast, contrast_level, effective, full_json, lit,
    output_text, ratio_text, read_cache, to_hex, write_cache,
};
use serde_json::Value;

fn reference() -> Value {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/preferences.json"
    ))
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// As frases que mudaram de propósito (`preferences` do `tools/parity/approved-changes.json`), cada uma uma vez.
fn apply_approved_places(r: &mut Value) {
    let text = include_str!("../../../tools/parity/approved-changes.json");
    let approved: Value = serde_json::from_str(text).unwrap();
    for change in approved["preferences"].as_array().unwrap() {
        let mut colors = r["groups"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .flat_map(|g| g["cores"].as_array_mut().unwrap());
        let color = colors.find(|c| c["v"] == change["token"]).unwrap();
        assert_eq!(color["onde"], change["before"]);
        color["onde"] = change["after"].clone();
    }
}

fn config(v: &Value) -> Config {
    v.as_object().cloned().unwrap()
}

/// O `===` entre os números do JSON (46 e 46.0 são o mesmo número).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

#[test]
fn the_defaults_are_the_current_site() {
    let r = reference();
    assert_eq!(Value::Object(p::defaults()), r["defaults"]);
}

#[test]
fn reading_the_cache() {
    let r = reference();
    let mut n = 0;
    for case in r["readCache"].as_array().unwrap() {
        let raw = case["raw"].as_str();
        let got = read_cache(raw);
        let object_text = raw.is_some_and(|s| s.trim_start().starts_with('{'));
        let empty_or_object = case["out"].as_object().unwrap().is_empty() || object_text;
        if empty_or_object {
            assert_eq!(Value::Object(got), case["out"], "{raw:?}");
            n += 1;
        } else {
            // a diferença de propósito: o texto e a lista não viram chaves
            assert!(got.is_empty(), "{raw:?}");
        }
    }
    assert!(n >= 10, "{n}");
}

#[test]
fn writing_the_cache() {
    let r = reference();
    for case in r["writeCache"].as_array().unwrap() {
        let got = write_cache(&config(&case["cfg"]));
        assert_eq!(got.as_deref(), case["stored"].as_str(), "{}", case["cfg"]);
    }
}

#[test]
fn the_palette_is_not_in_the_current_site_defaults() {
    let mut cfg = Config::new();
    assert_eq!(effective(&cfg, "paleta"), Value::from("ouro"));
    assert!(lit(&cfg, "paleta", "ouro"));
    p::change(&mut cfg, "paleta", Some(p::button_value("paleta", "teal")));
    assert!(lit(&cfg, "paleta", "teal") && !lit(&cfg, "paleta", "ouro"));
    assert_eq!(write_cache(&cfg).as_deref(), Some(r#"{"paleta":"teal"}"#));
}

#[test]
fn values_outputs_and_lit_buttons() {
    let r = reference();
    let presets = r["presets"].as_object().unwrap();
    for case in r["page"].as_array().unwrap() {
        let cfg = config(&case["cfg"]);
        assert_eq!(
            p::chars_per_line(&cfg),
            case["cpl"].to_string(),
            "cpl {}",
            case["cfg"]
        );
        for (key, want) in case["out"].as_object().unwrap() {
            let got = effective(&cfg, key);
            assert!(
                same(&got, &want["effective"]),
                "{key} {}: {got} != {}",
                case["cfg"],
                want["effective"]
            );
            if let Some(text) = want.get("output") {
                assert_eq!(
                    output_text(&cfg, key),
                    text.as_str().unwrap(),
                    "{key} {}",
                    case["cfg"]
                );
            }
            if let Some(on) = want.get("lit") {
                let all = presets[key].as_array().unwrap();
                let got: Vec<&str> = all
                    .iter()
                    .map(|v| v.as_str().unwrap())
                    .filter(|v| lit(&cfg, key, v))
                    .collect();
                let want: Vec<&str> = on
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap())
                    .collect();
                assert_eq!(got, want, "{key} {}", case["cfg"]);
            }
        }
    }
}

#[test]
fn copy_json() {
    let r = reference();
    for case in r["fullJson"].as_array().unwrap() {
        let got = full_json(&config(&case["cfg"]), case["tema"].as_str());
        assert_eq!(got, case["text"].as_str().unwrap(), "{}", case["cfg"]);
    }
}

#[test]
fn colors_to_hex() {
    let r = reference();
    for case in r["toHex"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        assert_eq!(to_hex(input), case["out"].as_str().unwrap(), "{input:?}");
    }
}

#[test]
fn contrast_ratios() {
    let r = reference();
    for case in r["contrast"].as_array().unwrap() {
        let (a, b) = (case["a"].as_str().unwrap(), case["b"].as_str().unwrap());
        let ratio = contrast(a, b);
        let want = case["ratio"].as_f64().unwrap();
        assert!((ratio - want).abs() < 1e-12, "{a} {b}: {ratio} != {want}");
        assert_eq!(ratio_text(ratio), case["text"].as_str().unwrap(), "{a} {b}");
        assert_eq!(
            contrast_level(ratio).0,
            case["level"].as_str().unwrap(),
            "{a} {b}"
        );
    }
}

#[test]
fn groups_and_pairs() {
    let mut r = reference();
    apply_approved_places(&mut r);
    let groups = r["groups"].as_array().unwrap();
    assert_eq!(groups.len(), GROUPS.len());
    for (g, want) in GROUPS.iter().zip(groups) {
        assert_eq!(g.title, want["titulo"]);
        assert_eq!(g.note, want["nota"]);
        let colors = want["cores"].as_array().unwrap();
        assert_eq!(g.colors.len(), colors.len(), "{}", g.title);
        for (c, w) in g.colors.iter().zip(colors) {
            assert_eq!(
                (c.var, c.label, c.place),
                (
                    w["v"].as_str().unwrap(),
                    w["rot"].as_str().unwrap(),
                    w["onde"].as_str().unwrap()
                )
            );
        }
    }
    let pairs = r["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), PAIRS.len());
    for (pair, w) in PAIRS.iter().zip(pairs) {
        assert_eq!(
            (pair.front, pair.back, pair.label),
            (
                w["frente"].as_str().unwrap(),
                w["fundo"].as_str().unwrap(),
                w["rot"].as_str().unwrap()
            )
        );
    }
}

#[test]
fn colors_never_leave_empty_objects() {
    let mut cfg = Config::new();
    p::set_color(&mut cfg, "escuro", "ink", Some("#e9e5d7"));
    p::set_color(&mut cfg, "classico", "bg", Some("#ffffff"));
    assert_eq!(
        write_cache(&cfg).unwrap(),
        r##"{"cores":{"escuro":{"ink":"#e9e5d7"},"classico":{"bg":"#ffffff"}}}"##
    );
    p::set_color(&mut cfg, "escuro", "ink", None);
    assert_eq!(
        write_cache(&cfg).unwrap(),
        r##"{"cores":{"classico":{"bg":"#ffffff"}}}"##
    );
    p::reset_theme_colors(&mut cfg, "classico");
    assert!(write_cache(&cfg).is_none());
    p::set_color(&mut cfg, "legivel", "ok", Some("#00ff00"));
    p::reset_all_colors(&mut cfg);
    assert!(cfg.is_empty());
}

#[test]
fn button_values_follow_the_page() {
    assert_eq!(p::button_value("justificar", "false"), Value::Bool(false));
    assert_eq!(p::button_value("barra", "teal"), Value::from("teal"));
    assert_eq!(
        p::button_value("fonteCorpo", "18.9"),
        serde_json::json!(18.9)
    );
    assert_eq!(p::button_value("largTexto", "46"), serde_json::json!(46));
}

/// Tarefa 121, itens 10 e 11: só o que o leitor mexeu nesta visita fica por cima da conta.
#[test]
fn the_account_read_keeps_only_what_was_touched() {
    use serde_json::json;
    let account = config(&json!({
        "largTexto": 60,
        "cores": { "escuro": { "ink": "#e9e5d7", "bg": "#101010" }, "classico": { "ink": "#202020" } }
    }));
    // um aparelho sem cache: o leitor muda a fonte durante a leitura; a paleta da conta fica
    let local = config(&json!({ "fonteCorpo": 20 }));
    let mut t = p::Touched::default();
    assert!(!t.any());
    t.key("fonteCorpo");
    assert_eq!(
        Value::Object(p::merge_touched(account.clone(), &local, &t)),
        json!({
            "largTexto": 60,
            "cores": { "escuro": { "ink": "#e9e5d7", "bg": "#101010" }, "classico": { "ink": "#202020" } },
            "fonteCorpo": 20
        })
    );
    // uma cor mexida e outra tirada no escuro: as outras do escuro e o clássico ficam
    let local = config(&json!({ "cores": { "escuro": { "accent": "#ff0000" } } }));
    let mut t = p::Touched::default();
    t.path(&["cores", "escuro", "accent"]);
    t.path(&["cores", "escuro", "bg"]);
    assert_eq!(
        Value::Object(p::merge_touched(account.clone(), &local, &t)),
        json!({
            "largTexto": 60,
            "cores": { "escuro": { "ink": "#e9e5d7", "accent": "#ff0000" }, "classico": { "ink": "#202020" } }
        })
    );
    // "Restaurar as cores do tema" no clássico: o clássico sai
    let mut t = p::Touched::default();
    t.path(&["cores", "classico"]);
    assert_eq!(
        Value::Object(p::merge_touched(account.clone(), &config(&json!({})), &t)),
        json!({ "largTexto": 60, "cores": { "escuro": { "ink": "#e9e5d7", "bg": "#101010" } } })
    );
    // tirar a última cor que sobrava: o objeto vazio não fica
    let one = config(&json!({ "cores": { "classico": { "ink": "#202020" } } }));
    let mut t = p::Touched::default();
    t.path(&["cores", "classico", "ink"]);
    assert_eq!(
        Value::Object(p::merge_touched(one, &config(&json!({})), &t)),
        json!({})
    );
    // "Restaurar padrão" antes de a leitura voltar: a conta não traz nada de volta
    let mut t = p::Touched::default();
    t.everything();
    assert!(t.any());
    assert_eq!(
        Value::Object(p::merge_touched(account.clone(), &config(&json!({})), &t)),
        json!({})
    );
    // sem mexer, a conta inteira
    assert_eq!(
        Value::Object(p::merge_touched(
            account.clone(),
            &local,
            &p::Touched::default()
        )),
        Value::Object(account)
    );
}
