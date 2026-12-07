//! A linha do card, a que o gerador escreve nos atributos `data-*` e a ilha da página
//! lê de volta, e os ranks de ordem.
//!
//! O gerador chama [`CardRow::from_card`] e [`sort_ranks`] (os dois leem a criatura como
//! `serde_json::Value`) e escreve [`CardRow::attributes`] e [`CardRanks::attributes`]. A
//! ilha lê os atributos com [`CardRow::from_attributes`] e [`CardRanks::from_attributes`] e
//! chama [`matches_row`] e [`sort_ranked`]. **Nada que a ilha chama toca `serde_json`, o
//! `collate` ou o `bestiary_card`**: o tipo e as funções da ilha trabalham só com texto,
//! números e vetores. Os nomes dos atributos moram aqui, num lugar só, para o gerador e a
//! ilha não divergirem.
//!
//! # Os ranks
//!
//! O `sort_cards` ordena por `(critério × sentido, nome A a Z)`, e o desempate por nome
//! **não** inverte com o sentido: dois cards com o mesmo PV ficam em ordem alfabética nos
//! dois sentidos. Então a ordem decrescente não é a crescente ao contrário, e um rank
//! único por critério não basta. A solução são sete números por criatura:
//!
//! - um **rank denso por critério** (`by_key`): criaturas iguais no critério têm o mesmo
//!   rank (no critério de nome, "iguais" é o `compare_base`: "Cão" e "cao" empatam);
//! - um **rank de desempate** (`tie`): a posição da criatura na ordem de nome A a Z, com
//!   a ordem de chegada para o que ainda empata.
//!
//! A ordem é `(rank do critério × sentido, rank de desempate)`, como no `sort_cards`. As
//! fixadas entram na frente, na ordem em que foram fixadas, e o resto segue o rank:
//! exatamente o que o `sort_cards` faz com a lista de fixadas.
//!
//! Precondição do gerador: os números do card são finitos (`NaN` empata com tudo no
//! `sort_cards`, e a ordem deixa de ser uma ordem), e nenhum valor de terreno ou de clima
//! tem `|` (o atributo os separa por ele). O dado de `content/` cumpre as duas, e o teste
//! confere.

use std::cmp::Ordering;

use serde_json::Value;

use super::{
    CardFilters, SortKey, collate, name_of, number_of, powers_of, search_text, strings, text_of,
};
use crate::js::number_to_string;
use crate::sheet::value::truthy;
use crate::small_sort::insertion_sort_by;

/// Os seis critérios, na ordem dos ranks.
const KEYS: [SortKey; 6] = [
    SortKey::Name,
    SortKey::EnglishName,
    SortKey::Hp,
    SortKey::Defense,
    SortKey::Spark,
    SortKey::Threat,
];

fn key_index(key: SortKey) -> usize {
    match key {
        SortKey::Name => 0,
        SortKey::EnglishName => 1,
        SortKey::Hp => 2,
        SortKey::Defense => 3,
        SortKey::Spark => 4,
        SortKey::Threat => 5,
    }
}

// ----------------------------------------------------------------- a linha

/// A linha de uma criatura: o que o filtro e a ordem leem do card, como o gerador o
/// escreve nos atributos `data-*` (os mesmos nomes de `BestaCard.astro`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CardRow {
    /// O `id` do elemento.
    pub id: String,
    /// `data-tipo`: a categoria (vazio sem categoria).
    pub kind: String,
    /// `data-porte`: o tamanho (vazio sem tamanho).
    pub size: String,
    /// `data-centelha`: a Centelha, em texto (`"3"`).
    pub spark: String,
    /// `data-terreno`: os terrenos, separados por `|`.
    pub terrains: String,
    /// `data-clima`: os climas, separados por `|`.
    pub climates: String,
    /// `data-caminhos`: os Caminhos das Proezas, separados por espaço.
    pub paths: String,
    /// `data-artes`: as Artes das Feitiçarias, separadas por espaço.
    pub arts: String,
    /// `data-txt`: o texto da busca, em minúsculas (`search_text`).
    pub text: String,
    /// `data-nome`.
    pub name: String,
    /// `data-en`: o nome em inglês (o nome, sem ele).
    pub english_name: String,
    /// `data-pv`, em texto: o número é lido por [`CardRow::hp`] (o texto não passa por
    /// `parseFloat` na ilha, que lê os ranks e não os números: a conta de ler um `f64` do
    /// texto pesa uns 20 KB com gzip no WebAssembly).
    pub hp_text: String,
    /// `data-defesa`, em texto (ver `hp_text`).
    pub defense_text: String,
    /// `data-ameaca`, em texto (ver `hp_text`).
    pub threat_text: String,
    /// A criatura tem imagem (`data-semimg` vazio): o inverso do filtro "só sem imagem".
    pub has_image: bool,
}

impl CardRow {
    pub const ID: &'static str = "id";
    pub const KIND: &'static str = "data-tipo";
    pub const SIZE: &'static str = "data-porte";
    pub const SPARK: &'static str = "data-centelha";
    pub const TERRAINS: &'static str = "data-terreno";
    pub const CLIMATES: &'static str = "data-clima";
    pub const PATHS: &'static str = "data-caminhos";
    pub const ARTS: &'static str = "data-artes";
    pub const TEXT: &'static str = "data-txt";
    pub const NAME: &'static str = "data-nome";
    pub const ENGLISH_NAME: &'static str = "data-en";
    pub const HP: &'static str = "data-pv";
    pub const DEFENSE: &'static str = "data-defesa";
    pub const THREAT: &'static str = "data-ameaca";
    /// `"1"` quando a criatura não tem imagem, vazio quando tem.
    pub const WITHOUT_IMAGE: &'static str = "data-semimg";

    /// Todos os atributos da linha, na ordem em que [`CardRow::attributes`] os devolve.
    pub const ATTRIBUTES: [&'static str; 15] = [
        Self::ID,
        Self::KIND,
        Self::SIZE,
        Self::SPARK,
        Self::TERRAINS,
        Self::CLIMATES,
        Self::PATHS,
        Self::ARTS,
        Self::TEXT,
        Self::NAME,
        Self::ENGLISH_NAME,
        Self::HP,
        Self::DEFENSE,
        Self::THREAT,
        Self::WITHOUT_IMAGE,
    ];

    /// A linha de um card (só para o gerador). `has_image`: a criatura tem imagem (a do
    /// índice ou a de `imagens`), como no filtro "só sem imagem".
    pub fn from_card(card: &Value, has_image: bool) -> CardRow {
        let list = |v: Option<&Value>, sep: &str| strings(v).join(sep);
        let eco = card.get("ecologia");
        CardRow {
            id: text_of(card.get("id")),
            kind: if truthy(card.get("categoria")) {
                text_of(card.get("categoria"))
            } else {
                String::new()
            },
            size: if truthy(card.get("tamanho")) {
                text_of(card.get("tamanho"))
            } else {
                String::new()
            },
            spark: text_of(card.get("centelha")),
            terrains: list(eco.and_then(|e| e.get("terreno")), "|"),
            climates: list(eco.and_then(|e| e.get("clima")), "|"),
            paths: powers_of(card, "proeza", "caminho").join(" "),
            arts: powers_of(card, "feiticaria", "arte").join(" "),
            text: search_text(card),
            name: text_of(card.get("nome")),
            english_name: name_of(card, SortKey::EnglishName),
            hp_text: number_to_string(number_of(card, SortKey::Hp)),
            defense_text: number_to_string(number_of(card, SortKey::Defense)),
            threat_text: number_to_string(number_of(card, SortKey::Threat)),
            has_image,
        }
    }

    /// Os atributos que o gerador escreve no card, na ordem de [`CardRow::ATTRIBUTES`].
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        vec![
            (Self::ID, self.id.clone()),
            (Self::KIND, self.kind.clone()),
            (Self::SIZE, self.size.clone()),
            (Self::SPARK, self.spark.clone()),
            (Self::TERRAINS, self.terrains.clone()),
            (Self::CLIMATES, self.climates.clone()),
            (Self::PATHS, self.paths.clone()),
            (Self::ARTS, self.arts.clone()),
            (Self::TEXT, self.text.clone()),
            (Self::NAME, self.name.clone()),
            (Self::ENGLISH_NAME, self.english_name.clone()),
            (Self::HP, self.hp_text.clone()),
            (Self::DEFENSE, self.defense_text.clone()),
            (Self::THREAT, self.threat_text.clone()),
            (
                Self::WITHOUT_IMAGE,
                if self.has_image { "" } else { "1" }.to_owned(),
            ),
        ]
    }

    /// A linha lida dos atributos do card (para a ilha). Aceita os pares (nome, valor)
    /// em qualquer ordem e ignora os nomes que não são da linha. O que falta vale vazio
    /// (e o número que falta ou vem vazio vale 0 em [`CardRow::hp`] e nas outras contas).
    pub fn from_attributes<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> CardRow {
        let mut row = CardRow {
            has_image: true,
            ..CardRow::default()
        };
        for (name, value) in pairs {
            match name {
                Self::ID => value.clone_into(&mut row.id),
                Self::KIND => value.clone_into(&mut row.kind),
                Self::SIZE => value.clone_into(&mut row.size),
                Self::SPARK => value.clone_into(&mut row.spark),
                Self::TERRAINS => value.clone_into(&mut row.terrains),
                Self::CLIMATES => value.clone_into(&mut row.climates),
                Self::PATHS => value.clone_into(&mut row.paths),
                Self::ARTS => value.clone_into(&mut row.arts),
                Self::TEXT => value.clone_into(&mut row.text),
                Self::NAME => value.clone_into(&mut row.name),
                Self::ENGLISH_NAME => value.clone_into(&mut row.english_name),
                Self::HP => value.clone_into(&mut row.hp_text),
                Self::DEFENSE => value.clone_into(&mut row.defense_text),
                Self::THREAT => value.clone_into(&mut row.threat_text),
                Self::WITHOUT_IMAGE => row.has_image = value != "1",
                _ => {}
            }
        }
        row
    }

    /// O PV como número (o `parseFloat(data-pv || '0')` da ordem). Só o gerador e os testes
    /// o pedem: a ilha ordena pelos ranks.
    pub fn hp(&self) -> f64 {
        number_of_text(&self.hp_text)
    }

    /// A Defesa como número (ver [`CardRow::hp`]).
    pub fn defense(&self) -> f64 {
        number_of_text(&self.defense_text)
    }

    /// A Ameaça como número (ver [`CardRow::hp`]).
    pub fn threat(&self) -> f64 {
        number_of_text(&self.threat_text)
    }

    /// A Centelha como número (o `parseFloat(data-centelha || '0')` da ordem).
    pub fn spark_number(&self) -> f64 {
        number_of_text(&self.spark)
    }
}

/// `parseFloat(texto || '0')`.
fn number_of_text(text: &str) -> f64 {
    parse_float(if text.is_empty() { "0" } else { text })
}

/// O `parseFloat` do JavaScript: espaços do início, sinal, `Infinity` ou o maior prefixo
/// que é um número decimal; sem prefixo, `NaN`.
fn parse_float(text: &str) -> f64 {
    let t = text.trim_start();
    let (negative, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let sign = |v: f64| if negative { -v } else { v };
    if rest.starts_with("Infinity") {
        return sign(f64::INFINITY);
    }
    let b = rest.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut end = digits(0);
    let mut any = end > 0;
    if b.get(end) == Some(&b'.') {
        let frac = digits(end + 1);
        any |= frac > 0;
        end += 1 + frac;
    }
    if !any {
        return f64::NAN;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let sign_len = usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
        let exp = digits(end + 1 + sign_len);
        if exp > 0 {
            end += 1 + sign_len + exp;
        }
    }
    sign(rest[..end].parse().unwrap_or(f64::NAN))
}

// -------------------------------------------------------------- o filtro

/// O `apply()` da página sobre a linha: o mesmo resultado de `matches_filters` sobre o
/// card de onde a linha saiu. Quem está fixada aparece mesmo assim, e o contador só conta
/// quem passa: isso é de quem chama.
pub fn matches_row(row: &CardRow, f: &CardFilters) -> bool {
    let listed = |joined: &str, sep: char, wanted: &str| joined.split(sep).any(|x| x == wanted);
    (f.kinds.is_empty() || f.kinds.contains(&row.kind))
        && (f.sizes.is_empty() || f.sizes.contains(&row.size))
        && (f.spark.is_empty() || row.spark == f.spark)
        && (!f.only_without_image || !row.has_image)
        && (f.terrains.is_empty() || f.terrains.iter().any(|t| listed(&row.terrains, '|', t)))
        && (f.climates.is_empty() || f.climates.iter().any(|t| listed(&row.climates, '|', t)))
        && (f.path.is_empty() || listed(&row.paths, ' ', &f.path))
        && (f.art.is_empty() || listed(&row.arts, ' ', &f.art))
        && (f.text.is_empty() || row.text.contains(&f.text))
}

// -------------------------------------------------------------- os ranks

/// Os ranks de ordem de uma criatura (ver o texto do módulo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardRanks {
    /// O rank denso em cada critério, na ordem de `Name`, `EnglishName`, `Hp`, `Defense`,
    /// `Spark` e `Threat`.
    pub by_key: [u32; 6],
    /// A posição na ordem de nome A a Z, o desempate de todos os critérios.
    pub tie: u32,
}

impl CardRanks {
    /// Os atributos dos ranks, na ordem de [`CardRanks::attributes`]: um por critério e o
    /// desempate.
    pub const ATTRIBUTES: [&'static str; 7] = [
        "data-ord-nome",
        "data-ord-en",
        "data-ord-pv",
        "data-ord-defesa",
        "data-ord-centelha",
        "data-ord-ameaca",
        "data-ord-desempate",
    ];

    /// Os atributos que o gerador escreve no card.
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        Self::ATTRIBUTES
            .iter()
            .zip(self.by_key.iter().chain(std::iter::once(&self.tie)))
            .map(|(name, rank)| (*name, rank.to_string()))
            .collect()
    }

    /// Os ranks lidos dos atributos do card (para a ilha). O que falta ou não é número
    /// vale 0.
    pub fn from_attributes<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> CardRanks {
        let mut ranks = CardRanks::default();
        for (name, value) in pairs {
            let Some(i) = Self::ATTRIBUTES.iter().position(|a| *a == name) else {
                continue;
            };
            let rank = value.trim().parse().unwrap_or(0);
            match ranks.by_key.get_mut(i) {
                Some(slot) => *slot = rank,
                None => ranks.tie = rank,
            }
        }
        ranks
    }

    /// A ordem de duas criaturas pelo critério e pelo sentido (`1` cresce, `-1` decresce,
    /// `0` ignora o critério), sem as fixadas: `(rank × sentido, desempate)`.
    pub fn compare(&self, other: &CardRanks, key: SortKey, direction: i32) -> Ordering {
        let i = key_index(key);
        let by_key = self.by_key[i].cmp(&other.by_key[i]);
        let by_key = match direction.signum() {
            1 => by_key,
            -1 => by_key.reverse(),
            _ => Ordering::Equal,
        };
        by_key.then_with(|| self.tie.cmp(&other.tie))
    }
}

/// A comparação de dois cards num critério, a do `sort_cards` antes do sentido.
fn compare_by(a: &Value, b: &Value, key: SortKey) -> Ordering {
    if key.is_numeric() {
        number_of(a, key)
            .partial_cmp(&number_of(b, key))
            .unwrap_or(Ordering::Equal)
    } else {
        collate::compare_base(&name_of(a, key), &name_of(b, key))
    }
}

/// Os ranks de todas as criaturas da lista (só para o gerador). A lista vem na ordem em
/// que as criaturas chegam ao `sort_cards` (a ordem de nome A a Z da página): é a ordem
/// que desempata o que ainda empata.
pub fn sort_ranks(cards: &[&Value]) -> Vec<CardRanks> {
    let mut ranks = vec![CardRanks::default(); cards.len()];
    for key in KEYS {
        let mut order: Vec<usize> = (0..cards.len()).collect();
        order.sort_by(|&a, &b| compare_by(cards[a], cards[b], key));
        let mut rank = 0u32;
        for (position, &i) in order.iter().enumerate() {
            if position > 0 && compare_by(cards[order[position - 1]], cards[i], key).is_ne() {
                rank += 1;
            }
            ranks[i].by_key[key_index(key)] = rank;
        }
    }
    let mut by_name: Vec<usize> = (0..cards.len()).collect();
    by_name.sort_by(|&a, &b| {
        collate::compare_base(
            &text_of(cards[a].get("nome")),
            &text_of(cards[b].get("nome")),
        )
    });
    for (position, &i) in by_name.iter().enumerate() {
        ranks[i].tie = u32::try_from(position).unwrap_or(u32::MAX);
    }
    ranks
}

/// Uma criatura na lista que a ilha ordena: o `id` do elemento e os ranks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedCard<'a> {
    pub id: &'a str,
    pub ranks: CardRanks,
}

/// O `sortCards()` da página sobre os ranks: as fixadas primeiro, na ordem em que foram
/// fixadas; o resto pelo critério e o sentido, com o desempate por nome. A mesma ordem de
/// `sort_cards` sobre os cards de onde os ranks saíram. Estável, por inserção: a lista é
/// a do bestiário (limitada pelo domínio), e a ilha não leva a ordenação genérica do std.
pub fn sort_ranked(cards: &mut [RankedCard<'_>], key: SortKey, direction: i32, pins: &[String]) {
    let pin_of = |id: &str| pins.iter().position(|p| p == id);
    insertion_sort_by(cards, |a, b| {
        let order = match (pin_of(a.id), pin_of(b.id)) {
            (None, None) => a.ranks.compare(&b.ranks, key, direction),
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(x), Some(y)) => x.cmp(&y),
        };
        order.is_gt()
    });
}

#[cfg(test)]
mod tests {
    use super::parse_float;

    #[test]
    fn parse_float_follows_javascript() {
        for (text, want) in [
            ("12", 12.0),
            ("12abc", 12.0),
            ("  7", 7.0),
            ("+7", 7.0),
            ("-7.5", -7.5),
            (".5", 0.5),
            ("5.", 5.0),
            ("1e3", 1000.0),
            ("1e+3x", 1000.0),
            ("1.5e-2", 0.015),
            ("1e", 1.0),
            ("1e+", 1.0),
            ("0x10", 0.0),
            ("Infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
            ("1e21", 1e21),
        ] {
            assert_eq!(parse_float(text), want, "{text:?}");
        }
        for text in ["", "-", ".", "abc", "e3", "+", "--1", "undefined", "NaN"] {
            assert!(parse_float(text).is_nan(), "{text:?}");
        }
        assert_eq!(parse_float("-0").to_bits(), (-0.0f64).to_bits());
    }
}
