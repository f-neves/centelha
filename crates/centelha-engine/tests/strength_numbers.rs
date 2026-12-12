//! Os números de força que a ilha da fatia 9 monta no navegador, agora no motor:
//! `strength_numbers`, `speed_under_load`, `speed_table_weights` e `chart_min_weight`
//! dão os mesmos bits que a conta da ilha (copiada aqui, sem mudar, como referência)
//! sobre as 294 fichas da referência de paridade, com a Força de 1 a 10, nos pesos
//! da tabela e em 50 pesos espalhados, em terra e na água.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::js;
use centelha_engine::sheet::{
    Catalog, SheetTables, TraitKind, chart_min_weight, half_movement_penalty, load_speed_fraction,
    movement, overhead_lift, penalized_speed, player_mass, sheet_numbers, speed_table_weights,
    speed_under_load, strength_numbers, swim_with_armor, throw_cap, throw_reserve, trait_value,
};
use common::{read_reference, repo};
use serde_json::{Value, json};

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

/// A conta da ilha (`strength_nums` de `sheet_editor/browser/strength.rs`), como está lá:
/// massa, Força, Atletismo, Halterofilismo, Arremesso, reserva, P, acima da cabeça, teto,
/// ápice, Corrida e Natação.
fn island_nums(t: &SheetTables, sheet: &Value) -> [f64; 12] {
    let rules = t.rules();
    let attr = |k: &str| trait_value(sheet, TraitKind::Attribute, k);
    let skill = |k: &str| trait_value(sheet, TraitKind::Skill, k);
    let (strength, athletics, throwing) = (attr("forca"), skill("atletismo"), skill("arremesso"));
    let n = sheet_numbers(t, sheet);
    let max_kg = n.lifted_weight;
    let fraction = t
        .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null))
        .and_then(|a| a.movement_fraction)
        .unwrap_or(1.0);
    let spark = trait_value(sheet, TraitKind::Spark, "centelha");
    let run = movement(
        t,
        |k| match k {
            "forca" => Some(strength),
            "destreza" => Some(attr("destreza")),
            "atletismo" => Some(athletics),
            "centelha" => Some(spark),
            _ => None,
        },
        fraction,
    )
    .run;
    let swimming = trait_value(sheet, TraitKind::Secondary, "natacao");
    let swim = movement(
        t,
        |k| match k {
            "vigor" => Some(attr("vigor")),
            "atletismo" => Some(athletics),
            "natacao" => Some(swimming),
            _ => None,
        },
        fraction,
    )
    .swim;
    [
        player_mass(t, sheet),
        strength,
        athletics,
        trait_value(sheet, TraitKind::Secondary, "halterofilismo"),
        throwing,
        throw_reserve(strength, athletics, throwing),
        max_kg,
        overhead_lift(rules, max_kg),
        throw_cap(rules, max_kg),
        rules.strength.throw.apex_kg.unwrap_or(f64::NAN),
        js::max(0.0, penalized_speed(run, n.armor.penalty + n.hands.penalty)),
        swim_with_armor(
            t,
            swim,
            half_movement_penalty(n.armor.penalty + n.hands.penalty),
        ),
    ]
}

fn bits(x: &[f64]) -> Vec<u64> {
    x.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn the_engine_numbers_are_the_island_numbers_bit_for_bit() {
    let t = tables();
    let reference = read_reference("sheet-editor.json");
    let inputs = reference["inputs"].as_object().unwrap();
    assert!(inputs.len() > 200, "só {} fichas", inputs.len());
    let mut checked = 0;
    for (name, input) in inputs {
        for strength in std::iter::once(None).chain((1..=10).map(Some)) {
            let mut sheet = input["ficha"].clone();
            if let Some(s) = strength {
                sheet["attrs"]["forca"] = json!(s);
            }
            let want = island_nums(&t, &sheet);
            let n = strength_numbers(&t, &sheet);
            let got = [
                n.mass,
                n.strength,
                n.athletics,
                n.lifting,
                n.throwing,
                n.reserve,
                n.max_kg,
                n.overhead,
                n.cap,
                n.apex,
                n.run,
                n.swim,
            ];
            assert_eq!(bits(&got), bits(&want), "{name} com Força {strength:?}");

            // a velocidade com carga: nos pesos da tabela e em 50 espalhados
            let table = speed_table_weights(n.max_kg);
            let island_table: Vec<f64> = (1..=15u32)
                .map(|i| want[6] * (f64::from(i) / 20.0))
                .collect();
            assert_eq!(bits(&table), bits(&island_table), "{name}: pesos da tabela");
            let spread = (0..50).map(|k| want[6] * (f64::from(k) / 40.0));
            for w in island_table.iter().copied().chain(spread) {
                for water in [false, true] {
                    let base = if water { want[11] } else { want[10] };
                    let island = base * load_speed_fraction(t.rules(), w, want[6], water);
                    let engine = speed_under_load(t.rules(), &n, w, water);
                    assert_eq!(
                        engine.to_bits(),
                        island.to_bits(),
                        "{name} com Força {strength:?}, {w} kg, água {water}"
                    );
                }
            }
            // o menor peso do gráfico
            assert_eq!(
                chart_min_weight(n.apex).to_bits(),
                js::min(0.02, want[9] / 5.0).to_bits()
            );
            checked += 1;
        }
    }
    assert!(checked > 3_000, "só {checked} conferências");
}
