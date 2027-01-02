//! A visão do motor na tela (tarefas G007 e G009): o `Sight` do `centelha-grid` (CB3) decide quem vê quem e o que
//! cada peça vê do chão.
//!
//! - Com altura (G009): o olho fica no topo da peça (o pé pelo chão do motor mais a altura do corpo, ou a da peça
//!   caída), e quem vê quem sai do `sees_with_height` (os 49 pontos da silhueta). A mureta tapa só o que fica
//!   abaixo do topo dela, a viga só o que passa entre a base e o topo, e o chão tapa o que fica rente embaixo de
//!   uma beira alta. A névoa olha, de cada olho, o chão da célula (`clear_with_height`). Sem chão e sem muro com
//!   altura (a cena de carga), as duas contas dão o mesmo que o `sees` e o `clear` planos.
//!
//! - Só os muros da cena tapam a visão. A beira de plataforma não tapa enquanto não houver altura (CONTRACTS,
//!   `sight`), e a borda do mapa não tapa nada lá dentro; as duas seguem barrando só o caminho.
//! - Quem vê quem: a tabela dos pares sai do `sees` do motor uma vez ao abrir. Depois, quando peças andam, só os
//!   pares de quem andou são refeitos (n − 1 por peça), nunca todos a cada quadro (aviso do CONTRACTS).
//! - Um lado vê uma peça se ela é do lado ou se alguma peça do lado a vê. A régua só conta como barreira quem o
//!   lado de quem anda vê (CB8); no Tick, o motor conta com todas.
//! - A névoa é a do jogador (lado 0): a célula de 25 cm está visível agora se o raio do olho de alguma peça do
//!   lado até o centro dela está livre (`clear`), até [`FOG_RADIUS_CM`]; já vista se esteve visível alguma vez
//!   nesta página; senão, nunca vista. Cada peça guarda as células que vê, e só a que andou refaz as dela.

use centelha_grid::Point;
use centelha_grid::ground::Ground;
use centelha_grid::sight::{Sight, Viewer};
use centelha_grid::stance::Stance;

use crate::board::{Board, point};
use crate::fog;
use crate::scene::{Scene, TOKEN_R_CM};

/// Até onde a névoa olha de cada peça, em cm. A visão entre peças não tem distância máxima (CB3); a névoa tem,
/// pelo custo: um raio por célula de 25 cm dentro do círculo.
pub const FOG_RADIUS_CM: i32 = 1200;

/// Os três estados da névoa, no byte da textura.
pub const NEVER: u8 = 0;
pub const SEEN: u8 = 128;
pub const NOW: u8 = 255;

/// O raio da base no `sees`, em cm: o da peça, no mínimo 1 cm. Com raio 0 o olho encostado na face de um muro
/// fica cego (CONTRACTS, `sight`).
pub const EYE_R_CM: i32 = if TOKEN_R_CM > 1 { TOKEN_R_CM } else { 1 };

#[derive(Debug, Clone)]
pub struct Vision {
    sight: Sight,
    /// O chão do motor (CB10), se a cena tem altura.
    ground: Option<Ground>,
    eyes: Vec<Option<Point>>,
    /// O pé (a altura do chão sob o centro) e a altura de cada peça, em cm.
    feet: Vec<i32>,
    tall: Vec<i32>,
    /// Quanto cada peça voa acima do chão, em cm (G011): o pé é o chão mais isso.
    fly: Vec<i32>,
    sides: Vec<u32>,
    radius: i32,
    /// `pairs[i * n + j]`: as peças `i` e `j` se veem (simétrica).
    pairs: Vec<bool>,
    /// As células da névoa que cada peça do lado 0 vê (vazio para as do outro lado).
    cells: Vec<Vec<u32>>,
    /// As células que o lado 0 já viu alguma vez.
    ever: Vec<bool>,
    /// Quantos `sees` e quantos `clear` a última atualização pediu ao motor (para a medida).
    pub last_sees: u32,
    pub last_clear: u32,
    /// O tamanho da grade da névoa, em células.
    fog_size: (usize, usize),
}

impl Vision {
    /// Monta a visão da cena: todos os pares e a névoa de cada peça do jogador, uma vez.
    pub fn new(scene: &Scene, board: &Board) -> Self {
        let n = scene.pieces.len();
        let ground = board.ground().cloned();
        let mut v = Self {
            sight: board.sight().clone(),
            eyes: scene.pieces.iter().map(|p| point(p.cm)).collect(),
            feet: vec![0; n],
            tall: scene.pieces.iter().map(|p| p.body_height()).collect(),
            fly: scene.pieces.iter().map(|p| p.fly_cm()).collect(),
            ground,
            sides: scene.pieces.iter().map(|p| p.side).collect(),
            radius: EYE_R_CM,
            pairs: vec![false; n * n],
            cells: vec![Vec::new(); n],
            ever: vec![false; fog::size(scene).0 * fog::size(scene).1],
            fog_size: fog::size(scene),
            last_sees: 0,
            last_clear: 0,
        };
        for i in 0..n {
            v.feet[i] = v.foot_of(i);
        }
        v.recompute_all();
        v
    }

    /// A altura do chão do motor no ponto, em cm (0 sem chão).
    fn floor(&self, at: Option<Point>) -> i32 {
        match (&self.ground, at) {
            (Some(g), Some(p)) => g.floor_at(p),
            _ => 0,
        }
    }

    /// O pé da peça `i`, em cm: no chão, o `floor_at`; quem voa conta do chão exato sob o centro (`surface_ceil`,
    /// como o motor), mais o quanto voa (o mesmo de `elevation::viewer`).
    fn foot_of(&self, i: usize) -> i32 {
        let fly = self.fly.get(i).copied().unwrap_or(0);
        match (&self.ground, self.eyes.get(i).copied().flatten()) {
            (Some(g), Some(p)) if fly > 0 => g.surface_ceil(p).saturating_add(fly),
            _ => self.floor(self.eyes.get(i).copied().flatten()),
        }
    }

    /// A peça `i` como a visão a olha (o olho, o pé e a altura).
    pub fn viewer(&self, i: usize) -> Option<Viewer> {
        Some(Viewer {
            pos: self.eyes[i]?,
            radius: self.radius,
            foot: self.feet[i],
            height: self.tall[i],
            stance: Stance::Upright,
        })
    }

    /// A visão mudou (uma porta abriu ou fechou, G015): troca os muros e refaz todos os pares e a névoa, uma vez. O
    /// que o lado 0 já viu fica.
    pub fn set_sight(&mut self, sight: Sight) {
        self.sight = sight;
        self.recompute_all();
    }

    /// Refaz todos os pares e toda a névoa. Só para abrir a página (e para a mutação da medida).
    pub fn recompute_all(&mut self) {
        let n = self.eyes.len();
        self.last_sees = 0;
        self.last_clear = 0;
        for i in 0..n {
            for j in i + 1..n {
                self.pair(i, j);
            }
            self.fog_of(i);
        }
        self.mark_ever();
    }

    /// As peças `moved` andaram: lê as posições novas e refaz só os pares delas (n − 1 cada, sem repetir o par de
    /// duas que andaram) e a névoa delas.
    pub fn moved(&mut self, scene: &Scene, moved: &[usize]) {
        self.last_sees = 0;
        self.last_clear = 0;
        let n = self.eyes.len();
        for &k in moved {
            if let Some(p) = scene.pieces.get(k) {
                self.eyes[k] = point(p.cm);
                self.fly[k] = p.fly_cm();
                self.feet[k] = self.foot_of(k);
                self.tall[k] = p.body_height();
            }
        }
        for (a, &k) in moved.iter().enumerate() {
            if k >= n {
                continue;
            }
            for j in 0..n {
                // o par de duas que andaram é feito uma vez só, pela primeira da lista
                if j == k || moved[..a].contains(&j) {
                    continue;
                }
                self.pair(k, j);
            }
            self.fog_of(k);
        }
        self.mark_ever();
    }

    fn pair(&mut self, i: usize, j: usize) {
        let n = self.eyes.len();
        let seen = match (self.viewer(i), self.viewer(j)) {
            (Some(a), Some(b)) => {
                self.last_sees += 1;
                self.sight.sees_with_height(self.ground.as_ref(), a, b)
            }
            _ => false,
        };
        self.pairs[i * n + j] = seen;
        self.pairs[j * n + i] = seen;
    }

    /// As células que a peça `i` vê, se ela é do jogador.
    fn fog_of(&mut self, i: usize) {
        self.cells[i].clear();
        let Some(eye) = self.eyes[i].filter(|_| self.sides[i] == 0) else {
            return;
        };
        // o olho no topo da peça, com o pé subido ao chão exato, como no `sees_with_height`
        let g = self.ground.as_ref();
        let foot = g.map_or(self.feet[i], |g| self.feet[i].max(g.surface_ceil(eye)));
        let eye_z = foot.saturating_add(self.tall[i]);
        let (w, h) = self.fog_size;
        let step = fog::CELL_CM;
        let (ex, ey) = (eye.x(), eye.y());
        let r = FOG_RADIUS_CM;
        let (i0, i1) = (
            ((ex - r) / step).max(0),
            ((ex + r) / step).min(w as i32 - 1),
        );
        let (j0, j1) = (
            ((ey - r) / step).max(0),
            ((ey + r) / step).min(h as i32 - 1),
        );
        let mut out = Vec::new();
        for j in j0..=j1 {
            for c in i0..=i1 {
                let (x, y) = fog::cell_center(c, j);
                let (dx, dy) = (i64::from(x - ex), i64::from(y - ey));
                if dx * dx + dy * dy > i64::from(r) * i64::from(r) {
                    continue;
                }
                let Some(q) = point((x, y)) else { continue };
                self.last_clear += 1;
                let z = g.map_or(0, |g| g.surface_ceil(q));
                if self.sight.clear_with_height(g, eye, eye_z, q, z) {
                    out.push((j as usize * w + c as usize) as u32);
                }
            }
        }
        self.cells[i] = out;
    }

    fn mark_ever(&mut self) {
        for list in &self.cells {
            for &c in list {
                self.ever[c as usize] = true;
            }
        }
    }

    /// As peças `i` e `j` se veem (CB3).
    pub fn sees(&self, i: usize, j: usize) -> bool {
        let n = self.eyes.len();
        i != j && i < n && j < n && self.pairs[i * n + j]
    }

    /// O lado `side` vê a peça `j`: ela é do lado, ou alguma peça do lado a vê.
    pub fn side_sees(&self, side: u32, j: usize) -> bool {
        self.sides.get(j) == Some(&side)
            || (0..self.eyes.len()).any(|i| self.sides[i] == side && self.sees(i, j))
    }

    /// As peças do lado `side` como a visão as olha (o mesmo olho, pé e altura): os vigias da porta secreta aberta à
    /// vista (G021, `door::Doors::apply`), com o lado 0.
    pub fn viewers(&self, side: u32) -> Vec<Viewer> {
        (0..self.eyes.len())
            .filter(|&i| self.sides.get(i) == Some(&side))
            .filter_map(|i| self.viewer(i))
            .collect()
    }

    /// O que o lado `side` vê de cada peça, na ordem da cena.
    pub fn seen_by(&self, side: u32) -> Vec<bool> {
        (0..self.eyes.len())
            .map(|j| self.side_sees(side, j))
            .collect()
    }

    /// A visão dos muros que tapam, a mesma da área (CB7, `fraction_seen`).
    pub fn sight(&self) -> &Sight {
        &self.sight
    }

    /// A névoa do jogador, um byte por célula: [`NOW`], [`SEEN`] ou [`NEVER`]. A base de cada peça que o jogador
    /// vê fica visível agora, mesmo além de [`FOG_RADIUS_CM`]: o `sees` não tem distância máxima, e a peça vista
    /// não pode ficar numa célula nunca vista.
    pub fn fog(&self) -> Vec<u8> {
        let mut out: Vec<u8> = self
            .ever
            .iter()
            .map(|&e| if e { SEEN } else { NEVER })
            .collect();
        for list in &self.cells {
            for &c in list {
                out[c as usize] = NOW;
            }
        }
        let (w, h) = self.fog_size;
        let step = fog::CELL_CM;
        for j in 0..self.eyes.len() {
            let Some(eye) = self.eyes[j].filter(|_| self.side_sees(0, j)) else {
                continue;
            };
            let (ex, ey) = (eye.x(), eye.y());
            let r = self.radius;
            for cj in ((ey - r) / step).max(0)..=((ey + r) / step).min(h as i32 - 1) {
                for ci in ((ex - r) / step).max(0)..=((ex + r) / step).min(w as i32 - 1) {
                    let (x, y) = fog::cell_center(ci, cj);
                    let (dx, dy) = (i64::from(x - ex), i64::from(y - ey));
                    if dx * dx + dy * dy <= i64::from(r) * i64::from(r) {
                        out[cj as usize * w + ci as usize] = NOW;
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{self, Wall};

    /// Uma cena de duas ou três peças, sem muros, beiras nem lama, com um muro opcional.
    fn bare(n: usize) -> Scene {
        let arts: Vec<scene::Art> = (0..60)
            .map(|i| scene::Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect();
        let mut s = scene::fixed(n, &arts);
        s.walls.clear();
        s.ledges.clear();
        s.difficult.clear();
        s
    }

    fn wall(a: (f32, f32), b: (f32, f32)) -> Wall {
        Wall {
            a,
            b,
            thickness: 0.2,
            height: 2.0,
            base: 0.0,
            hides: true,
            heights_cm: None,
        }
    }

    #[test]
    fn a_wall_hides_and_only_the_movers_pairs_are_redone() {
        let mut s = bare(3);
        s.pieces[0].cm = (500, 1000);
        s.pieces[1].cm = (1500, 1000);
        s.pieces[2].cm = (1000, 400);
        // um muro de 4 m entre a 0 e a 1, que não tapa a 2
        s.walls.push(wall((10.0, 8.0), (10.0, 12.0)));
        let b = Board::new(&s);
        let mut v = Vision::new(&s, &b);
        assert!(!v.sees(0, 1), "o muro tapa");
        assert!(v.sees(0, 2) && v.sees(1, 2));
        assert_eq!(v.last_sees, 3, "abrir faz todos os pares");
        // o lado do jogador (0 e 2) vê a 1 pela 2; o mestre só tem a 1, e o muro tapa a 0 dela
        assert!(v.side_sees(0, 1), "a 2, do jogador, vê a 1");
        assert!(!v.side_sees(1, 0), "a 1 é a única do mestre, e o muro tapa");
        // a 1 dá a volta no muro
        s.pieces[1].cm = (1000, 1500);
        v.moved(&s, &[1]);
        assert_eq!(v.last_sees, 2, "só os n − 1 pares de quem andou");
        assert!(v.sees(0, 1));
        assert!(v.side_sees(1, 0));
    }

    #[test]
    fn the_ruler_only_counts_what_the_movers_side_sees() {
        let mut s = bare(3);
        s.pieces[0].cm = (500, 1000);
        s.pieces[1].cm = (1500, 1000);
        s.pieces[2].cm = (1000, 400);
        s.walls.push(wall((10.0, 8.0), (10.0, 12.0)));
        let mut b = Board::new(&s);
        let v = Vision::new(&s, &b);
        b.set_seen(0, v.seen_by(0));
        b.set_seen(1, v.seen_by(1));
        assert_eq!((s.pieces[0].side, s.pieces[1].side), (0, 1));
        // o mestre (a 1) não vê a 0 atrás do muro: ela não aparece entre o que barra a régua dele (CB8)
        assert_eq!(b.blocker_ids(&s, 1), vec![2]);
        // o jogador vê a 1 pela 2: a 1 barra a 0, e a 2, do lado dela, deixa passar
        assert_eq!(b.blocker_ids(&s, 0), vec![1]);
    }

    #[test]
    fn a_piece_seen_beyond_the_fog_radius_is_lit_now() {
        let mut s = bare(2);
        s.pieces[0].cm = (200, 1000);
        s.pieces[1].cm = (2000, 1000);
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        assert!(v.side_sees(0, 1), "sem muro, o jogador vê a 1 a 18 m");
        assert_eq!(s.pieces[1].side, 1);
        let f = v.fog();
        let (w, _) = fog::size(&s);
        let at = |x_cm: i32, y_cm: i32| {
            f[(y_cm / fog::CELL_CM) as usize * w + (x_cm / fog::CELL_CM) as usize]
        };
        // a 1 fica a 18 m, além dos 12 m da névoa ([`FOG_RADIUS_CM`])
        assert_eq!(at(2000, 1000), NOW, "a célula do centro dela");
        assert_eq!(at(1700, 1000), NEVER, "entre o raio da névoa e ela, nada");
    }

    #[test]
    fn the_fog_stops_at_walls_and_remembers() {
        let mut s = bare(1);
        s.pieces[0].cm = (500, 1000);
        s.walls.push(wall((8.0, 5.0), (8.0, 15.0)));
        let b = Board::new(&s);
        let mut v = Vision::new(&s, &b);
        let f = v.fog();
        let (w, _) = fog::size(&s);
        let at = |f: &[u8], x_cm: i32, y_cm: i32| {
            f[(y_cm / fog::CELL_CM) as usize * w + (x_cm / fog::CELL_CM) as usize]
        };
        assert_eq!(at(&f, 700, 1000), NOW, "antes do muro");
        assert_eq!(at(&f, 900, 1000), NEVER, "atrás do muro");
        assert_eq!(at(&f, 500, 400), NOW, "ao lado, sem muro no meio");
        assert_eq!(at(&f, 2500, 1000), NEVER, "além do alcance da névoa");
        // a peça sai: o que ela via fica como já visto
        s.pieces[0].cm = (2000, 1000);
        v.moved(&s, &[0]);
        let f = v.fog();
        assert_eq!(at(&f, 500, 400), SEEN);
        assert_eq!(at(&f, 2500, 1000), NOW);
    }

    #[test]
    fn two_movers_share_their_pair_once() {
        let s = bare(4);
        let b = Board::new(&s);
        let mut v = Vision::new(&s, &b);
        assert_eq!(v.last_sees, 6);
        v.moved(&s, &[0, 1]);
        assert_eq!(
            v.last_sees,
            3 + 2,
            "3 pares da primeira, 2 da segunda (sem repetir o par das duas)"
        );
    }

    /// A medida no nativo: `cargo test --release -p centelha-grid-view vision::tests::cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "medida, não prova"]
    fn cost() {
        for n in [30, 60] {
            let arts: Vec<scene::Art> = (0..60)
                .map(|i| scene::Art {
                    name: format!("c{i}"),
                    width: 600,
                    height: 400,
                })
                .collect();
            let s = scene::fixed(n, &arts);
            let b = Board::new(&s);
            let t = std::time::Instant::now();
            let mut v = Vision::new(&s, &b);
            let open = t.elapsed();
            let (sees, clear) = (v.last_sees, v.last_clear);
            let t = std::time::Instant::now();
            let moved: Vec<usize> = (0..n).step_by(2).collect();
            v.moved(&s, &moved);
            let tick = t.elapsed();
            println!(
                "{n} peças: abrir {open:?} ({sees} pares, {clear} raios); metade anda {tick:?} ({} pares, {} raios)",
                v.last_sees, v.last_clear
            );
        }
    }

    /// A névoa com altura (G009): de cima do palco, a peça 12 não vê o chão rente embaixo da beira, mas vê o chão
    /// mais longe e o do próprio palco.
    #[test]
    fn the_stage_hides_the_ground_right_below_it() {
        let arts: Vec<scene::Art> = (0..16)
            .map(|i| scene::Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect();
        let s = crate::sala::scene(&arts).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        let w = v.fog_size.0;
        let cell =
            |x: i32, y: i32| ((y / fog::CELL_CM) as usize * w + (x / fog::CELL_CM) as usize) as u32;
        let sees = |x, y| v.cells[12].contains(&cell(x, y));
        assert!(!sees(1587, 1287), "rente à beira do palco");
        assert!(sees(1112, 1287), "longe da beira");
        assert!(sees(1800, 1300), "em cima do palco");
    }
}
