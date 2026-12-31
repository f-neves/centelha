//! A Vida e as três marcas de dano (ADR 0021, item 2).

use centelha_grid::wounds::{HP_MAX, Harm, MARK_MAX, WoundError, WoundState, Wounds, half};
use proptest::prelude::*;

const HARMS: [Harm; 3] = [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated];

#[allow(clippy::panic)]
fn w(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
    Wounds::new(max, nonlethal, lethal, aggravated).unwrap_or_else(|e| panic!("{e:?}"))
}

/// O exemplo do autor: 30 de Vida, 20 não letais e 5 letais, e mais 10 letais.
#[test]
fn the_author_example() {
    let before = w(30, 20, 5, 0);
    assert_eq!((before.hp(), before.state()), (5, WoundState::Severe));
    let after = before.hurt(Harm::Lethal, 10).unwrap();
    assert_eq!(after, w(30, 20, 15, 0));
    assert_eq!((after.hp(), after.state()), (-5, WoundState::Unconscious));
    // metade (15) mais 20 dá 35, e a máxima segura em 30
    assert_eq!(after.death_line(half(30, true)), -30);
    assert!(!after.is_past_death(half(30, true)));
}

/// Desacordado e Incapacitado: quem decide é o agravado com o letal, e o não letal não conta.
#[test]
fn what_tells_the_two_states_at_zero() {
    assert_eq!(w(30, 1, 29, 0).state(), WoundState::Unconscious);
    assert_eq!(w(30, 90, 10, 19).state(), WoundState::Unconscious);
    assert_eq!(w(30, 0, 30, 0).state(), WoundState::Incapacitated);
    assert_eq!(w(30, 0, 0, 30).state(), WoundState::Incapacitated);
    assert_eq!(w(30, 5, 20, 10).state(), WoundState::Incapacitated);
    assert!(w(30, 30, 0, 0).is_out() && !w(30, 29, 0, 0).is_out());
}

/// A metade que não é exata sobe com Centelha e desce sem ela, e o não letal afasta o limite até a máxima.
#[test]
fn the_death_line() {
    assert_eq!((half(37, true), half(37, false)), (19, 18));
    assert_eq!((half(34, true), half(34, false)), (17, 17));
    assert_eq!((half(1, true), half(1, false)), (1, 0));
    for (spark, line) in [(true, -19), (false, -18)] {
        let h = half(37, spark);
        assert_eq!(w(37, 0, 37, 0).death_line(h), line);
        assert!(!w(37, 0, 36 - line, 0).is_past_death(h));
        assert!(w(37, 0, 37 - line, 0).is_past_death(h));
    }
    // com 4 não letais o limite desce de −17 para −21
    let h = half(34, true);
    assert_eq!(w(34, 4, 0, 0).death_line(h), -21);
    assert!(!w(34, 4, 50, 0).is_past_death(h));
    assert!(w(34, 4, 51, 0).is_past_death(h));
    // só de não letal: o dobro da máxima
    assert!(!w(30, 59, 0, 0).is_past_death(half(30, true)));
    assert!(w(30, 60, 0, 0).is_past_death(half(30, true)));
}

#[test]
fn the_cure_closes_the_lightest_first() {
    let hurt = w(30, 5, 10, 8);
    assert_eq!(hurt.heal(3), Ok(w(30, 2, 10, 8)));
    assert_eq!(hurt.heal(9), Ok(w(30, 0, 6, 8)));
    assert_eq!(hurt.heal(900), Ok(w(30, 0, 0, 8)));
    assert_eq!(hurt.heal_aggravated(3), Ok(w(30, 5, 10, 5)));
    assert_eq!(hurt.heal_aggravated(900), Ok(w(30, 5, 10, 0)));
}

/// Só derrubar para em 0 e não mexe em quem já está lá.
#[test]
fn knocking_out_stops_at_zero() {
    assert_eq!(w(30, 0, 24, 0).knock_out(4), Ok(w(30, 4, 24, 0)));
    assert_eq!(w(30, 0, 24, 0).knock_out(20), Ok(w(30, 6, 24, 0)));
    for down in [w(30, 6, 24, 0), w(30, 0, 35, 0)] {
        assert_eq!(down.knock_out(20), Ok(down));
    }
}

#[test]
fn the_limits() {
    assert_eq!(Wounds::whole(0), Err(WoundError::BadMax));
    assert_eq!(Wounds::whole(HP_MAX + 1), Err(WoundError::BadMax));
    assert_eq!(Wounds::whole(HP_MAX).map(Wounds::hp), Ok(HP_MAX));
    let full = w(1, MARK_MAX, MARK_MAX, MARK_MAX);
    assert_eq!(full.hp(), 1 - 3 * MARK_MAX);
    for harm in HARMS {
        assert_eq!(full.hurt(harm, 1), Err(WoundError::BadMark));
        assert_eq!(full.hurt(harm, i32::MAX), Err(WoundError::BadMark));
        assert_eq!(w(9, 0, 0, 0).hurt(harm, -1), Err(WoundError::BadMark));
    }
    assert_eq!(Wounds::new(9, -1, 0, 0), Err(WoundError::BadMark));
    assert_eq!(Wounds::new(9, 0, MARK_MAX + 1, 0), Err(WoundError::BadMark));
    assert_eq!(full.heal(-1), Err(WoundError::BadMark));
    assert_eq!(full.heal_aggravated(-1), Err(WoundError::BadMark));
    assert_eq!(full.knock_out(-1), Err(WoundError::BadMark));
}

/// As faixas e a metade são as do `regras.json`, que é o livro.
#[test]
fn the_numbers_are_the_book_ones() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/data/regras.json"
    );
    let rules: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let bands = rules["ferimentos"].as_array().unwrap();
    for (name, state) in [
        ("Saudável", WoundState::Healthy),
        ("Machucado", WoundState::Hurt),
        ("Grave", WoundState::Severe),
        ("Crítico", WoundState::Critical),
    ] {
        let band = bands.iter().find(|b| b["estado"] == name).unwrap();
        let at = |k: &str| i32::try_from(band[k].as_i64().unwrap()).unwrap();
        for hp in 1..=100 {
            let inside = (at("minPct")..=at("maxPct")).contains(&hp);
            assert_eq!(
                w(100, 100 - hp, 0, 0).state() == state,
                inside,
                "{name} {hp}"
            );
        }
    }
    let death = &rules["morte"];
    assert_eq!(death["limiteDivisor"], 2);
    assert_eq!(death["limiteArredonda"]["comCentelha"], "alto");
    assert_eq!(death["limiteArredonda"]["semCentelha"], "baixo");
}

/// Arredonda para baixo: 26 de 43 é 60,47%, Machucado. E com Vida acima de 0 nunca passa de Crítico.
#[test]
fn the_percent_rounds_down() {
    assert_eq!(w(43, 17, 0, 0).state(), WoundState::Hurt);
    assert_eq!(w(43, 16, 0, 0).state(), WoundState::Healthy);
    assert_eq!(w(HP_MAX, HP_MAX - 1, 0, 0).state(), WoundState::Critical);
}

fn wounds() -> impl Strategy<Value = Wounds> {
    (1..=60_i32, 0..=70_i32, 0..=70_i32, 0..=70_i32).prop_map(|(m, n, l, a)| w(m, n, l, a))
}

proptest! {
    /// O dano só entra na marca dele, dois golpes somam em qualquer ordem, e a Vida desce o que entrou.
    #[test]
    fn blows_only_add(start in wounds(), a in 0..40_i32, b in 0..40_i32, i in 0..3_usize, j in 0..3_usize) {
        let one = start.hurt(HARMS[i], a).unwrap();
        prop_assert_eq!(one.hp(), start.hp() - a);
        for h in HARMS {
            prop_assert_eq!(one.mark(h), start.mark(h) + if h == HARMS[i] { a } else { 0 });
        }
        let both = one.hurt(HARMS[j], b).unwrap();
        prop_assert_eq!(both, start.hurt(HARMS[j], b).unwrap().hurt(HARMS[i], a).unwrap());
        prop_assert!(both.state() >= one.state());
    }

    /// A cura, ponto a ponto, dá o mesmo que de uma vez, nunca passa da máxima e nunca toca no agravado.
    #[test]
    fn cures_only_close(start in wounds(), cure in 0..200_i32) {
        let mut slow = start;
        for _ in 0..cure {
            slow = slow.heal(1).unwrap();
        }
        let after = start.heal(cure).unwrap();
        prop_assert_eq!(slow, after);
        prop_assert_eq!(after.mark(Harm::Aggravated), start.mark(Harm::Aggravated));
        let closable = start.mark(Harm::Nonlethal) + start.mark(Harm::Lethal);
        prop_assert_eq!(after.hp(), start.hp() + cure.min(closable));
        prop_assert!(after.mark(Harm::Nonlethal) == 0 || after.mark(Harm::Lethal) == start.mark(Harm::Lethal));
        prop_assert!(after.state() <= start.state());
    }

    /// O dano letal e o agravado sempre aproximam da morte; o não letal também, ou deixa igual.
    #[test]
    fn harm_never_moves_death_away(start in wounds(), hit in 1..40_i32, i in 0..3_usize, spark in any::<bool>()) {
        let h = half(start.max(), spark);
        let room = |x: Wounds| x.hp() - x.death_line(h);
        let after = start.hurt(HARMS[i], hit).unwrap();
        prop_assert!(room(after) <= room(start));
        prop_assert!(i == 0 || room(after) == room(start) - hit);
        prop_assert!((-start.max()..=0).contains(&start.death_line(h)));
        prop_assert_eq!(start.is_past_death(h), room(start) <= 0);
    }
}
