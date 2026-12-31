//! As ilustrações das peças nas páginas do combate: a lista pública das criaturas e as imagens, pedidas depois do primeiro
//! quadro. O tabuleiro abre e joga sem esperar por elas; o que não vem deixa a peça como estava.

use js_sys::{Array, JSON};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{ImageBitmap, ImageBitmapOptions, PremultiplyAlpha, ResizeQuality, Window};

use super::stage::Stage;
use super::{bitmap, fetch_blob, fetch_text};
use crate::art::{Arts, Gallery, MAX_LAYERS};

/// O atributo do canvas com o endereço da lista.
const LIST: &str = "data-ilustracoes";
/// Quantas camadas a textura ganha de cada vez, no começo.
const FIRST_LAYERS: usize = 8;

/// A imagem já no tamanho da camada, e o tamanho que ela tinha.
type Loaded = (ImageBitmap, (u32, u32));

/// O que chegou da rede.
pub(super) enum Came {
    List(Gallery),
    Image(String, Option<Loaded>),
}

#[derive(Default)]
pub(super) struct Pictures {
    list: Option<Gallery>,
    asked: bool,
    arts: Arts,
    /// As que falta pedir, pedidas no fim do quadro.
    due: Vec<String>,
    /// As que chegaram, por camada, e as que ainda não subiram para o desenho.
    images: Vec<Option<ImageBitmap>>,
    queue: Vec<usize>,
}

/// Lê a lista: de cada criatura, o id, o nome e o endereço da imagem.
fn read_list(text: &str) -> Option<Gallery> {
    let rows = Array::from(&JSON::parse(text).ok()?);
    Some(Gallery::new(rows.iter().map(|r| {
        let r = Array::from(&r);
        [0, 1, 2].map(|i| r.get(i).as_string().unwrap_or_default())
    })))
}

async fn load_image(win: &Window, src: &str, layer: u32) -> Result<Loaded, JsValue> {
    let blob = fetch_blob(win, src).await?;
    let whole = bitmap(win.create_image_bitmap_with_blob(&blob)).await?;
    let size = (whole.width(), whole.height());
    whole.close();
    let o = ImageBitmapOptions::new();
    o.set_resize_width(layer);
    o.set_resize_height(layer);
    o.set_resize_quality(ResizeQuality::High);
    o.set_premultiply_alpha(PremultiplyAlpha::Premultiply);
    let image =
        bitmap(win.create_image_bitmap_with_blob_and_image_bitmap_options(&blob, &o)).await?;
    Ok((image, size))
}

impl Stage {
    /// Põe em cada peça a imagem que `of` diz, pela lista. Sem a lista, nada muda.
    pub(super) fn wear(&mut self, of: impl Fn(u32, &Gallery) -> Option<String>) {
        let Some(list) = &self.pictures.list else {
            return;
        };
        let worn = self
            .ids
            .iter()
            .filter_map(|&id| Some((id, of(id, list)?)))
            .collect();
        for (at, src) in self.pictures.arts.wear(worn) {
            if let Some(r) = self.r.as_mut() {
                r.drop_art(at);
            }
            if let Some(old) = self.pictures.images.get_mut(at) {
                *old = None;
            }
            self.pictures.due.push(src);
        }
        self.dress();
    }

    fn dress(&mut self) {
        self.pictures.arts.dress(&self.ids, &mut self.scene.pieces);
        self.dirty_inst = true;
        self.request();
    }

    /// Depois do quadro: pede a lista, uma vez, e as imagens que faltam. `came` recebe o que chega.
    pub(super) fn ask_pictures(&mut self, came: fn(Came)) {
        if !std::mem::replace(&mut self.pictures.asked, true)
            && let Some(url) = self.canvas().get_attribute(LIST)
        {
            let win = self.win.clone();
            spawn_local(async move {
                let text = fetch_text(&win, &url).await.ok();
                if let Some(list) = text.as_deref().and_then(read_list) {
                    came(Came::List(list));
                }
            });
        }
        let layer = self.cfg.layer as u32;
        for src in self.pictures.due.drain(..) {
            let win = self.win.clone();
            spawn_local(async move {
                let got = load_image(&win, &src, layer).await.ok();
                came(Came::Image(src, got));
            });
        }
    }

    /// O endereço da imagem da criatura, se a lista já chegou.
    #[cfg(feature = "mestre")]
    pub(super) fn creature_picture(&self, id: &str) -> Option<String> {
        let list = self.pictures.list.as_ref()?;
        list.of_creature(id).map(str::to_owned)
    }

    /// A lista chegou: quem chama veste as peças.
    pub(super) fn list_came(&mut self, list: Gallery) {
        self.pictures.list = Some(list);
    }

    /// A imagem chegou, ou não veio: a peça só muda com ela.
    pub(super) fn image_came(&mut self, src: &str, got: Option<Loaded>) {
        let p = &mut self.pictures;
        let Some(at) = p.arts.came(src, got.as_ref().map(|(_, size)| *size)) else {
            return;
        };
        if let Some((image, _)) = got {
            if p.images.len() <= at {
                p.images.resize(at + 1, None);
            }
            p.images[at] = Some(image);
            p.queue.push(at);
        }
        self.dress();
    }

    /// Sobe até duas imagens por quadro. Diz se falta alguma.
    pub(super) fn uploads(&mut self) -> bool {
        let p = &mut self.pictures;
        let Some(r) = self.r.as_mut() else {
            return false;
        };
        if p.images.len() > r.art_layers() {
            let layers = p.images.len().next_power_of_two();
            if r.grow_arts(layers.clamp(FIRST_LAYERS, MAX_LAYERS)).is_err() {
                p.queue.clear();
                return false;
            }
            p.queue = (0..p.images.len()).collect();
        }
        for _ in 0..2 {
            if p.queue.is_empty() {
                break;
            }
            let at = p.queue.remove(0);
            if let Some(Some(image)) = p.images.get(at) {
                r.unmip_arts();
                let _ = r.upload_art(at as u32, image);
                self.dirty_inst = true;
            }
        }
        if p.queue.is_empty() && !p.arts.waiting() {
            r.mip_arts();
        }
        !p.queue.is_empty()
    }

    /// O endereço da imagem que a peça mostra, já no desenho, para a P2.
    pub(super) fn picture_json(&self, id: u32) -> String {
        let up = |p: &crate::scene::Piece| self.r.as_ref().is_some_and(|r| r.has_art(p.layer));
        self.index_of(id)
            .and_then(|i| self.scene.pieces.get(i))
            .filter(|p| up(p))
            .and_then(|_| self.pictures.arts.shown(id))
            .map_or_else(|| "null".to_owned(), crate::combat::json_quoted)
    }
}
