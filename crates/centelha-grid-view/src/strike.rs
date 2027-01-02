//! O alvo na tela (tarefa G013; CB4 e CB11, R79 e R80): com uma peça escolhida e o ponteiro sobre outra, a régua
//! diz se o corpo a corpo alcança e qual a cobertura do alvo. As contas são do motor: `reaches` (o alcance em 3D,
//! de borda a borda) e `Sight::cover_with_bystanders` (os muros, o chão e as outras peças no caminho). Daqui sai só
//! a cena como o motor a lê e o texto.
//!
//! O custo: a cobertura olha o corpo do alvo em fatias contra os muros e as peças perto do caminho. Ela roda só por
//! consulta (troca da escolhida, do alvo ou da posição depois do Tick), nunca para todos os pares a cada quadro.

use centelha_grid::elevation::reaches;
use centelha_grid::sight::{Bystander, CoverLevel, CoverReading, Sight, Viewer};

use crate::board::Board;
use crate::elevation::viewer;
use crate::scene::Scene;

/// O que a régua mostra sobre o alvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// O corpo a corpo da escolhida alcança o alvo, com o alcance da peça.
    pub reaches: bool,
    /// A cobertura do alvo vista da escolhida, com as outras peças no caminho.
    pub cover: CoverReading,
}

/// O alcance e a cobertura da peça `a` contra a peça `t`, pelo motor; nada se uma das duas não existe ou se o
/// motor recusa a medida (raio ou alcance fora da faixa).
///
/// Os `Viewer` saem uma vez por peça, e quem ataca e o alvo ficam fora da lista das peças no caminho pelo índice
/// (não pela igualdade do `Viewer`: duas peças no mesmo lugar e do mesmo corpo seriam iguais). O enxame
/// também fica fora: o motor ainda não diz se ele cobre alguém.
pub fn target(scene: &Scene, board: &Board, sight: &Sight, a: usize, t: usize) -> Option<Target> {
    if a == t {
        return None;
    }
    let attacker = viewer(scene, board, a)?;
    let aim = viewer(scene, board, t)?;
    let reach = scene.pieces.get(a)?.reach;
    let reaches = reaches(board.ground(), attacker, aim, reach).ok()?;
    let bystanders: Vec<Bystander> = scene
        .pieces
        .iter()
        .enumerate()
        .filter(|&(i, p)| i != a && i != t && p.swarm.is_none())
        .filter_map(|(i, p)| {
            Some(Bystander {
                body: viewer(scene, board, i)?,
                prone: !p.standing,
            })
        })
        .collect();
    Some(Target {
        reaches,
        cover: sight.cover_with_bystanders(board.ground(), attacker, aim, &bystanders),
    })
}

/// A medida sem a lista das peças: só os muros e o chão (para comparar nos testes).
pub fn wall_cover(
    scene: &Scene,
    board: &Board,
    sight: &Sight,
    a: usize,
    t: usize,
) -> Option<CoverReading> {
    let (attacker, aim): (Viewer, Viewer) = (viewer(scene, board, a)?, viewer(scene, board, t)?);
    Some(sight.cover(board.ground(), attacker, aim))
}

/// A peça `a` chega à `t` com `reach` cm, de borda a borda. Nada, se uma das duas não existe ou o motor recusa a medida.
pub fn within(scene: &Scene, board: &Board, (a, t): (usize, usize), reach: i32) -> Option<bool> {
    let (from, to) = (viewer(scene, board, a)?, viewer(scene, board, t)?);
    reaches(board.ground(), from, to, reach).ok()
}

/// O texto do alvo na régua: " · alcança · cobertura parcial (limítrofe)".
pub fn target_text(t: Target) -> String {
    format!(" · {}{}", reach_word(t.reaches), cover_text(t))
}

pub const fn reach_word(reaches: bool) -> &'static str {
    if reaches { "alcança" } else { "não alcança" }
}

/// A cobertura do alvo na régua: " · cobertura parcial (limítrofe)".
pub fn cover_text(t: Target) -> String {
    let cover = match t.cover.level {
        CoverLevel::Open => "sem cobertura",
        CoverLevel::Partial => "cobertura parcial",
        CoverLevel::Heavy => "cobertura pesada",
        CoverLevel::Total => "cobertura total",
    };
    let edge = if t.cover.borderline {
        " (limítrofe)"
    } else {
        ""
    };
    format!(" · {cover}{edge}")
}

/// O nome do nível no estado da página.
pub fn cover_name(l: CoverLevel) -> &'static str {
    match l {
        CoverLevel::Open => "nenhuma",
        CoverLevel::Partial => "parcial",
        CoverLevel::Heavy => "pesada",
        CoverLevel::Total => "total",
    }
}
