//! Os termos de cada Derivado bastam para escrever a frase do balão que o site atual
//! escreve (`data-calc` do `renderDerived`, `src/lib/ficha-engine.ts`): o gerador roda a
//! fonte em 280 fichas (tests/parity/derived-terms.json) e este teste monta, só para
//! provar, a frase de cada Derivado a partir dos termos e a compara com a da fonte, junto
//! com o valor que a linha mostra. Os resultados também são os de `sheet_numbers_read`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::js::{self, number_to_string as num};
use centelha_engine::sheet::{
    Catalog, DerivedTerms, SheetTables, SparkTerm, TraitKind, derived_terms, movement, one_decimal,
    sheet_numbers_read, swim_with_armor, trait_value,
};
use common::{read_reference, repo};
use serde_json::Value;

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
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

/// O `truthy` do JavaScript para um número.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `cNa`: `Centelha {bonus} (2×mín({spark}, {skill}))`.
fn spark(s: &SparkTerm) -> String {
    format!(
        "Centelha {} (2×mín({}, {}))",
        num(s.bonus),
        num(s.spark),
        num(s.skill)
    )
}

fn armor_note(p: f64) -> String {
    if truthy(p) {
        format!(" − {} (Armadura)", num(p))
    } else {
        String::new()
    }
}

/// As 16 linhas do `renderDerived`, na ordem: o rótulo, o valor e a frase, montados só
/// dos termos.
fn rows(t: &DerivedTerms) -> Vec<(&'static str, String, String)> {
    let hp = &t.hit_points;
    let vitality = if hp.vitality {
        format!(" + Vigor {} (Vitalidade)", num(hp.stamina))
    } else {
        String::new()
    };
    let d = &t.dodge;
    let shield = if truthy(d.shield_penalty) {
        format!(" − {} (Escudo)", num(d.shield_penalty))
    } else {
        String::new()
    };
    let b = &t.block;
    let hands: String = b
        .hands
        .iter()
        .map(|h| {
            format!(
                " {} {} ({})",
                if h.defense >= 0.0 { '+' } else { '−' },
                num(h.defense.abs()),
                h.display_name
            )
        })
        .collect();
    let s = &t.social_defense;
    let m = &t.mental_defense;
    let k = &t.soak;
    let level = if truthy(k.pierce_level) {
        format!(" · Nível {}", num(k.pierce_level))
    } else {
        String::new()
    };
    let impact_armor = if truthy(k.armor_impact) {
        format!(" + {} (armadura)", num(k.armor_impact))
    } else {
        String::new()
    };
    let other_armor = if truthy(k.armor_cut) || truthy(k.armor_pierce) {
        " + armadura"
    } else {
        ""
    };
    let resist = if truthy(k.pierce_level) {
        format!(" · Resist. Perfuração Nível {}", num(k.pierce_level))
    } else {
        String::new()
    };
    let e = &t.energy;
    let mv = &t.movement;
    let note = if mv.fraction.to_bits() == 1.0f64.to_bits() {
        ""
    } else {
        " × ⅔ · baixa estatura"
    };
    let half = if truthy(mv.half_penalty) {
        format!(" − ½ penalidade ({})", num(mv.half_penalty))
    } else {
        String::new()
    };
    let swim_armor = if truthy(mv.half_penalty) {
        format!(" − 40% por ponto de penalidade ({})", num(mv.half_penalty))
    } else {
        String::new()
    };
    let (ba, da, ru, sw, vj, sj, rj) = (
        &mv.battle,
        &mv.dash,
        &mv.run,
        &mv.swim,
        &mv.vertical_jump,
        &mv.standing_jump,
        &mv.running_jump,
    );
    vec![
        (
            "Pontos de Vida",
            num(hp.total),
            format!(
                "{} + Vigor {}×{}{vitality} = {}",
                num(hp.base),
                num(hp.stamina),
                num(hp.stamina_mult),
                num(hp.total)
            ),
        ),
        (
            "Defesa (Esquiva)",
            num(d.total),
            format!(
                "(Destreza {} + Esquiva {})×2 + {}{}{shield} = {}",
                num(d.dexterity),
                num(d.dodge_skill),
                spark(&d.spark),
                armor_note(d.armor_penalty),
                num(d.total)
            ),
        ),
        (
            "Defesa (Bloqueio)",
            num(b.total),
            format!(
                "(Destreza {} + Bloqueio {})×2 + {}{hands}{} = {}",
                num(b.dexterity),
                num(b.block_skill),
                spark(&b.spark),
                armor_note(b.armor_penalty),
                num(b.total)
            ),
        ),
        (
            "Defesa Social",
            num(s.total),
            format!(
                "(Compostura {} + Sociabilidade {})×2 + {} = {}",
                num(s.composure),
                num(s.socializing),
                spark(&s.spark),
                num(s.total)
            ),
        ),
        (
            "Defesa Mental",
            num(m.total),
            format!(
                "Raciocínio {} + Integridade {} + Vontade {} + {} = {}",
                num(m.wits),
                num(m.integrity),
                num(m.willpower),
                spark(&m.spark),
                num(m.total)
            ),
        ),
        (
            "Absorção Imp/Cor/Perf",
            format!(
                "{} / {} / {}{level}",
                num(k.impact),
                num(k.cut),
                num(k.pierce)
            ),
            format!(
                "Impacto {} = Vigor {} + Centelha {}{impact_armor} · Corte {} e Perfuração {} = Centelha {}{other_armor}{resist}",
                num(k.impact),
                num(k.stamina),
                num(k.spark),
                num(k.cut),
                num(k.pierce),
                num(k.spark)
            ),
        ),
        (
            "Energia",
            num(e.total),
            format!(
                "(Vigor {} + Compostura {} + Raciocínio {} + Vontade {})÷2 + Centelha {}×2 = {}",
                num(e.stamina),
                num(e.composure),
                num(e.wits),
                num(e.willpower),
                num(e.spark),
                num(e.total)
            ),
        ),
        (
            "Mana",
            num(t.mana.total),
            format!(
                "Centelha {}×2 + Vontade {} = {}",
                num(t.mana.spark),
                num(t.mana.willpower),
                num(t.mana.total)
            ),
        ),
        (
            "Iniciativa",
            t.initiative.text.clone(),
            format!(
                "1d6 + Raciocínio {} + Prontidão {}",
                num(t.initiative.wits),
                num(t.initiative.alertness)
            ),
        ),
        (
            "Desloc. de Batalha",
            format!("{} m/Tick", num(ba.result)),
            format!(
                "2 + (Destreza {} + Atletismo {}) ÷ 4{note}{half} = {} m por Tick · o PRIMEIRO Tick é grátis durante outra ação (atacar, conjurar); daí em diante custa 1 Tick por Tick de movimento. Como o Tick é ~1 segundo, o número também é a sua velocidade em m/s: andar são 1,5 e correr passa de 5",
                num(ba.dexterity),
                num(ba.athletics),
                num(ba.result)
            ),
        ),
        (
            "Vel. de Arranque",
            format!("{} m/s", num(da.result)),
            format!(
                "2 + Força {} ÷ 4 + Atletismo {} ÷ 4 + Destreza {} ÷ 2 · Ticks 1–3{note}{half}",
                num(da.strength),
                num(da.athletics),
                num(da.dexterity)
            ),
        ),
        (
            "Vel. de Corrida",
            format!("{} m/s", num(ru.result)),
            format!(
                "4 + Destreza {} × ¾ + Atletismo {} ÷ 2 · Tick 4+{note}{half}",
                num(ru.dexterity),
                num(ru.athletics)
            ),
        ),
        (
            "Vel. de Natação",
            format!("{} m/s", one_decimal(sw.result)),
            format!(
                "0,5 + Vigor {} × 0,15 + (Atletismo {} + Natação {}) ÷ 12{note}{swim_armor} · água calma, sem rolar; água brava continua teste (cap. Corpo e Movimento)",
                num(sw.stamina),
                num(sw.athletics),
                num(sw.swimming)
            ),
        ),
        (
            "Salto Vertical",
            format!("{} cm", num(vj.result)),
            format!(
                "Força {}×20 + Atletismo {}×10 + Destreza {}×4 + Centelha {}×50{note}",
                num(vj.strength),
                num(vj.athletics),
                num(vj.dexterity),
                num(vj.spark)
            ),
        ),
        (
            "Salto Horiz. Parado",
            format!("{} m", num(sj.result)),
            format!(
                "(Força {} + Atletismo {} + Centelha {}) ÷ 2{note}{half}",
                num(sj.strength),
                num(sj.athletics),
                num(sj.spark)
            ),
        ),
        (
            "Salto Horiz. Correndo",
            format!("{} m", num(rj.result)),
            format!(
                "Vel. de Corrida + Atletismo {} ÷ 2 + Centelha {}{note}{half}",
                num(rj.athletics),
                num(rj.spark)
            ),
        ),
    ]
}

#[test]
fn the_terms_write_the_phrase_the_source_writes_on_every_sheet() {
    let t = tables();
    let reference = read_reference("derived-terms.json");
    let cases = reference["cases"].as_array().unwrap();
    assert!(cases.len() > 250, "só {} fichas", cases.len());
    let mut with_penalty = 0;
    let mut with_fraction = 0;
    let mut with_vitality = 0;
    let mut with_hands = 0;
    let mut with_level = 0;
    for c in cases {
        let id = c["id"].as_str().unwrap();
        let sheet = &c["sheet"];
        let terms = derived_terms(&t, sheet);
        let got = rows(&terms);
        let want = c["rows"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{id}: o número de linhas");
        for ((label, value, calc), w) in got.iter().zip(want) {
            assert_eq!(*label, w["label"].as_str().unwrap(), "{id}: o rótulo");
            assert_eq!(
                value,
                w["value"].as_str().unwrap(),
                "{id}: o valor de {label}"
            );
            assert_eq!(
                calc,
                w["calc"].as_str().unwrap(),
                "{id}: a frase de {label}"
            );
        }
        with_penalty += usize::from(truthy(terms.movement.half_penalty));
        with_fraction += usize::from(terms.movement.fraction.to_bits() != 1.0f64.to_bits());
        with_vitality += usize::from(terms.hit_points.vitality);
        with_hands += usize::from(!terms.block.hands.is_empty());
        with_level += usize::from(truthy(terms.soak.pierce_level));
    }
    // o teste cobre os casos em que a frase muda
    for (name, n) in [
        ("meia penalidade", with_penalty),
        ("fração da Raça", with_fraction),
        ("Vitalidade", with_vitality),
        ("Defesa nas mãos", with_hands),
        ("Nível de Perfuração", with_level),
    ] {
        assert!(n > 0, "nenhuma ficha com {name}");
    }
}

#[test]
fn the_results_are_the_numbers_of_the_sheet_bit_for_bit() {
    let t = tables();
    let reference = read_reference("derived-terms.json");
    let mut sheets: Vec<(String, Value)> = reference["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_str().unwrap().to_owned(), c["sheet"].clone()))
        .collect();
    // e as fichas da referência da ficha interativa (as 312, depois do `normalize`)
    let editor = read_reference("sheet-editor.json");
    let inputs = editor["inputs"].as_object().unwrap();
    assert_eq!(inputs.len(), 312);
    sheets.extend(
        inputs
            .iter()
            .map(|(id, x)| (format!("editor/{id}"), x["ficha"].clone())),
    );
    for (id, sheet) in &sheets {
        let sheet: &Value = sheet;
        let terms = derived_terms(&t, sheet);
        let n = sheet_numbers_read(&t, sheet);
        let same = |a: f64, b: f64, what: &str| {
            assert_eq!(a.to_bits(), b.to_bits(), "{id}: {what}");
        };
        same(terms.hit_points.total, n.hp, "PV");
        same(terms.dodge.total, n.dodge, "Esquiva");
        same(terms.block.total, n.block, "Bloqueio");
        same(
            terms.social_defense.total,
            n.social_defense,
            "Defesa Social",
        );
        same(
            terms.mental_defense.total,
            n.mental_defense,
            "Defesa Mental",
        );
        same(terms.energy.total, n.energy, "Energia");
        same(terms.mana.total, n.mana, "Mana");
        same(terms.soak.impact, n.soak.impact, "Absorção de Impacto");
        same(terms.soak.cut, n.soak.cut, "Absorção de Corte");
        same(terms.soak.pierce, n.soak.pierce, "Absorção de Perfuração");
        assert_eq!(terms.initiative.text, n.initiative.text, "{id}: Iniciativa");
        // as medidas: o `movement` do motor, menos a meia Penalidade (metros) ou dez vezes ela
        // (o salto vertical, em cm); a Natação perde 40% por ponto dela, com piso 0
        let attr = |k: &str| trait_value(sheet, TraitKind::Attribute, k);
        let skill = |k: &str| trait_value(sheet, TraitKind::Skill, k);
        let fraction = t
            .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null))
            .and_then(|a| a.movement_fraction)
            .unwrap_or(1.0);
        let mv = movement(
            &t,
            |k| match k {
                "forca" => Some(attr("forca")),
                "destreza" => Some(attr("destreza")),
                "atletismo" => Some(skill("atletismo")),
                "centelha" => Some(trait_value(sheet, TraitKind::Spark, "centelha")),
                "vigor" => Some(attr("vigor")),
                "natacao" => Some(trait_value(sheet, TraitKind::Secondary, "natacao")),
                _ => None,
            },
            fraction,
        );
        let half = terms.movement.half_penalty;
        let metric = |v: f64| js::max(0.0, v - half);
        same(terms.movement.battle.result, metric(mv.battle), "Batalha");
        same(terms.movement.dash.result, metric(mv.dash), "Arranque");
        same(terms.movement.run.result, metric(mv.run), "Corrida");
        same(
            terms.movement.swim.result,
            swim_with_armor(&t, mv.swim, half),
            "Natação",
        );
        same(
            terms.movement.vertical_jump.result,
            js::max(0.0, mv.vertical_jump - half * 10.0),
            "Salto Vertical",
        );
        same(
            terms.movement.standing_jump.result,
            metric(mv.standing_jump),
            "Salto parado",
        );
        same(
            terms.movement.running_jump.result,
            metric(mv.running_jump),
            "Salto correndo",
        );
    }
}
