//! A ficha, fatia 9: as bolsas (Mochila & Bagagem), a massa do corpo e a
//! seção de Peso, Arremesso e Corrida, com os dois gráficos.
//!
//! Port de `renderBolsas`, `renderForca` e dos ouvintes de `#eq-bolsas` e de
//! `#corpo-massa` em `src/lib/ficha-engine.ts`. Toda conta de regra é do motor
//! (`centelha_engine::sheet`: as funções das bolsas, `set_body_mass`,
//! `player_mass`, `sheet_numbers`, `movement`, `penalized_speed`,
//! `throw_reserve`, `throw_range`, `throw_cap`, `overhead_lift`,
//! `throw_table_weights`, `load_bands`, `load_speed_fraction`,
//! `carried_load`, `current_load`, `weight_from_text`, `short_number`); aqui
//! ficam o HTML, o desenho dos gráficos (a escala dos eixos e os pontos em
//! pixels, copiados do site atual) e os eventos.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::Cell;
use std::fmt::Write as _;
use std::rc::Rc;

use centelha_engine::js::{self, number_to_string as num};
use centelha_engine::sheet::{
    LoadBand, TraitKind, add_bag_row, carried_load, current_load, load_bands, load_speed_fraction,
    movement, overhead_lift, penalized_speed, player_mass, remove_bag_row, rename_bag,
    set_bag_cell, set_bag_total, set_body_mass, sheet_numbers, short_number, throw_cap,
    throw_range, throw_reserve, throw_table_weights, trait_value, weight_from_text,
};
use leptos::serde_json::{Value, json};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, PointerEvent};

use super::arsenal::{elements, js_text};
use super::{Editor, close_on_backdrop, escape, js_truthy, listen};

/// `escapeHtml(String(v))`: o texto de um valor da ficha, `undefined` sem ele.
fn text(v: Option<&Value>) -> String {
    escape(&v.map_or_else(|| "undefined".to_owned(), js_text))
}

/// `fmtKg`: o peso dos eixos e da tabela de arremesso (inteiro de 10 em
/// diante, duas casas até 0,1, três abaixo), com vírgula.
fn fmt_kg(w: f64) -> String {
    let s = if w >= 10.0 {
        num(js::round(w))
    } else if w >= 0.1 {
        num(js::round(w * 100.0) / 100.0)
    } else {
        num(js::round(w * 1000.0) / 1000.0)
    };
    s.replacen('.', ",", 1)
}

/// `kg`: o peso inteiro com a unidade.
fn kg(n: f64) -> String {
    format!("{} kg", num(js::round(n)))
}

/// `Number.prototype.toFixed(1)`: o empate exato vai para cima (o `{:.1}` do
/// Rust vai para o par), e o zero negativo sai sem sinal.
#[expect(
    clippy::float_cmp,
    reason = "o empate exato é uma conta exata: `a * 4` inteiro e ímpar"
)]
fn fixed1(x: f64) -> String {
    if !x.is_finite() {
        return num(x);
    }
    let a = x.abs();
    let q = a * 4.0;
    let a = if q.fract() == 0.0 && q.rem_euclid(2.0) == 1.0 {
        a + 0.05
    } else {
        a
    };
    let s = format!("{a:.1}");
    if x < 0.0 && s != "0.0" {
        format!("-{s}")
    } else {
        s
    }
}

/// Os números de força do personagem, lidos do motor uma vez por desenho.
#[derive(Clone, Copy)]
struct Nums {
    mass: f64,
    strength: f64,
    athletics: f64,
    lifting: f64,
    throwing: f64,
    /// A Força aplicada ao arremesso.
    faa: f64,
    /// O peso máximo erguido (P).
    max_kg: f64,
    overhead: f64,
    cap: f64,
    apex: f64,
    /// A Velocidade de Corrida com a penalidade, sem carga.
    run: f64,
    /// A Velocidade de Natação, sem carga.
    swim: f64,
}

// ---------------------------------------------------------------- o quadro

const W: f64 = 580.0;
const ML: f64 = 46.0;
const MR: f64 = 16.0;
const MT: f64 = 14.0;
const MB: f64 = 34.0;
const XB: f64 = ML;
const XR: f64 = W - MR;
const PW: f64 = XR - XB;
const H: f64 = 330.0;
const PH: f64 = H - MT - MB;
const YB: f64 = MT + PH;
/// A densidade de cada faixa de carga ao fundo, da Mínima à Máxima.
const BAND_OPACITY: [&str; 5] = [".03", ".06", ".10", ".15", ".21"];

/// `passoBom`: o menor passo redondo (1, 2, 2,5 ou 5 × 10ⁿ) que cabe em `n`
/// intervalos.
fn nice_step(range: f64, n: f64) -> f64 {
    let raw = range / n;
    let base = js::pow(10.0, js::log10(raw).floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if m * base >= raw {
            return m * base;
        }
    }
    10.0 * base
}

/// `tetoRedondo`: o teto do eixo Y, sempre para cima.
fn round_top(v: f64) -> f64 {
    if v <= 0.0 {
        1.0
    } else if v < 10.0 {
        v.ceil()
    } else if v < 100.0 {
        (v / 5.0).ceil() * 5.0
    } else if v < 500.0 {
        (v / 10.0).ceil() * 10.0
    } else {
        (v / 50.0).ceil() * 50.0
    }
}

/// `marcasY`.
fn y_marks(y_max: f64) -> Vec<f64> {
    let p = nice_step(y_max, 4.0);
    let mut out = Vec::new();
    let mut v = 0.0;
    while v <= y_max - p * 0.35 {
        out.push(js::round(v * 100.0) / 100.0);
        v += p;
    }
    out.push(y_max);
    out
}

/// As marcas do eixo X num passo redondo, de zero a `top`.
fn linear_ticks(top: f64) -> Vec<f64> {
    let p = nice_step(top, 6.0);
    let mut out = Vec::new();
    let mut v = 0.0;
    while v <= top + p * 1e-6 {
        out.push(js::round(v * 1000.0) / 1000.0);
        v += p;
    }
    out
}

type Curve = Rc<dyn Fn(f64) -> f64>;

/// `faixasFundo`: as faixas de carga ao fundo, com o nome na borda direita.
fn band_back(bands: &[LoadBand], xpos: &Curve, until: f64) -> String {
    let mut s = String::new();
    for (b, op) in bands.iter().zip(BAND_OPACITY) {
        if b.from >= until - 1e-9 {
            continue;
        }
        let (x1, x2) = (xpos(b.from), xpos(js::min(b.to, until)));
        if x2 - x1 < 1.0 {
            continue;
        }
        let chars = b.name.chars().count();
        let name: String = if x2 - x1 > f64::from(u32::try_from(chars).unwrap_or(0)) * 7.0 + 8.0 {
            b.name.to_owned()
        } else {
            b.name.chars().take(3).collect()
        };
        let _ = write!(
            s,
            "<rect class=\"fa-band\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" opacity=\"{op}\"/>",
            fixed1(x1),
            num(MT),
            fixed1(x2 - x1),
            num(PH)
        );
        if b.from > 0.0 {
            let _ = write!(
                s,
                "<line class=\"fa-bandsep\" x1=\"{0}\" y1=\"{1}\" x2=\"{0}\" y2=\"{2}\"/>",
                fixed1(x1),
                num(MT),
                num(YB)
            );
        }
        let _ = write!(
            s,
            "<text class=\"fa-bandlbl\" x=\"{}\" y=\"{}\" text-anchor=\"end\">{name}</text>",
            fixed1(x2 - 3.0),
            num(MT + 11.0)
        );
    }
    s
}

/// Um gráfico (`Graf`): peso no X, um número no Y.
struct Graph {
    aria: &'static str,
    title_x: &'static str,
    title_y: &'static str,
    label: &'static str,
    unit: &'static str,
    y_max: f64,
    xt: Vec<f64>,
    xpos: Curve,
    w_at: Curve,
    f: Curve,
    /// Os pesos que a curva acerta em cheio.
    marks: Vec<f64>,
    back: String,
}

/// O `clientX` do ponteiro com a fração (o `client_x` do `web_sys` é
/// inteiro, e o do navegador num `PointerEvent` não é).
fn client_x(p: &PointerEvent) -> f64 {
    js_sys::Reflect::get(p, &"clientX".into())
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or_else(|| f64::from(p.client_x()))
}

/// `desenha`: o SVG do gráfico e a leitura pelo ponteiro.
#[expect(
    clippy::too_many_lines,
    reason = "o SVG e os três ouvintes do ponteiro, como o `desenha` do site atual; repartir só espalha as constantes"
)]
fn draw(host: &Element, g: Graph) {
    let y_max = g.y_max;
    let ypos = move |d: f64| {
        YB - (if y_max > 0.0 {
            js::max(0.0, js::min(y_max, d)) / y_max
        } else {
            0.0
        }) * PH
    };
    // a amostragem uniforme em pixels do eixo: um ponto a cada ~2 px
    let n = 240.0;
    let mut am: Vec<f64> = (0..=240u32)
        .map(|i| (g.w_at)(XB + (PW * f64::from(i)) / n))
        .collect();
    // os marcos entram no lugar, depois dos iguais: a amostra já vem em
    // ordem (o `wAt` só cresce), e dá o mesmo que o `sort` estável da fonte
    // sem trazer outra cópia da ordenação ao WebAssembly
    for &m in &g.marks {
        let at = am.iter().position(|&x| x > m).unwrap_or(am.len());
        am.insert(at, m);
    }
    let seq: Vec<String> = am
        .iter()
        .map(|&w| format!("{},{}", fixed1((g.xpos)(w)), fixed1(ypos((g.f)(w)))))
        .collect();
    let area = format!(
        "M{},{} L{} L{},{} Z",
        num(XB),
        num(YB),
        seq.join(" L"),
        num(XR),
        num(YB)
    );
    let mut ticks = String::new();
    for d in y_marks(g.y_max) {
        let y = ypos(d);
        let _ = write!(
            ticks,
            "<line class=\"grid\" x1=\"{xb}\" y1=\"{y}\" x2=\"{xr}\" y2=\"{y}\"/><text x=\"{tx}\" y=\"{ty}\" text-anchor=\"end\">{label}</text>",
            xb = num(XB),
            y = fixed1(y),
            xr = num(XR),
            tx = num(XB - 6.0),
            ty = fixed1(y + 3.0),
            label = short_number(d)
        );
    }
    for (i, &v) in g.xt.iter().enumerate() {
        let x = fixed1((g.xpos)(v));
        let anchor = if i + 1 == g.xt.len() { "end" } else { "middle" };
        let _ = write!(
            ticks,
            "<line class=\"grid\" x1=\"{x}\" y1=\"{}\" x2=\"{x}\" y2=\"{}\"/><text x=\"{x}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>",
            num(MT),
            num(YB),
            num(YB + 14.0),
            fmt_kg(v)
        );
    }
    host.set_inner_html(&format!(
        "<div class=\"fa-chartwrap\"><svg class=\"fa-chart\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{aria}\">{back}{ticks}<path class=\"area\" d=\"{area}\"/><polyline class=\"curve\" points=\"{points}\"/><line class=\"axis\" x1=\"{xb}\" y1=\"{mt}\" x2=\"{xb}\" y2=\"{yb}\"/><line class=\"axis\" x1=\"{xb}\" y1=\"{yb}\" x2=\"{xr}\" y2=\"{yb}\"/><text class=\"axlbl\" x=\"{mid}\" y=\"{hb}\" text-anchor=\"middle\">{tx}</text><text class=\"axlbl\" transform=\"rotate(-90 11 {my})\" x=\"11\" y=\"{my}\" text-anchor=\"middle\">{ty}</text><rect class=\"fa-capture\" x=\"{xb}\" y=\"{mt}\" width=\"{pw}\" height=\"{ph}\" fill=\"transparent\"/><g class=\"fa-hover\" style=\"display:none; pointer-events:none\"><line class=\"fa-vline\" y1=\"{mt}\" y2=\"{yb}\"/><circle class=\"fa-dot\" r=\"5\"/></g></svg><div class=\"fa-tip\" style=\"display:none\"></div></div>",
        w = num(W),
        h = num(H),
        aria = g.aria,
        back = g.back,
        points = seq.join(" "),
        xb = num(XB),
        mt = num(MT),
        yb = num(YB),
        xr = num(XR),
        mid = num(f64::midpoint(XB, XR)),
        hb = num(H - 4.0),
        tx = g.title_x,
        my = num(MT + PH / 2.0),
        ty = g.title_y,
        pw = num(PW),
        ph = num(PH),
    ));
    let q = |s: &str| host.query_selector(s).ok().flatten();
    let (Some(svg), Some(tip), Some(hov), Some(vline), Some(dot)) = (
        q("svg.fa-chart"),
        q(".fa-tip"),
        q(".fa-hover"),
        q(".fa-vline"),
        q(".fa-dot"),
    ) else {
        return;
    };
    let tip: HtmlElement = tip.unchecked_into();
    // o `style` do `<g>` do SVG é o mesmo `CSSStyleDeclaration` do HTML
    let hov: HtmlElement = hov.unchecked_into();
    let g = Rc::new(g);
    let read = {
        let svg = svg.clone();
        let (tip, hov) = (tip.clone(), hov.clone());
        Rc::new(move |client_x: f64| {
            let rect = svg.get_bounding_client_rect();
            let w = (g.w_at)(((client_x - rect.left()) / rect.width()) * W);
            let (cx, cy) = ((g.xpos)(w), ypos((g.f)(w)));
            let _ = hov.style().set_property("display", "");
            let _ = vline.set_attribute("x1", &num(cx));
            let _ = vline.set_attribute("x2", &num(cx));
            let _ = dot.set_attribute("cx", &fixed1(cx));
            let _ = dot.set_attribute("cy", &fixed1(cy));
            tip.set_inner_html(&format!(
                "<b>{} kg</b><div class=\"fa-tipg\"><span>{}</span><span>{} {}</span></div>",
                fmt_kg(w),
                g.label,
                short_number((g.f)(w)),
                g.unit
            ));
            let _ = tip.style().set_property("display", "");
            // o balão não sangra para fora do quadro nas pontas do eixo
            let px = (cx / W) * rect.width();
            let half = f64::from(tip.offset_width()) / 2.0;
            let left = js::max(half, js::min(rect.width() - half, px));
            let _ = tip
                .style()
                .set_property("left", &format!("{}px", num(left)));
            let _ = tip
                .style()
                .set_property("top", &format!("{}px", num((cy / H) * rect.height())));
        })
    };
    {
        let read = read.clone();
        listen(&svg, "pointermove", move |ev| {
            if let Some(p) = ev.dyn_ref::<PointerEvent>() {
                read(client_x(p));
            }
        });
    }
    {
        let s = svg.clone();
        listen(&svg, "pointerdown", move |ev| {
            if let Some(p) = ev.dyn_ref::<PointerEvent>() {
                // só o dedo captura: arrastar sem soltar continua lendo
                if p.pointer_type() != "mouse" {
                    let _ = s.set_pointer_capture(p.pointer_id());
                }
                read(client_x(p));
            }
        });
    }
    listen(&svg, "pointerleave", move |ev| {
        if ev
            .dyn_ref::<PointerEvent>()
            .is_some_and(|p| p.pointer_type() != "mouse")
        {
            return;
        }
        let _ = hov.style().set_property("display", "none");
        let _ = tip.style().set_property("display", "none");
    });
}

impl Editor {
    /// Os números de força do motor.
    fn strength_nums(&self) -> Nums {
        let sheet = self.sheet.borrow();
        let t = self.tables.sheet_tables();
        let rules = t.rules();
        let attr = |k: &str| trait_value(&sheet, TraitKind::Attribute, k);
        let skill = |k: &str| trait_value(&sheet, TraitKind::Skill, k);
        let (strength, athletics, throwing) =
            (attr("forca"), skill("atletismo"), skill("arremesso"));
        let n = sheet_numbers(t, &sheet);
        let max_kg = n.lifted_weight;
        let fraction = t
            .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null))
            .and_then(|a| a.movement_fraction)
            .unwrap_or(1.0);
        // A base em metros por segundo é a mesma Vel. de Corrida dos
        // Derivados, com a mesma penalidade (armaduras e escudos).
        let spark = trait_value(&sheet, TraitKind::Spark, "centelha");
        let run = movement(
            t,
            |k| match k {
                "forca" => Some(strength),
                "destreza" => Some(attr("destreza")),
                "atletismo" => Some(athletics),
                "centelha" => Some(spark),
                _ => None,
            },
            fraction,
        )
        .run;
        let swimming = trait_value(&sheet, TraitKind::Secondary, "natacao");
        let swim = movement(
            t,
            |k| match k {
                "vigor" => Some(attr("vigor")),
                "atletismo" => Some(athletics),
                "natacao" => Some(swimming),
                _ => None,
            },
            fraction,
        )
        .swim;
        Nums {
            mass: player_mass(t, &sheet),
            strength,
            athletics,
            lifting: trait_value(&sheet, TraitKind::Secondary, "halterofilismo"),
            throwing,
            faa: throw_reserve(strength, athletics, throwing),
            max_kg,
            overhead: overhead_lift(rules, max_kg),
            cap: throw_cap(rules, max_kg),
            apex: rules.strength.throw.apex_kg.unwrap_or(f64::NAN),
            run: js::max(0.0, penalized_speed(run, n.armor.penalty + n.hands.penalty)),
            swim: js::max(0.0, swim),
        }
    }

    fn speed_at(&self, nm: Nums, w: f64, water: bool) -> f64 {
        let rules = self.tables.sheet_tables().rules();
        let base = if water { nm.swim } else { nm.run };
        base * load_speed_fraction(rules, w, nm.max_kg, water)
    }

    /// `renderBolsas`: cada bolsa é uma tabela Item / Peso / Preço.
    pub(super) fn render_bags(&self) {
        let Some(cont) = self.el("eq-bolsas") else {
            return;
        };
        let sheet = self.sheet.borrow();
        let empty = Vec::new();
        let bags = sheet
            .get("bolsas")
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        let mut html = String::new();
        for (i, b) in bags.iter().enumerate() {
            let rows = b.get("itens").and_then(Value::as_array).unwrap_or(&empty);
            let mut lines = String::new();
            for (j, l) in rows.iter().enumerate() {
                let _ = write!(
                    lines,
                    "<tr>\n        <td><input value=\"{}\" data-bolsa=\"{i}:{j}:item\" placeholder=\"—\" aria-label=\"Item\" /></td>\n        <td><input value=\"{}\" data-bolsa=\"{i}:{j}:peso\" inputmode=\"decimal\" aria-label=\"Peso\" /></td>\n        <td><input value=\"{}\" data-bolsa=\"{i}:{j}:preco\" inputmode=\"decimal\" aria-label=\"Preço\" /></td>\n        <td class=\"bl-x\"><button type=\"button\" data-bolsa-rm=\"{i}:{j}\" title=\"Remover esta linha\" aria-label=\"Remover a linha {}\">×</button></td>\n      </tr>",
                    text(l.get("item")),
                    text(l.get("peso")),
                    text(l.get("preco")),
                    j + 1
                );
            }
            // o placeholder do total mostra a soma das linhas
            let sum = rows
                .iter()
                .fold(0.0, |s, l| s + weight_from_text(l.get("peso")));
            let total = b.get("pesoTotal").filter(|v| js_truthy(Some(v)));
            let name = text(b.get("nome"));
            let _ = write!(
                html,
                "<div class=\"bolsa\">\n        <div class=\"bolsa-cab\">\n        <input class=\"bolsa-nome\" data-bolsa-nome=\"{i}\" value=\"{name}\" aria-label=\"Nome do campo de equipamento\" />\n        <span class=\"bolsa-peso\"><input data-bolsa-peso=\"{i}\" value=\"{}\" placeholder=\"{}\" inputmode=\"decimal\" aria-label=\"Peso total de {name}, em quilos\" /> kg</span>\n        </div>\n        <table class=\"bolsa-tbl\">\n          <thead><tr><th>Item</th><th>Peso</th><th>Preço</th><th><span class=\"sr-only\">Remover</span></th></tr></thead>\n          <tbody>{lines}</tbody>\n        </table>\n        <button type=\"button\" class=\"bolsa-add\" data-bolsa-add=\"{i}\">+ linha</button>\n      </div>",
                total.map_or_default(|v| text(Some(v))),
                short_number(sum)
            );
        }
        cont.set_inner_html(&html);
    }

    /// O campo da massa e a nota embaixo dele.
    #[expect(
        clippy::float_cmp,
        reason = "repete o `usada === padrao` do site atual"
    )]
    fn render_mass(&self) {
        let sheet = self.sheet.borrow();
        let t = self.tables.sheet_tables();
        let chosen = *self.mass_chosen.borrow();
        let written = sheet
            .get("corpo")
            .and_then(|c| c.get("massa"))
            .filter(|m| m.is_number())
            .filter(|_| chosen)
            .map(js_text);
        let race = sheet.get("raca").cloned().unwrap_or(Value::Null);
        let default = player_mass(t, &json!({ "raca": race }));
        if let Some(inp) = self
            .el("corpo-massa")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            let focused = self
                .document
                .active_element()
                .is_some_and(|a| a.is_same_node(Some(&inp)));
            if !focused {
                inp.set_value(written.as_deref().unwrap_or(""));
            }
            inp.set_placeholder(&format!("{} (padrão da raça)", num(default)));
        }
        if let Some(note) = self.el("corpo-massa-nota") {
            let used = player_mass(t, &sheet);
            let comma = |n: f64| num(n).replacen('.', ",", 1);
            let msg = if written.is_some() {
                "Massa escrita por você. Apague o campo para voltar à massa padrão da raça."
                    .to_owned()
            } else if used == default {
                let race_name = t
                    .ancestry_of(&race)
                    .map(|a| a.name.clone())
                    .filter(|n| !n.is_empty())
                    .map_or_default(|n| format!(" ({n})"));
                format!(
                    "Campo vazio: as contas usam a massa padrão da raça{race_name}, {} kg, o meio da faixa normal dela. Escreva a massa para usar outra.",
                    comma(default)
                )
            } else {
                format!(
                    "Campo vazio: as contas usam {} kg, o peso escrito na identificação do personagem.",
                    comma(used)
                )
            };
            note.set_text_content(Some(&msg));
        }
    }

    /// `renderForca`: a massa, o cabeçalho, as duas tabelas e os botões dos
    /// gráficos.
    #[expect(
        clippy::too_many_lines,
        reason = "o HTML inteiro do `renderForca`, frase por frase, na ordem do site atual"
    )]
    pub(super) fn render_strength(&self) {
        self.render_mass();
        let Some(bx) = self.el("forca-arremesso") else {
            return;
        };
        let nm = self.strength_nums();
        let t = self.tables.sheet_tables();
        let rules = t.rules();
        let bands = load_bands(rules, nm.max_kg);
        let dist = |w: f64| throw_range(rules, nm.faa, w, nm.max_kg);
        let mut rows = String::new();
        for w in throw_table_weights(rules, nm.max_kg) {
            let d = dist(w);
            // a última linha é o teto exato, onde o alcance é zero
            #[expect(
                clippy::float_cmp,
                reason = "repete o `w === apice` do site atual: o ápice é um dos pesos da tabela"
            )]
            let cls = if w == nm.apex {
                " class=\"ap\""
            } else if d <= 0.0 {
                " class=\"lim\""
            } else {
                ""
            };
            let reach = if d > 0.0 {
                format!("{} metros", short_number(d))
            } else {
                "não arremessa".to_owned()
            };
            let _ = write!(
                rows,
                "<tr{cls}><td>{} kg</td><td>{reach}</td></tr>",
                fmt_kg(w)
            );
        }
        let table = |head: &str, body: &str| {
            format!(
                "<table class=\"fa-tbl\"><colgroup><col style=\"width:40%\"/><col style=\"width:60%\"/></colgroup><thead><tr><th>Peso</th><th>{head}</th></tr></thead><tbody>{body}</tbody></table>"
            )
        };
        // a régua linear: os múltiplos de 5% de P, de 5% a 75%
        let mut rows_v = String::new();
        for i in 1..=15u32 {
            let w = nm.max_kg * (f64::from(i) / 20.0);
            let v = self.speed_at(nm, w, false);
            let speed = if v > 0.0 {
                format!("{} m/s", short_number(v))
            } else {
                "não desloca".to_owned()
            };
            let _ = write!(
                rows_v,
                "<tr{}><td>{} kg</td><td>{speed}</td></tr>",
                if v <= 0.0 { " class=\"lim\"" } else { "" },
                short_number(w)
            );
        }
        let (load, carried, written) = {
            let sheet = self.sheet.borrow();
            (
                current_load(t.catalog(), &sheet),
                carried_load(t.catalog(), &sheet),
                sheet
                    .get("cargaAtual")
                    .filter(|v| js_truthy(Some(v)))
                    .map_or_default(|v| text(Some(v))),
            )
        };
        let item = |label: &str, value: &str| {
            format!("<span class=\"fa-item\">{label} <b>{value}</b></span>")
        };
        let line = |label: &str, body: &str, group: bool| {
            format!(
                "<div class=\"fa-linha{}\"><b>{label}</b> · {body}</div>",
                if group { " fa-grupo" } else { "" }
            )
        };
        let band_items: Vec<String> = bands.iter().map(|b| item(b.name, &kg(b.to))).collect();
        let head = format!(
            "<div class=\"fa-head\">{}{}{}{}{}{}<div class=\"fa-linha\"><b>Carga atual</b> · <span class=\"fa-edit\"><input data-fa-carga value=\"{written}\" placeholder=\"{}\" inputmode=\"decimal\" aria-label=\"Carga atual, em quilos\" /> kg</span> <span class=\"fa-item\">Velocidade atual <b data-fa-velatual>{} m/s</b></span> <span class=\"fa-item\">Natação atual <b data-fa-velatualnat>{} m/s</b></span></div></div>",
            line(
                "Levantamento de Peso",
                &format!(
                    "Massa {} kg, Força {}, Halterofilismo {} (R15)",
                    num(nm.mass),
                    num(nm.strength),
                    num(nm.lifting)
                ),
                false
            ),
            line(
                "Distância de Arremesso",
                &format!(
                    "FAA {} = Força {}×2 + Atletismo {} + Arremesso {}",
                    num(nm.faa),
                    num(nm.strength),
                    num(nm.athletics),
                    num(nm.throwing)
                ),
                false
            ),
            line(
                "Levanta",
                &[
                    item("do chão", &kg(nm.max_kg)),
                    item("acima da cabeça", &kg(nm.overhead)),
                    item("arremessa até", &kg(nm.cap)),
                ]
                .join(" "),
                true
            ),
            line("Cargas", &band_items.join(" "), false),
            line(
                "Velocidade Máxima de Corrida",
                &format!("<b>{} m/s</b>", short_number(nm.run)),
                true
            ),
            line(
                "Velocidade Máxima de Natação",
                &format!("<b>{} m/s</b>", short_number(nm.swim)),
                true
            ),
            short_number(carried),
            short_number(self.speed_at(nm, load, false)),
            short_number(self.speed_at(nm, load, true)),
        );
        bx.set_inner_html(&format!(
            "<div class=\"fa-wrap\">{head}<div class=\"fa-curvas\" role=\"group\" aria-label=\"Gráficos\"><button type=\"button\" data-fa-graf=\"arremesso\">Arremesso × Peso</button><button type=\"button\" data-fa-graf=\"velocidade\">Velocidade × Peso</button></div><div class=\"fa-tbls\"><div class=\"fa-tblbox\"><span class=\"fa-tbltit\">Arremesso</span>{}</div><div class=\"fa-tblbox\"><span class=\"fa-tbltit\">Deslocamento com carga</span>{}</div></div></div>",
            table("Alcance", &rows),
            table("Velocidade", &rows_v)
        ));
    }

    /// O campo "Carga atual": grava e muda só as duas velocidades ao lado,
    /// sem redesenhar (o campo em edição não perde o foco).
    fn edit_load(&self, inp: &HtmlInputElement) {
        if let Some(s) = self.sheet.borrow_mut().as_object_mut() {
            s.insert("cargaAtual".into(), json!(inp.value()));
        }
        let nm = self.strength_nums();
        let load = current_load(self.tables.sheet_tables().catalog(), &self.sheet.borrow());
        if let Some(bx) = self.el("forca-arremesso") {
            for (sel, water) in [
                ("[data-fa-velatual]", false),
                ("[data-fa-velatualnat]", true),
            ] {
                if let Ok(Some(b)) = bx.query_selector(sel) {
                    b.set_text_content(Some(&format!(
                        "{} m/s",
                        short_number(self.speed_at(nm, load, water))
                    )));
                }
            }
        }
        self.save();
    }
}

/// `uiPainel(titulo, { classe: 'fa-painel' })`: o painel que se fecha no ✕ e
/// no fundo; devolve o corpo.
fn panel(ed: &Editor, title: &str) -> Option<Element> {
    let document = &ed.document;
    let dlg = document.create_element("dialog").ok()?;
    dlg.set_class_name("ui-dlg ui-dlg-painel fa-painel");
    dlg.set_inner_html(&format!(
        "\n    <div class=\"ui-dlg-form\">\n      <div class=\"ui-dlg-head\">\n        <h2 class=\"ui-dlg-tit\">{}</h2>\n        <button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button>\n      </div>\n      <div class=\"ui-dlg-corpo\"></div>\n    </div>",
        escape(title)
    ));
    document.body()?.append_child(&dlg).ok()?;
    let dlg: web_sys::HtmlDialogElement = dlg.dyn_into().ok()?;
    if let Ok(Some(x)) = dlg.query_selector(".ui-dlg-x") {
        let d = dlg.clone();
        listen(&x, "click", move |_| {
            if d.open() {
                d.close();
            } else {
                d.remove();
            }
        });
    }
    close_on_backdrop(&dlg);
    let d = dlg.clone();
    listen(&dlg, "close", move |_| d.remove());
    let _ = dlg.show_modal();
    if let Ok(Some(x)) = dlg.query_selector(".ui-dlg-x")
        && let Ok(x) = x.dyn_into::<HtmlElement>()
    {
        let _ = x.focus();
    }
    dlg.query_selector(".ui-dlg-corpo").ok().flatten()
}

/// `grafArremesso`: as duas escalas, a normal e a logarítmica.
fn throw_graph(ed: &Rc<Editor>, host: &Element, nm: Nums, log: bool) {
    let rules = ed.tables.sheet_tables().rules();
    let (cap, apex) = (nm.cap, nm.apex);
    let w_min = js::min(0.02, apex / 5.0);
    let ln_w0 = w_min.ln();
    let span = cap.ln() - ln_w0;
    let xpos: Curve = Rc::new(move |w: f64| {
        if log {
            XB + ((js::min(js::max(w, w_min), cap).ln() - ln_w0) / span) * PW
        } else {
            XB + (js::min(js::max(w, 0.0), cap) / cap) * PW
        }
    });
    let w_at: Curve = Rc::new(move |x: f64| {
        let f = js::max(0.0, js::min(1.0, (x - XB) / PW));
        if log {
            (ln_w0 + f * span).exp()
        } else {
            f * cap
        }
    });
    let xt = if log {
        let mut xt = Vec::new();
        let mut e = js::log10(w_min).floor();
        while e <= js::log10(cap).ceil() {
            let v = js::pow(10.0, e);
            if v >= w_min * 0.999 && v <= cap * 1.001 {
                xt.push(v);
            }
            e += 1.0;
        }
        xt.push(cap);
        xt
    } else {
        linear_ticks(cap)
    };
    let buttons: String = [("lin", "Escala normal"), ("log", "Logarítmica")]
        .iter()
        .fold(String::new(), |mut s, (k, n)| {
            let _ = write!(
                s,
                "<button type=\"button\" data-fa-esc=\"{k}\" aria-pressed=\"{}\">{n}</button>",
                log == (*k == "log")
            );
            s
        });
    host.set_inner_html(&format!(
        "<div class=\"fa-curvas\" role=\"group\" aria-label=\"Escala do gráfico\">{buttons}</div><div class=\"fa-graf\"></div>"
    ));
    let e = ed.clone();
    let f: Curve =
        Rc::new(move |w: f64| throw_range(e.tables.sheet_tables().rules(), nm.faa, w, nm.max_kg));
    let xa = fixed1(xpos(apex));
    let back = format!(
        "{}<line class=\"fa-bandsep\" x1=\"{xa}\" y1=\"{}\" x2=\"{xa}\" y2=\"{}\"/><text class=\"fa-bandlbl\" x=\"{}\" y=\"{}\">ápice {} kg</text>",
        band_back(&load_bands(rules, nm.max_kg), &xpos, cap),
        num(MT),
        num(YB),
        fixed1(xpos(apex) + 3.0),
        num(YB - 5.0),
        fmt_kg(apex)
    );
    if let Ok(Some(g)) = host.query_selector(".fa-graf") {
        draw(
            &g,
            Graph {
                aria: "Distância de arremesso por peso do objeto",
                title_x: "Peso (kg)",
                title_y: "Arremesso (m)",
                label: "Alcance",
                unit: "m",
                y_max: round_top(f(apex)),
                xt,
                xpos,
                w_at,
                f,
                marks: vec![apex],
                back,
            },
        );
    }
    for b in elements(host, "[data-fa-esc]") {
        let (e, h) = (ed.clone(), host.clone());
        let to_log = b.get_attribute("data-fa-esc").as_deref() == Some("log");
        listen(&b, "click", move |_| throw_graph(&e, &h, nm, to_log));
    }
}

/// `grafVelocidade`: o eixo vai até o peso máximo.
fn speed_graph(ed: &Rc<Editor>, host: &Element, nm: Nums) {
    let rules = ed.tables.sheet_tables().rules();
    let max_kg = nm.max_kg;
    let bands = load_bands(rules, max_kg);
    let xpos: Curve = Rc::new(move |w: f64| XB + (js::min(js::max(w, 0.0), max_kg) / max_kg) * PW);
    let w_at: Curve = Rc::new(move |x: f64| js::max(0.0, js::min(1.0, (x - XB) / PW)) * max_kg);
    let e = ed.clone();
    let f: Curve = Rc::new(move |w: f64| e.speed_at(nm, w, false));
    let heavy = bands.get(3).map_or(f64::NAN, |b| b.to);
    let back = format!(
        "{}<text class=\"fa-bandlbl\" x=\"{}\" y=\"{}\" text-anchor=\"end\">para em {} kg</text>",
        band_back(&bands, &xpos, max_kg),
        fixed1(xpos(heavy) - 4.0),
        num(YB - 5.0),
        fmt_kg(heavy)
    );
    draw(
        host,
        Graph {
            aria: "Velocidade de deslocamento por peso carregado",
            title_x: "Peso carregado (kg)",
            title_y: "Velocidade (m/s)",
            label: "Velocidade",
            unit: "m/s",
            y_max: round_top(nm.run),
            xt: linear_ticks(max_kg),
            xpos,
            w_at,
            f,
            marks: bands.iter().take(4).map(|b| b.to).collect(),
            back,
        },
    );
}

/// O botão de um dos gráficos: o painel com o gráfico e a nota.
fn open_graph(ed: &Rc<Editor>, which: &str) {
    let nm = ed.strength_nums();
    let throw = which == "arremesso";
    let heavy = load_bands(ed.tables.sheet_tables().rules(), nm.max_kg)
        .get(3)
        .map_or(f64::NAN, |b| b.to);
    let title = if throw {
        format!("Arremesso × Peso · FAA {}", num(nm.faa))
    } else {
        format!("Velocidade × Peso · P {}", kg(nm.max_kg))
    };
    let Some(body) = panel(ed, &title) else {
        return;
    };
    let note = if throw {
        format!(
            "Alcance na melhor situação possível, correndo e girando. O eixo acaba em <b>{}</b>, que é o peso máximo que sai da mão.",
            kg(nm.cap)
        )
    } else {
        format!(
            "Velocidade a partir da corrida sem carga, <b>{} m/s</b>. Acima de <b>{}</b> o peso se ergue e se segura, e não vai a lugar nenhum.",
            short_number(nm.run),
            kg(heavy)
        )
    };
    body.set_inner_html(&format!(
        "<div class=\"fa-graf-host\"></div><p class=\"fa-graf-nota\">{note}</p>"
    ));
    if let Ok(Some(host)) = body.query_selector(".fa-graf-host") {
        if throw {
            throw_graph(ed, &host, nm, false);
        } else {
            speed_graph(ed, &host, nm);
        }
    }
}

fn on_bag_input(e: &Rc<Editor>, inp: &HtmlInputElement) {
    let idx = |a: &str| inp.get_attribute(a).and_then(|v| v.parse::<usize>().ok());
    if let Some(i) = idx("data-bolsa-nome") {
        rename_bag(&mut e.sheet.borrow_mut(), i, &inp.value());
        e.save();
    } else if let Some(i) = idx("data-bolsa-peso") {
        set_bag_total(&mut e.sheet.borrow_mut(), i, &inp.value());
        e.render_strength();
        e.save();
    } else if let Some(cell) = inp.get_attribute("data-bolsa") {
        let mut it = cell.splitn(3, ':');
        let (Some(Ok(i)), Some(Ok(j)), Some(field)) = (
            it.next().map(str::parse::<usize>),
            it.next().map(str::parse::<usize>),
            it.next(),
        ) else {
            return;
        };
        // sem redesenhar: o campo em edição não perde o foco
        set_bag_cell(&mut e.sheet.borrow_mut(), i, j, field, &inp.value());
        e.save();
        // o peso de um item muda a carga, que é lida noutro bloco
        if field == "peso" {
            e.render_strength();
        }
    }
}

fn on_bag_click(e: &Rc<Editor>, t: &Element) {
    if let Some(add) = t.closest("[data-bolsa-add]").ok().flatten() {
        if let Some(i) = add
            .get_attribute("data-bolsa-add")
            .and_then(|v| v.parse::<usize>().ok())
        {
            add_bag_row(&mut e.sheet.borrow_mut(), i);
            e.render_bags();
            e.save();
        }
        return;
    }
    if let Some(rm) = t.closest("[data-bolsa-rm]").ok().flatten() {
        let v = rm.get_attribute("data-bolsa-rm").unwrap_or_default();
        let mut it = v.split(':').map(|x| x.parse::<usize>().ok());
        if let (Some(Some(i)), Some(Some(j))) = (it.next(), it.next()) {
            // a tabela nunca fica sem nenhuma linha (o motor põe uma vazia)
            remove_bag_row(&mut e.sheet.borrow_mut(), i, j);
            e.render_bags();
            e.save();
        }
    }
}

/// O campo da massa: vazio devolve a conta; número positivo grava a massa e
/// o peso da identificação.
fn on_mass_input(e: &Rc<Editor>, inp: &HtmlInputElement) {
    let blank = inp.value().trim().is_empty();
    let changed = set_body_mass(&mut e.sheet.borrow_mut(), inp.value_as_number(), blank);
    let Some(chosen) = changed else {
        return;
    };
    *e.mass_chosen.borrow_mut() = chosen;
    let weight = e
        .sheet
        .borrow()
        .get("id")
        .and_then(|i| i.get("peso"))
        .map_or_default(js_text);
    if let Ok(Some(old)) = e.document.query_selector(".idrow .txt[data-id=\"peso\"]")
        && let Ok(old) = old.dyn_into::<HtmlInputElement>()
    {
        old.set_value(if blank { "" } else { &weight });
    }
    e.render_strength();
    e.save();
}

pub(super) fn bind(ed: &Rc<Editor>) {
    let document = ed.document.clone();
    // o painel aberto por último (um clique não abre dois)
    let opening = Rc::new(Cell::new(false));
    {
        let e = ed.clone();
        listen(&document, "click", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if t.closest("#eq-bolsas").ok().flatten().is_some() {
                on_bag_click(&e, &t);
            } else if let Some(b) = t.closest("#forca-arremesso [data-fa-graf]").ok().flatten()
                && !opening.replace(true)
            {
                open_graph(&e, &b.get_attribute("data-fa-graf").unwrap_or_default());
                opening.set(false);
            }
        });
    }
    let e = ed.clone();
    listen(&document, "input", move |ev| {
        let Some(inp) = ev
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        if inp.closest("#eq-bolsas").ok().flatten().is_some() {
            on_bag_input(&e, &inp);
        } else if inp.id() == "corpo-massa" {
            on_mass_input(&e, &inp);
        } else if inp.has_attribute("data-fa-carga") {
            e.edit_load(&inp);
        }
    });
}
