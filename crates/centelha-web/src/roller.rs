//! O rolador de dados: liga cada `.rolador` da página.
//!
//! Port do script de `src/components/RoladorDados.astro` do site atual. As
//! contas são do motor (`centelha_engine::dice`: `pool`, `field_number`,
//! `target_field`, `parse_roll_bonus`, `roll_check`); a ilha só lê os campos e
//! escreve o texto. O sorteio é o `Mulberry32` do motor, semeado pelo
//! `crypto.getRandomValues` do navegador a cada clique.

use leptos::prelude::*;
use std::fmt::Write as _;

/// Liga os painéis do rolador. Não desenha nada no gerador.
#[island]
pub fn DiceRoller() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

/// A linha do pool (`updatePool`): `Pool: 3d6 +2 · +1d6 descartando 1`.
pub fn pool_text(dice: f64, bonus: f64, specialty: f64) -> String {
    let mut s = format!("Pool: {}d6", num(dice));
    if bonus != 0.0 {
        s.push_str(" +2");
    }
    if specialty != 0.0 {
        let e = num(specialty);
        let _ = write!(s, " \u{b7} +{e}d6 descartando {e}");
    }
    s
}

/// O resumo entre parênteses (`desc`): `4d6 +2, −1 menor +2d6 -1`.
pub fn summary(
    rolled: usize,
    pool_bonus: f64,
    specialty: f64,
    bonus_dice: f64,
    flat: f64,
) -> String {
    let mut s = format!("{rolled}d6");
    if pool_bonus != 0.0 {
        s.push_str(" +2");
    }
    if specialty != 0.0 {
        let plural = if specialty > 1.0 { "es" } else { "" };
        let _ = write!(s, ", \u{2212}{} menor{plural}", num(specialty));
    }
    if bonus_dice != 0.0 {
        let _ = write!(s, " +{}d6", num(bonus_dice));
    }
    if flat != 0.0 {
        if flat > 0.0 {
            let _ = write!(s, " +{}", num(flat));
        } else {
            let _ = write!(s, " {}", num(flat));
        }
    }
    s
}

/// A linha do Alvo (`res`): sucesso ou falha, e as Margens.
pub fn outcome_text(target: f64, success: bool, margins: f64) -> String {
    let mut s = if success {
        format!("Sucesso! supera {}", num(target))
    } else {
        format!("Falha: não supera {}", num(target))
    };
    if margins != 0.0 {
        let plural = if margins > 1.0 { "s" } else { "" };
        let m = num(margins);
        let _ = write!(s, " \u{b7} {m} Margem{plural} (+{m}d6)");
    }
    s
}

/// Um número do rolador: são todos inteiros (os dados, os campos pelo
/// `field_number` e o fixo do Bônus).
#[expect(
    clippy::cast_possible_truncation,
    reason = "o número mostrado sai como inteiro, como no site atual; acima de 2^63 satura, como diz o comentário"
)]
fn num(v: f64) -> String {
    // Sem a formatação de ponto flutuante do Rust, que pesa no WebAssembly:
    // o número sai como inteiro (um Bônus absurdo, além de 2^63, satura).
    format!("{}", v as i64)
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::fmt::Write as _;

    use centelha_engine::dice::{RollError, field_number, pool, roll_check, target_field};
    use centelha_engine::rng::Mulberry32;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Element, HtmlElement, HtmlInputElement};

    use super::{num, outcome_text, pool_text, summary};

    const SEP: &str = "<span class=\"sep\">-</span>";

    fn field(root: &Element, key: &str) -> Option<HtmlInputElement> {
        root.query_selector(&format!("[data-rd=\"{key}\"]"))
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into().ok())
    }

    fn value(root: &Element, key: &str) -> String {
        field(root, key).map_or_default(|i| i.value())
    }

    fn number(root: &Element, key: &str) -> f64 {
        field_number(&value(root, key))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Math.random() fica em [0, 1): o produto é não negativo e cabe em u32"
    )]
    fn seed() -> u32 {
        let mut buf = [0u8; 4];
        let ok = web_sys::window()
            .and_then(|w| w.crypto().ok())
            .is_some_and(|c| c.get_random_values_with_u8_array(&mut buf).is_ok());
        if ok {
            u32::from_le_bytes(buf)
        } else {
            (js_sys::Math::random() * 4_294_967_296.0) as u32
        }
    }

    fn update_pool(root: &Element) {
        let p = pool(number(root, "atr"), number(root, "hab"));
        let text = pool_text(p.dice, p.bonus, number(root, "esp"));
        if let Ok(Some(e)) = root.query_selector("[data-rd=\"pool\"]") {
            e.set_text_content(Some(&text));
        }
    }

    fn roll(root: &Element) {
        let Ok(Some(out)) = root.query_selector("[data-rd=\"out\"]") else {
            return;
        };
        let mut rng = Mulberry32::new(seed());
        let result = roll_check(
            number(root, "atr"),
            number(root, "hab"),
            number(root, "esp"),
            &value(root, "bonus"),
            target_field(&value(root, "alvo")),
            &mut rng,
        );
        let html = match result {
            Ok(r) => {
                let main = r
                    .rolls
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let dropped = if r.dropped.contains(&i) {
                            "dropped"
                        } else {
                            ""
                        };
                        format!("<span class=\"die {dropped}\">{}</span>", num(*v))
                    })
                    .collect::<Vec<_>>()
                    .join(SEP);
                let mut extra = String::new();
                if r.pool.bonus != 0.0 {
                    extra.push_str("<span class=\"sep plus\">+2</span>");
                }
                if !r.bonus_rolls.is_empty() {
                    extra.push_str("<span class=\"sep plus\">+</span>");
                    extra.push_str(
                        &r.bonus_rolls
                            .iter()
                            .map(|v| format!("<span class=\"die bonus\">{}</span>", num(*v)))
                            .collect::<Vec<_>>()
                            .join(SEP),
                    );
                }
                let flat = r.bonus.flat;
                if flat != 0.0 {
                    let sign = if flat > 0.0 { "+" } else { "\u{2212}" };
                    let _ = write!(
                        extra,
                        "<span class=\"sep plus\">{sign}{}</span>",
                        num(flat.abs())
                    );
                }
                let res = r.outcome.map_or_default(|o| {
                    let class = if o.success { "ok" } else { "fail" };
                    format!(
                        "<p class=\"rd-res {class}\">{}</p>",
                        outcome_text(o.target, o.success, o.margins)
                    )
                });
                let desc = summary(r.rolls.len(), r.pool.bonus, r.specialty, r.bonus.dice, flat);
                format!(
                    "<div class=\"rd-dice\">{main}{extra}</div><div><span class=\"rd-total\">{}</span> <span class=\"muted\">({desc})</span></div>{res}",
                    num(r.total)
                )
            }
            // O site atual trava a aba; aqui o rolador diz por que não rolou.
            Err(RollError::TooManyDice(n)) => format!(
                "<p class=\"rd-res fail\">Dados demais para rolar ({}d6).</p>",
                num(n)
            ),
        };
        out.set_inner_html(&html);
        if let Ok(e) = out.dyn_into::<HtmlElement>() {
            e.set_hidden(false);
        }
    }

    fn listen(target: &Element, event: &str, f: impl FnMut() + 'static) {
        let closure = Closure::<dyn FnMut()>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    pub(super) fn start() {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let Ok(roots) = document.query_selector_all(".rolador") else {
            return;
        };
        for i in 0..roots.length() {
            let Some(root) = roots.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            for key in ["atr", "hab", "esp"] {
                if let Some(inp) = field(&root, key) {
                    let r = root.clone();
                    listen(&inp, "input", move || update_pool(&r));
                }
            }
            update_pool(&root);
            if let Ok(Some(button)) = root.query_selector("[data-rd=\"roll\"]") {
                let r = root.clone();
                listen(&button, "click", move || roll(&r));
            }
        }
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_like_the_current_site() {
        // O plural do site atual é `Margem` + `s` ("2 Margems"): fica igual (regra 8).
        assert_eq!(pool_text(3.0, 0.0, 0.0), "Pool: 3d6");
        assert_eq!(
            pool_text(3.0, 2.0, 2.0),
            "Pool: 3d6 +2 \u{b7} +2d6 descartando 2"
        );
        assert_eq!(
            summary(4, 2.0, 1.0, 2.0, -1.0),
            "4d6 +2, \u{2212}1 menor +2d6 -1"
        );
        assert_eq!(summary(5, 0.0, 2.0, 0.0, 3.0), "5d6, \u{2212}2 menores +3");
        assert_eq!(
            outcome_text(10.0, true, 2.0),
            "Sucesso! supera 10 \u{b7} 2 Margems (+2d6)"
        );
        assert_eq!(
            outcome_text(10.0, true, 1.0),
            "Sucesso! supera 10 \u{b7} 1 Margem (+1d6)"
        );
        assert_eq!(outcome_text(12.0, false, 0.0), "Falha: não supera 12");
    }
}
