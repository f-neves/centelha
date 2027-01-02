//! As frases do registro e das prévias do Mestre: o que cada evento fez, com o nome que ele deu às peças. Sem coordenada,
//! sem o número do muro (a porta fica destacada no mapa) e sem o do evento. As frases não dependem do gênero do nome.
//!
//! Aqui elas saem como no meio da frase ("a peça 3 virou", "Lobo virou"); quem as põe no começo passa pelo `capital`.

use centelha_grid::board::objects::Kept;
use centelha_grid::board::{
    Bump, DoorBlow, Event, EventKind, Going, HpGesture, Intent, Owner, Refusal, Through,
};
use centelha_grid::clock::{ActionKind, ClockEvent, MoveRefusal};
use centelha_grid::door::Condition;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::wounds::{Harm, WoundState, Wounds};

use super::{Table, comma};
use crate::breach::weapon_name;
use crate::combat::{capital, held_line, listed, on_blow, shown_name, strike_line};
use crate::menu::opening_noun;
use crate::orders::order_words;

/// Até quantas peças uma linha diz uma a uma.
const NAMED: usize = 12;
/// Até quantas a linha do Tick fechado diz.
const WALKED_NAMED: usize = 4;

impl Table {
    /// O nome da peça nas frases: o que só o Mestre vê, o que os jogadores veem, ou o do jogador dono dela. Vazio sem nenhum.
    fn short_name(&self, id: u32) -> String {
        let own = self.own(id).or_else(|| self.gone(id));
        let own = own.map(|p| shown_name(&p.name)).unwrap_or_default();
        if !own.is_empty() {
            return own;
        }
        let seen = shown_name(self.people().name(id));
        if !seen.is_empty() {
            return seen;
        }
        // a peça que já saiu do mapa: o dono é o de quando ela entrou
        let placed = || {
            self.log().iter().rev().find_map(|e| match &e.kind {
                EventKind::Placed { piece, body, .. } if *piece == id => Some(body.owner),
                _ => None,
            })
        };
        match self.piece(id).map(|p| p.owner).or_else(placed) {
            Some(Owner::Player(n)) => shown_name(self.people().player(n).unwrap_or_default()),
            _ => String::new(),
        }
    }

    /// O nome que fica em cima da peça, sem o número das de nome igual.
    pub(super) fn tag(&self, id: u32) -> String {
        let name = crate::combat::short_name(&self.short_name(id));
        if name.is_empty() {
            format!("Peça {id}")
        } else {
            name
        }
    }

    /// A peça e se ela tem nome: "Lobo", ou "peça 3". Com outra do mesmo nome no mapa, vai também o número.
    fn named(&self, id: u32) -> (String, bool) {
        let name = self.short_name(id);
        if name.is_empty() {
            return (format!("peça {id}"), false);
        }
        let twin = |&n: &u32| n != id && self.short_name(n) == name;
        if self.ids().iter().any(twin) {
            return (format!("{name} (peça {id})"), true);
        }
        (name, true)
    }

    fn with_article(&self, id: u32, article: &str, bare: &str) -> String {
        match self.named(id) {
            (t, true) => format!("{bare}{t}"),
            (t, false) => format!("{article} {t}"),
        }
    }

    /// "Lobo", ou "a peça 3".
    pub fn who(&self, id: u32) -> String {
        self.with_article(id, "a", "")
    }

    /// "de Lobo", ou "da peça 3".
    pub fn of(&self, id: u32) -> String {
        self.with_article(id, "da", "de ")
    }

    /// "em Lobo", ou "na peça 3".
    pub(super) fn on(&self, id: u32) -> String {
        self.with_article(id, "na", "em ")
    }

    /// "a peça 1, Corvo e Lobo".
    pub(super) fn all(&self, ids: &[u32]) -> String {
        listed(&ids.iter().map(|&id| self.who(id)).collect::<Vec<_>>())
    }

    /// A régua do Mestre: o que o motor responderia ao gesto (o `validate`), em texto, e se passa.
    pub fn preview_text(&self, r: &Result<Vec<Event>, Refusal>) -> (String, bool) {
        let events = match r {
            Err(why) => return (capital(&why.to_string()), false),
            Ok(events) => events,
        };
        let one = |(i, e): (usize, &Event)| match &e.kind {
            EventKind::Moved { cost, .. } => format!("Anda {} m de passo", walked(*cost)),
            // a ordem que não é o primeiro evento é a de quem perdeu o alvo de vista
            EventKind::Ordered { piece, .. } if i > 0 => {
                format!(
                    "{} perde o alvo de vista e vai até a marca.",
                    capital(&self.who(*piece))
                )
            }
            EventKind::Ordered { .. } => "Clique para dar a ordem".to_owned(),
            other => capital(&self.event_line(other)),
        };
        let text: Vec<String> = events.iter().enumerate().map(one).collect();
        (text.join(" "), true)
    }

    /// O que o evento fez.
    pub fn event_line(&self, k: &EventKind) -> String {
        match k {
            EventKind::Placed { piece, .. } => format!("{} entrou no mapa.", self.who(*piece)),
            EventKind::Removed { piece } => format!("{} saiu do mapa.", self.who(*piece)),
            EventKind::Moved { piece, cost, .. } => {
                format!("{} andou ({} m de passo).", self.who(*piece), walked(*cost))
            }
            EventKind::Repositioned { piece, .. } => {
                format!("{} mudou de lugar.", self.who(*piece))
            }
            EventKind::Faced { piece, .. } => format!("{} virou.", self.who(*piece)),
            EventKind::Clock(e) => self.clock_line(e),
            EventKind::Door {
                wall,
                state,
                revealed,
                told,
            } => {
                let what = opening_noun(self.map(), *wall);
                if *told == Some(true) {
                    // só a tentativa a deixa como estava
                    format!("{what} trancada: não abriu, e o grupo sabe que ela está trancada.")
                } else {
                    door_line(what, *state, *revealed)
                }
            }
            EventKind::DoorStruck {
                piece,
                wall,
                blow,
                revealed,
                hurt,
                ..
            } => {
                let what = opening_noun(self.map(), *wall);
                let shown = shown_words(*revealed);
                let left = match hurt {
                    None => "não a feriu".to_owned(),
                    Some(h) if h.left == 0 => "ela se quebrou e ficou aberta".to_owned(),
                    Some(h) => format!("Vida {} de {}", h.left, h.max),
                };
                let who = self.who(*piece);
                format!(
                    "{who} golpeou a {what} com {}: {left}{shown}.",
                    blow_words(*blow)
                )
            }
            EventKind::ObjectStruck {
                piece,
                id,
                blow,
                hurt,
            } => {
                let object = self.board().objects().standing(self.map());
                let object = object.into_iter().find(|s| s.id == *id);
                let what = object.map_or("objeto", |s| crate::things::kind_name(s.object.kind));
                let left = match hurt {
                    None => "sem estrago".to_owned(),
                    Some(h) if h.left == 0 => "em pedaços".to_owned(),
                    Some(h) => format!("Vida {} de {}", h.left, h.max),
                };
                let (who, what) = (self.who(*piece), what.to_lowercase());
                format!("{who} golpeou {what} com {}: {left}.", blow_words(*blow))
            }
            EventKind::Downed { piece } => format!("{} caiu.", self.who(*piece)),
            EventKind::HpSet {
                piece,
                gesture,
                hp,
                fell,
            } => {
                let state = hp.filter(|_| *fell).map(Wounds::state);
                let fell = match state {
                    None => "",
                    Some(WoundState::Incapacitated) => " Incapacitado, caiu.",
                    Some(_) => " Desacordado, caiu.",
                };
                format!("{}: {}.{fell}", self.who(*piece), hp_words(*gesture, *hp))
            }
            EventKind::StaysUpSet {
                piece,
                on,
                fell,
                up,
            } => {
                let does = match (on, up.is_some(), fell) {
                    (true, true, _) => "não desmaia mais, e ficou de pé",
                    (true, false, _) => "não desmaia mais",
                    (false, _, true) => "volta a desmaiar em 0, e caiu",
                    (false, _, false) => "volta a desmaiar em 0",
                };
                format!("{} {does}.", self.who(*piece))
            }
            EventKind::FoesShown { on: true } => "O grupo vê agora a Vida dos inimigos.".to_owned(),
            EventKind::FoesShown { on: false } => {
                "O grupo não vê mais a Vida dos inimigos.".to_owned()
            }
            EventKind::ConditionSet { piece, id, shown } => {
                let does = match shown {
                    Some(true) => "tem agora a condição",
                    Some(false) => "tem agora, sem o grupo ver, a condição",
                    None => "não tem mais a condição",
                };
                let name = crate::life::condition_name(id).to_lowercase();
                format!("{} {does} {name}.", self.who(*piece))
            }
            EventKind::Stood { piece, to } => {
                let place = to.map_or("", |_| ", no lugar livre mais perto");
                format!("{} se levantou{place}.", self.who(*piece))
            }
            EventKind::DoorAdjusted {
                wall,
                revealed,
                now,
                ..
            } => adjusted_line(opening_noun(self.map(), *wall), now, *revealed),
            EventKind::ObjectSet { id, now } => object_line(self.map(), *id, now.as_ref()),
            EventKind::Entered { entries } => {
                let list: Vec<String> = entries
                    .iter()
                    .map(|e| format!("{} no Tick {}", self.who(e.piece), e.entry.tick))
                    .collect();
                format!("na luta: {}.", list.join(", "))
            }
            EventKind::Ordered { piece, order } => {
                let who = self.who(*piece);
                match order_words(order, self.map(), &|id| self.who(id), &|id| self.of(id)) {
                    Some(does) => format!("{who} {does}."),
                    None => format!("{who} parou: não tem mais ordem."),
                }
            }
            EventKind::TickClosed {
                tick,
                positions,
                refused,
                ..
            } => self.tick_line(*tick, positions.iter().map(|p| p.0), refused, &[]),
            EventKind::Completed { piece, drops, .. } => {
                let mut t = format!("{} completou já o que fazia", self.who(*piece));
                for (_, d) in drops {
                    t.push_str(&format!(", com uma queda de {} cm", d.height));
                }
                t.push('.');
                t
            }
            EventKind::PieceBack {
                piece,
                seq,
                redo,
                state,
                ..
            } => {
                let did = if *redo { "refeito" } else { "desfeito" };
                let mut t = self.only_on(*piece, did, *seq);
                if state.is_none() && !redo {
                    t.push_str(&format!(" {} saiu do mapa.", capital(&self.who(*piece))));
                }
                t
            }
            EventKind::Reverted { seq } => format!("{}.", self.turned("Desfeito", *seq)),
            EventKind::Restored { seq } => format!("{}.", self.turned("Refeito", *seq)),
            EventKind::Hidden { piece, mark } => {
                let with = if *mark { "com a marca" } else { "sem marca" };
                format!("{} se escondeu, {with}.", self.who(*piece))
            }
            EventKind::Shown { piece } => format!("{} deixou de se esconder.", self.who(*piece)),
            EventKind::Allied {
                piece,
                shows_intents,
            } => {
                let with = if *shows_intents {
                    "com as intenções à vista dele"
                } else {
                    "sem as intenções"
                };
                format!("{} se aliou ao grupo, {with}.", self.who(*piece))
            }
            EventKind::Unallied { piece } => {
                format!("{} deixou a aliança com o grupo.", self.who(*piece))
            }
            EventKind::Bumped { piece, into, .. } => {
                let into = match into {
                    Bump::Piece(other) => self.on(*other),
                    Bump::Wall(_) => "na porta".to_owned(),
                    Bump::Object(_) => "num objeto".to_owned(),
                };
                format!("{} esbarrou {into} e parou.", self.who(*piece))
            }
            EventKind::Fell { falls } => {
                let each: Vec<String> = falls.iter().map(|f| self.fell(f)).collect();
                each.join(" ")
            }
            EventKind::BumpsOmitted { count } => {
                format!("esbarrões deste Tick fora da lista: {count}.")
            }
        }
    }

    /// O desfazer e o refazer de uma peça só: "só em Lobo, desfeito o Tick 2."
    pub(super) fn only_on(&self, piece: u32, did: &str, seq: u64) -> String {
        format!("só {}, {}.", self.on(piece), self.turned(did, seq))
    }

    /// O Tick fechado: só quem saiu do lugar está em `moved`, e quem tinha ordem e não andou não aparece. `struck` são as
    /// peças que estavam no Golpe.
    pub(super) fn tick_line(
        &self,
        tick: u32,
        moved: impl Iterator<Item = u32>,
        refused: &[(u32, MoveRefusal)],
        struck: &[u32],
    ) -> String {
        let mut t = format!("Tick {tick} fechado");
        match struck {
            [] => {}
            [one] => t.push_str(&format!(", com o golpe {}", self.of(*one))),
            all => t.push_str(&format!(", com os golpes {}", self.of_all(all))),
        }
        let moved: Vec<u32> = moved.collect();
        t.push_str(&match &moved[..] {
            [] => ": nenhuma peça andou".to_owned(),
            [one] => format!(": {} andou", self.who(*one)),
            all if all.len() <= WALKED_NAMED => format!(": {} andaram", self.all(all)),
            all => format!(": {} peças andaram", all.len()),
        });
        match refused {
            [] => {}
            [(id, why)] => t.push_str(&format!("; a ordem {} foi recusada: {why}", self.of(*id))),
            all if all.len() <= WALKED_NAMED => {
                let each = all.iter();
                let each: Vec<String> = each
                    .map(|(id, why)| format!("{} ({why})", self.of(*id)))
                    .collect();
                t.push_str(&format!("; foram recusadas as ordens {}", listed(&each)));
            }
            all => t.push_str(&format!("; {} ordens foram recusadas", all.len())),
        }
        t.push('.');
        t
    }

    fn of_all(&self, ids: &[u32]) -> String {
        listed(&ids.iter().map(|&id| self.of(id)).collect::<Vec<_>>())
    }

    /// As linhas do registro depois da do Tick fechado: as ordens que seguem no Tick seguinte, e quem perdeu o alvo de
    /// vista. Sem ordem que siga, nenhuma. Do completar e da peça que volta, só quem perdeu o alvo.
    pub fn going_lines(&self, k: &EventKind) -> Vec<String> {
        self.going_but(k, &[])
    }

    /// As [`Table::going_lines`], sem dizer que as peças `quiet` seguem com a ordem.
    pub(super) fn going_but(&self, k: &EventKind, quiet: &[u32]) -> Vec<String> {
        let going = match k {
            EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => &more.going,
            EventKind::PieceBack { going, .. } => going,
            _ => return Vec::new(),
        };
        let mut lines = Vec::new();
        // no completar e na peça que volta, as outras ordens ficam como estavam, e só a que virou a ida à marca vem no evento
        let tick = matches!(k, EventKind::TickClosed { .. });
        let ids = going.iter().filter(|_| tick).map(|g| g.piece());
        let ids: Vec<u32> = ids.filter(|id| !quiet.contains(id)).collect();
        match &ids[..] {
            [] => {}
            [one] => lines.push(format!("Segue com a ordem: {}.", self.who(*one))),
            all if all.len() <= NAMED => {
                lines.push(format!("Seguem com a ordem: {}.", self.all(all)));
            }
            all => lines.push(format!("Seguem com a ordem: {} peças.", all.len())),
        }
        for g in going {
            if let Going::ToMark { piece, .. } = g {
                lines.push(format!(
                    "{} perdeu o alvo de vista e vai até onde ele estava.",
                    capital(&self.who(*piece))
                ));
            }
        }
        lines
    }

    /// As linhas do registro com o que as portas fizeram no Tick fechado: quem chegou a uma e começa a agir, as que
    /// mudaram, e quem passou, ou não, por uma janela.
    pub fn door_lines(&self, k: &EventKind) -> Vec<String> {
        let (EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. }) = k else {
            return Vec::new();
        };
        let users = more.users.iter().map(|&id| {
            let what = match self.board().clock().action(id).map(|a| a.kind) {
                Some(ActionKind::Door { wall, .. }) => opening_noun(self.map(), wall),
                _ => "porta",
            };
            format!(
                "{} chegou à {what}: a ação começa no Tick seguinte.",
                capital(&self.who(id))
            )
        });
        let doors = more.doors.iter();
        let doors = doors.map(|&(wall, state, revealed)| {
            capital(&door_line(opening_noun(self.map(), wall), state, revealed))
        });
        let windows = more.windows.iter().map(|&(id, _, how)| {
            let what = match how {
                Through::Passed => "passou pela janela",
                Through::Shut => "não passou: a janela estava fechada",
                Through::NoRoom => "não passou pela janela: não havia lugar",
            };
            format!("{} {what}.", capital(&self.who(id)))
        });
        let locks = more.locks.iter().map(|&(wall, locked, told)| {
            let state = if locked { "trancada" } else { "destrancada" };
            let group = match (locked, told) {
                (true, true) => ", e o grupo sabe",
                (true, false) => ", e o grupo não sabe",
                (false, true) => ", e o grupo ainda a tem por trancada",
                (false, false) => "",
            };
            capital(&format!(
                "{} {state}{group}.",
                opening_noun(self.map(), wall)
            ))
        });
        let risen = more.risen.iter().map(|&(id, up)| {
            let what = if up {
                "se levantou"
            } else {
                "não se levantou: não havia lugar"
            };
            format!("{} {what}.", capital(&self.who(id)))
        });
        users
            .chain(doors)
            .chain(locks)
            .chain(windows)
            .chain(risen)
            .collect()
    }

    /// Os avisos do Tick fechado, que só o Mestre recebe, com a peça de cada um para o destaque: o barulho de quem fechou a
    /// porta depressa, e a peça sobre a qual uma porta se fechou. O que vem depois, quem mestra decide.
    pub fn door_notices(&self, k: &EventKind) -> Vec<(String, u32)> {
        let (EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. }) = k else {
            return Vec::new();
        };
        let noise = more.noise.iter().map(|&(wall, id)| {
            let what = opening_noun(self.map(), wall);
            let text = format!(
                "Aviso: {} fechou a {what} depressa, com barulho. Os jogadores não recebem nada: decida quem ouviu.",
                self.who(id)
            );
            (text, id)
        });
        let in_gap = more.in_gap.iter().map(|&(wall, id)| {
            let what = opening_noun(self.map(), wall);
            let text = format!(
                "Aviso: a {what} se fechou com {} no vão. Os jogadores não recebem nada: decida o que acontece.",
                self.who(id)
            );
            (text, id)
        });
        let forced = more.forced.iter().map(|&(id, wall)| {
            let what = opening_noun(self.map(), wall);
            let text = format!(
                "Aviso: {} acabou de forçar a fechadura da {what}. Quem age rola: se ela cedeu, ajuste a {what}.",
                self.who(id)
            );
            (text, id)
        });
        noise.chain(in_gap).chain(forced).collect()
    }

    /// As portas que alguém quis fechar no evento `seq` (o Tick ou o completar) e ficaram abertas, com quem está no vão. O
    /// motor não o diz: sai do estado de antes e do de depois. E quem ia passar por uma janela e a achou fechada.
    pub fn held_lines(&self, seq: u64) -> Vec<String> {
        let Some((c, _)) = self.at(seq) else {
            return Vec::new();
        };
        let facts = self.tick_facts(c, seq);
        let doors = facts.held.iter();
        let doors = doors.map(|h| held_line(h, self.map(), &|id| self.who(id)));
        let shut_out = facts.shut_out.iter().map(|&id| {
            format!(
                "{} parou: a janela por onde ia passar está fechada.",
                capital(&self.who(id))
            )
        });
        doors.chain(shut_out).collect()
    }

    /// De quem é o golpe no Tick de agora, e o que rolar. Nada, se não é de ninguém.
    pub fn strike_line(&self) -> Option<String> {
        let line = strike_line(&on_blow(self.board()), &|id| self.of(id))?;
        Some(line + &self.rolls_now())
    }

    /// As portas de que a prévia do desfazer ou do refazer `intent` fala.
    pub fn doors_of(&self, intent: &Intent) -> Vec<usize> {
        let events = self.preview(intent).unwrap_or_default();
        let turned = events.iter().filter_map(|e| match e.kind {
            EventKind::Reverted { seq } | EventKind::Restored { seq } => Some(seq),
            EventKind::PieceBack { seq, .. } => Some(seq).filter(|&s| self.names_door(s)),
            _ => None,
        });
        let mut doors: Vec<usize> = turned.flat_map(|s| self.doors_told(s)).collect();
        doors.sort_unstable();
        doors.dedup();
        doors
    }

    /// As portas de que as linhas do evento `seq` falam: a tela as destaca. O desfazer e o refazer falam das do evento deles.
    pub fn doors_told(&self, seq: u64) -> Vec<usize> {
        let Some((c, e)) = self.at(seq) else {
            return Vec::new();
        };
        match &e.kind {
            EventKind::Door { wall, .. }
            | EventKind::DoorAdjusted { wall, .. }
            | EventKind::DoorStruck { wall, .. } => vec![*wall],
            EventKind::Bumped {
                into: Bump::Wall(wall),
                ..
            } => vec![*wall],
            EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
                let changed = more.doors.iter().map(|d| d.0);
                let changed = changed.chain(more.locks.iter().map(|l| l.0));
                let changed = changed.chain(more.forced.iter().map(|f| f.1));
                let facts = self.tick_facts(c, seq);
                let held = facts.held.iter().map(|h| h.wall);
                let mut doors: Vec<usize> = changed.chain(facts.reached).chain(held).collect();
                doors.sort_unstable();
                doors.dedup();
                doors
            }
            EventKind::Ordered {
                order: Order::Use { wall, .. },
                ..
            } => vec![*wall],
            EventKind::Clock(ClockEvent::Declare { action, .. }) => match action.kind {
                ActionKind::Door { wall, .. } => vec![wall],
                _ => Vec::new(),
            },
            EventKind::Reverted { seq } | EventKind::Restored { seq } => self.doors_told(*seq),
            EventKind::PieceBack { seq, .. } if self.names_door(*seq) => self.doors_told(*seq),
            _ => Vec::new(),
        }
    }

    /// A frase de uma peça só fala da porta do evento `seq`. No Tick, não: as portas dele ficam como estavam.
    fn names_door(&self, seq: u64) -> bool {
        self.tick_number(seq).is_none()
    }
}

/// O passo gasto, em metros.
fn walked(cost: u64) -> String {
    comma(i64::try_from(cost).unwrap_or(i64::MAX), 100_000, 2)
}

/// A mudança de uma porta ou janela, `what`.
fn door_line(what: &str, state: DoorState, revealed: bool) -> String {
    let state = match state {
        DoorState::Open => "aberta",
        DoorState::Closed => "fechada",
    };
    let shown = shown_words(revealed);
    format!("{what} {state}{shown}.")
}

fn shown_words(revealed: bool) -> &'static str {
    if revealed {
        ", revelada aos jogadores"
    } else {
        ""
    }
}

/// Como o Mestre deixou a porta ou janela, `what`. Só ele lê: os números não vão ao jogador.
fn adjusted_line(what: &str, now: &Condition, revealed: bool) -> String {
    let made = crate::breach::material_name(now.make.material);
    let full = now.make.toughness();
    let life = match now.hurt {
        None => format!("Vida {}", full.life),
        Some(h) if h.left == 0 => "quebrada".to_owned(),
        Some(h) => format!("Vida {} de {}", h.left, h.max),
    };
    let lock = if now.make.locked { ", trancada" } else { "" };
    let key = if now.make.key { ", com chave" } else { "" };
    let shown = shown_words(revealed);
    let absorption = full.absorption;
    format!("{what} ajustada: {made}, Absorção {absorption}, {life}{lock}{key}{shown}.")
}

/// Como o Mestre deixou o objeto: a linha é dele, com a Vida.
fn object_line(map: &Map, id: u32, now: Option<&Kept>) -> String {
    let index = usize::try_from(id).unwrap_or(usize::MAX);
    let native = map.objects().get(index);
    let object = now.and_then(|k| k.added.as_ref()).or(native);
    let what = object.map_or("Objeto", |o| crate::things::kind_name(o.kind));
    let Some(k) = now else {
        return match native {
            Some(_) => format!("{what}: como no mapa, sem estrago."),
            None => format!("{what} fora de jogo."),
        };
    };
    if k.gone {
        return format!("{what} fora de jogo.");
    }
    let place = match &k.pose {
        Some(p) if p.fallen.is_some() => "no chão, de lado",
        _ => "de pé",
    };
    let life = match k.hurt {
        None => "sem estrago".to_owned(),
        Some(h) if h.left == 0 => return format!("{what}: em pedaços."),
        Some(h) => format!("Vida {} de {}", h.left, h.max),
    };
    format!("{what}: {place}, {life}.")
}

/// "10 de dano letal, Vida −5 de 30".
fn hp_words(gesture: Option<HpGesture>, hp: Option<Wounds>) -> String {
    let left = hp.map(|hp| format!("Vida {}", crate::life::left(hp)));
    let did = gesture.map(|g| match g {
        HpGesture::Hurt(Harm::Nonlethal, n) => format!("{n} de dano não letal"),
        HpGesture::Hurt(Harm::Lethal, n) => format!("{n} de dano letal"),
        HpGesture::Hurt(Harm::Aggravated, n) => format!("{n} de dano agravado"),
        HpGesture::KnockOut(n) => format!("{n} de dano não letal, só para derrubar"),
        HpGesture::Heal(n) => format!("{n} de cura"),
        HpGesture::HealAggravated(n) => format!("{n} de cura do agravado"),
    });
    match (did, left) {
        (Some(did), Some(left)) => format!("{did}, {left}"),
        (None, Some(left)) => left,
        (_, None) => "sem Vida anotada".to_owned(),
    }
}

/// "machado, dano 12 mais 3 de bônus".
fn blow_words(blow: DoorBlow) -> String {
    let more = match blow.bonus {
        0 => String::new(),
        n => format!(" mais {n} de bônus"),
    };
    format!("{}, dano {}{more}", weapon_name(blow.weapon), blow.damage)
}

/// O evento mudou alguma porta ou algum objeto: o desenho deles se refaz. O desfazer e o refazer podem ter mexido numa.
pub fn doors_changed(k: &EventKind) -> bool {
    match k {
        // o objeto se desenha com os muros
        EventKind::ObjectSet { .. } | EventKind::ObjectStruck { .. } => true,
        EventKind::Door { .. }
        | EventKind::DoorAdjusted { .. }
        | EventKind::DoorStruck { .. }
        | EventKind::Reverted { .. }
        | EventKind::Restored { .. } => true,
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
            !(more.doors.is_empty() && more.locks.is_empty())
        }
        _ => false,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::Piece;
    use centelha_grid::clock::{Action, Mode};
    use centelha_grid::door::{DoorAction, DoorUse};
    use centelha_grid::timing::Timing;

    use super::super::act::declare_intent;
    use super::super::tests::{log_through, map};
    use super::super::{
        Player, close_tick_intent, door_intent, reposition_intent, show_intent, undo_intent,
    };
    use super::*;
    use crate::orders::{Aim, aim};

    /// O passo 14 da partida: as peças 1 e 3 entram no Tick 1, a 2, no Tick 2, e a porta 1 está aberta ao lado da 1.
    pub(crate) fn fight() -> Table {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        t.meet(vec![Player {
            number: 7,
            name: "Ana".to_owned(),
            here: true,
        }]);
        t.people_mut().named(1, "Corvo");
        t.people_mut().named(3, "Lobo");
        t
    }

    pub(crate) fn go(t: &mut Table, i: &Intent) -> Vec<Event> {
        let events = t.preview(i).unwrap();
        t.take_fresh(events).unwrap()
    }

    fn last(t: &Table) -> String {
        t.line(t.seq()).0
    }

    fn close(wall: usize) -> Intent {
        let order = Order::Use {
            wall,
            what: DoorUse::Close,
            path: Vec::new(),
            speed: 250,
        };
        Intent::Order { piece: 1, order }
    }

    fn strike(windup: u32) -> Action {
        Action {
            timing: Timing::new(windup, 1, 1).unwrap(),
            kind: ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual: false,
                ranged: false,
                reload: false,
            },
        }
    }

    /// O nome nas frases: sem ele, o número com o artigo; com outro igual no mapa, os dois.
    #[test]
    fn the_sentences_say_the_name() {
        let mut t = fight();
        assert_eq!(
            (t.who(3), t.of(3), t.on(3)),
            ("Lobo".into(), "de Lobo".into(), "em Lobo".into())
        );
        t.people_mut().named(3, "");
        assert_eq!(
            (t.who(3), t.of(3), t.on(3)),
            ("a peça 3".into(), "da peça 3".into(), "na peça 3".into())
        );
        t.people_mut().named(3, "Corvo");
        assert_eq!(
            (t.who(3), t.who(1)),
            ("Corvo (peça 3)".into(), "Corvo (peça 1)".into())
        );
        // a peça de jogador sem nome é o jogador, também depois de sair
        t.people_mut().named(1, "");
        assert_eq!(t.who(1), "Ana");
        go(&mut t, &super::super::remove_intent(1));
        assert_eq!(last(&t), "Ana saiu do mapa.");
        assert_eq!(t.undo_preview().0, "Desfaz: Ana saiu do mapa.");
    }

    /// Nenhuma frase da partida das fixtures traz coordenada, número de muro ou de evento, nem plural de formulário.
    #[test]
    fn no_sentence_has_a_number_of_the_inside() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(60)).unwrap();
        let mut all: Vec<String> = t.rows(t.log()).into_iter().map(|r| r.text).collect();
        for n in 1..=60 {
            let t = Table::open(&map(), Mode::Pgr, &log_through(n)).unwrap();
            all.extend([t.undo_preview().0, t.redo_preview().0]);
            for e in t.log() {
                all.extend(t.going_lines(&e.kind));
                all.extend(t.door_lines(&e.kind));
                all.extend(t.door_notices(&e.kind).into_iter().map(|n| n.0));
            }
        }
        assert!(all.len() > 200);
        for text in &all {
            for bad in [
                "(s)",
                "(ns)",
                "muro",
                "evento",
                "em (",
                "com ordem",
                "de encontro",
            ] {
                assert!(!text.contains(bad), "{text}");
            }
            assert!(text.starts_with(|c: char| c.is_uppercase()), "{text}");
        }
    }

    /// Alguém no vão segura a porta: o Mestre lê quem é, e a porta fica destacada. Com o vão livre, ela fecha, e só.
    #[test]
    fn the_door_that_did_not_close_says_who_is_in_the_gap() {
        for held in [true, false] {
            let mut t = fight();
            go(&mut t, &close(1));
            assert_eq!(last(&t), "Corvo começou a fechar a porta.");
            assert_eq!(t.doors_told(t.seq()), [1]);
            if held {
                go(&mut t, &reposition_intent(3, Point::new(500, 450).unwrap()));
            }
            go(&mut t, &close_tick_intent());
            let tick = go(&mut t, &close_tick_intent());
            let seq = tick[0].seq;
            assert_eq!(t.doors_told(seq), [1]);
            if held {
                assert_eq!(t.held_lines(seq), ["A porta não fechou: Lobo está no vão."]);
                assert!(t.door_lines(&tick[0].kind).is_empty());
            } else {
                assert!(t.held_lines(seq).is_empty());
                assert_eq!(t.door_lines(&tick[0].kind), ["Porta fechada."]);
            }
            let window = crate::combat::Held {
                wall: 4,
                gap: vec![3],
            };
            assert_eq!(
                held_line(&window, t.map(), &|id| t.who(id)),
                "A janela não fechou: Lobo está no vão."
            );
            // a prévia do Desfazer fala da mesma porta, e a linha do desfeito também
            let undo = t.undo_next().unwrap();
            assert_eq!(t.doors_of(&undo), [1]);
            go(&mut t, &undo_intent(seq));
            assert_eq!(t.doors_told(t.seq()), [1]);
        }
    }

    /// O registro do Mestre diz o dano, a cura e a condição, com a Vida que ficou.
    #[test]
    fn the_wounds_are_told() {
        let mut t = fight();
        let hp = |lethal| Some(Wounds::new(30, 0, lethal, 0).unwrap());
        let does = |gesture| Intent::Hp { piece: 3, gesture };
        let mark = |shown| Intent::Condition {
            piece: 3,
            id: "em-chamas".into(),
            shown,
        };
        for (it, want) in [
            (
                Intent::AdjustHp {
                    piece: 3,
                    hp: hp(5),
                },
                "Lobo: Vida 25 de 30.",
            ),
            (
                does(HpGesture::Hurt(Harm::Lethal, 27)),
                "Lobo: 27 de dano letal, Vida −2 de 30. Incapacitado, caiu.",
            ),
            (
                does(HpGesture::Heal(12)),
                "Lobo: 12 de cura, Vida 10 de 30.",
            ),
            (
                does(HpGesture::KnockOut(4)),
                "Lobo: 4 de dano não letal, só para derrubar, Vida 6 de 30.",
            ),
            (mark(Some(true)), "Lobo tem agora a condição em chamas."),
            (
                mark(Some(false)),
                "Lobo tem agora, sem o grupo ver, a condição em chamas.",
            ),
            (mark(None), "Lobo não tem mais a condição em chamas."),
            (
                Intent::StaysUp { piece: 3, on: true },
                "Lobo não desmaia mais.",
            ),
            (
                does(HpGesture::Hurt(Harm::Nonlethal, 6)),
                "Lobo: 6 de dano não letal, Vida 0 de 30.",
            ),
            (
                Intent::StaysUp {
                    piece: 3,
                    on: false,
                },
                "Lobo volta a desmaiar em 0.",
            ),
            (
                Intent::StaysUp { piece: 3, on: true },
                "Lobo não desmaia mais, e ficou de pé.",
            ),
            (
                Intent::StaysUp {
                    piece: 3,
                    on: false,
                },
                "Lobo volta a desmaiar em 0, e caiu.",
            ),
            (does(HpGesture::Heal(1)), "Lobo: 1 de cura, Vida 1 de 30."),
            (
                Intent::StaysUp { piece: 3, on: true },
                "Lobo não desmaia mais.",
            ),
            (
                Intent::StaysUp {
                    piece: 3,
                    on: false,
                },
                "Lobo volta a desmaiar em 0.",
            ),
            (
                Intent::AdjustHp { piece: 3, hp: None },
                "Lobo: sem Vida anotada.",
            ),
            (
                Intent::ShowFoes { on: true },
                "O grupo vê agora a Vida dos inimigos.",
            ),
            (
                Intent::ShowFoes { on: false },
                "O grupo não vê mais a Vida dos inimigos.",
            ),
        ] {
            go(&mut t, &it);
            assert_eq!(last(&t), want);
        }
    }

    /// O quadro da peça diz a Vida, as marcas, o estado com a penalidade, o limite da morte e o "não desmaia"; na cena, a que
    /// desmaiou fica em cinza. Sem nada disso, o quadro não ganha linha nenhuma.
    #[test]
    fn the_panel_shows_the_wounds() {
        let mut t = fight();
        assert!(t.life_lines(3).is_empty() && t.life_lines(99).is_empty());
        let mark = |id: &str, shown| Intent::Condition {
            piece: 3,
            id: id.into(),
            shown: Some(shown),
        };
        go(&mut t, &mark("em-panico", true));
        go(&mut t, &mark("amaldicoado", false));
        assert!(t.life_lines(3).is_empty());
        let hp = Some(Wounds::new(30, 20, 5, 1).unwrap());
        go(&mut t, &Intent::AdjustHp { piece: 3, hp });
        let look = |t: &Table| {
            let (scene, ids) = crate::mesa::scene_of(t, &[], &mut crate::names::Tags::default());
            let i = ids.iter().position(|&id| id == 3).unwrap();
            assert!(
                !scene
                    .pieces
                    .iter()
                    .enumerate()
                    .any(|(k, p)| k != i && p.faint)
            );
            (scene.pieces[i].faint, scene.pieces[i].note[0].clone())
        };
        assert_eq!(look(&t), (false, "Vida 4 de 30 · Grave".to_owned()));
        let gesture = HpGesture::Hurt(Harm::Lethal, 10);
        go(&mut t, &Intent::Hp { piece: 3, gesture });
        let row = |k, v: &str| (k, v.to_owned());
        let mut want = vec![
            row("Vida", "−6 de 30"),
            row("Dano", "20 não letal, 15 letal e 1 agravado"),
            row("Estado", "Desacordado"),
            row("Penalidade", "fora da briga"),
            row("Limite da morte", "Vida em −30 ou menos"),
        ];
        assert_eq!(t.life_lines(3), want);
        assert_eq!(look(&t), (true, "Vida −6 de 30 · Desacordado".to_owned()));
        go(&mut t, &Intent::StaysUp { piece: 3, on: true });
        let on = "ligado: ela não cai nem para em 0 ou menos";
        want.push(row("Não desmaia", on));
        assert_eq!(t.life_lines(3), want);
        assert_eq!(look(&t), (false, "Vida −6 de 30 · Consciente".to_owned()));
        assert!(t.life_lines(1).is_empty());
        let hp = Some(Wounds::new(20, 0, 0, 0).unwrap());
        go(&mut t, &Intent::AdjustHp { piece: 1, hp });
        let rows = t.life_lines(1).into_iter().map(|l| l.0);
        assert_eq!(
            rows.collect::<Vec<_>>(),
            ["Vida", "Dano", "Estado", "Penalidade", "Limite da morte"]
        );
    }

    /// Quem passa pela janela: a ordem, o painel, a fita e o registro do Mestre dizem o que faz e no que deu.
    #[test]
    fn the_window_is_told() {
        let window = |action| Intent::Door {
            piece: None,
            wall: 4,
            action,
        };
        let pass = |path: Vec<Point>| Intent::Order {
            piece: 1,
            order: Order::Use {
                wall: 4,
                what: DoorUse::Pass,
                path,
                speed: 250,
            },
        };
        let at = |x, y| Point::new(x, y).unwrap();
        let lobo = |x, y| reposition_intent(3, at(x, y));
        for (then, want) in [
            (None, "Corvo passou pela janela."),
            (
                Some(window(DoorAction::Close)),
                "Corvo não passou: a janela estava fechada.",
            ),
            (
                Some(lobo(536, 850)),
                "Corvo não passou pela janela: não havia lugar.",
            ),
        ] {
            let mut t = fight();
            go(&mut t, &window(DoorAction::Open));
            go(&mut t, &reposition_intent(1, at(300, 850)));
            let far = pass(vec![at(460, 850)]);
            assert_eq!(t.tell(&far, None).0, "Clique para ir até a janela e passar");
            go(&mut t, &far);
            assert_eq!(last(&t), "Corvo vai passar pela janela.");
            let e = go(&mut t, &close_tick_intent());
            assert_eq!(
                t.door_lines(&e[0].kind),
                ["Corvo chegou à janela: a ação começa no Tick seguinte."]
            );
            assert!(t.held_lines(e[0].seq).is_empty());
            let now = t.acting(1).text;
            assert!(now.contains("passando pela janela, no Preparo"), "{now}");
            let columns = crate::combat::fita_columns(t.board().clock(), &[1], 3);
            let names: Vec<_> = columns.iter().map(|c| c.cells[0].unwrap().name()).collect();
            let cells = ["Preparo, na janela", "Tick da Ação, na janela", "livre"];
            assert_eq!(names, cells);
            go(&mut t, &close_tick_intent());
            let now = t.acting(1).text;
            assert!(
                now.contains("passando pela janela, no Tick da Ação"),
                "{now}"
            );
            if let Some(it) = then {
                go(&mut t, &it);
            }
            let e = go(&mut t, &close_tick_intent());
            assert_eq!(t.door_lines(&e[0].kind), [want]);
        }
        // fechada antes de ela chegar: a ordem acaba, e só o Mestre lê
        let mut t = fight();
        go(&mut t, &window(DoorAction::Open));
        go(&mut t, &reposition_intent(1, at(50, 850)));
        go(&mut t, &pass(vec![at(460, 850)]));
        go(&mut t, &window(DoorAction::Close));
        let e = go(&mut t, &close_tick_intent());
        assert!(t.board().orders().get(1).is_some());
        assert!(t.held_lines(e[0].seq).is_empty());
        let e = go(&mut t, &close_tick_intent());
        assert!(t.door_lines(&e[0].kind).is_empty());
        assert_eq!(
            t.held_lines(e[0].seq),
            ["Corvo parou: a janela por onde ia passar está fechada."]
        );
        let e = go(&mut t, &close_tick_intent());
        assert!(t.held_lines(e[0].seq).is_empty());
        // ao lado, começa na hora
        let mut t = fight();
        go(&mut t, &window(DoorAction::Open));
        go(&mut t, &reposition_intent(1, at(450, 850)));
        assert_eq!(
            t.tell(&pass(Vec::new()), None).0,
            "Clique para passar pela janela em 2 Ticks"
        );
        go(&mut t, &pass(Vec::new()));
        assert_eq!(last(&t), "Corvo começou a passar pela janela.");
    }

    /// Quem vai a uma porta e quem chega a ela dizem qual é, e o Refazer da parada que veio com a ação também.
    #[test]
    fn the_door_someone_goes_to_is_told() {
        let mut t = fight();
        let far = Order::Use {
            wall: 1,
            what: DoorUse::Close,
            path: vec![Point::new(300, 450).unwrap(), Point::new(420, 450).unwrap()],
            speed: 250,
        };
        go(&mut t, &reposition_intent(1, Point::new(100, 450).unwrap()));
        go(
            &mut t,
            &Intent::Order {
                piece: 1,
                order: far,
            },
        );
        assert_eq!(
            (last(&t), t.doors_told(t.seq())),
            ("Corvo vai fechar a porta.".into(), vec![1])
        );
        let reached = (0..4).any(|_| {
            let e = go(&mut t, &close_tick_intent());
            let lines = t.door_lines(&e[0].kind);
            let here = lines == ["Corvo chegou à porta: a ação começa no Tick seguinte."];
            assert!(!here || t.doors_told(e[0].seq) == [1]);
            here
        });
        assert!(reached);

        let mut t = fight();
        let walk = Order::GoAlong {
            path: vec![Point::new(300, 450).unwrap()],
            speed: 100,
            jump: false,
        };
        go(
            &mut t,
            &Intent::Order {
                piece: 1,
                order: walk,
            },
        );
        assert_eq!(
            go(&mut t, &door_intent(Some(1), 1, Some(true), false)).len(),
            2
        );
        let undo = t.undo_next().unwrap();
        go(&mut t, &undo);
        assert_eq!(t.doors_of(&t.redo_next().unwrap()), [1]);
    }

    /// O que a tela deduz na chegada é o que se deduz do histórico inteiro.
    #[test]
    fn the_facts_that_came_with_the_events_are_those_of_the_log() {
        let mut live = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let whole = Table::open(&map(), Mode::Pgr, &log_through(76)).unwrap();
        for e in whole.log().get(live.log().len()..).unwrap() {
            live.take(std::slice::from_ref(e)).unwrap();
        }
        for e in whole.log() {
            assert_eq!(live.held_lines(e.seq), whole.held_lines(e.seq));
            assert_eq!(live.doors_told(e.seq), whole.doors_told(e.seq));
            assert_eq!(live.line(e.seq), whole.line(e.seq));
        }
    }

    /// Completar a ação com alguém no vão também deixa a porta aberta, e diz.
    #[test]
    fn completing_does_not_close_the_door_either() {
        let mut t = fight();
        go(&mut t, &close(1));
        go(&mut t, &reposition_intent(3, Point::new(500, 450).unwrap()));
        let done = go(&mut t, &Intent::Complete { piece: 1 });
        assert_eq!(
            t.held_lines(done[0].seq),
            ["A porta não fechou: Lobo está no vão."]
        );
        assert_eq!(last(&t), "Corvo completou já o que fazia.");
    }

    /// O golpe se diz no Tick em que ele é, e a linha do Tick fechado diz de quem foi.
    #[test]
    fn the_strike_is_told_when_it_is_time_to_roll() {
        let mut t = fight();
        for id in [1, 3] {
            go(&mut t, &declare_intent(id, strike(1)));
        }
        assert_eq!(t.strike_line(), None);
        go(&mut t, &close_tick_intent());
        assert_eq!(
            t.strike_line().unwrap(),
            "Golpes de Corvo e de Lobo neste Tick: hora de rolar."
        );
        assert!(last(&t).ends_with(" fechado: nenhuma peça andou."));
        go(&mut t, &close_tick_intent());
        assert_eq!(t.strike_line(), None);
        assert!(
            last(&t).ends_with(" fechado, com os golpes de Corvo e de Lobo: nenhuma peça andou."),
            "{}",
            last(&t)
        );
        // a porta não é golpe
        let mut t = fight();
        go(&mut t, &close(1));
        go(&mut t, &close_tick_intent());
        assert_eq!(t.strike_line(), None);
    }

    /// A peça do Mestre persegue outra, à vista ou escondida, pelo mesmo motor que recebe a ordem de quem joga.
    #[test]
    fn the_piece_of_the_master_chases_another() {
        let mut t = fight();
        let body = *t.piece(3).unwrap();
        let pos = Point::new(300, 700).unwrap();
        go(
            &mut t,
            &Intent::PlaceHidden {
                piece: 9,
                body: Piece { pos, ..body },
            },
        );
        let order = |t: &Table, target, how| aim(t.board(), 3, target, how).unwrap();
        assert!(t.preview(&order(&t, 9, Aim::Approach)).is_ok());
        let ask = order(&t, 1, Aim::Follow);
        go(&mut t, &ask);
        assert_eq!(last(&t), "Lobo vai seguir Corvo.");
        let ask = order(&t, 1, Aim::Approach);
        go(&mut t, &ask);
        assert_eq!(last(&t), "Lobo vai ao encontro de Corvo.");
        let was = t.piece(3).unwrap().pos;
        go(&mut t, &close_tick_intent());
        assert_ne!(t.piece(3).unwrap().pos, was);
    }

    /// A porta que o Mestre abre se destaca, e o que não é de porta não destaca nenhuma.
    #[test]
    fn only_the_doors_of_the_line_are_told() {
        let mut t = fight();
        go(&mut t, &door_intent(None, 4, Some(false), false));
        assert_eq!(
            (last(&t), t.doors_told(t.seq())),
            (
                "Janela aberta: deixa ver e, pelo menu, passar.".into(),
                vec![4]
            )
        );
        go(&mut t, &super::super::hide_intent(3, true));
        go(&mut t, &show_intent(3));
        assert_eq!(last(&t), "Lobo deixou de se esconder.");
        assert!(t.doors_told(t.seq()).is_empty() && t.doors_told(999).is_empty());
    }
}

#[cfg(test)]
mod object_tests {
    use super::object_line;
    use centelha_grid::board::objects::Kept;
    use centelha_grid::door::Hurt;
    use centelha_grid::map::Map;

    #[test]
    #[allow(clippy::panic)]
    fn the_object_line() {
        let text = r#"{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":900,"altura":900,"regioes":[],
            "muros":[],"beiras":[],"objetos":[{"tipo":"barril","pontos":[[100,100],[160,100],[160,160]],"altura":90}]}"#;
        let map = Map::from_json(text).unwrap_or_else(|e| panic!("mapa: {e}"));
        let hurt = |left| Some(Hurt { left, max: 25 });
        let line = |k: Option<Kept>| object_line(&map, 0, k.as_ref());
        assert_eq!(line(None), "Barril: como no mapa, sem estrago.");
        let with = |left| Kept {
            hurt: hurt(left),
            ..Kept::default()
        };
        assert_eq!(line(Some(with(9))), "Barril: de pé, Vida 9 de 25.");
        assert_eq!(line(Some(with(0))), "Barril: em pedaços.");
        let gone = Kept {
            gone: true,
            ..Kept::default()
        };
        assert_eq!(line(Some(gone)), "Barril fora de jogo.");
        assert_eq!(object_line(&map, 4, None), "Objeto fora de jogo.");
    }
}
