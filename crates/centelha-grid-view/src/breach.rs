//! A porta trancada e a que se quebra, nos menus das duas telas do combate: as linhas da tranca, o golpe, as caixas de números
//! e, só na do Mestre, o ajuste.
//!
//! A tela de quem joga só sabe o que a vista diz: que a porta está trancada, quando o grupo já sabe, e a chave, com a peça à
//! porta. Nenhum texto daqui conta a ele a Absorção, a Vida ou que arma serve.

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

/// O que os números viram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    Strike {
        piece: u32,
        wall: usize,
        off_beat: bool,
    },
    Toughness {
        wall: usize,
        now: Condition,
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
    /// A caixa do golpe da peça `piece` na porta do muro `wall`. `off_beat`: fora de hora, com o preço que o Mestre dá.
    pub(crate) fn strike(map: &Map, piece: u32, wall: usize, off_beat: bool) -> Self {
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
            number("Bônus contra portas (Romper, Demolidor)", "0"),
        ];
        if off_beat {
            fields.push(number("Custo fora de hora, em Ticks", ""));
        }
        Self {
            title: format!("Golpear a {}", opening_noun(map, wall)),
            note: "O dano da rolagem, antes de qualquer desconto. A mesa faz a conta.",
            fields,
            go: "Golpear",
            asks: Asks::Strike {
                piece,
                wall,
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

    /// A intenção com o que se escreveu em cada campo (na escolha, o lugar dela na lista, a partir de 0), ou o que falta.
    pub fn intent(&self, said: &[String]) -> Result<Intent, String> {
        let number = |i: usize| {
            let n = said.get(i).and_then(|t| t.trim().parse::<u32>().ok());
            n.filter(|&n| n <= DOOR_NUMBER_MAX)
                .ok_or_else(|| match self.fields.get(i) {
                    Some(Field::Number { label, .. }) => {
                        format!("{label}: escreva um número inteiro, de 0 a 10.000.")
                    }
                    Some(Field::Choice { label, .. }) => format!("{label}: escolha uma linha."),
                    None => "Falta um número.".to_owned(),
                })
        };
        match self.asks {
            Asks::Strike {
                piece,
                wall,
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
                Ok(Intent::StrikeDoor {
                    piece,
                    wall,
                    blow,
                    price,
                })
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
                    wall,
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

/// Um golpe de prova na porta, para a prévia dizer se a peça pode golpear agora.
pub(crate) fn probe(piece: u32, wall: usize, price: Option<u32>) -> Intent {
    Intent::StrikeDoor {
        piece,
        wall,
        blow: DoorBlow {
            damage: 0,
            bonus: 0,
            weapon: Weapon::Other,
        },
        price,
    }
}

/// A linha do golpe. `told` é a prévia dele, e `off_beat`, se ele só cabe fora de hora.
pub(crate) fn strike_line(
    map: &Map,
    (piece, wall): (u32, usize),
    told: (String, bool),
    off_beat: bool,
) -> Line {
    let form = Form::strike(map, piece, wall, off_beat);
    Line {
        price: off_beat.then(|| "fora de hora".to_owned()),
        refused: (!told.1).then_some(told.0),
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

    /// O segundo menu do Mestre: tudo o que ele muda na porta do muro `wall`, na hora.
    pub(crate) fn menu(board: &Board, map: &Map, wall: usize) -> Option<Menu> {
        let now = board.doors().condition(map, wall)?;
        let door = board.doors().get(wall)?;
        let shut = door.state == DoorState::Closed;
        let make = now.make;
        let left = now.hurt.map(|h| h.left);
        let whole = make.toughness();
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
        let life = match left {
            None => format!("Vida {}", whole.life),
            Some(0) => "quebrada".to_owned(),
            Some(n) => format!("Vida {n} de {}", now.hurt.map_or(whole.life, |h| h.max)),
        };
        let title = format!(
            "{}: {}, Absorção {}, {life}",
            capital(opening_noun(map, wall)),
            material_name(make.material),
            whole.absorption
        );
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
