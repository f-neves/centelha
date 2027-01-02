//! Se há passagem entre dois lugares para um corpo (ADR 0025), sem abrir a busca: a pergunta que se faz antes dela.
//!
//! Cada célula dá passagem a corpos de até um certo raio. Juntam-se as células da mais larga à mais justa, e cada junção guarda o raio da
//! célula que a fez. Dois lugares se ligam para um corpo se sobem até a mesma célula só por junções em que ele cabe. Uma montagem só
//! serve a todos os raios e a todos os alvos.
//!
//! Os degraus ficam de fora: a resposta é "não há" ou "pode haver".

use super::Clear;

/// O raio que não passa: a célula barra até o menor corpo.
const NONE: i32 = -1;

/// As células de um tabuleiro, juntas pela largura.
#[derive(Debug)]
pub(crate) struct Passage {
    /// O maior raio que cabe em cada célula.
    wide: Vec<i32>,
    /// A célula a que cada uma se juntou, ela mesma na raiz, e o raio dessa junção.
    up: Vec<(u32, i32)>,
}

impl Passage {
    pub(crate) fn new(clear: &Clear) -> Self {
        let wide: Vec<i32> = clear.cells.iter().map(|c| c.widest().max(NONE)).collect();
        let n = wide.len();
        // da mais larga à mais justa, contando em vez de ordenar
        let most = wide.iter().copied().max().unwrap_or(NONE);
        let slot = |w: i32| usize::try_from(most - w).unwrap_or(0);
        let mut first = vec![0_usize; slot(NONE) + 2];
        for &w in &wide {
            first[slot(w) + 1] += 1;
        }
        for k in 1..first.len() {
            first[k] += first[k - 1];
        }
        let mut order = vec![0_u32; n];
        for (k, &w) in (0_u32..).zip(&wide) {
            let at = &mut first[slot(w)];
            order[*at] = k;
            *at += 1;
        }
        let mut up: Vec<(u32, i32)> = (0_u32..).zip(&wide).map(|(k, _)| (k, NONE)).collect();
        // as mesmas junções com atalhos, para achar depressa a raiz durante a montagem
        let mut short: Vec<u32> = up.iter().map(|u| u.0).collect();
        let mut count = vec![1_u32; n];
        let mut done = vec![false; n];
        let cols = usize::try_from(clear.cols).unwrap_or(1).max(1);
        for k in order.into_iter().map(|k| k as usize) {
            let w = wide[k];
            if w == NONE {
                break;
            }
            done[k] = true;
            // a diagonal só passa com as duas do lado livres: bastam as quatro
            let sides = [
                (k % cols > 0).then(|| k - 1),
                (k % cols + 1 < cols).then_some(k + 1),
                k.checked_sub(cols),
                (k + cols < n).then_some(k + cols),
            ];
            for m in sides.into_iter().flatten().filter(|&m| done[m]) {
                let (a, b) = (root(&mut short, k), root(&mut short, m));
                if a == b {
                    continue;
                }
                let (low, high) = if count[a] < count[b] { (a, b) } else { (b, a) };
                count[high] += count[low];
                short[low] = high as u32;
                up[low] = (high as u32, w);
            }
        }
        Self { wide, up }
    }

    /// O nome do pedaço do tabuleiro em que a célula `k` está, para um corpo de raio `radius`: duas do mesmo se ligam. Nada, se ele não
    /// cabe nela.
    pub(crate) fn part(&self, mut k: usize, radius: i32) -> Option<usize> {
        // a maior folga que se mede
        let radius = radius.min(6_550);
        if self.wide[k] < radius {
            return None;
        }
        while self.up[k].1 >= radius && self.up[k].0 as usize != k {
            k = self.up[k].0 as usize;
        }
        Some(k)
    }
}

fn root(short: &mut [u32], mut k: usize) -> usize {
    while short[k] as usize != k {
        short[k] = short[short[k] as usize];
        k = short[k] as usize;
    }
    k
}
