//! As imagens de uma criatura, pela regra da página do bestiário: a galeria do índice
//! (`content/data/bestiario-imagens.json`), na ordem dele, com os arquivos que existem; sem galeria, as `imagens` da
//! própria criatura. O bestiário, a mesa (`dados/mesa-bestiario.json`) e o Grid de teste escolhem por aqui.
//!
//! O JSON da criatura não muda: ele segue o site atual, e a galeria entra só no que as telas mostram.

use std::path::{Path, PathBuf};

use centelha_data::bestiary_images::{BestiaryImages, CreatureImages, DEFAULT_STYLE, MAX_CAROUSEL};
use leptos::serde_json::Value;

use super::bestiary::GALLERY_DIR;

/// O índice e a pasta em que os arquivos têm de estar.
#[derive(Debug, Clone)]
pub struct CreatureArt {
    index: BestiaryImages,
    public: PathBuf,
}

impl CreatureArt {
    /// Lê o índice de `<content_dir>/data/`.
    pub fn load(content_dir: &Path) -> Self {
        Self {
            index: centelha_data::load_bestiary_images(content_dir),
            public: content_dir.join("public"),
        }
    }

    /// A pasta das imagens (`content/public/`).
    pub fn public(&self) -> &Path {
        &self.public
    }

    /// A galeria da criatura; vazia quando ela não tem.
    pub fn gallery(&self, id: &str) -> CreatureImages {
        let dir = self.public.join(GALLERY_DIR);
        let exists = |f: &str| dir.join(f).is_file();
        self.index
            .images_of(id, DEFAULT_STYLE, MAX_CAROUSEL, Some(&exists))
    }

    /// Os caminhos das imagens da criatura, sem a base do site: a galeria inteira, ou as `imagens` dela.
    pub fn paths(&self, creature: &Value) -> Vec<Value> {
        let id = creature
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let found = self.gallery(id).all;
        if found.is_empty() {
            return creature
                .get("imagens")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
        }
        found
            .iter()
            .map(|i| Value::String(format!("{GALLERY_DIR}/{}", i.file)))
            .collect()
    }
}
