//! De onde o jogador vê o combate ao abrir (tarefa 145, fatia 4): do lado do grupo, com as peças dele no centro, e de uma
//! altura em que nenhuma parede as tampa. Depois disso a câmera é dele.

use core::f32::consts::FRAC_PI_4;

use super::Seat;
use crate::camera::{Camera, radians};
use crate::math::{Vec3, atan2};
use crate::pick::{Hit, pick};
use crate::scene::Scene;

/// As inclinações, da mais deitada à mais de cima, em graus.
const PITCHES: [f32; 3] = [50.0, 60.0, 70.0];
/// Os giros a partir do lado do grupo, em oitavos de volta: os mais perto dele primeiro.
const TURNS: [f32; 8] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0];
/// Até onde da borda da tela uma peça ainda conta como à vista.
const EDGE: f32 = 0.9;

/// O raio da câmera ao meio da peça `i` chega nela, dentro da tela e sem nada na frente.
fn in_sight(cam: &Camera, scene: &Scene, i: usize) -> bool {
    let Some(p) = scene.pieces.get(i) else {
        return false;
    };
    let middle = p.pos + Vec3::new(0.0, p.height * 0.5, 0.0);
    cam.project(middle)
        .filter(|(x, y)| x.abs() < EDGE && y.abs() < EDGE)
        .and_then(|(x, y)| cam.ray(x, y))
        .and_then(|ray| pick(scene, &ray, cam.right()))
        == Some(Hit::Piece(i))
}

impl Seat {
    /// A câmera inicial da cena (`ids`, o número de cada peça dela). Entre as que mostram mais peças de quem olha, e
    /// depois mais do grupo, fica a primeira: a mais perto do lado do grupo e a mais deitada. Sem peça do grupo, a de
    /// sempre.
    pub fn first_look(&self, scene: &Scene, ids: &[u32], aspect: f32) -> Camera {
        let mut cam = Camera::new(scene.width, scene.height, aspect);
        let group: Vec<(usize, bool)> = ids
            .iter()
            .enumerate()
            .filter(|&(_, &id)| self.piece(id).is_some_and(|p| Self::owner(p).is_some()))
            .map(|(i, &id)| (i, self.is_mine(id)))
            .collect();
        // o meio das peças de quem olha; sem nenhuma, o das do grupo
        let mine = group.iter().any(|&(_, own)| own);
        let at: Vec<Vec3> = group
            .iter()
            .filter(|&&(_, own)| own || !mine)
            .filter_map(|&(i, _)| Some(scene.pieces.get(i)?.pos))
            .collect();
        if at.is_empty() {
            return cam;
        }
        let share = 1.0 / at.len() as f32;
        let middle = at
            .iter()
            .fold(Vec3::new(0.0, 0.0, 0.0), |sum, &p| sum + p * share);
        let (dx, dz) = (middle.x - cam.target.x, middle.z - cam.target.z);
        let side = if dx == 0.0 && dz == 0.0 {
            cam.yaw
        } else {
            atan2(dx, dz)
        };
        let mut best = None;
        for pitch in PITCHES {
            for turn in TURNS {
                cam.restore(
                    middle.x,
                    middle.z,
                    side + turn * FRAC_PI_4,
                    radians(pitch),
                    cam.distance,
                );
                let seen = |own: bool| {
                    group
                        .iter()
                        .filter(|&&(i, o)| o == own && in_sight(&cam, scene, i))
                        .count()
                };
                let score = (seen(true), seen(false));
                if best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, cam));
                }
            }
        }
        best.map_or(cam, |(_, c)| c)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{map, view};
    use super::*;

    /// Em cada passo da partida das fixtures, para cada jogador, as peças dele aparecem ao abrir; e as do grupo também,
    /// quando dá.
    #[test]
    fn the_first_look_shows_the_pieces_of_who_looks() {
        let (mut hidden_before, mut group_hidden) = (0, 0);
        for n in 2..=47 {
            let (v, h) = view(&format!("{n:02}"));
            for me in [Some(7), Some(8), None] {
                let s = Seat::open(&v, &h, &map("47"), me, Vec::new()).unwrap();
                let (scene, ids) = s.scene(&[]);
                let old = Camera::new(scene.width, scene.height, 1.6);
                for aspect in [0.8, 1.16, 1.6] {
                    let cam = s.first_look(&scene, &ids, aspect);
                    for (i, &id) in ids.iter().enumerate() {
                        let group = s.piece(id).is_some_and(|p| Seat::owner(p).is_some());
                        let sees = in_sight(&cam, &scene, i);
                        assert!(
                            sees || !s.is_mine(id),
                            "passo {n}, jogador {me:?}, peça {id}"
                        );
                        group_hidden += usize::from(group && !sees);
                        hidden_before += usize::from(group && !in_sight(&old, &scene, i));
                    }
                }
            }
        }
        // a câmera de antes tampava peças do grupo; esta, nenhuma
        assert!(hidden_before > 0);
        assert_eq!(group_hidden, 0);
    }

    /// Uma peça do grupo na frente da outra, vista do lado do grupo: a câmera gira até mostrar as duas.
    #[test]
    fn the_look_turns_until_nothing_hides_the_group() {
        let (v, h) = view("05");
        let mut s = Seat::open(&v, &h, &map("47"), Some(7), Vec::new()).unwrap();
        let own: Vec<usize> = (0..s.view.pieces.len())
            .filter(|&i| s.view.pieces[i].own.is_some())
            .collect();
        let at = |x, y| centelha_grid::Point::new(x, y).unwrap();
        // as duas na diagonal que vai do centro do mapa ao canto do grupo
        s.view.pieces[own[0]].pos = at(250, 250);
        s.view.pieces[own[1]].pos = at(215, 215);
        let s = {
            let (view, map) = (s.view.clone(), s.map.clone());
            s.see(view, map);
            s
        };
        let (scene, ids) = s.scene(&[]);
        let all = |cam: &Camera| {
            let sees = |id| in_sight(cam, &scene, ids.iter().position(|&n| n == id).unwrap());
            own.iter()
                .filter(|&&i| sees(s.view.pieces[i].piece))
                .count()
        };
        let cam = s.first_look(&scene, &ids, 1.16);
        assert_eq!(all(&cam), 2);
        // do lado do grupo, sem girar, uma tampa a outra
        let mut straight = cam;
        straight.restore(
            cam.target.x,
            cam.target.z,
            atan2(-1.0, -1.0),
            radians(50.0),
            cam.distance,
        );
        assert_eq!(all(&straight), 1);
    }

    #[test]
    fn without_a_piece_of_the_group_the_look_is_the_usual() {
        let (v, h) = view("00");
        let s = Seat::open(&v, &h, &map("47"), Some(7), Vec::new()).unwrap();
        let (scene, ids) = s.scene(&[]);
        let usual = Camera::new(scene.width, scene.height, 1.6);
        assert_eq!(s.first_look(&scene, &ids, 1.6), usual);
        assert!(!in_sight(&usual, &scene, 0));
    }
}
