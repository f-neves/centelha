//! A ficha resumida que se abre pela peça (ADR 0022), na tela do Mestre e na de quem joga: o que se diz em volta dela e a
//! leitura da resposta. O desenho é do pacote dela, que a página só baixa no clique.

use crate::raw::{array_items, json_string, object_fields};

/// O texto do botão e da linha do menu.
pub const SEE: &str = "Ver a ficha";
pub const OPENING: &str = "Abrindo a ficha…";
/// O que se diz em cima do cartão: ele não acompanha o combate.
pub const NOTE: &str = "A ficha como está agora. A peça tem os números de quando entrou, e a Vida que vale é a do tabuleiro.";
/// O que se diz a quem joga quando a peça não dá ficha nenhuma, por qualquer motivo.
pub const NONE: &str = "Esta peça não tem uma ficha que você possa abrir.";
const TORN: &str = "a resposta do banco não abre";

/// O link da ficha completa: o texto e o endereço. `base` é o caminho do site.
pub fn page(base: &str, id: &str) -> (&'static str, String) {
    let base = base.trim_end_matches('/');
    (
        "Abrir a ficha completa",
        format!("{base}/personagem?id={id}"),
    )
}

/// O que se diz quando `what` não vem. `why` não tem ponto final.
pub fn failed(what: &str, why: &str) -> String {
    format!("Não deu para abrir {what}: {why}. Feche e tente de novo.")
}

/// A ficha que o banco deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    /// A ficha crua.
    pub raw: String,
    /// O endereço do retrato, já assinado.
    pub portrait: Option<String>,
    /// O enquadramento do retrato, como o banco o guarda.
    pub framing: Option<String>,
    /// O id dela, quando a resposta o diz.
    pub id: Option<String>,
}

/// Lê a resposta do banco: nada, se ela não traz ficha nenhuma.
///
/// # Errors
///
/// A resposta que não se lê, sem ponto final.
pub fn read(text: &str) -> Result<Option<Sheet>, &'static str> {
    let rows = array_items(text).ok_or(TORN)?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let row = object_fields(row).ok_or(TORN)?;
    let of = |k: &str| row.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let text = |k: &str| of(k).and_then(|v| json_string(&v));
    Ok(Some(Sheet {
        name: text("nome").unwrap_or_default(),
        raw: of("ficha").unwrap_or_else(|| "{}".to_owned()),
        portrait: text("retrato"),
        framing: of("imagem_pos"),
        id: text("id"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_with_and_without_a_sheet() {
        assert_eq!(read("[]"), Ok(None));
        for torn in ["null", "{}", "[1]", ""] {
            assert_eq!(read(torn), Err(TORN), "{torn}");
        }
        let got = read(r#"[{"nome":"Ana","ficha":{"b":1.50,"a":2},"id":"x"}]"#);
        let got = got.unwrap().unwrap();
        assert_eq!(got.raw, r#"{"b":1.50,"a":2}"#);
        assert_eq!((got.name.as_str(), got.id.as_deref()), ("Ana", Some("x")));
    }
}
