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
    whole: String,
    n: u32,
}

impl Tags {
    /// As peças à mostra agora: o número do motor, o nome curto e o inteiro. A que mudou de nome curto perde o número que
    /// tinha.
    pub fn meet(&mut self, seen: &[(u32, String, String)]) {
        self.0.retain(|g| {
            seen.iter()
                .all(|(id, name, _)| *id != g.id || *name == g.name)
        });
        for (id, name, whole) in seen {
            if let Some(g) = self.0.iter_mut().find(|g| g.id == *id) {
                whole.clone_into(&mut g.whole);
                continue;
            }
            let same = self.0.iter().filter(|g| g.name == *name);
            let mut n = same.map(|g| g.n).max().unwrap_or(0) + 1;
            // "Capanga 2" pode ser o nome que o Mestre escreveu em outra
            while seen
                .iter()
                .any(|(_, other, _)| *other == format!("{name} {n}"))
            {
                n += 1;
            }
            self.0.push(Given {
                id: *id,
                name: name.clone(),
                whole: whole.clone(),
                n,
            });
        }
    }

    /// O número para o nome inteiro: o mesmo do curto. Dois nomes que só ficaram iguais no corte não o levam.
    pub fn whole_suffix(&self, id: u32) -> String {
        let twin = |g: &Given| {
            let mut others = self.0.iter().filter(|o| o.id != id);
            g.whole == g.name || others.any(|o| o.whole == g.whole)
        };
        if self.0.iter().any(|g| g.id == id && twin(g)) {
            self.suffix(id)
        } else {
            String::new()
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
/// está mais embaixo na tela. O nome que cairia sobre outro sobe até caber ou, sem espaço em cima, desce; o que passaria do
/// lado da tela fica encostado nele. Fica sem lugar o da peça fora da tela e o que não cabe.
///
/// O nome também não cobre o que está em `solid`: os cartões das peças e a régua. Se assim não há lugar, os `first` primeiros
/// só não cobrem os outros nomes.
pub fn stack(wants: &[Want], first: usize, solid: &[Area], stage: (f64, f64)) -> Vec<Option<Area>> {
    let mut order: Vec<usize> = (0..wants.len()).collect();
    if let Some(rest) = order.get_mut(first..) {
        let y = |i: &usize| wants.get(*i).map_or(0.0, |w| w.at.1);
        rest.sort_by(|a, b| y(b).total_cmp(&y(a)));
    }
    let mut spots = vec![None; wants.len()];
    let mut names: Vec<Area> = Vec::with_capacity(wants.len());
    let mut all: Vec<Area> = Vec::with_capacity(wants.len() + solid.len());
    all.extend(solid);
    for i in order {
        let (Some(w), Some(spot)) = (wants.get(i), spots.get_mut(i)) else {
            continue;
        };
        let ((x, y), (wide, tall)) = (w.at, w.size);
        // a escolhida e a apontada têm nome também com o meio um pouco fora da tela
        let out = if i < first { wide * 0.5 } else { 0.0 };
        if x < -out || x > stage.0 + out || w.foot < 0.0 || y > stage.1 {
            continue;
        }
        let y = y.max(tall);
        let x0 = (x - wide * 0.5).min(stage.0 - wide).max(0.0);
        let a = Area {
            x0,
            y0: y - tall,
            x1: x0 + wide,
            y1: y,
        };
        let free = |placed: &[Area]| {
            slide(a, placed, stage.1, true).or_else(|| slide(a, placed, stage.1, false))
        };
        *spot = free(&all).or_else(|| free(&names).filter(|_| i < first));
        names.extend(*spot);
        all.extend(*spot);
    }
    spots
}

/// O lugar da régua `a`, que desce até não cobrir nenhuma das peças `cards`. Sem espaço embaixo, fica onde estava, ou
/// sobe o bastante para caber inteira no tabuleiro.
pub fn sink(a: Area, cards: &[Area], bottom: f64) -> Area {
    slide(a, cards, bottom, false).unwrap_or_else(|| {
        let up = (a.y1 - bottom).max(0.0);
        Area {
            y0: a.y0 - up,
            y1: a.y1 - up,
            ..a
        }
    })
}

/// O lugar da marca que sobe do ponto dela até não cobrir nenhum dos `placed`. Nada, se sai da tela antes.
#[cfg(feature = "mestre")]
pub fn rise(mark: Area, placed: &[Area]) -> Option<Area> {
    slide(mark, placed, f64::INFINITY, true)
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

    fn seen(all: &[(u32, &str)]) -> Vec<(u32, String, String)> {
        let both = |n: &str| (n.chars().take(8).collect(), n.to_owned());
        all.iter()
            .map(|&(id, n)| (id, both(n)))
            .map(|(id, (short, whole))| (id, short, whole))
            .collect()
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
        t.meet(&seen(&[(1, "Lobo"), (2, "Lobo 2"), (3, "Lobo")]));
        assert_eq!(said(&t, &[1, 2, 3]), [" 1", "", " 3"]);
    }

    #[test]
    fn names_that_only_the_cut_makes_equal_have_no_number_when_whole() {
        let whole = |t: &Tags, ids: [u32; 3]| ids.map(|id| t.whole_suffix(id));
        let mut t = Tags::default();
        t.meet(&seen(&[(1, "Sentinela do Norte"), (2, "Sentinela do Sul")]));
        assert_eq!(said(&t, &[1, 2]), [" 1", " 2"]);
        assert_eq!(whole(&t, [1, 2, 3]), ["", "", ""]);
        // o inteiro igual leva o mesmo número do curto
        t.meet(&seen(&[(3, "Sentinela do Sul")]));
        assert_eq!(whole(&t, [1, 2, 3]), ["", " 2", " 3"]);
        // e o de quem mudou só o fim do nome se confere de novo
        t.meet(&seen(&[(3, "Sentinela do Norte")]));
        assert_eq!(whole(&t, [1, 2, 3]), [" 1", "", " 3"]);
        t.meet(&seen(&[(4, "Lobo"), (5, "Lobo")]));
        assert_eq!(whole(&t, [4, 5, 9]), [" 1", " 2", ""]);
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
        let s = stack(&[want(100.0, 200.0), want(300.0, 200.0)], 0, &[], STAGE);
        assert_eq!(s.iter().map(y1).collect::<Vec<_>>(), [Some(200.0); 2]);
        // juntas, sobe a de cima
        let close = [want(100.0, 190.0), want(130.0, 200.0)];
        let s = stack(&close, 0, &[], STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(178.0), Some(200.0)));
        // a escolhida fica, e a outra é que sai do caminho
        let s = stack(&close, 1, &[], STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(190.0), Some(168.0)));
        // sem espaço em cima, desce; fora da tela, some
        let s = stack(&[want(100.0, 5.0), want(100.0, 10.0)], 0, &[], STAGE);
        assert_eq!((y1(&s[0]), y1(&s[1])), (Some(42.0), Some(20.0)));
        let s = stack(&[want(-1.0, 50.0), want(50.0, 501.0)], 0, &[], STAGE);
        assert!(s.iter().all(Option::is_none));
    }

    #[cfg(feature = "mestre")]
    #[test]
    fn a_mark_goes_up_until_it_covers_no_name() {
        let area = |x0, y1| Area {
            x0,
            y0: y1 - 20.0,
            x1: x0 + 70.0,
            y1,
        };
        let names = [area(100.0, 200.0), area(120.0, 178.0)];
        let up = |a| rise(a, &names).map(|a| a.y1);
        assert_eq!(up(area(300.0, 200.0)), Some(200.0));
        assert_eq!(up(area(110.0, 205.0)), Some(156.0));
        // sem lugar em cima, ela fica sem texto
        let high = [area(100.0, 30.0)];
        assert_eq!(rise(area(100.0, 30.0), &high), None);
    }

    #[test]
    fn a_name_stays_whole_at_the_side_of_the_stage() {
        let across = |a: &Option<Area>| a.map(|a| (a.x0, a.x1));
        let s = stack(&[want(5.0, 100.0), want(898.0, 100.0)], 0, &[], STAGE);
        let got: Vec<_> = s.iter().map(across).collect();
        assert_eq!(got, [Some((0.0, 70.0)), Some((830.0, 900.0))]);
        // a apontada com o meio fora da tela tem nome; outra, não
        let edge = [want(-10.0, 100.0), want(-10.0, 200.0)];
        let got: Vec<_> = stack(&edge, 1, &[], STAGE).iter().map(across).collect();
        assert_eq!(got, [Some((0.0, 70.0)), None]);
    }

    /// O nome não cobre o cartão de outra peça nem a régua: sobe por cima deles. A escolhida, sem outro lugar, cobre o cartão.
    #[test]
    fn a_name_covers_no_card_and_no_ruler() {
        let card = |x: f64, y: f64| Area {
            x0: x - 20.0,
            y0: y,
            x1: x + 20.0,
            y1: y + 40.0,
        };
        // a de trás, um pouco acima, tem o cartão atrás do nome da que está na frente
        let wants = [want(300.0, 200.0), want(310.0, 175.0)];
        let cards = [card(300.0, 202.0), card(310.0, 177.0)];
        for first in [0, 1] {
            let s = stack(&wants, first, &cards, STAGE);
            let all: Vec<Area> = s.iter().copied().flatten().collect();
            assert_eq!(all.len(), 2);
            for n in &all {
                assert!(cards.iter().all(|c| c.over(n) <= 0.0), "{n:?}");
            }
            assert!(all[0].over(&all[1]) <= 0.0);
        }
        let ruler = Area {
            x0: 250.0,
            y0: 170.0,
            x1: 350.0,
            y1: 190.0,
        };
        let s = stack(&wants[..1], 0, &[ruler], STAGE);
        assert_eq!(s[0].map(|a| a.y1), Some(168.0));
        // o palco inteiro tomado: só a escolhida tem nome
        let full = [Area {
            x0: 0.0,
            y0: 0.0,
            x1: STAGE.0,
            y1: STAGE.1,
        }];
        let s = stack(&wants, 1, &full, STAGE);
        assert_eq!((s[0].map(|a| a.y1), s[1]), (Some(200.0), None));
    }

    /// A régua desce do cartão que cobriria; embaixo de tudo, fica onde estava.
    #[test]
    fn the_ruler_goes_below_the_cards() {
        let area = |y0: f64| Area {
            x0: 100.0,
            y0,
            x1: 200.0,
            y1: y0 + 20.0,
        };
        let cards = [area(110.0), area(300.0)];
        assert_eq!(sink(area(100.0), &cards, 500.0), area(132.0));
        assert_eq!(sink(area(200.0), &cards, 500.0), area(200.0));
        assert_eq!(sink(area(290.0), &cards, 330.0), area(290.0));
        // o ponto perto da beira de baixo: a régua sobe até caber
        assert_eq!(sink(area(290.0), &cards, 305.0), area(285.0));
        assert_eq!(sink(area(495.0), &cards, 500.0), area(480.0));
    }

    /// Numa multidão, a escolhida e a apontada têm sempre o nome.
    #[test]
    fn the_chosen_and_the_pointed_always_have_a_name() {
        let crowd: Vec<Want> = (0..64)
            .map(|i| {
                want(
                    150.0 + f64::from(i % 8) * 4.0,
                    30.0 + f64::from(i / 8) * 4.0,
                )
            })
            .collect();
        for i in 0..64 {
            let mut wants = crowd.clone();
            wants.rotate_left(i);
            // o menor tabuleiro: o celular deitado
            let s = stack(&wants, 2, &[], (328.0, 170.0));
            assert!(s.iter().take(2).all(Option::is_some));
            assert!(s.iter().any(Option::is_none));
        }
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
            let spots = stack(&wants, 1, &[], STAGE);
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
                std::hint::black_box(stack(std::hint::black_box(&wants), 1, &[], STAGE));
            }
            println!("{n} nomes: {:?} por quadro", started.elapsed() / 1000);
        }
    }
}
