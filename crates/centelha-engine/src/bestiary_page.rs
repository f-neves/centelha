//! O que a página do bestiário decide com regra na hora de listar: a busca, os
//! filtros, a ordem (com as criaturas fixadas no topo) e o limite de fixadas.
//! Port do script de `src/pages/bestiario.astro` (`apply`, `sortCards`, os
//! cliques de fixar) e dos atributos `data-*` que `BestaCard.astro` escreve em
//! cada ficha.
//!
//! A entrada é a criatura como o card a escreve (`monsters.json`, o que o
//! `bestiary_card` devolve). A tela (os checkboxes, o `display`, a montagem
//! preguiçosa das fichas adiadas, o `localStorage`) fica com quem chama.
//!
//! O código de origem mora num `<script>` ligado ao DOM e não tem como rodar
//! daqui; por isso não há referência gerada: a conferência é pelo texto da
//! fonte, por testes de unidade e por testes sobre o dado de `content/`.

use std::cmp::Ordering;

use serde_json::Value;

use crate::collate;
use crate::sheet::value::{to_js_string, to_number, truthy};

mod row;
pub use row::{CardRanks, CardRow, RankedCard, matches_row, sort_ranked, sort_ranks};

/// A chave do navegador em que a página guarda as criaturas fixadas
/// (`PIN_KEY`): uma lista de ids em JSON, na ordem em que foram fixadas. O site
/// atual usa a mesma chave (R26).
pub const PINS_STORAGE_KEY: &str = "centelha:bestiario:fixadas";

/// Quantas criaturas se fixam ao mesmo tempo (`PIN_MAX`).
pub const PINS_MAX: usize = 6;

/// A chave em que cada aparelho guarda qual das imagens de uma criatura está à
/// vista (`imagem-escolhida.ts`): um objeto com o `id` e o número da imagem.
pub const IMAGE_CHOICE_STORAGE_KEY: &str = "centelha:bestiario:imagem";

/// O que o clique no botão de fixar fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinChange {
    Added,
    Removed,
    /// Já há [`PINS_MAX`] fixadas: a página avisa e não muda nada.
    Full,
}

/// O clique em "fixar para comparar": fixa se a criatura não está fixada (até o
/// limite), desfixa se está.
pub fn toggle_pin(pins: &mut Vec<String>, id: &str) -> PinChange {
    match pins.iter().position(|p| p == id) {
        None if pins.len() >= PINS_MAX => PinChange::Full,
        None => {
            pins.push(id.to_owned());
            PinChange::Added
        }
        Some(i) => {
            pins.remove(i);
            PinChange::Removed
        }
    }
}

// ------------------------------------------------------------------ a busca

fn text_of(v: Option<&Value>) -> String {
    to_js_string(v)
}

/// O texto onde a busca procura (`data-txt`): nome, nome em inglês, conceito,
/// categoria, etiquetas, as Habilidades especiais (nome e descrição) e os
/// poderes, tudo em minúsculas. O que falta escreve como a fonte escreve
/// (`undefined`).
pub fn search_text(card: &Value) -> String {
    let join = |v: Option<&Value>, f: &dyn Fn(&Value) -> String| {
        v.and_then(Value::as_array)
            .map_or_default(|l| l.iter().map(f).collect::<Vec<_>>().join(" "))
    };
    let or_empty = |v: Option<&Value>| {
        if truthy(v) { text_of(v) } else { String::new() }
    };
    let tags = join(card.get("tags"), &|t| text_of(Some(t)));
    let specials = join(card.get("habilidadesEspeciais"), &|h| {
        format!("{} {}", text_of(h.get("nome")), text_of(h.get("descricao")))
    });
    let powers = join(card.get("poderes"), &|p| {
        if truthy(p.get("id")) {
            format!("{} {}", text_of(p.get("nome")), text_of(p.get("efeito")))
        } else {
            format!("{} {}", text_of(p.get("efeito")), text_of(p.get("alvo")))
        }
    });
    format!(
        "{} {} {} {} {} {} {}",
        text_of(card.get("nome")),
        or_empty(card.get("nomeIngles")),
        text_of(card.get("conceito")),
        or_empty(card.get("categoria")),
        tags,
        specials,
        powers
    )
    .to_lowercase()
}

// ------------------------------------------------------------- os filtros

/// Os filtros marcados na tela. Lista vazia ou campo vazio é "qualquer".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardFilters {
    /// O texto da busca (já sem as bordas em branco e em minúsculas).
    pub text: String,
    /// A Centelha, em texto (`"3"`); vazio é qualquer.
    pub spark: String,
    pub kinds: Vec<String>,
    pub sizes: Vec<String>,
    pub terrains: Vec<String>,
    pub climates: Vec<String>,
    /// O Caminho (Proeza); o filtro está desligado na página hoje.
    pub path: String,
    /// A Arte (Feitiçaria); o filtro está desligado na página hoje.
    pub art: String,
    /// "Só sem imagem" (desligado hoje); quem chama diz se o card tem imagem.
    pub only_without_image: bool,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map_or_default(|l| l.iter().map(|x| text_of(Some(x))).collect())
}

/// Os ids que `poderes` cita num campo (`caminho` das Proezas, `arte` das
/// Feitiçarias), sem repetir, na ordem.
fn powers_of(card: &Value, kind: &str, field: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in card
        .get("poderes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if p.get("tipo").and_then(Value::as_str) == Some(kind) && truthy(p.get(field)) {
            let id = text_of(p.get(field));
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// O `apply()` da página: a criatura passa nos filtros? (Quem está fixada
/// aparece mesmo assim, e o contador só conta quem passa: isso é de quem chama.)
/// `has_image` diz se a ficha tem imagem (a do índice ou a de `imagens`).
pub fn matches_filters(card: &Value, f: &CardFilters, has_image: bool) -> bool {
    let kind = if truthy(card.get("categoria")) {
        text_of(card.get("categoria"))
    } else {
        String::new()
    };
    let size = if truthy(card.get("tamanho")) {
        text_of(card.get("tamanho"))
    } else {
        String::new()
    };
    let spark = text_of(card.get("centelha"));
    let eco = card.get("ecologia");
    let terrains = strings(eco.and_then(|e| e.get("terreno")));
    let climates = strings(eco.and_then(|e| e.get("clima")));
    (f.kinds.is_empty() || f.kinds.contains(&kind))
        && (f.sizes.is_empty() || f.sizes.contains(&size))
        && (f.spark.is_empty() || spark == f.spark)
        && (!f.only_without_image || !has_image)
        && (f.terrains.is_empty() || f.terrains.iter().any(|t| terrains.contains(t)))
        && (f.climates.is_empty() || f.climates.iter().any(|t| climates.contains(t)))
        && (f.path.is_empty() || powers_of(card, "proeza", "caminho").contains(&f.path))
        && (f.art.is_empty() || powers_of(card, "feiticaria", "arte").contains(&f.art))
        && (f.text.is_empty() || search_text(card).contains(&f.text))
}

// -------------------------------------------------------------- a ordem

/// O critério do `<select id="ord-key">`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    EnglishName,
    Hp,
    Defense,
    Spark,
    Threat,
}

impl SortKey {
    /// O `value` do `<option>` (`nome`, `en`, `pv`, `defesa`, `centelha`, `ameaca`).
    pub fn id(self) -> &'static str {
        match self {
            SortKey::Name => "nome",
            SortKey::EnglishName => "en",
            SortKey::Hp => "pv",
            SortKey::Defense => "defesa",
            SortKey::Spark => "centelha",
            SortKey::Threat => "ameaca",
        }
    }

    pub fn from_id(id: &str) -> Option<SortKey> {
        [
            SortKey::Name,
            SortKey::EnglishName,
            SortKey::Hp,
            SortKey::Defense,
            SortKey::Spark,
            SortKey::Threat,
        ]
        .into_iter()
        .find(|k| k.id() == id)
    }

    /// O critério é um número (PV, Defesa, Centelha, Ameaça).
    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            SortKey::Hp | SortKey::Defense | SortKey::Spark | SortKey::Threat
        )
    }

    /// O sentido de partida ao trocar o critério: os números começam do maior
    /// (`-1`), os nomes do menor (`1`).
    pub fn default_direction(self) -> i32 {
        if self.is_numeric() { -1 } else { 1 }
    }
}

fn number_of(card: &Value, key: SortKey) -> f64 {
    let v = match key {
        SortKey::Hp => card.get("combate").and_then(|c| c.get("pv")),
        SortKey::Defense => card.get("combate").and_then(|c| c.get("defesa")),
        SortKey::Spark => card.get("centelha"),
        _ => card.get("ameaca"),
    };
    // `parseFloat(dataset[key] || '0')`: o que falta vale 0
    if truthy(v) { to_number(v) } else { 0.0 }
}

fn name_of(card: &Value, key: SortKey) -> String {
    match key {
        SortKey::EnglishName => {
            let en = card.get("nomeIngles");
            if truthy(en) {
                text_of(en)
            } else {
                text_of(card.get("nome"))
            }
        }
        _ => text_of(card.get("nome")),
    }
}

/// O `sortCards()` da página: as fixadas primeiro, na ordem em que foram
/// fixadas; o resto pelo critério, no sentido `direction` (1 cresce, -1
/// decresce), com a colação `pt` sem acento nem caixa nos nomes; o empate vai
/// pelo nome de A a Z, e o que ainda empata fica na ordem de entrada.
pub fn sort_cards(cards: &mut [&Value], key: SortKey, direction: i32, pins: &[String]) {
    let id = |c: &Value| text_of(c.get("id"));
    let dir = f64::from(direction);
    cards.sort_by(|a, b| {
        let pa = pins.iter().position(|p| *p == id(a));
        let pb = pins.iter().position(|p| *p == id(b));
        if pa.is_some() || pb.is_some() {
            return match (pa, pb) {
                (None, _) => Ordering::Greater,
                (_, None) => Ordering::Less,
                (Some(x), Some(y)) => x.cmp(&y),
            };
        }
        let cmp = if key.is_numeric() {
            (number_of(a, key) - number_of(b, key)) * dir
        } else {
            match collate::compare_base(&name_of(a, key), &name_of(b, key)) {
                Ordering::Less => -dir,
                Ordering::Equal => 0.0,
                Ordering::Greater => dir,
            }
        };
        if cmp < 0.0 {
            Ordering::Less
        } else if cmp > 0.0 {
            Ordering::Greater
        } else {
            collate::compare_base(&text_of(a.get("nome")), &text_of(b.get("nome")))
        }
    });
}

// ------------------------------------------------- as opções dos filtros

/// O nome que o filtro de terreno mostra: a tabela do site atual (as chaves em
/// inglês de uma versão antiga do dado) e, quando a chave não está nela (todo
/// o dado de hoje, que já vem em português), a própria chave.
pub fn terrain_label(key: &str) -> &str {
    match key {
        "Cold" => "Gélido",
        "Desert" => "Deserto",
        "Forest" => "Floresta",
        "Jungle" => "Selva",
        "Mountain" => "Montanha",
        "Plains" => "Planície",
        "Swamp" => "Pântano",
        "Underground" => "Subterrâneo",
        "Urban" => "Urbano",
        "Water" => "Aquático",
        "Coast" => "Litoral",
        "Sky" => "Céu",
        "Ruins" => "Ruínas",
        "Any" => "Qualquer",
        other => other,
    }
}

/// O nome que o filtro de clima mostra (como [`terrain_label`]).
pub fn climate_label(key: &str) -> &str {
    match key {
        "Cold" => "Frio",
        "Temperate" => "Temperado",
        "Tropical" => "Tropical",
        "Extraplanar" => "Extraplanar",
        other => other,
    }
}

/// A régua de tamanho (D-141), do menor ao maior (`PORTES`).
pub const SIZE_RULER: [&str; 8] = [
    "Minúsculo",
    "Miúdo",
    "Pequeno",
    "Médio",
    "Grande",
    "Enorme",
    "Imenso",
    "Colossal",
];

/// A posição de um tamanho na régua (de 1), ou 99 para o que está fora dela:
/// `(PORTES.indexOf(p) + 1 || 99)`.
pub fn size_rank(size: &str) -> usize {
    SIZE_RULER
        .iter()
        .position(|s| *s == size)
        .map_or(99, |i| i + 1)
}

/// As opções dos filtros, colhidas das criaturas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilterOptions {
    /// Os tipos de criatura, de A a Z (`localeCompare('pt')`).
    pub kinds: Vec<String>,
    /// Os tamanhos na ordem da régua; o que está fora dela vai para o fim.
    pub sizes: Vec<String>,
    /// Chave e nome de cada terreno, pelo nome.
    pub terrains: Vec<(String, String)>,
    /// Chave e nome de cada clima, pelo nome.
    pub climates: Vec<(String, String)>,
    /// Os valores de Centelha que existem no dado, sem repetir, do menor ao maior (o
    /// `centelhasUsadas` da página: hoje 0 a 7, 9 e 10, e o Tarrasque tem 10).
    pub sparks: Vec<f64>,
}

fn unique(list: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in list {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// As opções dos filtros de tipo, tamanho, terreno e clima: cada valor que
/// existe no dado, sem repetir. Valor novo no dado vira opção nova.
pub fn filter_options(cards: &[Value]) -> FilterOptions {
    let field = |k: &'static str| {
        cards
            .iter()
            .filter(move |c| truthy(c.get(k)))
            .map(move |c| text_of(c.get(k)))
    };
    let eco = |k: &'static str| {
        cards
            .iter()
            .flat_map(move |c| strings(c.get("ecologia").and_then(|e| e.get(k))))
    };
    let labelled = |keys: Vec<String>, label: fn(&str) -> &str| {
        let mut v: Vec<(String, String)> = keys
            .into_iter()
            .map(|k| {
                let name = label(&k).to_owned();
                (k, name)
            })
            .collect();
        v.sort_by(|a, b| collate::compare(&a.1, &b.1));
        v
    };
    let mut kinds = unique(field("categoria"));
    kinds.sort_by(|a, b| collate::compare(a, b));
    let mut sizes = unique(field("tamanho"));
    sizes.sort_by_key(|s| size_rank(s));
    // `[...new Set(i.centelha).filter(n => n != null)].sort((a, b) => a - b)`: só os números
    let mut sparks: Vec<f64> = Vec::new();
    for spark in cards.iter().filter_map(|c| c.get("centelha")?.as_f64()) {
        if !sparks.contains(&spark) {
            sparks.push(spark);
        }
    }
    sparks.sort_by(f64::total_cmp);
    FilterOptions {
        kinds,
        sizes,
        terrains: labelled(unique(eco("terreno")), terrain_label),
        climates: labelled(unique(eco("clima")), climate_label),
        sparks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(id: &str, name: &str, hp: f64) -> Value {
        json!({"id": id, "nome": name, "combate": {"pv": hp, "defesa": 10}, "centelha": 0, "ameaca": 1})
    }

    #[test]
    fn pins_stop_at_the_limit_and_toggle_off() {
        // o `PIN_MAX` da página
        assert_eq!(PINS_MAX, 6);
        let mut pins: Vec<String> = Vec::new();
        for i in 0..PINS_MAX {
            assert_eq!(toggle_pin(&mut pins, &format!("c{i}")), PinChange::Added);
        }
        assert_eq!(toggle_pin(&mut pins, "extra"), PinChange::Full);
        assert_eq!(pins.len(), PINS_MAX);
        assert_eq!(toggle_pin(&mut pins, "c2"), PinChange::Removed);
        assert_eq!(toggle_pin(&mut pins, "extra"), PinChange::Added);
        assert_eq!(pins.last().unwrap(), "extra");
    }

    #[test]
    fn the_search_text_joins_the_fields_in_lowercase() {
        let c = json!({
            "nome": "Goblin", "nomeIngles": "Goblin", "conceito": "Ladrão", "categoria": "humanoide",
            "tags": ["Tribo", "Noite"],
            "habilidadesEspeciais": [{"nome": "Faro", "descricao": "Sente CHEIRO"}],
            "poderes": [{"id": "a", "nome": "Mordida", "efeito": "dói"}, {"efeito": "sopro", "alvo": "cone"}],
        });
        assert_eq!(
            search_text(&c),
            "goblin goblin ladrão humanoide tribo noite faro sente cheiro mordida dói sopro cone"
        );
        // o que falta: o texto da falta, como a fonte o escreve
        assert_eq!(search_text(&json!({"nome": "X"})), "x  undefined    ");
    }

    #[test]
    fn the_filters_work_like_the_page() {
        let c = json!({
            "id": "a", "nome": "Goblin", "categoria": "humanoide", "tamanho": "Pequeno", "centelha": 2,
            "ecologia": {"terreno": ["floresta"], "clima": ["temperado"]},
            "conceito": "x", "tags": [],
        });
        let f = |g: &dyn Fn(&mut CardFilters)| {
            let mut f = CardFilters::default();
            g(&mut f);
            matches_filters(&c, &f, true)
        };
        assert!(f(&|_| {}));
        assert!(f(&|f| f.kinds = vec!["humanoide".into(), "fada".into()]));
        assert!(!f(&|f| f.kinds = vec!["fada".into()]));
        assert!(f(&|f| f.spark = "2".into()));
        assert!(!f(&|f| f.spark = "3".into()));
        assert!(f(
            &|f| f.terrains = vec!["deserto".into(), "floresta".into()]
        ));
        assert!(!f(&|f| f.climates = vec!["frio".into()]));
        assert!(f(&|f| f.text = "gob".into()));
        assert!(!f(&|f| f.text = "troll".into()));
        assert!(!f(&|f| f.only_without_image = true));
    }

    #[test]
    fn the_order_puts_pinned_first_and_breaks_ties_by_name() {
        let cards = [
            card("a", "Árvore", 10.0),
            // o Cão vem antes do Boi na entrada: o empate de PV tem de desfazer isso
            card("c", "Cão", 30.0),
            card("b", "Boi", 30.0),
            card("d", "Dragão", 20.0),
        ];
        let mut list: Vec<&Value> = cards.iter().collect();
        sort_cards(&mut list, SortKey::Hp, -1, &[]);
        let ids = |l: &[&Value]| {
            l.iter()
                .map(|c| c["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&list), ["b", "c", "d", "a"]);
        sort_cards(&mut list, SortKey::Hp, 1, &[]);
        assert_eq!(ids(&list), ["a", "d", "b", "c"]);
        sort_cards(&mut list, SortKey::Name, 1, &["d".into(), "a".into()]);
        assert_eq!(ids(&list), ["d", "a", "b", "c"]);
        sort_cards(&mut list, SortKey::Name, -1, &[]);
        assert_eq!(ids(&list), ["d", "c", "b", "a"]);
    }

    #[test]
    fn the_sparks_are_the_numbers_that_exist_sorted_without_repeats() {
        let cards = [
            json!({"centelha": 3}),
            json!({"centelha": 0}),
            json!({"centelha": 10}),
            json!({"centelha": 3}),
            json!({"centelha": 2.5}),
            // sem Centelha, nula ou que não é número: fora (o `n != null` e a ordem numérica)
            json!({"centelha": null}),
            json!({}),
            json!({"centelha": "7"}),
            json!({"centelha": 9}),
            json!({"centelha": -0.0}),
        ];
        assert_eq!(filter_options(&cards).sparks, [-0.0, 2.5, 3.0, 9.0, 10.0]);
        assert_eq!(filter_options(&[]).sparks, Vec::<f64>::new());
    }

    #[test]
    fn the_size_ruler_comes_first_and_the_rest_last() {
        let cards = [
            json!({"tamanho": "Grande"}),
            json!({"tamanho": "Miúdo"}),
            json!({"tamanho": "Gigantesco"}),
            json!({"tamanho": "Grande"}),
            json!({"tamanho": "Minúsculo"}),
        ];
        assert_eq!(
            filter_options(&cards).sizes,
            ["Minúsculo", "Miúdo", "Grande", "Gigantesco"]
        );
        assert_eq!(size_rank("Médio"), 4);
        assert_eq!(size_rank("?"), 99);
    }
}
