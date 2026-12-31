//! O card da criatura por cima da página (F7b): o `cardCriaturaHTML` do `mesa-bestiario.ts` do site atual, campo a
//! campo. A janela abre com o modelo do bestiário magro e o card se refaz quando chega a criatura inteira
//! (`dados/criatura/<id>.json`, o arquivo que o bestiário já publica), com a prosa, os atributos e o resto.
//!
//! O que o card precisa e não está na criatura (o nome de cada Arte e a tabela da Vida pela massa, para a nota da
//! linha de PV) vem de um arquivo pequeno que o gerador escreve, [`CARD_TABLES_FILE`], buscado uma vez com a
//! primeira criatura inteira. Sem ele o card sai com o id da Arte e sem a nota.
//!
//! Diferenças de propósito (o site atual tem o defeito; aqui não se copia):
//! - o endereço da imagem e os das Técnicas e das Artes saem escapados;
//! - a Defesa que falta sai como `-`, e não como `undefined`.

use std::collections::HashMap;

use centelha_supabase::{js_number_text, js_trim};
use serde_json::{Map, Value};

use super::{
    Choices, elements_html, escape, fmt_damage, given, image_of, js_number, js_text, stars, truthy,
    worn_choice,
};

/// As tabelas do card, dentro do site.
pub const CARD_TABLES_FILE: &str = "dados/mesa-card.json";

/// A pasta das criaturas inteiras, dentro do site (`dados/criatura/<id>.json`).
pub const CREATURE_DIR: &str = "dados/criatura";

/// `BASE_NOTA` do `besta-card.ts`.
pub const BASE_NOTE: &str = "Base: a Arte e o nível que medem um poder natural. Ele não é Arte conjurada: não gasta Mana nem pede Centelha mínima, e os usos e a resistência são os escritos no poder.";

/// `ECO_TERR`.
const TERRAIN: [(&str, &str); 14] = [
    ("Cold", "Gélido"),
    ("Desert", "Deserto"),
    ("Forest", "Floresta"),
    ("Jungle", "Selva"),
    ("Mountain", "Montanha"),
    ("Plains", "Planície"),
    ("Swamp", "Pântano"),
    ("Underground", "Subterrâneo"),
    ("Urban", "Urbano"),
    ("Water", "Aquático"),
    ("Coast", "Litoral"),
    ("Sky", "Céu"),
    ("Ruins", "Ruínas"),
    ("Any", "Qualquer"),
];

/// `ECO_CLIMA`.
const CLIMATE: [(&str, &str); 4] = [
    ("Cold", "Frio"),
    ("Temperate", "Temperado"),
    ("Tropical", "Tropical"),
    ("Extraplanar", "Extraplanar"),
];

/// `ATR`: os atributos na ordem do card.
const ATTRIBUTES: [(&str, &str); 9] = [
    ("forca", "Força"),
    ("destreza", "Destreza"),
    ("vigor", "Vigor"),
    ("influencia", "Influência"),
    ("perspicacia", "Perspicácia"),
    ("compostura", "Compostura"),
    ("percepcao", "Percepção"),
    ("inteligencia", "Inteligência"),
    ("raciocinio", "Raciocínio"),
];

/// Uma linha da tabela da Vida pela massa (`derivados.pv.massa.conta` das regras).
#[derive(Debug, Clone, PartialEq)]
struct HpRow {
    zone_kg: Option<[f64; 2]>,
    base: f64,
    mult: f64,
    divisor: f64,
}

/// O que o card lê fora da criatura: o nome de cada Arte, a tabela da Vida pela massa e a densidade do incorpóreo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardTables {
    arts: HashMap<String, String>,
    hp_rows: Vec<HpRow>,
    incorporeal_density: Option<f64>,
}

impl CardTables {
    /// Lê o texto de [`CARD_TABLES_FILE`]; o que não se lê fica vazio.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let arts = v
            .get("artes")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, n)| Some((k.clone(), n.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let hp_rows = v
            .get("linhasPV")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .map(|r| HpRow {
                        zone_kg: r
                            .get("zonaKg")
                            .and_then(Value::as_array)
                            .and_then(|z| Some([z.first()?.as_f64()?, z.get(1)?.as_f64()?])),
                        base: js_number(r.get("base")),
                        mult: js_number(r.get("vigorMult")),
                        divisor: js_number(r.get("vigorDivisor")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            arts,
            hp_rows,
            incorporeal_density: v.get("densidadeIncorporeoKgM3").and_then(Value::as_f64),
        }
    }
}

/// O que o card precisa além da criatura.
#[derive(Debug, Clone, Copy)]
pub struct CardView<'a> {
    pub base: &'a str,
    pub choices: &'a Choices,
    pub tables: &'a CardTables,
    /// Só de leitura: a imagem e o equipamento não se trocam por ele.
    pub still: bool,
}

// ------------------------------------------------------------ o JavaScript que o card imita

/// `${v}` do JavaScript: o que falta vira `undefined`.
fn interp(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_owned(), js_text)
}

/// O número (ou o que vier no lugar dele) interpolado como o site atual faz, escapado: com os dados do
/// bestiário a saída é a mesma, e um texto no lugar do número não abre etiqueta.
fn shown(v: Option<&Value>) -> String {
    escape(&interp(v))
}

/// `esc(v)`: o nulo e o que falta viram vazio.
fn esc(v: Option<&Value>) -> String {
    escape(&given(v).map(js_text).unwrap_or_default())
}

/// `v ?? alt`.
fn or(v: Option<&Value>, alt: &str) -> String {
    given(v).map_or_else(|| alt.to_owned(), js_text)
}

/// A lista (`v || []`).
fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `u(p)` do `mesa-core.ts`: o caminho dentro do site.
fn url(base: &str, p: &str) -> String {
    let base = base.strip_suffix('/').unwrap_or(base);
    let p = p.strip_prefix('/').unwrap_or(p);
    format!("{base}/{p}")
}

/// `vMarca`: o valor que a mesa usa vai em negrito.
fn mark(x: &str, used: bool) -> String {
    if used {
        format!("<b>{x}</b>")
    } else {
        x.to_owned()
    }
}

/// `apMod`: o modificador da Aparência.
fn appearance_mod(n: f64) -> f64 {
    // `AP_CURVA`: de 1 a 10, pela chave inteira (4, 5 e 6 dão zero, como o que não está na tabela)
    const CURVE: [f64; 10] = [-4.0, -2.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0];
    if n > 10.0 {
        4.0 + (n - 10.0)
    } else if n < 1.0 {
        -5.0 - (0.0 - n)
    } else if n.fract() == 0.0 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "n é inteiro de 1 a 10 aqui"
        )]
        let at = n as usize - 1;
        CURVE[at]
    } else {
        0.0
    }
}

/// O `\s` do JavaScript (o mesmo espaço do `trim`).
fn is_js_space(c: char) -> bool {
    js_trim(&c.to_string()).is_empty()
}

/// O resto do pool depois do dado: `\s*([+−-])\s*(\d+)` até o fim, ou nada. `None` quando não casa.
fn pool_tail(rest: &str) -> Option<Option<(char, f64)>> {
    let rest = rest.trim_start_matches(is_js_space);
    if rest.is_empty() {
        return Some(None);
    }
    let mut chars = rest.chars();
    let sign = chars
        .next()
        .filter(|c| matches!(c, '+' | '\u{2212}' | '-'))?;
    let digits = chars.as_str().trim_start_matches(is_js_space);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(Some((sign, digits.parse().ok()?)))
}

/// `poolComPenalidade`: o pool com a Penalidade da armadura tirada do acerto. O que não se lê volta como veio.
fn pool_with_penalty(pool: Option<&Value>, penalty: Option<&Value>) -> String {
    let raw = given(pool).map(js_text).unwrap_or_default();
    if !truthy(penalty) {
        return raw;
    }
    let pen = js_number(penalty);
    let text = if truthy(pool) {
        raw.clone()
    } else {
        String::new()
    };
    let t = js_trim(&text);
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    let Some(after) = t[n..].strip_prefix("d6").filter(|_| n > 0) else {
        return raw;
    };
    let dice_len = t.len() - after.len();
    // `(?:\+2)?` primeiro guloso; se o resto não casa, sem ele
    let found = after
        .strip_prefix("+2")
        .and_then(|r| pool_tail(r).map(|tail| (dice_len + 2, tail)))
        .or_else(|| pool_tail(after).map(|tail| (dice_len, tail)));
    let Some((cut, tail)) = found else {
        return raw;
    };
    let given_bonus = tail.map_or(0.0, |(sign, v)| if sign == '+' { v } else { -v });
    let a = given_bonus - pen;
    let rest = if a > 0.0 {
        format!(" +{}", js_number_text(a))
    } else if a < 0.0 {
        format!(" \u{2212}{}", js_number_text(-a))
    } else {
        String::new()
    };
    format!("{}{rest}", &t[..cut])
}

/// `+x.toFixed(2)` com a vírgula decimal, para x >= 0. O meio exato (`0.125`) sobe, como no `toFixed`. As contas
/// são inteiras: a formatação de `f64` do Rust não entra no pacote (ADR 0010).
fn comma_fixed(x: f64) -> String {
    let hundredths = x * 100.0;
    let eighths = x * 8.0;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "x é uma massa de regra, finita, não negativa e muito abaixo de 2^53"
    )]
    let n = if eighths.fract() == 0.0 && (eighths as u64) % 2 == 1 {
        hundredths.floor() as u64 + 1
    } else {
        hundredths.round() as u64
    };
    let (int, frac) = (n / 100, n % 100);
    if frac == 0 {
        int.to_string()
    } else if frac % 10 == 0 {
        format!("{int},{}", frac / 10)
    } else {
        format!("{int},{frac:02}")
    }
}

/// `massaTxt`: a massa por extenso, como a tabela do Cap. IV.
fn mass_text(kg: f64) -> String {
    if kg < 1.0 {
        format!("{} g", js_number_text((kg * 1000.0 + 0.5).floor()))
    } else if kg >= 1000.0 {
        format!("{} t", comma_fixed(kg / 1000.0))
    } else {
        format!("{} kg", comma_fixed(kg))
    }
}

/// A nota da linha de PV na zona de transição (`linhaPVTxt` de `linhaPVNaZona(massaDaConta(corpo), …)`); vazia
/// fora da zona, sem a escolha da linha ou sem a tabela.
fn hp_line_note(m: &Value, hp: Option<&Value>, tables: &CardTables) -> String {
    let Some(body) = m.get("corpo").filter(|b| truthy(Some(b))) else {
        return String::new();
    };
    if truthy(m.get("enxame")) || body.get("massa").is_none() && !truthy(body.get("semMassa")) {
        return String::new();
    }
    let kg = if truthy(body.get("semMassa")) {
        match body.get("volume") {
            None => return String::new(),
            Some(v) => js_number(Some(v)) * tables.incorporeal_density.unwrap_or(f64::NAN),
        }
    } else {
        js_number(body.get("massa"))
    };
    let line = body.get("linhaPV");
    if !truthy(line) {
        return String::new();
    }
    let above = line.and_then(Value::as_str) == Some("acima");
    let vigor = js_number(m.get("atributos").and_then(|a| given(a.get("vigor"))));
    let rows = &tables.hp_rows;
    let Some(z) = rows
        .iter()
        .position(|r| r.zone_kg.is_some_and(|z| kg >= z[0] && kg <= z[1]))
    else {
        return String::new();
    };
    if z + 1 >= rows.len() {
        return String::new();
    }
    let row_hp = |i: usize| rows[i].base + (vigor * rows[i].mult / rows[i].divisor).floor();
    let (hp_above, hp_below) = (row_hp(z + 1), row_hp(z));
    let zone = rows[z].zone_kg.unwrap_or_default();
    let card_hp = js_number_or_nan(hp);
    let (this_line, other_line) = if above {
        (hp_above, hp_below)
    } else {
        (hp_below, hp_above)
    };
    let other = card_hp - this_line + other_line;
    let reason = body.get("linhaPVMotivo");
    let why = if truthy(reason) {
        format!(
            "{} ({})",
            interp(reason),
            if above {
                "o robusto sobe"
            } else {
                "o frágil desce"
            }
        )
    } else if above {
        "robusto, que sobe".to_owned()
    } else {
        "frágil, que desce".to_owned()
    };
    format!(
        "PV pela linha de {} da zona de transição ({} a {}): a ficha escolheu pelo corpo, {why}; a linha de {} daria {}.",
        if above { "cima" } else { "baixo" },
        mass_text(zone[0]),
        mass_text(zone[1]),
        if above { "baixo" } else { "cima" },
        js_number_text(other),
    )
}

/// O número da conta (`pv - x`): o que falta vira `NaN`, como no JavaScript.
fn js_number_or_nan(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(v) => js_number(Some(v)),
    }
}

/// A faísca acesa da marca (`sparkSVG(true)` de `centelha-spark.ts`).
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

/// A escolha da imagem (`escolhaDe` do `imagem-escolhida.ts`), de 1 a `len`. O número guardado que passa da lista vale
/// a primeira, que é a que `image_of` mostra.
pub(super) fn image_number(id: &str, len: usize, choices: &Choices) -> i64 {
    choices
        .images
        .get(id)
        .and_then(Value::as_i64)
        .filter(|n| *n > 0 && usize::try_from(*n).is_ok_and(|n| n <= len))
        .unwrap_or(1)
}

// ------------------------------------------------------------ as partes do card

fn art(m: &Value, id: &str, v: &CardView<'_>) -> String {
    let images = list(m.get("imagens"));
    let threat = m.get("ameaca");
    if images.first().is_some_and(|f| truthy(Some(f))) {
        let src = url(v.base, &image_of(m, v.choices).unwrap_or_default());
        let two = !v.still && images.get(1).is_some_and(|s| truthy(Some(s)));
        let (swap, seal) = if two {
            (
                format!(" data-troca=\"{}\"", escape(id)),
                format!(
                    "<span class=\"arte-selo\">{}/{}</span>",
                    image_number(id, images.len(), v.choices),
                    images.len()
                ),
            )
        } else {
            (String::new(), String::new())
        };
        let spark = if js_number(m.get("centelha")) > 0.0 {
            format!(
                "<span class=\"arte-cent\">{} {}</span>",
                spark_svg(),
                escape(&interp(m.get("centelha")))
            )
        } else {
            String::new()
        };
        format!(
            "<figure class=\"arte\"><img src=\"{}\" alt=\"{}\"{swap} />{seal}<span class=\"arte-ameaca\" title=\"Ameaça {}/6\">{}</span>{spark}</figure>",
            escape(&src),
            esc(m.get("nome")),
            escape(&interp(threat)),
            stars(threat)
        )
    } else {
        let name = if truthy(m.get("nome")) {
            interp(m.get("nome"))
        } else {
            "?".to_owned()
        };
        let cap: String = js_trim(&name)
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        format!(
            "<figure class=\"arte sem-arte\"><span class=\"capitular cinzel\">{}</span><span class=\"arte-ameaca\">{}</span></figure>",
            escape(&cap),
            stars(threat)
        )
    }
}

fn badges(m: &Value) -> String {
    let mut out = String::new();
    if truthy(m.get("categoria")) {
        let name = if truthy(m.get("categoriaNome")) {
            m.get("categoriaNome")
        } else {
            m.get("categoria")
        };
        out.push_str(&format!("<span class=\"badge cat\">{}</span>", esc(name)));
    }
    let eco = m.get("ecologia");
    for (key, class, names) in [
        ("terreno", "terr", &TERRAIN[..]),
        ("clima", "clima", &CLIMATE[..]),
    ] {
        let items = eco.filter(|e| truthy(Some(e))).and_then(|e| e.get(key));
        let items = if truthy(items) { list(items) } else { &[] };
        for t in items {
            let t = js_text(t);
            let shown = names
                .iter()
                .find(|(k, _)| *k == t)
                .map_or(t.as_str(), |(_, n)| *n);
            out.push_str(&format!(
                "<span class=\"badge {class}\">{}</span>",
                escape(shown)
            ));
        }
    }
    out
}

/// `fAbs`: a absorção `impacto/corte/perfuração` e o nível de perfuração.
fn soak_text(a: Option<&Value>, n: Option<&Value>) -> String {
    let part = |k: &str| shown(a.and_then(|a| a.get(k)));
    let level = if truthy(n) {
        format!("·N{}", shown(n))
    } else {
        String::new()
    };
    format!(
        "{}/{}/{}{level}",
        part("impacto"),
        part("corte"),
        part("perfuracao")
    )
}

fn stat(dt: &str, dd: Option<String>) -> String {
    format!(
        "<div><dt>{dt}</dt><dd>{}</dd></div>",
        dd.unwrap_or_else(|| "-".to_owned())
    )
}

fn stats(m: &Value, cb: &Value, id: &str, wear: Option<bool>, still: bool) -> String {
    let worn = cb.get("vestida").filter(|w| truthy(Some(w)));
    let (no, yes) = (wear == Some(false), wear == Some(true));
    let soak = if truthy(cb.get("absorcao")) {
        let own = soak_text(cb.get("absorcao"), cb.get("resistenciaPerfuracao"));
        match worn {
            Some(w) => format!(
                "{} · {} <small>c/ equip.</small>",
                mark(&own, no),
                mark(&soak_text(w.get("absorcao"), w.get("nivel")), yes)
            ),
            None => own,
        }
    } else {
        "-".to_owned()
    };
    let other_weapon = cb.get("defesaOutraArma").filter(|o| truthy(Some(o)));
    let defense = match worn {
        Some(w) => Some(format!(
            "{} · {} <small>c/ equip.</small>",
            mark(&shown(cb.get("defesa")), no),
            mark(&shown(w.get("defesa")), yes)
        )),
        None if other_weapon.is_some() => Some(shown(cb.get("defesa"))),
        None => given(cb.get("defesa")).map(|v| escape(&js_text(v))),
    }
    .map(|d| match other_weapon {
        Some(o) => format!(
            "{d} <small>(c/ {}; c/ {}: {})</small>",
            esc(o.get("armaPrincipal")),
            esc(o.get("arma")),
            shown(o.get("defesa"))
        ),
        None => d,
    });
    let value = |k: &str| given(cb.get(k)).map(|v| escape(&js_text(v)));
    let initiative = cb.get("iniciativa");
    let initiative = if truthy(initiative) {
        esc(initiative)
    } else {
        "-".to_owned()
    };
    let energy = if given(cb.get("energia")).is_some() {
        stat("Energia", value("energia"))
    } else {
        String::new()
    };
    let hp_label = if truthy(m.get("enxame")) {
        "PV por quadrado"
    } else {
        "PV"
    };
    let worn_line = worn.map_or_else(String::new, |w| {
        let used = if yes { "com" } else { "sem" };
        let choice = if still {
            format!("A mesa usa: {used} o equipamento.")
        } else {
            format!(
                "<button type=\"button\" class=\"btn-mini\" data-vestida=\"{}\" title=\"A escolha do Mestre fica só neste aparelho (D-206)\">A mesa usa: {used} o equipamento · trocar</button>",
                escape(id)
            )
        };
        format!(
            "<p class=\"ib-ref besta-vestida\"><b>Com o equipamento:</b> Esquiva {}, Bloqueio {}, contra tiro {}, Penalidade \u{2212}{}. {choice}</p>",
            shown(w.get("esquiva")),
            shown(w.get("bloqueio")),
            shown(w.get("contraTiro")),
            shown(w.get("penalidade"))
        )
    });
    format!(
        "<dl class=\"besta-stats\">{}{}{}{}{}{}{energy}</dl>{worn_line}",
        stat(hp_label, value("pv")),
        stat("Defesa", defense),
        stat("Def. Social", value("defesaSocial")),
        stat("Def. Mental", value("defesaMental")),
        stat("Absorção", Some(soak)),
        stat("Iniciativa", Some(initiative)),
    )
}

fn attributes(m: &Value) -> String {
    let Some(a) = m.get("atributos").filter(|a| truthy(Some(a))) else {
        return String::new();
    };
    let cells: String = ATTRIBUTES
        .iter()
        .map(|(k, full)| {
            format!(
                "<span class=\"atr\"><span class=\"atr-nm\">{full}</span><span class=\"atr-v\">{}</span></span>",
                escape(&or(a.get(*k), "0"))
            )
        })
        .collect();
    format!(
        "<div class=\"besta-atrib\"><span class=\"atr-lbl\">Atributos</span><div class=\"atr-grid\">{cells}</div></div>"
    )
}

fn traits(m: &Value) -> String {
    let Some(v) = m.get("virtudes").filter(|v| truthy(Some(v))) else {
        return String::new();
    };
    let looks = m.get("aparencia");
    let ap = appearance_mod(js_number_or_nan(looks));
    format!(
        "<div class=\"besta-tracos\"><div class=\"tr-linha\"><span class=\"tr\"><span class=\"tr-nm\">Vontade</span><span class=\"tr-v\">{}</span></span><span class=\"tr\"><span class=\"tr-nm\">Aparência</span><span class=\"tr-v\">{} <small class=\"tr-mod\">({}{})</small></span></span></div><div class=\"tr-virt\"><span class=\"tr-nm\">Virtudes</span><span class=\"tr-vv\">Comp {} · Conv {} · Temp {} · Brav {}</span></div></div>",
        escape(&or(m.get("vontade"), "-")),
        escape(&or(looks, "-")),
        if ap >= 0.0 { "+" } else { "" },
        js_number_text(ap),
        shown(v.get("compaixao")),
        shown(v.get("conviccao")),
        shown(v.get("temperanca")),
        shown(v.get("valor")),
    )
}

fn attacks(cb: &Value, wear: Option<bool>) -> String {
    let attacks = list(cb.get("ataques").filter(|a| truthy(Some(a))));
    if attacks.is_empty() {
        return String::new();
    }
    let worn = cb.get("vestida").filter(|w| truthy(Some(w)));
    let items: String = attacks
        .iter()
        .map(|a| {
            let pool = match worn {
                Some(w) => format!(
                    "{} sem o equipamento · {} com",
                    mark(&esc(a.get("pool")), wear == Some(false)),
                    mark(
                        &escape(&pool_with_penalty(a.get("pool"), w.get("penalidade"))),
                        wear == Some(true)
                    )
                ),
                None => format!("<b>{}</b>", esc(a.get("pool"))),
            };
            let note = if truthy(a.get("notas")) {
                format!("<span class=\"atk-nota muted\">{}</span>", esc(a.get("notas")))
            } else {
                String::new()
            };
            format!(
                "<li><span class=\"atk-nome\">{}</span><span class=\"atk-rolls\">Ataque: {pool} · Dano <b>{}</b> · Velocidade {}</span>{note}</li>",
                esc(a.get("nome")),
                fmt_damage(&esc(a.get("dano"))),
                shown(a.get("speed")),
            )
        })
        .collect();
    format!("<ul class=\"besta-atk\">{items}</ul>")
}

fn training(m: &Value) -> String {
    let Some(tr) = m.get("treino").filter(|t| truthy(Some(t))) else {
        return String::new();
    };
    let line = |label: &str, l: Option<&Value>| {
        let items = list(l);
        if items.is_empty() {
            return String::new();
        }
        let s: Vec<String> = items
            .iter()
            .map(|h| format!("{} {}", esc(h.get("nome")), shown(h.get("valor"))))
            .collect();
        format!("<p class=\"ib-ref\"><b>{label}:</b> {}</p>", s.join(" · "))
    };
    let (main, side) = (tr.get("primarias"), tr.get("secundarias"));
    if list(main).is_empty() && list(side).is_empty() {
        return String::new();
    }
    format!(
        "<h4 class=\"cc-h\">Habilidades</h4>{}{}",
        line("Habilidades", main),
        line("Secundárias", side)
    )
}

/// `baseTxt`: ` · base: Fogo 2`, com o nome da Arte ou o id.
fn base_text(b: Option<&Value>, tables: &CardTables) -> String {
    let Some(b) = b.filter(|b| truthy(Some(b))) else {
        return String::new();
    };
    let art = b.get("arte");
    let name = given(art)
        .map(js_text)
        .and_then(|k| tables.arts.get(&k).cloned())
        .unwrap_or_else(|| interp(art));
    format!(" · base: {} {}", escape(&name), shown(b.get("nivel")))
}

fn natural_powers(m: &Value, tables: &CardTables) -> String {
    let items = list(m.get("habilidadesEspeciais"));
    if items.is_empty() {
        return String::new();
    }
    let note = if items.iter().any(|h| truthy(h.get("base"))) {
        format!("<p class=\"ib-ref muted\">{}</p>", escape(BASE_NOTE))
    } else {
        String::new()
    };
    let li: String = items
        .iter()
        .map(|h| {
            format!(
                "<li><b>{}</b> {}{}</li>",
                esc(h.get("nome")),
                esc(h.get("descricao")),
                escape(&base_text(h.get("base"), tables))
            )
        })
        .collect();
    format!("<h4 class=\"cc-h\">Poderes</h4>{note}<ul class=\"ib-hab\">{li}</ul>")
}

fn system_powers(m: &Value) -> String {
    let items = list(m.get("poderes"));
    if items.is_empty() {
        return String::new();
    }
    let li: String = items
        .iter()
        .map(|p| {
            if truthy(p.get("id")) {
                let resists = if p.get("resiste").and_then(Value::as_str) == Some("nenhum") {
                    String::new()
                } else {
                    format!(" (resiste {})", esc(p.get("resiste")))
                };
                format!(
                    "<li><span class=\"pw-ef\">{}</span> \u{2192} <span class=\"pw-alvo\">{}{resists}</span></li>",
                    esc(p.get("nome")),
                    esc(p.get("efeito"))
                )
            } else {
                format!(
                    "<li><span class=\"pw-ef\">{}</span> \u{2192} <span class=\"pw-alvo\">{}</span></li>",
                    esc(p.get("efeito")),
                    esc(p.get("alvo"))
                )
            }
        })
        .collect();
    format!(
        "<h4 class=\"cc-h\">Poderes <span class=\"muted\">(sistema)</span></h4><ul class=\"ib-pod\">{li}</ul>"
    )
}

fn references(m: &Value, base: &str, tables: &CardTables) -> String {
    let techniques = list(m.get("tecnicas"));
    let tec = if techniques.is_empty() {
        String::new()
    } else {
        let links: Vec<String> = techniques
            .iter()
            .map(|t| {
                let (id, name, path) = if let Some(s) = t.as_str() {
                    (s.to_owned(), s.to_owned(), String::new())
                } else {
                    let id = interp(t.get("id"));
                    let name = if truthy(t.get("nome")) {
                        interp(t.get("nome"))
                    } else {
                        id.clone()
                    };
                    let path = if truthy(t.get("caminho")) {
                        interp(t.get("caminho"))
                    } else {
                        String::new()
                    };
                    (id, name, path)
                };
                format!(
                    "<a href=\"{}#{}\">{}</a>",
                    escape(&url(base, &format!("caminhos/{path}"))),
                    escape(&id),
                    escape(&name)
                )
            })
            .collect();
        format!(
            "<p class=\"ib-ref\"><b>Técnicas:</b> {}</p>",
            links.join(" · ")
        )
    };
    let arts = list(m.get("artes"));
    let art = if arts.is_empty() {
        String::new()
    } else {
        let links: Vec<String> = arts
            .iter()
            .map(|a| {
                let id = interp(a.get("id"));
                let name = tables
                    .arts
                    .get(&id)
                    .filter(|n| !n.is_empty())
                    .cloned()
                    .unwrap_or_else(|| given(a.get("id")).map(js_text).unwrap_or_default());
                format!(
                    "<a href=\"{}#{}\">{}</a> {}",
                    escape(&url(base, "arcano")),
                    escape(&id),
                    escape(&name),
                    shown(a.get("nivel"))
                )
            })
            .collect();
        format!(
            "<p class=\"ib-ref\"><b>Artes:</b> {}</p>",
            links.join(" · ")
        )
    };
    if tec.is_empty() && art.is_empty() {
        return String::new();
    }
    format!("<h4 class=\"cc-h\">Técnicas &amp; Artes</h4>{tec}{art}")
}

fn lore(m: &Value) -> String {
    let items = list(m.get("lore"));
    if items.is_empty() {
        return String::new();
    }
    let blocks: String = items
        .iter()
        .map(|s| {
            format!(
                "<div class=\"ib-lore\"><h5>{}</h5><p>{}</p></div>",
                esc(s.get("titulo")),
                esc(s.get("texto"))
            )
        })
        .collect();
    format!("<h4 class=\"cc-h\">Informações</h4>{blocks}")
}

/// O card de uma criatura só, para ler fora da página das criaturas (o combate da mesa): `creature` é o texto do arquivo dela
/// em [`CREATURE_DIR`], `tables` o de [`CARD_TABLES_FILE`] (vazio, se não chegou), `worn` o que este aparelho guarda em
/// [`super::WORN_KEY`], e `image` o endereço da imagem a mostrar, com a base; vazio, a primeira da criatura.
#[must_use]
pub fn card_alone(
    creature: &str,
    tables: &str,
    base: &str,
    image: &str,
    worn: &str,
) -> Option<String> {
    let mut m = serde_json::from_str::<Value>(creature)
        .ok()
        .filter(Value::is_object)?;
    if !image.is_empty() {
        let image = image.strip_prefix(base).unwrap_or(image);
        m["imagens"] = Value::Array(vec![Value::String(image.to_owned())]);
    }
    let v = CardView {
        base,
        choices: &Choices::stored(worn, "{}"),
        tables: &CardTables::parse(tables),
        still: true,
    };
    Some(creature_card(&m, &v))
}

/// `cardCriaturaHTML`: o card inteiro da criatura `m` (a do bestiário magro ou a inteira, já na forma).
#[must_use]
pub fn creature_card(m: &Value, v: &CardView<'_>) -> String {
    let empty = Value::Object(Map::new());
    let cb = m
        .get("combate")
        .filter(|c| truthy(Some(c)))
        .unwrap_or(&empty);
    let id = m.get("id").map(js_text).unwrap_or_default();
    let wear = worn_choice(&id, Some(cb), v.choices);
    let name = m.get("nome");
    let english = m.get("nomeIngles");
    let en = if truthy(english)
        && interp(english).to_lowercase()
            != given(name).map(js_text).unwrap_or_default().to_lowercase()
    {
        format!(" <span class=\"besta-nome-en\">({})</span>", esc(english))
    } else {
        String::new()
    };
    let badges = badges(m);
    let badges = if badges.is_empty() {
        String::new()
    } else {
        format!("<div class=\"besta-badges\">{badges}</div>")
    };
    let body = m.get("corpo").filter(|b| truthy(Some(b)));
    let text_of = |k: &str| {
        let x = body.and_then(|b| b.get(k));
        if truthy(x) { esc(x) } else { String::new() }
    };
    let size = if truthy(m.get("tamanho")) {
        format!(
            "<p class=\"besta-porte\"><span class=\"pt-lbl\">Tamanho</span><span class=\"pt-cat\">{}</span><span class=\"pt-sep\">·</span>{}<span class=\"pt-sep\">·</span>{}</p>",
            esc(m.get("tamanho")),
            text_of("medida"),
            text_of("peso")
        )
    } else {
        String::new()
    };
    let form = m
        .get("formaPrincipal")
        .filter(|f| truthy(Some(f)))
        .map_or_else(String::new, |f| {
            format!("<p>Forma: {}</p>", esc(f.get("nome")))
        });
    let description = if truthy(m.get("descricao")) {
        format!(
            "<p class=\"besta-con muted\">{}</p>",
            esc(m.get("descricao"))
        )
    } else {
        String::new()
    };
    let note = hp_line_note(m, cb.get("pv"), v.tables);
    let note = if note.is_empty() {
        String::new()
    } else {
        format!("<p class=\"ib-ref muted\">{}</p>", escape(&note))
    };
    let elements = elements_html(m);
    let elements = if elements.is_empty() {
        String::new()
    } else {
        format!("<div class=\"besta-elem\">{elements}</div>")
    };
    format!(
        "<article class=\"besta cc-besta\">{}<div class=\"besta-corpo\">\n    <header class=\"besta-head\"><span class=\"besta-nome cinzel\">{}{en}</span></header>\n    {badges}\n    {size}{form}{description}\n    {}{note}{elements}{}{}{}{}{}{}{}{}\n  </div></article>",
        art(m, &id, v),
        esc(name),
        stats(m, cb, &id, wear, v.still),
        attributes(m),
        traits(m),
        attacks(cb, wear),
        training(m),
        natural_powers(m, v.tables),
        system_powers(m),
        references(m, v.base, v.tables),
        lore(m),
    )
}
