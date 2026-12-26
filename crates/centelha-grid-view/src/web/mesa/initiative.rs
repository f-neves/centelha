//! A lista da Iniciativa: as peças fora da luta, com os campos que o Mestre preenche, e o botão que rola pelas fichas quem
//! ainda está em branco. O dado e a soma são do [`crate::mesa`]; aqui ficam os campos.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlInputElement};

use super::{Mesa, by_id, click, ids, listen, with};
use crate::mesa::{initiative_intent, roll_initiative};

/// Os campos da linha de uma peça.
const TOTAL: &str = "iniciativa";
const TIE: &str = "d6";

pub(super) fn wire(doc: &Document) {
    click(doc, ids::INITIATIVE, |a| {
        let rolls = a.rolls();
        if let Some(i) = initiative_intent(&rolls) {
            a.send(i, None);
        }
    });
    click(doc, ids::INITIATIVE_ROLL, Mesa::roll_the_rest);
    // o total que o Mestre muda à mão já não é o do dado que saiu
    if let Some(list) = by_id(doc, ids::INITIATIVE_LIST) {
        listen(list.as_ref(), "input", true, |e: web_sys::Event| {
            let field = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let piece = field
                .filter(|f| f.get_attribute("data-k").as_deref() == Some(TOTAL))
                .and_then(|f| f.closest("[data-peca]").ok()?)
                .and_then(|row| row.get_attribute("data-peca")?.parse().ok());
            if let Some(piece) = piece {
                with(|a| a.tell_bonus(piece));
            }
        });
    }
}

/// Nada escrito no campo. O texto que o navegador não lê como número (um "-" só) também dá o valor vazio, mas é do Mestre.
fn blank(f: &HtmlInputElement) -> bool {
    f.value().trim().is_empty() && !f.validity().bad_input()
}

/// A conta da Iniciativa, antes do dado.
fn sum_text(bonus: i32) -> String {
    format!("1d6 + {bonus}")
}

fn part(list: &Element, piece: u32, k: &str) -> Option<Element> {
    list.query_selector(&format!("[data-peca=\"{piece}\"] [data-k=\"{k}\"]"))
        .ok()
        .flatten()
}

fn field(list: &Element, piece: u32, k: &str) -> Option<HtmlInputElement> {
    part(list, piece, k)?.dyn_into().ok()
}

fn write(list: &Element, piece: u32, k: &str, text: &str) {
    if let Some(e) = part(list, piece, k).filter(|e| e.text_content().as_deref() != Some(text)) {
        e.set_text_content(Some(text));
    }
}

impl Mesa {
    fn outside(&self) -> Vec<u32> {
        let ids = self.stage.ids.iter().copied();
        ids.filter(|&id| !self.table.in_clock(id)).collect()
    }

    /// As rolagens da lista: cada peça fora da luta com o campo da Iniciativa preenchido.
    fn rolls(&self) -> Vec<(u32, i32, u8)> {
        let Some(list) = &self.init_el else {
            return Vec::new();
        };
        let value = |id, k| field(list, id, k).map(|i| i.value()).unwrap_or_default();
        self.outside()
            .into_iter()
            .filter_map(|id| {
                let total = value(id, TOTAL).trim().parse().ok()?;
                Some((id, total, value(id, TIE).trim().parse().unwrap_or(0)))
            })
            .collect()
    }

    /// A linha da peça volta a dizer só a conta.
    fn tell_bonus(&self, piece: u32) {
        if let (Some(list), Some(bonus)) = (&self.init_el, self.table.initiative_bonus(piece)) {
            write(list, piece, "soma", &sum_text(bonus));
        }
    }

    /// Rola o 1d6 de quem tem os números no banco e ainda está em branco. O que o Mestre digitou fica. O desempate é outro
    /// dado.
    fn roll_the_rest(&mut self) {
        let Some(list) = &self.init_el else { return };
        for id in self.outside() {
            let (Some(bonus), Some(total), Some(tie)) = (
                self.table.initiative_bonus(id),
                field(list, id, TOTAL).filter(blank),
                field(list, id, TIE),
            ) else {
                continue;
            };
            let (sum, die) = roll_initiative(bonus, js_sys::Math::random());
            total.set_value(&sum.to_string());
            if blank(&tie) {
                let (_, die) = roll_initiative(0, js_sys::Math::random());
                tie.set_value(&die.to_string());
            }
            write(
                list,
                id,
                "soma",
                &format!("{}, saiu {die}", sum_text(bonus)),
            );
        }
    }

    /// As linhas de quem está fora da luta. Quem entra ou sai da lista não apaga o que já se escreveu nas outras.
    pub(super) fn refresh_initiative(&self) {
        let Some(list) = &self.init_el else { return };
        let out = self.outside();
        let want = out.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        if list.get_attribute("data-pecas").as_deref() != Some(&want) {
            let kept: Vec<(u32, [String; 2], String)> = out
                .iter()
                .filter_map(|&id| {
                    let value = |k| Some(field(list, id, k)?.value());
                    let said = part(list, id, "soma")?.text_content().unwrap_or_default();
                    Some((id, [value(TOTAL)?, value(TIE)?], said))
                })
                .collect();
            let mut html = String::new();
            for id in &out {
                html.push_str(&format!(
                    "<p class=\"mesa-ini\" data-peca=\"{id}\"><span data-k=\"nome\"></span> <label>Iniciativa <input type=\"number\" inputmode=\"numeric\" data-k=\"{TOTAL}\"></label> <label>1d6 <input type=\"number\" inputmode=\"numeric\" min=\"0\" max=\"6\" data-k=\"{TIE}\" placeholder=\"0\"></label> <span class=\"muted\" data-k=\"soma\"></span></p>"
                ));
            }
            if out.is_empty() {
                html.push_str("<p class=\"muted\">Todas as peças já estão na luta.</p>");
            }
            list.set_inner_html(&html);
            let _ = list.set_attribute("data-pecas", &want);
            for (id, [total, tie], said) in kept {
                for (k, v) in [(TOTAL, total), (TIE, tie)] {
                    if let Some(f) = field(list, id, k) {
                        f.set_value(&v);
                    }
                }
                write(list, id, "soma", &said);
            }
        }
        let mut any = false;
        for id in out {
            // o nome é de quem o escreveu: só como texto
            write(list, id, "nome", &self.table.label(id));
            if self.table.initiative_bonus(id).is_some() {
                any = true;
                let empty = part(list, id, "soma")
                    .and_then(|e| e.text_content())
                    .is_none_or(|t| t.is_empty());
                if empty {
                    self.tell_bonus(id);
                }
            }
        }
        if let Some(b) = self
            .stage
            .win
            .document()
            .and_then(|d| by_id(&d, ids::INITIATIVE_ROLL))
        {
            let _ = b.toggle_attribute_with_force("hidden", !any);
        }
    }
}
