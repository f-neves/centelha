//! A régua do Mestre: o golpe da peça escolhida na que está sob o ponteiro, e as três ferramentas de área. Nada se grava, nada
//! se envia, e nada aplica dano. A conta e os textos são os da demonstração ([`Aim`]).

use web_sys::Document;

use super::{Armed, Mesa, click, ids};
use crate::aim::{Aim, With};
use crate::json;
use crate::tick::Tool;
use centelha_grid::Point;

/// As ferramentas, na ordem dos botões ([`ids::TOOLS`]).
pub(super) const TOOLS: [Tool; 3] = [Tool::Burst, Tool::Fan, Tool::Line];

/// De que a régua fala: quem golpeia e o alvo, a ferramenta, quem lança e o ponto.
type About = (
    Option<(usize, usize)>,
    Option<Tool>,
    Option<usize>,
    Option<Point>,
    Option<With>,
);

#[derive(Default)]
pub(super) struct Gauge {
    pub(super) aim: Aim,
    about: Option<About>,
}

impl Gauge {
    /// A mesa mudou: a leitura de antes não vale mais.
    pub(super) fn outdate(&mut self) {
        self.about = None;
    }
}

pub(super) fn wire(doc: &Document) {
    for (id, tool) in ids::TOOLS.iter().zip(TOOLS) {
        click(doc, id, move |a| a.toggle_arm(Armed::Area(tool)));
    }
}

impl Mesa {
    /// A ferramenta de área ligada.
    pub(super) fn measuring(&self) -> Option<Tool> {
        match self.armed {
            Some(Armed::Area(tool)) => Some(tool),
            _ => None,
        }
    }

    /// O clique agora escolheria a peça sob o ponteiro, e não há outro gesto começado.
    fn may_strike(&mut self) -> bool {
        self.measuring().is_some()
            || (self.armed.is_none()
                && !self.free
                && !self.stage.tracing()
                && self.stage.way().path().is_empty())
    }

    /// O ataque escolhido no formulário da peça de índice `a` da cena.
    fn armed_with(&self, a: usize) -> Option<With> {
        let id = *self.stage.ids.get(a)?;
        Some(
            self.table
                .armed_with(id, &self.acts.form(id), &self.acts.weapons),
        )
    }

    /// Refaz a leitura quando muda aquilo de que ela fala, ou, com `again`, quando a mesa pode ter mudado. Com as peças
    /// andando, nada.
    pub(super) fn refresh_gauge(&mut self, again: bool) {
        let still = !self.stage.moving();
        let selected = self.stage.scene.selected;
        let pair = selected
            .zip(self.stage.scene.hovered)
            .filter(|(a, t)| a != t)
            .filter(|_| still && self.may_strike());
        let tool = self.measuring().filter(|_| still);
        let with = pair.and_then(|(a, _)| self.armed_with(a));
        let aim = &mut self.gauge.aim;
        aim.at = self.stage.goal.or(aim.at);
        let about = (
            pair,
            tool,
            selected,
            aim.at.filter(|_| tool.is_some()),
            with,
        );
        let idle = pair.is_none() && tool.is_none();
        if self.gauge.about.as_ref() == Some(&about) && (idle || !again) {
            return;
        }
        aim.with.clone_from(&about.4);
        self.gauge.about = Some(about);
        aim.tool = tool;
        let stage = &mut self.stage;
        aim.read_strike(&stage.scene, &stage.board, stage.board.sight(), pair);
        aim.read_area(&mut stage.scene, &stage.board, stage.board.sight());
        if let Some(r) = &stage.r {
            r.set_areas(&stage.scene.areas);
        }
        stage.sector = aim.sector();
        stage.gauge = aim.said(&stage.scene);
        stage.dirty_inst = true;
    }

    /// A régua em JSON, para a P2.
    pub(super) fn gauge_json(&self) -> String {
        let aim = &self.gauge.aim;
        let mut o = String::from("\"golpe\":");
        match aim.strike_text(&self.stage.scene) {
            None => o.push_str("null"),
            Some(text) => {
                o.push_str("{\"texto\":");
                json::quoted(&mut o, &text);
                o.push_str(",\"alvo\":");
                aim.target_json(&mut o);
                o.push('}');
            }
        }
        o.push_str(",\"area\":");
        aim.area_json(&mut o, &self.stage.scene);
        o
    }
}
