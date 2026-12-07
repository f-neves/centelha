//! A conta da bolsa e os textos da Calculadora de Recompensa contra o site atual, executado
//! (`tests/parity/reward.json`, de `tools/parity/reward.mjs`): `src/lib/recompensa.ts` na íntegra e os
//! textos do script de `CalculadoraRecompensa.astro` (o recibo, a linha da bolsa, a estimativa do
//! confronto, a recusa do desafio fora da tabela), o formato `toLocaleString('pt-BR')` e a tabela
//! "Quanto quem paga consegue juntar" de `recompensa.astro`. A conta é exata: nenhuma tolerância.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_data::{RewardParams, SkillRow};
use centelha_engine::pt_number::pt_number;
use centelha_engine::reward::{
    EncounterLine, Reward, RewardEntry, SkillHow, SkillValue, calculate, challenge_refusal,
    challenge_value, encounter_challenge, estimate, gather_text, purse_line, receipt, round_purse,
    skill_value,
};
use common::{compare, num, opt, read_reference, repo};
use serde_json::{Value, json};

fn params() -> RewardParams {
    centelha_data::load_reward_params(&repo().join("content")).unwrap()
}

fn row_json(r: &SkillRow) -> Value {
    json!({"dif_de": num(r.from), "dif_ate": num(r.to), "desafio": opt(r.challenge), "preco": {"pc": num(r.price.pc)}})
}

/// A linha como a fonte a escreve, sem o `por` (que o tipo não guarda).
fn without_per(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("por");
        for key in ["de", "ate"] {
            if let Some(Value::Object(m)) = o.get_mut(key) {
                m.remove("por");
            }
        }
    }
    v
}

fn skill_json(s: &SkillValue) -> Value {
    json!({
        "pc": num(s.pc),
        "desafio": opt(s.challenge),
        "como": match s.how { SkillHow::Floor => "piso", SkillHow::Step => "degrau", SkillHow::Between => "entre" },
        "de": row_json(&s.from),
        "ate": row_json(&s.to),
    })
}

fn reward_json(r: &Reward) -> Value {
    json!({
        "desafio": opt(r.challenge),
        "dificuldade": opt(r.difficulty),
        "pericia": r.skill.as_ref().map_or(Value::Null, skill_json),
        "valorConfronto": opt(r.challenge_value),
        "valorPericia": opt(r.skill_value),
        "caminho": match r.path { centelha_engine::reward::RewardPath::Skill => "pericia", centelha_engine::reward::RewardPath::Challenge => "confronto" },
        "valor": num(r.value),
        "desafioUsado": opt(r.challenge_used),
        "provisorio": r.provisional,
        "semanas": num(r.weeks),
        "trabalho": {"id": r.job.id, "nome": r.job.name},
        "tarefa": {"id": r.task.id, "nome": r.task.name, "mult": num(r.task.mult)},
        "risco": {"id": r.risk.id, "nome": r.risk.name, "mult": num(r.risk.mult)},
        "tom": {"id": r.tone.id, "nome": r.tone.name, "mult": num(r.tone.mult)},
        "outro": num(r.other),
        "pessoas": num(r.people),
        "exata": num(r.exact),
        "bolsa": num(r.purse),
        "porPessoa": num(r.per_person),
        "sobra": num(r.leftover),
    })
}

fn entry_of(v: &Value) -> RewardEntry {
    let f = |k: &str| v[k].as_f64();
    RewardEntry {
        challenge: f("desafio"),
        difficulty: f("dificuldade"),
        job: v["trabalho"].as_str().unwrap().to_owned(),
        task: v["tarefa"].as_str().unwrap().to_owned(),
        weeks: f("semanas").unwrap(),
        travel_days: f("viagemDias").unwrap(),
        risk: v["risco"].as_str().unwrap().to_owned(),
        tone: v["tom"].as_str().unwrap().to_owned(),
        other: f("outro"),
        people: f("pessoas"),
        group: f("grupo").unwrap(),
    }
}

/// `{ ok: x }` ou `{ err: mensagem }`, como o gerador grava.
fn outcome<T>(
    r: Result<T, centelha_engine::reward::RewardError>,
    f: impl Fn(&T) -> Value,
) -> Value {
    match r {
        Ok(x) => json!({"ok": f(&x)}),
        Err(e) => json!({"err": e.0}),
    }
}

/// Um número da referência, em que o `-0` vem como texto e o `NaN` como `null`.
fn arg_number(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::String(s) if s == "-0" => -0.0,
        other => other.as_f64().unwrap(),
    }
}

fn lines_of(v: &Value) -> Vec<EncounterLine> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|l| EncounterLine {
            challenge: arg_number(&l["desafio"]),
            quantity: arg_number(&l["quantidade"]),
        })
        .collect()
}

#[test]
fn the_calculation_and_the_texts_match_the_current_site() {
    let r = read_reference("reward.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let p = params();
    let (mut diffs, mut fields) = (Vec::new(), 0);
    for (i, c) in cases.iter().enumerate() {
        let f = c["fn"].as_str().unwrap();
        let a = c["args"].as_array().unwrap();
        let got = match f {
            "arred" => outcome(round_purse(arg_number(&a[0]), &p.rounding), |x| num(*x)),
            "valorDoDesafio" => outcome(challenge_value(arg_number(&a[0]), &p), |x| num(*x)),
            "valorDaPericia" => outcome(skill_value(arg_number(&a[0]), &p), skill_json),
            "desafioDoEncontro" => outcome(encounter_challenge(&lines_of(&a[0]), &p), |e| {
                json!({
                    "linhas": e.lines.iter().map(|(l, each, eq)| json!({
                        "desafio": num(l.challenge), "quantidade": num(l.quantity),
                        "eqCada": num(*each), "eq": num(*eq)})).collect::<Vec<_>>(),
                    "maisForte": num(e.strongest), "equivalentes": num(e.equivalents),
                    "magnitude": num(e.magnitude), "desafio": num(e.challenge), "exato": num(e.exact),
                })
            }),
            "calcularRecompensa" => outcome(calculate(&entry_of(&a[0]), &p), reward_json),
            "textos" => {
                let e = entry_of(&a[0]);
                let r = calculate(&e, &p).unwrap();
                json!({"bolsa": purse_line(&r, e.group), "itens": receipt(&r, &e, &p)})
            }
            "estimar" => {
                let est = estimate(&lines_of(&a[0]), &p);
                json!({"texto": est.text, "estimado": opt(est.usable)})
            }
            "semValor" => challenge_refusal(arg_number(&a[0]), &p).map_or(Value::Null, Value::from),
            "ptNumber" => json!(pt_number(
                arg_number(&a[0]),
                a[1].as_u64().unwrap() as usize,
                a[2].as_u64().unwrap() as usize
            )),
            other => panic!("função desconhecida: {other}"),
        };
        let want = if f == "valorDaPericia" || f == "calcularRecompensa" {
            let mut w = c["out"].clone();
            if let Some(ok) = w.get_mut("ok") {
                *ok = without_per(ok.clone());
                if let Some(Value::Object(m)) = ok.get_mut("pericia") {
                    m.remove("por");
                    for key in ["de", "ate"] {
                        if let Some(Value::Object(row)) = m.get_mut(key) {
                            row.remove("por");
                        }
                    }
                }
            }
            w
        } else {
            c["out"].clone()
        };
        fields += compare(
            &format!(
                "{f}[{i}] {}",
                Value::Array(a.clone())
                    .to_string()
                    .chars()
                    .take(70)
                    .collect::<String>()
            ),
            &got,
            &want,
            &mut diffs,
        );
    }
    println!(
        "reward: {} casos, {fields} campos, {} diferenças",
        cases.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças, a primeira: {}",
        diffs.len(),
        diffs[0]
    );
    // o que o teste cobre
    let counts = &r["counts"];
    assert!(counts["calcularRecompensa"].as_u64().unwrap() > 700);
    assert!(counts["textos"].as_u64().unwrap() > 600);
    assert!(counts["ptNumber"].as_u64().unwrap() > 100);
}

#[test]
fn the_table_of_what_the_payer_can_gather_matches_the_page() {
    let r = read_reference("reward.json");
    let p = params();
    let bands = centelha_data::load_income(&repo().join("content")).unwrap();
    let mut got: Vec<Value> = Vec::new();
    for b in &bands {
        got.push(json!({
            "faixa": b.name,
            "livreAno": gather_text(b.free_per_year),
            "urgencias": p.urgencies.iter().map(|u| gather_text(b.free_per_year * u.mult)).collect::<Vec<_>>(),
        }));
    }
    let mut diffs = Vec::new();
    compare("juntar", &Value::Array(got), &r["juntar"], &mut diffs);
    assert!(diffs.is_empty(), "{diffs:?}");
    assert_eq!(bands.len(), 9);
}
