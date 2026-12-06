//! A ordenação por inserção, estável, das listas pequenas e de tamanho limitado
//! no domínio (os pesos da tabela de arremesso, os modos de dano de uma arma, os
//! parâmetros de um Efeito, os Efeitos ao alcance da ficha).
//!
//! Dá a mesma ordem que `sort_by` do std (a ordenação estável do std também põe
//! os iguais na ordem em que estavam), sem levar a ordenação genérica do std (uns
//! 2 KB, 0,9 KB com gzip, por tipo de elemento) para o WebAssembly da ficha. Só
//! serve para listas curtas: é O(n²).

/// **Só para listas limitadas pelo catálogo ou pelo domínio, nunca por dado do
/// jogador** (a ficha, o `#p=`, um arquivo importado): a inserção é O(n²), e uma
/// lista de 100 mil itens travaria a aba. Para o que vem do jogador, e a chave é
/// pequena, use [`stable_sort_by_small_key`].
///
/// Ordena `list` com `greater(a, b)` dizendo que `a` vem depois de `b`. Estável: só
/// troca quando o da esquerda é **estritamente** maior, então os iguais ficam na
/// ordem. Com um critério que é uma ordem total (ou uma pré-ordem total, como a de
/// números sem `NaN`), dá o mesmo resultado que `sort_by` do std com o mesmo critério.
pub(crate) fn insertion_sort_by<T>(list: &mut [T], mut greater: impl FnMut(&T, &T) -> bool) {
    for i in 1..list.len() {
        let mut j = i;
        while j > 0 && greater(&list[j - 1], &list[j]) {
            list.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// A ordenação estável por balde, O(n), para o que pode vir do jogador (a ficha, o
/// `#p=`): a chave é pequena (um `u8`), cada item vai para o balde da sua chave na
/// ordem de chegada, e os baldes se juntam do menor para o maior. Dá o mesmo
/// resultado que `sort_by_key` do std (que também é estável), sem levar a
/// ordenação do std para o WebAssembly.
pub(crate) fn stable_sort_by_small_key<T>(list: Vec<T>, key: impl Fn(&T) -> u8) -> Vec<T> {
    let mut buckets: Vec<Vec<T>> = Vec::new();
    for item in list {
        let k = usize::from(key(&item));
        if buckets.len() <= k {
            buckets.resize_with(k + 1, Vec::new);
        }
        buckets[k].push(item);
    }
    buckets.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::{insertion_sort_by, stable_sort_by_small_key};

    /// Um gerador pequeno e fixo (xorshift), para o teste não depender de sorte.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn below(state: &mut u64, n: u64) -> usize {
        usize::try_from(next(state) % n).unwrap_or(0)
    }

    #[test]
    fn it_gives_the_std_stable_order_by_key_on_random_lists() {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        for round in 0..20_000 {
            let len = below(&mut state, 14);
            // poucas chaves de propósito, para haver muitos iguais e a estabilidade contar
            let v: Vec<(u8, usize)> = (0..len)
                .map(|i| (u8::try_from(below(&mut state, 4)).unwrap_or(0), i))
                .collect();
            let mut mine = v.clone();
            insertion_sort_by(&mut mine, |a, b| a.0 > b.0);
            let mut std_sorted = v.clone();
            std_sorted.sort_by_key(|x| x.0);
            assert_eq!(mine, std_sorted, "rodada {round}: {v:?}");
        }
    }

    #[test]
    fn it_gives_the_std_order_with_a_two_part_key_and_a_comparator() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        for round in 0..20_000 {
            let len = below(&mut state, 10);
            let v: Vec<(f64, u8)> = (0..len)
                .map(|_| {
                    (
                        f64::from(u8::try_from(below(&mut state, 3)).unwrap_or(0)),
                        u8::try_from(below(&mut state, 3)).unwrap_or(0),
                    )
                })
                .collect();
            let cmp = |a: &(f64, u8), b: &(f64, u8)| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.cmp(&b.1))
            };
            let mut mine = v.clone();
            insertion_sort_by(&mut mine, |a, b| cmp(a, b) == std::cmp::Ordering::Greater);
            let mut std_sorted = v.clone();
            std_sorted.sort_by(cmp);
            assert_eq!(mine, std_sorted, "rodada {round}: {v:?}");
        }
    }

    #[test]
    fn the_bucket_sort_gives_the_std_stable_order_with_any_u8_key() {
        let mut state = 0xdead_beef_cafe_f00d_u64;
        for round in 0..20_000 {
            let len = below(&mut state, 30);
            // as chaves do domínio (0 a 2 e 9) e outras, até o fim do `u8`
            let v: Vec<(u8, usize)> = (0..len)
                .map(|i| {
                    let k = match below(&mut state, 6) {
                        0..=2 => below(&mut state, 3),
                        3 => 9,
                        4 => below(&mut state, 10),
                        _ => below(&mut state, 256),
                    };
                    (u8::try_from(k).unwrap_or(0), i)
                })
                .collect();
            let mut std_sorted = v.clone();
            std_sorted.sort_by_key(|x| x.0);
            assert_eq!(
                stable_sort_by_small_key(v.clone(), |x| x.0),
                std_sorted,
                "rodada {round}: {v:?}"
            );
        }
    }

    #[test]
    fn the_bucket_sort_takes_a_hundred_thousand_items_in_linear_time() {
        let n = 100_000;
        // o pior caso da inserção: tudo ao contrário
        let v: Vec<(u8, usize)> = (0..n).map(|i| (u8::from(i % 3 == 0), i)).rev().collect();
        let started = std::time::Instant::now();
        let sorted = stable_sort_by_small_key(v.clone(), |x| x.0);
        assert!(
            started.elapsed().as_millis() < 500,
            "{:?}",
            started.elapsed()
        );
        let mut std_sorted = v;
        std_sorted.sort_by_key(|x| x.0);
        assert_eq!(sorted, std_sorted);
    }
}
