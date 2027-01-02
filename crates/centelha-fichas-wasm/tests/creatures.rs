//! Os números da peça de cada criatura: contra a fonte do bestiário, contra os que o site mostra na mesa
//! (`monsters-mesa.json`), contra o motor (o peso erguido) e contra o leitor do Grid.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::collections::BTreeMap;

use centelha_engine::bestiary_card::pool_with_penalty;
use centelha_engine::card_text::format_damage;
use std::path::{Path, PathBuf};

use centelha_data::{
    parse_armors, parse_creature, parse_rules, parse_shields, parse_weapons, rules::SheetRules,
};
use centelha_engine::creature::{Tables, derive};
use centelha_engine::sheet::overhead_lift;
use centelha_fichas_wasm::creature::{from_creature_id, ids};
use centelha_grid::board::Intent;
use centelha_grid::board::wire::intent_from_json;
use centelha_grid::wounds::{Wounds, half};
use serde_json::{Value, json};

/// Os ataques de corpo a corpo sem alcance na fonte: o corpo é de outra forma (nem bípede, nem quadrúpede) e não tem
/// comprimento, que é o que a fórmula pede. O Mestre recebe o aviso.
const WITHOUT_MEASURE: [(&str, &str); 7] = [
    ("elemental-do-ar-grande", "Pancada de vento"),
    ("elemental-do-ar-medio", "Pancada de vento"),
    ("elemental-do-ar-pequeno", "Pancada de vento"),
    ("fogo-fatuo", "Toque elétrico"),
    ("vargouille", "Mordida"),
    ("xorn", "Garras"),
    ("xorn", "Mordida"),
];

/// As peças que saem sem alcance: as seis de cima.
const WITHOUT_REACH: [&str; 6] = [
    "elemental-do-ar-grande",
    "elemental-do-ar-medio",
    "elemental-do-ar-pequeno",
    "fogo-fatuo",
    "vargouille",
    "xorn",
];

/// Os enxames em que o alcance gravado é zero: entram no espaço do alvo, e a peça sai com zero, sem aviso.
const ZERO_REACH: [&str; 3] = [
    "enxame-de-aranhas",
    "enxame-de-formigas",
    "enxame-de-vespas",
];

/// Quem não tem ataque de corpo a corpo fica com o alcance do corpo, em centímetros.
const ONLY_THE_BODY: [(&str, f64); 3] = [
    ("arconte-lanterna", 18.0),
    ("ra-venenosa", 1.0),
    ("sapo", 3.0),
];

/// O raio de algumas criaturas, em centímetros, contado à mão: do menor corpo ao maior, e um enxame.
const KNOWN_BASES: [(&str, f64); 7] = [
    ("doninha", 2.0),
    ("goblin", 15.0),
    ("orc", 25.0),
    ("cavalo", 31.0),
    ("aboleth", 43.0),
    ("kraken", 480.0),
    ("enxame-de-ratos", 23.0),
];

/// A Vida com a metade do motor do Grid, que é quem a guarda.
fn life(max: i32, has_spark: bool) -> Value {
    assert!(Wounds::whole(max).is_ok(), "{max}");
    json!({"maxima": max, "metade": half(max, has_spark)})
}

/// Vidas contadas à mão: pela massa, ímpar sem Centelha e com ela, com um PV só, e a do enxame, pelo Tamanho que ele vale.
const KNOWN_LIVES: [(&str, i32, i32); 5] = [
    ("goblin", 26, 13),
    ("orc", 45, 22),
    ("aboleth", 75, 38),
    ("doninha", 1, 0),
    ("enxame-de-ratos", 28, 14),
];

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/data")
        .join(name)
}

fn read(name: &str) -> String {
    std::fs::read_to_string(data(name)).unwrap()
}

fn ask(id: &str) -> Value {
    serde_json::from_str(&from_creature_id(id)).unwrap()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("não é número: {v}"))
}

fn close(a: &Value, meters: &Value, what: &str) {
    assert!(
        (num(a) - num(meters) * 100.0).abs() < 1e-6,
        "{what}: {a} cm, {meters} m"
    );
}

#[test]
fn every_creature_has_the_numbers_of_the_source_and_of_the_site() {
    let site: Vec<Value> = serde_json::from_str(&read("monsters-mesa.json")).unwrap();
    let site: BTreeMap<&str, &Value> = site
        .iter()
        .map(|m| (m["id"].as_str().unwrap(), m))
        .collect();
    let tables = Tables::new(
        parse_rules(&read("regras.json")).unwrap(),
        parse_weapons(&read("armas.json")).unwrap(),
        parse_armors(&read("armaduras.json")).unwrap(),
        parse_shields(&read("escudos.json")).unwrap(),
    );
    let sheet_rules = SheetRules::from(parse_rules(&read("regras.json")).unwrap());
    let ids: Vec<&str> = ids().unwrap().collect();
    let files = std::fs::read_dir(data("bestiario")).unwrap().count();
    assert_eq!((ids.len(), site.len()), (files, files));

    let mut bases = Vec::new();
    let mut halves = [0; 2];
    let (mut without, mut without_reach, mut only_body) = (Vec::new(), Vec::new(), Vec::new());
    let (mut zero_reach, mut swarms, mut climbers) = (Vec::new(), 0, 0);
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    for id in ids {
        let n = ask(id);
        assert_eq!(n["erro"], Value::Null, "{id}: {n}");
        let text = read(&format!("bestiario/{id}.json"));
        let source: Value = serde_json::from_str(&text).unwrap();
        let mesa = site[id];

        for k in ["raciocinio", "destreza"] {
            assert_eq!(n[k], source["atributos"][k], "{id} {k}");
            assert_eq!(n[k], mesa["atributos"][k], "{id} {k}, no site");
        }
        assert_eq!(
            num(&n["prontidao"]),
            source["habilidades"]["prontidao"].as_f64().unwrap_or(0.0),
            "{id}"
        );
        let initiative = format!("1d6 + {}", num(&n["raciocinio"]) + num(&n["prontidao"]));
        assert_eq!(mesa["combate"]["iniciativa"], initiative, "{id}");
        for pace in ["batalha", "arranque", "corrida"] {
            close(
                &n["passos"][pace],
                &mesa["combate"]["deslocamento"][pace],
                &format!("{id} {pace}"),
            );
        }
        let climb = &source["deslocamento"]["escalada"];
        let climbing = climb["batalha"].as_f64().map(|battle| {
            let pace = |k: &str| (climb[k].as_f64().unwrap_or(battle) * 100.0).round() as u32;
            json!({
                "batalha": pace("batalha"), "arranque": pace("arranque"), "corrida": pace("corrida"),
                "teto": climb["teto"] != Value::Bool(false),
            })
        });
        climbers += u32::from(climbing.is_some());
        assert_eq!(n.get("escalada"), climbing.as_ref(), "{id}: a escalada");
        // para cima, com folga para o erro do f64 (a fonte tem no máximo quatro casas)
        let up = |v: &Value, parts: f64| {
            let cm = num(v) * 100.0 / parts;
            (cm - 1e-6).ceil().max(1.0)
        };
        let height = up(&source["corpo"]["altura"], 1.0);
        assert_eq!(num(&n["altura"]), height, "{id}: a altura");
        assert_eq!(n["apoio"], source["corpo"]["apoio"], "{id}");
        let swarm = !source["enxame"].is_null();
        let radius = if swarm {
            23.0
        } else {
            up(&source["corpo"]["largura"], 2.0)
        };
        assert_eq!(num(&n["raio"]), radius, "{id}: o raio");
        bases.push((id, num(&n["raio"])));
        let creature = parse_creature(&text).unwrap();
        let derived = derive(&tables, &creature);
        // a do cartão do bestiário e a da mesa do site: no enxame, a do quadrado cheio
        let max = num(&mesa["combate"]["pv"]);
        assert_eq!(derived.hp, Some(max), "{id}");
        assert_eq!(
            n["vida"],
            life(max as i32, creature.spark > 0),
            "{id}: a Vida"
        );
        halves[usize::from(creature.spark > 0)] += u32::from(max % 2.0 > 0.0);
        let lifted = derived.lifted_weight;
        let overhead = overhead_lift(&sheet_rules, lifted.unwrap_or(0.0)).floor();
        assert_eq!(num(&n["fah"]), overhead, "{id}: acima da cabeça");

        let attacks = n["ataques"].as_array().unwrap();
        let (of_source, of_site) = (
            source["ataques"].as_array().unwrap(),
            mesa["combate"]["ataques"].as_array().unwrap(),
        );
        assert_eq!(
            (attacks.len(), attacks.len()),
            (of_source.len(), of_site.len()),
            "{id}"
        );
        let mut warned = Vec::new();
        for ((a, s), m) in attacks.iter().zip(of_source).zip(of_site) {
            let what = format!("{id}, {}", s["nome"]);
            assert_eq!(a["nome"], s["nome"], "{what}");
            let sum: f64 = a["regua"].as_array().unwrap().iter().map(num).sum();
            assert_eq!(sum, num(&m["speed"]), "{what}: a régua soma a Velocidade");
            let ranged = matches!(m["classe"].as_str(), Some("distancia" | "arremesso"));
            assert_eq!(a["distancia"], ranged, "{what}");
            // combate.md, "Rajada": 3 golpes a Leve e a Média, 2 a Haste e a Pesada, só corpo a corpo
            let cap = match m["classe"].as_str() {
                Some("leve" | "media") => 3,
                Some("haste" | "pesada") => 2,
                Some("distancia" | "arremesso") => 1,
                other => panic!("{what}: a classe {other:?}"),
            };
            assert_eq!(a["teto"], cap, "{what}: o teto da Rajada");
            // só o que sai de um arco, de uma besta, de uma funda ou de uma zarabatana
            let shot = s["arma"].is_string() && m["classe"] == "distancia";
            assert_eq!(a["projetil_rapido"], shot, "{what}: o projétil rápido");
            assert_eq!(
                a["no_espaco"],
                swarm && !ranged,
                "{what}: no espaço do alvo"
            );
            if s["alcance"].is_null() {
                assert_eq!(a["alcance"], Value::Null, "{what}");
                *seen
                    .entry(format!("sem alcance, distância {ranged}"))
                    .or_default() += 1;
                if !ranged {
                    without.push((id, a["nome"].as_str().unwrap().to_owned()));
                    warned.push(json!({"codigo": "ataque_sem_alcance", "ataque": a["nome"]}));
                }
            } else {
                close(&a["alcance"], &s["alcance"], &what);
                *seen.entry("com alcance".into()).or_default() += 1;
            }
        }
        let longest = of_source
            .iter()
            .filter_map(|s| s["alcance"].as_f64())
            .reduce(f64::max);
        match longest {
            Some(m) if m > 0.0 => close(&n["alcance"], &json!(m), &format!("{id}: o maior")),
            _ if swarm => {
                assert_eq!(n["alcance"], 0, "{id}");
                zero_reach.push(id);
            }
            _ if n["alcance"].is_null() => {
                warned.insert(0, json!({"codigo": "sem_alcance"}));
                without_reach.push(id);
            }
            _ => only_body.push((id, num(&n["alcance"]))),
        }
        if attacks.is_empty() {
            warned.insert(0, json!({"codigo": "sem_ataque"}));
        }
        if source["deslocamento"]["terra"].is_null() {
            let mode = source["deslocamento"]
                .as_object()
                .unwrap()
                .keys()
                .find(|k| *k != "terra");
            warned.insert(0, json!({"codigo": "passos_de_outro_modo", "modo": mode}));
        }
        if swarm {
            swarms += 1;
            warned.insert(0, json!({"codigo": "corpo_de_um_individuo"}));
        }
        assert_eq!(n["avisos"], Value::Array(warned), "{id}: os avisos");
    }
    assert_eq!(climbers, 27);
    // a metade que não é exata, sem Centelha e com ela
    assert!(halves.iter().all(|&n| n > 20), "{halves:?}");
    for (id, max, half) in KNOWN_LIVES {
        assert_eq!(
            ask(id)["vida"],
            json!({"maxima": max, "metade": half}),
            "{id}"
        );
    }
    for known in KNOWN_BASES {
        assert!(bases.contains(&known), "{known:?}");
    }
    let without: Vec<(&str, &str)> = without.iter().map(|(c, a)| (*c, a.as_str())).collect();
    assert_eq!(without, WITHOUT_MEASURE);
    assert_eq!(without_reach, WITHOUT_REACH);
    assert_eq!((zero_reach.as_slice(), swarms), (&ZERO_REACH[..], 8));
    assert_eq!(only_body, ONLY_THE_BODY);
    let expected = [
        ("com alcance", 489),
        ("sem alcance, distância false", 7),
        ("sem alcance, distância true", 40),
    ];
    assert_eq!(seen, expected.map(|(k, v)| (k.to_owned(), v)).into());
}

/// O leitor do Grid aceita o corpo de toda criatura, com as medidas nos limites dele.
#[test]
fn the_grid_accepts_the_body_of_every_creature() {
    for id in ids().unwrap() {
        let n = ask(id);
        let reach = n["alcance"].as_u64();
        let mut text = json!({"v": 1, "tipo": "por", "peca": 1, "corpo": {
            "pos": [100, 100], "raio": n["raio"], "direcao": [1, 0], "de_pe": true, "lado": 1,
            "fah": n["fah"], "alcance": reach.unwrap_or(0), "altura": n["altura"], "apoio": n["apoio"],
            "dono": "mestre", "passos": n["passos"], "chaves": {
                "iniciativa": num(&n["raciocinio"]) as i32 + num(&n["prontidao"]) as i32 + 3,
                "raciocinio": n["raciocinio"], "prontidao": n["prontidao"], "destreza": n["destreza"], "d6": 3}}});
        if let Some(climbing) = n.get("escalada") {
            text["corpo"]["escalada"] = climbing.clone();
        }
        match intent_from_json(&text.to_string()) {
            Ok(Intent::Place { body, .. } | Intent::PlaceClimber { body, .. }) => {
                assert!(body.is_valid(), "{id}: {text}")
            }
            other => panic!("{id}: {other:?} em {text}"),
        }
    }
}

/// A jogada e o dano de cada ataque são os do cartão que o site mostra (`monsters-mesa.json`), e o texto inteiro de cada
/// peça cabe com folga no limite do banco (32 KB).
#[test]
fn every_creature_rolls_what_its_card_shows() {
    let site: Vec<Value> = serde_json::from_str(&read("monsters-mesa.json")).unwrap();
    let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
    let mut largest = (0, String::new());
    for m in &site {
        let id = m["id"].as_str().unwrap();
        let text = from_creature_id(id);
        largest = largest.max((text.len(), id.to_owned()));
        let n: Value = serde_json::from_str(&text).unwrap();
        let (attacks, cards) = (&n["ataques"], &m["combate"]["ataques"]);
        assert_eq!(
            attacks.as_array().unwrap().len(),
            cards.as_array().unwrap().len()
        );
        let worn = &m["combate"]["vestida"];
        for (a, card) in attacks
            .as_array()
            .unwrap()
            .iter()
            .zip(cards.as_array().unwrap())
        {
            let mut count = |k| *seen.entry(k).or_default() += 1;
            assert_eq!(a["nome"], card["nome"], "{id}");
            let pool = card["pool"].as_str().unwrap();
            let without_roll = card["semJogada"] == true;
            let shown = |text: String| {
                if without_roll {
                    Value::Null
                } else {
                    json!(text)
                }
            };
            assert_eq!(a.get("jogada"), Some(&shown(pool.to_owned())), "{id}: {a}");
            let dressed = (!worn.is_null()).then(|| {
                count("com armadura");
                shown(pool_with_penalty(pool, num(&worn["penalidade"])))
            });
            assert_eq!(a.get("jogada_vestida"), dressed.as_ref(), "{id}: {a}");
            let damage = match card["dano"].as_str().unwrap() {
                "nenhum" => {
                    count("sem dano");
                    Value::Null
                }
                text => json!(format_damage(text)),
            };
            assert_eq!(a.get("dano"), Some(&damage), "{id}: {a}");
            count("ataques");
            if without_roll {
                count("sem jogada");
            }
            if n["ataques"][0]["no_espaco"] == true {
                count("de enxame");
            }
        }
    }
    println!("{seen:?}, a maior: {largest:?}");
    assert!(
        seen.len() == 5 && largest.0 < 8 * 1024,
        "{seen:?} {largest:?}"
    );
}

#[test]
fn an_unknown_creature_is_refused() {
    for id in ["", "nada", "Aboleth", "mon-aboleth"] {
        assert_eq!(ask(id)["erro"], "criatura_desconhecida", "{id}");
    }
}
