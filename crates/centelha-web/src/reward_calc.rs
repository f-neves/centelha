//! A calculadora de recompensa: liga o painel `.recompensa` da página `recompensa/`.
//!
//! Port do script de `src/components/CalculadoraRecompensa.astro` do site atual. Toda conta e todo texto
//! do resultado vêm de `centelha_engine::reward` (a bolsa, o recibo, a recusa, a estimativa); aqui fica só
//! a leitura dos campos, como a fonte os lê, e a escrita na página. O gerador usa as mesmas funções para
//! escrever o resultado dos valores iniciais no HTML, e a ilha refaz a conta a cada mudança.
//!
//! A ilha mora no pacote próprio da página (feature `reward`, `centelha_recompensa`): o pacote comum, que
//! todas as páginas baixam, não leva a conta nem os dados.

use centelha_data::{Job, RewardParams};
use centelha_engine::js;
use centelha_engine::pt_number::pt_number;
use centelha_engine::reward::{RewardEntry, calculate, challenge_refusal, purse_line, receipt};
use leptos::prelude::*;

/// O `id` do `<script type="application/json">` com o `recompensas.json` da página.
pub const DATA_ID: &str = "recompensa-dados";

/// O que os campos dizem, já lidos como a fonte lê: `challenge` e `difficulty` pelo `lido` (vazio vale
/// `NaN`), os números pelo `n` (o que não é número vale 0), e `other` vazio como `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fields {
    /// `confronto`, `pericia` ou `ambos`.
    pub path: String,
    pub challenge: f64,
    pub difficulty: f64,
    pub job: String,
    pub task: String,
    pub weeks: f64,
    pub travel_days: f64,
    pub risk: String,
    pub tone: String,
    pub other: Option<f64>,
    pub people: f64,
    pub group: f64,
}

/// O que a calculadora escreve.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// "Sem bolsa: ...", sem recibo.
    Refused(String),
    /// A linha da bolsa e as linhas do recibo.
    Purse { line: String, receipt: Vec<String> },
}

impl Output {
    /// O texto da linha de cima.
    pub fn headline(&self) -> String {
        match self {
            Output::Refused(why) => format!("Sem bolsa: {why}"),
            Output::Purse { line, .. } => line.clone(),
        }
    }
}

/// `atualizar`: a conta dos campos.
pub fn update(f: &Fields, p: &RewardParams) -> Output {
    let challenge = (f.path != "pericia").then_some(f.challenge);
    let difficulty = (f.path != "confronto").then_some(f.difficulty);
    // fora de 0 a 9, meio degrau sem vizinho ou outra fração: recusa, sem extrapolar
    if let Some(why) = challenge.and_then(|c| challenge_refusal(c, p)) {
        return Output::Refused(why);
    }
    let entry = RewardEntry {
        challenge,
        difficulty,
        job: f.job.clone(),
        task: f.task.clone(),
        weeks: js::max(0.0, f.weeks),
        travel_days: js::max(0.0, f.travel_days),
        risk: f.risk.clone(),
        tone: f.tone.clone(),
        other: Some(f.other.map_or(1.0, |o| js::max(0.0, o))),
        people: Some(js::max(1.0, js::round(f.people))),
        group: js::max(1.0, js::round(f.group)),
    };
    // Dificuldade vazia, negativa ou acima do fim da tabela de perícia: recusa, sem extrapolar
    match calculate(&entry, p) {
        Err(e) => Output::Refused(format!("{e}.")),
        Ok(r) => Output::Purse {
            line: purse_line(&r, entry.group),
            receipt: receipt(&r, &entry, p),
        },
    }
}

/// A variação com que o tipo de trabalho abre: a base (×1), ou a primeira.
pub fn base_task(job: &Job) -> &str {
    #[expect(clippy::float_cmp, reason = "repete o `v.mult === 1` da fonte")]
    let base = job.tasks.iter().find(|t| t.mult == 1.0);
    base.or(job.tasks.first()).map_or("", |t| t.id.as_str())
}

/// O texto de uma variação na lista: "Matar (×1)", com o multiplicador em até duas casas.
pub fn task_label(name: &str, mult: f64) -> String {
    format!("{name} (×{})", pt_number(mult, 0, 2))
}

/// O multiplicador do risco e do tom na lista (`String(n).replace('.', ',')`).
pub fn mult_text(mult: f64) -> String {
    js::number_to_string(mult).replacen('.', ",", 1)
}

/// Os campos com os valores que a página traz ao abrir.
pub fn initial_fields(p: &RewardParams) -> Fields {
    let job = p.jobs.first();
    Fields {
        path: "confronto".into(),
        challenge: 1.0,
        difficulty: 15.0,
        job: job.map_or_default(|j| j.id.clone()),
        task: job.map_or_default(|j| base_task(j).to_owned()),
        weeks: 1.0,
        travel_days: 16.0,
        risk: p.risks.first().map_or_default(|r| r.id.clone()),
        tone: INITIAL_TONE.into(),
        other: Some(1.0),
        people: p.default_people,
        group: p.default_people,
    }
}

/// O tom que a lista traz marcado.
pub const INITIAL_TONE: &str = "padrao";

/// Liga a calculadora da página. Não desenha nada no gerador.
#[island]
pub fn RewardCalculator() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use centelha_data::{RewardParams, parse_reward_params};
    use centelha_engine::js;
    use centelha_engine::reward::{EncounterLine, estimate};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Document, Element, HtmlInputElement, HtmlSelectElement};

    use super::{DATA_ID, Fields, Output, base_task, task_label, update};

    fn find(root: &Element, selector: &str) -> Option<Element> {
        root.query_selector(selector).ok().flatten()
    }

    fn field(root: &Element, key: &str) -> Option<Element> {
        find(root, &format!("[data-rc=\"{key}\"]"))
    }

    fn value_of(e: &Element) -> String {
        if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
            i.value()
        } else if let Some(s) = e.dyn_ref::<HtmlSelectElement>() {
            s.value()
        } else {
            String::new()
        }
    }

    fn value(root: &Element, key: &str) -> String {
        field(root, key).map_or_default(|e| value_of(&e))
    }

    /// `parseFloat(v.replace(',', '.'))`.
    fn parse(text: &str) -> f64 {
        js_sys::parse_float(&text.replacen(',', ".", 1))
    }

    /// `n`: o número do campo, ou 0.
    fn n(root: &Element, key: &str) -> f64 {
        let v = parse(&value(root, key));
        if v.is_finite() { v } else { 0.0 }
    }

    /// `lido`: o campo vazio vale `NaN`.
    fn read(root: &Element, key: &str) -> f64 {
        let t = value(root, key);
        if t.trim().is_empty() {
            f64::NAN
        } else {
            parse(&t)
        }
    }

    fn fields(root: &Element) -> Fields {
        Fields {
            path: value(root, "caminho"),
            challenge: read(root, "desafio"),
            difficulty: read(root, "dificuldade"),
            job: value(root, "trabalho"),
            task: value(root, "tarefa"),
            weeks: n(root, "semanas"),
            travel_days: n(root, "viagemDias"),
            risk: value(root, "risco"),
            tone: value(root, "tom"),
            other: (!value(root, "outro").trim().is_empty()).then(|| n(root, "outro")),
            people: n(root, "pessoas"),
            group: n(root, "grupo"),
        }
    }

    fn set_text(root: &Element, key: &str, text: &str) {
        if let Some(e) = field(root, key) {
            e.set_text_content(Some(text));
        }
    }

    fn refresh(doc: &Document, root: &Element, p: &RewardParams) {
        let out = update(&fields(root), p);
        set_text(root, "bolsa", &out.headline());
        let Some(list) = field(root, "recibo") else {
            return;
        };
        list.set_text_content(None);
        if let Output::Purse { receipt, .. } = out {
            for line in receipt {
                if let Ok(li) = doc.create_element("li") {
                    li.set_class_name("rc-item");
                    li.set_text_content(Some(&line));
                    let _ = list.append_child(&li);
                }
            }
        }
    }

    /// `variacoes`: a lista de variações do tipo de trabalho, aberta na base.
    fn tasks(doc: &Document, root: &Element, p: &RewardParams) {
        let (Some(select), Some(job)) = (field(root, "tarefa"), {
            let id = value(root, "trabalho");
            p.jobs.iter().find(|j| j.id == id)
        }) else {
            return;
        };
        let base = base_task(job);
        select.set_text_content(None);
        for t in &job.tasks {
            if let Ok(o) = doc.create_element("option") {
                let _ = o.set_attribute("value", &t.id);
                if t.id == base {
                    let _ = o.set_attribute("selected", "");
                }
                o.set_text_content(Some(&task_label(&t.name, t.mult)));
                let _ = select.append_child(&o);
            }
        }
        if let Some(s) = select.dyn_ref::<HtmlSelectElement>() {
            s.set_value(base);
        }
    }

    /// `caminho`: mostra o campo do desafio, o da Dificuldade, ou os dois.
    fn path(root: &Element) {
        let c = value(root, "caminho");
        let Ok(list) = root.query_selector_all("[data-rc-so]") else {
            return;
        };
        for i in 0..list.length() {
            if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let only = e.get_attribute("data-rc-so").unwrap_or_default();
                let hide = c != "ambos" && only != c;
                if hide {
                    let _ = e.set_attribute("hidden", "");
                } else {
                    let _ = e.remove_attribute("hidden");
                }
            }
        }
    }

    fn lines(root: &Element) -> Vec<Element> {
        let mut out = Vec::new();
        if let Ok(list) = root.query_selector_all("[data-rc=\"encontro\"] .rc-linha") {
            for i in 0..list.length() {
                if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    out.push(e);
                }
            }
        }
        out
    }

    /// `estimar`: só diz um desafio; não mexe na bolsa. Devolve o desafio que o botão "usar" põe.
    fn estimate_now(root: &Element, p: &RewardParams) -> Option<f64> {
        let read = |l: &Element, k: &str| {
            find(l, &format!("[data-rc-l=\"{k}\"]")).map_or(f64::NAN, |e| parse(&value_of(&e)))
        };
        let typed: Vec<EncounterLine> = lines(root)
            .iter()
            .map(|l| EncounterLine {
                challenge: read(l, "desafio"),
                quantity: read(l, "quantidade"),
            })
            .collect();
        let e = estimate(&typed, p);
        set_text(root, "estimativa", &e.text);
        if let Some(button) = field(root, "usar") {
            if e.usable.is_some() {
                let _ = button.remove_attribute("hidden");
            } else {
                let _ = button.set_attribute("hidden", "");
            }
        }
        e.usable
    }

    fn params(doc: &Document) -> Option<RewardParams> {
        let text = doc.get_element_by_id(DATA_ID)?.text_content()?;
        parse_reward_params(&text).ok()
    }

    pub(super) fn start() {
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let (Some(p), Ok(Some(root))) = (params(&doc), doc.query_selector(".recompensa")) else {
            return;
        };
        let p = std::rc::Rc::new(p);
        let estimated = std::rc::Rc::new(std::cell::Cell::new(estimate_now(&root, &p)));

        // os campos (a mudança de cada um refaz a conta) e as linhas do confronto (refazem a estimativa),
        // por delegação: as linhas clonadas já entram
        let on_change = {
            let (doc, root, p, estimated) =
                (doc.clone(), root.clone(), p.clone(), estimated.clone());
            Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                if t.closest(".rc-encontro").ok().flatten().is_some() {
                    estimated.set(estimate_now(&root, &p));
                    return;
                }
                if t.closest(".rc-campos").ok().flatten().is_none() {
                    return;
                }
                match t.get_attribute("data-rc").as_deref() {
                    Some("trabalho") => tasks(&doc, &root, &p),
                    Some("caminho") => path(&root),
                    _ => {}
                }
                refresh(&doc, &root, &p);
            })
        };
        for kind in ["input", "change"] {
            let _ = root.add_event_listener_with_callback(kind, on_change.as_ref().unchecked_ref());
        }
        on_change.forget();

        let on_click = {
            let (doc, root, p) = (doc.clone(), root.clone(), p.clone());
            Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                let Some(button) = e
                    .target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .and_then(|t| t.closest("button[data-rc]").ok().flatten())
                else {
                    return;
                };
                let all = lines(&root);
                match button.get_attribute("data-rc").as_deref() {
                    Some("mais") => {
                        if let (Some(first), Some(box_)) = (all.first(), field(&root, "encontro"))
                            && let Ok(copy) = first.clone_node_with_deep(true)
                        {
                            let _ = box_.append_child(&copy);
                        }
                        estimated.set(estimate_now(&root, &p));
                    }
                    Some("menos") => {
                        if all.len() > 1 {
                            if let Some(last) = all.last() {
                                last.remove();
                            }
                            estimated.set(estimate_now(&root, &p));
                        }
                    }
                    Some("usar") => {
                        if let (Some(c), Some(input)) = (
                            estimated.get(),
                            field(&root, "desafio")
                                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok()),
                        ) {
                            input.set_value(&js::number_to_string(c));
                            refresh(&doc, &root, &p);
                        }
                    }
                    _ => {}
                }
            })
        };
        let _ = root.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
        on_click.forget();

        // o navegador pode ter guardado o que o leitor digitou (voltar à página): a conta vale para os
        // campos como estão
        tasks_keep(&doc, &root, &p);
        path(&root);
        refresh(&doc, &root, &p);
    }

    /// Ao abrir, a lista de variações segue o tipo de trabalho que o campo mostra, sem perder a variação
    /// escolhida se ela for do tipo.
    fn tasks_keep(doc: &Document, root: &Element, p: &RewardParams) {
        let chosen = value(root, "tarefa");
        tasks(doc, root, p);
        let id = value(root, "trabalho");
        let fits = p
            .jobs
            .iter()
            .find(|j| j.id == id)
            .is_some_and(|j| j.tasks.iter().any(|t| t.id == chosen));
        if fits
            && let Some(s) =
                field(root, "tarefa").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
        {
            s.set_value(&chosen);
        }
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn params() -> RewardParams {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        centelha_data::load_reward_params(&dir).unwrap()
    }

    #[test]
    fn the_initial_fields_give_a_purse_and_a_receipt() {
        let p = params();
        let out = update(&initial_fields(&p), &p);
        let Output::Purse { line, receipt } = out else {
            panic!("sem bolsa: {out:?}");
        };
        assert!(line.starts_with("Bolsa: "), "{line}");
        assert!(
            receipt[0].starts_with("Confronto: desafio 1, "),
            "{receipt:?}"
        );
    }

    #[test]
    fn a_challenge_off_the_table_is_refused_and_an_empty_difficulty_too() {
        let p = params();
        let mut f = initial_fields(&p);
        f.challenge = 9.25;
        let out = update(&f, &p);
        assert!(
            out.headline()
                .starts_with("Sem bolsa: a tabela de desafio vai de 0 a 9"),
            "{}",
            out.headline()
        );
        f.path = "pericia".into();
        f.difficulty = f64::NAN;
        assert_eq!(
            update(&f, &p).headline(),
            "Sem bolsa: Dificuldade NaN não tem valor."
        );
    }

    #[test]
    fn the_hunt_opens_on_the_task_worth_one() {
        let p = params();
        for j in &p.jobs {
            let base = base_task(j);
            let t = j.tasks.iter().find(|t| t.id == base).unwrap();
            #[expect(clippy::float_cmp, reason = "o ×1 exato da fonte")]
            let one = t.mult == 1.0;
            assert!(one || j.tasks[0].id == base, "{}", j.id);
        }
        assert_eq!(task_label("Matar", 1.0), "Matar (×1)");
        assert_eq!(task_label("X", 0.333), "X (×0,33)");
        assert_eq!(mult_text(1.25), "1,25");
        assert_eq!(mult_text(0.333), "0,333");
    }
}
