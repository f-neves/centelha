//! A Arte na régua do Preparo, Golpe e Recuperação e o teto da Rajada das hastes, contra o livro.
//!
//! O capítulo Combate Físico tem a tabela "Preparo, Golpe e Recuperação" (com as três linhas da Arte) e a
//! tabela da Rajada (golpes no teto por classe). Aqui a ficha (`sheet_anatomy`) e o card da criatura leem
//! o dado (`combate.pgr.reforma`) e saem iguais ao capítulo. Se alguém mudar o livro ou o dado, o teste acusa.
//!
//! A Arte é a única parte em que o Rust segue o livro e não o TypeScript da ficha (decisão de 18/12/2026):
//! a Velocidade 5, 6 e 7 dá 3/1/1, 4/1/1 e 5/1/1, e não 4/1/0, 5/1/0 e 6/1/0.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    reason = "arquivo de teste: a falha do teste é o aviso; as Velocidades são inteiros pequenos"
)]

mod common;

use centelha_data::SheetRules;
use centelha_engine::bestiary_card::{CardTables, HASTE_MEDIUM, HASTE_WAR, bestiary_card};
use centelha_engine::creature::Tables;
use centelha_engine::sheet::sheet_anatomy;
use common::repo;
use serde_json::{Value, json};

fn chapter() -> String {
    std::fs::read_to_string(repo().join("content/chapters/combate.md")).unwrap()
}

fn raw(name: &str) -> Value {
    let text = std::fs::read_to_string(repo().join("content/data").join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn sheet_rules() -> SheetRules {
    centelha_data::load_rules(&repo().join("content"))
        .unwrap()
        .sheet
}

/// As linhas da tabela que vem logo depois da linha de cabeçalho `header`, com as células limpas.
fn table_after(text: &str, header: &str) -> Vec<Vec<String>> {
    let mut lines = text.lines().skip_while(|l| l.trim() != header).skip(2);
    let mut rows = Vec::new();
    for l in lines.by_ref() {
        if !l.starts_with('|') {
            break;
        }
        rows.push(
            l.trim_matches('|')
                .split('|')
                .map(|c| c.replace('*', "").trim().to_owned())
                .collect(),
        );
    }
    assert!(!rows.is_empty(), "a tabela `{header}` não está no capítulo");
    rows
}

fn number(cell: &str) -> f64 {
    cell.parse()
        .unwrap_or_else(|_| panic!("célula sem número: {cell:?}"))
}

const PGR_HEADER: &str = "| Classe | Velocidade | Preparo | Golpe | Recuperação |";
const FLURRY_HEADER: &str = "| Classe | Golpes no teto | Ciclo com 1, 2 e 3 golpes dados |";

/// A anatomia (Preparo, Golpe, Recuperação, ciclo) de uma peça de classe `arte` e Velocidade `speed`.
fn art(rules: &SheetRules, speed: u32) -> [f64; 4] {
    let w = json!({"nome": "Arte", "classe": "arte", "ticks": speed});
    let a = sheet_anatomy(rules, &[], &w);
    [a.windup, a.blows, a.recovery, a.cycle]
}

/// O que a ficha mostra para a Arte, contra as três linhas do capítulo. Devolve as divergências.
fn art_against_the_book(rules: &SheetRules, text: &str) -> Vec<String> {
    let rows: Vec<Vec<String>> = table_after(text, PGR_HEADER)
        .into_iter()
        .filter(|r| r[0].starts_with("Arte"))
        .collect();
    let mut out = Vec::new();
    if rows.len() != 3 {
        out.push(format!(
            "o capítulo devia ter 3 linhas da Arte, tem {}",
            rows.len()
        ));
    }
    for r in &rows {
        let (speed, windup, blow, recovery) =
            (number(&r[1]), number(&r[2]), number(&r[3]), number(&r[4]));
        let got = art(rules, speed as u32);
        let want = [windup, blow, recovery, speed];
        if got != want {
            out.push(format!(
                "{}: a ficha dá {got:?} (Preparo, Golpe, Recuperação, ciclo), o capítulo {want:?}",
                r[0]
            ));
        }
        if (windup + blow + recovery - speed).abs() > f64::EPSILON {
            out.push(format!(
                "{}: Preparo + Golpe + Recuperação não fecha a Velocidade",
                r[0]
            ));
        }
    }
    out
}

#[test]
fn the_art_lines_are_the_book() {
    let found = art_against_the_book(&sheet_rules(), &chapter());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_art_reads_the_three_book_lines_by_speed() {
    let r = sheet_rules();
    // as Velocidades do livro (o grau 0 a 3, o 4 e o 5 a 6)
    assert_eq!(art(&r, 5), [3.0, 1.0, 1.0, 5.0]);
    assert_eq!(art(&r, 6), [4.0, 1.0, 1.0, 6.0]);
    assert_eq!(art(&r, 7), [5.0, 1.0, 1.0, 7.0]);
}

#[test]
fn the_speeds_without_a_line_fall_to_the_engine_ruler() {
    // sem linha no livro, vale a régua do motor (Velocidade menos 1 de Preparo, sem Recuperação):
    // as Velocidades 1 a 4 e de 8 em diante, as mesmas que o TypeScript calcula assim
    let r = sheet_rules();
    for speed in (1..=4).chain(8..=12) {
        let v = f64::from(speed);
        assert_eq!(art(&r, speed), [v - 1.0, 1.0, 0.0, v], "Velocidade {speed}");
    }
}

#[test]
fn without_the_book_line_the_art_falls_to_the_engine_ruler() {
    let mut r = sheet_rules();
    let pgr = r.combat.pgr.as_mut().unwrap();
    // a reforma sem a Arte
    pgr.reform.as_mut().unwrap().art = None;
    assert_eq!(art(&r, 5), [4.0, 1.0, 0.0, 5.0]);
    // a Arte sem linhas
    let mut r = sheet_rules();
    let pgr = r.combat.pgr.as_mut().unwrap();
    pgr.reform
        .as_mut()
        .unwrap()
        .art
        .as_mut()
        .unwrap()
        .grades
        .clear();
    assert_eq!(art(&r, 6), [5.0, 1.0, 0.0, 6.0]);
    // sem reforma nenhuma
    let mut r = sheet_rules();
    r.combat.pgr.as_mut().unwrap().reform = None;
    assert_eq!(art(&r, 7), [6.0, 1.0, 0.0, 7.0]);
}

#[test]
fn only_the_art_changes_the_other_classes_keep_their_lines() {
    // a Arte não mexe nas armas: a espada longa (média, Velocidade 6) e o arco curto seguem o corpo a corpo e o tiro
    let r = sheet_rules();
    let medium = sheet_anatomy(
        &r,
        &[],
        &json!({"nome": "X", "classe": "media", "ticks": 6}),
    );
    assert_eq!(
        [medium.windup, medium.blows, medium.recovery, medium.cycle],
        [2.0, 1.0, 3.0, 6.0]
    );
    let far = sheet_anatomy(
        &r,
        &[],
        &json!({"id": "arco-curto", "nome": "Arco Curto", "classe": "distancia", "ticks": 6}),
    );
    assert_eq!(
        [far.windup, far.blows, far.recovery, far.cycle],
        [4.0, 1.0, 1.0, 6.0]
    );
}

#[test]
fn the_test_notices_a_changed_art_line() {
    // controles negativos: trocar uma linha da Arte no dado, ou no texto do capítulo, reprova a comparação
    let text = chapter();
    for (field, edit) in [
        ("Preparo da Arte de grau 4", 1usize),
        ("Preparo da Arte de grau 5 a 6", 2),
    ] {
        let mut r = sheet_rules();
        let rows = &mut r
            .combat
            .pgr
            .as_mut()
            .unwrap()
            .reform
            .as_mut()
            .unwrap()
            .art
            .as_mut()
            .unwrap()
            .grades;
        rows[edit].windup += 1.0;
        assert!(!art_against_the_book(&r, &text).is_empty(), "{field}");
    }
    let mut r = sheet_rules();
    r.combat
        .pgr
        .as_mut()
        .unwrap()
        .reform
        .as_mut()
        .unwrap()
        .art
        .as_mut()
        .unwrap()
        .grades[0]
        .recovery = 0.0;
    assert!(
        !art_against_the_book(&r, &text).is_empty(),
        "Recuperação da Arte 5"
    );
    // o capítulo estragado
    for (de, para) in [
        (
            "| Arte, maior grau 0 a 3 | 5 | 3 | 1 | 1 |",
            "| Arte, maior grau 0 a 3 | 5 | 4 | 1 | 0 |",
        ),
        (
            "| Arte, maior grau 4 | 6 | 4 | 1 | 1 |",
            "| Arte, maior grau 4 | 6 | 5 | 1 | 0 |",
        ),
        (
            "| Arte, maior grau 5 ou 6 | 7 | 5 | 1 | 1 |",
            "| Arte, maior grau 5 ou 6 | 7 | 6 | 1 | 0 |",
        ),
    ] {
        assert!(text.contains(de), "a linha não está no capítulo: {de}");
        let bad = text.replacen(de, para, 1);
        assert!(
            !art_against_the_book(&sheet_rules(), &bad).is_empty(),
            "{de}"
        );
    }
    let without = text.replacen("| Arte, maior grau 4 | 6 | 4 | 1 | 1 |\n", "", 1);
    assert!(!art_against_the_book(&sheet_rules(), &without).is_empty());
}

// ---------------------------------------------------------------- o teto da Rajada das hastes

/// O teto do capítulo para a linha `name` da tabela da Rajada.
fn book_flurry_cap(text: &str, name: &str) -> f64 {
    table_after(text, FLURRY_HEADER)
        .into_iter()
        .find(|r| r[0] == name)
        .map_or_else(
            || panic!("a linha {name} não está na tabela da Rajada"),
            |r| number(&r[1]),
        )
}

#[test]
fn the_two_haste_ceilings_are_the_book_and_agree() {
    let text = chapter();
    let rules = raw("regras.json");
    let teto = &rules["combate"]["pgr"]["reforma"]["rajada"]["teto"];
    let field = |k: &str| format!("combate.pgr.reforma.rajada.teto.{k}");
    let medium = teto[HASTE_MEDIUM].as_f64().unwrap_or(f64::NAN);
    let war = teto[HASTE_WAR].as_f64().unwrap_or(f64::NAN);
    assert!(
        medium
            .total_cmp(&book_flurry_cap(&text, "Haste média"))
            .is_eq(),
        "{}: {medium}, o capítulo diz {}",
        field(HASTE_MEDIUM),
        book_flurry_cap(&text, "Haste média")
    );
    assert!(
        war.total_cmp(&book_flurry_cap(&text, "Haste de Guerra"))
            .is_eq(),
        "{}: {war}, o capítulo diz {}",
        field(HASTE_WAR),
        book_flurry_cap(&text, "Haste de Guerra")
    );
    // a classe `haste` tem um teto só: as duas linhas têm de concordar
    assert!(
        medium.total_cmp(&war).is_eq(),
        "a classe haste não tem um teto só: {} é {medium} e {} é {war}",
        field(HASTE_MEDIUM),
        field(HASTE_WAR)
    );
    // e é o mesmo teto que a ficha usa para a haste (`combate.rajada.teto.haste`)
    let motor = rules["combate"]["rajada"]["teto"]["haste"]
        .as_f64()
        .unwrap_or(f64::NAN);
    assert!(
        motor.total_cmp(&medium).is_eq(),
        "combate.rajada.teto.haste é {motor} e a reforma diz {medium}"
    );
}

fn card_tables(rules: Value) -> CardTables {
    let c = repo().join("content");
    let creature = Tables::new(
        centelha_data::load_rules(&c).unwrap(),
        centelha_data::load_weapons(&c).unwrap(),
        centelha_data::load_armors(&c).unwrap(),
        centelha_data::load_shields(&c).unwrap(),
    );
    CardTables::new(
        creature,
        raw("armas.json"),
        rules,
        &raw("habilidades.json"),
        &centelha_data::load_techniques(&c).unwrap(),
        &centelha_data::load_arts(&c).unwrap(),
    )
    .unwrap()
}

/// O diabo barbado (a Glaive serrilhada é de classe haste), com a Rajada ligada ao golpe da glaive.
fn haste_creature() -> Value {
    let path = repo().join("content/data/bestiario/diabo-barbado.json");
    let mut c: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(c["ataques"][0]["classe"], "haste");
    let attack = c["ataques"][0]["nome"].clone();
    c["habilidadesEspeciais"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "nome": "Golpes seguidos",
            "formas": "todas",
            "classe": "livro",
            "ataque": attack,
            "categoria": "inato",
            "regra": "rajada"
        }));
    c
}

fn card_text(rules: Value) -> String {
    let card = bestiary_card(&card_tables(rules), &haste_creature()).unwrap();
    card.to_string()
}

#[test]
fn the_haste_creature_card_says_up_to_two_blows() {
    let text = card_text(raw("regras.json"));
    assert!(
        text.contains("Até 2 golpes por ação (Glaive serrilhada)"),
        "o card de haste devia dizer o teto da Rajada"
    );
    assert!(!text.contains("O limite depende da classe da arma"));
}

#[test]
fn the_card_does_not_guess_when_the_two_haste_lines_disagree() {
    // controle negativo: com os dois números diferentes o card não escolhe um deles
    let mut rules = raw("regras.json");
    rules["combate"]["pgr"]["reforma"]["rajada"]["teto"][HASTE_WAR] = json!(3);
    let text = card_text(rules);
    assert!(text.contains("O limite depende da classe da arma"));
    assert!(!text.contains("Até 2 golpes por ação (Glaive"));
    // e a linha que falta tampouco vira teto
    let mut rules = raw("regras.json");
    rules["combate"]["pgr"]["reforma"]["rajada"]["teto"]
        .as_object_mut()
        .unwrap()
        .shift_remove(HASTE_MEDIUM);
    assert!(card_text(rules).contains("O limite depende da classe da arma"));
}

#[test]
fn every_creature_with_a_flurry_gets_its_blow_ceiling_in_the_card() {
    // as 53 habilidades de Rajada do bestiário (média, leve e pesada) seguem pela chave da própria classe, e a
    // haste pelas duas: nenhuma cai em "o limite depende da classe da arma"
    let tables = card_tables(raw("regras.json"));
    let dir = repo().join("content/data/bestiario");
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let source: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let flurries = source["habilidadesEspeciais"]
            .as_array()
            .map_or(0, |a| a.iter().filter(|h| h["regra"] == "rajada").count());
        if flurries == 0 {
            continue;
        }
        let card = bestiary_card(&tables, &source).unwrap().to_string();
        assert!(
            !card.contains("O limite depende da classe da arma"),
            "{}: a Rajada ficou sem teto",
            path.display()
        );
        assert!(card.contains(" golpes por ação"), "{}", path.display());
        seen += flurries;
    }
    assert_eq!(seen, 53);
}
