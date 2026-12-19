//! O estado do editor: o mapa do motor e a pilha de desfazer por instantâneos (passo 4 da S4).
//!
//! Cada mudança parte das `Parts` do mapa de agora, muda o que precisa e volta pelo `Map::from_parts`: o que o
//! editor guarda é sempre um mapa que o motor aceita, e a gravação é o `Map::to_json` dele. Desfazer guarda o
//! mapa de antes num `Rc` (o mapa inteiro, um instantâneo), até `UNDO_STEPS` passos.

use std::collections::VecDeque;
use std::rc::Rc;

use centelha_grid::GridError;
use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{MAX_VERTICES, Map, OpeningPart, Parts, RegionKind, RegionPart, WallPart};
use centelha_grid::path::Wall;

use crate::compile::region_ok;
use crate::cut::{Cut, CutError, cut};
use crate::geom::ip;

/// Quantos passos o desfazer guarda.
pub const UNDO_STEPS: usize = 100;

/// Por que a mudança não entrou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// O motor recusou o mapa que sairia.
    Engine(GridError),
    /// O corte da porta não serviu.
    Cut(CutError),
    /// A região é pequena, fina ou tem vértices demais (veja `compile::region_ok`).
    BadRegion,
    /// O muro ficaria de comprimento zero, ou um ponto ficou fora do mapa.
    BadWall,
}

/// O editor.
#[derive(Debug, Clone)]
pub struct Editor {
    map: Rc<Map>,
    undo: VecDeque<Rc<Map>>,
    redo: Vec<Rc<Map>>,
    dirty: bool,
}

impl Editor {
    /// Abre um mapa.
    pub fn new(map: Map) -> Self {
        Self {
            map: Rc::new(map),
            undo: VecDeque::new(),
            redo: Vec::new(),
            dirty: false,
        }
    }

    /// Um mapa em branco, do tamanho dado em cm.
    pub fn blank(name: &str, width: i32, height: i32) -> Result<Self, EditError> {
        let parts = Parts {
            name: name.to_string(),
            source: "Centelha".to_string(),
            license: "a do autor".to_string(),
            width,
            height,
            regions: Vec::new(),
            walls: Vec::new(),
            edges: Vec::new(),
        };
        Map::from_parts(parts)
            .map(Self::new)
            .map_err(EditError::Engine)
    }

    /// O mapa de agora.
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// Quantos passos há para desfazer e para refazer.
    pub fn steps(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Se mudou desde a última vez que alguém perguntou (o rascunho a cada 5 s).
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Troca o mapa inteiro (abrir arquivo, importar UVTT), como um passo que se desfaz.
    pub fn replace(&mut self, map: Map) {
        self.push(map);
    }

    fn push(&mut self, map: Map) {
        let before = std::mem::replace(&mut self.map, Rc::new(map));
        self.undo.push_back(before);
        if self.undo.len() > UNDO_STEPS {
            self.undo.pop_front();
        }
        self.redo.clear();
        self.dirty = true;
    }

    /// Aplica uma mudança nas partes; se o motor aceitar o resultado, vira um passo.
    pub fn apply<T>(
        &mut self,
        change: impl FnOnce(&mut Parts) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let mut parts = self.map.parts();
        let out = change(&mut parts)?;
        let map = Map::from_parts(parts).map_err(EditError::Engine)?;
        self.push(map);
        Ok(out)
    }

    /// O `mapa.json` para gravar: o do motor, sem nada a mais.
    pub fn save(&self) -> String {
        self.map.to_json()
    }

    /// A versão dos jogadores, para gravar ao lado.
    pub fn save_players(&self) -> String {
        self.map.players_json()
    }

    /// Desfaz o último passo.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop_back() else {
            return false;
        };
        let now = std::mem::replace(&mut self.map, before);
        self.redo.push(now);
        self.dirty = true;
        true
    }

    /// Refaz o último passo desfeito.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let now = std::mem::replace(&mut self.map, next);
        self.undo.push_back(now);
        self.dirty = true;
        true
    }

    /// Acrescenta uma região (no fim da lista: fica por cima das outras do mesmo tipo).
    pub fn add_region(
        &mut self,
        kind: RegionKind,
        points: &[(i32, i32)],
        slope: Option<Slope>,
    ) -> Result<usize, EditError> {
        let pts: Vec<Point> = points
            .iter()
            .map(|&(x, y)| Point::new(x, y))
            .collect::<Result<_, _>>()
            .map_err(|_| EditError::BadRegion)?;
        let contour: Vec<_> = pts.iter().map(|&p| ip(p)).collect();
        if pts.len() > MAX_VERTICES || !region_ok(&contour) {
            return Err(EditError::BadRegion);
        }
        self.apply(|parts| {
            parts.regions.push(RegionPart {
                kind,
                points: pts,
                slope: if kind == RegionKind::Floor {
                    slope
                } else {
                    None
                },
            });
            Ok(parts.regions.len() - 1)
        })
    }

    /// Acrescenta um muro encadeado: um trecho entre cada par de pontos seguidos. Devolve o índice do primeiro.
    pub fn add_walls(
        &mut self,
        points: &[(i32, i32)],
        thickness: i32,
        hides: bool,
    ) -> Result<usize, EditError> {
        let mut walls = Vec::new();
        for pair in points.windows(2) {
            let (Ok(a), Ok(b)) = (
                Point::new(pair[0].0, pair[0].1),
                Point::new(pair[1].0, pair[1].1),
            ) else {
                return Err(EditError::BadWall);
            };
            if a == b {
                continue;
            }
            let wall = Wall::new(a, b, thickness).map_err(|_| EditError::BadWall)?;
            walls.push(WallPart {
                wall,
                hides,
                opening: None,
            });
        }
        if walls.is_empty() {
            return Err(EditError::BadWall);
        }
        self.apply(|parts| {
            let first = parts.walls.len();
            parts.walls.extend(walls);
            Ok(first)
        })
    }

    /// Corta porta ou janela no muro `wall` (veja `cut`).
    pub fn cut(
        &mut self,
        wall: usize,
        from: (i32, i32),
        to: (i32, i32),
        opening: OpeningPart,
    ) -> Result<Cut, EditError> {
        self.apply(|parts| cut(parts, wall, from, to, opening).map_err(EditError::Cut))
    }

    /// O muro comum (não abertura) mais perto de `p`, se o eixo dele passa a até `max` cm.
    pub fn nearest_wall(&self, p: (i32, i32), max: i32) -> Option<usize> {
        let openings: Vec<usize> = self.map.openings().iter().map(|o| o.wall()).collect();
        self.map
            .walls()
            .iter()
            .enumerate()
            .filter(|(i, _)| !openings.contains(i))
            .map(|(i, w)| {
                let (n, d) = crate::geom::dist2_to_segment(
                    i_overlay::i_float::int::point::IntPoint::new(p.0, p.1),
                    ip(w.a()),
                    ip(w.b()),
                );
                (i, n, d)
            })
            .filter(|&(_, n, d)| n <= i128::from(max) * i128::from(max) * d)
            .min_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)))
            .map(|(i, _, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::map::{DoorState, Opener, OpeningKind};

    use super::*;

    fn editor() -> Editor {
        Editor::blank("Teste", 2000, 1500).expect("mapa em branco")
    }

    #[test]
    fn undo_keeps_a_hundred_steps() {
        let mut e = editor();
        for k in 0..150 {
            e.add_walls(&[(100, 100 + k * 5), (900, 100 + k * 5)], 10, true)
                .expect("muro");
        }
        assert_eq!(e.map().walls().len(), 150);
        assert_eq!(e.steps(), (100, 0));
        let mut n = 0;
        while e.undo() {
            n += 1;
        }
        assert_eq!(n, 100);
        assert_eq!(e.map().walls().len(), 50);
        assert!(e.redo());
        assert_eq!(e.map().walls().len(), 51);
        // um passo novo apaga o que havia para refazer
        e.add_walls(&[(0, 0), (10, 10)], 10, true).expect("muro");
        assert_eq!(e.steps().1, 0);
    }

    #[test]
    fn what_the_engine_refuses_does_not_enter() {
        let mut e = editor();
        assert!(matches!(
            e.add_walls(&[(100, 100), (3000, 100)], 10, true),
            Err(EditError::Engine(_))
        ));
        assert_eq!(e.steps(), (0, 0));
        // a tira fina não entra
        assert_eq!(
            e.add_region(RegionKind::Floor, &[(0, 0), (1000, 0), (1000, 1)], None),
            Err(EditError::BadRegion)
        );
    }

    #[test]
    fn a_door_is_cut_on_the_nearest_wall_and_saved_and_read_back() {
        let mut e = editor();
        e.add_walls(&[(100, 500), (1900, 500)], 20, true)
            .expect("muro");
        e.add_region(
            RegionKind::Floor,
            &[(100, 100), (900, 100), (900, 400), (100, 400)],
            Some(Slope::Flat(50)),
        )
        .expect("piso");
        let wall = e.nearest_wall((800, 507), 10).expect("perto");
        let door = OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Closed,
            secret: false,
            opener: Opener::Everyone,
        };
        let c = e.cut(wall, (700, 500), (900, 500), door).expect("corte");
        assert_eq!(c.opening, 1);
        // ida e volta: o que o editor grava o motor lê igual
        let json = e.save();
        assert_eq!(Map::from_json(&json).as_ref(), Ok(e.map()));
        assert_eq!(
            e.map().players_json(),
            Map::from_json(&json).expect("lê").players_json()
        );
        assert_eq!(
            e.nearest_wall((800, 500), 10),
            None,
            "a porta não é muro comum"
        );
    }
}
