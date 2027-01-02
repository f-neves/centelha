//! O clique na parede e no teto, nas duas telas do combate ([`crate::climb`]): o lugar que o clique aponta, a busca, que sai um quadro
//! depois do aviso de que se procura, e o caminho que espera o segundo clique.
//!
//! A peça que não escala, e a que está fora da luta, não passa por aqui: tudo responde "nada", e o clique é o de sempre.

use centelha_grid::board::Board;
use centelha_grid::board::seek::{Goal, tiles};
use centelha_grid::door::Doors;
use centelha_grid::map::Map;
use centelha_grid::way::Tiles;

use super::stage::{At, Stage};
use crate::climb::{self, AGAIN, Answer, Plan, Who};
use crate::pick::{Hit, pick_wall, wall_at};

/// O tabuleiro e o mapa do motor, de quem olha.
pub(super) type Ground<'a> = (&'a Board, &'a Map);

/// Onde o próximo clique escolhe o lugar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Up {
    Wall,
    Ceiling,
}

/// A busca que se pediu.
struct Hunt {
    piece: u32,
    goal: Goal,
    /// O aviso já se desenhou: a busca pode travar a página.
    told: bool,
}

/// A grade da busca, e de que mapa, com os objetos no lugar, e portas ela é.
struct Grid {
    map: Map,
    doors: Doors,
    tiles: Tiles,
}

#[derive(Default)]
pub(super) struct Climb {
    mode: Option<(u32, Up)>,
    hunt: Option<Hunt>,
    plan: Option<Plan>,
    grid: Option<Box<Grid>>,
    /// O que cada muro subia antes de se escolher um lugar na parede.
    low: Option<Vec<f32>>,
}

impl Stage {
    /// A peça escolhida, se pode ir pela parede.
    pub(super) fn climber(&self, (board, map): Ground<'_>) -> Option<Who> {
        climb::who(board, map, self.selected_id()?)
    }

    /// O botão que está ligado.
    pub(super) fn up(&self) -> Option<Up> {
        self.climb.mode.map(|m| m.1)
    }

    /// Liga ou desliga um dos botões. Os muros sobem só com o da parede.
    pub(super) fn set_up(&mut self, who: Option<Who>, up: Option<Up>, map: &Map) {
        let mode = who.map(|w| w.piece).zip(up);
        if mode.is_some() {
            self.set_tracing(false);
            self.set_jumping(false);
            self.way().clear();
        }
        self.climb.mode = mode;
        self.forget_climb();
        self.raise(map);
    }

    /// Os muros sobem ou descem conforme o botão. A cena nova chega com os de sempre.
    pub(super) fn raise(&mut self, map: &Map) {
        let high = self.up() == Some(Up::Wall);
        if high == self.climb.low.is_some() {
            return;
        }
        match self.climb.low.take() {
            Some(low) => self.scene.raised = low,
            None => {
                let raised = climb::raised(&self.scene, map);
                self.climb.low = Some(std::mem::replace(&mut self.scene.raised, raised));
            }
        }
        self.dirty_walls = true;
        self.request();
    }

    /// A cena é outra: o caminho achado já não vale, e os muros são os dela.
    pub(super) fn new_scene(&mut self) {
        self.climb.low = None;
        self.forget_climb();
    }

    /// Larga a busca e o caminho achado. Diz se havia.
    pub(super) fn forget_climb(&mut self) -> bool {
        let had = self.climb.hunt.take().is_some() | self.climb.plan.take().is_some();
        self.route_dirty = true;
        self.request();
        had
    }

    /// O Esc: larga o caminho achado ou, sem ele, desliga o botão. Diz se havia o que largar.
    pub(super) fn leave_climb(&mut self, map: &Map) -> bool {
        if self.forget_climb() {
            return true;
        }
        let on = self.up().is_some();
        if on {
            self.set_up(None, None, map);
        }
        on
    }

    /// O caminho achado, à espera, se é da peça escolhida.
    pub(super) fn plan(&self) -> Option<&Plan> {
        let id = self.selected_id()?;
        self.climb.plan.as_ref().filter(|p| p.piece == id)
    }

    /// A peça que pode ir pela parede agora: outra, ou nenhuma, desliga o botão e larga o caminho achado.
    pub(super) fn allow_climb(&mut self, who: Option<Who>, map: &Map) {
        let id = who.map(|w| w.piece);
        let not = |piece: u32| Some(piece) != id;
        if self.climb.mode.is_some_and(|m| not(m.0)) {
            self.set_up(None, None, map);
        }
        let hunt = self.climb.hunt.as_ref().map(|h| h.piece);
        let plan = self.climb.plan.as_ref().map(|p| p.piece);
        if hunt.is_some_and(not) || plan.is_some_and(not) {
            self.forget_climb();
        }
    }

    /// O que está sob o ponteiro com um dos botões ligado: a parede, também acima do desenho de sempre, ou o chão debaixo do teto.
    pub(super) fn upward(&self, at: At) -> Option<Hit> {
        match self.up()? {
            Up::Ceiling => self.traced_at(at),
            Up::Wall => pick_wall(&self.scene, &self.ray(at)?, self.cam.sight())
                .map(|h| h.0)
                .or_else(|| self.pick_at(at, false)),
        }
    }

    /// O lugar que o clique em `hit` pede à peça que escala. Nada, se ele é de outra coisa: a peça, a porta, o objeto, ou o chão a pé
    /// com o "Traçar caminho" ou o salto.
    pub(super) fn aim_climb(&self, ground: Ground<'_>, hit: Hit, at: Option<At>) -> Option<Goal> {
        self.climber(ground)?;
        if self.passing() || self.jumping() {
            return None;
        }
        match hit {
            Hit::Floor { x_cm, z_cm, .. } => {
                let p = crate::board::point((x_cm, z_cm))?;
                Some(if self.up() == Some(Up::Ceiling) {
                    Goal::Ceiling(p)
                } else {
                    Goal::Floor(p)
                })
            }
            Hit::Wall(w) => {
                let ray = self.ray(at?)?;
                let far = match self.up() {
                    Some(Up::Wall) => wall_at(&self.scene, &ray, w),
                    _ => crate::pick::ray_wall(&ray, &self.scene.drawn_wall(w)?),
                };
                climb::on_wall(ground.1, w, ray.at(far?))
            }
            Hit::Piece(_) | Hit::Thing(_) => None,
        }
    }

    /// O clique em `goal`: o segundo no mesmo lugar devolve o caminho, para a ordem sair; os outros pedem a busca.
    pub(super) fn click_climb(&mut self, piece: u32, goal: Goal) -> Option<Plan> {
        if self.plan().is_some_and(|p| climb::same(p.goal, goal)) {
            return self.climb.plan.take();
        }
        self.forget_climb();
        self.climb.hunt = Some(Hunt {
            piece,
            goal,
            told: false,
        });
        None
    }

    /// O caminho achado, para a ordem sair pelo botão.
    pub(super) fn take_plan(&mut self) -> Option<Plan> {
        self.plan()?;
        self.climb.plan.take()
    }

    /// O quadro acabou: se ele disse que se procura, o seguinte procura.
    pub(super) fn told_hunt(&mut self) {
        if let Some(h) = &mut self.climb.hunt {
            h.told = true;
            self.request();
        }
    }

    /// Faz a busca pedida, depois de o aviso aparecer: o lugar e a resposta.
    pub(super) fn hunt(&mut self, (board, map): Ground<'_>) -> Option<(Goal, Answer)> {
        if !self.climb.hunt.as_ref()?.told {
            return None;
        }
        let Hunt { piece, goal, .. } = self.climb.hunt.take()?;
        self.route_dirty = true;
        let mover = self
            .index_of(piece)
            .filter(|&i| self.scene.selected == Some(i))?;
        let (doors, full) = (board.doors(), board.objects().furnish(map));
        let old = self.climb.grid.take();
        let old = old.filter(|g| (&g.map, &g.doors) == (&*full, doors));
        let grid = old.unwrap_or_else(|| {
            Box::new(Grid {
                map: full.into_owned(),
                doors: doors.clone(),
                tiles: tiles(board, map),
            })
        });
        let tokens = self.board.tokens(&self.scene, mover);
        let answer = climb::search(board, map, (&grid.tiles, &tokens), piece, goal);
        self.climb.grid = Some(grid);
        Some((goal, answer))
    }

    /// Guarda o caminho achado, e o que se diz dele.
    pub(super) fn keep_plan(&mut self, plan: Plan) -> String {
        let text = format!("{}. {AGAIN}", plan.text);
        self.climb.plan = Some(plan);
        text
    }

    /// A prévia de quem escala, no lugar da de sempre: a busca, o caminho achado, ou o lugar sob o ponteiro quando o clique não é o do
    /// chão a pé.
    pub(super) fn climb_preview(&mut self, ground: Ground<'_>) -> Option<(String, bool)> {
        if let Some(h) = &self.climb.hunt {
            return self
                .is_chosen(h.piece)
                .then(|| (climb::SEEKING.to_owned(), true));
        }
        if let Some(p) = self.plan() {
            return Some((p.text.clone(), true));
        }
        let who = self.climber(ground)?;
        let hit = match (self.goal, self.wall) {
            (Some(g), _) if who.up || self.up().is_some() => Hit::Floor {
                x_cm: g.x(),
                z_cm: g.y(),
                y: 0.0,
            },
            (None, Some(w)) => Hit::Wall(w),
            _ => return None,
        };
        let goal = self.aim_climb(ground, hit, self.last)?;
        Some(climb::hint(ground.1, goal))
    }

    fn is_chosen(&self, piece: u32) -> bool {
        self.selected_id() == Some(piece)
    }

    /// A linha do caminho achado no lugar da do chão, e onde fica o que se diz dela.
    pub(super) fn climb_line(&self, map: &Map) -> Option<Vec<climb::Bend>> {
        if let Some(h) = self.climb.hunt.as_ref().filter(|h| self.is_chosen(h.piece)) {
            let at = climb::spot(map, h.goal)?;
            return Some(vec![climb::Bend {
                at,
                out: at,
                walked: 0.0,
            }]);
        }
        self.plan().map(|p| p.line.clone())
    }

    /// O estado do clique na parede, para a P2.
    pub(super) fn climb_json(&self) -> String {
        let mode = match self.up() {
            None => "null",
            Some(Up::Wall) => "\"parede\"",
            Some(Up::Ceiling) => "\"teto\"",
        };
        let plan = self.plan().map_or_else(
            || "null".to_owned(),
            |p| crate::combat::json_quoted(&p.text),
        );
        format!(
            "{{\"modo\":{mode},\"procurando\":{},\"plano\":{plan}}}",
            self.climb.hunt.is_some()
        )
    }
}
