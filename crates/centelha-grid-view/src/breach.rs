//! A porta trancada, e a porta e o objeto que se quebram, nos menus das duas telas do combate: as linhas da tranca, o golpe, as caixas de números
//! e, só na do Mestre, o ajuste.
//!
//! A tela de quem joga só sabe o que a vista diz: que a porta está trancada, quando o grupo já sabe, e a chave, com a peça à
//! porta. Nenhum texto daqui conta a ele a Absorção, a Vida ou que arma serve.

use centelha_grid::Point;
#[cfg(feature = "mestre")]
use centelha_grid::board::objects::Arranged;
use centelha_grid::board::{Board, DoorBlow, Intent};
use centelha_grid::door::{Condition, DoorAction, DoorUse, Weapon};
use centelha_grid::map::{DOOR_NUMBER_MAX, DoorMake, DoorState, Map, Material, Toughness};
use centelha_grid::tick::Order;

use crate::menu::{Does, Line, opening_noun};

/// Uma caixa de números que a linha do menu abre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub title: String,
    /// O que se diz embaixo do título.
    pub note: &'static str,
    pub fields: Vec<Field>,
    /// O botão que manda.
    pub go: &'static str,
    asks: Asks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// Um número inteiro, com o que já vem escrito.
    Number { label: &'static str, value: String },
    /// Uma escolha entre estas. Nenhuma vem marcada.
    Choice {
        label: &'static str,
        options: &'static [&'static str],
    },
}

/// O que se golpeia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Struck {
    /// A porta deste muro.
    Door(usize),
    /// O objeto deste contorno.
    Object(Vec<Point>),
}

impl Struck {
    fn by(&self, piece: u32, blow: DoorBlow, price: Option<u32>) -> Intent {
        match self {
            Self::Door(wall) => Intent::StrikeDoor {
                piece,
                wall: *wall,
                blow,
                price,
            },
            Self::Object(outline) => Intent::StrikeObject {
                piece,
                outline: outline.clone(),
                blow,
                price,
            },
        }
    }

    /// Um golpe de prova, para a prévia dizer se a peça pode golpear agora com alguma arma. É um projétil: fora do Tick do
    /// golpe, só ele acerta de longe, e o que alcança com as outras armas alcança com ele. Com a arma escolhida, a caixa confere
    /// de novo.
    pub(crate) fn probe(&self, piece: u32, price: Option<u32>) -> Intent {
        let blow = DoorBlow {
            damage: 0,
            bonus: 0,
            weapon: Weapon::Projectile,
        };
        self.by(piece, blow, price)
    }
}

/// O que os números viram.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asks {
    Strike {
        piece: u32,
        what: Struck,
        off_beat: bool,
    },
    Toughness {
        wall: usize,
        now: Condition,
    },
    /// A Vida do objeto `id`, que está como `now` e tem `whole` inteiro.
    #[cfg(feature = "mestre")]
    Life {
        id: u32,
        now: Arranged,
        whole: u32,
    },
}

/// As armas da caixa do golpe, na ordem de [`Weapon::ALL`]. Qual serve em que porta, a caixa não diz.
const WEAPONS: [&str; 4] = [
    "Machado, com o corte",
    "Impacto de arma média, de haste ou pesada",
    "Outra arma, o corpo ou um arremesso",
    "Arco, besta, funda ou zarabatana",
];
/// A arma do golpe, na linha que o Mestre lê.
pub(crate) const fn weapon_name(w: Weapon) -> &'static str {
    match w {
        Weapon::Axe => "machado",
        Weapon::Impact => "arma de impacto",
        Weapon::Other => "outra arma",
        Weapon::Projectile => "projétil",
    }
}

/// O que o Mestre escolhe para a porta ser feita.
pub(crate) const MATERIALS: [(Material, &str); 6] = [
    (Material::Light, "madeira leve"),
    (Material::Planks, "tábuas"),
    (Material::Reinforced, "madeira reforçada"),
    (Material::Oak, "carvalho com barra"),
    (Material::Metal, "metal"),
    (Material::Glass, "vidro"),
];

pub(crate) fn material_name(m: Material) -> &'static str {
    MATERIALS.iter().find(|k| k.0 == m).map_or("", |k| k.1)
}

impl Form {
    /// A caixa do golpe da peça `piece` em `what`, que se chama `title`. `off_beat`: fora de hora, com o preço que o Mestre dá.
    fn strike(title: String, piece: u32, what: Struck, off_beat: bool) -> Self {
        let bonus = match what {
            Struck::Door(_) => "Bônus contra portas (Pancada Destrutiva, Demolidor)",
            Struck::Object(_) => "Bônus fora do dano da arma",
        };
        let number = |label, value: &str| Field::Number {
            label,
            value: value.to_owned(),
        };
        let mut fields = vec![
            number("Dano rolado", ""),
            Field::Choice {
                label: "Com o quê",
                options: &WEAPONS,
            },
            number(bonus, "0"),
        ];
        if off_beat {
            fields.push(number("Custo fora de hora, em Ticks", ""));
        }
        Self {
            title,
            note: "O dano da rolagem, antes de qualquer desconto. A mesa faz a conta.",
            fields,
            go: "Golpear",
            asks: Asks::Strike {
                piece,
                what,
                off_beat,
            },
        }
    }

    /// A caixa dos números da porta `now`.
    #[cfg(feature = "mestre")]
    fn toughness(map: &Map, wall: usize, now: Condition) -> Self {
        let whole = now.make.toughness();
        let left = now.hurt.map_or(whole.life, |h| h.left);
        let number = |label, n: u32| Field::Number {
            label,
            value: n.to_string(),
        };
        Self {
            title: format!("Números da {}", opening_noun(map, wall)),
            note: "Só você os vê. Com a Vida em 0, ela se quebra e fica aberta.",
            fields: vec![
                number("Absorção", whole.absorption),
                number("Vida inteira", whole.life),
                number("Vida que resta", left),
            ],
            go: "Ajustar",
            asks: Asks::Toughness { wall, now },
        }
    }

    /// A caixa da Vida do objeto `id`.
    #[cfg(feature = "mestre")]
    pub(crate) fn object_life(id: u32, now: Arranged, whole: u32) -> Self {
        Self {
            title: "Vida do objeto".to_owned(),
            note: "Só você a vê. Em 0, ele fica em pedaços.",
            fields: vec![Field::Number {
                label: "Vida que resta",
                value: now.left.unwrap_or(whole).to_string(),
            }],
            go: "Ajustar",
            asks: Asks::Life { id, now, whole },
        }
    }

    /// A caixa é de um gesto da peça escolhida, e não do que o Mestre muda na porta.
    pub const fn of_the_piece(&self) -> bool {
        matches!(self.asks, Asks::Strike { .. })
    }

    /// A porta mudou com a caixa dos números dela aberta: o que dizer. A caixa passa a contar com a porta de agora, e o
    /// segundo "Ajustar" vale.
    #[cfg(feature = "mestre")]
    pub fn renew(&mut self, board: &Board, map: &Map) -> Option<String> {
        if let Asks::Life { id, now, .. } = &mut self.asks {
            let Some(today) = crate::things::now(board, map, *id) else {
                return Some("O objeto já não está no mapa.".to_owned());
            };
            if *now == today {
                return None;
            }
            *now = today;
            return Some("O objeto mudou com a caixa aberta. Confira e mande de novo.".to_owned());
        }
        let Asks::Toughness { wall, now } = &mut self.asks else {
            return None;
        };
        let today = board.doors().condition(map, *wall)?;
        if *now == today {
            return None;
        }
        *now = today;
        let lock = if today.make.locked { ", trancada" } else { "" };
        Some(format!(
            "A porta mudou com a caixa aberta. Agora: {}{lock}. Confira os números e mande de novo.",
            adjust::numbers(today)
        ))
    }

    /// A intenção com o que se escreveu em cada campo (na escolha, o lugar dela na lista, a partir de 0), ou o que falta.
    pub fn intent(&self, said: &[String]) -> Result<Intent, String> {
        let number = |i: usize| {
            let n = said.get(i).and_then(|t| t.trim().parse::<u32>().ok());
            n.filter(|&n| n <= DOOR_NUMBER_MAX)
                .ok_or_else(|| match self.fields.get(i) {
                    Some(Field::Number { label, .. }) => {
                        format!("{label}: escreva um número inteiro, de 0 a 10.000.")
                    }
                    Some(Field::Choice { label, .. }) => format!("{label}: escolha uma opção."),
                    None => "Falta um número.".to_owned(),
                })
        };
        match &self.asks {
            Asks::Strike {
                piece,
                what,
                off_beat,
            } => {
                let damage = number(0)?;
                let weapon = usize::try_from(number(1)?).ok();
                let weapon = weapon.and_then(|i| Weapon::ALL.get(i));
                let blow = DoorBlow {
                    damage,
                    bonus: number(2)?,
                    weapon: *weapon.ok_or("Diga com o quê.")?,
                };
                let price = off_beat.then(|| number(3)).transpose()?;
                Ok(what.by(*piece, blow, price))
            }
            #[cfg(feature = "mestre")]
            Asks::Life { id, now, whole } => {
                let left = number(0)?;
                if left > *whole {
                    return Err("A Vida que resta não passa da inteira.".to_owned());
                }
                let left = (left < *whole).then_some(left);
                let to = Arranged { left, ..*now };
                Ok(Intent::ArrangeObject { id: *id, to })
            }
            Asks::Toughness { wall, now } => {
                let own = Toughness {
                    absorption: number(0)?,
                    life: number(1)?,
                };
                let left = number(2)?;
                if left > own.life {
                    return Err("A Vida que resta não passa da inteira.".to_owned());
                }
                let usual = now.make.material.toughness();
                let make = DoorMake {
                    own: (own != usual).then_some(own),
                    locked: now.make.locked && left > 0,
                    ..now.make
                };
                Ok(Intent::AdjustDoor {
                    wall: *wall,
                    make,
                    left: (left < own.life).then_some(left),
                    told: None,
                })
            }
        }
    }
}

/// O que se faz com a tranca do muro `wall`, da peça que usaria a porta com `open`, a ordem de abri-la ou o gesto de fora da
/// luta: com a chave nela, trancar ou destrancar; sem, forçar, que só existe na luta. `locked` é o que quem olha sabe.
pub(crate) fn lock_uses(
    (board, map): (&Board, &Map),
    wall: usize,
    locked: bool,
    open: &Intent,
) -> Option<Intent> {
    let shut = board.doors().get(wall)?.state == DoorState::Closed;
    let key = board.doors().condition(map, wall)?.make.key;
    if !shut {
        return None;
    }
    let mut it = open.clone();
    match &mut it {
        Intent::Order {
            order: Order::Use { what, .. },
            ..
        } => {
            *what = match (key, locked) {
                (false, _) => DoorUse::Force,
                (true, true) => DoorUse::Unlock,
                (true, false) => DoorUse::Lock,
            }
        }
        Intent::Door { action, .. } if key => {
            *action = if locked {
                DoorAction::Unlock
            } else {
                DoorAction::Lock
            }
        }
        _ => return None,
    }
    Some(it)
}

/// A linha do golpe da peça `piece` em `what`, que se chama `title` na caixa. `told` diz a prévia de uma intenção; com `prices`,
/// o que não cabe no Tick de agora ainda pode caber fora de hora, com o preço que o Mestre der.
pub(crate) fn strike_line(
    title: String,
    piece: u32,
    what: Struck,
    tell: &dyn Fn(&Intent) -> (String, bool),
    prices: bool,
) -> Line {
    let told = tell(&what.probe(piece, None));
    let off_beat = prices && !told.1 && tell(&what.probe(piece, Some(1))).1;
    let form = Form::strike(title, piece, what, off_beat);
    Line {
        price: off_beat.then(|| "fora de hora".to_owned()),
        refused: (!told.1 && !off_beat).then_some(told.0),
        ..Line::here("Golpear…", Does::Form(form))
    }
}

/// O que o título diz da porta, depois de aberta ou fechada.
pub(crate) fn state_words(now: Condition, locked: bool) -> String {
    let mut t = String::new();
    let hurt = now.hurt.is_some_and(|h| h.left > 0);
    for (on, word) in [(locked, "trancada"), (hurt, "danificada")] {
        if on {
            t.push_str(" · ");
            t.push_str(word);
        }
    }
    t
}

#[cfg(feature = "mestre")]
mod adjust {
    use super::*;
    use crate::combat::capital;
    use crate::menu::Menu;

    /// "tábuas, Absorção 4, Vida 13 de 25".
    pub(super) fn numbers(now: Condition) -> String {
        let whole = now.make.toughness();
        let life = match now.hurt {
            None => format!("Vida {}", whole.life),
            Some(h) if h.left == 0 => "quebrada".to_owned(),
            Some(h) => format!("Vida {} de {}", h.left, h.max),
        };
        let made = material_name(now.make.material);
        format!("{made}, Absorção {}, {life}", whole.absorption)
    }

    /// O segundo menu do Mestre: tudo o que ele muda na porta do muro `wall`, na hora.
    pub(crate) fn menu(board: &Board, map: &Map, wall: usize) -> Option<Menu> {
        let now = board.doors().condition(map, wall)?;
        let door = board.doors().get(wall)?;
        let shut = door.state == DoorState::Closed;
        let make = now.make;
        let left = now.hurt.map(|h| h.left);
        let set = |make, left, told| Intent::AdjustDoor {
            wall,
            make,
            left,
            told,
        };
        let mut lines = Vec::new();
        let mut push = |text: &str, does| lines.push(Line::here(text, does).by_master());
        if shut {
            let turned = DoorMake {
                locked: !make.locked,
                ..make
            };
            let text = if make.locked { "Destrancar" } else { "Trancar" };
            push(text, Does::Ask(set(turned, left, None)));
        }
        let turned = DoorMake {
            key: !make.key,
            ..make
        };
        let text = if make.key {
            "Tirar a chave da fechadura"
        } else {
            "Pôr a chave na fechadura"
        };
        push(text, Does::Ask(set(turned, left, None)));
        // a secreta que o grupo não conhece não tem o que contar
        let secret = map
            .openings()
            .iter()
            .any(|o| o.wall() == wall && o.secret());
        let known = !secret || door.revealed;
        if now.told {
            let does = Does::Ask(set(make, left, Some(false)));
            push("O grupo não a tem mais por trancada", does);
        } else if make.locked && known {
            let does = Does::Ask(set(make, left, Some(true)));
            push("O grupo sabe que está trancada", does);
        }
        if now.broken() {
            push("Consertar", Does::Ask(set(make, None, None)));
        } else {
            if now.hurt.is_some() {
                push("Consertar", Does::Ask(set(make, None, None)));
            }
            let open = DoorMake {
                locked: false,
                ..make
            };
            push("Quebrar", Does::Ask(set(open, Some(0), None)));
        }
        push(
            "Mudar o material…",
            Does::Menu(Box::new(materials(map, wall, now))),
        );
        let form = Form::toughness(map, wall, now);
        push("Mudar a Absorção e a Vida…", Does::Form(form));
        let title = format!("{}: {}", capital(opening_noun(map, wall)), numbers(now));
        Some(Menu { title, lines })
    }

    /// Do que ela pode ser feita, com os números de cada material. A ferida fica com a Vida que resta, até a nova inteira.
    fn materials(map: &Map, wall: usize, now: Condition) -> Menu {
        let others = MATERIALS.iter().filter(|m| m.0 != now.make.material);
        let line = |&(material, name): &(Material, &str)| {
            let make = DoorMake {
                material,
                own: None,
                ..now.make
            };
            let whole = make.toughness();
            let left = now.hurt.map(|h| h.left).filter(|&n| n < whole.life);
            let ask = Intent::AdjustDoor {
                wall,
                make,
                left,
                told: None,
            };
            Line {
                price: Some(format!(
                    "Absorção {}, Vida {}",
                    whole.absorption, whole.life
                )),
                ..Line::here(&capital(name), Does::Ask(ask)).by_master()
            }
        };
        Menu {
            title: format!("De que a {} é feita", opening_noun(map, wall)),
            lines: others.map(line).collect(),
        }
    }
}
#[cfg(feature = "mestre")]
pub(crate) use adjust::menu as adjust_menu;
