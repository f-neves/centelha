//! A mira, comum à demonstração (`grid/`) e à tela do Mestre: o golpe da peça escolhida na que está sob o ponteiro (o lado, o
//! terreno alto, o alcance e a cobertura) e a ferramenta de área, com quem ela pega. É uma régua: nada daqui se grava nem se
//! envia. As contas são do motor ([`board::side`], [`strike::target`] e [`tick::hits`]).
//!
//! O motor ainda não diz a cobertura nem a área do enxame: ele fica fora das duas, e a régua da área avisa.

use centelha_grid::geometry::{Point, Shape, Side};
use centelha_grid::sight::Sight;

use crate::board::{self, Board};
use crate::math::Vec3;
use crate::num::comma;
use crate::scene::Scene;
use crate::strike::{self, Target};
use crate::tick::{self, AreaHit, Tool};
use crate::{elevation, json};

/// O que a régua diz do enxame com uma ferramenta de área ligada.
const NO_SWARM: &str = " · enxame fora da conta";

/// Até onde o golpe de quem mira chega.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Far {
    /// O alcance da própria peça.
    Body,
    /// O do ataque escolhido, em cm.
    Blow(i32),
    /// A Efetiva da arma de longe, em cm. Além dela ainda se atira: o livro cobra no acerto, e a tela não faz essa conta.
    Effective(i32),
    /// A arma de longe de que a tela não tem a Efetiva.
    Unknown,
}

/// O golpe de que a régua fala: o ataque escolhido, e até onde ele vai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct With {
    /// O nome do ataque; vazio, sem nenhum escolhido.
    pub name: String,
    pub far: Far,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aim {
    /// Quem golpeia e o alvo, pelos índices da cena.
    pair: Option<(usize, usize)>,
    pub side: Option<Side>,
    /// Quem golpeia está em terreno alto contra o alvo (G011).
    pub high: Option<bool>,
    /// O alcance e a cobertura (G013).
    pub target: Option<Target>,
    /// Com que se golpeia, na tela do Mestre: a régua diz de que alcance fala. Na demonstração, nada.
    pub with: Option<With>,
    /// A ferramenta de área ligada, e o último ponto do chão sob o ponteiro.
    pub tool: Option<Tool>,
    pub at: Option<Point>,
    pub hits: Vec<AreaHit>,
    /// O centro da Explosão ou a frente de quem lança (R70), de onde o muro tapa.
    pub origin: Option<Point>,
}

impl Aim {
    /// Lê o golpe de `pair` (quem golpeia e o alvo). Sem os dois, ou com um enxame, não há o que dizer.
    pub fn read_strike(
        &mut self,
        scene: &Scene,
        board: &Board,
        sight: &Sight,
        pair: Option<(usize, usize)>,
    ) {
        let swarm = |i: usize| scene.pieces.get(i).is_none_or(|p| p.swarm.is_some());
        self.pair = pair.filter(|&(a, t)| a != t && !swarm(a) && !swarm(t));
        self.side = self.pair.and_then(|(a, t)| board::side(scene, board, a, t));
        self.high = self
            .pair
            .and_then(|(a, t)| elevation::high(scene, board, a, t));
        self.target = self
            .pair
            .and_then(|(a, t)| strike::target(scene, board, sight, a, t));
        let far = self.with.as_ref().map(|w| w.far);
        if let (Some(Far::Blow(cm) | Far::Effective(cm)), Some((a, t)), Some(target)) =
            (far, self.pair, &mut self.target)
            && let Some(reaches) = strike::within(scene, board, (a, t), cm)
        {
            target.reaches = reaches;
        }
    }

    /// O alcance na régua, com o nome do que se mede: "Arco Curto: dentro da Efetiva (30 m)".
    fn reach_text(&self, scene: &Scene, reaches: bool) -> String {
        let said = strike::reach_word(reaches);
        let Some(with) = &self.with else {
            return said.to_owned();
        };
        let name = &with.name;
        let meters = |cm: i32| format!("{} m", comma(f64::from(cm) / 100.0, 2));
        match with.far {
            Far::Body => {
                let body = self.pair.and_then(|(a, _)| scene.pieces.get(a));
                let body = meters(body.map_or(0, |p| p.reach));
                let but = match name.as_str() {
                    "" => String::new(),
                    name => format!(", sem contar {name}"),
                };
                format!("{said} com o alcance da peça ({body}{but})")
            }
            Far::Blow(cm) => format!("{name}: {said} ({})", meters(cm)),
            Far::Effective(cm) => {
                let side = if reaches { "dentro" } else { "além" };
                format!("{name}: {side} da Efetiva ({})", meters(cm))
            }
            Far::Unknown => match name.as_str() {
                "" => "arma de longe, de alcance não dito".to_owned(),
                name => format!("{name}: de longe, de alcance não dito"),
            },
        }
    }

    /// Lê a área da ferramenta ligada, lançada pela peça escolhida, e põe a forma dela na cena.
    pub fn read_area(&mut self, scene: &mut Scene, board: &Board, sight: &Sight) {
        let caster = scene
            .selected
            .and_then(|i| scene.pieces.get(i))
            .filter(|p| p.swarm.is_none())
            .and_then(|p| Shape::circle(board::point(p.cm)?, p.radius).ok());
        let area = self
            .tool
            .zip(self.at)
            .and_then(|(t, at)| t.area(caster, at));
        self.hits = area
            .map(|a| tick::hits(scene, board, a, scene.selected, sight))
            .unwrap_or_default();
        self.origin = area.map(centelha_grid::area::Area::origin);
        scene.areas = area.map(tick::shape).into_iter().collect();
    }

    /// O setor marcado no anel do alvo.
    pub fn sector(&self) -> Option<(usize, u8)> {
        Some((self.pair?.1, board::side_index(self.side?)))
    }

    /// A faixa de cada peça na área, para o anel.
    pub fn bands(&self, pieces: usize) -> Vec<u8> {
        let mut out = vec![0; pieces];
        for h in &self.hits {
            if let Some(b) = out.get_mut(h.piece) {
                *b = tick::band_index(h.band);
            }
        }
        out
    }

    /// O golpe na régua: "ataque pelo flanco · terreno alto · alcança · cobertura parcial".
    pub fn strike_text(&self, scene: &Scene) -> Option<String> {
        let mut text = board::side_text(self.side?).to_owned();
        if self.high == Some(true) {
            text.push_str(" · terreno alto");
        }
        for (i, who) in self
            .pair
            .map_or([None; 2], |(a, t)| {
                [Some((t, "alvo")), Some((a, "quem golpeia"))]
            })
            .into_iter()
            .flatten()
        {
            if let Some(p) = scene.pieces.get(i).and_then(|p| p.perch) {
                text.push_str(&format!(" · {who} {}", p.note()[0]));
            }
        }
        if let Some(t) = self.target {
            text.push_str(" · ");
            text.push_str(&self.reach_text(scene, t.reaches));
            text.push_str(&strike::cover_text(t));
        }
        Some(text)
    }

    /// A área na régua.
    pub fn area_text(&self, scene: &Scene) -> Option<String> {
        let mut text = tick::area_text(scene, self.tool?, &self.hits, !scene.areas.is_empty());
        if scene.pieces.iter().any(|p| p.swarm.is_some()) {
            text.push_str(NO_SWARM);
        }
        Some(text)
    }

    /// O que a régua diz, e onde: o golpe, no pé do alvo, ou a área, no ponto dela.
    pub fn said(&self, scene: &Scene) -> Option<(Vec3, String)> {
        if let Some(text) = self.strike_text(scene) {
            return Some((scene.pieces.get(self.pair?.1)?.pos, text));
        }
        let at = self.at?;
        Some((scene.foot((at.x(), at.y())), self.area_text(scene)?))
    }

    /// O alcance e a cobertura em JSON, para a P2.
    pub fn target_json(&self, o: &mut String) {
        let Some(t) = self.target else {
            return o.push_str("null");
        };
        o.push_str("{\"alcanca\":");
        json::put(o, t.reaches);
        o.push_str(",\"cobertura\":");
        json::quoted(o, strike::cover_name(t.cover.level));
        o.push_str(",\"milesimos\":");
        json::put(o, t.cover.millis);
        o.push_str(",\"limitrofe\":");
        json::put(o, t.cover.borderline);
        o.push('}');
    }

    /// A área em JSON, para a P2: quem ela pega vai pelo índice na cena, com o milésimo e a faixa.
    pub fn area_json(&self, o: &mut String, scene: &Scene) {
        let (Some(t), Some(text)) = (self.tool, self.area_text(scene)) else {
            return o.push_str("null");
        };
        o.push_str("{\"tipo\":");
        json::quoted(o, t.name());
        o.push_str(",\"desenho\":");
        json::put(o, scene.areas.len());
        o.push_str(",\"origem\":");
        match self.origin {
            None => o.push_str("null"),
            Some(p) => json::pair(o, p.x(), p.y()),
        }
        o.push_str(",\"pega\":[");
        json::list(o, &self.hits, |o, h| {
            o.push('[');
            json::put(o, h.piece);
            o.push(',');
            json::put(o, h.millis);
            o.push(',');
            json::put(o, tick::band_index(h.band));
            o.push(']');
        });
        o.push_str("],\"texto\":");
        json::quoted(o, &text.replace('"', "'"));
        o.push('}');
    }
}
