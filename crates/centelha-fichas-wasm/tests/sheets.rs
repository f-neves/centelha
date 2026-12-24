//! Os números da peça contra os que o motor do site dá à mesma ficha (tests/parity/sheets.json: `combate`, `numeros`), e
//! as recusas.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::collections::BTreeMap;

use centelha_engine::body::{DEFAULT_HEIGHT_CM, height_of};
use centelha_engine::sheet::overhead_lift;
use centelha_fichas_wasm::piece::{MAX_SHEET_BYTES, Tables, from_sheet_json};
use serde_json::{Value, json};

fn sheets() -> Vec<Value> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/sheets.json"
    );
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v["sheets"].as_array().unwrap().clone()
}

fn ask(sheet: &Value) -> Value {
    serde_json::from_str(&from_sheet_json(&sheet.to_string())).unwrap()
}

fn warned(n: &Value, code: &str) -> bool {
    n["avisos"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["codigo"] == code)
}

#[test]
fn the_piece_has_the_numbers_the_site_shows() {
    let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
    let int = |v: &Value| v.as_f64().unwrap_or(0.0);
    let rules = centelha_data::parse_rules(include_str!("../../../content/data/regras.json"))
        .unwrap()
        .into();
    let mut count = |k| *seen.entry(k).or_default() += 1;
    for s in sheets() {
        let id = s["id"].as_str().unwrap();
        let n = ask(&s["ficha"]);
        assert_eq!(n["erro"], Value::Null, "{id}: {n}");
        // As duas formas da ficha dão a mesma peça.
        assert_eq!(n, ask(&s["leitura"]), "{id}: a forma de leitura");
        assert_eq!(n, ask(&s["gravar"]), "{id}: a forma gravada");
        let overhead = overhead_lift(&rules, int(&s["numeros"]["pesoErguido"]));
        assert_eq!(int(&n["fah"]), overhead.floor(), "{id}: acima da cabeça");
        // O `combate` da referência lê a ficha crua: na forma gravada ele não acha os Atributos nem as Habilidades.
        // Ali a prova é a igualdade de cima, com a forma de leitura.
        let site = &s["combate"];
        if s["ficha"].get("attrs").is_none() {
            count("forma gravada");
            continue;
        }
        assert_eq!(
            int(&n["raciocinio"]),
            int(&site["atributos"]["raciocinio"]),
            "{id}"
        );
        assert_eq!(
            int(&n["destreza"]),
            int(&site["atributos"]["destreza"]),
            "{id}"
        );
        assert_eq!(
            int(&n["prontidao"]),
            int(&site["pericias"]["prontidao"]),
            "{id}"
        );
        assert_eq!(
            int(&n["raciocinio"]) + int(&n["prontidao"]),
            int(&s["numeros"]["iniciativa"]["bonus"]),
            "{id}: a iniciativa"
        );
        // Atletismo é Habilidade primária. Sem ela, o resumo de combate do site aceita uma secundária de mesmo nome (só o
        // sorteio a tem), e a ficha não: a peça segue a ficha.
        let athletics = |group: &str| int(&s["ficha"][group]["atletismo"]);
        if athletics("skills") == 0.0 && athletics("skills2") > 0.0 {
            count("Atletismo secundário");
            continue;
        }
        for pace in ["batalha", "arranque", "corrida"] {
            let (cm, m) = (int(&n["passos"][pace]), int(&site["passo"][pace]));
            assert!(
                (cm - m * 100.0).abs() < 1e-6,
                "{id} {pace}: {cm} cm, e o site diz {m} m"
            );
        }
        let attack = &n["ataques"][0];
        if attack["regua"].is_null() {
            count("sem linha no livro");
        } else {
            let sum: f64 = attack["regua"].as_array().unwrap().iter().map(int).sum();
            assert_eq!(
                sum,
                int(&site["velocidade"]),
                "{id}: a régua soma a Velocidade"
            );
            count("com régua");
        }
        // A arma sem classe escrita: a ficha a tira do catálogo ou da Velocidade, e o resumo do site não a diz.
        let ranged = match site["classe"].as_str() {
            Some(class) => ["distancia", "arremesso"].contains(&class),
            None => attack["distancia"] == true,
        };
        assert_eq!(attack["distancia"], ranged, "{id}: {n}");
        let cap = match site["classe"].as_str() {
            Some("leve" | "media") => Some(3),
            Some("haste" | "pesada") => Some(2),
            Some(_) => Some(1),
            // a arma sem classe: a ficha a tira do catálogo ou da Velocidade
            None => None,
        };
        if let Some(cap) = cap {
            assert_eq!(attack["teto"], cap, "{id}: o teto da Rajada");
        } else {
            assert!((1.0..=3.0).contains(&int(&attack["teto"])), "{id}: {n}");
        }
        // A arma criada à mão pode não dizer a classe, e sem ela não há conta: o Mestre recebe o aviso.
        let unknown = site["classe"].is_null() && !ranged;
        assert_eq!(warned(&n, "ataque_sem_alcance"), unknown, "{id}: {n}");
        assert_eq!(attack["alcance"].is_null(), ranged || unknown, "{id}: {n}");
        if ranged || unknown {
            let body = (int(&n["altura"]) * 0.4).round();
            assert_eq!(int(&n["alcance"]), body, "{id}: só o corpo");
        } else {
            assert_eq!(n["alcance"], attack["alcance"], "{id}: o do ataque");
        }
        if unknown {
            count("arma sem classe");
        }
        if ranged {
            count("a distância");
        }
        let race = s["ficha"]["raca"].as_str().unwrap_or("");
        let small = ["gnomo", "halfling"].contains(&race);
        assert_eq!(int(&n["raio"]), if small { 15.0 } else { 23.0 }, "{id}");
        if warned(&n, "altura_padrao") {
            assert_eq!(int(&n["altura"]), f64::from(height_of(race)), "{id}");
            count("sem altura");
        } else {
            count("com altura");
        }
    }
    assert!(seen["Atletismo secundário"] < 10, "{seen:?}");
    for (what, min) in [
        ("com régua", 100),
        ("a distância", 5),
        ("com altura", 1),
        ("sem altura", 1),
        ("arma sem classe", 1),
        ("forma gravada", 60),
        ("Atletismo secundário", 1),
    ] {
        let n = seen.get(what).copied().unwrap_or(0);
        assert!(n >= min, "{what}: só {n} ({seen:?})");
    }
}

/// A arma feita à mão não traz a classe escrita, e a ficha a tira do nome ou da Velocidade: a distância, a régua, a
/// recarga e o teto têm de dizer a mesma arma, senão o tiro entra como corpo a corpo.
#[test]
fn the_handmade_weapon_says_one_thing_only() {
    let mut v = sheets()[0]["ficha"].clone();
    v["corpo"] = json!({"altura": 1.7});
    for (name, ticks, class, ranged, reload) in [
        ("Arco Longo", Some(7), None, true, false),
        ("Besta Média", Some(7), None, true, true),
        ("Arco Longo", Some(7), Some("media"), false, false),
        ("Cano de ferro", Some(5), None, false, false),
        ("Coisa", Some(6), Some("arremesso"), true, false),
        // sem a Velocidade não há linha no livro, e continua sendo tiro
        ("Arco Longo", None, None, true, false),
    ] {
        let mut weapon = json!({});
        if let Some(ticks) = ticks {
            weapon["ticks"] = json!(ticks);
        }
        if let Some(class) = class {
            weapon["classe"] = json!(class);
        }
        let item = json!({"ref": "c", "nome": name, "item": {"nome": name, "tipo": "arma", "arma": weapon}});
        let set = v["conjuntos"][0].as_object_mut().unwrap();
        set.insert("habil".into(), item);
        set.insert("inabil".into(), Value::Null);
        set.insert("ativo".into(), json!(true));
        let n = ask(&v);
        let attack = &n["ataques"][0];
        assert_eq!(attack["nome"], name, "{n}");
        assert_eq!(attack["regua"].is_null(), ticks.is_none(), "{name}: {n}");
        assert_eq!(attack["distancia"], ranged, "{name} {class:?}: {n}");
        assert_eq!(attack["recarga"], reload, "{name} {class:?}: {n}");
        assert_eq!(attack["teto"] == 1, ranged, "{name} {class:?}: {n}");
        // no tiro, a falta do alcance não é dúvida; na de corpo a corpo sem classe, é
        let unknown = !ranged && class.is_none();
        assert_eq!(attack["alcance"].is_null(), ranged || unknown, "{n}");
        assert_eq!(warned(&n, "ataque_sem_alcance"), unknown, "{name}: {n}");
    }
}

#[test]
fn what_is_not_a_filled_sheet_is_refused() {
    let base = &sheets()[0]["ficha"];
    let without = |group: &str, key: &str| {
        let mut v = base.clone();
        v[group].as_object_mut().unwrap().shift_remove(key);
        v
    };
    for (sheet, code) in [
        (json!({}), "ficha_incompleta"),
        (json!([]), "ficha_invalida"),
        (json!(null), "ficha_invalida"),
        (without("attrs", "raciocinio"), "ficha_incompleta"),
        (without("attrs", "destreza"), "ficha_incompleta"),
    ] {
        assert_eq!(ask(&sheet)["erro"], code, "{sheet}");
    }
    let parse = |t: &str| serde_json::from_str::<Value>(&from_sheet_json(t)).unwrap();
    assert_eq!(parse("{")["erro"], "ficha_invalida");
    assert_eq!(
        parse(&" ".repeat(MAX_SHEET_BYTES + 1))["erro"],
        "ficha_longa_demais"
    );
}

#[test]
fn the_height_comes_from_the_body_or_from_the_text() {
    let t = Tables::embedded().unwrap();
    let mut v = sheets()[0]["ficha"].clone();
    for (body, text, expected) in [
        (json!({"altura": 1.8}), "", Some(180)),
        (json!({}), "1,74 m", Some(174)),
        (json!({}), "174 cm", None),
        (json!({}), "alto", None),
        (json!({"altura": 0}), "", None),
    ] {
        v["corpo"] = body;
        v["id"]["altura"] = json!(text);
        let n = t.piece(&v).unwrap();
        assert_eq!(
            n.assumed_height,
            expected.is_none(),
            "{} {text}",
            v["corpo"]
        );
        assert_eq!(n.height, expected.unwrap_or(DEFAULT_HEIGHT_CM), "{text}");
        assert_eq!(warned(&ask(&v), "altura_padrao"), expected.is_none());
    }
}

/// Sem a altura na ficha, vale o meio da faixa que o livro dá à Raça; sem faixa, 1,70 m. O raio é o do Tamanho dela. A
/// faixa se lê do capítulo: se o livro mudar, este teste avisa.
#[test]
fn the_ancestry_gives_the_height_and_the_base_the_sheet_lacks() {
    let chapter = include_str!("../../../content/chapters/racas.md");
    let races: Value =
        serde_json::from_str(include_str!("../../../content/data/racas.json")).unwrap();
    let mut v = sheets()[0]["ficha"].clone();
    v["corpo"] = json!({});
    v["id"]["altura"] = json!("");
    let mut without_band = Vec::new();
    for race in races.as_array().unwrap() {
        let (id, name) = (race["id"].as_str().unwrap(), race["nome"].as_str().unwrap());
        let section = chapter
            .split("\n### ")
            .find(|s| {
                s.lines()
                    .next()
                    .is_some_and(|l| l.trim().eq_ignore_ascii_case(name))
            })
            .unwrap_or("");
        let expected = band(section).unwrap_or_else(|| {
            without_band.push(id);
            DEFAULT_HEIGHT_CM
        });
        v["raca"] = json!(id);
        let n = ask(&v);
        assert_eq!(n["altura"], expected, "{id}: {n}");
        assert!(warned(&n, "altura_padrao"), "{id}");
        let radius = match race["porte"].as_str().unwrap() {
            "pequeno" => 15,
            "medio" => 23,
            other => panic!("{id}: {other}"),
        };
        assert_eq!(n["raio"], radius, "{id}");
    }
    assert_eq!(without_band, ["humano", "meio-orc"]);
    // a Raça que não existe
    v["raca"] = json!("nenhuma");
    let n = ask(&v);
    assert_eq!((&n["altura"], &n["raio"]), (&json!(170), &json!(23)));
}

/// O meio da faixa de altura em metros do texto da Raça (`**1,20 a 1,50 m**`, `**1,40–1,70 m**`, `**80 cm a 1,20 m**`),
/// em centímetros.
fn band(section: &str) -> Option<u32> {
    let number = |t: &str| -> Option<f64> {
        let t = t.trim();
        let (digits, scale) = match t.strip_suffix(" cm") {
            Some(cm) => (cm, 1.0),
            None => (t.strip_suffix(" m").unwrap_or(t), 100.0),
        };
        Some(digits.replace(',', ".").parse::<f64>().ok()? * scale)
    };
    section
        .split("**")
        .filter(|b| b.ends_with(" m"))
        .find_map(|b| {
            let (low, high) = b.split_once(" a ").or_else(|| b.split_once('\u{2013}'))?;
            Some(((number(low)? + number(high)?) / 2.0).round() as u32)
        })
}

/// Um bípede de 1,70 m alcança 68 cm; cada arma soma o que a ponta passa da mão (`combate.alcance.corpoACorpo`), e a
/// régua é a linha da tabela do livro.
#[test]
fn each_weapon_in_hand_gives_its_reach_and_its_line() {
    let mut v = sheets()[0]["ficha"].clone();
    v["corpo"] = json!({"altura": 1.7});
    for (weapon, reach, line, ranged, reload) in [
        ("desarmado", json!(68), json!([1, 1, 3]), false, false),
        ("adaga", json!(108), json!([1, 1, 3]), false, false),
        ("espada-longa", json!(148), json!([2, 1, 3]), false, false),
        ("montante", json!(178), json!([3, 1, 3]), false, false),
        ("lanca", json!(228), json!([2, 1, 3]), false, false),
        ("alabarda", json!(318), json!([3, 1, 3]), false, false),
        ("arco-longo", Value::Null, Value::Null, true, false),
        ("besta-media", Value::Null, Value::Null, true, true),
    ] {
        let set = v["conjuntos"][0].as_object_mut().unwrap();
        set.insert("habil".into(), json!({"ref": format!("a:{weapon}")}));
        set.insert("inabil".into(), Value::Null);
        set.insert("ativo".into(), json!(true));
        let n = ask(&v);
        // Com o arco na mão a peça fica com o alcance do corpo.
        let piece = if ranged { json!(68) } else { reach.clone() };
        assert_eq!(n["alcance"], piece, "{weapon}: {n}");
        let attack = n["ataques"][0].clone();
        assert_eq!(attack["alcance"], reach, "{weapon}: {attack}");
        assert_eq!(attack["distancia"], ranged, "{weapon}: {attack}");
        assert_eq!(attack["recarga"], reload, "{weapon}: {attack}");
        if line.is_null() {
            assert!(attack["regua"].is_array(), "{weapon}: {attack}");
        } else {
            assert_eq!(attack["regua"], line, "{weapon}: {attack}");
        }
    }
}
