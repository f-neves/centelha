//! A lista por peça do relógio ([`ById`]) faz o mesmo que um `BTreeMap<u32, T>`: a mesma ordem, a mesma troca
//! na peça repetida e as mesmas respostas.

use std::collections::BTreeMap;

use centelha_grid::clock::ById;
use proptest::prelude::*;

#[test]
fn the_repeated_piece_keeps_the_last() {
    let list: ById<u8> = [(5, 1), (2, 2), (5, 3)].into_iter().collect();
    assert_eq!(list.len(), 2);
    assert_eq!(list.get(5), Some(&3));
    assert_eq!(list.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [2, 5]);
    let mut list = list;
    assert_eq!(list.insert(2, 9), Some(2));
    assert_eq!(list.insert(7, 4), None);
    assert_eq!(list.get(2), Some(&9));
    assert!(!list.contains(3) && list.contains(7));
    assert!(ById::<u8>::new().is_empty() && !list.is_empty());
    // as pontas do u32: o 0 e o u32::MAX ficam nas pontas da ordem, e a busca acha os dois
    let mut ends: ById<u8> = [(u32::MAX, 1), (0, 2), (7, 3)].into_iter().collect();
    assert_eq!(
        ends.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        [0, 7, u32::MAX]
    );
    assert_eq!((ends.get(0), ends.get(u32::MAX)), (Some(&2), Some(&1)));
    assert!(!ends.contains(u32::MAX - 1));
    assert_eq!(ends.insert(u32::MAX, 9), Some(1));
    assert_eq!(ends.len(), 3);
}

proptest! {
    #[test]
    fn it_answers_like_the_map(items in prop::collection::vec((prop_oneof![0u32..40, (u32::MAX - 3)..=u32::MAX], any::<u8>()), 0..60), asks in prop::collection::vec(prop_oneof![0u32..45, (u32::MAX - 4)..=u32::MAX], 0..20)) {
        let list: ById<u8> = items.iter().copied().collect();
        let map: BTreeMap<u32, u8> = items.iter().copied().collect();
        prop_assert_eq!(list.len(), map.len());
        prop_assert_eq!(list.is_empty(), map.is_empty());
        prop_assert_eq!(list.iter().collect::<Vec<_>>(), map.iter().collect::<Vec<_>>());
        prop_assert_eq!((&list).into_iter().collect::<Vec<_>>(), map.iter().collect::<Vec<_>>());
        for k in asks {
            prop_assert_eq!(list.get(k), map.get(&k));
            prop_assert_eq!(list.contains(k), map.contains_key(&k));
        }
        let mut one = ById::new();
        let mut other = BTreeMap::new();
        for (k, v) in items {
            prop_assert_eq!(one.insert(k, v), other.insert(k, v));
        }
        prop_assert_eq!(one, list);
    }
}
