//! A caixa da Vida em `personagem/` (ADR 0021, item 8): lê as três marcas de dano, diz a Vida que resta e o estado, e grava
//! cada golpe e cada cura. As contas são do motor (`centelha_grid::wounds`); a máxima e a Centelha são as da ficha aberta,
//! que a ilha escreve na caixa ([`MAX_ATTR`], [`SPARK_ATTR`]). A ficha não muda.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use centelha_grid::wounds::{Harm, WoundError, WoundState, Wounds, half};
use centelha_supabase::{HarmApi, HarmRow, Remote};

use crate::{UNREACHABLE_TEXT, login_url};

/// O `id` da caixa.
pub const BOX_ID: &str = "dano-ficha";
/// A Vida máxima da ficha aberta.
pub const MAX_ATTR: &str = "data-maxima";
/// Presente se o personagem tem Centelha: a metade da máxima sobe com ela.
pub const SPARK_ATTR: &str = "data-centelha";
/// A ilha avisa na caixa que a máxima ou a Centelha mudou.
pub const VITALS_EVENT: &str = "centelha:vida";

/// O que passa do que uma marca guarda.
pub const TOO_MUCH_TEXT: &str = "É dano demais para uma marca só. Nada mudou.";

/// Um clique na caixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Hurt(Harm),
    /// O não letal, e depois o letal.
    Heal,
    HealAggravated,
}

impl Gesture {
    /// O `data-gesto` do botão.
    #[must_use]
    pub fn from_button(name: &str) -> Option<Self> {
        Some(match name {
            "nao_letal" => Self::Hurt(Harm::Nonlethal),
            "letal" => Self::Hurt(Harm::Lethal),
            "agravado" => Self::Hurt(Harm::Aggravated),
            "curar" => Self::Heal,
            "curar_agravado" => Self::HealAggravated,
            _ => return None,
        })
    }

    fn on(self, wounds: Wounds, points: i32) -> Result<Wounds, WoundError> {
        match self {
            Self::Hurt(harm) => wounds.hurt(harm, points),
            Self::Heal => wounds.heal(points),
            Self::HealAggravated => wounds.heal_aggravated(points),
        }
    }
}

/// O que a ficha aberta diz da Vida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vitals {
    pub max: i32,
    pub has_spark: bool,
}

/// O que a caixa mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// "18 de 30".
    pub left: String,
    pub state: &'static str,
    /// "Não letal 10 · Letal 2 · Agravado 0".
    pub marks: String,
    pub limit: String,
}

/// Os nomes do livro, conferidos com o `regras.json` em `tests/dano.rs`.
#[must_use]
pub fn state_name(state: WoundState) -> &'static str {
    match state {
        WoundState::Healthy => "Saudável",
        WoundState::Hurt => "Machucado",
        WoundState::Severe => "Grave",
        WoundState::Critical => "Crítico",
        WoundState::Unconscious => "Desacordado",
        WoundState::Incapacitated => "Incapacitado",
    }
}

fn signed(n: i32) -> String {
    let sign = if n < 0 { "−" } else { "" };
    format!("{sign}{}", n.abs())
}

/// As frases da caixa.
#[must_use]
pub fn told(wounds: Wounds, has_spark: bool) -> Told {
    let half = half(wounds.max(), has_spark);
    let line = signed(wounds.death_line(half));
    Told {
        left: format!("{} de {}", signed(wounds.hp()), wounds.max()),
        state: state_name(wounds.state()),
        marks: format!(
            "Não letal {} · Letal {} · Agravado {}",
            wounds.mark(Harm::Nonlethal),
            wounds.mark(Harm::Lethal),
            wounds.mark(Harm::Aggravated)
        ),
        limit: if wounds.is_past_death(half) {
            format!("A Vida chegou ao limite da morte, {line}.")
        } else {
            format!("Limite da morte: {line}.")
        },
    }
}

/// O que a caixa pede à página.
pub trait HarmPage {
    /// `None` enquanto a ficha não disse, ou se a máxima não serve à conta.
    fn vitals(&self) -> Option<Vitals>;
    /// Escreve e mostra a caixa. `None` a esconde.
    fn tell(&self, told: Option<&Told>);
    fn error(&self, text: &str);
    fn replace(&self, url: &str);
    fn here(&self) -> String;
}

/// A caixa aberta.
#[derive(Debug)]
pub struct Tracker {
    id: String,
    /// O que o banco tinha na última resposta.
    stored: Cell<HarmRow>,
    waiting: RefCell<VecDeque<(Gesture, i32)>>,
    saving: Cell<bool>,
}

fn wounds(max: i32, m: HarmRow) -> Result<Wounds, WoundError> {
    Wounds::new(max, m.nonlethal, m.lethal, m.aggravated)
}

/// Escreve de novo com o que a ficha diz agora: a máxima pode mudar enquanto se edita.
pub fn refresh(page: &impl HarmPage, tracker: &Tracker) {
    let told = page.vitals().and_then(|v| {
        let w = wounds(v.max, tracker.stored.get()).ok()?;
        Some(told(w, v.has_spark))
    });
    page.tell(told.as_ref());
}

/// Lê as marcas e mostra a caixa. `allowed` é o dono ou o Mestre da mesa: para os outros nada se pede e nada aparece, porque
/// a leitura vazia do colega é igual à de quem está inteiro. `None` também se não deu para ler (o banco sem a tabela).
pub async fn open(
    page: &impl HarmPage,
    api: &impl HarmApi,
    id: &str,
    allowed: bool,
) -> Option<Tracker> {
    if !allowed {
        return None;
    }
    let Remote::Ready(Ok(stored)) = api.read_harm(id).await else {
        return None;
    };
    let tracker = Tracker {
        id: id.to_owned(),
        stored: Cell::new(stored),
        waiting: RefCell::new(VecDeque::new()),
        saving: Cell::new(false),
    };
    refresh(page, &tracker);
    Some(tracker)
}

/// Por que um clique não entrou.
enum Stop {
    Say(String),
    Login,
}

fn answer(r: Remote<Result<HarmRow, String>>) -> Result<HarmRow, Stop> {
    match r {
        Remote::Ready(Ok(marks)) => Ok(marks),
        Remote::Ready(Err(text)) => Err(Stop::Say(text)),
        Remote::Unreachable => Err(Stop::Say(UNREACHABLE_TEXT.to_owned())),
        Remote::NoSession => Err(Stop::Login),
    }
}

/// Um clique. A gravação troca as três marcas, e o dono e o Mestre podem estar com a mesma ficha aberta: por isso ele lê o que
/// o banco tem agora e soma em cima.
async fn one(
    page: &impl HarmPage,
    api: &impl HarmApi,
    tracker: &Tracker,
    (gesture, points): (Gesture, i32),
) -> Result<(), Stop> {
    let now = answer(api.read_harm(&tracker.id).await)?;
    tracker.stored.set(now);
    let Some(v) = page.vitals() else {
        return Ok(());
    };
    let next = wounds(v.max, now)
        .and_then(|w| gesture.on(w, points))
        .map_err(|_| Stop::Say(TOO_MUCH_TEXT.to_owned()))?;
    let next = HarmRow {
        nonlethal: next.mark(Harm::Nonlethal),
        lethal: next.mark(Harm::Lethal),
        aggravated: next.mark(Harm::Aggravated),
    };
    if next != now {
        let kept = answer(api.save_harm(&tracker.id, next).await)?;
        tracker.stored.set(kept);
    }
    Ok(())
}

/// Faz o clique. Um por vez, na ordem: os que chegam durante uma gravação esperam, e nenhum se perde. O que falha larga os que
/// esperavam, porque quem clicou precisa ver onde parou.
pub async fn act(
    page: &impl HarmPage,
    api: &impl HarmApi,
    base: &str,
    tracker: &Tracker,
    gesture: Gesture,
    points: i32,
) {
    tracker.waiting.borrow_mut().push_back((gesture, points));
    if tracker.saving.replace(true) {
        return;
    }
    loop {
        let next = tracker.waiting.borrow_mut().pop_front();
        let Some(next) = next else {
            break;
        };
        let done = one(page, api, tracker, next).await;
        refresh(page, tracker);
        if let Err(stop) = done {
            tracker.waiting.borrow_mut().clear();
            match stop {
                Stop::Say(text) => page.error(&text),
                Stop::Login => page.replace(&login_url(base, &page.here())),
            }
        }
    }
    tracker.saving.set(false);
}
