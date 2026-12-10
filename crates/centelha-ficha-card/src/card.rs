//! O HTML da ficha resumida (`cardFichaHTML` de `src/lib/ficha-card.ts`).
//!
//! Recebe a ficha crua, como está em `personagens.ficha`, e o que a ficha não sabe de si (o retrato
//! assinado, o nome da mesa, o enquadramento). Lê a ficha pelo motor (`fichaParaLeitura`), tira os números
//! do `resumoFicha` e escreve o card na mesma ordem e com as mesmas classes do site atual, para o CSS do
//! modal servir sem mudança.
//!
//! Diferença de propósito (regra 9): todo valor que vem da ficha entra escapado, também os que o site atual
//! escrevia crus (o valor de cada Atributo, Virtude e Arte e o enquadramento do retrato, que uma ficha
//! gravada à mão pode trazer como texto). Com os números de sempre o HTML é o mesmo.

use centelha_engine::collate;
use centelha_engine::js::number_to_string;
use centelha_engine::sheet::{
    Catalog, SheetSummary, SheetTables, armor_stats, for_reading, sheet_summary, shield_stats,
    weapon_stats,
};
use serde_json::Value;

/// As tabelas do motor e o dicionário de nomes, lidos de `dados/ficha-card.json`.
#[derive(Debug)]
pub struct CardData {
    pub tables: SheetTables,
    /// O dicionário (`nomes`); sem ele o card usa os ids, como o site atual quando o arquivo não chega.
    pub names: Option<Value>,
}

impl CardData {
    /// Lê o texto de `dados/ficha-card.json` ([`crate::data_json`]).
    ///
    /// # Errors
    /// O texto não é JSON, ou as regras, as Raças ou o equipamento não se leem.
    pub fn parse(json: &str) -> Result<CardData, String> {
        let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let part = |k: &str| root.get(k).cloned().unwrap_or(Value::Null);
        let rules = centelha_data::parse_summary_rules(&part("regras").to_string())
            .map_err(|e| format!("regras: {e}"))?;
        let ancestries = centelha_data::parse_ancestries(&part("racas").to_string())
            .map_err(|e| format!("raças: {e}"))?;
        let catalog = Catalog::new(&part("armas"), &part("armaduras"), &part("escudos"))
            .map_err(|e| format!("equipamento: {e:?}"))?;
        let names = root.get("nomes").filter(|n| n.is_object()).cloned();
        Ok(CardData {
            tables: SheetTables::new(rules, ancestries, catalog),
            names,
        })
    }
}

/// O que a ficha não sabe de si (`opts` do `cardFichaHTML`).
#[derive(Debug, Clone, Default)]
pub struct Opts {
    /// O endereço assinado do retrato.
    pub retrato: Option<String>,
    /// O nome da mesa.
    pub mesa: Option<String>,
    /// O nome do personagem (o da lista; sem ele, o da ficha).
    pub nome: Option<String>,
    /// O enquadramento (`{x, y, z}`) que o jogador ajustou na página do personagem.
    pub pos: Option<Value>,
}

// ------------------------------------------------------------ o JavaScript que o card usa

/// `esc` do card: `&`, `<`, `>` e `"`.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// `String(v)` (o `${v}` de um template). Ausente é `undefined`.
fn js(v: Option<&Value>) -> String {
    match v {
        None => "undefined".to_owned(),
        Some(Value::Null) => "null".to_owned(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

/// `esc(v)`: `v ?? ''`, como texto, escapado.
fn esc_v(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        v => esc(&js(v)),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// `v ?? alt`.
fn nullish<'a>(v: Option<&'a Value>, alt: Option<&'a Value>) -> Option<&'a Value> {
    match v {
        None | Some(Value::Null) => alt,
        v => v,
    }
}

/// `Number(v)`, nos casos que a ficha traz.
fn number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse().unwrap_or(f64::NAN)
            }
        }
        Some(Value::Array(_) | Value::Object(_)) => f64::NAN,
    }
}

fn get<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    match v? {
        Value::Object(m) => m.get(k),
        Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => None,
    }
}

fn at(v: Option<&Value>, i: usize) -> Option<&Value> {
    v?.as_array()?.get(i)
}

fn num(x: f64) -> String {
    number_to_string(x)
}

/// `bonito`: o id como etiqueta legível (`passo-veloz` vira "Passo veloz"), quando o dicionário não o tem.
fn pretty(id: &str) -> String {
    let s = id.replace('-', " ");
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() || c == '_' => {
            format!("{}{}", c.to_ascii_uppercase(), chars.as_str())
        }
        _ => s,
    }
}

// ------------------------------------------------------------ os pedacinhos

fn stat(dt: &str, dd: &str) -> String {
    format!("<div><dt>{dt}</dt><dd>{dd}</dd></div>")
}

/// `chip(txt, dica)`: `txt` já vem escapado.
fn chip(txt: &str, tip: &str) -> String {
    if tip.is_empty() {
        format!("<span class=\"fr-chip\">{txt}</span>")
    } else {
        format!(
            "<span class=\"fr-chip\" title=\"{}\">{txt}</span>",
            esc(tip)
        )
    }
}

fn section(title: &str, body: &str) -> String {
    if body.is_empty() {
        String::new()
    } else {
        format!("<h4 class=\"fr-h\">{title}</h4>{body}")
    }
}

struct Item {
    name: String,
    /// O valor, já como texto (vazio: sem valor).
    v: String,
    tip: String,
}

/// `listaChips`: nome e valor em pastilha.
fn chips(items: &[Item]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = String::from("<div class=\"fr-chips\">");
    for i in items {
        let v = if i.v.is_empty() {
            String::new()
        } else {
            format!(" <b>{}</b>", esc(&i.v))
        };
        out.push_str(&chip(&format!("{}{v}", esc(&i.name)), &i.tip));
    }
    out.push_str("</div>");
    out
}

/// O valor de uma pastilha (`i.v != null && i.v !== ''`).
fn chip_value(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        v => js(v),
    }
}

/// `espec`: as especialidades de uma perícia, por extenso.
fn specialties(list: Option<&Value>) -> String {
    let Some(Value::Array(a)) = list else {
        return String::new();
    };
    a.iter()
        .filter(|e| truthy(Some(e)))
        .map(|e| {
            if e.is_object() || e.is_array() {
                let e = Some(e);
                format!(
                    "{}: {}",
                    js(nullish(get(e, "s"), get(e, "foco"))),
                    js(nullish(get(e, "v"), get(e, "valor")))
                )
            } else {
                js(Some(e))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn specialty_tip(list: Option<&Value>) -> String {
    let s = specialties(list);
    if s.is_empty() {
        s
    } else {
        format!("Especialidades: {s}")
    }
}

/// A faísca acesa da marca (`sparkSVG(true)` de `src/lib/centelha-spark.ts`).
fn spark_svg() -> String {
    const VALE: &str = "M 512.00 462.00 L 627.47 262.00 L 512.00 62.00 L 396.53 262.00 Z \
M 555.30 487.00 L 786.24 487.00 L 901.71 287.00 L 670.77 287.00 Z \
M 555.30 537.00 L 670.77 737.00 L 901.71 737.00 L 786.24 537.00 Z \
M 512.00 562.00 L 396.53 762.00 L 512.00 962.00 L 627.47 762.00 Z \
M 468.70 537.00 L 237.76 537.00 L 122.29 737.00 L 353.23 737.00 Z \
M 468.70 487.00 L 353.23 287.00 L 122.29 287.00 L 237.76 487.00 Z";
    const PICO: &str = "M 512.00 412.00 L 582.73 237.00 L 512.00 62.00 L 441.27 237.00 Z \
M 598.60 462.00 L 785.52 435.75 L 901.71 287.00 L 714.79 313.25 Z \
M 598.60 562.00 L 714.79 710.75 L 901.71 737.00 L 785.52 588.25 Z \
M 512.00 612.00 L 441.27 787.00 L 512.00 962.00 L 582.73 787.00 Z \
M 425.40 562.00 L 238.48 588.25 L 122.29 737.00 L 309.21 710.75 Z \
M 425.40 462.00 L 309.21 313.25 L 122.29 287.00 L 238.48 435.75 Z";
    let times = " dur=\"5s\" repeatCount=\"indefinite\" calcMode=\"spline\" keyTimes=\"0;0.5;1\" keySplines=\"0.4 0 0.6 1;0.4 0 0.6 1\"/>";
    format!(
        "<svg class=\"centelha-spark\" viewBox=\"122.29 62 779.42 900\" aria-hidden=\"true\" focusable=\"false\" fill=\"currentColor\"><g transform=\"translate(512 512)\"><g><animateTransform attributeName=\"transform\" type=\"scale\" values=\"0.96;1;0.96\"{times}<g transform=\"translate(-512 -512)\"><path d=\"{PICO}\"><animate attributeName=\"d\" values=\"{VALE};{PICO};{VALE}\"{times}</path></g></g></g></svg>"
    )
}

// ------------------------------------------------------------ o equipamento

/// `armaDoSlot`: a arma de um slot de mão (o item da peça), ou nada.
fn slot_weapon(cat: &Catalog, slot: Option<&Value>) -> Option<Value> {
    let r = get(slot, "ref");
    let r = if truthy(r) { js(r) } else { "nada".to_owned() };
    if !r.starts_with("a:") {
        return None;
    }
    if r == "a:desarmado" {
        return cat.weapon("desarmado").cloned();
    }
    cat.piece_item(slot)
}

/// `escudoDoSlot`.
fn slot_shield(cat: &Catalog, slot: Option<&Value>) -> Option<Value> {
    let r = get(slot, "ref");
    let r = if truthy(r) { js(r) } else { "nada".to_owned() };
    if !r.starts_with("e:") {
        return None;
    }
    cat.piece_item(slot)
}

/// A arma ou o escudo de um slot, só se for verdadeiro (`|| null`).
fn slot_piece(cat: &Catalog, slot: Option<&Value>) -> Option<Value> {
    slot_weapon(cat, slot)
        .filter(|w| truthy(Some(w)))
        .or_else(|| slot_shield(cat, slot).filter(|s| truthy(Some(s))))
}

fn has(v: &Value, k: &str) -> bool {
    !matches!(v.get(k), None | Some(Value::Null))
}

/// `blocoEquipamento`: o conjunto ativo com os números prontos, a mão inábil, as armaduras vestidas e o
/// resto do arsenal como inventário.
fn equipment(cat: &Catalog, s: &Value, r: &SheetSummary) -> String {
    let sv = Some(s);
    let sets = get(sv, "conjuntos")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty());
    let cj = sets.map(|a| {
        a.iter()
            .find(|c| truthy(get(Some(c), "ativo")))
            .unwrap_or(&a[0])
    });
    let hand = |slot: Option<&Value>| -> Option<Value> {
        if slot.is_none_or(|x| !truthy(Some(x))) {
            return None;
        }
        let r = get(slot, "ref");
        if (if truthy(r) { js(r) } else { "nada".to_owned() }) == "nada" {
            return None;
        }
        slot_piece(cat, slot)
    };
    let main = match cj {
        Some(c) => hand(get(Some(c), "habil")),
        None => {
            let id = get(get(sv, "equip"), "arma");
            let id = if truthy(id) { js(id) } else { String::new() };
            cat.weapon(&id).filter(|w| truthy(Some(w))).cloned()
        }
    };
    let off = cj.and_then(|c| hand(get(Some(c), "inabil")));

    let mut lines: Vec<String> = Vec::new();
    if !r.weapon.is_empty() || main.is_some() {
        let name = if r.weapon.is_empty() {
            main.as_ref()
                .map(|w| w.get("nome"))
                .filter(|n| truthy(*n))
                .map_or_else(|| "Desarmado".to_owned(), |n| js(n))
        } else {
            r.weapon.clone()
        };
        let or_dash = |s: &str| {
            if s.is_empty() {
                "—".to_owned()
            } else {
                s.to_owned()
            }
        };
        let stats = match &main {
            Some(w) if has(w, "ticks") => format!(
                "<span class=\"fr-eq-s\">{} <small>vel/acerto/dano/def</small></span>",
                esc(&weapon_stats(w))
            ),
            _ => String::new(),
        };
        lines.push(format!(
            "<li><span class=\"fr-eq-n\">{}</span><span class=\"fr-eq-v\">Acerto <b>{}</b> · Dano <b>{}</b></span>{stats}</li>",
            esc(&name),
            esc(&or_dash(&r.attack)),
            esc(&or_dash(&r.damage)),
        ));
    }
    if let Some(w) = &off {
        let shield = has(w, "bloqCaC") || (has(w, "penalidade") && !has(w, "ticks"));
        let stats = if shield {
            shield_stats(w)
        } else {
            weapon_stats(w)
        };
        lines.push(format!(
            "<li><span class=\"fr-eq-n\">{} <small>(mão inábil)</small></span><span class=\"fr-eq-s\">{}</span></li>",
            esc_v(w.get("nome")),
            esc(&stats),
        ));
    }
    for a in cat.worn_armor(s) {
        lines.push(format!(
            "<li><span class=\"fr-eq-n\">{}</span><span class=\"fr-eq-s\">{}</span></li>",
            esc_v(a.get("nome")),
            esc(&armor_stats(&a)),
        ));
    }
    // O arsenal é o que ele possui; o conjunto é o que ele segura. Só aparece o que não está em uso.
    let in_use: Vec<&Value> = [get(get(cj, "habil"), "uid"), get(get(cj, "inabil"), "uid")]
        .into_iter()
        .flatten()
        .filter(|u| truthy(Some(u)))
        .collect();
    let kept: Vec<&Value> = get(sv, "arsenal")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|p| get(Some(p), "uid").is_none_or(|u| !in_use.contains(&u)))
                .collect()
        })
        .unwrap_or_default();
    let extra = if kept.is_empty() {
        String::new()
    } else {
        let mut out = String::from("<div class=\"fr-chips fr-guardado\">");
        for p in kept {
            let p = Some(p);
            let w = slot_weapon(cat, p)
                .filter(|w| truthy(Some(w)))
                .or_else(|| slot_shield(cat, p).filter(|s| truthy(Some(s))));
            let name = if truthy(get(p, "nome")) {
                js(get(p, "nome"))
            } else if let Some(n) = w.as_ref().map(|w| w.get("nome")).filter(|n| truthy(*n)) {
                js(n)
            } else {
                let r = get(p, "ref");
                let r = if truthy(r) { js(r) } else { String::new() };
                let r = r
                    .strip_prefix("a:")
                    .or_else(|| r.strip_prefix("e:"))
                    .unwrap_or(&r);
                pretty(r)
            };
            let tip = match &w {
                Some(w) if has(w, "ticks") => weapon_stats(w),
                Some(w) => shield_stats(w),
                None => String::new(),
            };
            out.push_str(&chip(&esc(&name), &tip));
        }
        out.push_str("</div>");
        out
    };
    if lines.is_empty() && extra.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    if !lines.is_empty() {
        out.push_str("<ul class=\"fr-eq\">");
        out.push_str(&lines.concat());
        out.push_str("</ul>");
    }
    if !extra.is_empty() {
        out.push_str("<p class=\"fr-sub\">Guardado</p>");
        out.push_str(&extra);
    }
    out
}

// ------------------------------------------------------------ o card

/// Uma proeza no card: o nome, o nível como número (para ordenar) e o nível como está no dicionário.
type Feat<'a> = (String, f64, Option<&'a Value>);

/// Os itens de `obj` em ordem de chave do objeto (`Object.entries`; num array, os índices).
fn entries(v: Option<&Value>) -> Vec<(String, &Value)> {
    match v {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v))
            .collect(),
        _ => Vec::new(),
    }
}

/// `cardFichaHTML`: o card inteiro.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "port de função grande do TypeScript: a mesma ordem da fonte deixa a paridade legível"
)]
pub fn card_html(t: &SheetTables, names: Option<&Value>, sheet: &Value, opts: &Opts) -> String {
    let cat = t.catalog();
    let s = for_reading(cat, sheet);
    let sv = Some(&s);
    let n = names;
    let r = sheet_summary(t, &s);
    let id = get(sv, "id");
    let nome = match &opts.nome {
        Some(x) if !x.is_empty() => x.clone(),
        _ if truthy(get(id, "nome")) => js(get(id, "nome")),
        _ => "Personagem".to_owned(),
    };

    // O mesmo enquadramento que o jogador ajustou na página do personagem, na mesma moldura.
    let q = opts
        .pos
        .as_ref()
        .filter(|p| truthy(Some(p)) && (p.is_object() || p.is_array()));
    let coord = |k: &str, d: &str| -> String {
        match nullish(get(q, k), None) {
            Some(v) => esc(&js(Some(v))),
            None => d.to_owned(),
        }
    };
    let (px, py, pz) = (coord("x", "50"), coord("y", "30"), coord("z", "1"));
    let art_style = format!(
        " style=\"object-position:{px}% {py}%;transform-origin:{px}% {py}%;transform:scale({pz})\""
    );

    let spark = if r.spark != 0.0 && !r.spark.is_nan() {
        format!(
            "<span class=\"fr-cent\" title=\"Centelha {c}\">{} {c}</span>",
            spark_svg(),
            c = num(r.spark)
        )
    } else {
        String::new()
    };
    let art = match &opts.retrato {
        Some(src) if !src.is_empty() => format!(
            "<figure class=\"fr-arte retrato-frame\"><img src=\"{}\" alt=\"{}\"{art_style} />{spark}</figure>",
            esc(src),
            esc(&nome)
        ),
        _ => {
            let first = nome
                .trim()
                .chars()
                .next()
                .map_or_else(|| "?".to_owned(), String::from);
            format!(
                "<figure class=\"fr-arte retrato-frame sem-arte\"><span class=\"fr-capitular cinzel\">{}</span>{spark}</figure>",
                esc(&first)
            )
        }
    };

    let mut badges = String::new();
    if !r.ancestry.is_empty() {
        badges.push_str(&format!(
            "<span class=\"fr-badge cat\">{}</span>",
            esc(&pretty(&r.ancestry))
        ));
    }
    if let Some(m) = opts.mesa.as_ref().filter(|m| !m.is_empty()) {
        badges.push_str(&format!("<span class=\"fr-badge\">{}</span>", esc(m)));
    }
    for k in ["jogador", "titulo"] {
        if truthy(get(id, k)) {
            badges.push_str(&format!(
                "<span class=\"fr-badge\">{}</span>",
                esc_v(get(id, k))
            ));
        }
    }

    // Rótulos de uma palavra: com onze quadradinhos numa faixa, "Def. Social" quebraria em duas linhas.
    let soak = format!(
        "{}/{}/{}{}",
        num(r.soak.impact),
        num(r.soak.cut),
        num(r.soak.pierce),
        if r.pierce_level != 0.0 && !r.pierce_level.is_nan() {
            format!("·N{}", num(r.pierce_level))
        } else {
            String::new()
        }
    );
    let mut stats = String::from("<dl class=\"fr-stats\">");
    for (dt, v) in [
        ("Vida", r.hp),
        ("Energia", r.energy),
        ("Mana", r.mana),
        ("Esquiva", r.dodge),
        ("Bloqueio", r.block),
        ("Social", r.social_defense),
        ("Mental", r.mental_defense),
    ] {
        stats.push_str(&stat(dt, &num(v)));
    }
    stats.push_str(&stat("Absorção", &soak));
    stats.push_str(&stat("Iniciativa", &esc(&r.initiative)));
    if r.physical_penalty != 0.0 && !r.physical_penalty.is_nan() {
        stats.push_str(&stat(
            "Penalid.",
            &format!("\u{2212}{}", num(r.physical_penalty)),
        ));
    }
    stats.push_str("</dl>");

    // Atributos nos três grupos da ficha.
    let atr = get(n, "atr").and_then(Value::as_array);
    let mut attrs = String::from("<div class=\"fr-atr-grid\">");
    for (g, label) in [
        ("fisico", "Físicos"),
        ("social", "Sociais"),
        ("mental", "Mentais"),
    ] {
        let row: Vec<&Value> = atr
            .map(|a| {
                a.iter()
                    .filter(|x| at(Some(x), 2).and_then(Value::as_str) == Some(g))
                    .collect()
            })
            .unwrap_or_default();
        if row.is_empty() {
            continue;
        }
        attrs.push_str(&format!(
            "<div class=\"fr-atr-col\"><span class=\"fr-atr-g\">{label}</span>"
        ));
        for a in row {
            let id = js(at(Some(a), 0));
            let v = nullish(get(Some(&r.attributes), &id), None)
                .map_or_else(|| "0".to_owned(), |v| js(Some(v)));
            attrs.push_str(&format!(
                "<span class=\"fr-atr\"><span class=\"fr-atr-n\">{}</span><span class=\"fr-atr-v\">{}</span></span>",
                esc_v(at(Some(a), 1)),
                esc(&v)
            ));
        }
        attrs.push_str("</div>");
    }
    attrs.push_str("</div>");

    let virt = get(n, "vir")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    let id = js(at(Some(x), 0));
                    let v = nullish(get(Some(&r.virtues), &id), None)
                        .map_or_else(|| "0".to_owned(), |v| js(Some(v)));
                    format!("{} <b>{}</b>", esc_v(at(Some(x), 1)), esc(&v))
                })
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .unwrap_or_default();
    let mut traits = format!(
        "<div class=\"fr-tracos\"><span class=\"fr-tr\">Vontade <b>{}</b></span><span class=\"fr-tr\">Aparência <b>{}</b></span>",
        num(r.willpower),
        num(r.appearance)
    );
    if r.spark != 0.0 && !r.spark.is_nan() {
        traits.push_str(&format!(
            "<span class=\"fr-tr\">Centelha <b>{}</b></span>",
            num(r.spark)
        ));
    }
    if !virt.is_empty() {
        traits.push_str(&format!("<span class=\"fr-tr fr-tr-virt\">{virt}</span>"));
    }
    traits.push_str("</div>");

    // ---- perícias: só as que ele tem ----
    let skills: Vec<Item> = get(n, "hab")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let id = js(at(Some(x), 0));
                    let v = get(Some(&r.skills), &id);
                    let lv = if truthy(v) { number(v) } else { 0.0 };
                    (lv > 0.0).then(|| Item {
                        name: js(at(Some(x), 1)),
                        v: chip_value(v),
                        tip: specialty_tip(get(get(sv, "spec"), &id)),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut secondary: Vec<Item> = entries(Some(&r.secondary_skills))
        .into_iter()
        .filter(|(_, v)| number(Some(v)) > 0.0)
        .map(|(id, v)| {
            let free = get(get(sv, "livreNome"), &id);
            let from_names = get(get(n, "sec"), &id);
            let name = if truthy(free) {
                js(free)
            } else if truthy(from_names) {
                js(from_names)
            } else {
                pretty(&id)
            };
            Item {
                name,
                v: chip_value(Some(v)),
                tip: specialty_tip(get(get(sv, "spec2"), &id)),
            }
        })
        .collect();
    secondary.sort_by(|a, b| collate::compare(&a.name, &b.name));

    // ---- proezas, agrupadas pelo Caminho ----
    let mut by_path: Vec<(String, Vec<Feat<'_>>)> = Vec::new();
    for tid in &r.feats {
        let tech = get(get(n, "tec"), tid);
        let path = at(tech, 1);
        let path = if truthy(path) {
            js(path)
        } else {
            "outros".to_owned()
        };
        let name = at(tech, 0);
        let name = if truthy(name) { js(name) } else { pretty(tid) };
        let level = at(tech, 2).filter(|l| truthy(Some(l)));
        let lv = level.map_or(0.0, |l| number(Some(l)));
        match by_path.iter_mut().find(|(p, _)| *p == path) {
            Some((_, list)) => list.push((name, lv, level)),
            None => by_path.push((path, vec![(name, lv, level)])),
        }
    }
    by_path.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    let mut feats = String::new();
    for (path, mut list) in by_path {
        list.sort_by(|a, b| {
            let d = a.1 - b.1;
            if d != 0.0 && !d.is_nan() {
                d.total_cmp(&0.0)
            } else {
                collate::compare(&a.0, &b.0)
            }
        });
        let path_name = get(get(n, "cam"), &path);
        let path_name = if truthy(path_name) {
            js(path_name)
        } else {
            pretty(&path)
        };
        let items: Vec<Item> = list
            .into_iter()
            .map(|(name, _, level)| Item {
                name,
                v: level.map_or_else(String::new, |l| format!("N{}", js(Some(l)))),
                tip: String::new(),
            })
            .collect();
        feats.push_str(&format!(
            "<div class=\"fr-cam\"><span class=\"fr-cam-n\">{}</span>{}</div>",
            esc(&path_name),
            chips(&items)
        ));
    }

    // ---- Artes e Efeitos ----
    let arts: Vec<Item> = r
        .arts
        .iter()
        .map(|a| {
            let named = get(get(n, "art"), &a.id);
            Item {
                name: if truthy(named) {
                    js(named)
                } else {
                    pretty(&a.id)
                },
                v: chip_value(Some(&a.level)),
                tip: String::new(),
            }
        })
        .collect();
    let mut effects: Vec<Item> = entries(get(sv, "efeito"))
        .into_iter()
        .filter(|(_, v)| truthy(Some(v)))
        .map(|(id, _)| {
            let e = get(get(n, "efe"), &id);
            let name = at(e, 0);
            let level = at(e, 1);
            Item {
                name: if truthy(name) { js(name) } else { pretty(&id) },
                v: if truthy(level) {
                    format!("N{}", js(level))
                } else {
                    String::new()
                },
                tip: String::new(),
            }
        })
        .collect();
    effects.sort_by(|a, b| collate::compare(&a.name, &b.name));

    let concept = get(id, "conceito");
    let concept = if truthy(concept) {
        format!("<span class=\"fr-con\">{}</span>", esc_v(concept))
    } else {
        String::new()
    };
    let badges = if badges.is_empty() {
        badges
    } else {
        format!("<div class=\"fr-badges\">{badges}</div>")
    };
    format!(
        "<article class=\"fr-card\">{art}<div class=\"fr-corpo\"><header class=\"fr-head\"><span class=\"fr-nome cinzel\">{}</span>{concept}</header>{badges}{stats}{}{}{}{}{}{}{}</div></article>",
        esc(&nome),
        section("Atributos", &format!("{attrs}{traits}")),
        section("Armas &amp; equipamento", &equipment(cat, &s, &r)),
        section("Habilidades", &chips(&skills)),
        section("Secundárias", &chips(&secondary)),
        section("Proezas", &feats),
        section("Artes", &chips(&arts)),
        section("Efeitos Especiais", &chips(&effects)),
    )
}
