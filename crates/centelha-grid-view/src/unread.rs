//! O que o servidor mandou e a tela não lê. A leitura do motor é estrita: um tipo ou um campo novo é recusado. Aí quem está
//! velha é a página, aberta antes de a mesa mudar, e recarregar resolve. O texto cortado e o grande demais são outra coisa.

use std::fmt;

use centelha_grid::GridError;
use centelha_grid::board::wire::WireError;
use centelha_grid::map::MapError;

/// O que se diz quando a mesa manda algo que esta página ainda não conhece.
pub const OLD_PAGE: &str = "Esta página é mais antiga que a mesa: recarregue para continuar.";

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
            WireError::Syntax { .. }
            | WireError::TooLarge
            | WireError::TooManyEvents
            | WireError::Unsafe => Self::Why(format!("{what}: {e}")),
            WireError::TooDeep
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

    /// A do mapa. Só o que o formato não tem é novidade: o muro sem comprimento, por exemplo, é um mapa errado.
    pub fn map(e: &GridError) -> Self {
        match e {
            GridError::Map(
                MapError::TooDeep
                | MapError::NotInteger
                | MapError::TooManyFields
                | MapError::UnknownField(_)
                | MapError::MissingField(_)
                | MapError::WrongType
                | MapError::Version
                | MapError::UnknownKind
                | MapError::BadValue(_)
                | MapError::OpeningField(_),
            ) => Self::Old,
            _ => Self::Why(format!("o mapa não abre: {e}")),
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
    fn a_cut_or_huge_text_is_not_an_old_page() {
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
            r#"{"v":2,"seq":2,"tipo":"esbarroes_omitidos","quantos":3}"#,
            r#"{"v":1,"seq":2,"tipo":"novidade"}"#,
        ] {
            assert_eq!(old(unknown), Err(Unread::Old), "{unknown}");
        }
        // mais campos do que a leitura aceita num objeto: ela recusa antes de olhar os nomes deles
        let many: String = (0..15).map(|i| format!(",\"novo{i}\":1")).collect();
        let many = good.replace('}', &format!("{many}}}"));
        assert_eq!(
            wire::event_from_json(&many).err(),
            Some(WireError::TooManyFields)
        );
        assert_eq!(old(&many), Err(Unread::Old));
        for huge in [WireError::TooLarge, WireError::TooManyEvents] {
            assert!(matches!(Unread::wire("x", huge), Unread::Why(_)), "{huge}");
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
        assert!(matches!(
            Unread::map(&GridError::Map(MapError::DegenerateWall)),
            Unread::Why(_)
        ));
    }
}
