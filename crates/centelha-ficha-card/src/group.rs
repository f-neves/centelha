//! O resumo das fichas que o Grupo da mesa imprime (F6): o `resumoFicha(p.ficha || {})` de cada ficha e o recorte
//! que vai para `personagens.resumo` (`resumoParaBanco`), em JSON. O Grupo carrega este pacote pelo mesmo
//! carregador da ficha resumida e lê o JSON; a conta da tela não leva o motor.
//!
//! O formato, por ficha: `{"grupo": {...}, "banco": {...}}`. Os números que o JSON não guarda (`NaN`,
//! `Infinity`) vão como texto, e quem lê os devolve a número.

use centelha_engine::sheet::{SheetTables, db_summary, lit_sheet, sheet_summary_read};
use serde_json::{Map, Value, json};

/// Um número do motor no JSON: o finito como número (inteiro sem `.0`), o resto como o `String()` do JavaScript.
pub fn num(x: f64) -> Value {
    if x.is_nan() {
        Value::String("NaN".into())
    } else if x.is_infinite() {
        Value::String(if x > 0.0 { "Infinity" } else { "-Infinity" }.into())
    } else if x.fract() == 0.0 && x.abs() < 9.007_199_254_740_992e15 {
        // `-0` sai como `0`, como no `JSON.stringify`
        #[allow(clippy::cast_possible_truncation)]
        let i = x as i64;
        json!(i)
    } else {
        json!(x)
    }
}

/// `p.ficha || {}`: o falso do JavaScript vira a ficha vazia.
fn truthy_or_empty(sheet: &Value) -> Value {
    let falsy = match sheet {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.is_empty(),
        Value::Number(n) => n.as_f64().is_none_or(|x| x == 0.0 || x.is_nan()),
        _ => false,
    };
    if falsy {
        Value::Object(Map::new())
    } else {
        sheet.clone()
    }
}

/// O resumo de uma ficha: o que o Grupo imprime e o que vai para o banco.
pub fn group_summary(t: &SheetTables, sheet: &Value) -> Value {
    let s = sheet_summary_read(t, &lit_sheet(t, &truthy_or_empty(sheet)));
    let b = db_summary(&s);
    let soak = |x: &centelha_engine::creature::Soak| json!({ "impacto": num(x.impact), "corte": num(x.cut), "perfuracao": num(x.pierce) });
    json!({
        "grupo": {
            "pv": num(s.hp), "energia": num(s.energy), "mana": num(s.mana),
            "defEsquiva": num(s.dodge), "defBloqueio": num(s.block),
            "defSocial": num(s.social_defense), "defMental": num(s.mental_defense),
            "soak": soak(&s.soak), "iniciativa": s.initiative, "centelha": num(s.spark), "raca": s.ancestry,
            "passivos": s.passives.iter().map(|p| json!({ "nome": p.name, "valor": num(p.value), "str": p.text })).collect::<Vec<_>>(),
        },
        // a ordem das chaves é a do `resumoParaBanco`: o Grupo compara o texto para saber se mudou
        "banco": {
            "pv": num(b.hp), "energia": num(b.energy), "mana": num(b.mana),
            "arma": b.weapon, "ataque": b.attack, "dano": b.damage,
            "defesa": num(b.dodge), "defBloqueio": num(b.block),
            "defesaSocial": num(b.social_defense), "defesaMental": num(b.mental_defense),
            "soak": soak(&b.soak), "resistPerf": num(b.pierce_level), "iniciativa": b.initiative,
        },
    })
}

/// Os resumos de várias fichas: `fichas` é `{id: ficha}`; volta `{id: {"grupo", "banco"}}`. Uma ficha que não é
/// objeto entra como a vazia, como no site.
pub fn group_summaries(t: &SheetTables, sheets: &Value) -> Value {
    let mut out = Map::new();
    if let Value::Object(m) = sheets {
        for (id, sheet) in m {
            out.insert(id.clone(), group_summary(t, sheet));
        }
    }
    Value::Object(out)
}
