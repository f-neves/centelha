//! O que passa do limite que o Mestre pôs na criação (`data-limites`, só na ficha de uma mesa com limite): a linha
//! marcada, com o motivo. A ficha avisa e não trava. Sem limite, nada aqui mexe na página.

use centelha_engine::sheet::MasterLimits;
use web_sys::Element;

use super::{Editor, kind_of};

const OVER: &str = "passa-limite";
const NOTE: &str = "limite-aviso";

impl Editor {
    /// Acerta as marcas com a ficha de agora. Roda depois de cada mudança.
    pub(super) fn mark_limits(&self) {
        if self.limits.is_empty() {
            return;
        }
        let Ok(rows) = self.document.query_selector_all(
            ".dots:is([data-kind=attr], [data-kind=skill], [data-kind=skill2], [data-kind=centelha])",
        ) else {
            return;
        };
        let sheet = self.sheet.borrow();
        for i in 0..rows.length() {
            let Some(dots) = rows.item(i).and_then(|n| super::to_element(&n)) else {
                continue;
            };
            let of = |name: &str| dots.get_attribute(name).unwrap_or_default();
            let (kind_name, key) = (of("data-kind"), of("data-key"));
            let why = kind_of(&kind_name)
                .and_then(|kind| self.limits.warning(&self.tables, &sheet, kind, &key));
            self.mark(&dots, &format!("limite-{kind_name}-{key}"), why.as_deref());
        }
    }

    fn mark(&self, dots: &Element, id: &str, why: Option<&str>) {
        let Ok(Some(row)) = dots.closest(".trow") else {
            return;
        };
        let _ = row.class_list().toggle_with_force(OVER, why.is_some());
        let old = self.document.get_element_by_id(id);
        let Some(why) = why else {
            if let Some(e) = old {
                e.remove();
                let _ = dots.remove_attribute("aria-describedby");
            }
            return;
        };
        let note = match old {
            Some(e) => e,
            None => {
                let Ok(e) = self.document.create_element("small") else {
                    return;
                };
                e.set_id(id);
                e.set_class_name(NOTE);
                let _ = row.append_child(&e);
                let _ = dots.set_attribute("aria-describedby", id);
                e
            }
        };
        if note.text_content().as_deref() != Some(why) {
            note.set_text_content(Some(why));
        }
    }
}
