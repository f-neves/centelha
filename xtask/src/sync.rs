//! A cópia histórica foi encerrada quando o conteúdo passou a ser editado aqui (ADR 0013).

pub(crate) fn run() -> Result<(), String> {
    Err(
        "sync-content desativado: content/ é a fonte do site. Edite os arquivos neste repositório."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::run;

    const GALLERY_FROM: &str = "public/bestiario-galeria";

    fn gallery_names_in_index(index: &str) -> BTreeSet<&str> {
        let parts: Vec<_> = index.split('"').collect();
        parts
            .windows(3)
            .filter(|part| matches!(part[0], "arquivo" | "mini") && part[1].trim() == ":")
            .map(|part| part[2])
            .collect()
    }

    #[test]
    fn sync_content_refuses_to_replace_the_source() {
        let message = run().unwrap_err();
        assert!(message.contains("content/ é a fonte do site"));
    }

    #[test]
    fn gallery_names_from_index() {
        let index = r#"{"aasimar":[{"n":1,"arquivo":"aasimar_01.webp","mini":"aasimar_01_mini.webp","original":"aasimar_x.webp"}],
            "aguia-gigante":[{"arquivo": "aguia-gigante_01.webp","mini": "aguia-gigante_01_mini.webp"}]}"#;
        assert_eq!(
            gallery_names_in_index(index),
            BTreeSet::from([
                "aasimar_01.webp",
                "aasimar_01_mini.webp",
                "aguia-gigante_01.webp",
                "aguia-gigante_01_mini.webp",
            ])
        );
    }

    /// Em `content/`: cada imagem e miniatura que o índice cita está na
    /// galeria (a galeria pode ter um arquivo que o índice ainda não cita).
    #[test]
    fn content_has_every_indexed_gallery_file() {
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let index = fs::read_to_string(content.join("data/bestiario-imagens.json")).unwrap();
        let dir = content.join(GALLERY_FROM);
        let present: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let present: BTreeSet<_> = present.iter().map(String::as_str).collect();
        let missing: Vec<_> = gallery_names_in_index(&index)
            .into_iter()
            .filter(|name| !present.contains(name))
            .collect();
        assert!(
            missing.is_empty(),
            "content/public/bestiario-galeria sem: {missing:?}"
        );
    }
}
