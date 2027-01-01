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
use centelha_engine::sheet::{
    Catalog, SheetTables, combat_panel_from_catalog, lit_sheet, overhead_lift,
};
use centelha_fichas_wasm::piece::{MAX_SHEET_BYTES, Tables, from_sheet_json};
use centelha_grid::wounds::{Wounds, half};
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

/// 25 + Vigor × 3 na Raça Média, 20 + Vigor × 2 na Pequena, e o Vigor outra vez no orc e no meio-orc. A metade que não é exata sobe
/// com Centelha.
#[test]
fn the_life_follows_the_size_and_the_vitality() {
    for (ancestry, stamina, spark, max, half) in [
        ("humano", 3, 0, 34, 17),
        ("humano", 4, 0, 37, 18),
        ("humano", 4, 1, 37, 19),
        ("anao", 4, 0, 37, 18),
        ("halfling", 3, 2, 26, 13),
        ("gnomo", 2, 0, 24, 12),
        ("orc", 3, 0, 37, 18),
        ("orc", 3, 1, 37, 19),
        ("meio-orc", 4, 0, 41, 20),
        ("humano", 0, 0, 25, 12),
    ] {
        let sheet = json!({"raca": ancestry, "centelha": spark,
            "attrs": {"raciocinio": 2, "destreza": 2, "forca": 2, "vigor": stamina}});
        let want = json!({"maxima": max, "metade": half});
        assert_eq!(
            ask(&sheet)["vida"],
            want,
            "{ancestry}, Vigor {stamina}, Centelha {spark}"
        );
    }
    // sem o Vigor escrito, a peça entra sem Vida
    let without =
        ask(&json!({"raca": "orc", "attrs": {"raciocinio": 2, "destreza": 2, "forca": 2}}));
    assert_eq!(
        (&without["erro"], &without["vida"]),
        (&Value::Null, &Value::Null)
    );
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
        if int(&s["ficha"]["attrs"]["forca"]) > 7.0 {
            // Só as duas que a referência inventa, para a corda do arco: Força 9 com Centelha 3 vale 6.
            let mut six = s["ficha"].clone();
            six["attrs"]["forca"] = json!(6);
            assert_eq!(n["erro"], Value::Null, "{id}: {n}");
            assert_eq!(n, ask(&six), "{id}");
            count("ponto apagado");
            continue;
        }
        assert_eq!(n["erro"], Value::Null, "{id}: {n}");
        // As duas formas da ficha dão a mesma peça.
        assert_eq!(n, ask(&s["leitura"]), "{id}: a forma de leitura");
        assert_eq!(n, ask(&s["gravar"]), "{id}: a forma gravada");
        let overhead = overhead_lift(&rules, int(&s["numeros"]["pesoErguido"]));
        assert_eq!(int(&n["fah"]), overhead.floor(), "{id}: acima da cabeça");
        // a Vida que a ficha mostra, com a metade do motor do Grid
        let max = int(&s["numeros"]["pv"]) as i32;
        let has_spark = int(&s["leitura"]["centelha"]) > 0.0;
        assert!(Wounds::whole(max).is_ok(), "{id}: {max}");
        assert_eq!(
            n["vida"],
            json!({"maxima": max, "metade": half(max, has_spark)}),
            "{id}"
        );
        if max % 2 > 0 {
            count(if has_spark {
                "Vida ímpar com Centelha"
            } else {
                "Vida ímpar sem Centelha"
            });
        }
        // O `combate` da referência lê a ficha crua: na forma gravada ele não acha os Atributos nem as Habilidades.
        // Ali a prova é a igualdade de cima, com a forma de leitura.
        let site = &s["combate"];
        if s["ficha"].get("attrs").is_none() {
            count("forma gravada");
            continue;
        }
        // a jogada e o dano da ficha resumida; a Rede não tem dano (resposta 185), e a referência é de antes disso
        let first = n["ataques"][0].as_object().unwrap();
        assert_eq!(first.get("jogada"), Some(&site["ataque"]), "{id}");
        let damage = if site["arma"] == "Rede" {
            count("arma sem dano");
            Value::Null
        } else {
            site["dano"].clone()
        };
        assert_eq!(first.get("dano"), Some(&damage), "{id}");
        assert_eq!(first.get("jogada_vestida"), None, "{id}");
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
        // A azagaia, que se arremessa e também serve na mão: a peça alcança o que ela alcança na mão.
        let in_hand = &n["ataques"][1]["alcance"];
        if ranged && in_hand.is_number() {
            assert_eq!(n["alcance"], *in_hand, "{id}: o da arma na mão");
            count("de arremesso, também na mão");
        } else if ranged || unknown {
            let body = (int(&n["altura"]) * 0.4).round();
            assert_eq!(int(&n["alcance"]), body, "{id}: só o corpo");
        } else {
            assert_eq!(n["alcance"], attack["alcance"], "{id}: o do ataque");
        }
        if warned(&n, "arma_diferente_do_livro") {
            count("arma diferente do livro");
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
        ("de arremesso, também na mão", 1),
        ("com altura", 1),
        ("sem altura", 1),
        ("arma sem classe", 1),
        ("forma gravada", 60),
        ("Atletismo secundário", 1),
        ("arma diferente do livro", 1),
        ("ponto apagado", 2),
        ("arma sem dano", 1),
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
        (without("attrs", "forca"), "ficha_incompleta"),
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

/// O jogador escreve a própria ficha, e pode gravar o que quiser nela.
#[test]
fn the_sheet_cannot_give_more_than_the_site_lets_it() {
    let base = json!({"raca": "humano",
        "atributos": {"raciocinio": 6, "destreza": 6, "forca": 6, "vigor": 6},
        "habilidades": {"prontidao": 6, "atletismo": 6},
        "habilidadesSec": {"halterofilismo": 6, "musculatura": 6},
        "corpo": {"altura": 1.8, "massa": 90}, "equipamento": {}});
    let with = |group: &str, key: &str, x: Value| {
        let mut v = base.clone();
        v[group][key] = x;
        v
    };
    let top = ask(&base);
    assert_eq!(top["erro"], Value::Null, "{top}");
    for (group, key) in [
        ("atributos", "raciocinio"),
        ("atributos", "destreza"),
        ("atributos", "forca"),
        ("atributos", "vigor"),
        ("atributos", "influencia"),
        ("atributos", "perspicacia"),
        ("atributos", "compostura"),
        ("atributos", "percepcao"),
        ("atributos", "inteligencia"),
        ("habilidades", "prontidao"),
        ("habilidades", "atletismo"),
        ("habilidadesSec", "atletismo"),
        ("habilidadesSec", "halterofilismo"),
        ("habilidadesSec", "musculatura"),
    ] {
        // o Atributo vai ao teto da Centelha mais alta
        let above = if group == "atributos" { 10 } else { 7 };
        for (x, code) in [
            (json!(above), "ficha_acima_do_teto"),
            (json!(100), "ficha_acima_do_teto"),
            (json!(-1), "ficha_numero_invalido"),
            (json!(2.5), "ficha_numero_invalido"),
            (json!(1e300), "ficha_numero_invalido"),
        ] {
            let n = ask(&with(group, key, x.clone()));
            assert_eq!(n["erro"], code, "{group}.{key} = {x}: {n}");
        }
    }
    // a Centelha sobe o teto do Atributo a 3 + ela, e não o da Habilidade
    for (spark, cap) in [(0, 6), (3, 6), (4, 7), (5, 8), (6, 9)] {
        for key in ["raciocinio", "destreza", "forca"] {
            let mut v = with("atributos", key, json!(cap));
            v["centelha"] = json!(spark);
            assert_eq!(
                ask(&v)["erro"],
                Value::Null,
                "Centelha {spark}, {key} {cap}"
            );
            // o ponto acima do teto está apagado: a peça é a do teto
            let at_cap = ask(&v);
            for points in cap + 1..=9 {
                v["atributos"][key] = json!(points);
                assert_eq!(ask(&v), at_cap, "Centelha {spark}, {key} {points}");
            }
            v["atributos"][key] = json!(10);
            assert_eq!(ask(&v)["erro"], "ficha_acima_do_teto", "Centelha {spark}");
        }
        let mut v = with("habilidades", "atletismo", json!(7));
        v["centelha"] = json!(spark);
        assert_eq!(ask(&v)["erro"], "ficha_acima_do_teto", "Centelha {spark}");
    }
    // a Centelha também é o jogador quem escreve
    for (spark, code) in [
        (json!(7), "ficha_acima_do_teto"),
        (json!(-1), "ficha_numero_invalido"),
        (json!(4.5), "ficha_numero_invalido"),
    ] {
        let mut v = base.clone();
        v["centelha"] = spark;
        assert_eq!(ask(&v)["erro"], code);
    }
    // nenhuma ficha anda mais que esta
    let mut fastest = base.clone();
    fastest["centelha"] = json!(6);
    for key in ["destreza", "forca"] {
        fastest["atributos"][key] = json!(9);
    }
    assert_eq!(
        ask(&fastest)["passos"],
        json!({"batalha": 600, "arranque": 1000, "corrida": 1400})
    );
    // a Raça sobe o teto do Atributo dela, e só o dela
    let mut elf = with("atributos", "destreza", json!(7));
    elf["raca"] = json!("elfo");
    let n = ask(&elf);
    assert_eq!(n["destreza"], 7, "{n}");
    let six = n["fah"].clone();
    elf["atributos"]["forca"] = json!(7);
    assert_eq!(ask(&elf)["fah"], six, "a Força do elfo para em 6");
    // a que desce, trava em 5, e só 3 + Centelha passa disso
    for (race, spark, strength, fits) in [
        ("gnomo", 2, 5, true),
        ("gnomo", 2, 6, false),
        ("halfling", 0, 5, true),
        ("halfling", 0, 6, false),
        ("halfling", 3, 6, true),
        ("halfling", 4, 7, true),
        ("halfling", 4, 8, false),
    ] {
        let mut small = with("atributos", "forca", json!(strength));
        small["raca"] = json!(race);
        small["centelha"] = json!(spark);
        let n = ask(&small);
        assert_eq!(n["erro"], Value::Null, "{n}");
        small["atributos"]["forca"] = json!(strength - 1);
        assert_eq!(
            n["fah"] != ask(&small)["fah"],
            fits,
            "{race}, Centelha {spark}, Força {strength}: o ponto conta"
        );
    }
    assert_eq!(
        ask(&with("corpo", "massa", json!(301)))["erro"],
        "ficha_numero_invalido"
    );
    assert_eq!(
        ask(&with("corpo", "massa", json!(300)))["erro"],
        Value::Null
    );
}

/// A armadura e a arma editadas na ficha: a Penalidade negativa daria passo, e o nome vai à tela do Mestre.
#[test]
fn what_the_player_edits_in_the_gear_stays_in_the_rules() {
    let mut v = sheets()[0]["ficha"].clone();
    let set = v["conjuntos"][0].as_object_mut().unwrap();
    let long = format!(
        "\u{202e}Lâ\u{200f}mi\u{2066}na\u{7}\n\u{2028}\u{61c}{}",
        "a".repeat(200)
    );
    set.insert(
        "habil".into(),
        json!({"ref": "c", "nome": long, "classe": "media", "ticks": 6}),
    );
    set.insert("ativo".into(), json!(true));
    let n = ask(&v);
    let name = n["ataques"][0]["nome"].as_str().unwrap();
    assert_eq!(name.chars().count(), 80, "{n}");
    assert!(name.starts_with("Lâminaaa"), "{n}");
    let mut edited = sheets()
        .iter()
        .find(|s| s["id"] == "formato/item-inteiro-editado")
        .unwrap()["ficha"]
        .clone();
    assert_eq!(ask(&edited)["erro"], Value::Null);
    edited["equip"]["armaduras"][0]["item"]["armadura"]["penalidade"] = json!(-20);
    assert_eq!(ask(&edited)["erro"], "ficha_numero_invalido");
}

/// O item guardado na ficha manda mais que o catálogo, e o jogador o escreve: a peça o aceita, e o Mestre recebe o aviso
/// quando a arma não é a do livro.
#[test]
fn the_master_is_told_when_the_weapon_is_not_the_one_of_the_book() {
    let weapons: Value =
        serde_json::from_str(include_str!("../../../content/data/armas.json")).unwrap();
    let copy = |id: &str| {
        let weapons = weapons.as_array().unwrap();
        let mut item = weapons.iter().find(|w| w["id"] == id).unwrap().clone();
        let fields = item.as_object_mut().unwrap();
        fields.shift_remove("id");
        fields.insert("origem".into(), json!(id));
        item
    };
    let mut v = sheets()[0]["ficha"].clone();
    v["corpo"] = json!({"altura": 1.7});
    let mut hold = |slot: Value| {
        let set = v["conjuntos"][0].as_object_mut().unwrap();
        set.insert("habil".into(), slot);
        set.insert("inabil".into(), Value::Null);
        set.insert("ativo".into(), json!(true));
        ask(&v)
    };
    let told = |n: &Value| warned(n, "arma_diferente_do_livro");
    // toda arma do livro, só pelo ref ou com a cópia inteira, é a do livro (a que pede mais Força também)
    let mut count = 0;
    for w in weapons.as_array().unwrap() {
        let id = w["id"].as_str().unwrap();
        for slot in [
            json!({"ref": format!("a:{id}")}),
            json!({"ref": format!("a:{id}"), "item": copy(id)}),
        ] {
            let n = hold(slot);
            assert!(!told(&n), "{id}: {n}");
        }
        count += 1;
    }
    assert!(count > 30, "{count}");
    // a que mudou só no nome, no preço ou no peso continua a do livro
    let mut renamed = copy("adaga");
    renamed["nome"] = json!("Dente de lobo");
    renamed["peso"] = json!(9);
    assert!(!told(&hold(json!({"ref": "a:adaga", "item": renamed}))));
    for (field, x) in [
        ("classe", json!("haste")),
        ("ticks", json!(6)),
        ("dado", json!(9)),
        ("danoBonus", json!(20)),
        ("acerto", json!(3)),
        ("acerto", Value::Null),
        ("tipoDano", json!("impacto")),
    ] {
        let mut item = copy("adaga");
        item["arma"][field] = x;
        let n = hold(json!({"ref": "a:adaga", "item": item}));
        assert_eq!(n["erro"], Value::Null, "{field}: {n}");
        assert!(told(&n), "{field}: {n}");
    }
    // dizer que veio da alabarda não esconde a adaga de três metros, nem o ref da alabarda com o nome da adaga
    let mut long = copy("alabarda");
    long["nome"] = json!("Adaga");
    let n = hold(json!({"ref": "a:adaga", "item": long}));
    assert_eq!(n["ataques"][0]["nome"], "Adaga", "{n}");
    assert_eq!(n["ataques"][0]["alcance"], 318, "{n}");
    assert!(told(&n), "{n}");
    assert!(told(&hold(json!({"ref": "a:alabarda", "item": long}))));
    assert!(told(&hold(
        json!({"ref": "c", "nome": "Adaga", "item": long})
    )));
    // o nome que se lê "Adaga" é o da adaga, escrito como for
    let mut by_hand = |name: &str| {
        long["nome"] = json!(name);
        hold(json!({"ref": "c", "nome": name, "item": long}))
    };
    let unseen = [
        0xad, 0x34f, 0x61c, 0x115f, 0x1160, 0x17b4, 0x17b5, 0x180b, 0x180e, 0x180f, 0x200b, 0x200c,
        0x200d, 0x200e, 0x200f, 0x2028, 0x2029, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2060,
        0x2061, 0x2064, 0x2066, 0x2067, 0x2068, 0x2069, 0x206a, 0x206f, 0x2800, 0x3164, 0xfe00,
        0xfe0f, 0xfeff, 0xffa0, 0xfff0, 0xfff8, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0xe0000,
        0xe0001, 0xe0020, 0xe007f, 0xe0100, 0xe01ef, 0xe0fff, 0x7, 0xa, 0x85,
    ];
    for c in unseen.map(|u| char::from_u32(u).unwrap()) {
        for name in [
            format!("Ada{c}ga"),
            format!("{c}Adaga"),
            format!("Adaga{c}"),
        ] {
            let n = by_hand(&name);
            assert_eq!(n["ataques"][0]["nome"], "Adaga", "{name:?}: {n}");
            assert!(told(&n), "{name:?}: {n}");
        }
    }
    for (name, shown) in [
        ("  Adaga\u{a0} ", "Adaga"),
        ("ADAGA", "ADAGA"),
        ("adága", "adága"),
        ("Ada\u{301}ga", "Ada\u{301}ga"),
        ("Espada \u{2003} Curta", "Espada Curta"),
        ("espada-curta", "espada-curta"),
    ] {
        let n = by_hand(name);
        assert_eq!(n["ataques"][0]["nome"], shown, "{name:?}: {n}");
        assert!(told(&n), "{name:?}: {n}");
    }
    // o que fica dos 80 é o que o Mestre lê
    let n = by_hand(&format!("Adaga{}x", " ".repeat(90)));
    assert_eq!(n["ataques"][0]["nome"], "Adaga x", "{n}");
    // a letra parecida de outro alfabeto (aqui, o "а" cirílico) fica de fora: o contrato o diz
    assert!(!told(&by_hand("Ad\u{430}ga")));
    // a feita à mão com nome próprio não tem livro com que comparar
    long["nome"] = json!("Espeto do Zé");
    let n = hold(json!({"ref": "c", "nome": "Espeto do Zé", "item": long}));
    assert!(!told(&n), "{n}");
    assert!(!told(&hold(json!({"ref": "a:desarmado"}))));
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
        (json!({"altura": 3}), "", Some(300)),
        (json!({"altura": 3.01}), "", None),
        (json!({"altura": 0.5}), "", Some(50)),
        (json!({"altura": 0.49}), "", None),
        (json!({"altura": 9.9}), "", None),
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
            if id == "meio-orc" {
                185
            } else {
                DEFAULT_HEIGHT_CM
            }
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
    // sem faixa no livro, o meio-orc tem a que o autor deu
    assert_eq!(height_of("meio-orc"), 185);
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

/// As quatro armas de mão que se arremessam e a azagaia na mão dão dois ataques, na mesma Velocidade; as outras, um.
#[test]
fn a_weapon_with_two_uses_gives_two_attacks() {
    let mut v = sheets()[0]["ficha"].clone();
    v["corpo"] = json!({"altura": 1.7});
    let mut with = |weapon: Value| {
        let set = v["conjuntos"][0].as_object_mut().unwrap();
        set.insert("habil".into(), weapon);
        set.insert("inabil".into(), Value::Null);
        set.insert("ativo".into(), json!(true));
        ask(&v)
    };
    // as linhas do combate.md, "A mesma arma, na mão ou arremessada"
    for (weapon, name, cap, in_hand, in_flight) in [
        ("adaga", "Adaga", 3, [1, 1, 3], [3, 1, 1]),
        ("lanca", "Lança", 2, [2, 1, 3], [3, 1, 2]),
        ("tridente", "Tridente", 2, [2, 1, 3], [3, 1, 2]),
        ("arpao", "Arpão", 2, [2, 1, 3], [3, 1, 2]),
    ] {
        let n = with(json!({"ref": format!("a:{weapon}")}));
        let [hand, thrown] = n["ataques"].as_array().unwrap().as_slice() else {
            panic!("{weapon}: {n}");
        };
        assert_eq!(hand["nome"], name, "{n}");
        assert_eq!(hand["distancia"], false, "{n}");
        assert_eq!(hand["teto"], cap, "{n}");
        assert_eq!(thrown["nome"], format!("{name} (no arremesso)"), "{n}");
        assert!(thrown["jogada"].is_string(), "{n}");
        assert_eq!(thrown["dano"], hand["dano"], "{n}");
        assert_eq!(thrown["distancia"], true, "{n}");
        assert_eq!(thrown["alcance"], Value::Null, "{n}");
        assert_eq!(thrown["teto"], 1, "{n}");
        assert_eq!(thrown["projetil_rapido"], false, "{n}");
        assert_eq!(hand["regua"], json!(in_hand), "{n}");
        assert_eq!(thrown["regua"], json!(in_flight), "{n}");
        assert_eq!(n["alcance"], hand["alcance"], "{n}");
        assert!(!warned(&n, "ataque_sem_alcance"), "{n}");
    }

    let n = with(json!({"ref": "a:azagaia"}));
    let [thrown, hand] = n["ataques"].as_array().unwrap().as_slice() else {
        panic!("{n}");
    };
    assert_eq!(thrown["nome"], "Azagaia", "{n}");
    assert_eq!(thrown["distancia"], true, "{n}");
    assert_eq!(hand["nome"], "Azagaia (na mão)", "{n}");
    assert_eq!(hand["distancia"], false, "{n}");
    assert_eq!(hand["teto"], 2, "{n}");
    assert!(
        thrown["jogada"].is_string() && hand["jogada"].is_string(),
        "{n}"
    );
    assert_eq!(hand["dano"], thrown["dano"], "{n}");
    // o alcance da peça é o da azagaia na mão, e não mais o do corpo
    assert_eq!(n["alcance"], hand["alcance"], "{n}");
    assert!(hand["alcance"].as_u64().unwrap() > 68, "{n}");
    assert_eq!(thrown["regua"], json!([3, 1, 2]), "{n}");
    assert_eq!(hand["regua"], json!([2, 1, 3]), "{n}");

    for (weapon, fast) in [
        ("espada-longa", false),
        ("adaga-de-arremesso", false),
        ("plumbata", false),
        ("arco-longo", true),
        ("besta-media", true),
    ] {
        let n = with(json!({"ref": format!("a:{weapon}")}));
        assert_eq!(n["ataques"].as_array().unwrap().len(), 1, "{weapon}: {n}");
        assert_eq!(n["ataques"][0]["projetil_rapido"], fast, "{weapon}: {n}");
    }

    // A arma editada: um aviso só, e o nome comprido ainda cabe em 80 letras.
    let long = "Adaga ".repeat(20);
    let n = with(
        json!({"ref": "a:adaga", "nome": long, "item": {"nome": long, "tipo": "arma", "arma": {
        "id": "adaga", "classe": "leve", "ticks": 5, "dado": 9, "tipoDano": "perfurante"}}}),
    );
    let attacks = n["ataques"].as_array().unwrap();
    assert_eq!(attacks.len(), 2, "{n}");
    for a in attacks {
        assert!(a["nome"].as_str().unwrap().chars().count() <= 80, "{n}");
    }
    let edited = n["avisos"].as_array().unwrap().iter();
    let edited = edited.filter(|a| a["codigo"] == "arma_diferente_do_livro");
    assert_eq!(edited.count(), 1, "{n}");
}

/// Arremessada, a arma de mão usa a Habilidade Arremesso; na mão, a azagaia usa Armas. O dado, o acerto e a Força são os
/// da arma. Contas à mão.
#[test]
fn the_other_use_has_its_own_skill() {
    let rolls = |sheet: &Value, weapon: &str| {
        let mut v = sheet.clone();
        v["conjuntos"] = json!([{"ativo": true, "habil": {"ref": format!("a:{weapon}")}}]);
        let n = ask(&v);
        assert_eq!(n["erro"], Value::Null, "{n}");
        let text = |i: usize, k: &str| n["ataques"][i][k].as_str().unwrap().to_owned();
        [
            text(0, "jogada"),
            text(0, "dano"),
            text(1, "jogada"),
            text(1, "dano"),
        ]
    };
    // Na mão, 4 + 3 = 7: 3d6+2. Arremessada, 4 + 2 = 6: 3d6. A Adaga acerta com +2 e dá 1d6 − 2 + Força 3; as de haste
    // acertam com +1 e somam o dobro da Força.
    let quick = json!({"raca": "humano", "attrs": {"raciocinio": 2, "destreza": 4, "forca": 3, "vigor": 2},
        "skills": {"armas": 3, "arremesso": 2}});
    // Na mão, 5 + 1 = 6: 3d6, com a Centelha presa à Habilidade 1 (+2). Arremessada, 5 + 3 = 8: 4d6, com a Centelha
    // inteira (+4). A armadura tira 2 das duas jogadas, e a Centelha 2 entra nos dois danos.
    let strong = json!({"raca": "humano", "centelha": 2,
        "attrs": {"raciocinio": 2, "destreza": 2, "forca": 5, "vigor": 2},
        "skills": {"armas": 1, "arremesso": 3}, "equip": {"armaduras": ["malha"]}});
    assert_eq!(
        rolls(&quick, "adaga"),
        ["3d6+2 +2", "1d6 +1 (P)", "3d6 +2", "1d6 +1 (P)"]
    );
    assert_eq!(
        rolls(&strong, "adaga"),
        ["3d6 +2", "1d6 +5 (P)", "4d6 +4", "1d6 +5 (P)"]
    );
    for weapon in ["lanca", "tridente", "arpao"] {
        assert_eq!(
            rolls(&quick, weapon),
            ["3d6+2 +1", "1d6 +6 (P)", "3d6 +1", "1d6 +6 (P)"],
            "{weapon}"
        );
        assert_eq!(
            rolls(&strong, weapon),
            ["3d6 +1", "1d6 +12 (P)", "4d6 +3", "1d6 +12 (P)"],
            "{weapon}"
        );
    }
    // A azagaia acerta com +1 e soma a Força uma vez, e o primeiro ataque dela é o arremessado.
    assert_eq!(
        rolls(&quick, "azagaia"),
        ["3d6 +1", "1d6 +3 (P)", "3d6+2 +1", "1d6 +3 (P)"]
    );
    assert_eq!(
        rolls(&strong, "azagaia"),
        ["4d6 +3", "1d6 +7 (P)", "3d6 +1", "1d6 +7 (P)"]
    );
    // Sem Arremesso, só o Atributo.
    let mut without = quick.clone();
    without["skills"] = json!({"armas": 3});
    assert_eq!(rolls(&without, "adaga")[2], "2d6 +2");
    // a improvisada não tem o Vigor escrito
    let mut improvised = quick;
    improvised["attrs"]
        .as_object_mut()
        .unwrap()
        .shift_remove("vigor");
    improvised["conjuntos"] = json!([{"ativo": true, "habil": {"ref": "a:adaga"}}]);
    let n = ask(&improvised);
    assert_eq!(
        (n["ataques"][1].get("jogada"), n["ataques"][1].get("dano")),
        (None, None),
        "{n}"
    );
}

/// O painel de combate da ficha e os números da peça (o painel do Mestre) dizem o mesmo texto no outro uso da arma.
#[test]
fn the_sheet_and_the_piece_say_the_same_other_use() {
    let content = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
    let tables = SheetTables::new(
        centelha_data::load_rules(content).unwrap(),
        centelha_data::load_ancestries(content).unwrap(),
        Catalog::from_data(
            &centelha_data::load_weapons(content).unwrap(),
            &centelha_data::load_armors(content).unwrap(),
            &centelha_data::load_shields(content).unwrap(),
        )
        .unwrap(),
    );
    let mut seen = 0;
    for s in sheets() {
        let mut v = s["leitura"].clone();
        for weapon in ["adaga", "lanca", "tridente", "arpao", "azagaia"] {
            v["conjuntos"] =
                json!([{"ativo": true, "habil": {"ref": format!("a:{weapon}")}, "inabil": null}]);
            let n = ask(&v);
            let piece = &n["ataques"][1];
            let Some(roll) = piece["jogada"].as_str() else {
                continue;
            };
            // a ilha da ficha também o pede com os tetos aplicados
            let sheet = combat_panel_from_catalog(&tables, &json!([]), &lit_sheet(&tables, &v));
            let sheet = sheet.other_use.unwrap();
            assert_eq!(sheet.roll, roll, "{weapon}: {n}");
            assert_eq!(sheet.damage, piece["dano"], "{weapon}: {n}");
            seen += 1;
        }
        v["conjuntos"] =
            json!([{"ativo": true, "habil": {"ref": "a:espada-longa"}, "inabil": null}]);
        assert_eq!(
            combat_panel_from_catalog(&tables, &json!([]), &v).other_use,
            None
        );
    }
    assert!(seen >= 100, "{seen}");
}

/// O que a ficha não disse, ou disse quebrado, não vira rolagem: o campo falta. E nenhum texto do jogador passa por ele.
#[test]
fn a_roll_nobody_wrote_is_left_out() {
    let sheet = |attrs: Value, arma: Value| {
        json!({"attrs": attrs, "conjuntos": [{"ativo": true, "habil": {"ref": "c", "nome": "Coisa",
            "item": {"nome": "Coisa", "tipo": "arma", "arma": arma}}}]})
    };
    let full = json!({"raciocinio": 2, "destreza": 3, "forca": 2, "vigor": 2});
    let weapon = |k: &str, v: Value| {
        let mut w = json!({"classe": "media", "ticks": 6, "dado": 1, "danoBonus": 0, "acerto": 1, "tipoDano": "corte"});
        w[k] = v;
        w
    };
    let first = |s: &Value| {
        let n = ask(s);
        assert_eq!(n["erro"], Value::Null, "{n}");
        let a = &n["ataques"][0];
        (a.get("jogada").cloned(), a.get("dano").cloned())
    };
    let whole = first(&sheet(full.clone(), weapon("dado", json!(1))));
    assert_eq!(whole, (Some(json!("1d6+2 +1")), Some(json!("1d6 +2 (C)"))));
    // o número em texto é o mesmo número
    assert_eq!(
        first(&sheet(full.clone(), weapon("dado", json!("1")))),
        whole
    );
    for bad in [
        json!("<b>9</b>"),
        json!("CANARIO"),
        json!([7]),
        json!(-1),
        json!(1.5),
        json!(1e9),
        Value::Null,
    ] {
        let (roll, damage) = first(&sheet(full.clone(), weapon("dado", bad.clone())));
        assert_eq!((roll, damage), (whole.0.clone(), None), "{bad}");
    }
    let huge = first(&sheet(full.clone(), weapon("acerto", json!(1e9))));
    assert_eq!(huge, (None, whole.1.clone()));
    let huge = first(&sheet(full.clone(), weapon("danoBonus", json!("CANARIO"))));
    assert!(!format!("{huge:?}").contains("CANARIO"), "{huge:?}");
    // a improvisada não tem o Vigor escrito, e a Força e a Habilidade dela são um zero que ninguém disse
    let mut improvised = full;
    improvised.as_object_mut().unwrap().shift_remove("vigor");
    assert_eq!(
        first(&sheet(improvised, weapon("dado", json!(1)))),
        (None, None)
    );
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
