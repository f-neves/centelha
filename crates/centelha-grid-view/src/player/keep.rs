//! Ficar em dia (tarefa 145, fatia 3): a tela do jogador guarda a vista e o mapa, recebe o que chega do canal ou do
//! banco, em qualquer ordem, e diz o que fazer. Não abre socket nem espera nada: quem o faz é o pacote da página.
//!
//! - O lote só entra na vez dele e com o hash conferido. O repetido não faz nada; o buraco pede os que faltam, e o lote
//!   que chegou à frente espera por eles ([`MOST_AHEAD`]).
//! - O mapa novo vale a partir de um lote: fica guardado e entra junto com ele.
//! - As aberturas do mapa e as portas da vista são sempre as mesmas. Se não casam, falta uma mensagem de mapa: a tela
//!   fica no desenho de antes e pede o mapa. Assim ela nunca mostra as portas de um mapa sobre os muros de outro.

use std::collections::BTreeMap;

use centelha_grid::board::batch::apply_batch;
use centelha_grid::board::view::View;
use centelha_grid::board::wire;
use centelha_grid::map::Map;

use super::since::Since;
use super::trail::{Trail, trails};
use super::{Broken, Seat, doors_match};
use crate::unread::Unread;

/// O mapa dos jogadores como o servidor o manda: a versão, o lote a partir do qual ele vale e o texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapText {
    pub version: u64,
    pub since: u64,
    pub text: String,
}

/// Um lote como o servidor o manda: o número, o texto e o hash da vista depois dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchText {
    pub number: u64,
    pub text: String,
    pub hash: String,
}

/// O que o canal traz. Sem o texto, a mensagem não coube nele: busca-se no banco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Map {
        version: u64,
        since: u64,
        text: Option<String>,
    },
    Batch {
        number: u64,
        hash: String,
        /// A versão dos nomes.
        names: u64,
        text: Option<String>,
    },
    Names {
        version: u64,
    },
    /// O Mestre encerrou o combate, ou o reabriu: o último lote antes disso, e a versão que o aviso ocupa na conta dos
    /// nomes, sem mudar nenhum.
    Closing {
        closed: bool,
        batch: u64,
        version: u64,
    },
}

/// A resposta do banco a [`Keeper::ask`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub batches: Vec<BatchText>,
    /// Há mais lotes do que os desta resposta.
    pub more: bool,
    /// O banco não guarda mais os lotes que faltam.
    pub restart: bool,
    /// Os nomes de agora, se mudaram, e a versão deles.
    pub names: Option<Vec<(u32, String)>>,
    pub names_version: u64,
    /// O mapa de agora, se é outro.
    pub map: Option<MapText>,
    /// O combate está encerrado. Nada, se o banco não disse.
    pub closed: Option<bool>,
}

/// O que a tela tem, para o banco mandar só o que falta: o lote, a versão dos nomes e a do mapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    pub batch: u64,
    pub names: u64,
    pub map: u64,
}

/// Quantos lotes à frente da tela se guardam. O que não cabe vem do banco, com os que faltam.
const MOST_AHEAD: usize = 32;

/// O que falta fazer depois de uma novidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// Pedir ao banco o que falta.
    Ask,
    /// Abrir o combate de novo, com a vista inteira.
    Reopen,
}

/// O que a tela desenha de novo.
#[derive(Debug, Clone)]
pub struct Draw {
    pub seat: Seat,
    /// Por onde andou cada peça que se sabe por onde andou. As outras aparecem no lugar novo.
    pub trails: Vec<Trail>,
    /// O que dizer do que aconteceu, vazio se não há o quê. Nada, se o que se dizia ainda vale.
    pub said: Option<String>,
}

/// O combate do jogador em dia.
#[derive(Debug, Clone)]
pub struct Keeper {
    /// O que está à mostra: sempre uma vista e um mapa que casam.
    seat: Seat,
    /// A vista e o mapa de agora: os de `seat`, ou à frente dele enquanto não casam.
    view: View,
    map: Map,
    /// O mapa que espera o lote dele.
    next_map: Option<(u64, Map)>,
    /// Os lotes do canal que chegaram antes da vez, com a versão dos nomes de cada um.
    ahead: BTreeMap<u64, (BatchText, u64)>,
    at: Ask,
    /// Mudou algo desde o último desenho; e, se foi um lote só, por onde andaram as peças dele.
    changed: bool,
    batches: u32,
    trails: Vec<Trail>,
    /// O que os lotes desde o último desenho deixaram por dizer, e se algum mudou isso.
    since: Since,
    news: bool,
    /// O que se sabe do encerramento: vale o de versão maior, e só depois do último lote antes dele.
    closing: Option<Closing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Closing {
    closed: bool,
    batch: u64,
    version: u64,
}

impl Keeper {
    /// O combate aberto agora, com as versões que o servidor deu.
    pub fn new(seat: Seat, at: Ask) -> Self {
        Self {
            view: seat.view.clone(),
            map: seat.sent.clone(),
            seat,
            next_map: None,
            ahead: BTreeMap::new(),
            at,
            changed: true,
            batches: 0,
            trails: Vec::new(),
            since: Since::default(),
            news: false,
            closing: None,
        }
    }

    /// O que o banco disse do encerramento ao abrir. Nada, se ele não disse.
    #[must_use]
    pub fn closed_as(mut self, closed: Option<bool>) -> Self {
        self.told(closed);
        self
    }

    /// O combate está encerrado, e a tela já mostra o último lote dele. Sem saber, não.
    pub fn closed(&self) -> bool {
        self.closing
            .is_some_and(|c| c.closed && c.batch <= self.at.batch)
    }

    /// O banco disse, na versão que a tela tem agora.
    fn told(&mut self, closed: Option<bool>) {
        if let Some(closed) = closed
            && self.closing.is_none_or(|c| c.version <= self.at.names)
        {
            self.closing = Some(Closing {
                closed,
                batch: 0,
                version: self.at.names,
            });
        }
    }

    pub fn seat(&self) -> &Seat {
        &self.seat
    }

    /// O que a tela tem. A versão do mapa é a do que está em uso ou guardado, nunca a de um que não se leu.
    pub fn ask(&self) -> Ask {
        self.at
    }

    /// A vista e o mapa não casam: a tela mostra o que havia antes, e nenhum gesto vale até o mapa chegar.
    pub fn torn(&self) -> bool {
        !doors_match(&self.view, &self.map)
    }

    /// O que chegou pelo canal.
    pub fn hear(&mut self, news: News) -> Need {
        match news {
            // o repetido vem antes de tudo, com ou sem o texto
            News::Map { version, .. } if version <= self.at.map => Need::Nothing,
            News::Batch { number, .. } if number <= self.at.batch => Need::Nothing,
            News::Map { text: None, .. } | News::Batch { text: None, .. } => Need::Ask,
            News::Map {
                version,
                since,
                text: Some(text),
            } => {
                let map = MapText {
                    version,
                    since,
                    text,
                };
                if self.keep_map(&map).is_err() {
                    return Need::Ask;
                }
                self.settle()
            }
            News::Batch {
                number,
                hash,
                names,
                text: Some(text),
            } => {
                let batch = BatchText { number, text, hash };
                if number > self.at.batch + 1 {
                    if self.ahead.len() < MOST_AHEAD {
                        self.ahead.insert(number, (batch, names));
                    }
                    return Need::Ask;
                }
                match self.apply(&batch) {
                    Need::Nothing if names > self.at.names => Need::Ask,
                    Need::Nothing => self.catch_ahead(),
                    need => need,
                }
            }
            // o aviso velho: o banco, ou outro aviso, já disse mais
            News::Closing { version, .. } if self.closing.is_some_and(|c| version <= c.version) => {
                Need::Nothing
            }
            News::Closing {
                closed,
                batch,
                version,
            } => {
                self.closing = Some(Closing {
                    closed,
                    batch,
                    version,
                });
                // o aviso ocupa um número da conta dos nomes: o seguinte ao que a tela tem não esconde nome nenhum
                let next = version == self.at.names + 1;
                if next {
                    self.at.names = version;
                }
                if batch > self.at.batch || version > self.at.names {
                    Need::Ask
                } else {
                    Need::Nothing
                }
            }
            News::Names { version } if version <= self.at.names => Need::Nothing,
            News::Names { .. } => Need::Ask,
        }
    }

    /// A resposta do banco ao pedido `asked`. O que chegou pelo canal enquanto ela vinha não atrapalha: o repetido não
    /// faz nada, e a resposta velha não serve para concluir que falta algo sem conserto.
    pub fn answer(&mut self, asked: Ask, page: &Page) -> Need {
        let hopeless = if self.at == asked {
            Need::Reopen
        } else {
            Need::Ask
        };
        if page.restart {
            return hopeless;
        }
        if let Some(map) = &page.map
            && map.version > self.at.map
            && self.keep_map(map).is_err()
        {
            return Need::Reopen;
        }
        let from = self.at.batch;
        for batch in &page.batches {
            if batch.number > self.at.batch
                && (batch.number != self.at.batch + 1 || self.apply(batch) == Need::Reopen)
            {
                return Need::Reopen;
            }
        }
        self.swap_map();
        if let Some(names) = &page.names
            && page.names_version >= self.at.names
        {
            self.at.names = page.names_version;
            if self.seat.names != *names {
                self.seat.names.clone_from(names);
                self.seat.meet();
                self.changed = true;
            }
        }
        if !page.more && page.names_version >= self.at.names {
            self.told(page.closed);
        }
        if page.more {
            // sem andar nada, pedir de novo não acabaria nunca
            return if self.at.batch > from {
                Need::Ask
            } else {
                hopeless
            };
        }
        match self.settle() {
            // o banco acabou de dizer tudo, e ainda não casa
            Need::Ask => hopeless,
            Need::Nothing => {
                let need = self.catch_ahead();
                // o banco disse tudo o que tinha: o que ainda falta vem dele, e um número errado não pede para sempre
                self.ahead.clear();
                need
            }
            need @ Need::Reopen => need,
        }
    }

    /// Os lotes guardados cuja vez chegou entram. O que não serve sai, e o banco o diz de novo.
    fn catch_ahead(&mut self) -> Need {
        self.ahead = self.ahead.split_off(&(self.at.batch + 1));
        while let Some((batch, names)) = self.ahead.remove(&(self.at.batch + 1)) {
            if self.apply(&batch) != Need::Nothing || names > self.at.names {
                return Need::Ask;
            }
        }
        if self.ahead.is_empty() {
            Need::Nothing
        } else {
            Need::Ask
        }
    }

    /// O que há de novo para desenhar, uma vez.
    pub fn take(&mut self) -> Option<Draw> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        let trails = std::mem::take(&mut self.trails);
        let one = std::mem::take(&mut self.batches) == 1;
        let since = std::mem::take(&mut self.since);
        let news = std::mem::take(&mut self.news);
        Some(Draw {
            seat: self.seat.clone(),
            trails: if one { trails } else { Vec::new() },
            said: news.then(|| since.text(&self.seat)),
        })
    }

    fn keep_map(&mut self, m: &MapText) -> Result<(), Broken> {
        let map = Map::from_json(&m.text).map_err(|e| Broken::Unread(Unread::map(&e)))?;
        self.at.map = m.version;
        self.next_map = Some((m.since, map));
        self.swap_map();
        Ok(())
    }

    /// O mapa guardado entra quando o lote dele já entrou.
    fn swap_map(&mut self) {
        if let Some((_, map)) = self.next_map.take_if(|(since, _)| *since <= self.at.batch) {
            self.map = map;
        }
    }

    fn apply(&mut self, b: &BatchText) -> Need {
        if b.number != self.at.batch + 1 {
            return Need::Ask;
        }
        let Ok(batch) = wire::batch_from_json(&b.text) else {
            return Need::Reopen;
        };
        let Ok(view) = apply_batch(&self.view, &batch) else {
            return Need::Reopen;
        };
        if wire::view_hash_text(&view) != b.hash {
            return Need::Reopen;
        }
        self.trails = trails(&self.view, &batch, &view);
        let both = (&self.view, &view);
        self.news |= self.since.add(both, &batch, &self.map, self.seat.me);
        self.batches += 1;
        self.view = view;
        self.at.batch = b.number;
        self.swap_map();
        self.settle()
    }

    /// Mostra a vista e o mapa de agora, se eles casam; senão, falta o mapa.
    fn settle(&mut self) -> Need {
        if self.torn() {
            return Need::Ask;
        }
        if self.seat.view != self.view || self.seat.sent != self.map {
            self.seat.see(self.view.clone(), self.map.clone());
            self.changed = true;
        }
        Need::Nothing
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::board::batch::{ViewBatch, diff};
    use centelha_grid::board::view::{Audience, KnownDoor};
    use serde_json::Value;

    use super::super::tests::{DIR, fixture, map, view};
    use super::*;

    /// Os lotes da partida das fixtures, em ordem, numerados de 1 em diante (o 0 é a vista com que se abre). O passo que
    /// não muda a vista não tem lote. Vai até o 47: no 48 o Mestre revela a secreta, e o lote só entra com o mapa novo
    /// ([`the_revealed_door_waits_for_its_map`]).
    fn party() -> Vec<BatchText> {
        let mut names: Vec<String> = std::fs::read_dir(format!("{DIR}/lotes"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
            .iter()
            .skip(1)
            .filter(|n| n.as_str() < "48")
            .map(|n| fixture(&format!("lotes/{n}"))["resposta"].clone())
            .filter(|r| !r["lote"].is_null())
            .zip(1u64..)
            .map(|(r, number)| BatchText {
                number,
                text: r["lote"].to_string(),
                hash: r["hash_visao"].as_str().unwrap().to_owned(),
            })
            .collect()
    }

    fn first() -> Keeper {
        let r = &fixture("lotes/00.json")["resposta"];
        let hash = r["hash_visao"].as_str().unwrap();
        let seat = Seat::open(
            &r["vista"].to_string(),
            hash,
            &map("00"),
            Some(7),
            Vec::new(),
        )
        .unwrap();
        Keeper::new(
            seat,
            Ask {
                batch: 0,
                names: 0,
                map: 1,
            },
        )
    }

    /// O combate com o chão na vista: os lotes entram um a um, sem pedir o mapa nem o combate de novo, e a tela fica igual à de
    /// quem abre agora. O mapa que chega igual não muda nada, e o que não muda o chão não refaz o desenho dele.
    #[test]
    fn the_floor_grows_batch_by_batch() {
        let map = fixture("chao/mapa.json")["resposta"]["mapa"].to_string();
        let step = |n: u32| fixture(&format!("chao/{n:02}.json"))["resposta"].clone();
        let open = |n: u32| {
            let r = step(n);
            let hash = r["hash_visao"].as_str().unwrap();
            Seat::open(&r["vista"].to_string(), hash, &map, Some(7), Vec::new()).unwrap()
        };
        let at = Ask {
            batch: 0,
            names: 0,
            map: 1,
        };
        let mut k = Keeper::new(open(1), at);
        let mut number = 0;
        let mut before = open(1);
        for n in 2..=6 {
            let r = step(n);
            if r["lote"].is_null() {
                continue;
            }
            number += 1;
            let lot = BatchText {
                number,
                text: r["lote"].to_string(),
                hash: r["hash_visao"].as_str().unwrap().to_owned(),
            };
            assert_eq!(k.hear(news(&lot)), Need::Nothing, "{n}");
            let draw = k.take().unwrap();
            let fresh = open(n);
            assert!(draw.seat.same_board(&fresh), "{n}");
            assert!(!draw.seat.renumbered(&before), "{n}");
            assert_eq!(draw.seat.scene(&[]).0.regions, fresh.scene(&[]).0.regions);
            before = fresh;
        }
        assert!(number >= 3);
        // o mesmo mapa, de novo
        let again = Page {
            map: Some(MapText {
                version: 2,
                since: 0,
                text: map,
            }),
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &again), Need::Nothing);
        assert!(k.take().is_none());
    }

    /// A resposta ao pedido que a tela faria agora.
    fn reply(k: &mut Keeper, page: &Page) -> Need {
        k.answer(k.ask(), page)
    }

    fn news(b: &BatchText) -> News {
        News::Batch {
            number: b.number,
            hash: b.hash.clone(),
            names: 0,
            text: Some(b.text.clone()),
        }
    }

    fn page(batches: &[BatchText]) -> Page {
        Page {
            batches: batches.to_vec(),
            ..Page::default()
        }
    }

    #[test]
    fn the_whole_party_batch_by_batch_ends_in_the_view_of_the_server() {
        let all = party();
        assert!(all.len() > 15, "{}", all.len());
        let mut k = first();
        assert_eq!(k.take().unwrap().trails, Vec::new());
        assert!(k.take().is_none());
        for b in &all {
            assert_eq!(k.hear(news(b)), Need::Nothing, "lote {}", b.number);
            assert_eq!(k.seat().hash_text(), b.hash);
            let d = k.take().unwrap();
            assert_eq!(d.seat.hash_text(), b.hash);
        }
        let (_, hash) = view("47");
        assert_eq!(k.seat().hash_text(), hash);
        // os mesmos lotes de uma vez, pela resposta do banco
        let mut at_once = first();
        assert_eq!(reply(&mut at_once, &page(&all)), Need::Nothing);
        assert_eq!(at_once.seat().hash_text(), hash);
        assert_eq!(at_once.ask().batch, all.len() as u64);
        assert_eq!(at_once.take().unwrap().trails, Vec::new());
    }

    /// O lote em que a secreta vira porta não casa com o mapa de antes: a tela pede o que falta e não o mostra.
    #[test]
    fn the_revealed_door_waits_for_its_map() {
        let all = party();
        let mut k = first();
        assert_eq!(reply(&mut k, &page(&all)), Need::Nothing);
        k.take();
        let before = k.seat().hash_text();
        let r = &fixture("lotes/48.json")["resposta"];
        let revealed = BatchText {
            number: all.len() as u64 + 1,
            text: r["lote"].to_string(),
            hash: r["hash_visao"].as_str().unwrap().to_owned(),
        };
        assert_eq!(k.hear(news(&revealed)), Need::Ask);
        assert!(k.take().is_none());
        assert_eq!(k.seat().hash_text(), before);
    }

    #[test]
    fn the_repeated_does_nothing_and_the_hole_asks_for_what_is_missing() {
        let all = party();
        let mut k = first();
        k.take();
        // o 2 antes do 1: falta, e nada muda
        assert_eq!(k.hear(news(&all[1])), Need::Ask);
        assert!(k.take().is_none());
        assert_eq!(k.ask().batch, 0);
        // a resposta traz os dois; o 1 que o canal traz depois é repetido
        assert_eq!(reply(&mut k, &page(&all[..2])), Need::Nothing);
        assert_eq!(k.hear(news(&all[0])), Need::Nothing);
        assert_eq!(k.hear(news(&all[1])), Need::Nothing);
        assert_eq!(k.ask().batch, 2);
        // a resposta que chega atrasada, com o que o canal já trouxe
        assert_eq!(k.hear(news(&all[2])), Need::Nothing);
        assert_eq!(reply(&mut k, &page(&all[..4])), Need::Nothing);
        assert_eq!(k.ask().batch, 4);
        // a resposta com buraco, ou que começa adiante
        assert_eq!(reply(&mut k, &page(&all[5..6])), Need::Reopen);
        // sem o texto, busca
        let bare = News::Batch {
            number: 5,
            hash: all[4].hash.clone(),
            names: 0,
            text: None,
        };
        assert_eq!(k.hear(bare), Need::Ask);
        assert_eq!(k.ask().batch, 4);
        // o repetido sem o texto também não faz nada
        let again = News::Batch {
            number: 4,
            hash: all[3].hash.clone(),
            names: 0,
            text: None,
        };
        assert_eq!(k.hear(again), Need::Nothing);
    }

    #[test]
    fn what_does_not_fit_opens_the_combat_again() {
        let all = party();
        let wrong_hash = BatchText {
            hash: "0000000000000000".to_owned(),
            ..all[0].clone()
        };
        let not_a_batch = BatchText {
            text: "{}".to_owned(),
            ..all[0].clone()
        };
        // o lote de outra hora, com o número que se esperava
        let misplaced = BatchText {
            number: 1,
            ..all[4].clone()
        };
        for bad in [wrong_hash, not_a_batch, misplaced] {
            let mut k = first();
            k.take();
            assert_eq!(k.hear(news(&bad)), Need::Reopen, "{bad:?}");
            assert_eq!(reply(&mut k, &page(&[bad])), Need::Reopen);
            assert!(k.take().is_none());
            assert_eq!(k.ask().batch, 0);
        }
        let mut k = first();
        let restart = Page {
            restart: true,
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &restart), Need::Reopen);
    }

    #[test]
    fn more_batches_are_asked_for_only_while_they_come() {
        let all = party();
        let mut k = first();
        let some = |list: &[BatchText]| Page {
            more: true,
            ..page(list)
        };
        assert_eq!(reply(&mut k, &some(&all[..3])), Need::Ask);
        assert_eq!(reply(&mut k, &some(&all[..3])), Need::Reopen);
        assert_eq!(reply(&mut k, &page(&all[3..])), Need::Nothing);
    }

    #[test]
    fn the_names_come_by_version_and_an_older_answer_does_not_undo_them() {
        let all = party();
        let mut k = first();
        k.take();
        assert_eq!(k.hear(News::Names { version: 0 }), Need::Nothing);
        assert_eq!(k.hear(News::Names { version: 2 }), Need::Ask);
        assert_eq!(k.ask().names, 0);
        let named = |version, text: &str| Page {
            names: Some(vec![(5, text.to_owned())]),
            names_version: version,
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &named(2, "Lobo")), Need::Nothing);
        assert_eq!(k.ask().names, 2);
        assert_eq!(k.take().unwrap().seat.names, vec![(5, "Lobo".to_owned())]);
        assert_eq!(reply(&mut k, &named(1, "Velho")), Need::Nothing);
        assert!(k.take().is_none());
        assert_eq!(k.ask().names, 2);
        // o lote que diz que há nome novo entra, e pede os nomes
        let with_names = News::Batch {
            number: 1,
            hash: all[0].hash.clone(),
            names: 3,
            text: Some(all[0].text.clone()),
        };
        assert_eq!(k.hear(with_names), Need::Ask);
        assert_eq!(k.ask().batch, 1);
    }

    /// Uma secreta revelada: o mapa ganha uma abertura, e a vista, uma porta. O lote e o mapa que a trazem.
    fn revealed(k: &Keeper) -> (BatchText, String) {
        let text = map("revelada");
        let new_map = Map::from_json(&text).unwrap();
        let mut after = k.view.clone();
        after.doors = new_map
            .openings()
            .iter()
            .map(|o| {
                let w = &new_map.walls()[o.wall()];
                KnownDoor {
                    wall: o.wall(),
                    ends: (w.a(), w.b()),
                    state: centelha_grid::map::DoorState::Closed,
                    wear: centelha_grid::door::Wear::Whole,
                    locked: false,
                    key: false,
                }
            })
            .collect();
        let batch = ViewBatch::Diff {
            audience: Audience::Players,
            changes: diff(&k.view, &after),
            narration: Vec::new(),
        };
        let batch = BatchText {
            number: k.ask().batch + 1,
            text: wire::batch_to_json(&batch).unwrap(),
            hash: wire::view_hash_text(&after),
        };
        (batch, text)
    }

    #[test]
    fn the_new_map_comes_in_with_its_batch() {
        let mut k = first();
        k.take();
        let (batch, text) = revealed(&k);
        let doors = |k: &Keeper| (k.seat().map().openings().len(), k.seat().view.doors.len());
        let was = doors(&k);
        let map_news = |since| News::Map {
            version: 2,
            since,
            text: Some(text.clone()),
        };
        // o mapa antes do lote: guardado, e a tela não muda
        assert_eq!(k.hear(map_news(1)), Need::Nothing);
        assert_eq!((doors(&k), k.ask().map, k.torn()), (was, 2, false));
        assert!(k.take().is_none());
        assert_eq!(k.hear(news(&batch)), Need::Nothing);
        assert_eq!(doors(&k), (was.0 + 1, was.1 + 1));
        assert_eq!(k.take().unwrap().seat.map().openings().len(), was.0 + 1);
        // o repetido não volta atrás
        assert_eq!(k.hear(map_news(1)), Need::Nothing);
        // o mapa depois do lote dele (o que se perdeu e o banco trouxe): troca na hora
        let mut late = first();
        late.take();
        assert_eq!(late.hear(news(&batch)), Need::Ask);
        assert!(late.torn());
        assert_eq!(doors(&late), was, "a tela fica no desenho de antes");
        assert!(late.take().is_none());
        assert_eq!((late.ask().batch, late.ask().map), (1, 1));
        let with_map = Page {
            map: Some(MapText {
                version: 2,
                since: 1,
                text: text.clone(),
            }),
            ..Page::default()
        };
        assert_eq!(reply(&mut late, &with_map), Need::Nothing);
        assert_eq!((doors(&late), late.torn()), ((was.0 + 1, was.1 + 1), false));
        assert!(late.take().is_some());
        // tudo numa resposta só: o mapa vem antes do lote que o usa
        let mut both = first();
        let all_in = Page {
            batches: vec![batch.clone()],
            ..with_map
        };
        assert_eq!(reply(&mut both, &all_in), Need::Nothing);
        assert_eq!(doors(&both), (was.0 + 1, was.1 + 1));
        // o banco diz que não há mapa novo, e não casa: abre de novo
        let mut lost = first();
        assert_eq!(lost.hear(news(&batch)), Need::Ask);
        assert_eq!(reply(&mut lost, &Page::default()), Need::Reopen);
    }

    /// O aviso de encerrar e reabrir: vale o de versão maior, a tela só se fecha depois do último lote, e o número que ele
    /// ocupa na conta dos nomes não faz a tela perguntar à toa.
    #[test]
    fn the_closing_counts_by_version_and_waits_for_its_last_batch() {
        let all = party();
        let said = |closed, batch, version| News::Closing {
            closed,
            batch,
            version,
        };
        let mut k = first();
        assert!(!k.closed());
        assert_eq!(k.hear(said(true, 0, 1)), Need::Nothing);
        assert_eq!((k.closed(), k.ask().names), (true, 1));
        // o lote seguinte, com a mesma conta, não pede nada
        let after = News::Batch {
            number: 1,
            hash: all[0].hash.clone(),
            names: 1,
            text: Some(all[0].text.clone()),
        };
        assert_eq!(k.hear(after), Need::Nothing);
        // o reabrir, e o aviso velho que chega depois dele
        assert_eq!(k.hear(said(false, 1, 2)), Need::Nothing);
        assert_eq!(k.hear(said(true, 0, 1)), Need::Nothing);
        assert!(!k.closed());
        // atrás do último lote: pede, e só se fecha com ele na tela
        assert_eq!(k.hear(said(true, 2, 3)), Need::Ask);
        assert!(!k.closed());
        assert_eq!(k.hear(news(&all[1])), Need::Nothing);
        assert!(k.closed());
        // um número pulado é um nome que se perdeu: pede, e não o dá por lido
        assert_eq!(k.hear(said(false, 2, 5)), Need::Ask);
        assert_eq!((k.closed(), k.ask().names), (false, 3));
        // uma resposta de antes do aviso pulado não o desfaz; a de depois dele, com o que falta, diz de novo
        let page = |closed, names_version| Page {
            closed: Some(closed),
            names_version,
            names: Some(Vec::new()),
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &page(true, 4)), Need::Nothing);
        assert!(!k.closed());
        assert_eq!(reply(&mut k, &page(true, 6)), Need::Nothing);
        assert_eq!((k.closed(), k.ask().names), (true, 6));
    }

    /// O lote que chega à frente entra assim que os que faltavam chegam, sem outra ida ao banco, e uma vez só.
    #[test]
    fn the_batches_that_came_ahead_wait_for_the_missing_ones() {
        let all = party();
        let news = |i: usize| News::Batch {
            number: all[i].number,
            hash: all[i].hash.clone(),
            names: 0,
            text: Some(all[i].text.clone()),
        };
        let page = |batches: &[BatchText]| Page {
            batches: batches.to_vec(),
            ..Page::default()
        };
        let mut whole = first();
        for i in 0..5 {
            assert_eq!(whole.hear(news(i)), Need::Nothing);
        }
        // pelo banco: a pergunta saiu antes do 4 e do 5, e a resposta traz até o 3
        let mut k = first();
        let asked = k.ask();
        for i in [3, 1, 4, 3] {
            assert_eq!(k.hear(news(i)), Need::Ask);
            assert_eq!(k.ask().batch, 0, "nada à frente da vez");
        }
        assert_eq!(k.answer(asked, &page(&all[..3])), Need::Nothing);
        assert_eq!((k.ask().batch, &k.seat().view), (5, &whole.seat().view));
        // pelo canal, em ordem trocada
        let mut k = first();
        for i in [2, 1, 4, 3] {
            assert_eq!(k.hear(news(i)), Need::Ask);
        }
        assert_eq!(k.hear(news(0)), Need::Nothing);
        assert_eq!((k.ask().batch, &k.seat().view), (5, &whole.seat().view));
        // o guardado que não serve sai, e o banco o diz de novo
        let mut k = first();
        let wrong = News::Batch {
            number: 2,
            hash: "x".to_owned(),
            names: 0,
            text: Some(all[1].text.clone()),
        };
        k.hear(wrong);
        assert_eq!(k.hear(news(0)), Need::Ask);
        assert_eq!(k.ask().batch, 1);
        assert_eq!(k.answer(k.ask(), &page(&all[1..5])), Need::Nothing);
        assert_eq!(k.ask().batch, 5);
        // o guardado que fala de nomes novos ainda pede os nomes
        let mut k = first();
        let named = News::Batch {
            number: 2,
            hash: all[1].hash.clone(),
            names: 3,
            text: Some(all[1].text.clone()),
        };
        k.hear(named);
        assert_eq!((k.hear(news(0)), k.ask().batch), (Need::Ask, 2));
        // um número que o banco não tem pede mais uma vez, e só
        let mut k = first();
        k.hear(News::Batch {
            number: 99,
            hash: all[0].hash.clone(),
            names: 0,
            text: Some(all[0].text.clone()),
        });
        assert_eq!(k.answer(k.ask(), &page(&[])), Need::Ask);
        assert_eq!(k.answer(k.ask(), &page(&[])), Need::Nothing);
    }

    /// A resposta que diz "encerrado" com lotes ainda por vir não fecha a tela: só a última página fecha.
    #[test]
    fn a_page_with_more_to_come_does_not_close_the_screen() {
        let all = party();
        let mut k = first();
        let of = |list: &[BatchText], more| Page {
            more,
            closed: Some(true),
            ..page(list)
        };
        assert_eq!(reply(&mut k, &of(&all[..2], true)), Need::Ask);
        assert!(!k.closed(), "faltam lotes");
        assert_eq!(reply(&mut k, &of(&all[2..], false)), Need::Nothing);
        assert!(k.closed());
    }

    /// O nome mudou, o Mestre encerrou logo depois, e os dois avisos chegam trocados: o do nome, de número menor, não se perde.
    #[test]
    fn the_name_change_that_comes_after_the_closing_is_not_lost() {
        let mut k = first();
        let shut = News::Closing {
            closed: true,
            batch: 0,
            version: 2,
        };
        assert_eq!(k.hear(shut), Need::Ask);
        assert_eq!((k.closed(), k.ask().names), (true, 0), "o 1 não foi lido");
        // enquanto a resposta não vem, o aviso do nome ainda pede
        assert_eq!(k.hear(News::Names { version: 1 }), Need::Ask);
        // a resposta que saiu antes do nome não o dá por lido
        let of = |names: Option<&str>, names_version| Page {
            names: names.map(|n| vec![(5, n.to_owned())]),
            names_version,
            closed: Some(names_version == 2),
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &of(None, 0)), Need::Nothing);
        assert_eq!((k.closed(), k.ask().names), (true, 0));
        assert_eq!(reply(&mut k, &of(Some("Corvo"), 2)), Need::Nothing);
        assert_eq!(k.take().unwrap().seat.names, vec![(5, "Corvo".to_owned())]);
        assert_eq!((k.closed(), k.ask().names), (true, 2));
        // só então o aviso atrasado não diz mais nada
        assert_eq!(k.hear(News::Names { version: 1 }), Need::Nothing);
    }

    /// Quem diz é o banco, na versão dele. O de antes do aviso não diz, e isso não abre nem fecha nada.
    #[test]
    fn the_database_says_if_it_is_closed_and_its_silence_says_nothing() {
        let of = |closed, names_version| Page {
            closed,
            names_version,
            ..Page::default()
        };
        assert!(first().closed_as(Some(true)).closed());
        assert!(!first().closed_as(None).closed());
        let mut k = first();
        assert_eq!(reply(&mut k, &of(Some(true), 0)), Need::Nothing);
        assert!(k.closed());
        assert_eq!(reply(&mut k, &of(None, 0)), Need::Nothing);
        assert!(k.closed());
        assert_eq!(reply(&mut k, &of(Some(false), 0)), Need::Nothing);
        assert!(!k.closed());
        // a resposta de antes do aviso não o desfaz
        let asked = k.ask();
        let shut = News::Closing {
            closed: true,
            batch: 0,
            version: 1,
        };
        assert_eq!(k.hear(shut), Need::Nothing);
        assert_eq!(k.answer(asked, &of(Some(false), 0)), Need::Nothing);
        assert!(k.closed());
        assert_eq!(reply(&mut k, &of(Some(false), 1)), Need::Nothing);
        assert!(!k.closed());
    }

    /// O pedido saiu, e o canal entregou o lote que abre a porta antes de a resposta chegar: ela é de antes, e não diz que
    /// falta algo sem conserto.
    #[test]
    fn an_old_answer_asks_again_instead_of_opening_again() {
        for old in [
            Page::default(),
            Page {
                more: true,
                ..Page::default()
            },
            Page {
                restart: true,
                ..Page::default()
            },
        ] {
            let mut k = first();
            let (batch, text) = revealed(&k);
            let asked = k.ask();
            assert_eq!(k.hear(news(&batch)), Need::Ask);
            assert!(k.torn());
            assert_eq!(k.answer(asked, &old), Need::Ask);
            // a resposta ao pedido novo traz o mapa
            let with_map = Page {
                map: Some(MapText {
                    version: 2,
                    since: 1,
                    text,
                }),
                ..Page::default()
            };
            assert_eq!(reply(&mut k, &with_map), Need::Nothing);
            assert!(!k.torn());
        }
    }

    /// Dois mapas fora de ordem, pelo canal e pela resposta atrasada: vale o mais novo.
    #[test]
    fn an_older_map_never_replaces_a_newer_one() {
        let (old, new) = (map("47"), map("revelada"));
        let of = |version, text: &str| News::Map {
            version,
            since: 1,
            text: Some(text.to_owned()),
        };
        let late = Page {
            map: Some(MapText {
                version: 2,
                since: 1,
                text: old.clone(),
            }),
            ..Page::default()
        };
        for by_channel in [true, false] {
            let mut k = first();
            let (batch, _) = revealed(&k);
            let asked = k.ask();
            assert_eq!(k.hear(of(3, &new)), Need::Nothing);
            if by_channel {
                assert_eq!(k.hear(of(2, &old)), Need::Nothing);
            } else {
                assert_eq!(k.answer(asked, &late), Need::Nothing);
            }
            assert_eq!(k.ask().map, 3);
            assert_eq!(k.hear(news(&batch)), Need::Nothing);
            assert_eq!(k.seat().map(), &Map::from_json(&new).unwrap());
        }
    }

    #[test]
    fn the_map_that_cannot_be_read_is_never_taken_for_read() {
        let mut k = first();
        let bad = |text: Option<&str>| News::Map {
            version: 2,
            since: 0,
            text: text.map(str::to_owned),
        };
        for text in [None, Some("{}"), Some("nada")] {
            assert_eq!(k.hear(bad(text)), Need::Ask);
            assert_eq!(k.ask().map, 1);
        }
        let page = Page {
            map: Some(MapText {
                version: 2,
                since: 0,
                text: "{}".to_owned(),
            }),
            ..Page::default()
        };
        assert_eq!(reply(&mut k, &page), Need::Reopen);
        assert_eq!(k.ask().map, 1);
    }

    /// Por onde a peça do grupo andou vem do lote (`movida`) ou da ordem dela; a peça que ninguém narra não tem caminho.
    #[test]
    fn only_the_known_path_is_shown() {
        let all = party();
        let mut k = first();
        let mut walked = 0;
        for b in &all {
            let before = k.view.clone();
            assert_eq!(k.hear(news(b)), Need::Nothing);
            let d = k.take().unwrap();
            for t in &d.trails {
                walked += 1;
                let was = before.pieces.iter().find(|p| p.piece == t.piece).unwrap();
                let now = d.seat.piece(t.piece).unwrap();
                assert!(was.own.is_some(), "só a peça do grupo");
                assert_eq!((t.via[0], t.via[t.via.len() - 1]), (was.pos, now.pos));
            }
            let v: Value = serde_json::from_str(&b.text).unwrap();
            let moved = v["narracao"]
                .as_array()
                .is_some_and(|n| n.iter().any(|e| e["tipo"] == "movida"));
            assert!(!moved || !d.trails.is_empty(), "lote {}", b.number);
        }
        assert!(walked >= 3, "{walked}");
        // dois lotes entre um desenho e outro: ninguém anda, todos aparecem no lugar
        let mut two = first();
        two.take();
        let i = all.iter().position(|b| b.text.contains("movida")).unwrap();
        reply(&mut two, &page(&all[..i]));
        two.hear(news(&all[i]));
        assert_eq!(two.take().unwrap().trails, Vec::new());
    }
}
