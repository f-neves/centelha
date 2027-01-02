//! A Vida e as condições em palavras (ADR 0021): o que as duas telas do combate dizem delas. A conta é do motor.

use centelha_grid::wounds::{Harm, WoundState, Wounds};

/// Os nomes que não saem do `id` da condição, conferidos com o `content/data/condicoes.json`.
const NAMES: [(&str, &str); 9] = [
    ("abencoado", "Abençoado"),
    ("amaldicoado", "Amaldiçoado"),
    ("caido", "Caído"),
    ("em-panico", "Em pânico"),
    ("erratico", "Errático"),
    ("escuridao", "Na escuridão"),
    ("invisivel", "Invisível"),
    ("preparado", "Ação preparada"),
    ("terreno-dificil", "Terreno difícil"),
];

/// As condições que soltam quem está na parede ou no teto: sem poder agir, ele despenca.
pub const LOOSENS: [&str; 4] = ["atordoado", "imobilizado", "inconsciente", "paralisado"];

/// O nome da condição. O `id` que o catálogo não tem se diz como está, sem os hífens.
pub fn condition_name(id: &str) -> String {
    match NAMES.iter().find(|n| n.0 == id) {
        Some((_, name)) => (*name).to_owned(),
        None => crate::combat::capital(&id.replace('-', " ")),
    }
}

/// O estado pela Vida que resta.
pub fn state_name(state: WoundState) -> &'static str {
    match state {
        WoundState::Healthy => "Saudável",
        WoundState::Hurt => "Machucado",
        WoundState::Severe => "Grave",
        WoundState::Critical => "Crítico",
        WoundState::Unconscious => "Desacordado",
        WoundState::Incapacitated => "Incapacitado",
    }
}

/// O que o estado tira, pelo livro: nas ações físicas e na Defesa Física.
pub fn penalty(state: WoundState) -> &'static str {
    match state {
        WoundState::Healthy => "nenhuma",
        WoundState::Hurt => "−2 nas ações físicas e −2 na Defesa Física",
        WoundState::Severe => "−1d6 nas ações físicas e −4 na Defesa Física",
        WoundState::Critical => "−2d6 nas ações físicas e −8 na Defesa Física",
        WoundState::Unconscious | WoundState::Incapacitated => "fora da briga",
    }
}

/// Só a parte de [`penalty`] que vale na jogada de ataque: "−1d6". Vazia, em quem não perde nada ou está fora da briga.
#[cfg(feature = "mestre")]
pub fn on_the_roll(state: WoundState) -> &'static str {
    match state {
        WoundState::Hurt => "−2",
        WoundState::Severe => "−1d6",
        WoundState::Critical => "−2d6",
        _ => "",
    }
}

/// O número com o sinal de menos da página: "−5".
pub fn signed(n: i32) -> String {
    let sign = if n < 0 { "−" } else { "" };
    format!("{sign}{}", n.abs())
}

/// "18 de 30", ou "−5 de 30".
pub fn left(hp: Wounds) -> String {
    format!("{} de {}", signed(hp.hp()), hp.max())
}

/// O não letal, o letal e o agravado da peça.
pub fn harm(hp: Wounds) -> [i32; 3] {
    [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated].map(|h| hp.mark(h))
}

/// "10 não letal" e "2 letal": o nome de cada marca que há em [`harm`].
pub fn marks_of(harm: [i32; 3]) -> Vec<String> {
    let each = harm.iter().zip(["não letal", "letal", "agravado"]);
    each.filter(|m| *m.0 > 0)
        .map(|(n, name)| format!("{n} {name}"))
        .collect()
}

/// "10 não letal, 2 letal": as marcas de dano que há. Vazio, sem nenhuma.
pub fn marks(hp: Wounds) -> String {
    marks_of(harm(hp)).join(", ")
}

/// O estado de quem se vê. Quem algo mantém de pé em 0 não está desacordado; sem a Vida, só se sabe que a peça desmaiou.
pub fn seen_state(hp: Option<Wounds>, faint: bool) -> &'static str {
    match hp {
        None if faint => "Sem sentidos",
        None => "",
        Some(hp) if hp.is_out() && !faint => "Consciente",
        Some(hp) => state_name(hp.state()),
    }
}

/// O que vai no rótulo da peça escolhida e da que está sob o ponteiro, "Vida 18 de 30 · Machucado", e no curto, das outras, "18/30".
/// Vazios, sem nada a dizer.
pub fn note(hp: Option<Wounds>, faint: bool) -> [String; 2] {
    let state = seen_state(hp, faint);
    match hp.map(left) {
        Some(left) => [format!("Vida {left} · {state}"), left.replace(" de ", "/")],
        None => [state.to_owned(), String::new()],
    }
}

/// Como se diz de quem está desmaiado.
pub const FAINT: &str = "desmaiada";

/// Como a peça está no chão: "desmaiada", "caída", ou nada, se está de pé.
pub fn posture(standing: bool, faint: bool) -> &'static str {
    match (faint, standing) {
        (true, _) => FAINT,
        (_, false) => "caída",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn hp(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
        Wounds::new(max, nonlethal, lethal, aggravated).unwrap()
    }

    /// Cada condição do catálogo tem aqui o nome dele, e a tabela não tem nenhuma a mais.
    #[test]
    fn the_names_are_the_ones_in_the_catalogue() {
        let all = include_str!("../../../content/data/condicoes.json");
        let all: Value = serde_json::from_str(all).unwrap();
        let list = all["lista"].as_array().unwrap();
        assert!(list.len() > 50);
        let word = |c: &Value, k: &str| c[k].as_str().unwrap().to_owned();
        for c in list {
            assert_eq!(condition_name(&word(c, "id")), word(c, "nome"));
        }
        for (id, _) in NAMES {
            assert!(list.iter().any(|c| c["id"] == id), "{id}");
        }
        assert_eq!(condition_name("coisa-nova"), "Coisa nova");
    }

    /// As penalidades são as do livro.
    #[test]
    fn the_penalties_are_the_ones_in_the_rules() {
        let all = include_str!("../../../content/data/regras.json");
        let all: Value = serde_json::from_str(all).unwrap();
        fn table(v: &Value) -> Option<&Vec<Value>> {
            match v {
                Value::Array(l) if l.iter().any(|r| r.get("penAcaoDados").is_some()) => Some(l),
                Value::Array(l) => l.iter().find_map(table),
                Value::Object(o) => o.values().find_map(table),
                _ => None,
            }
        }
        let rows = table(&all).unwrap();
        let states = [
            WoundState::Healthy,
            WoundState::Hurt,
            WoundState::Severe,
            WoundState::Critical,
        ];
        for state in states {
            let row = rows.iter().find(|r| r["estado"] == state_name(state));
            let n = |k: &str| row.unwrap()[k].as_i64().unwrap() as i32;
            let acts = match (n("penAcao"), n("penAcaoDados")) {
                (0, 0) => {
                    assert_eq!(n("penDefesa"), 0);
                    assert_eq!(penalty(state), "nenhuma");
                    #[cfg(feature = "mestre")]
                    assert_eq!(on_the_roll(state), "");
                    continue;
                }
                (flat, 0) => signed(flat),
                (_, dice) => format!("{}d6", signed(dice)),
            };
            #[cfg(feature = "mestre")]
            assert_eq!(on_the_roll(state), acts);
            let want = format!(
                "{acts} nas ações físicas e {} na Defesa Física",
                signed(n("penDefesa"))
            );
            assert_eq!(penalty(state), want);
        }
    }

    #[test]
    fn the_hp_in_words() {
        for (hp, faint, want) in [
            (Some(hp(30, 0, 0, 0)), false, "Vida 30 de 30 · Saudável"),
            (Some(hp(30, 10, 2, 0)), false, "Vida 18 de 30 · Machucado"),
            (Some(hp(30, 10, 12, 0)), false, "Vida 8 de 30 · Grave"),
            (Some(hp(30, 0, 28, 0)), false, "Vida 2 de 30 · Crítico"),
            (Some(hp(30, 20, 15, 0)), true, "Vida −5 de 30 · Desacordado"),
            (Some(hp(30, 0, 25, 5)), true, "Vida 0 de 30 · Incapacitado"),
            (Some(hp(30, 0, 25, 5)), false, "Vida 0 de 30 · Consciente"),
            (None, true, "Sem sentidos"),
            (None, false, ""),
        ] {
            assert_eq!(note(hp, faint)[0], want);
        }
        assert_eq!(note(Some(hp(30, 20, 15, 0)), true)[1], "−5/30");
        assert_eq!(note(None, true)[1], "");
        assert_eq!(marks(hp(30, 10, 0, 2)), "10 não letal, 2 agravado");
        assert_eq!(marks(hp(30, 0, 7, 0)), "7 letal");
        assert_eq!(marks(hp(30, 0, 0, 0)), "");
    }
}
