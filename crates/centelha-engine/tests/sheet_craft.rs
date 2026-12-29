//! As peças do ofício: `oficio.json` contra o capítulo, célula por célula, e os exemplos do capítulo saindo da conta.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_cmp,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::collections::BTreeMap;

use centelha_data::craft::{
    CraftCircumstance, CraftData, CraftInterval, CraftPiece, GENERAL_FACTOR, load_craft,
};
use centelha_engine::sheet::{
    Catalog, CraftChoice, CraftReach, CraftRow, CraftWay, SheetTables, craft_rows, craft_time,
};
use common::repo;
use serde_json::{Value, json};

const SWORD: &str = "Espada, machado de guerra, arma marcial";

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
}

fn data() -> CraftData {
    load_craft(&repo().join("content")).unwrap()
}

fn tables() -> SheetTables {
    let content = repo().join("content");
    SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    )
}

fn chapter() -> String {
    std::fs::read_to_string(repo().join("content/chapters/acoes-oficio-e-mundo.md")).unwrap()
}

/// As linhas (sem o cabeçalho) da primeira tabela depois de `start`.
fn table(text: &str, start: &str) -> Vec<Vec<String>> {
    let from = text
        .find(start)
        .unwrap_or_else(|| panic!("o capítulo não tem {start}"));
    text[from..]
        .lines()
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| {
            l.trim()
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().replace("**", ""))
                .collect()
        })
        .collect()
}

fn craft_names() -> BTreeMap<String, String> {
    let list: Vec<Value> = serde_json::from_str(&read("habilidades-secundarias.json")).unwrap();
    list.iter()
        .map(|x| {
            let text = |k: &str| x[k].as_str().unwrap().to_owned();
            (text("id"), text("nome"))
        })
        .collect()
}

/// Uma ficha com a Destreza e as Habilidades dadas.
fn maker(dexterity: i32, general: i32, crafts: &Value) -> Value {
    json!({
        "raca": "humano",
        "attrs": { "destreza": dexterity },
        "skills": { "oficios-gerais": general },
        "skills2": crafts,
    })
}

fn smith(dexterity: i32, level: i32) -> Value {
    maker(dexterity, 0, &json!({ "ferreiro": level }))
}

fn find(sheet: &Value, choice: CraftChoice, name: &str) -> CraftRow {
    craft_rows(&tables(), &data(), sheet, &choice)
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("sem a peça {name}"))
}

fn sword(sheet: &Value, choice: CraftChoice) -> CraftRow {
    find(sheet, choice, SWORD)
}

fn intervals(r: &CraftRow) -> f64 {
    match r.reach {
        CraftReach::Done { intervals } => intervals,
        _ => panic!("{} não sai: {:?}", r.name, r.reach),
    }
}

/// O tempo do oficial como a coluna do capítulo o escreve.
fn journeyman_cell(r: &CraftRow) -> String {
    let CraftReach::Done { intervals } = r.reach else {
        return "fechada ao oficial".to_owned();
    };
    let (one, many) = match r.interval {
        CraftInterval::Hour => ("h", "h"),
        CraftInterval::Day => ("dia", "dias"),
        CraftInterval::Week => ("semana", "semanas"),
        CraftInterval::Season => ("estação", "estações"),
    };
    craft_time(intervals, r.interval).map_or_else(
        || format!("menos de 1 {one}"),
        |n| {
            let unit = if n < 2.0 { one } else { many };
            format!("{} {unit}", n.to_string().replace('.', ","))
        },
    )
}

#[test]
fn the_pieces_are_the_ones_of_the_chapter_cell_by_cell() {
    let (d, text, names) = (data(), chapter(), craft_names());
    let sections = ["horas", "dias", "semanas", "estações"];
    assert_eq!(d.scales.len(), sections.len());
    let mut total = 0;
    for (scale, section) in d.scales.iter().zip(sections) {
        // o oficial da coluna: soma 6 e Habilidade 3 no ofício da linha
        let journeyman = |p: &CraftPiece| {
            let id = p.crafts.first().unwrap();
            let sheet = maker(3, 0, &json!({ id.clone(): 3 }));
            find(&sheet, CraftChoice::default(), &p.name)
        };
        let from_data: Vec<Vec<String>> = scale
            .pieces
            .iter()
            .map(|p| {
                let crafts: Vec<&str> = p.crafts.iter().map(|id| names[id].as_str()).collect();
                let mut cells = vec![p.name.clone(), crafts.join(", ")];
                cells.extend(
                    [
                        p.requirement,
                        p.craft_requirement(),
                        p.difficulty,
                        p.setup,
                        p.unit,
                    ]
                    .iter()
                    .chain(p.minimum.as_ref())
                    .map(f64::to_string),
                );
                if scale.interval != CraftInterval::Season {
                    cells.push(journeyman_cell(&journeyman(p)));
                }
                cells
            })
            .collect();
        assert_eq!(
            from_data,
            table(&text, &format!("### Escala de {section}")),
            "escala de {section}"
        );
        total += from_data.len();
    }
    assert_eq!(total, 33);
}

#[test]
fn the_grades_and_the_circumstances_are_the_ones_of_the_chapter() {
    let (d, text) = (data(), chapter());
    let signed = |n: f64| {
        if n < 0.0 {
            format!("−{}", n.abs())
        } else {
            format!("+{n}")
        }
    };
    let header = |start: &str| -> Vec<String> {
        let line = text.lines().find(|l| l.starts_with(start)).unwrap();
        line.trim()
            .trim_matches('|')
            .split('|')
            .skip(1)
            .map(|c| c.trim().replace("**", ""))
            .collect()
    };
    let steps: Vec<String> = d
        .grades
        .iter()
        .map(|g| {
            if g.step == 0 {
                "0".into()
            } else {
                signed(f64::from(g.step))
            }
        })
        .collect();
    assert_eq!(steps, header("| Grau | −2"));
    let names: Vec<String> = d.grades.iter().map(|g| g.name.clone()).collect();
    assert_eq!(names, header("| | **Sucata**"));

    let circumstance = header("| | −4 | −2 | +0");
    for (list, start) in [
        (&d.workshop, "| **Oficina** |"),
        (&d.material, "| **Material** |"),
    ] {
        let cells = |f: &dyn Fn(&CraftCircumstance) -> String| -> Vec<String> {
            list.iter().map(f).collect()
        };
        assert_eq!(cells(&|c| signed(c.difficulty)), circumstance);
        assert_eq!(cells(&|c| c.name.clone()), header(start));
    }

    let (up, down) = (d.above, d.below);
    let pt = |n: f64| n.to_string().replace('.', ",");
    for phrase in [
        format!(
            "| Requisito **+{}** no ofício, no máximo {}: cada ponto acima vira **+{}** na Dificuldade. Em Ofícios Gerais, **+{}**, no máximo {} | Requisito **−{}** no ofício e **−{}** em Ofícios Gerais, nunca abaixo de 1 |",
            up.requirement,
            up.requirement_cap,
            up.difficulty_per_excess,
            up.requirement * GENERAL_FACTOR,
            up.requirement_cap * GENERAL_FACTOR,
            down.requirement,
            down.requirement * GENERAL_FACTOR
        ),
        format!(
            "| Dificuldade **+{}** | Dificuldade **−{}**, nunca abaixo de 1 |",
            up.difficulty, down.difficulty
        ),
        format!(
            "| Montagem e Peça **× {}** | Montagem e Peça **× {}** |",
            pt(up.work),
            pt(down.work)
        ),
        "Intervalo sobe um degrau **a cada dois graus**".to_owned(),
        format!(
            "Quem trabalha com Ofícios Gerais soma <b>+{}</b> à Dificuldade, sempre",
            d.general_difficulty
        ),
        "o ofício específico pede a <b>metade</b>, arredondada para baixo, no mínimo 1".to_owned(),
    ] {
        assert!(text.contains(&phrase), "o capítulo não diz: {phrase}");
    }
    assert_eq!(up.grades_per_interval, 2);
}

#[test]
fn the_sword_goes_through_the_grades_as_in_the_chapter() {
    // grau, Destreza e Ferreiro de quem a tabela diz que faz, e o tempo dela
    let cases = [
        (-2, 5, 1, 0.75),
        (-1, 3, 3, 2.2),
        (0, 3, 3, 11.0),
        (1, 6, 4, 6.6),
        (2, 6, 6, 10.0),
        (3, 6, 6, 37.0),
    ];
    let expected = table(&chapter(), "A espada serve de gabarito");
    assert_eq!(expected.len(), cases.len());
    for ((grade, dexterity, level, time), cells) in cases.into_iter().zip(expected) {
        let r = sword(
            &smith(dexterity, level),
            CraftChoice {
                grade,
                ..CraftChoice::default()
            },
        );
        let interval = if r.interval == CraftInterval::Week {
            "semana"
        } else {
            "dia"
        };
        assert_eq!(
            vec![
                r.craft_requirement.to_string(),
                r.difficulty.to_string(),
                r.work.to_string(),
                interval.to_owned()
            ],
            cells[1..5],
            "{}",
            cells[0]
        );
        assert_eq!(intervals(&r), time, "{}", cells[0]);
    }
    // a Excelente na oficina de mestre: cerca de 12 semanas
    let fine = sword(
        &smith(6, 6),
        CraftChoice {
            grade: 3,
            circumstance: -4.0,
            ..CraftChoice::default()
        },
    );
    assert_eq!((fine.difficulty, intervals(&fine).round()), (12.0, 12.0));
    // sem o Requisito, não sai em nenhuma oficina
    let short = sword(
        &smith(6, 5),
        CraftChoice {
            grade: 3,
            circumstance: -8.0,
            ..CraftChoice::default()
        },
    );
    assert_eq!(short.reach, CraftReach::Requirement);
}

#[test]
fn the_batch_pays_the_setup_once() {
    let expected = table(&chapter(), "| Espadas no mesmo lote");
    assert_eq!(expected.len(), 4);
    for cells in expected {
        let units: u32 = cells[0].parse().unwrap();
        let r = sword(
            &smith(3, 3),
            CraftChoice {
                units,
                ..CraftChoice::default()
            },
        );
        let days = intervals(&r);
        let pt = |n: f64| format!("{n:.1}").replace('.', ",");
        assert_eq!(
            vec![
                units.to_string(),
                r.work.to_string(),
                pt(days),
                pt(days / f64::from(units))
            ],
            // 46 ÷ 8 é 5,75, e o capítulo escreve 5,8
            cells
        );
    }
}

/// A tabela aprovada, peça a peça: o Requisito de Ofícios Gerais e o do ofício, que é a metade para baixo.
#[test]
fn the_craft_asks_half_of_what_general_crafts_does() {
    let approved = [
        (1, 1, vec!["Prego", "Refeição"]),
        (2, 1, vec!["Ferradura", "Flecha rústica", "Porta"]),
        (3, 1, vec!["Escudo", "Sapato", "Gibão"]),
        (
            4,
            2,
            vec!["Faca", "Flecha de guerra", "Emplastro", "Casa de madeira"],
        ),
        (5, 2, vec!["Cadeado", "Sela", "Cota de malha", "Brigandina"]),
        (
            6,
            3,
            vec![
                "Espada",
                "Móvel",
                "Carroça",
                "Página",
                "Barco",
                "Forja",
                "Casa de pedra",
            ],
        ),
        (7, 3, vec!["Arco longo", "Lamelar", "Moinho"]),
        (8, 4, vec!["Chave", "Anel"]),
        (9, 4, vec!["Placa de munição", "Muralha"]),
        (10, 5, vec!["Fechadura"]),
        (11, 5, vec!["Placa completa", "Navio"]),
    ];
    let d = data();
    let pieces: Vec<&CraftPiece> = d.scales.iter().flat_map(|s| &s.pieces).collect();
    let mut seen = 0;
    for (general, craft, names) in approved {
        for name in names {
            let p = pieces.iter().find(|p| p.name.starts_with(name)).unwrap();
            assert_eq!(p.requirement, f64::from(general), "{name}");
            assert_eq!(p.craft_requirement(), f64::from(craft), "{name}");
            seen += 1;
        }
    }
    assert_eq!(seen, pieces.len());
}

#[test]
fn general_crafts_asks_twice_and_adds_two() {
    // o faz-tudo do capítulo: Ofícios Gerais 6 e soma 10, três dias e meio
    let r = sword(&maker(4, 6, &json!({})), CraftChoice::default());
    assert_eq!((r.way, r.difficulty), (CraftWay::General, 9.0));
    assert_eq!(craft_time(intervals(&r), r.interval), Some(3.5));
    // um nível abaixo não abre a espada, com qualquer oficina
    let five = sword(
        &maker(6, 5, &json!({})),
        CraftChoice {
            circumstance: -8.0,
            ..CraftChoice::default()
        },
    );
    assert_eq!(five.reach, CraftReach::Requirement);
    // o +2 vale sempre, também na peça fácil
    let nail = find(
        &maker(4, 6, &json!({})),
        CraftChoice::default(),
        "Prego, gancho, dobradiça",
    );
    assert_eq!(nail.difficulty, 6.0);
    // acima de 6, só o ofício
    let bow = "Arco longo, besta (madeira já curada)";
    let by_general = find(&maker(6, 6, &json!({})), CraftChoice::default(), bow);
    assert_eq!(by_general.reach, CraftReach::Requirement);
    let carpenter = maker(3, 0, &json!({ "carpintaria": 3 }));
    let by_craft = find(&carpenter, CraftChoice::default(), bow);
    assert_eq!((by_craft.way, by_craft.difficulty), (CraftWay::Craft, 7.0));
}

#[test]
fn each_grade_moves_general_crafts_by_two() {
    let plate = "Placa completa sob medida";
    let asked = |name: &str, grade: i32| {
        let r = find(
            &maker(3, 3, &json!({})),
            CraftChoice {
                grade,
                ..CraftChoice::default()
            },
            name,
        );
        (r.craft_requirement, r.general_requirement, r.difficulty)
    };
    // a Dificuldade já tem o +2 de Ofícios Gerais
    assert_eq!(asked(SWORD, 0), (3.0, 6.0, 9.0));
    assert_eq!(asked(SWORD, 1), (4.0, 8.0, 12.0));
    assert_eq!(asked(SWORD, 3), (6.0, 12.0, 18.0));
    assert_eq!(asked(SWORD, -1), (2.0, 4.0, 6.0));
    assert_eq!(asked(SWORD, -2), (1.0, 2.0, 3.0));
    // o teto do ofício é 6, com +3 por ponto que passa; o de Ofícios Gerais, 12, sem outro acréscimo
    assert_eq!(asked(plate, 1), (6.0, 12.0, 16.0));
    assert_eq!(asked(plate, 2), (6.0, 12.0, 22.0));
}

#[test]
fn the_craft_and_general_crafts_together() {
    // Ferreiro 5 e Ofícios Gerais 3, o exemplo do capítulo: rola com Ferreiro e soma +3
    let r = sword(
        &maker(3, 3, &json!({ "ferreiro": 5 })),
        CraftChoice::default(),
    );
    assert_eq!((r.average, r.difficulty), (15.0, 7.0));
    // Ferreiro 1 e Ofícios Gerais 6: só Ofícios Gerais cumpre o Requisito, e a espada sai com o +2
    let r = sword(
        &maker(3, 6, &json!({ "ferreiro": 1 })),
        CraftChoice::default(),
    );
    assert_eq!((r.way, r.difficulty), (CraftWay::General, 9.0));
    assert!(matches!(r.reach, CraftReach::Done { .. }));
    // as duas cumprem: vale a do ofício
    let r = sword(
        &maker(3, 6, &json!({ "ferreiro": 3 })),
        CraftChoice::default(),
    );
    assert_eq!((r.way, r.difficulty), (CraftWay::Craft, 7.0));
}

#[test]
fn the_minimum_the_attribute_and_who_has_nothing() {
    // o mestre na forja de mestre: 14 ÷ 14 seria uma semana, e o Piso da malha é 3
    let mail = find(
        &smith(6, 6),
        CraftChoice {
            circumstance: -4.0,
            ..CraftChoice::default()
        },
        "Cota de malha",
    );
    assert_eq!(intervals(&mail), 3.0);

    let mut s = smith(1, 3);
    s["attrs"]["inteligencia"] = json!(5);
    let by_mind = CraftChoice {
        intelligence: true,
        ..CraftChoice::default()
    };
    assert_eq!(
        sword(&s, CraftChoice::default()).reach,
        CraftReach::Difficulty
    );
    assert_eq!(sword(&s, by_mind).average, 12.0);

    let rows = |s: &Value| craft_rows(&tables(), &data(), s, &CraftChoice::default());
    assert!(rows(&maker(6, 0, &json!({}))).is_empty());
    // a peça de dois ofícios é do Mestre
    assert_eq!(rows(&maker(6, 6, &json!({}))).len(), 32);
    assert!(
        rows(&smith(3, 3))
            .iter()
            .all(|r| r.name != "Porta, banco, mesa tosca, cerca de 20 m")
    );
}
