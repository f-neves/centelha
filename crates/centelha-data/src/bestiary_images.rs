//! O índice das imagens do bestiário: `content/data/bestiario-imagens.json`.
//!
//! É o que o carrossel do card e a galeria "Ver todas" leem: para cada
//! criatura (pelo `id`), a lista das imagens com o arquivo, a miniatura, o
//! sexo de quem aparece, a legenda e o estilo. As imagens são as de
//! `content/public/bestiario/` (R10: nenhuma é cortada).
//!
//! A leitura é tolerante como a do site atual (`lerIndice`, `src/lib/
//! bestiario-imagens.ts`): nada quebra. Índice ausente, malformado ou
//! incompleto dá um índice vazio ou uma lista menor, e a criatura sem entrada
//! válida segue com a imagem de sempre. Por isso `parse_bestiary_images` não
//! devolve erro.

use serde_json::Value;

/// Quantas imagens o carrossel mostra; o resto fica na galeria "Ver todas".
pub const MAX_CAROUSEL: usize = 8;

/// O estilo que o carrossel mostra hoje.
pub const DEFAULT_STYLE: &str = "padrao";

/// O sexo de quem aparece na imagem (`sexo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSex {
    Man,
    Woman,
}

impl ImageSex {
    /// O texto do arquivo (`homem`, `mulher`).
    pub fn id(self) -> &'static str {
        match self {
            ImageSex::Man => "homem",
            ImageSex::Woman => "mulher",
        }
    }
}

/// Uma imagem de uma criatura.
#[derive(Debug, Clone, PartialEq)]
pub struct CreatureImage {
    /// `n`: a posição na lista da criatura (a que o arquivo escreve, ou a
    /// posição de 1 em diante quando falta).
    pub number: f64,
    /// `arquivo`: o webp grande.
    pub file: String,
    /// `mini`: o webp da miniatura.
    pub thumbnail: String,
    /// `sexo`: `None` quando a imagem não diz.
    pub sex: Option<ImageSex>,
    /// `legenda`, sem as bordas em branco.
    pub caption: String,
    /// `estilo` (`padrao` quando falta).
    pub style: String,
    /// `original`: o nome do arquivo de origem (vazio quando falta).
    pub original: String,
}

/// O índice: as criaturas na ordem do arquivo, cada uma com as imagens válidas.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BestiaryImages {
    entries: Vec<(String, Vec<CreatureImage>)>,
}

/// O que `images_of` devolve (`ImagensDaCriatura`).
#[derive(Debug, Clone, PartialEq)]
pub struct CreatureImages {
    /// As que o carrossel mostra: as `max` primeiras, por `n`.
    pub items: Vec<CreatureImage>,
    /// Todas as do estilo, por `n` (a galeria "Ver todas").
    pub all: Vec<CreatureImage>,
}

impl CreatureImages {
    /// Quantas há no total.
    pub fn total(&self) -> usize {
        self.all.len()
    }
}

/// Só um nome de arquivo webp, sem pasta nem "..": começa por letra ou
/// algarismo, depois letras, algarismos, ponto, sublinhado e hífen, e termina
/// em `.webp` (`NOME_OK`).
fn is_webp_name(s: &str) -> bool {
    let Some(stem) = s.strip_suffix(".webp") else {
        return false;
    };
    let mut chars = stem.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a posição é um índice numa lista do JSON, muito abaixo de 2^53: a conversão é exata"
)]
fn valid_image(raw: &Value, position: usize) -> Option<CreatureImage> {
    let o = raw.as_object()?;
    let file = o.get("arquivo")?.as_str().filter(|s| is_webp_name(s))?;
    let thumbnail = o.get("mini")?.as_str().filter(|s| is_webp_name(s))?;
    let number = match o.get("n").and_then(Value::as_f64) {
        Some(n) if n.is_finite() => n,
        _ => (position + 1) as f64,
    };
    let text = |k: &str| o.get(k).and_then(Value::as_str);
    Some(CreatureImage {
        number,
        file: file.to_owned(),
        thumbnail: thumbnail.to_owned(),
        sex: match text("sexo") {
            Some("homem") => Some(ImageSex::Man),
            Some("mulher") => Some(ImageSex::Woman),
            _ => None,
        },
        caption: text("legenda")
            .map_or("", |s| s.trim_matches(is_js_space))
            .to_owned(),
        style: text("estilo")
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_STYLE)
            .to_owned(),
        original: text("original").unwrap_or("").to_owned(),
    })
}

/// O espaço do `trim` do JavaScript.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

impl BestiaryImages {
    /// `lerIndice`: o índice de um valor JSON já lido. Qualquer coisa que não
    /// seja o formato esperado vale pouco ou nada: um valor que não é objeto
    /// dá o índice vazio, uma entrada que não é lista é ignorada, e a imagem
    /// sem arquivo ou miniatura válidos cai fora.
    pub fn from_value(raw: &Value) -> BestiaryImages {
        let Some(map) = raw.as_object() else {
            return BestiaryImages::default();
        };
        let entries = map
            .iter()
            .filter_map(|(id, list)| {
                let images: Vec<CreatureImage> = list
                    .as_array()?
                    .iter()
                    .enumerate()
                    .filter_map(|(i, x)| valid_image(x, i))
                    .collect();
                (!images.is_empty()).then(|| (id.clone(), images))
            })
            .collect();
        BestiaryImages { entries }
    }

    /// Os ids das criaturas com imagem, na ordem do arquivo.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(id, _)| id.as_str())
    }

    /// As imagens válidas de uma criatura, na ordem do arquivo.
    pub fn get(&self, id: &str) -> Option<&[CreatureImage]> {
        self.entries
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v.as_slice())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `imagensDe`: as imagens de uma criatura no `style` pedido, só as que
    /// `exists` confirma (o arquivo e a miniatura), por `n`; dois com o mesmo
    /// `n` valem uma posição só (fica a primeira). `items` são as `max`
    /// primeiras (o carrossel); `all`, todas (a galeria).
    pub fn images_of(
        &self,
        id: &str,
        style: &str,
        max: usize,
        exists: Option<&dyn Fn(&str) -> bool>,
    ) -> CreatureImages {
        let mut all: Vec<CreatureImage> = self
            .get(id)
            .unwrap_or(&[])
            .iter()
            .filter(|x| x.style == style)
            .filter(|x| exists.is_none_or(|e| e(&x.file) && e(&x.thumbnail)))
            .cloned()
            .collect();
        all.sort_by(|a, b| a.number.total_cmp(&b.number));
        let mut seen: Vec<f64> = Vec::new();
        all.retain(|x| {
            if seen.contains(&x.number) {
                false
            } else {
                seen.push(x.number);
                true
            }
        });
        let items = all.iter().take(max).cloned().collect();
        CreatureImages { items, all }
    }
}

/// Lê `bestiario-imagens.json` a partir do texto. JSON inválido vale como
/// índice ausente.
pub fn parse_bestiary_images(json: &str) -> BestiaryImages {
    serde_json::from_str::<Value>(json).map_or_default(|v| BestiaryImages::from_value(&v))
}

/// Lê `<content_dir>/data/bestiario-imagens.json` (só no nativo). Arquivo
/// ausente ou ilegível vale como índice ausente.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_bestiary_images(content_dir: &std::path::Path) -> BestiaryImages {
    std::fs::read_to_string(content_dir.join("data").join("bestiario-imagens.json"))
        .map_or_default(|t| parse_bestiary_images(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"{"aboleth":[{"n":1,"arquivo":"aboleth_01.webp","mini":"aboleth_01_mini.webp",
        "sexo":null,"legenda":"  Aboleth ","estilo":"padrao","original":"aboleth.png"}]}"#;

    #[test]
    fn reads_an_image() {
        let index = parse_bestiary_images(ONE);
        let img = &index.get("aboleth").unwrap()[0];
        assert_eq!(img.number, 1.0);
        assert_eq!(img.file, "aboleth_01.webp");
        assert_eq!(img.sex, None);
        assert_eq!(img.caption, "Aboleth");
        assert_eq!(img.original, "aboleth.png");
    }

    #[test]
    fn anything_malformed_is_empty_or_smaller() {
        assert!(parse_bestiary_images("não é json").is_empty());
        assert!(parse_bestiary_images("[]").is_empty());
        assert!(parse_bestiary_images(r#"{"a": 3, "b": []}"#).is_empty());
        // arquivo com pasta, sem a extensão ou com o nome começando por ponto
        for bad in [
            "../x.webp",
            "a/b.webp",
            "x.png",
            ".webp",
            "-a.webp",
            "a b.webp",
        ] {
            let json = format!(r#"{{"a":[{{"arquivo":"{bad}","mini":"m.webp"}}]}}"#);
            assert!(parse_bestiary_images(&json).is_empty(), "{bad}");
        }
    }

    #[test]
    fn missing_fields_take_the_defaults() {
        let json = r#"{"a":[{"arquivo":"x.webp","mini":"m.webp","sexo":"outro","estilo":""}]}"#;
        let index = parse_bestiary_images(json);
        let img = &index.get("a").unwrap()[0];
        assert_eq!((img.number, img.sex), (1.0, None));
        assert_eq!((img.style.as_str(), img.original.as_str()), ("padrao", ""));
    }

    #[test]
    fn two_images_with_the_same_number_keep_the_first() {
        let json = r#"{"a":[
            {"n":2,"arquivo":"b.webp","mini":"bm.webp"},
            {"n":1,"arquivo":"a.webp","mini":"am.webp"},
            {"n":2,"arquivo":"c.webp","mini":"cm.webp"}]}"#;
        let index = parse_bestiary_images(json);
        let got = index.images_of("a", DEFAULT_STYLE, MAX_CAROUSEL, None);
        let files: Vec<&str> = got.all.iter().map(|x| x.file.as_str()).collect();
        assert_eq!(files, ["a.webp", "b.webp"]);
        assert_eq!(got.items.len(), 2);
        assert_eq!(index.images_of("a", DEFAULT_STYLE, 1, None).items.len(), 1);
        assert_eq!(index.images_of("a", "outro", 8, None).total(), 0);
        let only_a: &dyn Fn(&str) -> bool = &|f| f.starts_with('a');
        assert_eq!(
            index.images_of("a", DEFAULT_STYLE, 8, Some(only_a)).total(),
            1
        );
    }
}
