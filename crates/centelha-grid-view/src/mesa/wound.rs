//! Os gestos da Vida e das condições (ADR 0021, item 3), só do Mestre: o que cada botão do quadro manda, e o que ele diz. A
//! conta e as recusas são do motor.

use centelha_grid::board::{ConditionMark, HpGesture, Intent, Vitals};
use centelha_grid::wounds::{Harm, MARK_MAX, Wounds, half};

use super::Table;

/// Um botão de dano ou de cura: o nome no `data-gesto`, o texto e a dica.
#[derive(Debug)]
pub struct Button {
    pub key: &'static str,
    pub text: &'static str,
    pub hint: &'static str,
}

const fn button(key: &'static str, text: &'static str, hint: &'static str) -> Button {
    Button { key, text, hint }
}

/// Os de dano, e depois os de cura.
pub const HARMS: [Button; 4] = [
    button("nao-letal", "Não letal", "Impacto"),
    button(
        "letal",
        "Letal",
        "Corte, Perfuração, queda alta, esmagamento, golpe de criatura gigante, fogo, frio, raio, ácido e veneno",
    ),
    button("agravado", "Agravado", "Só fecha com a cura do agravado"),
    button(
        "derrubar",
        "Só derrubar",
        "Dano não letal que para em 0: o que sobra se perde",
    ),
];
pub const CURES: [Button; 2] = [
    button(
        "curar",
        "Curar",
        "Fecha o não letal e depois o letal. O agravado, nunca",
    ),
    button("curar-agravado", "Curar agravado", "Fecha só o agravado"),
];

/// O que o tabuleiro já sabe ou mede: não se marca à mão.
pub const MEASURED: [&str; 6] = [
    "caido",
    "flanqueado",
    "cobertura-parcial",
    "cobertura-pesada",
    "escondido",
    "terreno-dificil",
];

/// O que o botão da Vida dos inimigos diz, desligado e ligado.
pub const FOES_OFF: &str = "Desligado: os jogadores não veem a Vida das peças do Mestre, só quem desmaiou. Se você ligar, eles veem em números a Vida e o dano de todas as que estiverem à vista, também dos NPCs aliados.";
pub const FOES_ON: &str = "Ligado: os jogadores veem em números a Vida e o dano de todas as peças do Mestre que estiverem à vista, também dos NPCs aliados. Desligar não apaga o que eles já viram.";

const BAD_AMOUNT: &str = "Escreva quanto, de 1 a 100.000.";
const BAD_LIFE: &str = "A Vida máxima vai de 1 a 10.000, e cada dano, de 0 a 100.000.";

/// O dano ou a cura do botão `key`, com o número escrito.
pub fn hp_intent(piece: u32, key: &str, amount: &str) -> Result<Intent, &'static str> {
    let n = amount.trim().parse::<i32>().ok();
    let n = n.filter(|n| (1..=MARK_MAX).contains(n)).ok_or(BAD_AMOUNT)?;
    let gesture = match key {
        "nao-letal" => HpGesture::Hurt(Harm::Nonlethal, n),
        "letal" => HpGesture::Hurt(Harm::Lethal, n),
        "agravado" => HpGesture::Hurt(Harm::Aggravated, n),
        "derrubar" => HpGesture::KnockOut(n),
        "curar" => HpGesture::Heal(n),
        _ => HpGesture::HealAggravated(n),
    };
    Ok(Intent::Hp { piece, gesture })
}

/// A Vida dos quatro campos: a máxima, o não letal, o letal e o agravado. A marca em branco é 0.
pub fn adjust_intent(piece: u32, typed: [&str; 4]) -> Result<Intent, &'static str> {
    let read = |t: &str| t.trim().parse::<i32>().map_err(|_| BAD_LIFE);
    let mark = |t: &str| if t.trim().is_empty() { Ok(0) } else { read(t) };
    let [max, nonlethal, lethal, aggravated] = typed;
    let marks = (mark(nonlethal)?, mark(lethal)?, mark(aggravated)?);
    let hp = Wounds::new(read(max)?, marks.0, marks.1, marks.2).map_err(|_| BAD_LIFE)?;
    let hp = Some(hp);
    Ok(Intent::AdjustHp { piece, hp })
}

/// Os quatro campos com a Vida de agora. Sem ela, vazios.
pub fn adjust_fields(hp: Option<Wounds>) -> [String; 4] {
    hp.map_or_else(Default::default, |hp| {
        let mark = |h| hp.mark(h).to_string();
        [
            hp.max().to_string(),
            mark(Harm::Nonlethal),
            mark(Harm::Lethal),
            mark(Harm::Aggravated),
        ]
    })
}

impl Table {
    /// O que se anota da peça: a Vida, o "não desmaia" e as condições.
    pub fn vitals(&self, piece: u32) -> Vitals {
        let of = self.board().vitals().get(piece);
        of.cloned().unwrap_or_default()
    }

    pub fn is_faint(&self, piece: u32) -> bool {
        self.board()
            .vitals()
            .get(piece)
            .is_some_and(Vitals::is_faint)
    }

    /// "desmaiada", "caída", ou nada ([`crate::life::posture`]).
    pub fn posture(&self, piece: u32) -> &'static str {
        let standing = self.piece(piece).is_none_or(|p| p.standing);
        crate::life::posture(standing, self.is_faint(piece))
    }

    /// O botão da condição `id`: põe a que a peça não tem, à vista do grupo ou não, e tira a que tem.
    pub fn toggle_condition(&self, piece: u32, id: &str, shown: bool) -> Intent {
        let has = self.condition(piece, id).is_some();
        Intent::Condition {
            piece,
            id: id.to_owned(),
            shown: (!has).then_some(shown),
        }
    }

    /// Troca se o grupo vê a condição que a peça tem.
    pub fn flip_condition(&self, piece: u32, id: &str) -> Option<Intent> {
        let shown = Some(!self.condition(piece, id)?.shown);
        let id = id.to_owned();
        Some(Intent::Condition { piece, id, shown })
    }

    fn condition(&self, piece: u32, id: &str) -> Option<&ConditionMark> {
        let v = self.board().vitals().get(piece)?;
        v.conditions.iter().find(|c| c.id == id)
    }

    /// A Vida em que a peça morre agora. A metade é a da ficha ou do bestiário, se a máxima ainda é a de lá.
    pub(super) fn death_line(&self, piece: u32, hp: Wounds) -> i32 {
        hp.death_line(self.half(piece, hp))
    }

    fn half(&self, piece: u32, hp: Wounds) -> i32 {
        let told = self.own(piece).and_then(|p| p.numbers.life);
        let told = told.filter(|l| l.0 == hp.max() && (0..=l.0).contains(&l.1));
        told.map_or_else(|| half(hp.max(), true), |l| l.1)
    }

    /// A Vida chegou ao limite da morte, e a peça ainda não tem a marca "Morto".
    pub fn is_dying(&self, piece: u32) -> bool {
        let past = |hp: Wounds| hp.is_past_death(self.half(piece, hp));
        self.vitals(piece).hp.is_some_and(past) && self.condition(piece, "morto").is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::condition_name;
    use crate::mesa::own::read_own;
    use crate::mesa::say::tests::{fight, go};

    fn hp(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
        Wounds::new(max, nonlethal, lethal, aggravated).unwrap()
    }

    /// Cada botão, pela Vida que deixa, a partir de 30 com 5 de cada dano.
    #[test]
    fn each_button_does_its_own() {
        for (key, want) in [
            ("nao-letal", hp(30, 25, 5, 5)),
            ("letal", hp(30, 5, 25, 5)),
            ("agravado", hp(30, 5, 5, 25)),
            ("derrubar", hp(30, 20, 5, 5)),
            ("curar", hp(30, 0, 0, 5)),
            ("curar-agravado", hp(30, 5, 5, 0)),
        ] {
            let mut t = fight();
            let from = hp(30, 5, 5, 5).into();
            go(&mut t, &Intent::AdjustHp { piece: 3, hp: from });
            go(&mut t, &hp_intent(3, key, " 20 ").unwrap());
            assert_eq!(t.vitals(3).hp, Some(want), "{key}");
        }
        let keys: Vec<_> = HARMS.iter().chain(&CURES).map(|b| b.key).collect();
        assert_eq!(keys.len(), 6);
        for bad in ["", "0", "-3", "2,5", "abc", "100001", "99999999999"] {
            assert_eq!(hp_intent(3, "letal", bad), Err(BAD_AMOUNT), "{bad}");
        }
        assert!(hp_intent(3, "letal", "1").is_ok() && hp_intent(3, "letal", "100000").is_ok());
    }

    /// Os campos levam a Vida de agora, e gravar sem mexer neles é a mesma Vida.
    #[test]
    fn the_adjustment_reads_the_four_fields() {
        let of = |t: [&str; 4]| adjust_intent(3, t);
        let is = |hp| {
            Ok(Intent::AdjustHp {
                piece: 3,
                hp: Some(hp),
            })
        };
        assert_eq!(of(["30", "1", "2", "3"]), is(hp(30, 1, 2, 3)));
        assert_eq!(of([" 30 ", "", " ", ""]), is(hp(30, 0, 0, 0)));
        for bad in [
            ["", "", "", ""],
            ["0", "", "", ""],
            ["10001", "", "", ""],
            ["30", "-1", "", ""],
            ["30", "", "x", ""],
            ["30", "", "", "100001"],
        ] {
            assert_eq!(of(bad), Err(BAD_LIFE), "{bad:?}");
        }
        let now = adjust_fields(Some(hp(30, 1, 2, 3)));
        assert_eq!(now, ["30", "1", "2", "3"]);
        assert_eq!(adjust_fields(None), ["", "", "", ""]);
    }

    /// Um clique põe a condição, à vista ou não, e o outro a tira. Trocar quem a vê não a tira.
    #[test]
    fn the_condition_goes_on_and_off() {
        let mut t = fight();
        let now = |t: &Table| -> Vec<(String, bool)> {
            let all = t.vitals(3).conditions;
            all.into_iter().map(|c| (c.id, c.shown)).collect()
        };
        assert_eq!(t.flip_condition(3, "cego"), None);
        let on = t.toggle_condition(3, "cego", true);
        go(&mut t, &on);
        let on = t.toggle_condition(3, "surdo", false);
        go(&mut t, &on);
        let is = |id: &str, shown| (id.to_owned(), shown);
        assert_eq!(now(&t), [is("cego", true), is("surdo", false)]);
        let turn = t.flip_condition(3, "cego").unwrap();
        go(&mut t, &turn);
        assert_eq!(now(&t), [is("cego", false), is("surdo", false)]);
        let off = t.toggle_condition(3, "cego", true);
        go(&mut t, &off);
        assert_eq!(now(&t), [is("surdo", false)]);
        for id in MEASURED {
            assert_ne!(condition_name(id), "");
        }
    }

    /// O limite da morte usa a metade da ficha enquanto a máxima é a dela, e o aviso sai com a marca "Morto".
    #[test]
    fn the_death_line_follows_the_sheet() {
        let mut t = fight();
        let told = |t: &Table| t.life_lines(3)[4].1.clone();
        let give = |hp| Intent::AdjustHp {
            piece: 3,
            hp: Some(hp),
        };
        assert!(!t.is_dying(3));
        go(&mut t, &give(hp(25, 0, 37, 0)));
        // a metade de 25 sobe para 13 sem ficha, e a ficha sem Centelha diz 12
        assert_eq!(told(&t), "Vida em −13 ou menos");
        assert!(!t.is_dying(3));
        let sheet = |half: i32| {
            format!(
                r#"[{{"peca":3,"nome":"Lobo","origem":"criatura","criatura":"lobo","numeros":{{"vida":{{"maxima":25,"metade":{half}}}}}}}]"#
            )
        };
        t.read_own(read_own(&sheet(12)).unwrap());
        assert_eq!(told(&t), "Vida em −12 ou menos");
        assert!(t.is_dying(3));
        for bad in [-1, 26] {
            t.read_own(read_own(&sheet(bad)).unwrap());
            assert_eq!(told(&t), "Vida em −13 ou menos");
        }
        t.read_own(read_own(&sheet(12)).unwrap());
        let dead = t.toggle_condition(3, "morto", true);
        go(&mut t, &dead);
        assert!(!t.is_dying(3));
        // outra máxima não é a da ficha
        go(&mut t, &give(hp(27, 0, 0, 0)));
        assert_eq!(told(&t), "Vida em −14 ou menos");
    }

    /// A recusa da mesa que ainda não tem a Vida ligada chega em frase, e não muda nada.
    #[test]
    fn the_refusal_of_the_switched_off_table_is_told() {
        let t = fight();
        let i = Intent::ShowFoes { on: true };
        let text = crate::mesa::intent_text(&i).unwrap();
        let phrase = "A Vida e as condições das peças ainda não estão ligadas nesta mesa.";
        assert!(
            t.refused(&text, phrase)
                .contains("ainda não estão ligadas nesta mesa.")
        );
    }
}
