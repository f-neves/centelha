//! A linha do card e os ranks de ordem (`bestiary_page::{CardRow, matches_row, sort_ranks,
//! sort_ranked}`) contra o `matches_filters` e o `sort_cards`, sobre as 326 criaturas de
//! `content/data/monsters.json` (o card, com paridade total contra o `bestiary_card`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::collections::BTreeSet;

use centelha_engine::bestiary_page::{
    CardFilters, CardRanks, CardRow, RankedCard, SortKey, filter_options, matches_filters,
    matches_row, sort_cards, sort_ranked, sort_ranks,
};
use centelha_engine::collate;
use common::repo;
use serde_json::{Value, json};

/// As criaturas, na ordem de nome A a Z em que a página as escreve.
fn cards() -> Vec<Value> {
    let text = std::fs::read_to_string(repo().join("content/data/monsters.json")).unwrap();
    let mut list: Vec<Value> = serde_json::from_str(&text).unwrap();
    list.sort_by(|a, b| collate::compare(a["nome"].as_str().unwrap(), b["nome"].as_str().unwrap()));
    list
}

fn has_image(card: &Value) -> bool {
    !card["semImagem"].as_bool().unwrap_or(false)
}

/// A linha como a ilha a lê: do `from_card` aos atributos e de volta.
fn island_rows(cards: &[Value]) -> Vec<CardRow> {
    cards
        .iter()
        .map(|c| {
            let attrs = CardRow::from_card(c, has_image(c)).attributes();
            CardRow::from_attributes(attrs.iter().map(|(k, v)| (*k, v.as_str())))
        })
        .collect()
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }

    /// Um subconjunto de 0 a `max` itens da lista.
    fn some(&mut self, list: &[String], max: usize) -> Vec<String> {
        if list.is_empty() {
            return Vec::new();
        }
        (0..self.below(max + 1))
            .map(|_| list[self.below(list.len())].clone())
            .collect()
    }
}

fn unique_sorted(list: impl Iterator<Item = String>) -> Vec<String> {
    list.collect::<BTreeSet<_>>().into_iter().collect()
}

fn without_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

#[test]
fn the_data_meets_the_preconditions_of_the_row() {
    let cards = cards();
    assert_eq!(cards.len(), 326);
    let mut names = BTreeSet::new();
    let mut repeated = Vec::new();
    for c in &cards {
        let row = CardRow::from_card(c, true);
        // o atributo separa terreno e clima por `|`
        for k in ["terreno", "clima"] {
            for v in c["ecologia"][k].as_array().into_iter().flatten() {
                assert!(!v.as_str().unwrap().contains('|'), "{}", row.id);
                assert!(!v.as_str().unwrap().is_empty(), "{}", row.id);
            }
        }
        for n in [row.hp(), row.defense(), row.threat(), row.spark_number()] {
            assert!(n.is_finite(), "{}", row.id);
        }
        let base: String = row
            .name
            .chars()
            .map(|ch| ch.to_lowercase().to_string())
            .collect();
        if !names.insert(without_accents(&base)) {
            repeated.push(row.id.clone());
        }
    }
    // quatro pares de criaturas têm o mesmo nome (a fêmea, a forma tardia, a grande e a do
    // litoral): empatam no nome e diferem em PV. A regra do Rust é uma só: o par sai sempre
    // na ordem de chegada (a ordem de nome A a Z em que o gerador passa a lista), qualquer
    // que seja o critério e o sentido, e isso é determinístico. A página de hoje não faz
    // igual: ela ordena no lugar a cada troca de critério, e o empate total guarda a ordem
    // da ordenação anterior (quem ordena por PV e depois por Defesa vê o par na ordem do
    // PV). Aceito como diferença conhecida; o `sort_cards` do motor, que recebe a lista
    // sempre na mesma ordem, e os ranks dão a mesma ordem entre si
    assert_eq!(
        repeated,
        [
            "crocodilo-do-nilo-femea",
            "leao-das-cavernas-tardio",
            "lula-de-humboldt-grande",
            "urso-pardo-litoral"
        ]
    );
}

#[test]
fn the_row_read_from_the_attributes_is_the_row_of_the_card() {
    let cards = cards();
    for c in &cards {
        for image in [true, false] {
            let row = CardRow::from_card(c, image);
            let attrs = row.attributes();
            assert_eq!(attrs.len(), CardRow::ATTRIBUTES.len());
            assert!(attrs.iter().map(|(k, _)| *k).eq(CardRow::ATTRIBUTES));
            // a ordem dos pares não importa, e o que não é da linha é ignorado
            let mut reversed: Vec<(&str, &str)> =
                attrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
            reversed.reverse();
            reversed.insert(1, ("class", "besta"));
            reversed.insert(3, ("data-ord-pv", "9"));
            assert_eq!(CardRow::from_attributes(reversed), row, "{}", row.id);
        }
    }
    // atributo ausente: vazio, número 0, com imagem
    let empty = CardRow::from_attributes([]);
    assert_eq!(empty.id, "");
    assert_eq!(empty.hp().to_bits(), 0.0f64.to_bits());
    assert!(empty.has_image);
    let row = CardRow::from_attributes([
        ("data-pv", ""),
        ("data-defesa", "12abc"),
        ("data-semimg", "1"),
    ]);
    assert_eq!(row.hp().to_bits(), 0.0f64.to_bits());
    assert_eq!(row.defense().to_bits(), 12.0f64.to_bits());
    assert!(!row.has_image);
}

/// Os filtros da grade: cada caixa sozinha, a busca, e combinações sorteadas.
fn filter_grid(cards: &[Value]) -> Vec<CardFilters> {
    let options = filter_options(cards);
    let sparks = unique_sorted(cards.iter().map(|c| c["centelha"].to_string()));
    let terrains: Vec<String> = options.terrains.iter().map(|(k, _)| k.clone()).collect();
    let climates: Vec<String> = options.climates.iter().map(|(k, _)| k.clone()).collect();
    let arts = unique_sorted(cards.iter().flat_map(|c| {
        c["poderes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["tipo"] == "feiticaria")
            .filter_map(|p| p["arte"].as_str().map(str::to_owned))
    }));
    let paths = unique_sorted(cards.iter().flat_map(|c| {
        c["poderes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["tipo"] == "proeza")
            .filter_map(|p| p["caminho"].as_str().map(str::to_owned))
    }));
    // termos da busca: nomes (com e sem acento), pedaços, etiquetas e o que a fonte escreve quando falta
    let mut terms: Vec<String> = vec![
        String::new(),
        "undefined".into(),
        "a".into(),
        "dragão".into(),
        "dragao".into(),
    ];
    for c in cards.iter().step_by(7) {
        let name = c["nome"].as_str().unwrap().to_lowercase();
        terms.push(name.chars().take(3).collect());
        terms.push(without_accents(&name));
        terms.push(name);
        if let Some(tag) = c["tags"]
            .as_array()
            .and_then(|t| t.first())
            .and_then(Value::as_str)
        {
            terms.push(tag.to_lowercase());
        }
    }
    for c in cards.iter().step_by(23) {
        if let Some(h) = c["habilidadesEspeciais"].as_array().and_then(|l| l.first()) {
            terms.push(h["nome"].as_str().unwrap_or("").to_lowercase());
        }
    }
    let kinds = options.kinds.clone();
    let sizes = options.sizes.clone();

    let mut grid = vec![CardFilters::default()];
    let single = |g: &mut Vec<CardFilters>, set: &dyn Fn(&mut CardFilters)| {
        let mut f = CardFilters::default();
        set(&mut f);
        g.push(f);
    };
    for k in &kinds {
        single(&mut grid, &|f| f.kinds = vec![k.clone()]);
    }
    for s in &sizes {
        single(&mut grid, &|f| f.sizes = vec![s.clone()]);
    }
    for t in &terrains {
        single(&mut grid, &|f| f.terrains = vec![t.clone()]);
    }
    for t in &climates {
        single(&mut grid, &|f| f.climates = vec![t.clone()]);
    }
    for s in &sparks {
        single(&mut grid, &|f| f.spark = s.clone());
    }
    for a in arts
        .iter()
        .step_by(5)
        .chain(["nao-existe".to_owned()].iter())
    {
        single(&mut grid, &|f| f.art = a.clone());
    }
    for p in paths.iter().chain(["nao-existe".to_owned()].iter()) {
        single(&mut grid, &|f| f.path = p.clone());
    }
    single(&mut grid, &|f| f.only_without_image = true);
    for t in &terms {
        single(&mut grid, &|f| f.text = t.clone());
    }
    // valor de terreno que é só pedaço de outro: o `|` tem de separar
    single(&mut grid, &|f| f.terrains = vec!["flor".into()]);
    single(&mut grid, &|f| f.kinds = vec![String::new()]);

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..260 {
        let mut f = CardFilters {
            kinds: rng.some(&kinds, 2),
            sizes: rng.some(&sizes, 3),
            terrains: rng.some(&terrains, 3),
            climates: rng.some(&climates, 2),
            ..CardFilters::default()
        };
        if rng.below(3) == 0 {
            f.spark = sparks[rng.below(sparks.len())].clone();
        }
        if rng.below(4) == 0 {
            f.text = terms[rng.below(terms.len())].clone();
        }
        if rng.below(6) == 0 && !arts.is_empty() {
            f.art = arts[rng.below(arts.len())].clone();
        }
        f.only_without_image = rng.below(8) == 0;
        grid.push(f);
    }
    grid
}

#[test]
fn matches_row_gives_the_result_of_matches_filters_for_every_creature_and_filter() {
    let cards = cards();
    let rows = island_rows(&cards);
    let grid = filter_grid(&cards);
    assert!(grid.len() > 400, "só {} filtros", grid.len());
    let (mut yes, mut no) = (0usize, 0usize);
    let mut seen = std::collections::BTreeMap::<&str, (usize, usize)>::new();
    for f in &grid {
        let family = if !f.text.is_empty() {
            "texto"
        } else if f.only_without_image {
            "sem imagem"
        } else if !f.art.is_empty() || !f.path.is_empty() {
            "arte e caminho"
        } else if !f.spark.is_empty() {
            "centelha"
        } else if !f.terrains.is_empty() || !f.climates.is_empty() {
            "terreno e clima"
        } else if !f.kinds.is_empty() || !f.sizes.is_empty() {
            "tipo e tamanho"
        } else {
            "nenhum"
        };
        for (c, row) in cards.iter().zip(&rows) {
            let want = matches_filters(c, f, has_image(c));
            assert_eq!(matches_row(row, f), want, "{} com {f:?}", row.id);
            let e = seen.entry(family).or_default();
            if want {
                e.0 += 1;
                yes += 1;
            } else {
                e.1 += 1;
                no += 1;
            }
        }
    }
    // a grade não é vazia nem trivial: cada família de filtro passa uns e barra outros
    assert!(
        yes > 10_000 && no > 10_000,
        "{yes} passam e {no} não passam"
    );
    for (family, (y, n)) in &seen {
        // o dado de hoje não tem `poderes` de Proeza nem de Feitiçaria: essa família é provada à parte
        if *family != "arte e caminho" {
            assert!(*y > 0, "{family}: ninguém passa");
        }
        if *family != "nenhum" {
            assert!(*n > 0, "{family}: ninguém é barrado");
        }
    }
    assert_eq!(seen.len(), 7, "{seen:?}");
}

#[test]
fn a_row_without_the_image_is_what_only_without_image_asks_for() {
    let cards = cards();
    let f = CardFilters {
        only_without_image: true,
        ..CardFilters::default()
    };
    let without = island_rows(&cards)
        .iter()
        .filter(|r| matches_row(r, &f))
        .count();
    assert_eq!(without, cards.iter().filter(|c| !has_image(c)).count());
    assert_eq!(without, 42);
}

// ------------------------------------------------------------- os ranks

fn ids(list: &[&Value]) -> Vec<String> {
    list.iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

fn pin_sets(cards: &[Value]) -> Vec<Vec<String>> {
    let id = |i: usize| cards[i % cards.len()]["id"].as_str().unwrap().to_owned();
    vec![
        vec![],
        vec![id(5)],
        vec![id(300), id(2)],
        vec![id(100), id(0), id(325), id(7), id(8), id(9)],
        vec!["nao-existe".into(), id(40)],
    ]
}

/// A ordem do `sort_cards` e a da ilha sobre os ranks, para o mesmo critério, sentido e
/// fixadas.
fn both_orders(
    cards: &[Value],
    ranks: &[CardRanks],
    key: SortKey,
    direction: i32,
    pins: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut list: Vec<&Value> = cards.iter().collect();
    sort_cards(&mut list, key, direction, pins);
    let mut ranked: Vec<RankedCard> = cards
        .iter()
        .zip(ranks)
        .map(|(c, r)| RankedCard {
            id: c["id"].as_str().unwrap(),
            ranks: *r,
        })
        .collect();
    sort_ranked(&mut ranked, key, direction, pins);
    (ids(&list), ranked.iter().map(|r| r.id.to_owned()).collect())
}

const KEYS: [SortKey; 6] = [
    SortKey::Name,
    SortKey::EnglishName,
    SortKey::Hp,
    SortKey::Defense,
    SortKey::Spark,
    SortKey::Threat,
];

/// Os ranks como a ilha os lê dos atributos.
fn island_ranks(ranks: &[CardRanks]) -> Vec<CardRanks> {
    ranks
        .iter()
        .map(|r| {
            let attrs = r.attributes();
            assert_eq!(attrs.len(), CardRanks::ATTRIBUTES.len());
            CardRanks::from_attributes(attrs.iter().map(|(k, v)| (*k, v.as_str())))
        })
        .collect()
}

#[test]
fn the_order_by_rank_is_the_order_of_sort_cards_for_every_key_direction_and_pins() {
    let cards = cards();
    let refs: Vec<&Value> = cards.iter().collect();
    let ranks = sort_ranks(&refs);
    assert_eq!(
        island_ranks(&ranks),
        ranks,
        "os atributos devolvem os ranks"
    );
    let mut runs = 0;
    for key in KEYS {
        for direction in [1, -1] {
            for pins in pin_sets(&cards) {
                let (want, got) = both_orders(&cards, &ranks, key, direction, &pins);
                assert_eq!(
                    got,
                    want,
                    "{} sentido {direction} com {} fixadas",
                    key.id(),
                    pins.len()
                );
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 60);
}

#[test]
fn the_descending_order_is_not_the_ascending_one_turned_around_when_there_are_ties() {
    // por isso o rank é denso (empata) e o desempate é um número à parte
    let cards = cards();
    let refs: Vec<&Value> = cards.iter().collect();
    let mut not_inverse = Vec::new();
    for key in KEYS {
        let mut up = refs.clone();
        sort_cards(&mut up, key, 1, &[]);
        let mut down = refs.clone();
        sort_cards(&mut down, key, -1, &[]);
        let mut reversed = ids(&up);
        reversed.reverse();
        if reversed != ids(&down) {
            not_inverse.push(key.id());
        }
    }
    // todos os seis (o nome e o nome em inglês também, por causa dos quatro pares de mesmo nome)
    assert_eq!(
        not_inverse,
        ["nome", "en", "pv", "defesa", "centelha", "ameaca"]
    );
}

#[test]
fn ranks_of_a_list_full_of_ties_still_give_the_order_of_sort_cards() {
    // 200 criaturas com poucos valores de PV e Defesa, nomes com acento, caixa e repetidos
    // na base ("Cão", "cao", "CÃO"): o que empata em tudo fica na ordem de chegada
    let base = [
        "Cão", "cao", "CÃO", "Árvore", "arvore", "Boi", "Zebu", "Água", "agua",
    ];
    let mut rng = Rng(0xdead_beef_1234_5678);
    let cards: Vec<Value> = (0..200)
        .map(|i| {
            json!({
                "id": format!("c{i}"),
                "nome": format!("{}{}", base[rng.below(base.len())], if rng.below(2) == 0 { "" } else { " 2" }),
                "nomeIngles": if rng.below(3) == 0 { Value::Null } else { json!(base[rng.below(base.len())]) },
                "combate": {"pv": 10 * (1 + rng.below(3)), "defesa": 8 + rng.below(2)},
                "centelha": rng.below(3), "ameaca": rng.below(2),
            })
        })
        .collect();
    let refs: Vec<&Value> = cards.iter().collect();
    let ranks = sort_ranks(&refs);
    let id = |i: usize| cards[i]["id"].as_str().unwrap().to_owned();
    for key in KEYS {
        for direction in [1, -1, 0] {
            for pins in [
                vec![],
                vec![id(3), id(150)],
                vec![id(199), id(0), id(1), id(2), id(4), id(5)],
            ] {
                let (want, got) = both_orders(&cards, &ranks, key, direction, &pins);
                assert_eq!(got, want, "{} sentido {direction}", key.id());
            }
        }
    }
}

#[test]
fn the_ranks_of_each_key_are_dense_and_the_tie_breaker_is_a_permutation() {
    let cards = cards();
    let refs: Vec<&Value> = cards.iter().collect();
    let ranks = sort_ranks(&refs);
    let mut tie: Vec<u32> = ranks.iter().map(|r| r.tie).collect();
    tie.sort_unstable();
    assert_eq!(tie, (0..326).collect::<Vec<u32>>());
    for k in 0..6 {
        let used: BTreeSet<u32> = ranks.iter().map(|r| r.by_key[k]).collect();
        let max = *used.iter().max().unwrap();
        assert_eq!(
            used.len(),
            usize::try_from(max).unwrap() + 1,
            "critério {k}: rank com buraco"
        );
    }
    // a Ameaça tem poucos valores: muitos empates
    let threat: BTreeSet<u32> = ranks.iter().map(|r| r.by_key[5]).collect();
    assert!(threat.len() <= 7);
}

#[test]
fn the_path_and_art_filters_agree_on_creatures_that_have_such_powers() {
    // `content/` não traz `poderes` com Proeza nem Feitiçaria (o filtro está desligado na
    // página), mas o tipo os aceita: provado com criaturas escritas à mão
    let cards = vec![
        json!({"id": "a", "nome": "A", "poderes": [
            {"tipo": "proeza", "caminho": "caminho-1"}, {"tipo": "proeza", "caminho": "caminho-2"},
            {"tipo": "feiticaria", "arte": "fogo"}, {"tipo": "natural"}]}),
        json!({"id": "b", "nome": "B", "poderes": [{"tipo": "feiticaria", "arte": "agua"},
            {"tipo": "proeza", "caminho": "caminho-1"}, {"tipo": "feiticaria", "arte": "fogo"}]}),
        json!({"id": "c", "nome": "C", "poderes": []}),
        json!({"id": "d", "nome": "D"}),
    ];
    let rows = island_rows(&cards);
    let (mut yes, mut no) = (0, 0);
    for (path, art) in [
        ("", ""),
        ("caminho-1", ""),
        ("caminho-2", ""),
        ("caminho", ""),
        ("", "fogo"),
        ("", "agua"),
        ("", "fog"),
        ("caminho-1", "fogo"),
        ("caminho-2", "agua"),
        ("nada", "nada"),
    ] {
        let f = CardFilters {
            path: path.into(),
            art: art.into(),
            ..CardFilters::default()
        };
        for (c, row) in cards.iter().zip(&rows) {
            let want = matches_filters(c, &f, true);
            assert_eq!(
                matches_row(row, &f),
                want,
                "{} com {path:?} e {art:?}",
                row.id
            );
            if want {
                yes += 1;
            } else {
                no += 1;
            }
        }
    }
    assert!(yes > 5 && no > 5, "{yes} {no}");
}

#[test]
fn the_terrain_filter_compares_by_the_list_and_not_by_the_words() {
    // R35: o terreno "qualquer; pântano e imundície" é UM item da lista, e o filtro compara
    // item a item. A caixa com esse nome acha quem o tem, e a caixa "pântano" não acha quem
    // só o tem dentro desse item. O site atual separa por espaço e nunca acha a primeira
    // caixa; a diferença é a exceção nomeada `terreno: qualquer; pântano e imundície` do
    // roteiro dos filtros (`tools/site/hydration.mjs`, P2 da fatia 6), que hoje não age
    // porque o conteúdo fixado não tem essa caixa. Linhas sintéticas: não depende de `content/`.
    const COMPOSED: &str = "qualquer; pântano e imundície";
    let cards = vec![
        json!({"id": "a", "nome": "A", "ecologia": {"terreno": [COMPOSED]}}),
        json!({"id": "b", "nome": "B", "ecologia": {"terreno": ["pântano"]}}),
        json!({"id": "c", "nome": "C", "ecologia": {"terreno": [COMPOSED, "floresta"]}}),
        json!({"id": "d", "nome": "D"}),
    ];
    let rows = island_rows(&cards);
    let ask = |terrain: &str| {
        let f = CardFilters {
            terrains: vec![terrain.into()],
            ..CardFilters::default()
        };
        let by_row: Vec<&str> = rows
            .iter()
            .filter(|r| matches_row(r, &f))
            .map(|r| r.id.as_str())
            .collect();
        let by_card: Vec<&str> = cards
            .iter()
            .filter(|c| matches_filters(c, &f, true))
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(by_row, by_card, "{terrain:?}: a linha e o card dão igual");
        by_row.join(",")
    };
    assert_eq!(ask(COMPOSED), "a,c");
    assert_eq!(ask("pântano"), "b");
    assert_eq!(ask("floresta"), "c");
    assert_eq!(ask("imundície"), "");
    // as duas caixas marcadas juntas: o `ou` da lista
    let f = CardFilters {
        terrains: vec![COMPOSED.into(), "pântano".into()],
        ..CardFilters::default()
    };
    let both: Vec<&str> = rows
        .iter()
        .filter(|r| matches_row(r, &f))
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(both, ["a", "b", "c"]);
}
