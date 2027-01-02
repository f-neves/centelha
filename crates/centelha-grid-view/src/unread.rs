//! O que o servidor mandou e a tela não lê. A leitura do motor é estrita: um tipo ou um campo novo é recusado. Aí quem está
//! velha é a página, aberta antes de a mesa mudar, e recarregar resolve. O texto cortado é outra coisa.

use std::fmt;

use centelha_grid::GridError;
use centelha_grid::board::wire::WireError;
use centelha_grid::map::MapError;

/// O que se diz quando a mesa manda algo que esta página ainda não conhece.
pub const OLD_PAGE: &str = "Esta página é mais antiga que a mesa: recarregue para continuar.";

/// O que se acrescenta quando o aviso volta logo depois de recarregar: a página nova ainda não chegou a este navegador, que a
/// guarda por até dez minutos.
pub const OLD_PAGE_AGAIN: &str = "Se o aviso voltar, espere alguns minutos e recarregue de novo.";

/// O que o registro acrescenta quando quem veio com o que a página não lê foi a resposta a um gesto.
pub const MAYBE_IN: &str = "A última jogada talvez tenha entrado: confira antes de repetir.";

/// O que se diz quando o estado refeito na tela não é o do servidor: a conta dos dois é diferente, e nada mais vale aqui.
pub const APART: &str = "O estado da tela não bate com o do servidor: recarregue a página.";

/// Por que não se leu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// O texto está inteiro e traz algo que esta página não conhece: [`OLD_PAGE`].
    Old,
    /// Outra coisa, que recarregar não resolve por si: a frase, sem ponto final.
    Why(String),
}

impl Unread {
    /// A recusa da leitura estrita. `what` diz o quê: "um evento não abre".
    pub fn wire(what: &str, e: WireError) -> Self {
        match e {
            WireError::Syntax { .. } | WireError::Unsafe => Self::Why(format!("{what}: {e}")),
            // um teto que subiu também se resolve com a página nova
            WireError::TooLarge
            | WireError::TooManyEvents
            | WireError::TooDeep
            | WireError::NotInteger
            | WireError::DuplicateField
            | WireError::TooManyFields
            | WireError::UnknownField(_)
            | WireError::MissingField(_)
            | WireError::WrongType(_)
            | WireError::OutOfRange(_)
            | WireError::BadValue(_)
            | WireError::Version => Self::Old,
        }
    }

    /// A do mapa. Só o que o formato não tem, ou o que passa de um teto dele, é novidade: o muro sem comprimento, por exemplo,
    /// é um mapa errado.
    pub fn map(e: &GridError) -> Self {
        let new = match e {
            GridError::Map(why) => match why {
                MapError::TooLarge
                | MapError::TooDeep
                | MapError::NotInteger
                | MapError::DuplicateField
                | MapError::TooManyFields
                | MapError::UnknownField(_)
                | MapError::MissingField(_)
                | MapError::WrongType
                | MapError::Version
                | MapError::OutOfRange
                | MapError::UnknownKind
                | MapError::BadValue(_)
                | MapError::OpeningField(_)
                | MapError::TooManyOpenings => true,
                MapError::Syntax { .. }
                | MapError::EmptyText
                | MapError::DegenerateWall
                | MapError::DegenerateRegion
                | MapError::CrossingRegion
                | MapError::HeightAndRamp
                | MapError::LowCeiling
                | MapError::SecretOpening
                | MapError::SecretInSeeThroughWall { .. }
                | MapError::ObjectOutline
                | MapError::EdgeField(_) => false,
            },
            _ => false,
        };
        if new {
            Self::Old
        } else {
            Self::Why(format!("o mapa não abre: {e}"))
        }
    }
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Old => OLD_PAGE.trim_end_matches('.'),
            Self::Why(t) => t,
        })
    }
}

impl From<String> for Unread {
    fn from(why: String) -> Self {
        Self::Why(why)
    }
}

impl From<&str> for Unread {
    fn from(why: &str) -> Self {
        Self::Why(why.to_owned())
    }
}

impl From<Unread> for String {
    fn from(e: Unread) -> Self {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::board::wire;
    use centelha_grid::map::Map;

    use super::*;

    const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-grid/tests/fixtures/mesa"
    );

    #[test]
    fn a_cut_text_is_not_an_old_page_and_everything_else_is() {
        let old =
            |t: &str| wire::event_from_json(t).map_err(|e| Unread::wire("um evento não abre", e));
        let good = r#"{"v":1,"seq":2,"tipo":"tick_fechado"}"#;
        for cut in 0..good.len() {
            assert!(
                matches!(old(&good[..cut]), Err(Unread::Why(_))),
                "{cut}: {}",
                &good[..cut]
            );
        }
        for unknown in [
            r#"{"v":2,"seq":2,"tipo":"novidade","quantos":3}"#,
            r#"{"v":2,"seq":2,"tipo":"esbarroes_omitidos","quantos":3,"novo":1}"#,
            r#"{"v":1,"seq":2,"tipo":"novidade"}"#,
        ] {
            assert_eq!(old(unknown), Err(Unread::Old), "{unknown}");
        }
        // mais campos do que a leitura aceita num objeto: ela recusa antes de olhar os nomes deles
        let many: String = (0..19).map(|i| format!(",\"novo{i}\":1")).collect();
        let many = good.replace('}', &format!("{many}}}"));
        assert_eq!(
            wire::event_from_json(&many).err(),
            Some(WireError::TooManyFields)
        );
        assert_eq!(old(&many), Err(Unread::Old));
        for new in [
            WireError::TooLarge,
            WireError::TooManyEvents,
            WireError::TooDeep,
            WireError::NotInteger,
            WireError::DuplicateField,
            WireError::TooManyFields,
            WireError::UnknownField("x"),
            WireError::MissingField("x"),
            WireError::WrongType("x"),
            WireError::OutOfRange("x"),
            WireError::BadValue("x"),
            WireError::Version,
        ] {
            let said = new.to_string();
            assert_eq!(Unread::wire("x", new), Unread::Old, "{said}");
        }
        for why in [WireError::Syntax { at: 3 }, WireError::Unsafe] {
            assert!(matches!(Unread::wire("x", why), Unread::Why(_)));
        }
        assert_eq!(format!("{}.", Unread::Old), OLD_PAGE);
    }

    #[test]
    fn a_map_with_something_new_is_told_apart_from_a_bad_one() {
        let good = std::fs::read_to_string(format!("{DIR}/mapa.json")).unwrap();
        let read = |t: &str| Map::from_json(t).map_err(|e| Unread::map(&e));
        assert!(read(&good).is_ok());
        assert!(matches!(read(&good[..good.len() / 2]), Err(Unread::Why(_))));
        let newer = good.replacen("\"piso\"", "\"lava\"", 1);
        assert_ne!(newer, good);
        assert_eq!(read(&newer).err(), Some(Unread::Old));
        for new in [
            MapError::TooLarge,
            MapError::TooDeep,
            MapError::NotInteger,
            MapError::DuplicateField,
            MapError::TooManyFields,
            MapError::UnknownField("x"),
            MapError::MissingField("x"),
            MapError::WrongType,
            MapError::Version,
            MapError::OutOfRange,
            MapError::UnknownKind,
            MapError::BadValue("x"),
            MapError::OpeningField("x"),
            MapError::TooManyOpenings,
        ] {
            let e = GridError::Map(new);
            assert_eq!(Unread::map(&e), Unread::Old, "{e}");
        }
        for bad in [
            MapError::Syntax { at: 3 },
            MapError::EmptyText,
            MapError::DegenerateWall,
            MapError::DegenerateRegion,
            MapError::CrossingRegion,
            MapError::HeightAndRamp,
            MapError::SecretOpening,
            MapError::SecretInSeeThroughWall { wall: 1 },
            MapError::ObjectOutline,
            MapError::EdgeField("x"),
        ] {
            let e = GridError::Map(bad);
            assert!(matches!(Unread::map(&e), Unread::Why(_)), "{e}");
        }
    }
}
