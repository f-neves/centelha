//! A frase da conta de cada Derivado (o balão da ficha, `data-calc` do
//! `renderDerived` em `src/lib/ficha-engine.ts` do site atual), montada só dos
//! termos do motor (`centelha_engine::sheet::derived_terms`): o motor dá o dado,
//! e a frase é da tela.
//!
//! A montagem veio do teste do motor (`crates/centelha-engine/tests/derived_terms.rs`),
//! que a compara com a frase da fonte em cada ficha da referência; o teste do motor fica com a cópia
//! dele (o motor não depende do site), e `tests/derived_calc.rs` confere esta com a
//! mesma referência.

use std::fmt::Write as _;

use centelha_data::craft::CraftInterval;
use centelha_engine::fall::Damage;
use centelha_engine::js::number_to_string as num;
use centelha_engine::sheet::{
    Courtship, CraftReach, CraftRow, CraftWay, DerivedTerms, SheetFall, SparkTerm, craft_time,
    one_decimal,
};

/// Quantas linhas, do começo, ficam à vista com os Derivados contraídos: as
/// outras levam `derv-extra`.
pub const ALWAYS_SHOWN: usize = 6;

/// O `truthy` do JavaScript para um número.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `cNa`: `Centelha {bonus} (2×mín({spark}, {skill}))`.
fn spark(term: &SparkTerm) -> String {
    format!(
        "Centelha {} (2×mín({}, {}))",
        num(term.bonus),
        num(term.spark),
        num(term.skill)
    )
}

fn armor_note(penalty: f64) -> String {
    if truthy(penalty) {
        format!(" − {} (Armadura)", num(penalty))
    } else {
        String::new()
    }
}

/// Uma linha: o rótulo, o valor que ela mostra e a frase do balão.
pub type Row = (&'static str, String, String);

/// As 16 linhas do `renderDerived`, na ordem: o rótulo, o valor que a linha mostra e a
/// frase do balão (`data-calc`), montados só dos termos.
#[must_use]
pub fn derived_rows(terms: &DerivedTerms) -> Vec<Row> {
    let mut rows = defense_rows(terms);
    rows.extend(pool_rows(terms));
    rows.extend(movement_rows(terms));
    rows
}

/// Pontos de Vida, as quatro Defesas e a Absorção.
fn defense_rows(terms: &DerivedTerms) -> Vec<Row> {
    let hp = &terms.hit_points;
    let vitality = if hp.vitality {
        format!(" + Vigor {} (Vitalidade)", num(hp.stamina))
    } else {
        String::new()
    };
    let dodge = &terms.dodge;
    let shield = if truthy(dodge.shield_penalty) {
        format!(" − {} (Escudo)", num(dodge.shield_penalty))
    } else {
        String::new()
    };
    let block = &terms.block;
    let hands = block.hands.iter().fold(String::new(), |mut out, hand| {
        let _ = write!(
            out,
            " {} {} ({})",
            if hand.defense >= 0.0 { '+' } else { '−' },
            num(hand.defense.abs()),
            // sem nome (ou com o nome vazio), a fonte escreve "a peça da mão" (`nomeMao`)
            hand.display_name
        );
        out
    });
    let social = &terms.social_defense;
    let mental = &terms.mental_defense;
    vec![
        (
            "Pontos de Vida",
            num(hp.total),
            format!(
                "{} + Vigor {}×{}{vitality} = {}",
                num(hp.base),
                num(hp.stamina),
                num(hp.stamina_mult),
                num(hp.total)
            ),
        ),
        (
            "Defesa (Esquiva)",
            num(dodge.total),
            format!(
                "(Destreza {} + Esquiva {})×2 + {}{}{shield} = {}",
                num(dodge.dexterity),
                num(dodge.dodge_skill),
                spark(&dodge.spark),
                armor_note(dodge.armor_penalty),
                num(dodge.total)
            ),
        ),
        (
            "Defesa (Bloqueio)",
            num(block.total),
            format!(
                "(Destreza {} + Bloqueio {})×2 + {}{hands}{} = {}",
                num(block.dexterity),
                num(block.block_skill),
                spark(&block.spark),
                armor_note(block.armor_penalty),
                num(block.total)
            ),
        ),
        (
            "Defesa Social",
            num(social.total),
            format!(
                "(Compostura {} + Sociabilidade {})×2 + {} = {}",
                num(social.composure),
                num(social.socializing),
                spark(&social.spark),
                num(social.total)
            ),
        ),
        (
            "Defesa Mental",
            num(mental.total),
            format!(
                "Raciocínio {} + Integridade {} + Vontade {} + {} = {}",
                num(mental.wits),
                num(mental.integrity),
                num(mental.willpower),
                spark(&mental.spark),
                num(mental.total)
            ),
        ),
        soak_row(terms),
    ]
}

/// A Absorção: o valor tem os três números (e o Nível de Perfuração).
fn soak_row(terms: &DerivedTerms) -> Row {
    let soak = &terms.soak;
    let level = if truthy(soak.pierce_level) {
        format!(" · Nível {}", num(soak.pierce_level))
    } else {
        String::new()
    };
    let impact_armor = if truthy(soak.armor_impact) {
        format!(" + {} (armadura)", num(soak.armor_impact))
    } else {
        String::new()
    };
    let other_armor = if truthy(soak.armor_cut) || truthy(soak.armor_pierce) {
        " + armadura"
    } else {
        ""
    };
    let resist = if truthy(soak.pierce_level) {
        format!(" · Resist. Perfuração Nível {}", num(soak.pierce_level))
    } else {
        String::new()
    };
    (
        "Absorção Imp/Cor/Perf",
        format!(
            "{} / {} / {}{level}",
            num(soak.impact),
            num(soak.cut),
            num(soak.pierce)
        ),
        format!(
            "Impacto {} = Vigor {} + Centelha {}{impact_armor} · Corte {} e Perfuração {} = Centelha {}{other_armor}{resist}",
            num(soak.impact),
            num(soak.stamina),
            num(soak.spark),
            num(soak.cut),
            num(soak.pierce),
            num(soak.spark)
        ),
    )
}

/// Energia, Mana e Iniciativa.
fn pool_rows(terms: &DerivedTerms) -> Vec<Row> {
    let energy = &terms.energy;
    vec![
        (
            "Energia",
            num(energy.total),
            format!(
                "(Vigor {} + Compostura {} + Raciocínio {} + Vontade {})÷2 + Centelha {}×2 = {}",
                num(energy.stamina),
                num(energy.composure),
                num(energy.wits),
                num(energy.willpower),
                num(energy.spark),
                num(energy.total)
            ),
        ),
        (
            "Mana",
            num(terms.mana.total),
            format!(
                "Centelha {}×2 + Vontade {} = {}",
                num(terms.mana.spark),
                num(terms.mana.willpower),
                num(terms.mana.total)
            ),
        ),
        (
            "Iniciativa",
            terms.initiative.text.clone(),
            format!(
                "1d6 + Raciocínio {} + Prontidão {}",
                num(terms.initiative.wits),
                num(terms.initiative.alertness)
            ),
        ),
    ]
}

/// O deslocamento, as velocidades e os saltos.
fn movement_rows(terms: &DerivedTerms) -> Vec<Row> {
    let mv = &terms.movement;
    let note = if mv.fraction.to_bits() == 1.0f64.to_bits() {
        ""
    } else {
        " × ⅔ · baixa estatura"
    };
    let half = if truthy(mv.half_penalty) {
        format!(" − ½ penalidade ({})", num(mv.half_penalty))
    } else {
        String::new()
    };
    let swim_armor = if truthy(mv.half_penalty) {
        format!(" − 40% por ponto de penalidade ({})", num(mv.half_penalty))
    } else {
        String::new()
    };
    let (battle, dash, run, swim) = (&mv.battle, &mv.dash, &mv.run, &mv.swim);
    let (vertical, standing, running) = (&mv.vertical_jump, &mv.standing_jump, &mv.running_jump);
    vec![
        (
            "Desloc. de Batalha",
            format!("{} m/Tick", num(battle.result)),
            format!(
                "2 + (Destreza {} + Atletismo {}) ÷ 4{note}{half} = {} m por Tick · o PRIMEIRO Tick é grátis durante outra ação (atacar, conjurar); daí em diante custa 1 Tick por Tick de movimento. Como o Tick é ~1 segundo, o número também é a sua velocidade em m/s: andar são 1,5 e correr passa de 5",
                num(battle.dexterity),
                num(battle.athletics),
                num(battle.result)
            ),
        ),
        (
            "Vel. de Arranque",
            format!("{} m/s", num(dash.result)),
            format!(
                "2 + Força {} ÷ 4 + Atletismo {} ÷ 4 + Destreza {} ÷ 2 · Ticks 1–3{note}{half}",
                num(dash.strength),
                num(dash.athletics),
                num(dash.dexterity)
            ),
        ),
        (
            "Vel. de Corrida",
            format!("{} m/s", num(run.result)),
            format!(
                "4 + Destreza {} × ¾ + Atletismo {} ÷ 2 · Tick 4+{note}{half}",
                num(run.dexterity),
                num(run.athletics)
            ),
        ),
        (
            "Vel. de Natação",
            format!("{} m/s", one_decimal(swim.result)),
            format!(
                "0,5 + Vigor {} × 0,15 + (Atletismo {} + Natação {}) ÷ 12{note}{swim_armor} · água calma, sem rolar; água brava continua teste (cap. Corpo e Movimento)",
                num(swim.stamina),
                num(swim.athletics),
                num(swim.swimming)
            ),
        ),
        (
            "Salto Vertical",
            format!("{} cm", num(vertical.result)),
            format!(
                "Força {}×20 + Atletismo {}×10 + Destreza {}×4 + Centelha {}×50{note}",
                num(vertical.strength),
                num(vertical.athletics),
                num(vertical.dexterity),
                num(vertical.spark)
            ),
        ),
        (
            "Salto Horiz. Parado",
            format!("{} m", num(standing.result)),
            format!(
                "(Força {} + Atletismo {} + Centelha {}) ÷ 2{note}{half}",
                num(standing.strength),
                num(standing.athletics),
                num(standing.spark)
            ),
        ),
        (
            "Salto Horiz. Correndo",
            format!("{} m", num(running.result)),
            format!(
                "Vel. de Corrida + Atletismo {} ÷ 2 + Centelha {}{note}{half}",
                num(running.athletics),
                num(running.spark)
            ),
        ),
    ]
}

/// A linha do cortejo, no molde das dos Derivados (o site atual não a tem).
#[must_use]
pub fn courtship_row(c: &Courtship) -> Row {
    (
        "Intervalo do cortejo",
        format!("{} dias", num(c.days)),
        format!(
            "{} dias × {} (longevidade da Raça) = {}",
            num(c.base_days),
            one_decimal(c.multiplier),
            num(c.days)
        ),
    )
}

/// O teste do Aterrissar: o que se rola (`4d6 + 10`) e a frase da conta.
#[must_use]
pub fn landing_text(f: &SheetFall) -> (String, String) {
    let r = &f.roll;
    let flat = r.flat();
    let sign = if flat < 0.0 { '−' } else { '+' };
    let dice = if truthy(flat) {
        format!("{}d6 {sign} {}", num(r.pool.dice), num(flat.abs()))
    } else {
        format!("{}d6", num(r.pool.dice))
    };
    let odd = if truthy(r.pool.bonus) {
        " + 2 (soma ímpar)"
    } else {
        ""
    };
    let (top, low) = if r.gymnastics > r.athletics {
        ("Ginástica", "Atletismo")
    } else {
        ("Atletismo", "Ginástica")
    };
    let lower = if truthy(r.lower_skill) {
        format!(" + {low} {}", num(r.lower_skill))
    } else {
        String::new()
    };
    let spark = if truthy(r.spark) {
        format!(" + Centelha {}", num(r.spark))
    } else {
        String::new()
    };
    let shield = if truthy(r.shield_penalty) {
        format!(" − {} (Escudo)", num(r.shield_penalty))
    } else {
        String::new()
    };
    let calc = format!(
        "({} {} + {top} {})÷2 = {}d6{odd}{lower}{spark}{}{shield}",
        if r.stamina_leads { "Vigor" } else { "Destreza" },
        num(r.attribute),
        num(r.athletics.max(r.gymnastics)),
        num(r.pool.dice),
        armor_note(r.armor_penalty)
    );
    (dice, calc)
}

fn damage_text(d: Damage) -> String {
    if d.dice > 0 {
        format!("{}d6", d.dice)
    } else {
        d.flat.to_string()
    }
}

/// O corpo do bloco "Queda" da ficha: o teste, a escada curta e o que a Centelha tira.
#[must_use]
pub fn fall_html(f: &SheetFall) -> String {
    let (dice, calc) = landing_text(f);
    let mut out = format!(
        "<div class=\"derv\"><span class=\"dl\">Aterrissar</span><span class=\"dv\" data-calc=\"{calc}\">{dice}</span></div><table><thead><tr><th>Altura</th><th>Dificuldade</th><th>Dano</th></tr></thead><tbody>"
    );
    for r in &f.rows {
        let _ = write!(
            out,
            "<tr><td>{} m</td><td>{}</td><td>{}</td></tr>",
            r.height_cm / 100,
            r.difficulty,
            damage_text(r.damage)
        );
    }
    out.push_str("</tbody></table><p class=\"muted\">Alcançou a Dificuldade: de pé, e cada 6 acima tira 1d6. Ficou abaixo: o dano inteiro e Caído.");
    if f.absorbed > 0 {
        let _ = write!(out, " A Centelha tira {} do dano.", f.absorbed);
    }
    out.push_str("</p>");
    out
}

/// O tempo de um lote, como o capítulo o escreve: `1,5 dia`, `9 semanas`, `menos de 1 h`.
fn craft_time_text(intervals: f64, interval: CraftInterval) -> String {
    let (one, many) = match interval {
        CraftInterval::Hour => ("h", "h"),
        CraftInterval::Day => ("dia", "dias"),
        CraftInterval::Week => ("semana", "semanas"),
        CraftInterval::Season => ("estação", "estações"),
    };
    craft_time(intervals, interval).map_or_else(
        || format!("menos de 1 {one}"),
        |n| format!("{} {}", one_decimal(n), if n < 2.0 { one } else { many }),
    )
}

/// As peças do ofício: a tabela do que o personagem faz e a lista do que ainda não alcança (vazia, sem nada fora). Sem peça nenhuma, as duas vazias.
#[must_use]
pub fn craft_html(rows: &[CraftRow]) -> (String, String) {
    let (mut done, mut out) = (String::new(), String::new());
    for r in rows {
        let (name, dif, avg) = (&r.name, num(r.difficulty), num(r.average));
        let _ = match r.reach {
            CraftReach::Done { intervals } => write!(
                done,
                "<tr><td>{name}</td><td>{}</td><td>{dif}</td><td>{avg}</td><td>{}</td></tr>",
                match r.way {
                    CraftWay::Craft => num(r.craft_requirement),
                    CraftWay::General => format!("{} (Gerais)", num(r.general_requirement)),
                },
                craft_time_text(intervals, r.interval)
            ),
            CraftReach::Requirement => write!(
                out,
                "<li>{name}: pede {} no ofício ou Ofícios Gerais {}</li>",
                num(r.craft_requirement),
                num(r.general_requirement)
            ),
            CraftReach::Difficulty => write!(
                out,
                "<li>{name}: a média {avg} não passa da Dificuldade {dif}</li>"
            ),
        };
    }
    let done = if rows.is_empty() {
        String::new()
    } else if done.is_empty() {
        "<p class=\"muted\">Nenhuma peça ao alcance com estas escolhas.</p>".to_owned()
    } else {
        format!(
            "<table><thead><tr><th>Peça</th><th>Req.</th><th>Dif.</th><th>Média</th><th>Tempo</th></tr></thead><tbody>{done}</tbody></table>"
        )
    };
    (done, out)
}
