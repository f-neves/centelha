//! As criaturas da mesa (F7, `mesa/criaturas.astro` do site atual): o bestiário da campanha. O mestre busca no
//! bestiário e separa criaturas, anota, libera para os jogadores, faz a variante da casa e remove; o jogador vê o
//! que foi liberado. Os dois filtram (texto sem acento, grupo) e ordenam (nome, Ameaça, Vida, grupo).
//!
//! Os pedidos, os textos do banco e o que cada resposta vira são do `centelha-supabase` (`creatures_page`, com
//! paridade contra o script do `criaturas.astro`); aqui está o que a página decide sozinha: a lista filtrada e
//! ordenada, o HTML de cada criatura (o molde do site atual, com tudo escapado), a busca e a ordem das coisas. O
//! modelo de cada criatura vem do bestiário magro (`dados/mesa-bestiario.json`, que o gerador tira do
//! `monsters.json`, com os campos do `monsters-mesa.json` do site atual), lido como JSON: as contas seguem o
//! `mesa-bestiario.ts` campo a campo (`resumoDe`, `modeloDaPeca`, `defesaOutraDe`, `defesaNaMesaDe`, `imagemDe`).
//!
//! A tela é uma máquina só: [`Creatures::handle`] recebe cada [`Event`] e o navegador roda um laço só que os
//! entrega em ordem (uma future por tela, em vez de uma por ouvinte).
//!
//! Fica fora, de propósito, o "⚔ pro combate" e a leitura do encontro ativo, que só serve a ele (o combate é da
//! fase 5).
//!
//! O "Card ›" e o clique na arte abrem o card da criatura por cima da página (F7b, [`card`]). No card se troca a
//! imagem e a Defesa com ou sem o equipamento; a escolha fica no aparelho (as mesmas chaves do site atual) e a
//! lista se repinta com ela.
//!
//! Como no site atual, o que falha ao editar (anotar, remover, voltar ao original) não avisa. Adicionar, liberar e
//! salvar a variante mostram o erro.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod card;
#[cfg(target_arch = "wasm32")]
pub use browser::{card_alone, montar};

use std::cmp::Ordering;
use std::collections::HashMap;

use centelha_supabase::{
    CLEAR_OK, CLEAR_TEXT, CLEAR_TITLE, EMPTY_ROSTER_MASTER, EMPTY_ROSTER_PLAYER, NO_GROUP_TEXT,
    NOTES_DEBOUNCE_MS, ROSTER_REMOVE_OK, ROSTER_REMOVE_TEXT, ROSTER_REMOVE_TITLE, Remote,
    RosterApi, RosterContext, RosterEdit, RosterRead, RosterRow, RosterWrite, VariantFields,
    js_number_text, js_trim,
};
use serde_json::{Map, Value};

use crate::{UNREACHABLE_TEXT, encode_component, escape, login_url};

use card::{CARD_TABLES_FILE, CREATURE_DIR, CardTables, CardView, creature_card};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const TIP: &str = "cri-dica";
    pub const SEARCH_WRAP: &str = "busca-wrap";
    pub const SEARCH: &str = "cri-busca";
    pub const RESULTS: &str = "cri-result";
    pub const FILTERS: &str = "cri-filtros";
    pub const FILTER_TEXT: &str = "filtro-txt";
    pub const FILTER_GROUP: &str = "filtro-grupo";
    pub const FILTER_ORDER: &str = "filtro-ordem";
    pub const FILTER_VISIBLE: &str = "filtro-vis";
    pub const COUNT: &str = "cri-conta";
    pub const GRID: &str = "cri-grade";
    /// A janela da variante e os campos dela.
    pub const VARIANT_DIALOG: &str = "cri-dlg";
    pub const VARIANT_TITLE: &str = "cri-dlg-t";
    pub const V_NICKNAME: &str = "cv-apelido";
    pub const V_GROUP: &str = "cv-grupo";
    pub const V_HP: &str = "cv-pv";
    pub const V_DEFENSE: &str = "cv-def";
    pub const V_SPEED: &str = "cv-vel";
    pub const V_ATTACK: &str = "cv-atq";
    pub const V_DAMAGE: &str = "cv-dano";
    pub const V_ABS_IMPACT: &str = "cv-abs-i";
    pub const V_ABS_CUT: &str = "cv-abs-c";
    pub const V_ABS_PIERCE: &str = "cv-abs-p";
    pub const V_NOTES: &str = "cv-notas";
    pub const V_CLEAR: &str = "cv-limpar";
    pub const V_CANCEL: &str = "cv-cancelar";
    pub const V_SAVE: &str = "cv-salvar";
    /// A janela do card da criatura e o corpo dela.
    pub const CARD_MODAL: &str = "card-modal";
    pub const CARD_BODY: &str = "card-modal-body";
}

/// O traço que o site atual mostra no lugar de um número que a criatura não tem (U+2014).
const MISSING: &str = "\u{2014}";

/// O arquivo do bestiário magro, dentro do site.
pub const BESTIARY_FILE: &str = "dados/mesa-bestiario.json";
/// A escolha da forma de cada criatura da mesa, por linha (`CHAVE_FORMA` do `mesa-bestiario.ts`).
pub const FORM_KEY: &str = "centelha:mesa:forma-criatura";
/// A Defesa com ou sem o equipamento, por criatura (`defesa-vestida.ts`, D-206).
pub const WORN_KEY: &str = "centelha:mesa:vestida";
/// A imagem escolhida, por criatura (`imagem-escolhida.ts`, D-179).
pub const IMAGE_KEY: &str = "centelha:bestiario:imagem";

/// O aviso quando o bestiário magro não chega (o site atual o tem no pacote e não falha).
pub const BESTIARY_FAILED_TEXT: &str =
    "Não deu para carregar o bestiário. Recarregue a página para ver as criaturas.";
pub const NOTHING_SHARED_TEXT: &str = "Nenhuma criatura liberada para o grupo ainda.";
pub const ALL_SHARED_TEXT: &str = "Todas as criaturas desta campanha já estão liberadas.";
pub const NO_MATCH_TEXT: &str = "Nada com esse filtro.";
pub const NOTHING_FOUND_TEXT: &str = "nada encontrado";

/// O filtro de liberação gira num botão só: todas, liberadas, ocultas (`VIS_CICLO`).
pub const VISIBLE_CYCLE: [(&str, &str); 3] = [
    (
        "Todas as criaturas",
        "Mostrando as duas: as que o grupo já pode ver e as que ainda são só suas. Clique para ver só as liberadas.",
    ),
    (
        "👁 Só as liberadas",
        "Só o que o grupo enxerga na aba dele. Clique para ver só as ocultas.",
    ),
    (
        "🙈 Só as ocultas",
        "Só o que ainda não foi liberado. Clique para ver todas de novo.",
    ),
];

/// As formas que mudaram de id, por criatura (`RENOMES_FORMA`).
const FORM_RENAMES: [(&str, &str, &str); 1] = [(
    "dragao-dourado-adulto",
    "humana-ou-de-animal-pequeno",
    "humana",
)];

// ------------------------------------------------------------ o JavaScript que a página imita

/// `String(v)` do JavaScript para um valor do JSON.
fn js_text(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (_, Some(u), _) => u.to_string(),
            (_, _, Some(f)) => js_number_text(f),
            _ => n.to_string(),
        },
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_text(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// A verdade do JavaScript (`if (v)`).
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// O valor sem o nulo (o lado esquerdo do `??`).
fn given(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| !x.is_null())
}

/// O texto quando verdadeiro (`v || ''`).
fn text_or_empty(v: Option<&Value>) -> String {
    if truthy(v) {
        v.map(js_text).unwrap_or_default()
    } else {
        String::new()
    }
}

/// O número do JavaScript (`-v`, `+v`): o texto vira número, o nulo vira zero.
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = js_trim(s);
            if t.is_empty() {
                0.0
            } else {
                t.parse().unwrap_or(f64::NAN)
            }
        }
        Some(_) => f64::NAN,
    }
}

/// A ordem do `<` do JavaScript entre textos (por unidade UTF-16).
fn js_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

include!("criaturas/fold.rs");

/// `norm` do `mesa-core.ts`: minúscula, sem as marcas do `NFD` (as letras latinas da tabela; as marcas soltas
/// também saem).
#[must_use]
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        if ('\u{300}'..='\u{36F}').contains(&c) {
            continue;
        }
        let base = u16::try_from(u32::from(c))
            .ok()
            .and_then(|u| FOLD.binary_search_by_key(&u, |(k, _)| *k).ok())
            .map_or(c, |i| FOLD[i].1);
        out.push(base);
    }
    out
}

/// O tamanho do texto no JavaScript (unidades UTF-16).
fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `fmtDano`: o tipo de dano por extenso vira a sigla, como no bestiário.
fn fmt_damage(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while !rest.is_empty() {
        let found = [("impacto", "(I)"), ("corte", "(C)"), ("perfurante", "(P)")]
            .iter()
            .find_map(|(w, ab)| {
                let tail = rest.strip_prefix(w)?;
                let before_ok = !out.chars().next_back().is_some_and(word);
                let after_ok = !tail.chars().next().is_some_and(word);
                (before_ok && after_ok).then_some((w.len(), *ab))
            });
        if let Some((n, ab)) = found {
            out.push_str(ab);
            rest = &rest[n..];
        } else if let Some(c) = rest.chars().next() {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// `estrelas`: a Ameaça em ★ e o resto até seis em ☆.
fn stars(threat: Option<&Value>) -> String {
    let Some(a) = given(threat).map(|v| js_number(Some(v))) else {
        return String::new();
    };
    if a.is_nan() || a < 0.0 {
        return String::new();
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "o repeat do JavaScript trunca o número positivo"
    )]
    let full = a.trunc() as usize;
    format!(
        "{}{}",
        "★".repeat(full),
        "☆".repeat(6usize.saturating_sub(full))
    )
}

/// O objeto guardado numa chave do aparelho (`{}` se nada ou ilegível).
fn stored_object(page: &impl Page, key: &str) -> Map<String, Value> {
    page.stored(key)
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------ o bestiário

/// O bestiário magro: as criaturas pela ordem do arquivo, com o índice por `id`.
#[derive(Debug, Clone, Default)]
pub struct Bestiary {
    list: Vec<Value>,
    by_id: HashMap<String, usize>,
}

impl Bestiary {
    /// Lê o texto do arquivo; o que não é uma lista de criaturas dá o bestiário vazio.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let list = match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(a)) => a,
            _ => Vec::new(),
        };
        let by_id = list
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((m.get("id")?.as_str()?.to_owned(), i)))
            .collect();
        Self { list, by_id }
    }

    /// `MON[id]`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Value> {
        self.by_id.get(id).map(|&i| &self.list[i])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// As escolhas deste aparelho que a lista lê: a forma de cada linha, a Defesa vestida e a imagem de cada criatura.
#[derive(Debug, Clone, Default)]
pub struct Choices {
    forms: Map<String, Value>,
    worn: Map<String, Value>,
    images: Map<String, Value>,
}

/// As trocas desta visita (o `MEMORIA` de cada escolha no site atual): valem por cima do aparelho, mesmo se o
/// armazenamento recusar.
#[derive(Debug, Clone, Default)]
struct Memory {
    forms: HashMap<String, String>,
    /// Com o equipamento (`true`) ou sem.
    worn: HashMap<String, bool>,
    images: HashMap<String, i64>,
}

impl Choices {
    /// As escolhas como estão guardadas no aparelho: o texto de [`WORN_KEY`] e o de [`IMAGE_KEY`] (o que não se lê
    /// vale `{}`), sem forma escolhida. Para quem desenha o card fora da página.
    #[must_use]
    pub fn stored(worn: &str, images: &str) -> Self {
        let object = |t: &str| match serde_json::from_str::<Value>(t) {
            Ok(Value::Object(o)) => o,
            _ => Map::new(),
        };
        Self {
            forms: Map::new(),
            worn: object(worn),
            images: object(images),
        }
    }

    /// Lê as três chaves do aparelho, com as trocas desta visita por cima.
    fn read(page: &impl Page, memory: &Memory) -> Self {
        let mut forms = stored_object(page, FORM_KEY);
        for (k, v) in &memory.forms {
            forms.insert(k.clone(), Value::String(v.clone()));
        }
        let mut worn = stored_object(page, WORN_KEY);
        for (k, v) in &memory.worn {
            worn.insert(k.clone(), Value::from(if *v { "com" } else { "sem" }));
        }
        let mut images = stored_object(page, IMAGE_KEY);
        for (k, v) in &memory.images {
            images.insert(k.clone(), Value::from(*v));
        }
        Self {
            forms,
            worn,
            images,
        }
    }
}

/// `formaRenomeada`.
fn renamed_form(monster: &str, form: &str) -> String {
    FORM_RENAMES
        .iter()
        .find(|(m, from, _)| *m == monster && *from == form)
        .map_or_else(|| form.to_owned(), |(_, _, to)| (*to).to_owned())
}

/// `formaEscolhidaDaPeca`: a forma guardada para a linha, com o id renomeado.
fn chosen_form(row: &RosterRow, choices: &Choices) -> Option<String> {
    if row.id.is_empty() {
        return None;
    }
    let f = choices.forms.get(&row.id).filter(|v| truthy(Some(v)))?;
    let monster = row.creature_id.as_deref().unwrap_or_default();
    Some(renamed_form(monster, &js_text(f)))
}

/// `modeloNaForma`: a criatura da forma, ou a de base.
fn model_in_form<'a>(base: &'a Value, form: Option<&str>) -> &'a Value {
    let Some(form) = form else {
        return base;
    };
    let id = renamed_form(
        base.get("id").and_then(Value::as_str).unwrap_or_default(),
        form,
    );
    base.get("formas")
        .and_then(Value::as_array)
        .and_then(|l| {
            l.iter()
                .find(|f| f.get("id").and_then(Value::as_str) == Some(&id))
        })
        .and_then(|f| given(f.get("criatura")))
        .unwrap_or(base)
}

/// `modeloDaPeca`: o modelo da linha (na forma escolhida), ou nada fora do bestiário.
fn model_of<'a>(row: &RosterRow, bestiary: &'a Bestiary, choices: &Choices) -> Option<&'a Value> {
    let base = bestiary.get(row.creature_id.as_deref()?)?;
    Some(model_in_form(base, chosen_form(row, choices).as_deref()))
}

/// `escolhaDe` do `defesa-vestida.ts`: `Some(true)` com o equipamento, `Some(false)` sem, nada se não veste.
fn worn_choice(id: &str, combat: Option<&Value>, choices: &Choices) -> Option<bool> {
    let c = combat?;
    let worn = given(c.get("vestida")).filter(|v| truthy(Some(v)))?;
    match choices.worn.get(id).and_then(Value::as_str) {
        Some("com") => Some(true),
        Some("sem") => Some(false),
        _ => Some(js_number(worn.get("defesa")) >= js_number(c.get("defesa"))),
    }
}

/// `defesaOutraDe`: a Defesa do estado que a mesa não usa agora, para a criatura de base.
fn other_defense(monster: &str, bestiary: &Bestiary, choices: &Choices) -> Option<Value> {
    let cb = bestiary.get(monster)?.get("combate");
    let wearing = worn_choice(monster, cb, choices)?;
    let cb = cb?;
    let v = if wearing {
        cb.get("defesa")
    } else {
        cb.get("vestida").and_then(|w| w.get("defesa"))
    };
    Some(v.cloned().unwrap_or(Value::Null))
}

/// `defesaNaMesaDe`: a Defesa que a mesa usa para a criatura de base.
fn table_defense(monster: &str, bestiary: &Bestiary, choices: &Choices) -> Option<Value> {
    let cb = bestiary.get(monster)?.get("combate")?;
    let v = if worn_choice(monster, Some(cb), choices) == Some(true) {
        cb.get("vestida").and_then(|w| w.get("defesa"))
    } else {
        cb.get("defesa")
    };
    given(v).cloned()
}

/// `imagemDe`: o caminho da imagem escolhida, ou nada sem imagem.
fn image_of(m: &Value, choices: &Choices) -> Option<String> {
    let images = m.get("imagens").and_then(Value::as_array)?;
    let first = images.first().filter(|v| truthy(Some(v)))?;
    let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
    let n = choices
        .images
        .get(id)
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
        .unwrap_or(1);
    let at = usize::try_from(n - 1).unwrap_or(0);
    let pick = images.get(at).filter(|v| truthy(Some(v))).unwrap_or(first);
    Some(js_text(pick))
}

/// A pasta da galeria nova, em que cada imagem (1200 px de largura) tem a miniatura `<nome>_mini.webp` (384 px).
const GALLERY: &str = "bestiario-galeria/";

/// A miniatura de uma imagem da galeria; nada fora dela.
fn mini_of(src: &str) -> Option<String> {
    let stem = src.strip_prefix(GALLERY)?.strip_suffix(".webp")?;
    Some(format!("{GALLERY}{stem}_mini.webp"))
}

/// O `srcset` da arte do cartão da lista: o navegador baixa a miniatura quando ela basta para a largura do cartão.
fn srcset(base: &str, src: &str) -> String {
    mini_of(src).map_or_else(String::new, |mini| {
        format!(
            " srcset=\"{} 384w, {} 1200w\" sizes=\"(max-width: 34rem) calc(100vw - 2rem), 20rem\"",
            escape(&format!("{base}{mini}")),
            escape(&format!("{base}{src}")),
        )
    })
}

/// Põe na criatura inteira (`dados/criatura/<id>.json`, que segue o site atual) as `imagens` do bestiário magro, que
/// são as da galeria. As formas mostram a mesma criatura, com as mesmas imagens.
fn with_gallery(whole: &mut Value, slim: &Value) {
    let Some(images) = slim.get("imagens") else {
        return;
    };
    whole["imagens"] = images.clone();
    let forms = whole.get_mut("formas").and_then(Value::as_array_mut);
    for form in forms.into_iter().flatten() {
        if let Some(c) = form.get_mut("criatura").and_then(Value::as_object_mut) {
            c.insert("imagens".to_owned(), images.clone());
        }
    }
}

/// O resumo de combate da criatura da linha (`resumoDe` com `baseResumo`, só os campos que a lista mostra).
#[derive(Debug, Clone, PartialEq)]
struct Summary {
    weapon: Value,
    attack: Value,
    damage: Value,
    defense: Option<Value>,
    soak: [Value; 3],
    pierce: Value,
    speed: Option<Value>,
}

fn summary(m: Option<&Value>, row: &RosterRow, choices: &Choices) -> Summary {
    let monster = row.creature_id.as_deref().unwrap_or_default();
    let cb0 = m.and_then(|m| m.get("combate"));
    let wearing = worn_choice(monster, cb0, choices) == Some(true);
    let empty = Value::Object(Map::new());
    let cb = cb0.unwrap_or(&empty);
    let worn = cb.get("vestida").filter(|_| wearing);
    let a0 = cb
        .get("ataques")
        .and_then(Value::as_array)
        .and_then(|l| l.first());
    let s = |v: Option<&Value>| Value::String(text_or_empty(v));
    let pool = match (worn, a0) {
        (Some(w), Some(_)) => w
            .get("pools")
            .and_then(Value::as_array)
            .and_then(|p| p.first())
            .cloned()
            .unwrap_or(Value::Null),
        (_, Some(a)) => a.get("pool").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let base_soak = worn.map_or_else(|| cb.get("absorcao"), |w| w.get("absorcao"));
    let base_soak = given(base_soak).filter(|v| truthy(Some(v)));
    let soak_of = |k: &str| -> Value {
        let v = base_soak.and_then(|b| b.get(k));
        if truthy(v) {
            v.cloned().unwrap_or(Value::from(0))
        } else {
            Value::from(0)
        }
    };
    let base_defense = if wearing {
        worn.and_then(|w| w.get("defesa"))
    } else {
        cb.get("defesa")
    };
    let base_pierce = if wearing {
        worn.and_then(|w| w.get("nivel"))
    } else {
        cb.get("resistenciaPerfuracao")
    };
    let base = Summary {
        weapon: s(a0.and_then(|a| a.get("nome"))),
        attack: s(Some(&pool)),
        damage: Value::String(a0.map_or_else(String::new, |a| {
            fmt_damage(&given(a.get("dano")).map(js_text).unwrap_or_default())
        })),
        defense: given(base_defense).cloned(),
        soak: [soak_of("impacto"), soak_of("corte"), soak_of("perfuracao")],
        pierce: if truthy(base_pierce) {
            base_pierce.cloned().unwrap_or(Value::from(0))
        } else {
            Value::from(0)
        },
        speed: a0.and_then(|a| given(a.get("speed"))).cloned(),
    };
    let ov = row.data.as_ref().filter(|d| d.is_object());
    let o = |k: &str| ov.and_then(|d| given(d.get(k))).cloned();
    let os = |k: &str| {
        ov.and_then(|d| d.get("soak"))
            .and_then(|s| given(s.get(k)))
            .cloned()
    };
    Summary {
        weapon: o("arma").unwrap_or(base.weapon),
        attack: o("ataque").unwrap_or(base.attack),
        damage: o("dano").unwrap_or(base.damage),
        defense: o("defesa").or(base.defense),
        soak: [
            os("impacto").unwrap_or_else(|| base.soak[0].clone()),
            os("corte").unwrap_or_else(|| base.soak[1].clone()),
            os("perfuracao").unwrap_or_else(|| base.soak[2].clone()),
        ],
        pierce: o("resistPerf").unwrap_or(base.pierce),
        speed: o("velocidade").or(base.speed),
    }
}

// ------------------------------------------------------------ o HTML

fn row_text(v: Option<&String>) -> &str {
    v.map_or("", String::as_str)
}

/// `nomeExibido`: o apelido, o nome do modelo ou o id da criatura.
fn shown_name(row: &RosterRow, m: Option<&Value>) -> String {
    let nick = row_text(row.nickname.as_ref());
    if !nick.is_empty() {
        return nick.to_owned();
    }
    let name = m.and_then(|m| m.get("nome"));
    if truthy(name) {
        return name.map(js_text).unwrap_or_default();
    }
    row.creature_id
        .clone()
        .unwrap_or_else(|| "undefined".into())
}

fn data_of(row: &RosterRow) -> Option<&Value> {
    row.data.as_ref()
}

/// `seletorFormaDaPecaHTML`.
fn form_picker(row: &RosterRow, bestiary: &Bestiary, choices: &Choices) -> String {
    let monster = row.creature_id.as_deref().unwrap_or_default();
    let Some(base) = bestiary.get(monster) else {
        return String::new();
    };
    let forms = base.get("formas").and_then(Value::as_array);
    if row.id.is_empty() || forms.is_none_or(Vec::is_empty) {
        return String::new();
    }
    let main = base.get("formaPrincipal").cloned().unwrap_or(Value::Null);
    let chosen = chosen_form(row, choices)
        .unwrap_or_else(|| main.get("id").map(js_text).unwrap_or_default());
    let options: String = std::iter::once(&main)
        .chain(forms.into_iter().flatten())
        .map(|f| {
            let id = f.get("id").map(js_text).unwrap_or_default();
            let selected = if id == chosen { " selected" } else { "" };
            format!(
                "<option value=\"{}\"{selected}>{}</option>",
                escape(&id),
                escape(&f.get("nome").map(js_text).unwrap_or_default())
            )
        })
        .collect();
    let hp = data_of(row)
        .and_then(|d| given(d.get("pv")))
        .or_else(|| {
            model_of(row, bestiary, choices)
                .and_then(|m| m.get("combate"))
                .and_then(|c| given(c.get("pv")))
        })
        .map_or_else(|| "-".to_owned(), js_text);
    format!(
        "<label>Forma <select data-forma-peca=\"{}\" data-forma-monstro=\"{}\">{options}</select></label><span class=\"muted\"> · PV da forma {}</span>",
        escape(&row.id),
        escape(monster),
        escape(&hp)
    )
}

fn elements_html(m: &Value) -> String {
    let list = |k: &str| -> Vec<String> {
        m.get("combate")
            .and_then(|c| c.get(k))
            .and_then(Value::as_array)
            .map(|l| l.iter().map(js_text).collect())
            .unwrap_or_default()
    };
    let mut out = String::new();
    for (k, class, title, mark) in [
        ("fraquezas", "el-fraco", "Fraqueza", "▼"),
        ("resistencias", "el-forte", "Resistência", "▲"),
        ("imunidades", "el-imune", "Imunidade", "◆"),
    ] {
        for e in list(k) {
            out.push_str(&format!(
                "<span class=\"el {class}\" title=\"{title}\">{mark} {}</span>",
                escape(&e)
            ));
        }
    }
    out
}

/// O que a lista precisa para desenhar cada criatura.
#[derive(Debug)]
pub struct View<'a> {
    pub base: &'a str,
    pub is_master: bool,
    pub bestiary: &'a Bestiary,
    choices: &'a Choices,
}

/// O cartão de uma criatura na grade.
fn card_html(row: &RosterRow, v: &View<'_>) -> String {
    let m = model_of(row, v.bestiary, v.choices);
    let monster = row.creature_id.as_deref().unwrap_or_default();
    let Some(m) = m else {
        let rm = if v.is_master {
            format!(
                "<div class=\"cri-acoes\"><button class=\"btn mini perigo cri-rm\" data-cr=\"{}\">Remover</button></div>",
                escape(&row.id)
            )
        } else {
            String::new()
        };
        return format!(
            "<div class=\"cri-card\"><div class=\"cri-corpo\"><span class=\"muted\">Criatura fora do bestiário ({})</span>\n        {rm}</div></div>",
            escape(monster)
        );
    };
    let r = summary(Some(m), row, v.choices);
    let empty = Value::Object(Map::new());
    let cb = m.get("combate").unwrap_or(&empty);
    let hp = data_of(row)
        .and_then(|d| given(d.get("pv")))
        .or_else(|| given(cb.get("pv")));
    let nick = row_text(row.nickname.as_ref());
    let variant = !nick.is_empty()
        || data_of(row).is_some_and(|d| d.as_object().is_some_and(|o| !o.is_empty()));
    let id = m.get("id").map(js_text).unwrap_or_default();
    let name = m.get("nome").map(js_text).unwrap_or_default();
    let threat = m
        .get("ameaca")
        .map(js_text)
        .unwrap_or_else(|| "undefined".into());
    let st = stars(m.get("ameaca"));
    // `m.formaPrincipal?.id || ''`: a forma em que o card abre
    let main_form = m
        .get("formaPrincipal")
        .and_then(|f| f.get("id"))
        .filter(|f| truthy(Some(f)))
        .map(js_text)
        .unwrap_or_default();
    let art = match image_of(m, v.choices) {
        Some(src) => format!(
            "<figure class=\"cri-arte\" data-mon=\"{id}\" data-forma-card=\"{form}\"><img src=\"{}\"{} alt=\"{}\" loading=\"lazy\" />\n             <span class=\"cri-am\" title=\"Ameaça {threat}/6\">{st}</span>\n             {}</figure>",
            escape(&format!("{}{src}", v.base)),
            srcset(v.base, &src),
            escape(&name),
            if variant {
                "<span class=\"cri-var\">variante</span>"
            } else {
                ""
            },
            id = escape(&id),
            form = escape(&main_form),
            threat = escape(&threat),
        ),
        None => {
            let cap = if truthy(m.get("nome")) {
                js_trim(&name)
                    .chars()
                    .next()
                    .map(String::from)
                    .unwrap_or_default()
            } else {
                "?".to_owned()
            };
            format!(
                "<figure class=\"cri-arte\" data-mon=\"{}\" data-forma-card=\"{}\"><span class=\"cap\">{}</span>\n             <span class=\"cri-am\">{st}</span></figure>",
                escape(&id),
                escape(&main_form),
                escape(&cap)
            )
        }
    };
    let english = m.get("nomeIngles");
    let sub = if nick.is_empty() {
        if truthy(english) && english.map(js_text) != Some(name.clone()) {
            format!(
                " <span class=\"cri-en\">({})</span>",
                escape(&english.map(js_text).unwrap_or_default())
            )
        } else {
            String::new()
        }
    } else {
        format!(" <span class=\"cri-en\">({})</span>", escape(&name))
    };
    let spark = if truthy(m.get("centelha")) {
        format!(
            "<span class=\"cri-b\">Cent {}</span>",
            escape(&m.get("centelha").map(js_text).unwrap_or_default())
        )
    } else {
        String::new()
    };
    let other = if data_of(row).and_then(|d| given(d.get("defesa"))).is_none() {
        other_defense(monster, v.bestiary, v.choices)
            .filter(|o| !o.is_null())
            .map(|o| format!(" <span class=\"muted\" title=\"A outra Defesa: com ou sem o equipamento; troque no card (D-206)\">({})</span>", escape(&js_text(&o))))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let size = if truthy(m.get("tamanho")) {
        format!(
            "<span class=\"cri-b\">{}</span>",
            escape(&m.get("tamanho").map(js_text).unwrap_or_default())
        )
    } else {
        String::new()
    };
    let attack = if truthy(Some(&r.attack)) {
        let weapon = if truthy(Some(&r.weapon)) {
            js_text(&r.weapon)
        } else {
            "Ataque".to_owned()
        };
        let speed = r
            .speed
            .as_ref()
            .map(|s| format!(" · vel {}", escape(&js_text(s))))
            .unwrap_or_default();
        format!(
            "<div class=\"cri-atk\">{}: <b>{}</b> · dano <b>{}</b>{speed}</div>",
            escape(&weapon),
            escape(&js_text(&r.attack)),
            escape(&js_text(&r.damage))
        )
    } else {
        String::new()
    };
    let gate = if truthy(Some(&r.pierce)) {
        format!(" · gate N{}", escape(&js_text(&r.pierce)))
    } else {
        String::new()
    };
    let elements = elements_html(m);
    let elements = if elements.is_empty() {
        String::new()
    } else {
        format!("<div class=\"cri-el besta-elem\">{elements}</div>")
    };
    let rid = escape(&row.id);
    let shared = row.visible_to_players == Some(true);
    let (notes, picker, master_buttons) = if v.is_master {
        let (title, label) = if shared {
            ("Esconder dos jogadores", "👁 liberada")
        } else {
            ("Liberar para os jogadores", "🙈 só você")
        };
        (
            format!(
                "<textarea class=\"cri-notas\" data-cr=\"{rid}\" rows=\"2\" placeholder=\"Anotações do mestre\">{}</textarea>",
                escape(row_text(row.notes.as_ref()))
            ),
            form_picker(row, v.bestiary, v.choices),
            format!(
                "\n            <button class=\"btn-fant cri-vis\" data-cr=\"{rid}\" title=\"{title}\">{label}</button>\n            <button class=\"btn mini cri-edit\" data-cr=\"{rid}\">✎ variante</button>\n            <button class=\"btn-fant perigo cri-rm\" data-cr=\"{rid}\" title=\"Remover da campanha\">✕</button>"
            ),
        )
    } else {
        (String::new(), String::new(), String::new())
    };
    let private = if v.is_master && !shared {
        " privada"
    } else {
        ""
    };
    let defense = r
        .defense
        .as_ref()
        .map_or_else(|| MISSING.to_owned(), js_text);
    let hp = hp.map_or_else(|| MISSING.to_owned(), js_text);
    format!(
        "<article class=\"cri-card{private}\" data-cr=\"{rid}\">\n        {art}\n        <div class=\"cri-corpo\">\n          <div class=\"cri-nome\">{shown}{sub}</div>\n          <div class=\"cri-badges\">\n            <span class=\"cri-b\">A{threat}</span>\n            {spark}\n            <span class=\"cri-b\">PV {hp}</span>\n            <span class=\"cri-b\">Def {defense}{other}</span>\n            {size}\n          </div>\n          {attack}\n          <div class=\"cri-atk\">Abs <b>{i}/{c}/{p}</b>{gate}</div>\n          {elements}\n          {notes}\n          {picker}\n          <div class=\"cri-acoes\">\n            <button class=\"btn mini ver-card\" data-mon=\"{card}\" data-forma-card=\"{form}\">Card ›</button>{master_buttons}\n          </div>\n        </div>\n      </article>",
        shown = escape(&shown_name(row, Some(m))),
        threat = escape(&threat),
        hp = escape(&hp),
        defense = escape(&defense),
        i = escape(&js_text(&r.soak[0])),
        c = escape(&js_text(&r.soak[1])),
        p = escape(&js_text(&r.soak[2])),
        card = escape(&id),
        form = escape(&main_form),
    )
}

/// A ordem escolhida (`filtro-ordem`): o valor de cada linha.
enum SortKey {
    Number(f64),
    Text(String),
}

fn sort_key(row: &RosterRow, m: Option<&Value>, order: &str) -> SortKey {
    match order {
        "ameaca" => SortKey::Number(-js_number(m.and_then(|m| given(m.get("ameaca"))))),
        "pv" => {
            let v = data_of(row).and_then(|d| given(d.get("pv"))).or_else(|| {
                m.and_then(|m| m.get("combate"))
                    .and_then(|c| given(c.get("pv")))
            });
            SortKey::Number(-js_number(v))
        }
        "grupo" => {
            let g = row_text(row.group.as_ref());
            let g = if g.is_empty() { "zzz" } else { g };
            SortKey::Text(format!("{g}{}", shown_name(row, m)))
        }
        _ => SortKey::Text(norm(&shown_name(row, m))),
    }
}

fn cmp_keys(a: &SortKey, b: &SortKey) -> Ordering {
    match (a, b) {
        (SortKey::Number(x), SortKey::Number(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (SortKey::Text(x), SortKey::Text(y)) => js_cmp(x, y),
        _ => Ordering::Equal,
    }
}

/// O que os filtros pedem.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub text: String,
    pub group: String,
    pub order: String,
    /// A posição no [`VISIBLE_CYCLE`].
    pub visible: usize,
}

/// A grade pintada: o HTML e o texto da contagem (nada quando a lista está vazia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Painted {
    pub html: String,
    pub count: Option<String>,
}

/// `pintar`: filtra, ordena e desenha.
#[must_use]
pub fn paint(rows: &[RosterRow], f: &Filters, v: &View<'_>) -> Painted {
    if rows.is_empty() {
        let t = if v.is_master {
            EMPTY_ROSTER_MASTER
        } else {
            EMPTY_ROSTER_PLAYER
        };
        return Painted {
            html: format!("<p class=\"vazio\">{t}</p>"),
            count: None,
        };
    }
    let q = norm(js_trim(&f.text));
    let mut items: Vec<(&RosterRow, Option<&Value>)> = rows
        .iter()
        .map(|r| (r, model_of(r, v.bestiary, v.choices)))
        .filter(|(c, m)| {
            if !f.group.is_empty() && c.group.as_deref() != Some(f.group.as_str()) {
                return false;
            }
            let shared = c.visible_to_players == Some(true);
            if f.visible == 1 && !shared || f.visible == 2 && shared {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            let field = |k: &str| text_or_empty(m.and_then(|m| m.get(k)));
            norm(&format!(
                "{} {} {} {} {}",
                shown_name(c, *m),
                field("nomeIngles"),
                field("categoria"),
                row_text(c.notes.as_ref()),
                row_text(c.group.as_ref())
            ))
            .contains(&q)
        })
        .collect();
    let keyed: Vec<SortKey> = items
        .iter()
        .map(|(c, m)| sort_key(c, *m, &f.order))
        .collect();
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| cmp_keys(&keyed[a], &keyed[b]));
    items = order.into_iter().map(|i| items[i]).collect();
    let shared = rows
        .iter()
        .filter(|c| c.visible_to_players == Some(true))
        .count();
    let count = if v.is_master {
        format!("{} de {} · {shared} liberada(s)", items.len(), rows.len())
    } else {
        format!("{} de {}", items.len(), rows.len())
    };
    if items.is_empty() {
        let t = match f.visible {
            1 => NOTHING_SHARED_TEXT,
            2 => ALL_SHARED_TEXT,
            _ => NO_MATCH_TEXT,
        };
        return Painted {
            html: format!("<p class=\"vazio\">{t}</p>"),
            count: Some(count),
        };
    }
    let mut last: Option<String> = None;
    let mut html = String::new();
    for (c, _) in items {
        let g = row_text(c.group.as_ref()).to_owned();
        if f.order == "grupo" && last.as_deref() != Some(g.as_str()) {
            let title = if g.is_empty() { NO_GROUP_TEXT } else { &g };
            html.push_str(&format!("<h3 class=\"cri-secao\">{}</h3>", escape(title)));
            last = Some(g);
        }
        html.push_str(&card_html(c, v));
    }
    Painted {
        html,
        count: Some(count),
    }
}

/// `avatarHTML` sem ferimento: a imagem, ou a inicial na cor do nome.
/// O `src` entra escapado aqui (o caminho da imagem vem da escolha guardada no aparelho).
fn avatar_html(name: &str, src: Option<&str>, extra: &str) -> String {
    if let Some(src) = src {
        return format!(
            "<span class=\"av {extra}\"><img src=\"{}\" alt=\"\" loading=\"lazy\" /></span>",
            escape(src)
        );
    }
    let initial: String = js_trim(name)
        .chars()
        .next()
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
    let hue = name.chars().fold(7u32, |h, ch| {
        let unit = u32::from(ch.encode_utf16(&mut [0; 2])[0]);
        (h * 31 + unit) % 360
    });
    format!(
        "<span class=\"av av-vazio {extra}\" style=\"--av-h:{hue}\"><span class=\"av-i cinzel\">{}</span></span>",
        escape(&initial)
    )
}

/// Os achados da busca no bestiário (até 12, pela ordem do bestiário).
#[must_use]
pub fn search_hits<'a>(bestiary: &'a Bestiary, typed: &str) -> Option<Vec<&'a Value>> {
    let q = norm(js_trim(typed));
    if js_len(&q) < 2 {
        return None;
    }
    let field = |m: &Value, k: &str| text_or_empty(m.get(k));
    Some(
        bestiary
            .list
            .iter()
            .filter(|m| {
                norm(&format!(
                    "{} {} {}",
                    m.get("nome")
                        .map(js_text)
                        .unwrap_or_else(|| "undefined".into()),
                    field(m, "nomeIngles"),
                    field(m, "categoria")
                ))
                .contains(&q)
            })
            .take(12)
            .collect(),
    )
}

fn search_html(hits: &[&Value], v: &View<'_>) -> String {
    if hits.is_empty() {
        return format!("<li class=\"muted vazio\">{NOTHING_FOUND_TEXT}</li>");
    }
    hits.iter()
        .map(|m| {
            let id = m.get("id").map(js_text).unwrap_or_default();
            let name = m.get("nome").map(js_text).unwrap_or_default();
            let src = m
                .get("imagens")
                .and_then(Value::as_array)
                .and_then(|l| l.first())
                .filter(|f| truthy(Some(f)))
                .map(|first| {
                    let src = image_of(m, v.choices).unwrap_or_else(|| js_text(first));
                    format!("{}{}", v.base, mini_of(&src).unwrap_or(src))
                });
            let english = m.get("nomeIngles");
            let en = if truthy(english) && english.map(js_text) != Some(name.clone()) {
                format!(
                    " <span class=\"muted\">({})</span>",
                    escape(&english.map(js_text).unwrap_or_default())
                )
            } else {
                String::new()
            };
            let cb = m.get("combate");
            let hp = cb
                .and_then(|c| given(c.get("pv")))
                .map_or_else(|| MISSING.to_owned(), js_text);
            let def = table_defense(&id, v.bestiary, v.choices)
                .or_else(|| cb.and_then(|c| given(c.get("defesa"))).cloned())
                .map_or_else(|| MISSING.to_owned(), |d| js_text(&d));
            let other = other_defense(&id, v.bestiary, v.choices)
                .filter(|o| !o.is_null())
                .map(|o| format!(" <span class=\"muted\" title=\"A outra Defesa: com ou sem o equipamento (D-206)\">({})</span>", escape(&js_text(&o))))
                .unwrap_or_default();
            format!(
                "<li data-mon=\"{}\">\n        {}\n        <span class=\"r-n\">{}{en}</span>\n        <span class=\"r-m\">A{} · PV {} · Def {}{other}</span>\n      </li>",
                escape(&id),
                avatar_html(&name, src.as_deref(), "av-besta av-p"),
                escape(&name),
                escape(&m.get("ameaca").map(js_text).unwrap_or_else(|| "undefined".into())),
                escape(&hp),
                escape(&def),
            )
        })
        .collect()
}

// ------------------------------------------------------------ a página e os eventos

/// O que a janela da variante mostra ao abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantOpen {
    pub title: String,
    pub fields: VariantFields,
    /// O valor do bestiário em cada campo vazio (o `placeholder`).
    pub placeholders: VariantFields,
}

/// O que a pessoa fez na janela da variante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariantChoice {
    Save(Box<VariantFields>),
    /// "Voltar ao original": a janela continua aberta até a resposta da pergunta.
    Clear,
    /// "Cancelar" ou Esc.
    Cancel,
}

/// O que a pessoa fez na página. O navegador só entrega; [`Creatures::handle`] decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// O texto da busca no bestiário mudou.
    Search(String),
    /// O clique num achado da busca: a criatura entra na mesa.
    Add(String),
    /// Um filtro mudou (texto, grupo, ordem).
    Repaint,
    /// O botão do filtro de liberação.
    CycleVisible,
    /// As anotações mudaram: gravam depois de [`NOTES_DEBOUNCE_MS`] sem digitar.
    NotesInput {
        id: String,
        value: String,
    },
    NotesSave {
        id: String,
        value: String,
    },
    ToggleVisible(String),
    Remove(String),
    Variant(String),
    /// A forma escolhida de uma linha.
    Form {
        row: String,
        monster: String,
        form: String,
    },
    /// O "Card ›" ou o clique na arte: o card da criatura (`data-mon`), na forma do cartão (`data-forma-card`).
    OpenCard {
        id: String,
        form: String,
    },
    /// O clique na arte do card aberto (`img[data-troca]`): a outra imagem da criatura.
    CardImage(String),
    /// O "A mesa usa: … · trocar" do card aberto (`data-vestida`): a Defesa com ou sem o equipamento.
    CardWorn(String),
}

/// O que a tela faz na página. A de verdade é o DOM; o teste usa uma de mentira.
pub trait Page {
    fn html(&self, id: &str, html: &str);
    fn hidden(&self, id: &str, hidden: bool);
    fn text(&self, id: &str, text: &str);
    /// O valor de um campo (os filtros).
    fn value(&self, id: &str) -> String;
    fn set_value(&self, id: &str, value: &str);
    /// O botão do filtro de liberação: o rótulo, a dica e o destaque.
    fn cycle_button(&self, label: &str, title: &str, primary: bool);
    /// `uiConfirmar`.
    fn confirm(
        &self,
        text: &str,
        title: &str,
        ok: &str,
        danger: bool,
    ) -> impl Future<Output = bool>;
    /// `uiErro`.
    fn error(&self, text: &str);
    /// A janela da variante: `Some` a abre com os valores; `None` espera de novo a que já está aberta (depois do
    /// "Voltar ao original" desistido).
    fn variant(&self, open: Option<&VariantOpen>) -> impl Future<Output = VariantChoice>;
    fn close_variant(&self);
    /// Entrega `event` depois de `ms`, desfazendo a espera anterior da mesma `key` (o `debounce`).
    fn later(&self, key: &str, ms: u32, event: Event);
    /// Abre a janela do card com o HTML (e trava a rolagem da página).
    fn open_card(&self, html: &str);
    /// Troca o HTML do card aberto.
    fn card_body(&self, html: &str);
    /// A janela do card está aberta.
    fn card_open(&self) -> bool;
    /// O texto de um arquivo do site (`url` já com a base); nada se não chegou.
    fn fetch_text(&self, url: &str) -> impl Future<Output = Option<String>>;
    /// O texto guardado no aparelho (`localStorage`); nada se não há ou se o armazenamento recusa.
    fn stored(&self, key: &str) -> Option<String>;
    fn store(&self, key: &str, value: &str);
    /// O texto do bestiário magro ([`BESTIARY_FILE`]); nada se não chegou.
    fn bestiary(&self) -> impl Future<Output = Option<String>>;
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// A tela aberta: quem abriu, o bestiário, a lista lida e o filtro de liberação.
#[derive(Debug, Clone)]
pub struct Creatures {
    pub ctx: RosterContext,
    pub base: String,
    pub bestiary: Bestiary,
    pub rows: Vec<RosterRow>,
    visible: usize,
    /// As escolhas desta visita (valem mesmo se o armazenamento recusar).
    memory: Memory,
    /// O card aberto: a criatura e a forma.
    card: Option<(String, String)>,
    /// As criaturas inteiras já buscadas (`criaturaCompleta` guarda o que veio).
    full: HashMap<String, Value>,
    /// As tabelas do card, depois da primeira busca que deu certo.
    tables: Option<CardTables>,
}

fn to_login(page: &impl Page, base: &str) {
    page.replace(&login_url(base, &page.here()));
}

/// Os campos da janela da variante a partir de um `dados` e das anotações.
fn variant_fields(row: &RosterRow) -> VariantFields {
    let d = data_of(row);
    let t = |k: &str| {
        d.and_then(|d| given(d.get(k)))
            .map(js_text)
            .unwrap_or_default()
    };
    let soak = |k: &str| {
        d.and_then(|d| d.get("soak"))
            .and_then(|s| given(s.get(k)))
            .map(js_text)
            .unwrap_or_default()
    };
    let st = |k: &str| text_or_empty(d.and_then(|d| d.get(k)));
    VariantFields {
        nickname: row_text(row.nickname.as_ref()).to_owned(),
        group: row_text(row.group.as_ref()).to_owned(),
        hp: t("pv"),
        defense: t("defesa"),
        speed: t("velocidade"),
        attack: st("ataque"),
        damage: st("dano"),
        absorb_impact: soak("impacto"),
        absorb_cut: soak("corte"),
        absorb_pierce: soak("perfuracao"),
        notes: row_text(row.notes.as_ref()).to_owned(),
    }
}

fn placeholders(cb: Option<&Value>) -> VariantFields {
    let g = |v: Option<&Value>| given(v).map(js_text).unwrap_or_default();
    let a0 = cb
        .and_then(|c| c.get("ataques"))
        .and_then(Value::as_array)
        .and_then(|l| l.first());
    let abs = cb.and_then(|c| c.get("absorcao"));
    let soak = |k: &str| given(abs.and_then(|a| a.get(k))).map_or_else(|| "0".to_owned(), js_text);
    VariantFields {
        hp: g(cb.and_then(|c| c.get("pv"))),
        defense: g(cb.and_then(|c| c.get("defesa"))),
        speed: g(a0.and_then(|a| a.get("speed"))),
        attack: text_or_empty(a0.and_then(|a| a.get("pool"))),
        damage: text_or_empty(a0.and_then(|a| a.get("dano"))),
        absorb_impact: soak("impacto"),
        absorb_cut: soak("corte"),
        absorb_pierce: soak("perfuracao"),
        ..VariantFields::default()
    }
}

/// Abre as criaturas: o mestre ganha a dica, a busca e o botão de liberação; o bestiário chega e a lista é lida.
/// `None` quando a sessão acabou.
pub async fn open(
    page: &impl Page,
    api: &impl RosterApi,
    base: &str,
    ctx: RosterContext,
) -> Option<Creatures> {
    if ctx.is_master {
        page.hidden(ids::SEARCH_WRAP, false);
        page.hidden(ids::TIP, false);
        page.hidden(ids::FILTER_VISIBLE, false);
    }
    let bestiary = match page.bestiary().await {
        Some(t) => Bestiary::parse(&t),
        None => Bestiary::default(),
    };
    if bestiary.is_empty() {
        page.error(BESTIARY_FAILED_TEXT);
    }
    let mut s = Creatures {
        ctx,
        base: base.to_owned(),
        bestiary,
        rows: Vec::new(),
        visible: 0,
        memory: Memory::default(),
        card: None,
        full: HashMap::new(),
        tables: None,
    };
    if s.ctx.is_master {
        s.paint_button(page);
    }
    s.reload(page, api).await.then_some(s)
}

impl Creatures {
    fn paint_button(&self, page: &impl Page) {
        let (label, title) = VISIBLE_CYCLE[self.visible];
        page.cycle_button(label, title, self.visible != 0);
    }

    fn choices(&self, page: &impl Page) -> Choices {
        Choices::read(page, &self.memory)
    }

    /// `pintar`.
    pub fn repaint(&self, page: &impl Page) {
        let choices = self.choices(page);
        let v = View {
            base: &self.base,
            is_master: self.ctx.is_master,
            bestiary: &self.bestiary,
            choices: &choices,
        };
        let f = Filters {
            text: page.value(ids::FILTER_TEXT),
            group: page.value(ids::FILTER_GROUP),
            order: page.value(ids::FILTER_ORDER),
            visible: self.visible,
        };
        let p = paint(&self.rows, &f, &v);
        if let Some(c) = &p.count {
            page.text(ids::COUNT, c);
        }
        page.html(ids::GRID, &p.html);
    }

    /// `carregar`: lê a lista, refaz os grupos do filtro e pinta. Falso quando a sessão acabou.
    pub async fn reload(&mut self, page: &impl Page, api: &impl RosterApi) -> bool {
        let rows = match api.roster_read(&self.ctx).await {
            Remote::Ready(RosterRead::Rows(rows)) => rows,
            Remote::Ready(RosterRead::Failed(m)) => {
                page.html(ids::GRID, &format!("<p class=\"erro\">{}</p>", escape(&m)));
                return true;
            }
            Remote::Unreachable => {
                page.html(
                    ids::GRID,
                    &format!("<p class=\"erro\">{}</p>", escape(UNREACHABLE_TEXT)),
                );
                return true;
            }
            Remote::NoSession => {
                to_login(page, &self.base);
                return false;
            }
        };
        self.rows = rows;
        let mut groups: Vec<String> = self
            .rows
            .iter()
            .filter_map(|c| c.group.clone().filter(|g| !g.is_empty()))
            .collect();
        groups.sort_by(|a, b| js_cmp(a, b));
        groups.dedup();
        let before = page.value(ids::FILTER_GROUP);
        let options: String =
            std::iter::once("<option value=\"\">todos os grupos</option>".to_owned())
                .chain(
                    groups
                        .iter()
                        .map(|g| format!("<option value=\"{0}\">{0}</option>", escape(g))),
                )
                .collect();
        page.html(ids::FILTER_GROUP, &options);
        let kept = if groups.contains(&before) {
            before
        } else {
            String::new()
        };
        page.set_value(ids::FILTER_GROUP, &kept);
        page.hidden(ids::FILTERS, self.rows.is_empty());
        self.repaint(page);
        true
    }

    fn row(&self, id: &str) -> Option<&RosterRow> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Uma ação de quem está na página. Falso quando a sessão acabou (a página já foi para a entrada).
    pub async fn handle(&mut self, page: &impl Page, api: &impl RosterApi, event: Event) -> bool {
        match event {
            Event::Repaint => self.repaint(page),
            Event::CycleVisible => {
                self.visible = (self.visible + 1) % VISIBLE_CYCLE.len();
                self.paint_button(page);
                self.repaint(page);
            }
            Event::Search(typed) => {
                let choices = self.choices(page);
                let v = View {
                    base: &self.base,
                    is_master: self.ctx.is_master,
                    bestiary: &self.bestiary,
                    choices: &choices,
                };
                match search_hits(&self.bestiary, &typed) {
                    None => page.hidden(ids::RESULTS, true),
                    Some(hits) => {
                        page.html(ids::RESULTS, &search_html(&hits, &v));
                        page.hidden(ids::RESULTS, false);
                    }
                }
            }
            Event::Add(id) => return self.add(page, api, &id).await,
            Event::NotesInput { id, value } => {
                let key = format!("notas:{id}");
                page.later(&key, NOTES_DEBOUNCE_MS, Event::NotesSave { id, value });
            }
            Event::NotesSave { id, value } => {
                let edit = RosterEdit::Notes { id, notes: value };
                if matches!(api.roster_edit(&edit).await, Remote::NoSession) {
                    to_login(page, &self.base);
                    return false;
                }
            }
            Event::ToggleVisible(id) => return self.toggle(page, api, &id).await,
            Event::Remove(id) => return self.remove(page, api, &id).await,
            Event::Variant(id) => return self.variant(page, api, &id).await,
            Event::Form { row, monster, form } => {
                let Some(base) = self.bestiary.get(&monster) else {
                    return true;
                };
                let main = base
                    .get("formaPrincipal")
                    .and_then(|f| f.get("id"))
                    .and_then(Value::as_str);
                let exists = main == Some(form.as_str())
                    || base
                        .get("formas")
                        .and_then(Value::as_array)
                        .is_some_and(|l| {
                            l.iter()
                                .any(|f| f.get("id").and_then(Value::as_str) == Some(&form))
                        });
                if row.is_empty() || !exists {
                    return true;
                }
                self.memory.forms.insert(row.clone(), form.clone());
                let mut o = stored_object(page, FORM_KEY);
                o.insert(row, Value::String(form));
                page.store(FORM_KEY, &Value::Object(o).to_string());
                self.repaint(page);
            }
            Event::OpenCard { id, form } => self.open_card(page, id, form).await,
            Event::CardImage(id) => {
                if self.swap_image(page, &id) {
                    self.repaint_card(page);
                    self.repaint(page);
                }
            }
            Event::CardWorn(id) => {
                if self.swap_worn(page, &id) {
                    self.repaint_card(page);
                    self.repaint(page);
                }
            }
        }
        true
    }

    /// O card de `(id, form)`: a criatura inteira, se já chegou, ou a do bestiário magro; na forma.
    fn card_html(&self, page: &impl Page, id: &str, form: &str) -> Option<String> {
        let whole = self.full.get(id).or_else(|| self.bestiary.get(id))?;
        let m = model_in_form(whole, Some(form));
        let choices = self.choices(page);
        let empty = CardTables::default();
        let v = CardView {
            base: &self.base,
            choices: &choices,
            tables: self.tables.as_ref().unwrap_or(&empty),
            still: false,
        };
        Some(creature_card(m, &v))
    }

    /// Abre o card já com o bestiário magro e o refaz quando chega a criatura inteira (a prosa, os atributos e o
    /// resto), se a janela ainda mostra a mesma criatura.
    async fn open_card(&mut self, page: &impl Page, id: String, form: String) {
        if self.bestiary.get(&id).is_none() {
            return;
        }
        let Some(html) = self.card_html(page, &id, &form) else {
            return;
        };
        page.open_card(&html);
        self.card = Some((id.clone(), form.clone()));
        let had = self.full.contains_key(&id);
        if self.tables.is_none()
            && let Some(t) = page
                .fetch_text(&format!("{}{CARD_TABLES_FILE}", self.base))
                .await
        {
            self.tables = Some(CardTables::parse(&t));
        }
        if !had {
            let url = format!("{}{CREATURE_DIR}/{}.json", self.base, encode_component(&id));
            // a falha não fica guardada: a próxima abertura tenta de novo (a rede pode ter voltado)
            if let Some(mut v) = page
                .fetch_text(&url)
                .await
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .filter(Value::is_object)
            {
                if let Some(slim) = self.bestiary.get(&id) {
                    with_gallery(&mut v, slim);
                }
                self.full.insert(id.clone(), v);
            }
        }
        if page.card_open() && self.card.as_ref() == Some(&(id, form)) {
            self.repaint_card(page);
        }
    }

    /// Redesenha o card aberto (depois de uma troca), se há um.
    fn repaint_card(&self, page: &impl Page) {
        if !page.card_open() {
            return;
        }
        if let Some((id, form)) = &self.card
            && let Some(html) = self.card_html(page, id, form)
        {
            page.card_body(&html);
        }
    }

    /// `alternarImagem`: a próxima imagem da criatura que tem duas. Falso quando não tem.
    fn swap_image(&mut self, page: &impl Page, id: &str) -> bool {
        let Some(m) = self.bestiary.get(id) else {
            return false;
        };
        let images = m.get("imagens").and_then(Value::as_array);
        let len = images.map_or(0, Vec::len);
        if !images
            .and_then(|l| l.get(1))
            .is_some_and(|s| truthy(Some(s)))
        {
            return false;
        }
        let now = card::image_number(id, len, &self.choices(page));
        let next = now % i64::try_from(len).unwrap_or(i64::MAX) + 1;
        self.memory.images.insert(id.to_owned(), next);
        let mut o = stored_object(page, IMAGE_KEY);
        if next > 1 {
            o.insert(id.to_owned(), Value::from(next));
        } else {
            o.shift_remove(id);
        }
        page.store(IMAGE_KEY, &Value::Object(o).to_string());
        true
    }

    /// `alternarVestida`: a Defesa com ou sem o equipamento. Falso quando a criatura não veste nada.
    fn swap_worn(&mut self, page: &impl Page, id: &str) -> bool {
        let Some(cb) = self.bestiary.get(id).and_then(|m| m.get("combate")) else {
            return false;
        };
        let Some(now) = worn_choice(id, Some(cb), &self.choices(page)) else {
            return false;
        };
        let next = !now;
        // `escolhaPadrao`: a da maior Defesa (empate: com o equipamento)
        let default = js_number(cb.get("vestida").and_then(|w| given(w.get("defesa"))))
            >= js_number(given(cb.get("defesa")));
        self.memory.worn.insert(id.to_owned(), next);
        let mut o = stored_object(page, WORN_KEY);
        if next == default {
            o.shift_remove(id);
        } else {
            o.insert(id.to_owned(), Value::from(if next { "com" } else { "sem" }));
        }
        page.store(WORN_KEY, &Value::Object(o).to_string());
        true
    }

    async fn add(&mut self, page: &impl Page, api: &impl RosterApi, id: &str) -> bool {
        match api.roster_add(&self.ctx, id).await {
            Remote::Ready(RosterWrite::Done) => {
                page.set_value(ids::SEARCH, "");
                page.hidden(ids::RESULTS, true);
                self.reload(page, api).await
            }
            Remote::Ready(RosterWrite::Failed(t)) => {
                page.error(&t);
                true
            }
            Remote::Unreachable => {
                page.error(UNREACHABLE_TEXT);
                true
            }
            Remote::NoSession => {
                to_login(page, &self.base);
                false
            }
        }
    }

    async fn toggle(&mut self, page: &impl Page, api: &impl RosterApi, id: &str) -> bool {
        let Some(current) = self.row(id).map(|c| c.visible_to_players == Some(true)) else {
            return true;
        };
        match api.roster_toggle_visible(id, current).await {
            Remote::Ready(RosterWrite::Done) => self.reload(page, api).await,
            Remote::Ready(RosterWrite::Failed(t)) => {
                page.error(&t);
                true
            }
            Remote::Unreachable => {
                page.error(UNREACHABLE_TEXT);
                true
            }
            Remote::NoSession => {
                to_login(page, &self.base);
                false
            }
        }
    }

    /// Uma edição sem aviso, e a lista de novo (como no site, mesmo se o pedido falhou).
    async fn quiet(&mut self, page: &impl Page, api: &impl RosterApi, edit: RosterEdit) -> bool {
        if matches!(api.roster_edit(&edit).await, Remote::NoSession) {
            to_login(page, &self.base);
            return false;
        }
        self.reload(page, api).await
    }

    async fn remove(&mut self, page: &impl Page, api: &impl RosterApi, id: &str) -> bool {
        if !page
            .confirm(
                ROSTER_REMOVE_TEXT,
                ROSTER_REMOVE_TITLE,
                ROSTER_REMOVE_OK,
                true,
            )
            .await
        {
            return true;
        }
        self.quiet(page, api, RosterEdit::Remove { id: id.to_owned() })
            .await
    }

    async fn variant(&mut self, page: &impl Page, api: &impl RosterApi, id: &str) -> bool {
        let Some(row) = self.row(id).cloned() else {
            return true;
        };
        let choices = self.choices(page);
        let m = model_of(&row, &self.bestiary, &choices);
        let cb = m.and_then(|m| m.get("combate"));
        let name = m.and_then(|m| m.get("nome"));
        let title = if truthy(name) {
            name.map(js_text).unwrap_or_default()
        } else {
            row.creature_id
                .clone()
                .unwrap_or_else(|| "undefined".into())
        };
        let opened = VariantOpen {
            title: format!("Variante de {title}"),
            fields: variant_fields(&row),
            placeholders: placeholders(cb),
        };
        let base_soak: Option<Map<String, Value>> = cb
            .and_then(|c| c.get("absorcao"))
            .and_then(Value::as_object)
            .cloned();
        let mut ask = Some(&opened);
        loop {
            match page.variant(ask.take()).await {
                VariantChoice::Cancel => return true,
                VariantChoice::Clear => {
                    if !page.confirm(CLEAR_TEXT, CLEAR_TITLE, CLEAR_OK, false).await {
                        continue;
                    }
                    page.close_variant();
                    return self
                        .quiet(page, api, RosterEdit::ClearVariant { id: id.to_owned() })
                        .await;
                }
                VariantChoice::Save(fields) => {
                    page.close_variant();
                    return match api
                        .roster_save_variant(id, &fields, base_soak.as_ref())
                        .await
                    {
                        Remote::Ready(RosterWrite::Done) => self.reload(page, api).await,
                        Remote::Ready(RosterWrite::Failed(t)) => {
                            page.error(&t);
                            true
                        }
                        Remote::Unreachable => {
                            page.error(UNREACHABLE_TEXT);
                            true
                        }
                        Remote::NoSession => {
                            to_login(page, &self.base);
                            false
                        }
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worn_set_wins_a_tie_without_a_choice() {
        let none = Choices::default();
        let tie = serde_json::json!({"defesa": 12, "vestida": {"defesa": 12}});
        assert_eq!(worn_choice("m", Some(&tie), &none), Some(true));
        let lower = serde_json::json!({"defesa": 12, "vestida": {"defesa": 11}});
        assert_eq!(worn_choice("m", Some(&lower), &none), Some(false));
        assert_eq!(
            worn_choice("m", Some(&serde_json::json!({"defesa": 12})), &none),
            None
        );
    }

    #[test]
    fn norm_takes_the_accents_out_like_nfd() {
        assert_eq!(norm("Dragão Ácido ÇÕ ñ"), "dragao acido co n");
        assert_eq!(norm("a\u{301}"), "a");
        assert_eq!(norm("Ærøß"), "ærøß");
        assert_eq!(norm("ạ ể"), "a e");
    }

    #[test]
    fn the_damage_words_become_the_abbreviations() {
        assert_eq!(fmt_damage("2d6 +3 corte"), "2d6 +3 (C)");
        assert_eq!(fmt_damage("impacto/perfurante"), "(I)/(P)");
        assert_eq!(fmt_damage("cortes"), "cortes");
    }

    #[test]
    fn the_stars_fill_up_to_six() {
        assert_eq!(stars(Some(&Value::from(2))), "★★☆☆☆☆");
        assert_eq!(stars(Some(&Value::from(7))), "★★★★★★★");
        assert_eq!(stars(None), "");
    }

    #[test]
    fn js_text_follows_string() {
        assert_eq!(js_text(&serde_json::json!(12)), "12");
        assert_eq!(js_text(&serde_json::json!("x")), "x");
        assert_eq!(js_text(&serde_json::json!({})), "[object Object]");
        assert_eq!(js_text(&serde_json::json!([1, null, "a"])), "1,,a");
    }
}
