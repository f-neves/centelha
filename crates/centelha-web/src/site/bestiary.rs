//! A página `bestiario/`: o esqueleto e o card fechado (fatias 1 e 2).
//!
//! Port do `BestaCard.astro` e da lista de `src/pages/bestiario.astro` do site
//! atual. O gerador lê as fontes de `content/data/bestiario/`, roda o
//! `bestiary_card` do motor (a mesma visão do `monsters.json`) e escreve, em
//! cada card, a arte, a Ameaça, a Centelha, o nome, os selos, o porte, o
//! deslocamento, a descrição, o `dl.besta-stats`, a nota da linha de PV e a
//! linha "Com o equipamento" (fatia 1); e, abaixo do topo, Fraqueza, Resiste
//! e Imune, os Atributos, a Vontade, a Aparência, as Virtudes, o Veneno, os
//! ataques, os poderes naturais, o Como luta e os Sentidos (fatia 2), com o
//! HTML e as classes do card do site atual. Nenhum número é feito aqui: os do
//! card vêm do motor, e os textos do `card_text`. Os espaços entre as partes
//! seguem os que o Astro deixa no HTML, para o texto sair igual.
//!
//! Como no site atual, as 40 primeiras criaturas vão abertas e as outras
//! dentro de `<template class="besta-adiada">` (o texto continua no HTML para
//! a busca e a Prova 1; quem as monta é a ilha, numa fatia seguinte). O
//! rodapé e os `<template>` dos cartões ficam para a fatia 3: o lugar deles é
//! o fim do `.besta-corpo`.
//!
//! O botão de fixar entrou com a ilha dos filtros (fatia 6). O visor, o
//! cartão flutuante e o voltar ao topo entraram na fatia 7: a arte leva
//! `data-full`, `data-nome` e `data-legenda`. O carrossel veio na fatia 8: a
//! criatura com duas imagens ou mais no índice leva a lupa, o selo
//! "N imagens", o `title` que promete o clique na arte e o `data-galeria`, e
//! a página, a caixa `#galeria` e os botões de andar entre criaturas.

use std::fmt::Write as _;
use std::path::Path;

use centelha_data::bestiary::HpLine;
use centelha_data::bestiary_images::{BestiaryImages, DEFAULT_STYLE, MAX_CAROUSEL};
use centelha_engine::bestiary_card::{
    CardTables, bestiary_card, card_mass, hp_line_in_zone, pool_with_penalty,
};
use centelha_engine::bestiary_page::{
    CardRow, climate_label, filter_options, sort_ranks, terrain_label,
};
use centelha_engine::card_text::{self, ClassMark};
use centelha_engine::creature::Tables;
use centelha_engine::js;
use leptos::prelude::*;
use leptos::serde_json::Value;
use leptos::tachys::html::attribute::any_attribute;

use super::SiteError;
use super::mesas_page::PACKAGE_FAILED_TEXT;
use super::pages::Spark;
use super::pkg_names::CRIATURAS_PKG_NAME;
use crate::bestiary_mount::{BestiaryMount, OLD_IDS_ID};

pub mod foot;
pub mod top;

/// Quantas criaturas vão abertas na página; as outras, em `<template>`.
pub const OPEN_CARDS: usize = 40;

/// As da primeira fileira (três colunas na tela larga) carregam a imagem sem
/// esperar a rolagem (ADR 0006, item 2); as outras, com `loading="lazy"`.
const EAGER_CARDS: usize = 3;

/// A pasta das imagens do carrossel (`NOME_PASTA_GALERIA`).
pub const GALLERY_DIR: &str = "bestiario-galeria";

/// As pastas de `content/public/` que a página usa e que o gerador copia.
pub const IMAGE_DIRS: [&str; 2] = ["bestiario", GALLERY_DIR];

/// A arte de um card.
#[derive(Debug, Clone)]
pub struct Art {
    pub src: String,
    pub width: u32,
    pub height: u32,
    /// O `srcset` e os `sizes`, só da imagem do índice.
    pub srcset: Option<(String, String)>,
    /// A legenda da imagem do índice (`data-legenda`, o `alt` do visor).
    pub caption: Option<String>,
    /// A criatura tem duas imagens ou mais no índice: o `data-galeria` (o
    /// JSON que o carrossel lê) e quantas são. O clique na arte abre o
    /// carrossel (fatia 8).
    pub gallery: Option<(String, usize)>,
}

/// O `data-galeria` do `BestaCard.astro`: `{ base, total, itens }`, com cada
/// item como `[arquivo, mini, legenda, sexo]` (o sexo `null` quando a imagem
/// não diz), no formato do `JSON.stringify`.
fn gallery_json(base: &str, all: &[centelha_data::bestiary_images::CreatureImage]) -> String {
    let items: Vec<Value> = all
        .iter()
        .map(|x| {
            Value::Array(vec![
                Value::from(x.file.as_str()),
                Value::from(x.thumbnail.as_str()),
                Value::from(x.caption.as_str()),
                x.sex.map_or(Value::Null, |s| Value::from(s.id())),
            ])
        })
        .collect();
    let mut out = String::from("{\"base\":");
    out.push_str(&Value::from(base).to_string());
    let _ = write!(out, ",\"total\":{},\"itens\":", all.len());
    out.push_str(&Value::Array(items).to_string());
    out.push('}');
    out
}

/// Uma linha do `dl.besta-stats`: o rótulo, o valor (pedaços de texto e de
/// `<small>`) e o `title` da linha.
#[derive(Debug, Clone)]
pub struct Stat {
    pub label: &'static str,
    pub value: Vec<Piece>,
    pub title: Option<&'static str>,
}

/// Um pedaço do valor: texto corrido ou miúdo (`<small>`).
#[derive(Debug, Clone)]
pub enum Piece {
    Text(String),
    Small(String),
}

/// O topo de um card, pronto para desenhar.
#[derive(Debug, Clone)]
pub struct CardTop {
    pub id: String,
    pub name: String,
    pub english_name: Option<String>,
    pub art: Option<Art>,
    pub threat: u32,
    pub spark: String,
    pub has_spark: bool,
    pub panel: String,
    pub category: Option<String>,
    pub terrains: Vec<String>,
    pub climates: Vec<String>,
    pub no_image: bool,
    /// O tamanho, a medida e o peso.
    pub size: Option<(String, String, String)>,
    pub second_size: Option<String>,
    pub locomotion: Vec<String>,
    pub description: Option<String>,
    pub stats: Vec<Stat>,
    pub hp_note: String,
    pub worn: Option<String>,
    /// O resto do card fechado (fatia 2).
    pub rest: CardRest,
    /// O seletor de Forma, as outras formas, o rodapé e os cartões (fatia 3).
    pub foot: foot::CardFoot,
    /// Os atributos do `<article>` que o filtro e a ordem leem (fatia 4): os 15
    /// do `CardRow` e os `data-ord-*` do `CardRanks`, sem nenhum escrito à mão.
    pub attributes: Vec<(&'static str, String)>,
}

/// Uma linha de elemento (Fraqueza, Resiste, Imune): o rótulo, o `title`, a
/// classe dos selos e os elementos por extenso.
#[derive(Debug, Clone)]
pub struct ElementLine {
    pub label: &'static str,
    pub title: &'static str,
    pub class: &'static str,
    pub elements: Vec<String>,
}

/// Um ataque do card fechado.
#[derive(Debug, Clone)]
pub struct Attack {
    pub name: String,
    /// `None` quando o ataque não tem jogada (área).
    pub pool: Option<String>,
    /// O pool com a Penalidade do equipamento, quando a criatura o veste.
    pub worn_pool: Option<String>,
    pub damage: String,
    pub speed: String,
    pub note: Option<String>,
}

/// A Vontade, a Aparência (o nível e o modificador) e as Virtudes.
#[derive(Debug, Clone)]
pub struct Traits {
    pub will: String,
    pub appearance: String,
    pub appearance_mod: String,
    pub virtues: String,
}

/// Fraqueza, Resiste e Imune, os Atributos, os traços, o Veneno, os ataques,
/// os poderes naturais, o Como luta e os Sentidos, como o `BestaCard.astro`.
#[derive(Debug, Clone, Default)]
pub struct CardRest {
    pub elements: Vec<ElementLine>,
    /// O nome cheio, a sigla e o valor de cada Atributo, quando a criatura os tem.
    pub attributes: Option<Vec<(&'static str, &'static str, String)>>,
    pub traits: Option<Traits>,
    pub poison: Option<String>,
    pub attacks: Vec<Attack>,
    /// O nome, o uso (e contra o quê se resiste) e a descrição.
    pub natural_powers: Vec<(String, String, Option<String>)>,
    /// O nome, o texto e a marca de classe de cada linha (o Como luta não tem classe).
    pub how_it_fights: Vec<(String, String, ClassMark)>,
    pub senses: Vec<(String, String, ClassMark)>,
}

/// A página: os cards na ordem de escrita (nome de A a Z).
#[derive(Debug, Clone)]
pub struct Bestiary {
    pub cards: Vec<CardTop>,
    /// O topo da página: as contas do aviso e as opções dos filtros (fatia 4).
    pub top: top::PageTop,
    /// O caminho base dos links do topo.
    pub base: String,
    /// Os ids antigos (`content/data/ids-antigos.json`), em JSON, para o bloco
    /// que a ilha da montagem lê (fatia 5).
    pub old_ids: String,
}

/// O valor como o JSX o escreve: texto como está, número como o JavaScript,
/// nada para `null`.
fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// Verdadeiro como no JavaScript (o `&&` do JSX).
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map_or_default(|a| a.iter().map(|x| text(Some(x))).collect())
}

/// A largura e a altura de um WebP, lidas do cabeçalho (`VP8 `, `VP8L` ou
/// `VP8X`).
pub fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let le16 = |i: usize| u32::from(bytes[i]) | (u32::from(bytes[i + 1]) << 8);
    let le24 = |i: usize| le16(i) | (u32::from(bytes[i + 2]) << 16);
    match &bytes[12..16] {
        b"VP8 " => {
            (bytes[23..26] == [0x9d, 0x01, 0x2a]).then(|| (le16(26) & 0x3fff, le16(28) & 0x3fff))
        }
        b"VP8L" => {
            if bytes[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((le24(24) + 1, le24(27) + 1)),
        _ => None,
    }
}

fn image_size(path: &Path) -> Result<(u32, u32), SiteError> {
    let bytes = std::fs::read(path).map_err(super::io_error(path))?;
    webp_size(&bytes).ok_or_else(|| {
        SiteError::Bestiary(format!("{}: não é um WebP que se leia", path.display()))
    })
}

fn raw(content_dir: &Path, name: &str) -> Result<Value, SiteError> {
    let path = content_dir.join("data").join(name);
    let text = std::fs::read_to_string(&path).map_err(super::io_error(&path))?;
    leptos::serde_json::from_str(&text)
        .map_err(|e| SiteError::Bestiary(format!("{}: {e}", path.display())))
}

/// As fontes de `content/data/bestiario/`, em ordem de arquivo (o caminho do
/// `load_bestiary` do `centelha-data`).
fn sources(content_dir: &Path) -> Result<Vec<Value>, SiteError> {
    let dir = content_dir.join("data").join("bestiario");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(super::io_error(&dir))? {
        let path = entry.map_err(super::io_error(&dir))?.path();
        if path.extension().is_some_and(|x| x == "json") {
            files.push(path);
        }
    }
    files.sort();
    files
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).map_err(super::io_error(p))?;
            leptos::serde_json::from_str(&text)
                .map_err(|e| SiteError::Bestiary(format!("{}: {e}", p.display())))
        })
        .collect()
}

/// Lê as fontes, monta os cards pelo motor e prepara o topo de cada um.
pub fn load(content_dir: &Path, base: &str) -> Result<Bestiary, SiteError> {
    let techniques = centelha_data::load_techniques(content_dir)?;
    let arts = centelha_data::load_arts(content_dir)?;
    let names = foot::Names::new(
        &techniques,
        &arts,
        &[
            raw(content_dir, "habilidades.json")?,
            raw(content_dir, "habilidades-secundarias.json")?,
        ],
        base,
    );
    let creature = Tables::new(
        centelha_data::load_rules(content_dir)?,
        centelha_data::load_weapons(content_dir)?,
        centelha_data::load_armors(content_dir)?,
        centelha_data::load_shields(content_dir)?,
    );
    let tables = CardTables::new(
        creature,
        raw(content_dir, "armas.json")?,
        raw(content_dir, "regras.json")?,
        &raw(content_dir, "habilidades.json")?,
        &techniques,
        &arts,
    )
    .map_err(|e| SiteError::Bestiary(format!("{e:?}")))?;
    let mut cards = Vec::new();
    for source in sources(content_dir)? {
        let card = bestiary_card(&tables, &source)
            .map_err(|e| SiteError::Bestiary(format!("{}: {e:?}", text(source.get("id")))))?;
        cards.push(card);
    }
    // A ordem da página: o nome, como o `localeCompare('pt')`. O site atual
    // ordena o `monsters.json`, em que as quatro criaturas de nome repetido
    // (Crocodilo-do-nilo e a fêmea, por exemplo) vêm na ordem do id; a ordem
    // dos arquivos poria `-femea.json` antes de `.json`.
    cards.sort_by(|a, b| {
        centelha_engine::collate::compare(&text(a.get("nome")), &text(b.get("nome")))
            .then_with(|| text(a.get("id")).cmp(&text(b.get("id"))))
    });
    let images = centelha_data::load_bestiary_images(content_dir);
    let public = content_dir.join("public");
    // A conta do aviso de Fraqueza e Resistência, como a fonte: quem tem uma ou
    // outra, sem contar as imunidades.
    let weak = cards
        .iter()
        .filter(|c| {
            let combat = c.get("combate");
            ["fraquezas", "resistencias"].iter().any(|k| {
                combat
                    .and_then(|x| x.get(*k))
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty())
            })
        })
        .count();
    let top = top::PageTop {
        weak,
        total: cards.len(),
        options: filter_options(&cards),
    };
    let ranks = sort_ranks(&cards.iter().collect::<Vec<_>>());
    let cards = cards
        .iter()
        .zip(ranks)
        .map(|(c, r)| {
            let mut top = card_top(c, &tables, &names, &images, &public, base)?;
            top.attributes = CardRow::from_card(c, !top.no_image).attributes();
            top.attributes.extend(r.attributes());
            Ok(top)
        })
        .collect::<Result<Vec<_>, SiteError>>()?;
    Ok(Bestiary {
        cards,
        top,
        base: base.to_string(),
        old_ids: old_ids_json(&centelha_data::load_old_ids(content_dir)?),
    })
}

/// A arte do card: a principal do índice (a `_01`, com a miniatura no
/// `srcset`) quando o arquivo existe; senão a `imagens[0]` da criatura; senão
/// nada (o capitular).
fn art(
    card: &Value,
    images: &BestiaryImages,
    public: &Path,
    base: &str,
) -> Result<Option<Art>, SiteError> {
    let id = text(card.get("id"));
    let gallery = public.join(GALLERY_DIR);
    let exists = |f: &str| gallery.join(f).is_file();
    let found = images.images_of(&id, DEFAULT_STYLE, MAX_CAROUSEL, Some(&exists));
    if let Some(main) = found.all.first() {
        let (width, height) = image_size(&gallery.join(&main.file))?;
        let folder = format!("{base}{GALLERY_DIR}/");
        return Ok(Some(Art {
            src: format!("{folder}{}", main.file),
            width,
            height,
            srcset: Some((
                format!(
                    "{folder}{} 384w, {folder}{} 1200w",
                    main.thumbnail, main.file
                ),
                "(max-width: 700px) calc(100vw - 2rem), 28rem".to_string(),
            )),
            caption: Some(main.caption.clone()),
            gallery: (found.total() >= 2)
                .then(|| (gallery_json(&folder, &found.all), found.total())),
        }));
    }
    let first = card
        .get("imagens")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .filter(|v| truthy(Some(v)));
    let Some(first) = first else {
        return Ok(None);
    };
    let path = text(Some(first));
    let (width, height) = image_size(&public.join(path.trim_start_matches('/')))?;
    Ok(Some(Art {
        src: format!("{base}{path}"),
        width,
        height,
        srcset: None,
        caption: None,
        gallery: None,
    }))
}

/// O `dl.besta-stats`, linha a linha, como o `BestaCard.astro`. Nas outras
/// formas (`form`), como o `FormaCriatura.astro`: a Absorção sem o `·N` da
/// resistência à perfuração e sem o nível do equipamento.
fn stats(card: &Value, form: bool) -> Vec<Stat> {
    let c = card.get("combate").unwrap_or(&Value::Null);
    let at = |path: &[&str]| path.iter().try_fold(c, |v, k| v.get(*k));
    let t = |path: &[&str]| text(at(path));
    let worn = c.get("vestida").filter(|v| truthy(Some(v)));
    let stat = |label, value| Stat {
        label,
        value,
        title: None,
    };
    let mut out = vec![stat(
        if truthy(card.get("enxame")) {
            "PV por quadrado"
        } else {
            "PV"
        },
        vec![Piece::Text(t(&["pv"]))],
    )];
    let mut defense = vec![Piece::Text(t(&["defesa"]))];
    if let Some(other) = c.get("defesaOutraArma").filter(|v| truthy(Some(v))) {
        defense.push(Piece::Small(format!(
            " c/ {}",
            text(other.get("armaPrincipal"))
        )));
        defense.push(Piece::Text(format!(" · {}", text(other.get("defesa")))));
        defense.push(Piece::Small(format!(" c/ {}", text(other.get("arma")))));
    }
    if let Some(w) = worn {
        defense.push(Piece::Text(format!(" · {}", text(w.get("defesa")))));
        defense.push(Piece::Small(" c/ equip.".to_string()));
    }
    out.push(stat("Defesa", defense));
    out.push(stat("Def. Social", vec![Piece::Text(t(&["defesaSocial"]))]));
    out.push(stat("Def. Mental", vec![Piece::Text(t(&["defesaMental"]))]));
    let mut absorption = format!(
        "{}/{}/{}",
        t(&["absorcao", "impacto"]),
        t(&["absorcao", "corte"]),
        t(&["absorcao", "perfuracao"])
    );
    if !form && truthy(c.get("resistenciaPerfuracao")) {
        let _ = write!(absorption, "·N{}", t(&["resistenciaPerfuracao"]));
    }
    let mut absorption = vec![Piece::Text(absorption)];
    if let Some(w) = worn {
        let a = |k: &str| text(w.get("absorcao").and_then(|x| x.get(k)));
        let mut s = format!(" · {}/{}/{}", a("impacto"), a("corte"), a("perfuracao"));
        if !form && truthy(w.get("nivel")) {
            let _ = write!(s, "·N{}", text(w.get("nivel")));
        }
        absorption.push(Piece::Text(s));
        absorption.push(Piece::Small(" c/ equip.".to_string()));
    }
    out.push(stat("Absorção", absorption));
    let carapace = c.get("couraca").and_then(Value::as_f64).unwrap_or(0.0);
    if carapace > 0.0 {
        let profile = c
            .get("perfilCouraca")
            .filter(|v| truthy(Some(v)))
            .map(|v| text(Some(v)));
        out.push(Stat {
            label: "Couraça",
            value: vec![Piece::Text(card_text::carapace_text(
                carapace,
                profile.as_deref(),
            ))],
            title: Some(card_text::carapace_title(profile.is_some())),
        });
    }
    out.push(stat("Iniciativa", vec![Piece::Text(t(&["iniciativa"]))]));
    if c.get("energia").is_some_and(|v| !v.is_null()) {
        out.push(stat("Energia", vec![Piece::Text(t(&["energia"]))]));
    }
    out
}

/// A lista de objetos `chave` da criatura (vazia quando não há).
fn objects<'a>(card: &'a Value, key: &str) -> &'a [Value] {
    card.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Os ataques do card fechado, com o pool sem e com o equipamento.
fn attacks(c: &Value) -> Vec<Attack> {
    let worn = c.get("vestida").filter(|v| truthy(Some(v)));
    objects(c, "ataques")
        .iter()
        .map(|a| {
            let name = text(a.get("nome"));
            let pool = text(a.get("pool"));
            Attack {
                pool: (!truthy(a.get("semJogada"))).then(|| card_text::format_pool(&pool)),
                worn_pool: worn.map(|w| {
                    let penalty = w.get("penalidade").and_then(Value::as_f64).unwrap_or(0.0);
                    card_text::format_pool(&pool_with_penalty(&pool, penalty))
                }),
                damage: card_text::format_damage(&text(a.get("dano"))),
                speed: text(a.get("speed")),
                note: a
                    .get("notas")
                    .filter(|v| truthy(Some(v)))
                    .map(|v| text(Some(v))),
                name,
            }
        })
        .collect()
}

/// O resto do card fechado, com as condições do `BestaCard.astro`: cada parte
/// só sai quando o dado existe.
fn rest(card: &Value, tables: &CardTables) -> CardRest {
    let c = card.get("combate").unwrap_or(&Value::Null);
    let elements = card_text::ELEMENT_LINES
        .iter()
        .zip(["el-fra", "el-res", "el-imu"])
        .filter_map(|((key, label, title), class)| {
            let list = c
                .get(*key)
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty())?;
            Some(ElementLine {
                label,
                title,
                class,
                elements: list
                    .iter()
                    .map(|k| card_text::element_label(&text(Some(k))))
                    .collect(),
            })
        })
        .collect();
    let attributes = card.get("atributos").filter(|v| truthy(Some(v))).map(|a| {
        card_text::ATTRIBUTE_LABELS
            .iter()
            .map(|(key, short, full)| (*full, *short, text(a.get(*key))))
            .collect()
    });
    let traits = card.get("virtudes").filter(|v| truthy(Some(v))).map(|v| {
        // `appearance_text` dá "N (+M)": o nível no `tr-v` e o modificador no `<small>`
        let appearance = card
            .get("aparencia")
            .and_then(Value::as_f64)
            .map_or_default(|level| {
                card_text::appearance_text(tables.creature_tables().rules(), level)
            });
        let (level, modifier) = appearance.split_once(' ').unwrap_or((&appearance, ""));
        Traits {
            will: text(card.get("vontade")),
            appearance: level.to_string(),
            appearance_mod: modifier.to_string(),
            virtues: card_text::virtues_text(v),
        }
    });
    let attacks = attacks(c);
    let natural_powers = objects(card, "poderes")
        .iter()
        .filter(|p| p.get("tipo").and_then(Value::as_str) == Some("natural"))
        .map(|p| {
            (
                text(p.get("nome")),
                card_text::natural_meta_text(p),
                p.get("descricao")
                    .filter(|v| truthy(Some(v)))
                    .map(|v| text(Some(v))),
            )
        })
        .collect();
    CardRest {
        elements,
        attributes,
        traits,
        poison: c
            .get("veneno")
            .filter(|v| truthy(Some(v)))
            .map(|v| text(Some(v))),
        attacks,
        natural_powers,
        how_it_fights: objects(card, "comoLuta")
            .iter()
            .map(|x| (text(x.get("nome")), text(x.get("texto")), ClassMark::None))
            .collect(),
        senses: objects(card, "sentidos")
            .iter()
            .map(|x| {
                (
                    text(x.get("nome")),
                    text(x.get("descricao")),
                    card_text::sense_class(x.get("classe")),
                )
            })
            .collect(),
    }
}

/// A nota da linha de PV, quando a massa cai na zona de transição.
fn hp_note(card: &Value, tables: &CardTables) -> String {
    let body = card.get("corpo").filter(|v| truthy(Some(v)));
    let Some(body) = body.filter(|_| !truthy(card.get("enxame"))) else {
        return String::new();
    };
    let rules = tables.creature_tables().rules();
    let line = match body.get("linhaPV").and_then(Value::as_str) {
        Some("acima") => Some(HpLine::Above),
        Some("abaixo") => Some(HpLine::Below),
        _ => None,
    };
    let stamina = card
        .get("atributos")
        .and_then(|a| a.get("vigor"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let zone = hp_line_in_zone(rules, card_mass(rules, body), stamina, line);
    let hp = card
        .get("combate")
        .and_then(|c| c.get("pv"))
        .and_then(Value::as_f64)
        .unwrap_or(f64::NAN);
    card_text::hp_line_text(
        zone.as_ref(),
        hp,
        body.get("linhaPVMotivo").and_then(Value::as_str),
    )
}

fn card_top(
    card: &Value,
    tables: &CardTables,
    names: &foot::Names,
    images: &BestiaryImages,
    public: &Path,
    base: &str,
) -> Result<CardTop, SiteError> {
    let name = text(card.get("nome"));
    let english = card
        .get("nomeIngles")
        .filter(|v| truthy(Some(v)))
        .map(|v| text(Some(v)))
        .filter(|en| en.to_lowercase() != name.to_lowercase());
    let art = art(card, images, public, base)?;
    let ecology = card.get("ecologia");
    let combat = card.get("combate").unwrap_or(&Value::Null);
    let worn = combat.get("vestida").filter(|v| truthy(Some(v))).map(|w| {
        format!(
            " Esquiva {}, Bloqueio {}, contra tiro {}, Penalidade −{}. Na mesa, o Mestre escolhe qual usar; sem escolha, vale a maior Defesa.",
            text(w.get("esquiva")),
            text(w.get("bloqueio")),
            text(w.get("contraTiro")),
            text(w.get("penalidade")),
        )
    });
    let size = card.get("tamanho").filter(|v| truthy(Some(v))).map(|s| {
        let body = card.get("corpo");
        (
            text(Some(s)),
            text(body.and_then(|b| b.get("medida"))),
            text(body.and_then(|b| b.get("peso"))),
        )
    });
    let spark = card.get("centelha").and_then(Value::as_f64).unwrap_or(0.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a Ameaça é um inteiro de 0 a 6 no dado"
    )]
    let threat = card.get("ameaca").and_then(Value::as_f64).unwrap_or(0.0) as u32;
    Ok(CardTop {
        id: text(card.get("id")),
        english_name: english,
        no_image: truthy(card.get("semImagem")) && art.as_ref().is_none_or(|a| a.srcset.is_none()),
        art,
        threat,
        spark: text(card.get("centelha")),
        has_spark: spark > 0.0,
        panel: card
            .get("formaPrincipal")
            .and_then(|f| f.get("id"))
            .filter(|v| truthy(Some(v)))
            .map_or_else(|| "principal".to_string(), |v| text(Some(v))),
        category: card.get("categoria").filter(|v| truthy(Some(v))).map(|_| {
            let label = card.get("categoriaNome").filter(|v| truthy(Some(v)));
            text(label.or(card.get("categoria")))
        }),
        terrains: str_list(ecology.and_then(|e| e.get("terreno")))
            .iter()
            .map(|t| terrain_label(t).to_string())
            .collect(),
        climates: str_list(ecology.and_then(|e| e.get("clima")))
            .iter()
            .map(|t| climate_label(t).to_string())
            .collect(),
        size,
        second_size: card
            .get("segundoTamanho")
            .filter(|v| truthy(Some(v)))
            .map(|v| text(Some(v))),
        locomotion: card_text::locomotion_of(card)
            .iter()
            .map(card_text::Locomotion::text)
            .collect(),
        description: card
            .get("descricao")
            .filter(|v| truthy(Some(v)))
            .map(|v| text(Some(v))),
        stats: stats(card, false),
        hp_note: hp_note(card, tables),
        rest: rest(card, tables),
        foot: foot::card_foot(card, tables, names),
        attributes: Vec::new(),
        worn,
        name,
    })
}

fn pieces(value: Vec<Piece>) -> impl IntoView {
    value
        .into_iter()
        .map(|p| match p {
            Piece::Text(t) => t.into_any(),
            Piece::Small(t) => view! { <small>{t}</small> }.into_any(),
        })
        .collect_view()
}

/// As linhas do `dl.besta-stats`, com o espaço que o Astro deixa entre elas.
fn stats_view(stats: Vec<Stat>) -> impl IntoView {
    stats
        .into_iter()
        .map(|s| {
            view! {
                " "
                <div title=s.title>
                    <dt>{s.label}</dt>
                    <dd>{pieces(s.value)}</dd>
                </div>
            }
        })
        .collect_view()
}

/// Os botões de andar entre criaturas do visor (`lb`) e do carrossel
/// (`gal`); a ilha escreve o nome da vizinha, o `title` e o `aria-label`.
fn creature_nav(prefix: &'static str) -> impl IntoView {
    // no visor (`lb`), as setas sozinhas também andam (pedido do autor de 16/12/2026)
    let (back, ahead) = if prefix == "lb" {
        ("ArrowLeft Shift+ArrowLeft", "ArrowRight Shift+ArrowRight")
    } else {
        ("Shift+ArrowLeft", "Shift+ArrowRight")
    };
    view! {
        <nav class="crt-nav" aria-label="Trocar de criatura">
            <button type="button" class="crt-btn crt-ant" id=format!("{prefix}-crt-ant") aria-keyshortcuts=back>
                <span class="crt-rot">"‹ Criatura anterior"</span><span class="crt-nome"></span>
            </button>
            <button type="button" class="crt-btn crt-prox" id=format!("{prefix}-crt-prox") aria-keyshortcuts=ahead>
                <span class="crt-rot">"Próxima criatura ›"</span><span class="crt-nome"></span>
            </button>
        </nav>
    }
}

/// A imagem da arte, ou o capitular quando a criatura não tem.
fn picture(art: Option<Art>, name: &str, eager: bool) -> AnyView {
    let Some(a) = art else {
        let initial = name.trim().chars().next().map_or_default(String::from);
        return view! { <span class="capitular cinzel" aria-hidden="true">{initial}</span> }
            .into_any();
    };
    let (srcset, sizes) = a.srcset.map_or((None, None), |(s, z)| (Some(s), Some(z)));
    // O visor (fatia 7): a imagem inteira (`data-full`), o nome e a legenda;
    // e o carrossel (fatia 8): o `data-galeria`, o `title`, o selo e a lupa,
    // como o `BestaCard.astro`. Diferença de propósito (tarefa 058): a lupa
    // vai em toda arte, para o visor abrir também pelo teclado; no site
    // atual, a criatura de uma imagem só não tem lupa, e a `<img>` não recebe
    // foco. Nessas, o símbolo vem do CSS (`.arte-lupa:empty::before`), para o
    // texto da página seguir o do site atual.
    let (gallery, total) = a.gallery.map_or((None, None), |(g, n)| (Some(g), Some(n)));
    let marks = match total {
        Some(n) => view! {
            <span class="arte-selo" aria-hidden="true">{format!("{n} imagens")}</span>
            " "
            <button class="arte-lupa" type="button" title="Ver as imagens" aria-label=format!("Ver as {n} imagens")>"⌕"</button>
        }
        .into_any(),
        None => view! {
            <button class="arte-lupa" type="button" title="Ver a imagem" aria-label=format!("Ver a imagem de {name}")></button>
        }
        .into_any(),
    };
    view! {
        <img
            src=a.src.clone()
            alt=format!("Ilustração de {name}")
            loading=(!eager).then_some("lazy")
            decoding="async"
            data-full=a.src
            data-nome=name.to_string()
            srcset=srcset
            sizes=sizes
            data-legenda=a.caption
            data-galeria=gallery
            title=total.map(|n| format!("Clique para ver as {n} imagens"))
            width=a.width
            height=a.height
        />
        {marks}
    }
    .into_any()
}

/// As linhas de Fraqueza, Resiste e Imune.
fn elements_view(lines: Vec<ElementLine>) -> impl IntoView {
    (!lines.is_empty()).then(|| {
        let lines = lines
            .into_iter()
            .map(|l| {
                let class = format!("el {}", l.class);
                let elements = l
                    .elements
                    .into_iter()
                    .map(|e| view! { <span class=class.clone()>{e}</span> })
                    .collect_view();
                view! {
                    " "
                    <span class="el-linha" title=l.title>
                        " " <span class="el-lbl">{l.label}</span> " " {elements} " "
                    </span>
                }
            })
            .collect_view();
        view! { <div class="besta-elem">{lines} " "</div> }
    })
}

/// Os Atributos e os traços (Vontade, Aparência, Virtudes).
fn attributes_view(rest: &mut CardRest) -> impl IntoView + use<> {
    let attributes = rest.attributes.take().map(|list| {
        let cells = list
            .into_iter()
            .map(|(full, short, value)| {
                view! {
                    <span class="atr" title=full>
                        <span class="atr-nm"><span class="atr-ab">{short}</span><span class="atr-full">{full}</span></span>
                        <span class="atr-v">{value}</span>
                    </span>
                }
            })
            .collect_view();
        view! {
            <div class="besta-atrib">
                " " <span class="atr-lbl">"Atributos"</span> " " <div class="atr-grid">" " {cells} " "</div> " "
            </div>
        }
    });
    let traits = rest.traits.take().map(|t| {
        view! {
            <div class="besta-tracos">
                " "
                <div class="tr-linha">
                    " " <span class="tr"><span class="tr-nm">"Vontade"</span><span class="tr-v">{t.will}</span></span> " "
                    <span class="tr">
                        <span class="tr-nm">"Aparência"</span>
                        <span class="tr-v">{t.appearance} " " <small class="tr-mod">{t.appearance_mod}</small></span>
                    </span> " "
                </div> " "
                <div class="tr-virt" title=card_text::VIRTUES_TITLE>
                    " " <span class="tr-nm">"Virtudes"</span> " " <span class="tr-vv">{t.virtues}</span> " "
                </div> " "
            </div>
        }
    });
    view! { {attributes} {traits} }
}

/// Um ataque: o nome, as jogadas e as notas.
fn attack_view(a: Attack) -> impl IntoView {
    let roll = match a.pool {
        Some(pool) => view! { "Ataque: " <b>{pool}</b> }.into_any(),
        None => "Sem jogada de ataque (área: quem está nela se defende)".into_any(),
    };
    let worn = a
        .worn_pool
        .map(|p| view! { " sem o equipamento · " <b>{p}</b> " com" });
    view! {
        <li>
            <span class="atk-nome">{a.name}</span>
            <span class="atk-rolls">{roll} {worn} " · Dano " <b>{a.damage}</b> " · Velocidade " {a.speed}</span>
            {a.note.map(|n| view! { <span class="atk-nota muted">{n}</span> })}
        </li>
    }
}

/// O Veneno, os ataques, os poderes naturais, o Como luta e os Sentidos.
fn combat_view(rest: CardRest) -> impl IntoView {
    let poison = rest.poison.map(|p| {
        view! { <p class="ib-ref besta-veneno"><b>"Veneno no equipamento:"</b> " " {p} "."</p> }
    });
    let attacks = rest.attacks.into_iter().map(attack_view).collect_view();
    let powers = (!rest.natural_powers.is_empty()).then(|| {
        let items = rest
            .natural_powers
            .into_iter()
            .map(|(name, meta, desc)| {
                view! {
                    <li>
                        " " <span class="pn-nome">{name}</span> " " <span class="pn-meta">{meta}</span> " "
                        {desc.map(|d| view! { <span class="pn-desc muted">{d}</span> })} " "
                    </li>
                }
            })
            .collect_view();
        view! { <ul class="besta-poderes">{items}</ul> }
    });
    let list = |title: &'static str, items: Vec<(String, String, ClassMark)>| {
        (!items.is_empty()).then(|| {
            let items = items
                .into_iter()
                .map(|(name, body, mark)| {
                    view! { <li><b>{name} ":"</b> " " {body} {foot::class_view(mark)}</li> }
                })
                .collect_view();
            view! { <h4>{title}</h4><ul>{items}</ul> }
        })
    };
    view! {
        {poison}
        <ul class="besta-atk">{attacks}</ul>
        {powers}
        {list("Como luta", rest.how_it_fights)}
        {list("Sentidos", rest.senses)}
    }
}

/// O resto do card fechado, abaixo do topo. Sai como `AnyView`: o tipo do card
/// inteiro passava do limite de recursão do compilador.
fn rest_view(mut rest: CardRest) -> AnyView {
    let elements = elements_view(std::mem::take(&mut rest.elements));
    let attributes = attributes_view(&mut rest);
    view! { {elements} {attributes} {combat_view(rest)} }.into_any()
}

/// Um card (o topo e o lugar do resto).
fn card_view(c: CardTop, eager: bool) -> impl IntoView {
    let figure_class = if c.art.is_some() {
        "arte"
    } else {
        "arte sem-arte"
    };
    let picture = picture(c.art, &c.name, eager);
    let threat_title = format!("Ameaça {}/6", c.threat);
    let spark = c.has_spark.then(|| {
        let title = format!("Centelha {}", c.spark);
        view! { <span class="arte-cent" title=title><Spark/> " " {c.spark.clone()}</span> }
    });
    let english = c
        .english_name
        .map(|en| view! { <span class="besta-nome-en">" (" {en} ")"</span> });
    let badges = view! {
        <div class="besta-badges">
            {c.category.map(|cat| view! { <span class="badge cat">{cat}</span> })}
            {c.terrains.into_iter().map(|t| view! { <span class="badge terr">{t}</span> }).collect_view()}
            {c.climates.into_iter().map(|t| view! { <span class="badge clima">{t}</span> }).collect_view()}
            {c.no_image.then(|| view! { <span class="badge sem-img" title="Arte ainda não adicionada">"Sem imagem"</span> })}
        </div>
    };
    let size = c.size.map(|(cat, measure, weight)| {
        view! {
            <p class="besta-porte">
                <span class="pt-lbl">"Tamanho"</span>
                <span class="pt-cat">{cat}</span>
                <span class="pt-sep">"·"</span>
                {measure}
                <span class="pt-sep">"·"</span>
                {weight}
            </p>
        }
    });
    let second = c
        .second_size
        .map(|s| view! { <p class="besta-porte">"Segundo Tamanho: " {s}</p> });
    let locomotion = (!c.locomotion.is_empty()).then(|| {
        let modes = c
            .locomotion
            .into_iter()
            .enumerate()
            .map(|(n, m)| {
                view! {
                    {(n > 0).then(|| view! { <span class="pt-sep">"·"</span> })}
                    <span>{m}</span>
                }
            })
            .collect_view();
        view! { <p class="besta-porte besta-loco"><span class="pt-lbl">"Desloc."</span>{modes}</p> }
    });
    let description = c
        .description
        .map(|d| view! { <p class="besta-con muted">{d}</p> });
    let stats = stats_view(c.stats);
    let hp_note = (!c.hp_note.is_empty())
        .then(|| view! { <p class="ib-ref muted besta-linhapv">{c.hp_note}</p> });
    let worn = c.worn.map(|w| {
        view! { <p class="ib-ref besta-vestida"><b>"Com o equipamento:"</b> {w}</p> }
    });
    let rest = rest_view(c.rest);
    let (select, after) = foot::foot_views(c.foot, &c.name);
    // A classe primeiro, depois os atributos do filtro e da ordem: `<article
    // class="besta" id=... data-...>`, como no site atual.
    let attributes: Vec<any_attribute::AnyAttribute> =
        std::iter::once(("class", "besta".to_string()))
            .chain(c.attributes)
            .map(|(name, value)| {
                leptos::attr::custom::custom_attribute(name, value).into_any_attr()
            })
            .collect();
    view! {
        <article {..attributes}>
            <figure class=figure_class>
                {picture}
                <span class="arte-ameaca" title=threat_title>{card_text::threat_stars(c.threat)}</span>
                {spark}
                // Fixar para comparar (fatia 6): nasce "não fixado"; a ilha
                // acende as fixadas guardadas no navegador.
                <button class="besta-pin" type="button" aria-pressed="false" title="Fixar para comparar">
                    <span class="besta-pin-ic" aria-hidden="true">"☆"</span>
                </button>
            </figure>
            <div class="besta-corpo">
                <header class="besta-head">
                    <span class="besta-nome cinzel">{c.name}{english}</span>
                </header>
                {select}
                <section data-forma-painel=c.panel>
                    {badges}
                    {size}
                    {second}
                    {locomotion}
                    {description}
                    <dl class="besta-stats">{stats}</dl>
                    {hp_note}
                    {worn}
                    {rest}
                </section>
                {after}
            </div>
        </article>
    }
}

/// O bloco dos ids antigos: um objeto do id antigo para o novo, na ordem do
/// arquivo, com o `<` escapado (o texto vai dentro de um `<script>`).
pub fn old_ids_json(ids: &centelha_data::OldIds) -> String {
    let pairs = ids
        .iter()
        .map(|(old, new)| format!("{}:{}", Value::from(old), Value::from(new)))
        .collect::<Vec<_>>();
    format!("{{{}}}", pairs.join(",")).replace('<', r"\u003c")
}

/// O módulo do "Adicionar à Mesa" (tarefa 108): o clique no botão de um card (delegado na lista, porque os
/// cards além dos abertos nascem num `<template>`) baixa o pacote das Criaturas, uma vez, e chama a entrada dele
/// com o `id` e o nome da criatura. Sem o clique, a página não baixa nada a mais. Se o pacote não carrega, o
/// aviso [`PACKAGE_FAILED_TEXT`] aparece logo depois do botão (com `role="alert"`) e o próximo clique tenta de novo.
#[must_use]
pub fn add_to_table_script(base: &str) -> String {
    let url = format!("{base}pkg/{CRIATURAS_PKG_NAME}.js");
    format!(
        "let pacote = null;
const falha = document.createElement(\"p\");
falha.className = \"besta-mesa-falha\";
falha.setAttribute(\"role\", \"alert\");
falha.hidden = true;
document.querySelector(\".besta-list\")?.addEventListener(\"click\", async (e) => {{
  const b = e.target.closest(\".besta-mesa\");
  const card = b?.closest(\".besta\");
  if (!card) return;
  const nome = card.querySelector(\".besta-nome\")?.childNodes[0]?.textContent?.trim() || \"Criatura\";
  falha.hidden = true;
  let m;
  try {{
    m = await (pacote ||= import(\"{url}\").then(async (m) => {{ await m.default(); return m; }}));
  }} catch {{
    pacote = null;
    falha.textContent = \"{PACKAGE_FAILED_TEXT}\";
    b.after(falha);
    falha.hidden = false;
    return;
  }}
  await m.criaturas_adicionar_mesa(\"{base}\", card.id, nome);
}});"
    )
}

/// A página do bestiário.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn BestiaryPage(data: Bestiary) -> impl IntoView {
    let mut cards = data.cards.clone().into_iter().enumerate();
    let open = cards
        .by_ref()
        .take(OPEN_CARDS)
        .map(|(n, c)| card_view(c, n < EAGER_CARDS))
        .collect_view();
    let deferred = cards
        .map(|(_, c)| view! { <template class="besta-adiada">{card_view(c, false)}</template> })
        .collect_view();
    view! {
        <h1>"Bestiário & NPCs"</h1>
        {top::guide_link_view(&data.base)}
        {top::filters_view(data.top.options.clone())}
        <div class="besta-list" data-abertas=OPEN_CARDS>
            {open}
            {deferred}
        </div>
        // O visor da arte, o voltar ao topo e o cartão flutuante (fatia 7), e
        // o carrossel e o andar entre criaturas (fatia 8), como o
        // `bestiario.astro`. O cartão, o visor e o carrossel são `<dialog>`
        // abertos com `showModal` (tarefa 058), para o Tab ficar dentro deles
        // e a página de trás ficar inerte; no site atual são `div` (o do
        // carrossel com `aria-modal`, mas sem prender o Tab). O visor aberto
        // pelo carrossel fica por cima dele, e o `Esc` fecha o de cima.
        // A legenda do visor e a contagem do carrossel são regiões vivas: o
        // leitor de tela ouve a troca de imagem e de criatura.
        <dialog class="lightbox" id="lightbox" aria-labelledby="lb-cap">
            <button class="lb-fechar" aria-label="Fechar">"✕"</button>
            <figure>
                <span class="lb-moldura"><img id="lb-img" alt=""/></span>
                <figcaption id="lb-cap" class="cinzel" aria-live="polite"></figcaption>
                {creature_nav("lb")}
            </figure>
            // as outras imagens da mesma criatura (a ilha preenche; pedido do
            // autor de 16/12/2026)
            <div class="lb-minis" id="lb-minis" role="group" aria-label="Imagens da criatura" hidden></div>
        </dialog>
        // O carrossel: vazio até alguém abrir; a ilha o preenche com o
        // `data-galeria` do card. Fora do índice da busca: os rótulos dos
        // botões não são texto da página (no site atual, o "← Voltar ao
        // carrossel" entra no índice, escondido).
        <dialog class="galeria" id="galeria" aria-labelledby="gal-nome" data-pagefind-ignore="all">
            <div class="gal-caixa">
                <header class="gal-topo">
                    <h2 class="cinzel" id="gal-nome"></h2>
                    <button class="gal-voltar" id="gal-voltar" type="button" hidden>"← Voltar ao carrossel"</button>
                    <button class="gal-fechar" id="gal-fechar" type="button" aria-label="Fechar">"✕"</button>
                </header>
                {creature_nav("gal")}
                <div class="gal-corpo" id="gal-corpo">
                    <div class="gal-palco">
                        <figure class="gal-quadro" id="gal-quadro">
                            <img id="gal-img" alt="" decoding="async"/>
                            <button class="gal-seta gal-ant" id="gal-ant" type="button" aria-label="Imagem anterior">"‹"</button>
                            <button class="gal-seta gal-prox" id="gal-prox" type="button" aria-label="Próxima imagem">"›"</button>
                        </figure>
                        <p class="gal-meta"><span class="gal-cont" id="gal-cont" aria-live="polite"></span></p>
                    </div>
                    <div class="gal-minis" id="gal-minis"></div>
                </div>
                <p class="gal-todas-wrap"><button class="gal-todas" id="gal-todas" type="button" hidden></button></p>
                <div class="gal-grade" id="gal-grade" hidden></div>
            </div>
        </dialog>
        <button id="ao-topo" class="ao-topo" aria-label="Voltar ao topo" title="Voltar ao topo" hidden>"↑"</button>
        <dialog class="infobox" id="infobox" aria-labelledby="ib-nome">
            <div class="ib-card">
                <button class="ib-fechar" aria-label="Fechar">"✕"</button>
                <header class="ib-head">
                    <img class="ib-art" id="ib-art" alt=""/>
                    <div class="ib-head-txt">
                        <h3 id="ib-nome" class="cinzel"></h3>
                        <p class="ib-sub" id="ib-sub"></p>
                    </div>
                </header>
                <div class="ib-body" id="ib-body"></div>
            </div>
        </dialog>
        // A janela do "Adicionar à Mesa" (tarefa 108), como a do `bestiario.astro`: o pacote das Criaturas a
        // preenche no clique. Fora do índice da busca, como no site atual.
        <dialog id="mesa-dlg" class="besta-dlg" aria-labelledby="md-t" aria-describedby="md-sub" data-pagefind-ignore="all">
            <form method="dialog">
                <h3 id="md-t" class="cinzel">"Adicionar à mesa"</h3>
                <p class="md-sub muted" id="md-sub"></p>
                <div id="md-lista" class="md-lista"></div>
                <p class="md-nota muted" id="md-nota" hidden>"Desmarcar tira a criatura do bestiário daquela campanha. As anotações e a variante que você tiver escrito para ela lá se perdem junto."</p>
                <div class="md-btns">
                    <button type="button" class="md-b" id="md-cancelar">"Cancelar"</button>
                    <button type="button" class="md-b md-ok" id="md-salvar">"Salvar"</button>
                </div>
            </form>
        </dialog>
        <script type="application/json" id=OLD_IDS_ID inner_html=data.old_ids.clone()></script>
        <script type="module" inner_html=add_to_table_script(&data.base)></script>
        <BestiaryMount/>
    }
}
