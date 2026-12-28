//! A caixa do Desgaste em `personagem/` (G024): lê o degrau, mostra a caixa e grava cada escolha. É só um marcador:
//! nenhuma jogada da ficha muda. Os botões, o teto e o texto são do gerador (`centelha-web`, `site/sheet_page.rs`).

use std::cell::Cell;

use centelha_supabase::{Remote, StrainApi};

use crate::{UNREACHABLE_TEXT, login_url};

/// O `id` da caixa.
pub const BOX_ID: &str = "desgaste";

/// O que a caixa pede à página.
pub trait StrainPage {
    /// Mostra a caixa com o degrau; `editable` diz se quem abriu pode mudar.
    fn show(&self, degree: u32, editable: bool);
    /// O degrau escolhido agora.
    fn chosen(&self) -> u32;
    fn error(&self, text: &str);
    fn replace(&self, url: &str);
    fn here(&self) -> String;
}

/// A caixa aberta.
#[derive(Debug)]
pub struct Marker {
    id: String,
    /// O que o banco tem.
    stored: Cell<u32>,
    saving: Cell<bool>,
}

/// Lê o degrau e mostra a caixa. `None` se não deu para ler, e a caixa continua escondida.
pub async fn open(
    page: &impl StrainPage,
    api: &impl StrainApi,
    id: &str,
    editable: bool,
) -> Option<Marker> {
    let degree = api.read_strain(id).await?;
    page.show(degree, editable);
    Some(Marker {
        id: id.to_owned(),
        stored: Cell::new(degree),
        saving: Cell::new(false),
    })
}

/// Grava a escolha. Uma gravação por vez: a escolha feita durante uma delas grava quando ela termina, e vale a última.
/// A que falha volta ao que o banco tem.
pub async fn changed(page: &impl StrainPage, api: &impl StrainApi, base: &str, marker: &Marker) {
    if marker.saving.replace(true) {
        return;
    }
    loop {
        let wanted = page.chosen();
        match api.save_strain(&marker.id, wanted).await {
            Remote::Ready(Ok(stored)) => {
                marker.stored.set(stored);
                if page.chosen() != wanted {
                    continue;
                }
                page.show(stored, true);
            }
            Remote::Ready(Err(text)) => {
                page.show(marker.stored.get(), true);
                page.error(&text);
            }
            Remote::Unreachable => {
                page.show(marker.stored.get(), true);
                page.error(UNREACHABLE_TEXT);
            }
            Remote::NoSession => page.replace(&login_url(base, &page.here())),
        }
        break;
    }
    marker.saving.set(false);
}
