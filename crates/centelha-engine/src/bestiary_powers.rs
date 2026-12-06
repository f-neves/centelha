//! As regras de pagamento dos poderes de criatura (port de `validarPoderes`, de
//! `scripts/regras-poder-criatura.mjs`; decisões do autor R1, R4 e P3, e o livro
//! em `poderes-das-criaturas.md`). As fichas escrevem os parâmetros nas frases
//! de uso, em português, e estas regras os leem por expressões regulares (as de
//! lá, copiadas, rodando em [`crate::js_regex`]).
//!
//! Quem não tem número de uso ainda (`sem regra ainda`) recebe AVISO, e não
//! erro, até o autor da criatura preencher: o aviso não faz parte do contrato que
//! recusa, então aqui só os erros saem.

use std::sync::OnceLock;

use serde_json::Value;

use crate::js_regex::Regex;
use crate::sheet::value::is_js_space;
use crate::zod_like::{PathKey, RefineCtx};

const QUANTITY: &str = r"(?:[1-9]\d*|um|uma|dois|duas|três|quatro|cinco|seis)";

struct Patterns {
    stock: Regex,
    production: Regex,
    free_uses: Regex,
    fixed: Regex,
    returns_per_hour: Regex,
    p3: Vec<(&'static str, Regex)>,
    no_cost: Regex,
    no_extra_use: Regex,
    never_bought: Regex,
    book_technique: Regex,
    pulse_name: Regex,
    pulse_rhythm: Regex,
    recharge: Regex,
    recharge_in_limit: Regex,
    amplify: Regex,
    miracle_ask: Regex,
    miracle_price: Regex,
    miracle_prep: Regex,
    miracle_extra: Regex,
    dose: Regex,
    pay_energy: Regex,
    pay_mana: Regex,
}

fn pay(resource: &str) -> Regex {
    Regex::new(
        &format!(r"(?:custa[m]?|pag[ao]r?|gast[ao]r?|por|extras?)[^.;]{{0,36}}\b{resource}\b"),
        "i",
    )
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let q = QUANTITY;
        let per_hour = format!(r"[^.;]{{0,30}}\b(?:por|a cada|em) (?:(?:{q}) )?horas?\b");
        let use_back = r"(?:usos?|cargas?|doses?|ativaç\p{L}*)";
        let returns = format!(
            r"\b(?:recupera|repõe|regenera|volta|voltam)(?!\p{{L}})\s+(?:(?:o|os|a|as|um|uma|seu|sua|seus|suas|\d+)\s+)?{use_back}(?!\p{{L}}){per_hour}|\brecarrega(?:m)?(?!\p{{L}}){per_hour}|\b(?:usos?|cargas?|doses?)(?!\p{{L}}){per_hour}"
        );
        Patterns {
            stock: Regex::new(
                &format!(r"\b(?:guarda|armazena|estoque de|reserva de|até) {q} (?:doses?|cargas?|espinhos?)\b"),
                "iu",
            ),
            production: Regex::new(
                &format!(r"\b(?:produz|recupera|repõe|regenera) (?:1|uma?|um) (?:nova? )?(?:dose|carga|espinho) (?:em|a cada|por) (?:(?:{q}) )?(?:horas?|dias?)\b"),
                "iu",
            ),
            free_uses: Regex::new(
                &format!(r"(?:usos? gr[áa]tis\s*:\s*{q}|{q} usos? gr[áa]tis) por (?:cena|dia)\b"),
                "iu",
            ),
            fixed: Regex::new(
                &format!(r"\b{q} (?:vez(?:es)? |usos? )?por (?:história|semana|dia)\b"),
                "iu",
            ),
            returns_per_hour: Regex::new(&returns, "iu"),
            p3: vec![
                ("golem-de-ferro", Regex::new("^sopro de gás venenoso$", "i")),
                ("homunculus", Regex::new("^ferrão sonífero$", "i")),
                ("golem-de-gelo", Regex::new("^sopro congelante$", "i")),
            ],
            no_cost: Regex::new(
                r"\bsem (?:gastar |pagar |custo (?:em |de )?)?(?:Energia|Mana)(?: (?:nem|ou) (?:Energia|Mana))?\b|\bnão (?:custa|gasta|paga|exige)[^.;]{0,20}\b(?:Energia|Mana)\b",
                "gi",
            ),
            no_extra_use: Regex::new(
                r"\bsem (?:uso extra nem ampliação|usos? extras?|ampliação)\b",
                "gi",
            ),
            never_bought: Regex::new(
                r"\bnunca se (?:compra uso extra nem se amplia|amplia)\b",
                "gi",
            ),
            book_technique: Regex::new(r"\bTécnica do livro\b[^.;]*", "giu"),
            pulse_name: Regex::new(r"\bpulso\b", "iu"),
            pulse_rhythm: Regex::new(
                r"\b(?:no máximo )?(?:um pulso|uma vez)(?: por alvo)? a cada 6 ticks\b",
                "giu",
            ),
            recharge: Regex::new(
                r"\b(?:recarga|recarrega)[^.;]{0,35}\b\d+\s*ticks?\b|\b(?:uma vez|um uso|disponível|pode usar) a cada \d+ ticks?\b",
                "i",
            ),
            recharge_in_limit: Regex::new(r"a cada \d+ ticks?\b", "i"),
            amplify: Regex::new(r"\bampli(?:ar|ação|ado|ada)\b", "i"),
            miracle_ask: Regex::new("ped(?:e|ido)|solicita|desafi|suplic", "i"),
            miracle_price: Regex::new("aceit|pag[ao]|preço|pacto|dívida|serviço|sacrif", "i"),
            miracle_prep: Regex::new(
                "prepar|concentra|selo|formular|ritual|negocia|minutos|horas",
                "i",
            ),
            miracle_extra: Regex::new(
                r"\b(?:usos? extras?|usos? adicionais?|repetir|ampliação)\b",
                "i",
            ),
            dose: Regex::new(r"\bdose\b", "i"),
            pay_energy: pay("Energia"),
            pay_mana: pay("Mana"),
        }
    })
}

fn text_of<'a>(h: &'a Value, k: &str) -> &'a str {
    h.get(k).and_then(Value::as_str).unwrap_or("")
}

fn is_some_of(v: Option<&str>, list: &[&str]) -> bool {
    v.is_some_and(|x| list.contains(&x))
}

/// `validarPoderes(c, erro)`: os erros das regras de pagamento de cada poder da
/// criatura (`c` é a fonte já conferida na forma). Os avisos não saem.
#[expect(
    clippy::too_many_lines,
    reason = "port de função grande do TypeScript: a mesma forma da fonte deixa a paridade legível"
)]
pub(crate) fn validate_powers(c: &Value, ctx: &mut RefineCtx<'_>) {
    let p = patterns();
    let powers: &[Value] = c
        .get("habilidadesEspeciais")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let substances: Vec<(usize, &Value)> = powers
        .iter()
        .enumerate()
        .filter(|(_, h)| h.get("categoria").and_then(Value::as_str) == Some("substancia"))
        .collect();
    for (i, h) in powers.iter().enumerate() {
        let class = h.get("classe").and_then(Value::as_str);
        let category = h
            .get("categoria")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        // manobra do livro (agarrar, derrubar) não é poder: só entra quem tem categoria ou base
        if class == Some("livro") && category.is_none() && h.get("base").is_none_or(Value::is_null)
        {
            continue;
        }
        let name = text_of(h, "nome");
        let mut problem = |field: &str, msg: &str| {
            ctx.add(
                &[
                    PathKey::Key("habilidadesEspeciais".into()),
                    PathKey::Index(i),
                    PathKey::Key(field.to_owned()),
                ],
                format!("{name}: {msg}"),
            );
        };
        if category.is_none() {
            problem("categoria", "poder exige categoria");
        }
        let pending = class == Some("sem regra ainda");
        // os números se cobram da regra escrita na ficha como erro; da "sem regra ainda",
        // só como aviso (que não sai daqui); a do livro tem os números no livro
        let from_sheet = class == Some("regra da ficha");
        let numbers = from_sheet || pending;
        let field = if pending { "efeito" } else { "limiteDeUso" };
        let usage = text_of(h, field);
        let rule = ["ativacao", "efeito", "limiteDeUso"]
            .iter()
            .map(|k| text_of(h, k))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(". ");
        let affirmative = {
            let s = p.no_extra_use.replace_all(&rule, "");
            let s = p.never_bought.replace_all(&s, "");
            let s = p.no_cost.replace_all(&s, "");
            // a comparação com a Técnica do livro não é custo do poder
            p.book_technique.replace_all(&s, "")
        };
        let c_id = text_of(c, "id");
        let target_p3 =
            p.p3.iter()
                .any(|(id, re)| *id == c_id && re.is_match(name.trim_matches(is_js_space)));
        if target_p3 && category != Some("magia") {
            problem(
                "categoria",
                "P3 exige magia (constructo não produz substância)",
            );
        } else if text_of(c, "categoria") == "construto" && category == Some("substancia") {
            problem("categoria", "constructo não produz substância (C-002, P3)");
        }
        // R4: a recarga em Ticks acabou, para todas as categorias.
        // R33: o pulso do enxame ("no máximo uma vez a cada 6 Ticks") é ritmo de dano de área
        let without_pulse = |s: &str| -> String {
            if c.get("enxame").is_some() && p.pulse_name.is_match(name) {
                p.pulse_rhythm.replace_all(s, "")
            } else {
                s.to_owned()
            }
        };
        if p.recharge.is_match(&without_pulse(&rule))
            || p.recharge_in_limit
                .is_match(&without_pulse(text_of(h, "limiteDeUso")))
        {
            problem(field, "recarga em Ticks");
        }
        if category.is_some_and(|k| k != "substancia") && p.returns_per_hour.is_match(usage) {
            problem(field, "fora das substâncias, nenhum uso volta por hora");
        }
        if category == Some("substancia") && numbers {
            // efeito que gasta a dose de outra substância da mesma criatura
            let other_dose = p.dose.is_match(usage)
                && substances.iter().any(|(j, s)| {
                    *j != i
                        && usage
                            .to_lowercase()
                            .contains(&text_of(s, "nome").to_lowercase())
                });
            if !other_dose {
                if !p.stock.is_match(usage) && from_sheet {
                    problem(field, "falta o estoque de doses");
                }
                if !p.production.is_match(usage) && from_sheet {
                    problem(
                        field,
                        "falta o tempo de produção de uma dose em horas ou dias",
                    );
                }
            }
        }
        if is_some_of(category, &["sobrenatural", "magia"])
            && numbers
            && !p.free_uses.is_match(usage)
            && from_sheet
        {
            problem(field, "falta o número de usos grátis por cena ou dia");
        }
        if category != Some("magia") && p.amplify.is_match(&affirmative) {
            problem(field, "somente magia admite ampliação");
        }
        if category == Some("milagre") {
            if numbers && !p.fixed.is_match(usage) && from_sheet {
                problem(field, "falta limite fixo por dia, semana ou história");
            }
            if numbers
                && from_sheet
                && (!p.miracle_ask.is_match(&rule)
                    || !p.miracle_price.is_match(&rule)
                    || !p.miracle_prep.is_match(&rule))
            {
                problem(
                    "ativacao",
                    "faltam condições do milagre: pedido, contrapartida ou preparo",
                );
            }
            if p.miracle_extra.is_match(&affirmative) {
                problem(field, "milagre não permite uso extra nem ampliação");
            }
        }
        for resource in ["Energia", "Mana"] {
            let pays = if resource == "Energia" {
                &p.pay_energy
            } else {
                &p.pay_mana
            };
            if !pays.is_match(&affirmative) {
                continue;
            }
            if !is_some_of(category, &["magia", "sobrenatural"]) {
                problem(
                    field,
                    &format!("a categoria não permite custo em {resource}"),
                );
            }
            if resource == "Energia"
                && c.get("centelha")
                    .and_then(Value::as_f64)
                    .is_none_or(|x| x == 0.0)
            {
                problem(field, "Energia exige Centelha");
            }
            if resource == "Mana" {
                let main_arts = c.get("artes");
                let mut forms: Vec<(Option<&str>, Option<&Value>)> = vec![(
                    c.get("formaPrincipal")
                        .and_then(|f| f.get("id"))
                        .and_then(Value::as_str),
                    main_arts,
                )];
                for f in c
                    .get("formas")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    forms.push((f.get("id").and_then(Value::as_str), f.get("artes")));
                }
                let marks: Option<Vec<&str>> = match h.get("formas") {
                    Some(Value::Array(a)) => Some(a.iter().filter_map(Value::as_str).collect()),
                    _ => None,
                };
                let lacks_arts = forms.iter().any(|(id, arts)| {
                    let uses = marks
                        .as_ref()
                        .is_none_or(|m| id.is_some_and(|id| m.contains(&id)));
                    let arts = arts.or(main_arts);
                    let any_art = arts
                        .and_then(Value::as_object)
                        .is_some_and(|m| m.values().any(|n| n.as_f64().is_some_and(|x| x > 0.0)));
                    uses && !any_art
                });
                if lacks_arts {
                    problem(field, "Mana exige Artes na forma que usa o poder");
                }
            }
        }
    }
}
