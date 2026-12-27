//! Os nomes nas peças: o nome curto que fica sempre à vista, o número que separa os iguais e o lugar de cada um na tela.

use crate::orders::Area;

/// Quantas letras de um nome cabem em cima da peça.
pub const TAG_LETTERS: usize = 14;
/// O espaço entre dois nomes empilhados, em pixels.
const GAP: f64 = 2.0;

/// O número de cada peça entre as que esta tela já mostrou com o mesmo nome. Quem ganhou um número fica com ele enquanto a
/// tela viver, mesmo que as outras saiam da vista: assim ele nunca passa para outra peça, e nunca fala de uma que a tela
/// não mostrou.
#[derive(Debug, Clone, Default)]
pub struct Tags(Vec<Given>);

#[derive(Debug, Clone)]
struct Given {
    id: u32,
    name: String,
    n: u32,
}

impl Tags {
    /// As peças à mostra agora, com o nome curto de cada uma. A que mudou de nome perde o número que tinha.
    pub fn meet(&mut self, seen: &[(u32, String)]) {
        self.0
            .retain(|g| seen.iter().all(|(id, name)| *id != g.id || *name == g.name));
        for (id, name) in seen {
            if self.0.iter().any(|g| g.id == *id) {
                continue;
            }
            let same = self.0.iter().filter(|g| g.name == *name);
            let mut n = same.map(|g| g.n).max().unwrap_or(0) + 1;
            // "Capanga 2" pode ser o nome que o Mestre escreveu em outra
            while seen
                .iter()
                .any(|(_, other)| *other == format!("{name} {n}"))
            {
                n += 1;
            }
            self.0.push(Given {
                id: *id,
                name: name.clone(),
                n,
            });
        }
    }

    /// " 2", ou nada para a peça de nome único.
    pub fn suffix(&self, id: u32) -> String {
        let Some(g) = self.0.iter().find(|g| g.id == id) else {
            return String::new();
        };
        if g.n > 1 || self.0.iter().any(|o| o.id != id && o.name == g.name) {
            format!(" {}", g.n)
        } else {
            String::new()
        }
    }
}

/// Um nome que quer lugar na tela, em pixels do canvas.
#[derive(Debug, Clone, Copy)]
pub struct Want {
    /// O ponto logo acima da peça: o meio do lado de baixo do nome.
    pub at: (f64, f64),
    /// A altura do pé da peça na tela.
    pub foot: f64,
    pub size: (f64, f64),
}

/// O lugar de cada nome num canvas do tamanho `stage`. Os `first` primeiros escolhem antes; dos outros, escolhe antes quem
/// está mais embaixo na tela. O nome que cairia sobre outro sobe até caber ou, sem espaço em cima, desce. Fica sem lugar o da
/// peça fora da tela e o que não cabe.
pub fn stack(wants: &[Want], first: usize, stage: (f64, f64)) -> Vec<Option<Area>> {
    let mut order: Vec<usize> = (0..wants.len()).collect();
    if let Some(rest) = order.get_mut(first..) {
        let y = |i: &usize| wants.get(*i).map_or(0.0, |w| w.at.1);
        rest.sort_by(|a, b| y(b).total_cmp(&y(a)));
    }
    let mut spots = vec![None; wants.len()];
    let mut placed: Vec<Area> = Vec::with_capacity(wants.len());
    for i in order {
        let (Some(w), Some(spot)) = (wants.get(i), spots.get_mut(i)) else {
            continue;
        };
        let ((x, y), (wide, tall)) = (w.at, w.size);
        if x < 0.0 || x > stage.0 || w.foot < 0.0 || y > stage.1 {
            continue;
        }
        let y = y.max(tall);
        let a = Area {
            x0: x - wide * 0.5,
            y0: y - tall,
            x1: x + wide * 0.5,
            y1: y,
        };
        *spot = slide(a, &placed, stage.1, true).or_else(|| slide(a, &placed, stage.1, false));
        placed.extend(*spot);
    }
    spots
}

/// Sobe ou desce o nome até não cobrir nenhum outro. Nada, se sai da tela antes.
fn slide(mut a: Area, placed: &[Area], bottom: f64, up: bool) -> Option<Area> {
    let tall = a.y1 - a.y0;
    loop {
        if (up && a.y0 < 0.0) || (!up && a.y1 > bottom) {
            return None;
        }
        let Some(p) = placed.iter().find(|p| p.over(&a) > 0.0) else {
            return Some(a);
        };
        a.y0 = if up { p.y0 - GAP - tall } else { p.y1 + GAP };
        a.y1 = a.y0 + tall;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(all: &[(u32, &str)]) -> Vec<(u32, String)> {
        all.iter().map(|&(id, n)| (id, n.to_owned())).collect()
    }

    fn said(t: &Tags, ids: &[u32]) -> Vec<String> {
        ids.iter().map(|&id| t.suffix(id)).collect()
    }

    #[test]
    fn a_number_never_goes_to_another_piece() {
        let mut t = Tags::default();
        t.meet(&seen(&[(5, "Capanga"), (9, "Lobo")]));
        assert_eq!(said(&t, &[5, 9, 7]), ["", "", ""]);
        // a que chega tem número menor na vista, e nem assim toma o 1
        t.meet(&seen(&[(2, "Capanga"), (5, "Capanga"), (9, "Lobo")]));
        assert_eq!(said(&t, &[2, 5, 9]), [" 2", " 1", ""]);
        t.meet(&seen(&[(2, "Capanga")]));
        t.meet(&seen(&[(1, "Capanga"), (2, "Capanga")]));
        assert_eq!(said(&t, &[1, 2]), [" 3", " 2"]);
        t.meet(&seen(&[(1, "Capanga"), (2, "Capanga"), (5, "Capanga")]));
        assert_eq!(said(&t, &[1, 2, 5]), [" 3", " 2", " 1"]);
        // a renomeada larga o dela, e as outras não mudam
        t.meet(&seen(&[(1, "Capanga"), (2, "Chefe"), (5, "Capanga")]));
        assert_eq!(said(&t, &[1, 2, 5]), [" 3", "", " 1"]);
    }

    #[test]
    fn a_number_does_not_repeat_a_name_the_master_wrote() {
        let mut t = Tags::default();
        t.meet(&seen(&[(1, "Capanga"), (2, "Capanga 2"), (3, "Capanga")]));
        assert_eq!(said(&t, &[1, 2, 3]), [" 1", "", " 3"]);
    }

    fn want(x: f64, y: f64) -> Want {
        Want {
            at: (x, y),
            foot: y + 40.0,
            size: (70.0, 20.0),
        }
    }

    const STAGE: (f64, f64) = (900.0, 500.0);

    #[test]
    fn close_names_go_up_and_the_chosen_one_keeps_its_place() {
        let y1 = |a: &Option<Area>| a.map(|a| a.y1);
        // longe uma da outra, cada nome no lugar dele
        let s = stack(&[want(100.0, 200.0), want(300.0, 200.0)], 0, STAGE);
        assert_eq!(s.iter().map(y1).collect::<Vec<_>>(), [Some(200.0); 2]);
        // juntas, sobe a de cima
        let close = [want(100.0, 190.0), want(130.0, 200.0)];
        let s = stack(&close, 0, STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(178.0), Some(200.0)));
        // a escolhida fica, e a outra é que sai do caminho
        let s = stack(&close, 1, STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(190.0), Some(168.0)));
        // sem espaço em cima, desce; fora da tela, some
        let s = stack(&[want(100.0, 5.0), want(100.0, 10.0)], 0, STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(42.0), Some(20.0)));
        let s = stack(&[want(-1.0, 50.0), want(50.0, 501.0)], 0, STAGE);
        assert!(s.iter().all(Option::is_none));
    }

    /// Os 64 cartões que o desenho aceita, todos num canto só, no giro inteiro da câmera.
    #[test]
    fn a_crowd_never_overlaps() {
        let started = std::time::Instant::now();
        let mut frames = 0u32;
        for turn in 0..360 {
            let (s, c) = f64::from(turn).to_radians().sin_cos();
            let wants: Vec<Want> = (0..64)
                .map(|i| {
                    let (x, z) = (
                        f64::from(i % 8) * 25.0 - 90.0,
                        f64::from(i / 8) * 25.0 - 90.0,
                    );
                    want(450.0 + x * c - z * s, 300.0 + (x * s + z * c) * 0.6)
                })
                .collect();
            let spots = stack(&wants, 1, STAGE);
            let all: Vec<Area> = spots.into_iter().flatten().collect();
            assert!(all.len() > 50, "{turn}: {}", all.len());
            for (i, a) in all.iter().enumerate() {
                assert!(a.y0 >= 0.0 && a.y1 <= STAGE.1);
                assert!(all.iter().skip(i + 1).all(|b| a.over(b) <= 0.0), "{turn}");
            }
            frames += 1;
        }
        println!(
            "64 nomes juntos: {:?} por quadro, com a conferência",
            started.elapsed() / frames
        );
    }

    /// A medida do empilhamento, sem a conferência: `cargo test --release -- --ignored --nocapture crowd_time`.
    #[test]
    #[ignore = "medida"]
    fn crowd_time() {
        for n in [8u32, 16, 32, 64] {
            let wants: Vec<Want> = (0..n)
                .map(|i| {
                    want(
                        420.0 + f64::from(i % 8) * 12.0,
                        280.0 + f64::from(i / 8) * 9.0,
                    )
                })
                .collect();
            let started = std::time::Instant::now();
            for _ in 0..1000 {
                std::hint::black_box(stack(std::hint::black_box(&wants), 1, STAGE));
            }
            println!("{n} nomes: {:?} por quadro", started.elapsed() / 1000);
        }
    }
}
