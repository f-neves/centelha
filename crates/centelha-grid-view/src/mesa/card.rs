//! O cartão que o Mestre abre pela peça (ADR 0022): a ficha resumida, ou o cartão do bestiário. O desenho de cada um é dos
//! pacotes deles, que a página só baixa no clique; aqui fica de quem é o cartão e o que se diz em volta dele.

use super::{Table, array_items, is_uuid, json_string, object_fields};

/// A leitura que não trouxe a ficha.
const GONE: &str = "a ficha foi apagada, ou saiu desta mesa";

/// De quem é o cartão da peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    /// O personagem, pelo id dele.
    Sheet(String),
    /// A criatura do bestiário, enxame ou não, pelo id dela.
    Creature(String),
}

impl Card {
    /// O texto do botão e da linha do menu.
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Sheet(_) => "Ver a ficha",
            Self::Creature(_) => "Ver o cartão do bestiário",
        }
    }

    /// O que se diz em cima do cartão: ele não acompanha o combate.
    pub fn note(&self) -> &'static str {
        match self {
            Self::Sheet(_) => {
                "A ficha como está agora. A peça tem os números de quando entrou, e a Vida que vale é a do tabuleiro."
            }
            Self::Creature(_) => {
                "A criatura como está no bestiário. A Vida que vale é a do tabuleiro."
            }
        }
    }

    /// O link para a página inteira: o texto e o endereço. `base` é o caminho do site.
    pub fn page(&self, base: &str) -> (&'static str, String) {
        let base = base.trim_end_matches('/');
        match self {
            Self::Sheet(id) => (
                "Abrir a ficha completa",
                format!("{base}/personagem?id={id}"),
            ),
            Self::Creature(id) => ("Abrir no bestiário", format!("{base}/bestiario/#{id}")),
        }
    }

    /// O que se diz enquanto o cartão não chega.
    pub fn opening(&self) -> &'static str {
        match self {
            Self::Sheet(_) => "Abrindo a ficha…",
            Self::Creature(_) => "Abrindo o cartão…",
        }
    }

    /// O que se diz quando ele não vem. `why` não tem ponto final.
    pub fn failed(&self, why: &str) -> String {
        let what = match self {
            Self::Sheet(_) => "a ficha",
            Self::Creature(_) => "o cartão",
        };
        format!("Não deu para abrir {what}: {why}. Feche e tente de novo.")
    }
}

impl Table {
    /// O cartão da peça: nenhum na improvisada, na que não veio do painel e na que ainda não se leu.
    pub fn card(&self, piece: u32) -> Option<Card> {
        let own = self.own(piece)?;
        let sheet = own.sheet.clone().filter(|id| is_uuid(id));
        // o id entra em endereços
        let plain = |id: &String| {
            let slug = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            !id.is_empty() && id.bytes().all(slug)
        };
        let creature = own.creature.clone().filter(plain);
        sheet
            .map(Card::Sheet)
            .or_else(|| creature.map(Card::Creature))
    }
}

/// O que [`super::Aside::Sheet`] devolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    /// A ficha crua.
    pub raw: String,
    /// O endereço do retrato, já assinado.
    pub portrait: Option<String>,
    /// O enquadramento do retrato, como o banco o guarda.
    pub framing: Option<String>,
}

/// Lê a resposta de [`super::Aside::Sheet`].
///
/// # Errors
///
/// Por que não há ficha, sem ponto final.
pub fn read_sheet(text: &str) -> Result<Sheet, &'static str> {
    let rows = array_items(text).ok_or("a resposta do banco não abre")?;
    let row = rows.first().ok_or(GONE)?;
    let row = object_fields(row).ok_or("a resposta do banco não abre")?;
    let of = |k: &str| row.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let text = |k: &str| of(k).and_then(|v| json_string(&v));
    Ok(Sheet {
        name: text("nome").unwrap_or_default(),
        raw: of("ficha").unwrap_or_else(|| "{}".to_owned()),
        portrait: text("retrato"),
        framing: of("imagem_pos"),
    })
}

#[cfg(test)]
mod tests {
    use centelha_grid::clock::Mode;

    use super::super::read_own;
    use super::super::tests::{log_through, map};
    use super::*;

    const ANA: &str = "00000000-0000-4000-9000-000000000001";

    /// A linha do banco da peça 1, com a ficha e a criatura dadas.
    fn table(source: &str, sheet: &str, creature: &str) -> Table {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let row = format!(
            r#"[{{"peca":1,"nome":"X","origem":"{source}","ficha":{sheet},"criatura":{creature},"numeros":{{}}}}]"#
        );
        t.read_own(read_own(&row).unwrap());
        t
    }

    #[test]
    fn only_the_piece_of_a_sheet_or_a_creature_has_a_card() {
        let ana = format!("\"{ANA}\"");
        let of = |s: &str, sheet: &str, c: &str| table(s, sheet, c).card(1);
        assert_eq!(of("ficha", &ana, "null"), Some(Card::Sheet(ANA.to_owned())));
        let rats = Some(Card::Creature("enxame-de-ratos".to_owned()));
        assert_eq!(of("criatura", "null", "\"enxame-de-ratos\""), rats);
        assert_eq!(of("improvisada", "null", "null"), None);
        assert_eq!(table("ficha", &ana, "null").card(3), None, "outra peça");
        // o que não é um id não vira endereço
        for bad in ["\"\"", "\"../x\"", "\"Lobo\"", "\"a b\"", "7"] {
            assert_eq!(of("criatura", "null", bad), None, "{bad}");
            assert_eq!(of("ficha", bad, "null"), None, "{bad}");
        }
    }

    #[test]
    fn the_words_and_the_page_of_each_card() {
        let sheet = Card::Sheet(ANA.to_owned());
        let wolf = Card::Creature("lobo".to_owned());
        assert_eq!(
            [sheet.verb(), wolf.verb()],
            ["Ver a ficha", "Ver o cartão do bestiário"]
        );
        for base in ["/centelha/", "/centelha"] {
            assert_eq!(sheet.page(base).1, format!("/centelha/personagem?id={ANA}"));
            assert_eq!(wolf.page(base).1, "/centelha/bestiario/#lobo");
        }
        assert_eq!(wolf.page("/").1, "/bestiario/#lobo");
        assert_eq!(
            sheet.failed(GONE),
            "Não deu para abrir a ficha: a ficha foi apagada, ou saiu desta mesa. Feche e tente de novo."
        );
        assert!(
            wolf.failed("x")
                .starts_with("Não deu para abrir o cartão: x.")
        );
        assert!(sheet.note().contains("quando entrou") && !wolf.note().contains("ficha"));
        assert_ne!(sheet.opening(), wolf.opening());
    }

    #[test]
    fn the_sheet_comes_as_the_bank_wrote_it() {
        // a ordem dos campos e os números não mudam: quem desenha o cartão os lê como estão
        let sheet = r#"{"z": 1.50, "a": ["]", "}"]}"#;
        let row = format!(r#"[{{"nome": "Ana \"A\"", "ficha": {sheet}}}]"#);
        let got = read_sheet(&row).unwrap();
        assert_eq!((got.name.as_str(), got.raw.as_str()), ("Ana \"A\"", sheet));
        assert_eq!((got.portrait, got.framing), (None, None));
        let framed =
            r#"[{"nome":"Ana","ficha":{},"imagem_pos":{"x":10},"retrato":"https://x/r?t=1"}]"#;
        let got = read_sheet(framed).unwrap();
        assert_eq!(got.portrait.as_deref(), Some("https://x/r?t=1"));
        assert_eq!(got.framing.as_deref(), Some(r#"{"x":10}"#));
        assert_eq!(read_sheet("[]"), Err(GONE));
        assert!(read_sheet("{}").is_err_and(|w| w != GONE));
        assert!(read_sheet("[1]").is_err());
        let empty = read_sheet("[{}]").unwrap();
        assert_eq!((empty.name.as_str(), empty.raw.as_str()), ("", "{}"));
    }
}
