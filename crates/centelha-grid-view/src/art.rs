//! A ilustração de cada peça do combate: qual imagem ela mostra e em que camada do desenho a imagem fica. As duas páginas
//! leem a mesma lista pública, com o nome e a imagem de cada criatura do bestiário. A do jogador parte só do nome que o
//! grupo já vê; a do Mestre conhece a criatura da peça e, sem ela, usa a mesma regra do nome.

use crate::scene::{FRAME, Piece, art_size};

/// Quantas imagens diferentes cabem no desenho ao mesmo tempo (o WebGL2 garante 256 camadas; cada uma gasta 1,4 MB da
/// placa de vídeo). A peça da que passa disto fica sem imagem.
pub const MAX_LAYERS: usize = 64;

/// A camada da peça sem ilustração: nenhuma.
pub const NO_LAYER: u32 = u32::MAX;

/// O texto sem acento e em minúsculas.
pub(crate) fn folded(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        // o acento escrito à parte da letra
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect()
}

/// O nome como se compara: sem acento, sem maiúscula e sem espaço sobrando.
fn compared(name: &str) -> String {
    let words: Vec<String> = name.split_whitespace().map(folded).collect();
    words.join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picture {
    id: String,
    name: String,
    src: String,
}

/// A lista das criaturas do bestiário, com a imagem de cada uma.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gallery {
    list: Vec<Picture>,
}

impl Gallery {
    /// De cada criatura, o id, o nome e o endereço da imagem (vazio, se não tem).
    pub fn new(rows: impl IntoIterator<Item = [String; 3]>) -> Self {
        let list = rows
            .into_iter()
            .map(|[id, name, src]| Picture {
                id,
                name: compared(&name),
                src,
            })
            .collect();
        Self { list }
    }

    /// A imagem da criatura.
    pub fn of_creature(&self, id: &str) -> Option<&str> {
        let found = self.list.iter().find(|p| p.id == id)?;
        Some(found.src.as_str()).filter(|s| !s.is_empty())
    }

    /// A imagem da criatura que tem este nome, inteiro, com ou sem o número da peça no fim ("Lobo 2"). O nome que duas
    /// criaturas têm não diz qual é: fica sem imagem.
    pub fn of_name(&self, name: &str) -> Option<&str> {
        let name = compared(name);
        let stem = name
            .rsplit_once(' ')
            .filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit()))
            .map(|(stem, _)| stem);
        let mut found = self
            .list
            .iter()
            .filter(|p| p.name == name || stem == Some(p.name.as_str()));
        let one = found.next().filter(|_| found.next().is_none())?;
        Some(one.src.as_str()).filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// O pedido saiu.
    Asked,
    /// Chegou, com esta largura e esta altura.
    Here(u32, u32),
    /// Não chegou: não se pede de novo.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    src: String,
    state: State,
}

/// As imagens das peças do combate: uma camada por imagem, dividida por todas as peças que a mostram.
#[derive(Debug, Clone, Default)]
pub struct Arts {
    slots: Vec<Slot>,
    /// A imagem de cada peça.
    worn: Vec<(u32, String)>,
}

impl Arts {
    /// As imagens das peças de agora. Devolve as que falta baixar, com a camada de cada uma. A camada de uma imagem que
    /// ninguém mostra mais só é tomada quando não há outra livre.
    pub fn wear(&mut self, worn: Vec<(u32, String)>) -> Vec<(usize, String)> {
        self.worn = worn;
        let mut asked = Vec::new();
        for (_, src) in &self.worn {
            if self.slots.iter().any(|s| s.src == *src) {
                continue;
            }
            let slot = Slot {
                src: src.clone(),
                state: State::Asked,
            };
            let at = if self.slots.len() < MAX_LAYERS {
                self.slots.push(slot);
                self.slots.len() - 1
            } else {
                let free = |s: &Slot| self.worn.iter().all(|(_, w)| *w != s.src);
                let Some(at) = self.slots.iter().position(free) else {
                    continue;
                };
                self.slots[at] = slot;
                at
            };
            asked.push((at, src.clone()));
        }
        asked
    }

    /// A imagem chegou, com o tamanho dela, ou não veio. Devolve a camada, se ela ainda tem uma.
    pub fn came(&mut self, src: &str, size: Option<(u32, u32)>) -> Option<usize> {
        let at = self.slots.iter().position(|s| s.src == src)?;
        self.slots[at].state = size.map_or(State::Failed, |(w, h)| State::Here(w, h));
        Some(at)
    }

    /// Alguma imagem ainda está vindo.
    pub fn waiting(&self) -> bool {
        self.slots.iter().any(|s| s.state == State::Asked)
    }

    /// A imagem que a peça mostra agora.
    pub fn shown(&self, piece: u32) -> Option<&str> {
        self.of(piece).map(|(at, _)| self.slots[at].src.as_str())
    }

    fn of(&self, piece: u32) -> Option<(usize, (u32, u32))> {
        let (_, src) = self.worn.iter().find(|(id, _)| *id == piece)?;
        let at = self.slots.iter().position(|s| s.src == *src)?;
        match self.slots[at].state {
            State::Here(w, h) => Some((at, (w, h))),
            State::Asked | State::Failed => None,
        }
    }

    /// Põe em cada peça da cena a camada e o tamanho do cartão da imagem dela. A que não tem, ou cuja imagem não chegou,
    /// fica com o cartão liso.
    pub fn dress(&self, ids: &[u32], pieces: &mut [Piece]) {
        for (p, &id) in pieces.iter_mut().zip(ids) {
            let found = self.of(id);
            let (w, h) = found.map_or((1, 1), |(_, size)| size);
            let (w, h) = art_size(w, h);
            p.layer = found.map_or(NO_LAYER, |(at, _)| at as u32);
            p.width = w + 2.0 * FRAME;
            p.height = h + 2.0 * FRAME;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gallery() -> Gallery {
        let row = |id: &str, name: &str, src: &str| [id, name, src].map(str::to_owned);
        Gallery::new([
            row("lobo", "Lobo", "/lobo.webp"),
            row("lobo-atroz", "Lobo Atroz", "/atroz.webp"),
            row("dragao", "Dragão  de Água", "/dragao.webp"),
            row("urso-a", "Urso-Pardo", "/a.webp"),
            row("urso-b", "Urso-pardo", ""),
            row("sem", "Elemental", ""),
        ])
    }

    #[test]
    fn the_name_matches_whole_and_only_whole() {
        let g = gallery();
        for name in ["Lobo", "LOBO", "  lobo ", "Lobo 2", "lobo   13"] {
            assert_eq!(g.of_name(name), Some("/lobo.webp"), "{name}");
        }
        for name in [
            "DRAGAO DE AGUA",
            "Dragão de Água 3",
            "dragã\u{303}o de água",
        ] {
            assert_eq!(g.of_name(name), Some("/dragao.webp"), "{name}");
        }
        for name in [
            "", " ", "2", "Lob", "Lobos", "Lobo2", "Lobo mau", "O Lobo", "Lobo 2 3", "Lobo II",
            "Sombra",
        ] {
            assert_eq!(g.of_name(name), None, "{name}");
        }
    }

    #[test]
    fn two_creatures_with_the_name_leave_no_image() {
        let g = gallery();
        assert_eq!(g.of_name("Urso-Pardo"), None);
        assert_eq!(g.of_name("urso-pardo 2"), None);
        // a criatura da peça não deixa dúvida
        assert_eq!(g.of_creature("urso-a"), Some("/a.webp"));
        assert_eq!(g.of_creature("urso-b"), None);
        assert_eq!(g.of_creature("nenhuma"), None);
        assert_eq!(g.of_name("Elemental"), None);
    }

    fn worn(list: &[(u32, &str)]) -> Vec<(u32, String)> {
        list.iter().map(|&(id, s)| (id, s.to_owned())).collect()
    }

    #[test]
    fn each_image_is_asked_once_and_the_one_that_fails_leaves_the_piece_plain() {
        let mut a = Arts::default();
        let asked = a.wear(worn(&[(1, "/a"), (2, "/b"), (3, "/a")]));
        assert_eq!(asked, vec![(0, "/a".to_owned()), (1, "/b".to_owned())]);
        assert!(a.waiting());
        assert_eq!(a.shown(1), None);
        assert_eq!(a.came("/a", Some((400, 200))), Some(0));
        assert_eq!(a.came("/b", None), Some(1));
        assert!(!a.waiting());
        assert_eq!((a.shown(1), a.shown(3)), (Some("/a"), Some("/a")));
        assert_eq!((a.shown(2), a.shown(9)), (None, None));
        assert!(a.wear(worn(&[(1, "/a"), (2, "/b")])).is_empty());
        // a peça 3 já não a mostra
        assert_eq!(a.shown(3), None);
        assert_eq!(a.came("/outra", Some((1, 1))), None);
    }

    #[test]
    fn past_the_limit_the_piece_stays_plain_until_a_layer_is_free() {
        let mut a = Arts::default();
        let many: Vec<(u32, String)> = (0..70).map(|i| (i, format!("/{i}"))).collect();
        assert_eq!(a.wear(many.clone()).len(), MAX_LAYERS);
        for (_, src) in &many {
            a.came(src, Some((10, 10)));
        }
        assert!(a.shown(63).is_some());
        assert_eq!(a.shown(64), None);
        // sai a peça 5: a primeira das que esperavam toma a camada dela
        let fewer: Vec<_> = many.into_iter().filter(|(id, _)| *id != 5).collect();
        assert_eq!(a.wear(fewer), vec![(5, "/64".to_owned())]);
        assert_eq!(a.came("/5", Some((10, 10))), None);
        assert_eq!(a.came("/64", Some((10, 10))), Some(5));
        assert_eq!(a.shown(64), Some("/64"));
    }

    #[test]
    fn the_card_takes_the_shape_of_the_whole_image() {
        let art = |w, h| crate::scene::Art {
            name: String::new(),
            width: w,
            height: h,
        };
        let mut pieces: Vec<Piece> = (0..2)
            .map(|_| crate::scene::piece(&[], 1.0, 1.0, 0.0, 0, &art(1, 1)))
            .collect();
        let plain = pieces[0].clone();
        let wide = crate::scene::piece(&[], 1.0, 1.0, 0.0, 0, &art(600, 400));
        let mut a = Arts::default();
        a.wear(worn(&[(7, "/a")]));
        a.dress(&[7, 8], &mut pieces);
        assert_eq!((pieces[0].layer, pieces[0].width), (NO_LAYER, plain.width));
        a.came("/a", Some((600, 400)));
        a.dress(&[7, 8], &mut pieces);
        assert_eq!(pieces[0], wide);
        assert_eq!(pieces[1].layer, NO_LAYER);
        // sem a imagem de novo, o cartão volta a ser o liso
        a.wear(Vec::new());
        a.dress(&[7, 8], &mut pieces);
        assert_eq!((pieces[0].layer, pieces[0].width), (NO_LAYER, plain.width));
    }
}
