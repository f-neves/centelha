//! O botão "Medir" (tarefa G003, item 8): o roteiro (a câmera girando 30 s, 20 cliques, a cena parada 60 s) e os
//! números numa caixa de texto para copiar, com o texto do `WEBGL_debug_renderer_info`.
//!
//! As medidas são as da pesquisa 13: a diferença entre carimbos de quadros seguidos (quadros lentos), o tempo de
//! GPU pelo `EXT_disjoint_timer_query_webgl2` (quando há), o clique até a pintura pelo Event Timing (limiar de
//! 16 ms), os quadros longos pelo `long-animation-frame` desde a abertura, e a contagem de quadros parado.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use js_sys::{Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    PerformanceObserver, PerformanceObserverEntryList, PerformanceObserverInit,
    WebGl2RenderingContext as G, WebGlQuery,
};

use super::gl::Aa;
use super::{App, with};
use crate::num::{comma, fixed};

/// `TIME_ELAPSED_EXT` e `GPU_DISJOINT_EXT` do `EXT_disjoint_timer_query_webgl2` (registro da Khronos).
const TIME_ELAPSED_EXT: u32 = 0x88BF;
const GPU_DISJOINT_EXT: u32 = 0x8FBB;
/// `UNMASKED_VENDOR_WEBGL` e `UNMASKED_RENDERER_WEBGL` do `WEBGL_debug_renderer_info`.
const UNMASKED_VENDOR_WEBGL: u32 = 0x9245;
const UNMASKED_RENDERER_WEBGL: u32 = 0x9246;
/// Os limites das metas de tempo de quadro (a de hoje, 30% mais apertada, e a original).
const SLOW_MS: [f64; 2] = [19.0, 25.0];
/// A velocidade do giro, em radianos por segundo (uma volta em 20 s).
const SPIN: f32 = core::f32::consts::TAU / 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Spin,
    Clicks,
    Still,
}

/// Uma entrada do Event Timing: nome, início, duração, fim do tratador.
type EventEntry = (String, f64, f64, f64);

pub(crate) struct Run {
    phase: Phase,
    spin_ms: f64,
    clicks_ms: f64,
    still_ms: f64,
    clicks_target: u32,
    deltas: Vec<f64>,
    cpu: Vec<f64>,
    calls_max: u32,
    draws_max: u32,
    gpu_ext: bool,
    gpu_q: Option<WebGlQuery>,
    gpu: Vec<f64>,
    gpu_disjoint: u32,
    clicks: u32,
    events: Rc<RefCell<Vec<EventEntry>>>,
    observer: Option<PerformanceObserver>,
    still_from: u64,
    still_frames: Option<u64>,
}

thread_local! {
    /// Os quadros longos desde a abertura: início e duração, em ms.
    static LONG: RefCell<Vec<(f64, f64)>> = const { RefCell::new(Vec::new()) };
}

fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
}

fn num(o: &JsValue, k: &str) -> f64 {
    get(o, k).as_f64().unwrap_or(f64::NAN)
}

/// Um `PerformanceObserver` do tipo dado, com as opções a mais (`buffered`, `durationThreshold`).
fn observer(
    kind: &str,
    extra: &[(&str, JsValue)],
    mut f: impl FnMut(&JsValue) + 'static,
) -> Option<PerformanceObserver> {
    let cb = Closure::<dyn FnMut(PerformanceObserverEntryList, PerformanceObserver)>::new(
        move |list: PerformanceObserverEntryList, _: PerformanceObserver| {
            for e in list.get_entries().iter() {
                f(&e);
            }
        },
    );
    let obs = PerformanceObserver::new(cb.as_ref().unchecked_ref()).ok()?;
    cb.forget();
    let init = Object::new();
    let _ = Reflect::set(&init, &JsValue::from_str("type"), &JsValue::from_str(kind));
    for (k, v) in extra {
        let _ = Reflect::set(&init, &JsValue::from_str(k), v);
    }
    // O `observe` lança erro com tipo que o navegador não conhece: o `catch` do wasm-bindgen vira `Err`.
    let observe = Reflect::get(&obs, &JsValue::from_str("observe")).ok()?;
    let observe: js_sys::Function = observe.dyn_into().ok()?;
    let init: PerformanceObserverInit = init.unchecked_into();
    observe.call1(&obs, &init).ok()?;
    Some(obs)
}

/// Os quadros longos desde a abertura (`buffered`: os de antes do wasm também).
pub(crate) fn observe_long_frames() {
    let _ = observer(
        "long-animation-frame",
        &[("buffered", JsValue::TRUE)],
        |e| {
            let (start, dur) = (num(e, "startTime"), num(e, "duration"));
            LONG.with(|l| l.borrow_mut().push((start, dur)));
        },
    );
}

fn after(ms: f64, phase: Phase) {
    let Some(win) = web_sys::window() else { return };
    let cb = Closure::once_into_js(move || {
        with(|a| advance(a, phase));
    });
    let _ =
        win.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms as i32);
}

fn step(a: &App, text: &str) {
    if let Some(el) = &a.step_el {
        el.set_text_content(Some(text));
    }
}

/// O botão: começa o roteiro (se não houver um em curso).
pub(crate) fn start(a: &mut App) {
    if a.meas.is_some() {
        return;
    }
    let short = a.cfg.short;
    let gpu_ext = a.r.as_ref().is_some_and(|r| {
        r.gl.raw
            .get_extension("EXT_disjoint_timer_query_webgl2")
            .ok()
            .flatten()
            .is_some()
    });
    let events: Rc<RefCell<Vec<EventEntry>>> = Rc::default();
    let sink = events.clone();
    let obs = observer(
        "event",
        &[("durationThreshold", JsValue::from_f64(16.0))],
        move |e| {
            let name = get(e, "name").as_string().unwrap_or_default();
            if matches!(name.as_str(), "pointerdown" | "pointerup" | "click") {
                sink.borrow_mut().push((
                    name,
                    num(e, "startTime"),
                    num(e, "duration"),
                    num(e, "processingEnd"),
                ));
            }
        },
    );
    let run = Run {
        phase: Phase::Spin,
        spin_ms: if short { 5_000.0 } else { 30_000.0 },
        clicks_ms: if short { 20_000.0 } else { 90_000.0 },
        still_ms: if short { 5_000.0 } else { 60_000.0 },
        clicks_target: if short { 5 } else { 20 },
        deltas: Vec::new(),
        cpu: Vec::new(),
        calls_max: 0,
        draws_max: 0,
        gpu_ext,
        gpu_q: None,
        gpu: Vec::new(),
        gpu_disjoint: 0,
        clicks: 0,
        events,
        observer: obs,
        still_from: 0,
        still_frames: None,
    };
    let spin_ms = run.spin_ms;
    a.meas = Some(run);
    a.spin = Some(SPIN);
    step(a, "Medindo: a câmera gira por alguns segundos.");
    a.request();
    after(spin_ms, Phase::Spin);
}

/// Passa à fase seguinte, se a medida ainda está na fase `from` (os relógios de fases velhas não fazem nada).
fn advance(a: &mut App, from: Phase) {
    let Some(m) = a.meas.as_mut() else { return };
    if m.phase != from {
        return;
    }
    match from {
        Phase::Spin => {
            m.phase = Phase::Clicks;
            let (target, ms) = (m.clicks_target, m.clicks_ms);
            a.spin = None;
            step(
                a,
                &format!("Medindo: clique {target} vezes nas peças ou no chão, sem arrastar."),
            );
            after(ms, Phase::Clicks);
        }
        Phase::Clicks => {
            m.phase = Phase::Still;
            m.still_from = a.stats.frames;
            let ms = m.still_ms;
            step(a, "Medindo: não mexa na página; a cena fica parada.");
            after(ms, Phase::Still);
        }
        Phase::Still => {
            m.still_frames = Some(a.stats.frames - m.still_from);
            if let Some(o) = &m.observer {
                o.disconnect();
            }
            let text = report(a);
            if let Some(el) = &a.numbers_el {
                el.set_text_content(Some(&text));
                // A caixa fica dentro de um `<details>`: abre para o número aparecer.
                if let Some(d) = el.closest("details").ok().flatten() {
                    let _ = d.set_attribute("open", "");
                }
            }
            a.meas = None;
            step(a, "Pronto: os números estão na caixa abaixo, para copiar.");
        }
    }
}

/// Depois de cada clique: na fase dos cliques, o último passa à fase parada.
pub(crate) fn after_click(a: &mut App) {
    if a.meas
        .as_ref()
        .is_some_and(|m| m.phase == Phase::Clicks && m.clicks >= m.clicks_target)
    {
        // O último clique ainda pinta o quadro dele antes de a cena parar: espera um pouco.
        after(500.0, Phase::Clicks);
        if let Some(m) = a.meas.as_mut() {
            m.clicks_target = u32::MAX;
        }
    }
}

impl Run {
    pub(crate) fn clicked(&mut self) {
        if self.phase == Phase::Clicks {
            self.clicks += 1;
        }
    }

    pub(crate) fn delta(&mut self, dt: f64) {
        if self.phase == Phase::Spin {
            self.deltas.push(dt);
        }
    }

    pub(crate) fn frame(&mut self, calls: u32, draws: u32, cpu: f64) {
        if self.phase == Phase::Spin {
            self.calls_max = self.calls_max.max(calls);
            self.draws_max = self.draws_max.max(draws);
            self.cpu.push(cpu);
        }
    }

    /// Começa uma consulta de tempo da GPU, se não houver uma esperando o resultado (lê a anterior antes).
    pub(crate) fn gpu_begin(&mut self, gl: &G) -> bool {
        if !self.gpu_ext || self.phase != Phase::Spin {
            return false;
        }
        if let Some(q) = &self.gpu_q {
            let ready = gl
                .get_query_parameter(q, G::QUERY_RESULT_AVAILABLE)
                .as_bool()
                .unwrap_or(false);
            if !ready {
                return false;
            }
            let disjoint = gl
                .get_parameter(GPU_DISJOINT_EXT)
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if disjoint {
                self.gpu_disjoint += 1;
            } else if let Some(ns) = gl.get_query_parameter(q, G::QUERY_RESULT).as_f64() {
                self.gpu.push(ns / 1e6);
            }
            gl.delete_query(Some(q));
            self.gpu_q = None;
        }
        let Some(q) = gl.create_query() else {
            return false;
        };
        gl.begin_query(TIME_ELAPSED_EXT, &q);
        self.gpu_q = Some(q);
        true
    }

    pub(crate) fn gpu_end(&mut self, gl: &G) {
        gl.end_query(TIME_ELAPSED_EXT);
    }
}

fn sorted(v: &[f64]) -> Vec<f64> {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    s
}

fn pct(s: &[f64], p: f64) -> f64 {
    if s.is_empty() {
        return f64::NAN;
    }
    let i = ((p / 100.0) * (s.len() - 1) as f64).round() as usize;
    s[i.min(s.len() - 1)]
}

fn ms(v: f64) -> String {
    if v.is_finite() {
        comma(v, 1)
    } else {
        "sem dado".to_owned()
    }
}

fn share(n: usize, total: usize) -> String {
    if total == 0 {
        return "sem dado".to_owned();
    }
    format!("{}%", comma(n as f64 * 100.0 / total as f64, 2))
}

fn mib(bytes: f64) -> String {
    format!("{} MiB", comma(bytes / 1_048_576.0, 1))
}

/// O texto dos números.
fn report(a: &App) -> String {
    let Some(m) = &a.meas else {
        return String::new();
    };
    let mut out = String::new();
    let nav = a.win.navigator().user_agent().unwrap_or_default();
    let (vendor, renderer) = a.r.as_ref().map_or_else(Default::default, |r| {
        let gl = &r.gl.raw;
        let ok = gl
            .get_extension("WEBGL_debug_renderer_info")
            .ok()
            .flatten()
            .is_some();
        let text = |k: u32| {
            ok.then(|| gl.get_parameter(k).ok().and_then(|v| v.as_string()))
                .flatten()
                .unwrap_or_else(|| "sem WEBGL_debug_renderer_info".to_owned())
        };
        (text(UNMASKED_VENDOR_WEBGL), text(UNMASKED_RENDERER_WEBGL))
    });
    let cfg = a.cfg;
    let aa = match cfg.aa {
        Aa::Off => "0".to_owned(),
        Aa::Context => "contexto".to_owned(),
        Aa::Msaa(n) => n.to_string(),
    };
    let _ = writeln!(out, "Grid, medida (tarefa G003)");
    let _ = writeln!(out, "Navegador: {nav}");
    let _ = writeln!(out, "Vídeo: {renderer} ({vendor})");
    let _ = writeln!(
        out,
        "Parâmetros: pecas={} camada={} aa={aa} aniso={} escala={} mapa={}; qualidade automática no nível {}{}",
        a.scene.pieces.len(),
        cfg.layer,
        fixed(f64::from(cfg.aniso), 0),
        fixed(cfg.scale, 2),
        if cfg.tiles { "ladrilhos" } else { "inteiro" },
        a.quality,
        if a.software {
            "; SEM aceleração de vídeo"
        } else {
            ""
        },
    );
    let dpr = a.win.device_pixel_ratio();
    let _ = writeln!(
        out,
        "Tela: canvas de {}×{} px CSS, devicePixelRatio {}, desenho de {}×{} px",
        fixed(a.css.0, 0),
        fixed(a.css.1, 0),
        fixed(dpr, 2),
        a.size.0,
        a.size.1
    );
    let d = sorted(&m.deltas);
    let slow = |lim: f64| d.iter().filter(|&&x| x > lim).count();
    let _ = writeln!(
        out,
        "1. Giro: {} quadros; acima de {} ms: {} ({}); acima de {} ms: {} ({}); intervalo mediano {} ms, p95 {} ms, p99 {} ms, máximo {} ms",
        d.len(),
        fixed(SLOW_MS[0], 0),
        slow(SLOW_MS[0]),
        share(slow(SLOW_MS[0]), d.len()),
        fixed(SLOW_MS[1], 0),
        slow(SLOW_MS[1]),
        share(slow(SLOW_MS[1]), d.len()),
        ms(pct(&d, 50.0)),
        ms(pct(&d, 95.0)),
        ms(pct(&d, 99.0)),
        ms(d.last().copied().unwrap_or(f64::NAN)),
    );
    let g = sorted(&m.gpu);
    if m.gpu_ext {
        let _ = writeln!(
            out,
            "2. GPU por quadro: {} amostras ({} descartadas por disjunção); mediana {} ms, p95 {} ms, máximo {} ms",
            g.len(),
            m.gpu_disjoint,
            ms(pct(&g, 50.0)),
            ms(pct(&g, 95.0)),
            ms(g.last().copied().unwrap_or(f64::NAN)),
        );
    } else {
        let _ = writeln!(
            out,
            "2. GPU por quadro: sem EXT_disjoint_timer_query_webgl2 neste navegador"
        );
    }
    let ev = m.events.borrow();
    let ups: Vec<&EventEntry> = ev.iter().filter(|e| e.0 == "pointerup").collect();
    let dur = sorted(&ups.iter().map(|e| e.2).collect::<Vec<_>>());
    let paint = sorted(&ups.iter().map(|e| e.1 + e.2 - e.3).collect::<Vec<_>>());
    let _ = writeln!(
        out,
        "5. Clique até a pintura: {} cliques; Event Timing (limiar de 16 ms, arredondado a 8 ms) registrou {} pointerup; duração p95 {} ms, máxima {} ms; do fim do tratador à pintura p95 {} ms; os {} cliques não registrados pintaram em menos de 16 ms",
        m.clicks,
        ups.len(),
        ms(pct(&dur, 95.0)),
        ms(dur.last().copied().unwrap_or(f64::NAN)),
        ms(pct(&paint, 95.0)),
        (m.clicks as usize).saturating_sub(ups.len()),
    );
    let t = a.times;
    let o = |v: Option<f64>| v.map_or_else(|| "sem dado".to_owned(), ms);
    let _ = writeln!(
        out,
        "6. Abertura (do início da navegação): programas ligados em {} ms; primeiro quadro em {} ms; mapa cheio {}; ilustrações em {} ms",
        o(t.linked),
        o(t.first_frame),
        if a.map_src.is_empty() {
            "sem imagem (a sala de teste)".to_owned()
        } else {
            format!("em {} ms", o(t.map_full))
        },
        o(t.arts_full),
    );
    let long = LONG.with(|l| l.borrow().clone());
    let mut list = String::new();
    for (start, dur) in long.iter().filter(|x| x.1 > 50.0).take(12) {
        let _ = write!(list, " em {} ms: {} ms;", ms(*start), ms(*dur));
    }
    let max = long.iter().map(|x| x.1).fold(f64::NAN, f64::max);
    let _ = writeln!(
        out,
        "7. Quadros longos (long-animation-frame, acima de 50 ms): {}, o maior com {} ms.{}",
        long.len(),
        ms(max),
        list
    );
    let (tex, buf) =
        a.r.as_ref()
            .map_or((0.0, 0.0), |r| (r.bytes_tex, r.bytes_buf));
    let px = f64::from(a.size.0) * f64::from(a.size.1);
    let samples = match cfg.aa {
        Aa::Context => 4.0,
        Aa::Msaa(_) => f64::from(a.r.as_ref().map_or(0, |r| r.samples)),
        Aa::Off => 0.0,
    };
    let frame = px * 8.0 * (1.0 + samples);
    let _ = writeln!(
        out,
        "8. Memória de vídeo estimada: texturas {}, buffers {}, quadro {} (cor e profundidade, {} amostras), total {}",
        mib(tex),
        mib(buf),
        mib(frame),
        fixed(samples, 0),
        mib(tex + buf + frame),
    );
    let _ = writeln!(
        out,
        "9. Parado {} s: {} quadros",
        fixed(m.still_ms / 1000.0, 0),
        m.still_frames.unwrap_or(0)
    );
    if let Some(r) = t.restored_ms {
        let _ = writeln!(
            out,
            "10. Perda de contexto: a última volta levou {} ms",
            ms(r)
        );
    }
    let c = sorted(&m.cpu);
    let _ = writeln!(
        out,
        "12. Por quadro: até {} chamadas de desenho e {} chamadas WebGL; CPU da função de quadro mediana {} ms, p95 {} ms",
        m.draws_max,
        m.calls_max,
        ms(pct(&c, 50.0)),
        ms(pct(&c, 95.0)),
    );
    out
}
