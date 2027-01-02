//! O combate do lado do jogador (tarefa 145): a parte pura da tela de `mesa/jogador/`, testada no nativo.
//!
//! O navegador do jogador não recebe eventos nem o estado do motor: recebe a vista do grupo e o mapa dos jogadores, e
//! o tabuleiro da tela sai deles pelo `board_of` do motor. Os números das peças são os da vista, que não são os do
//! Mestre. O que não está na vista não existe para esta tela: ela não supõe nem comenta por que uma peça sumiu.

use centelha_grid::board::preview::board_of;
use centelha_grid::board::view::{LastSeen, SeenHold, SeenPiece, SeenVitals, View};
use centelha_grid::board::{Board, Owner, wire};
use centelha_grid::map::Map;

use crate::art::Gallery;
use crate::combat;
use crate::life;
use crate::math::Vec3;
use crate::names::Tags;
use crate::scene::{Art, Scene};
use crate::unread::Unread;

mod act;
mod keep;
mod look;
mod menu;
mod since;
mod trail;

pub use crate::orders::Aim;
pub use keep::{Ask, BatchText, Draw, Keeper, MapText, Need, News, Page};
pub use since::{STOPPED, Trip};
pub use trail::Trail;

/// O nome de uma peça que o Mestre não nomeou.
const UNKNOWN: &str = "Desconhecido";

/// Por que o que chegou não virou tabuleiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Broken {
    /// A vista ou o mapa não se leem.
    Unread(Unread),
    /// O hash da vista não é o que o servidor disse.
    Hash,
    /// As portas da vista não são as aberturas do mapa: um dos dois é mais velho que o outro.
    Doors,
}

/// O combate como o grupo o vê, com o lugar de quem olha.
#[derive(Debug, Clone)]
pub struct Seat {
    view: View,
    /// O mapa como o servidor o mandou.
    sent: Map,
    /// O mapa da tela: o mandado, com o chão que o grupo viu, se ele vem na vista.
    map: Map,
    board: Board,
    /// O número de quem olha na mesa; nada para quem só assiste.
    me: Option<u32>,
    /// O nome que o Mestre deu às peças dele, pelo número da vista.
    names: Vec<(u32, String)>,
    /// O número que separa as de nome igual, entre as que esta tela já mostrou.
    tags: Tags,
}

/// As aberturas do mapa e as portas da vista são as mesmas, uma a uma: o número do muro e as pontas.
pub fn doors_match(view: &View, map: &Map) -> bool {
    let walls = map.walls();
    map.openings().len() == view.doors.len()
        && map.openings().iter().zip(&view.doors).all(|(o, d)| {
            o.wall() == d.wall && walls.get(d.wall).is_some_and(|w| (w.a(), w.b()) == d.ends)
        })
}

/// O mapa que a tela usa: o mandado, com o chão que a vista traz.
fn shown(view: &View, sent: Map) -> Map {
    match &view.floor {
        Some(floor) => sent.with_floor(floor),
        None => sent,
    }
}

/// "Vida 18 de 30 (10 não letal, 2 letal) · Machucado · Cego, Sangrando".
fn life_line(v: &SeenVitals) -> String {
    let mut parts = Vec::new();
    if let Some(hp) = v.hp {
        let marks = life::marks(hp);
        let marks = if marks.is_empty() {
            marks
        } else {
            format!(" ({marks})")
        };
        parts.push(format!("Vida {}{marks}", life::left(hp)));
    }
    let state = life::seen_state(v.hp, v.faint);
    if !state.is_empty() {
        parts.push(state.to_owned());
    }
    let names = v.conditions.iter().map(|id| life::condition_name(id));
    let names: Vec<String> = names.collect();
    if !names.is_empty() {
        parts.push(names.join(", "));
    }
    parts.join(" · ")
}

impl Seat {
    /// A vista e o mapa são os mesmos: o que se podia fazer antes ainda se pode, pelo mesmo preço.
    pub fn same_board(&self, other: &Self) -> bool {
        self.view == other.view && self.map == other.map
    }

    /// O combate pela vista e pelo mapa, como o servidor os mandou, com o hash da vista conferido.
    ///
    /// # Errors
    ///
    /// O que não casa: a tela não desenha nada de que não tenha certeza.
    pub fn open(
        view: &str,
        hash: &str,
        map: &str,
        me: Option<u32>,
        names: Vec<(u32, String)>,
    ) -> Result<Self, Broken> {
        let view = wire::view_from_json(view)
            .map_err(|e| Broken::Unread(Unread::wire("a vista não abre", e)))?;
        if wire::view_hash_text(&view) != hash {
            return Err(Broken::Hash);
        }
        let map = Map::from_json(map).map_err(|e| Broken::Unread(Unread::map(&e)))?;
        if !doors_match(&view, &map) {
            return Err(Broken::Doors);
        }
        let (sent, map) = (map.clone(), shown(&view, map));
        let mut seat = Self {
            board: board_of(&view, &map),
            view,
            sent,
            map,
            me,
            names,
            tags: Tags::default(),
        };
        seat.meet();
        Ok(seat)
    }

    /// Continua a tela que mostrava `before`: o número de cada peça é o que ela já tinha ali.
    pub fn follow(&mut self, before: &Self) {
        self.tags.clone_from(&before.tags);
        self.meet();
    }

    /// Dá número às de nome igual que chegaram. Só as peças e as marcas da vista contam: um nome de quem não está nela não
    /// muda número nenhum.
    fn meet(&mut self) {
        let pieces = self.view.pieces.iter().map(|p| p.piece);
        let marks = self.view.marks.iter().map(|m| m.piece);
        let mut ids: Vec<u32> = pieces.chain(marks).collect();
        ids.sort_unstable();
        let seen: Vec<_> = ids
            .into_iter()
            .filter_map(|id| {
                let (short, whole) = self.counted(id)?;
                Some((id, short, whole))
            })
            .collect();
        self.tags.meet(&seen);
    }

    /// O nome que ganha número quando outra tem o mesmo, o curto e o inteiro. A peça sem nome que não é de jogador não ganha.
    fn counted(&self, id: u32) -> Option<(String, String)> {
        let given = self.name(id).map(|n| (combat::short_name(&n), n));
        let plain = |n: &str| (n.to_owned(), n.to_owned());
        given.or_else(|| self.of_the_group(id).map(plain))
    }

    /// O que a peça de jogador é para quem olha.
    fn of_the_group(&self, id: u32) -> Option<&'static str> {
        Self::owner(self.piece(id)?)?;
        Some(if self.is_mine(id) {
            "Sua peça"
        } else {
            "Do grupo"
        })
    }

    /// O nome curto que fica em cima da peça.
    pub fn tag(&self, id: u32) -> String {
        match self.counted(id) {
            Some((short, _)) => short + &self.tags.suffix(id),
            None => self.label(id),
        }
    }

    /// Troca a vista e o mapa por outros que casam.
    fn see(&mut self, view: View, sent: Map) {
        let map = shown(&view, sent.clone());
        self.board = board_of(&view, &map);
        self.view = view;
        self.sent = sent;
        self.map = map;
        self.meet();
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// O mapa que o servidor mandou é outro: os números dos muros podem ter mudado.
    pub fn renumbered(&self, other: &Self) -> bool {
        self.sent != other.sent
    }

    /// As portas, os objetos ou os muros de `other` não são os daqui: o desenho deles muda.
    pub fn walls_differ(&self, other: &Self) -> bool {
        self.view.doors != other.view.doors
            || self.view.objects != other.view.objects
            || self.map != other.map
    }

    /// O hash da vista, em 16 dígitos hexadecimais.
    pub fn hash_text(&self) -> String {
        wire::view_hash_text(&self.view)
    }

    /// Quem olha só assiste: não tem lugar de jogador na mesa.
    pub fn watching(&self) -> bool {
        self.me.is_none()
    }

    fn piece(&self, id: u32) -> Option<&SeenPiece> {
        self.view.pieces.iter().find(|p| p.piece == id)
    }

    fn owner(p: &SeenPiece) -> Option<u32> {
        match p.own.as_ref()?.owner {
            Owner::Player(n) => Some(n),
            Owner::Master => None,
        }
    }

    /// A peça é de quem olha.
    pub fn is_mine(&self, id: u32) -> bool {
        self.me.is_some() && self.piece(id).is_some_and(|p| Self::owner(p) == self.me)
    }

    /// O grupo vê que a peça está desmaiada.
    pub fn is_faint(&self, id: u32) -> bool {
        self.piece(id).is_some_and(|p| p.vitals.faint)
    }

    /// "desmaiada", "caída", ou nada ([`life::posture`]).
    pub fn posture(&self, id: u32) -> &'static str {
        self.piece(id)
            .map_or("", |p| life::posture(p.standing, p.vitals.faint))
    }

    /// Quem olha tem ao menos uma peça neste combate.
    pub fn has_piece(&self) -> bool {
        self.view.pieces.iter().any(|p| self.is_mine(p.piece))
    }

    /// A imagem da peça: a da criatura do bestiário que tem o nome que o grupo vê. Sai só do nome: a tela não sabe, nem diz,
    /// que criatura é.
    pub fn picture<'a>(&self, id: u32, gallery: &'a Gallery) -> Option<&'a str> {
        let (_, name) = self.names.iter().find(|(n, _)| *n == id)?;
        gallery.of_name(name)
    }

    /// O nome que o Mestre deu à peça, pronto para mostrar. Nada, se não deu ou se não sobra letra que se veja.
    fn name(&self, id: u32) -> Option<String> {
        self.names
            .iter()
            .find(|(n, _)| *n == id)
            .map(|(_, n)| combat::shown_name(n))
            .filter(|n| !n.is_empty())
    }

    /// A peça no meio de uma frase: o nome, com `bare` antes, ou o que ela é para quem olha, com `article` antes ("a sua peça",
    /// "da sua peça").
    fn called(&self, id: u32, article: &str, bare: &str) -> String {
        if let Some(name) = self.name(id) {
            return format!("{bare}{name}");
        }
        match self.piece(id) {
            Some(p) if self.is_mine(p.piece) => format!("{article}sua peça"),
            Some(p) if Self::owner(p).is_some() => format!("{bare}uma peça do grupo"),
            Some(p) if p.ally => format!("{bare}uma peça aliada"),
            _ => format!("{bare}uma peça sem nome"),
        }
    }

    /// O rótulo da peça ou da marca.
    pub fn label(&self, id: u32) -> String {
        // o número é o mesmo do nome curto, em cima da peça
        let number = self.tags.whole_suffix(id);
        let name = self.name(id).map(|n| n + &number);
        if let (None, Some(what)) = (&name, self.of_the_group(id)) {
            return format!("{what}{number}");
        }
        match self.piece(id) {
            Some(p) if self.is_mine(p.piece) => {
                name.map_or_else(String::new, |n| format!("{n} (você)"))
            }
            Some(p) if p.ally && Self::owner(p).is_none() => {
                name.map_or_else(|| "Aliado".to_owned(), |n| format!("{n} · aliado"))
            }
            _ => name.unwrap_or_else(|| UNKNOWN.to_owned()),
        }
    }

    /// A Vida, o estado e as condições de cada peça à vista de que se sabe alguma coisa: o rótulo e o que se diz. Primeiro as de
    /// quem olha, depois as do grupo, e as outras.
    pub fn lives(&self) -> Vec<(String, String)> {
        let known = |p: &&SeenPiece| p.vitals != SeenVitals::default();
        let mut all: Vec<&SeenPiece> = self.view.pieces.iter().filter(known).collect();
        all.sort_by_key(|p| (!self.is_mine(p.piece), Self::owner(p).is_none()));
        let told = |p: &SeenPiece| (self.label(p.piece), life_line(&p.vitals));
        all.into_iter().map(told).collect()
    }

    /// Os números das peças da vista, em ordem.
    pub fn ids(&self) -> Vec<u32> {
        combat::ids_of(&self.board)
    }

    /// As peças que o grupo acompanha no relógio (as dele e as dos aliados que mostram as intenções), em ordem: as
    /// linhas da fita. Do tempo das outras a vista não diz nada.
    pub fn timed(&self) -> Vec<u32> {
        self.view
            .pieces
            .iter()
            .filter(|p| p.own.is_some())
            .map(|p| p.piece)
            .collect()
    }

    /// As marcas: o rótulo e onde a peça foi vista por último. Na parede ou no teto, o rótulo diz a que altura, e a marca fica lá: o
    /// apoio é o que o grupo viu. `scene` é a desenhada, com o chão que o grupo conhece.
    pub fn marks(&self, scene: &Scene) -> Vec<(u32, String, Vec3)> {
        self.view
            .marks
            .iter()
            .map(|m| {
                let LastSeen {
                    piece,
                    pos,
                    tick,
                    hold,
                    ..
                } = *m;
                let mut text = format!("{}: visto por último no Tick {tick}", self.label(piece));
                let mut at = scene.foot((pos.x(), pos.y()));
                if let Some(hold) = hold {
                    let (wall, z) = match hold {
                        SeenHold::Wall { z, .. } => (true, z),
                        SeenHold::Ceiling { z } => (false, z),
                    };
                    let rise = z - libm::roundf(at.y * 100.0) as i32;
                    text.push_str(", ");
                    text.push_str(&crate::perch::note(wall, rise)[0]);
                    at.y = z as f32 / 100.0;
                }
                (piece, text, at)
            })
            .collect()
    }

    /// A cena, com as peças da vista, e o número de cada uma.
    pub fn scene(&self, arts: &[Art]) -> (Scene, Vec<u32>) {
        let (mut scene, ids) = combat::scene_of(
            &self.board,
            (&self.map, self.view.floor.as_ref()),
            &|id| self.label(id),
            arts,
        );
        crate::things::furnish(&mut scene, &self.board, &self.map, &self.view.objects);
        for (p, &id) in scene.pieces.iter_mut().zip(&ids) {
            p.tag = self.tag(id);
            // do inimigo pode-se saber só que desmaiou
            if let Some(v) = self.piece(id).map(|q| &q.vitals) {
                p.faint = v.faint;
                p.note = life::note(v.hp, v.faint);
            }
        }
        (scene, ids)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use centelha_grid::Point;
    use serde_json::Value;

    pub(super) const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-grid/tests/fixtures/mesa"
    );

    pub(super) fn fixture(path: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{DIR}/{path}")).unwrap()).unwrap()
    }

    pub(super) fn map(name: &str) -> String {
        fixture(&format!("mapa-jogadores/{name}.json"))["resposta"]["mapa"].to_string()
    }

    /// A vista e o hash de um passo da partida das fixtures.
    pub(super) fn view(name: &str) -> (String, String) {
        let r = &fixture(&format!("vistas/{name}.json"))["resposta"];
        (
            r["vista"].to_string(),
            r["hash_visao"].as_str().unwrap().to_owned(),
        )
    }

    /// As marcas, sobre a cena dela.
    fn marks(s: &Seat) -> Vec<(u32, String, Vec3)> {
        s.marks(&s.scene(&[]).0)
    }

    fn seat(step: &str, me: Option<u32>, names: &[(u32, &str)]) -> Seat {
        let (v, h) = view(step);
        let names = names.iter().map(|&(n, t)| (n, t.to_owned())).collect();
        Seat::open(&v, &h, &map("47"), me, names).unwrap()
    }

    /// Cada vista da partida abre sobre o mapa dos jogadores, com as peças dela e mais nenhuma.
    #[test]
    fn every_view_of_the_game_opens_and_shows_only_its_pieces() {
        for n in 0..=47 {
            let name = format!("{n:02}");
            let s = seat(&name, Some(7), &[]);
            let v = &fixture(&format!("vistas/{name}.json"))["resposta"]["vista"];
            let want: Vec<u64> = v["pecas"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["peca"].as_u64().unwrap())
                .collect();
            let (scene, ids) = s.scene(&[]);
            assert_eq!(
                ids.iter().map(|&i| u64::from(i)).collect::<Vec<_>>(),
                want,
                "{name}"
            );
            assert_eq!(scene.pieces.len(), want.len(), "{name}");
            for (p, q) in scene.pieces.iter().zip(v["pecas"].as_array().unwrap()) {
                assert_eq!(
                    (i64::from(p.cm.0), i64::from(p.cm.1)),
                    (q["pos"][0].as_i64().unwrap(), q["pos"][1].as_i64().unwrap()),
                    "{name}"
                );
            }
            assert_eq!(marks(&s).len(), v["marcas"].as_array().unwrap().len());
        }
    }

    /// A vista de um passo do `cenario-vida/`.
    fn wounded(step: &str) -> Seat {
        let r = &fixture(&format!("cenario-vida/{step}.json"))["resposta"];
        let hash = r["hash_visao"].as_str().unwrap();
        Seat::open(
            &r["vista"].to_string(),
            hash,
            &map("47"),
            Some(7),
            Vec::new(),
        )
        .unwrap()
    }

    /// A Vida e o estado da peça de quem olha, sempre; do inimigo, só que desmaiou e as condições à vista, até o Mestre mostrar a
    /// Vida deles. Quem desmaiou fica em cinza.
    #[test]
    fn the_wounds_are_shown_as_far_as_the_party_knows() {
        let told = |s: &Seat| -> Vec<String> { s.lives().into_iter().map(|l| l.1).collect() };
        let grey = |s: &Seat| {
            let (scene, ids) = s.scene(&[]);
            let mine = ids.iter().map(|&id| s.is_mine(id));
            let mut all: Vec<_> = mine
                .zip(&scene.pieces)
                .map(|(mine, p)| (!mine, p.faint, p.note[0].clone()))
                .collect();
            all.sort();
            all.into_iter().map(|p| (p.1, p.2)).collect::<Vec<_>>()
        };
        let whole = wounded("03-vista-inteira");
        assert!(whole.lives().is_empty());
        assert!(grey(&whole).iter().all(|p| *p == (false, String::new())));
        let s = wounded("11-vista-da-ferida");
        assert_eq!(told(&s), ["Vida 20 de 20 · Saudável"]);
        let s = wounded("13-vista-da-caida");
        assert_eq!(told(&s), ["Vida 20 de 20 · Saudável", "Sem sentidos"]);
        assert_eq!(s.lives()[0].0, "Sua peça");
        let mine = "Vida 20 de 20 · Saudável".to_owned();
        assert_eq!(grey(&s), [(false, mine), (true, "Sem sentidos".to_owned())]);
        let s = wounded("22-vista-de-depois");
        let hurt = "Vida 17 de 20 (3 agravado) · Saudável";
        assert_eq!(told(&s), [hurt, "Sangrando"]);
        assert_eq!(grey(&s)[1], (false, String::new()));
        // com o botão, o inimigo que algo mantém de pé em 0 tem os números e não está desacordado
        let s = wounded("30-vista-dos-inimigos");
        assert_eq!(told(&s)[0], hurt);
        let foe = told(&s)[1].clone();
        assert!(
            foe.starts_with("Vida −") && foe.ends_with(" · Consciente · Sangrando"),
            "{foe}"
        );
        assert!(!grey(&s)[1].0);
        // para quem não tem peça ali, a do grupo vem antes da do inimigo, em qualquer ordem da vista
        let mut s = s;
        s.me = Some(8);
        for _ in 0..2 {
            s.view.pieces.reverse();
            assert_eq!(told(&s)[0], hurt);
        }
    }

    /// O combate com o chão na vista, no passo `step` da partida `chao/`.
    fn with_floor(step: &str) -> Seat {
        let r = &fixture(&format!("chao/{step}.json"))["resposta"];
        let map = fixture("chao/mapa.json")["resposta"]["mapa"].to_string();
        let hash = r["hash_visao"].as_str().unwrap();
        Seat::open(&r["vista"].to_string(), hash, &map, Some(7), Vec::new()).unwrap()
    }

    /// O que o grupo não viu fica escuro e no nível 0, com as paredes à vista; o que ele viu tem a altura dele, com a face do
    /// desnível; e o que já viu continua, com a porta fechada de novo.
    #[test]
    fn the_unseen_floor_is_dark_and_flat() {
        let height = |s: &Scene, x: f32, z: f32| crate::scene::height_at(&s.regions, x, z);
        let known = |s: &Scene, x: usize, z: usize| {
            let (w, _) = crate::fog::size(s);
            s.fog()[z / 25 * w + x / 25] == 255
        };
        let face = |s: &Scene| {
            s.sides
                .iter()
                .any(|w| w.a.0 == 4.0 && w.b.0 == 4.0 && w.height > 2.0)
        };
        let before = with_floor("01");
        let (shut, _) = before.scene(&[]);
        assert!(known(&shut, 250, 200) && !known(&shut, 550, 200));
        assert!((height(&shut, 1.99, 1.0) - 0.6).abs() < 0.02, "a rampa");
        assert_eq!(height(&shut, 5.5, 2.0), 0.0);
        assert!(!face(&shut));
        assert_eq!(shut.walls.len(), 4);
        // as regiões cobrem o mapa inteiro, sem uma sobre a outra
        let area: f32 = shut
            .regions
            .iter()
            .map(|r| (r.x1 - r.x0) * (r.z1 - r.z0))
            .sum();
        assert!((area - 24.0).abs() < 0.01, "{area}");

        let after = with_floor("04");
        let (open, _) = after.scene(&[]);
        assert!(known(&open, 550, 200) && face(&open));
        assert!((height(&open, 5.5, 2.0) + 2.5).abs() < 0.01);
        assert!(after.walls_differ(&before) && !after.renumbered(&before));
        let (closed, _) = with_floor("05").scene(&[]);
        assert!(known(&closed, 550, 200));
        // sem o chão na vista, nada escurece
        assert!(seat("43", Some(7), &[]).scene(&[]).0.known.is_none());
    }

    /// A cena na tela de quem está no ponto `at` do mapa `map`, no combate que guarda o chão visto.
    fn scene_from(map: &Value, at: Point) -> Scene {
        seat_from(map, at).scene(&[]).0
    }

    /// Quem joga a peça 1, posta em `at`, no combate que guarda o chão visto.
    fn seat_from(map: &Value, at: Point) -> Seat {
        use centelha_grid::board::view::{Audience, Memory, project_with};
        use centelha_grid::board::{Intent, Owner, Role, apply, validate, wire};
        use centelha_grid::clock::Mode;
        let map = Map::from_json(&map.to_string()).unwrap();
        let mut board = Board::new(&map, Mode::Pgr);
        let put = Intent::Place {
            piece: 1,
            body: since::tests::body(at, Owner::Player(7)),
        };
        for e in validate(&board, &map, Role::Master, &put).unwrap() {
            apply(&mut board, &map, &e).unwrap();
        }
        let sent = project_with(&board, &map, Audience::Players, Memory::Floor);
        let (known, _) = centelha_grid::door::Doors::new(&map).players_map(&map);
        let seat = Seat::open(
            &wire::view_to_json(&sent).unwrap(),
            &wire::view_hash_text(&sent),
            // o servidor manda o mapa sem o chão, que vem na vista
            &known.without_floor().players_text(),
            Some(7),
            Vec::new(),
        )
        .unwrap();
        assert!(seat.scene(&[]).0.known.is_some());
        seat
    }

    /// Tudo o que a placa recebe do chão e dos muros dela.
    fn drawn(map: &Value, at: Point) -> [Vec<u8>; 4] {
        let scene = scene_from(map, at);
        let soil = crate::place::Soil::packed(scene.soil.as_ref());
        assert!(soil[3] > 0.0, "a cripta tem a cara dela");
        [
            crate::mesh::floor(&scene).0.0,
            crate::mesh::walls(&scene).0.0,
            crate::fog::texels(&scene, &scene.fog()),
            soil.iter().flat_map(|v| v.to_le_bytes()).collect(),
        ]
    }

    /// O tronco que o grupo ainda não viu de perto é um muro como outro: a forma redonda diria que ali há uma árvore.
    #[test]
    fn a_trunk_not_seen_yet_is_a_plain_wall() {
        let map: Value = serde_json::from_str(include_str!(
            "../../centelha-web/art/grid/mapas/floresta-fechada.json"
        ))
        .unwrap();
        let whole = crate::sala::from_map(&Map::from_json(&map.to_string()).unwrap(), &[]);
        let scene = scene_from(&map, Point::new(100, 1480).unwrap());
        let round = |s: &Scene| (0..s.walls.len()).filter(|&i| s.grown(i).is_some()).count();
        let known = |s: &Scene| s.walls.iter().filter(|w| w.heights_cm.is_some()).count();
        assert_eq!(scene.walls.len(), whole.walls.len());
        assert!(known(&scene) < known(&whole));
        assert!(round(&scene) > 0 && round(&scene) < round(&whole));
    }

    /// O objeto tapa o chão em que está, e mesmo assim fica em cima dele: nos dois navios, na altura em que o Mestre o vê.
    #[test]
    fn the_object_stands_on_the_floor_it_hides() {
        let text = include_str!("../../centelha-web/art/grid/mapas/conves-de-um-navio.json");
        let whole = Map::from_json(text).unwrap();
        let mut master = crate::sala::from_map(&whole, &[]);
        let board = Board::new(&whole, centelha_grid::clock::Mode::Pgr);
        crate::things::furnish(&mut master, &board, &whole, &[]);
        let map: Value = serde_json::from_str(text).unwrap();
        // no convés e no castelo de trás; a menos de um palmo, que o chão de longe é o que se viu mais perto
        for ((x, y), least) in [((1600, 750), 10), ((700, 750), 7)] {
            let scene = scene_from(&map, Point::new(x, y).unwrap());
            assert!(scene.things.len() >= least, "{}", scene.things.len());
            for t in &scene.things {
                let (a, b) = t.middle();
                let same = |o: &&crate::scene::Thing| {
                    let (c, d) = o.middle();
                    (a - c).abs() + (b - d).abs() < 0.01
                };
                let real = master.things.iter().find(same).unwrap();
                let gap = (t.base - real.base).abs() + (t.top - real.top).abs();
                assert!(gap < 0.2, "({a}, {b}): {t:?} e {real:?}");
            }
        }
    }

    /// As tintas não contam nada que o grupo não viu: com e sem porta secreta, e com a sala não vista de outro jeito, a placa
    /// recebe os mesmos bytes.
    #[test]
    fn the_look_of_the_place_tells_nothing_unseen() {
        let map: Value = serde_json::from_str(include_str!(
            "../../centelha-web/art/grid/mapas/cripta.json"
        ))
        .unwrap();
        // na antecâmara, com as portas fechadas
        let at = Point::new(500, 900).unwrap();
        let today = drawn(&map, at);
        let mut plain = map.clone();
        let walls = plain["muros"].as_array_mut().unwrap();
        while let Some(i) = walls.iter().position(|w| w["secreta"] == true) {
            walls[i - 1]["ate"] = walls[i + 1]["ate"].clone();
            walls.drain(i..=i + 1);
        }
        assert!(drawn(&plain, at) == today, "a porta secreta aparece");
        // a câmara do fundo perde o estrado e o entulho
        let mut other = map.clone();
        let floors = other["regioes"].as_array_mut().unwrap();
        let all = floors.len();
        floors.retain(|r| r["altura"] != 40 && r["pontos"][0][0] != 1780);
        assert_eq!(floors.len() + 2, all);
        assert!(drawn(&other, at) == today, "a sala não vista aparece");
        // e, na própria câmara, a diferença se vê
        let there = Point::new(1900, 800).unwrap();
        assert!(drawn(&other, there) != drawn(&map, there));
    }

    /// O caminho que passa por chão não visto diz isso; o que não passa, não.
    #[test]
    fn the_route_over_the_unseen_floor_says_so() {
        let s = with_floor("01");
        let me = s.ids()[0];
        let p = |x, y| Point::new(x, y).unwrap();
        let from = s.piece(me).unwrap().pos;
        let told = |to: Point| s.tell(&s.go(me, &[from, to]).unwrap(), None).0;
        assert!(!told(p(250, 300)).contains("Não dá para ver"));
        let dark = centelha_grid::board::Intent::Move {
            piece: me,
            route: vec![from, p(550, 200)],
            expect: from,
        };
        assert!(s.crosses_unseen(&dark));
    }

    /// Ninguém salta para o chão que o grupo não viu, e a frase não diz o que há lá.
    #[test]
    fn the_jump_to_the_unseen_floor_is_not_offered() {
        let s = with_floor("01");
        let me = s.ids()[0];
        let p = |x, y| Point::new(x, y).unwrap();
        let from = s.piece(me).unwrap().pos;
        let (scene, _) = s.scene(&[]);
        let tiles = crate::board::Board::new(&scene);
        let mut way = tiles.route_with(&scene, 0, p(250, 300), true).unwrap();
        assert_ne!(s.jump(me, Some(&way)), Err(act::DARK_JUMP));
        way.points = vec![from, p(550, 200)];
        assert_eq!(s.jump(me, Some(&way)), Err(act::DARK_JUMP));
        assert_eq!(s.jump(99, Some(&way)), Err(combat::NO_JUMP));
        // na passarela do pátio, o chão logo abaixo só se vê da beira
        let map: Value = serde_json::from_str(include_str!(
            "../../centelha-web/art/grid/mapas/patio-do-castelo.json"
        ))
        .unwrap();
        for (y, dark) in [(2100, true), (2030, false)] {
            let s = seat_from(&map, p(1000, y));
            let (scene, _) = s.scene(&[]);
            let way = crate::board::Board::new(&scene).route_with(&scene, 0, p(1000, 1700), true);
            assert_eq!(s.jump(1, way.as_ref()) == Err(act::DARK_JUMP), dark, "{y}");
        }
    }

    /// O que o jogador recebe num combate com o chão na vista: o mapa de 10 m por 8 m com `regions` e `walls`, e as peças dele
    /// (1, 2...) postas ou mudadas de lugar na ordem de `at`.
    fn seen_from(regions: &str, walls: &str, at: &[(u32, i32, i32)]) -> Seat {
        seen_then(regions, walls, at, None)
    }

    /// Como [`seen_from`], e no fim a intenção `last` do Mestre.
    fn seen_then(regions: &str, walls: &str, at: &[(u32, i32, i32)], last: Option<&str>) -> Seat {
        seen_as(25, (regions, walls), at, last)
    }

    /// Como [`seen_then`], com as peças do raio `radius`.
    fn seen_as(
        radius: i32,
        (regions, walls): (&str, &str),
        at: &[(u32, i32, i32)],
        last: Option<&str>,
    ) -> Seat {
        use centelha_grid::board::view::{Audience, Memory, project_with};
        use centelha_grid::board::{Role, apply, validate};
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":800,"regioes":[{regions}],"muros":[{walls}],"beiras":[]}}"#
        );
        let map = Map::from_json(&text).unwrap();
        let mut board = Board::new(&map, centelha_grid::clock::Mode::Pgr);
        let mut view = project_with(&board, &map, Audience::Players, Memory::Floor);
        for step in at.iter().map(Ok).chain(last.map(Err)) {
            let step = match step {
                Err(text) => text.to_owned(),
                Ok(&(id, x, y)) if board.pieces().get(id).is_some() => {
                    format!(r#"{{"v":1,"tipo":"reposicionar","peca":{id},"destino":[{x},{y}]}}"#)
                }
                Ok(&(id, x, y)) => format!(
                    r#"{{"v":1,"tipo":"por","peca":{id},"corpo":{{"pos":[{x},{y}],"raio":{radius},"direcao":[1,0],"de_pe":true,"lado":0,"fah":10,"alcance":100,"altura":170,"apoio":"bipede","dono":7,"passos":{{"batalha":250,"arranque":600,"corrida":900}},"chaves":{{"iniciativa":0,"raciocinio":3,"prontidao":2,"destreza":4,"d6":0}}}}}}"#
                ),
            };
            let step = wire::intent_from_json(&step).unwrap();
            for e in validate(&board, &map, Role::Master, &step).unwrap() {
                apply(&mut board, &map, &e).unwrap();
            }
            view = project_with(&board, &map, Audience::Players, Memory::View(&view));
        }
        let players = board.doors().players_map(&map).0.without_floor();
        let (text, hash) = (
            wire::view_to_json(&view).unwrap(),
            wire::view_hash_text(&view),
        );
        Seat::open(&text, &hash, &players.players_text(), Some(7), Vec::new()).unwrap()
    }

    /// O muro baixo tem a altura cheia, no desenho e no mapa, até o grupo ver o chão encostado nele; daí em diante, a dele.
    #[test]
    fn the_low_wall_is_a_full_wall_until_it_is_seen() {
        let low =
            r#",{"de":[700,50],"ate":[700,250],"espessura":10,"tapa":true,"base":0,"topo":90}"#;
        let walls = format!("{WALLS}{low}");
        let height = |s: &Seat| {
            let wall = s.scene(&[]).0.walls[2];
            (wall.height, wall.heights_cm)
        };
        let far = seen_from("", &walls, &[(1, 150, 100)]);
        let near = seen_from("", &walls, &[(1, 150, 100), (1, 580, 420)]);
        let back = seen_from("", &walls, &[(1, 150, 100), (1, 580, 420), (1, 150, 100)]);
        let full = far.scene(&[]).0.walls[0].height;
        assert_eq!(height(&far).0, full);
        assert_eq!(height(&far).1, None);
        assert_eq!(height(&near), (0.9, Some((0, 90))));
        assert_eq!(height(&back), height(&near));
    }

    /// O fosso no meio, com o chão visto dos dois lados: o caminho passa por chão não visto.
    #[test]
    fn a_dark_pit_between_two_seen_sides_is_not_missed() {
        let pit =
            r#"{"tipo":"piso","pontos":[[550,200],[850,200],[850,600],[550,600]],"altura":-250}"#;
        let (scene, _) = seen_from(pit, "", &[(1, 200, 400)]).scene(&[]);
        let known = scene.known.unwrap();
        let p = |x, y| Point::new(x, y).unwrap();
        assert!(known.has_point(p(200, 400)) && known.has_point(p(950, 400)));
        assert!(known.misses(&[p(200, 400), p(950, 400)]));
        assert!(!known.misses(&[p(200, 100), p(950, 100), p(950, 400)]));
    }

    /// A porta à vista, com chão não visto no caminho: a peça vai até ela, como iria andando, e a tela diz que não vê tudo. O
    /// que há nesse chão não muda nem a ordem nem a frase.
    #[test]
    fn the_door_beyond_the_unseen_floor_is_reached() {
        use crate::orders::use_door;
        use centelha_grid::tick::Order;
        let door = r#"{"de":[950,0],"ate":[950,350],"espessura":10,"tapa":true},{"de":[950,350],"ate":[950,450],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},{"de":[950,450],"ate":[950,800],"espessura":10,"tapa":true}"#;
        let fight = r#"{"v":1,"tipo":"iniciativa","rolagens":[{"peca":1,"iniciativa":12,"d6":6}]}"#;
        let ask = |high: i32| {
            let pit = format!(
                r#"{{"tipo":"piso","pontos":[[550,0],[850,0],[850,800],[550,800]],"altura":{high}}}"#
            );
            let s = seen_then(&pit, door, &[(1, 200, 400)], Some(fight));
            let (scene, ids) = s.scene(&[]);
            let tiles = crate::board::Board::new(&scene);
            let at = ids.iter().position(|&id| id == 1).unwrap();
            let asked = use_door((s.board(), s.map()), (&tiles, &scene), (at, 1), 1, false);
            let asked = asked.unwrap();
            let dark = s.crosses_unseen(&asked);
            (s.tell(&asked, None), asked, dark)
        };
        let deep = ask(-250);
        assert_eq!(deep.0, (act::UNSEEN_WAY.to_owned(), true));
        assert!(deep.2);
        let centelha_grid::board::Intent::Order {
            order: Order::Use { path, .. },
            ..
        } = &deep.1
        else {
            panic!("{:?}", deep.1);
        };
        assert!(path.last().is_some_and(|p| p.x() > 850));
        assert_eq!(ask(-400), deep);
        // sem o fosso, o grupo vê todo o chão
        let plain = ask(0);
        assert_eq!(plain.0.0, "Clique para ir até a porta e abrir");
        assert!(!plain.2);
    }

    /// O chão do outro lado da janela: não se vê, até alguém do grupo passar por lá; daí em diante a queda se diz, mesmo sem o ver
    /// agora.
    #[test]
    fn the_floor_beyond_the_window_stays_known() {
        use centelha_grid::board::{Landing, preview::window_ahead};
        let walls = r#"{"de":[500,0],"ate":[500,350],"espessura":10,"tapa":true},{"de":[500,350],"ate":[500,450],"espessura":10,"tipo":"janela","estado":"aberta","secreta":false,"quem_abre":"todos","base":0,"topo":90},{"de":[500,450],"ate":[500,800],"espessura":10,"tapa":true}"#;
        let low =
            r#"{"tipo":"piso","pontos":[[505,0],[1000,0],[1000,800],[505,800]],"altura":-400}"#;
        let ahead = |at: &[(u32, i32, i32)]| {
            let s = seen_from(low, walls, at);
            let from = s.piece(1).unwrap().pos;
            window_ahead(&s.view, s.map(), (1, from), 1).unwrap()
        };
        assert_eq!(ahead(&[(1, 460, 400)]), Landing::Unseen);
        assert_eq!(
            ahead(&[(1, 460, 400), (2, 560, 400), (2, 100, 100)]),
            Landing::Falls(400)
        );
    }

    const WALLS: &str = r#"{"de":[500,0],"ate":[500,300],"espessura":10,"tapa":true},{"de":[500,500],"ate":[500,800],"espessura":10,"tapa":true}"#;

    /// Tudo o que a tela diz de ir a cada canto do mapa: a régua, a prévia e o ponto de passagem. A segunda parte conta os
    /// caminhos que passam por chão não visto e os outros.
    fn answers(s: &Seat) -> (Vec<String>, (usize, usize)) {
        use crate::board::Outcome;
        let (scene, ids) = s.scene(&[]);
        let board = crate::board::Board::new(&scene);
        let known = scene.known.as_ref().unwrap();
        let (mut out, mut dark, mut plain) = (Vec::new(), 0, 0);
        let mut wide = scene.clone();
        for (i, &id) in ids.iter().enumerate() {
            // a volta até a outra peça, de onde quer que ela se veja
            for k in 0..10 * 8 {
                let j = (i + 1) % ids.len();
                wide.pieces[j].cm = (k % 10 * 100 + 50, k / 10 * 100 + 50);
                out.push(format!("{:?}", board.around(&wide, i, j, 100)));
            }
            wide.pieces = scene.pieces.clone();
            for k in 0..20 * 16 {
                let to = Point::new(k % 20 * 50 + 26, k / 20 * 50 + 26).unwrap();
                let Some(r) = board.route_on(&scene, i, &[], to, true) else {
                    continue;
                };
                let (way, takes) = crate::way::tell(&r);
                out.push(format!("{r:?} {way} {}", board.ruler(&scene, &r)));
                // o ponto que se arrasta até ali, com outro depois dele, e o que sai
                let mut traced = crate::way::Way::default();
                let of = (id, scene.pieces[i].cm);
                for (x, y) in [(300, 400), (400, 400)] {
                    let at = Point::new(x, y).unwrap();
                    let leg = board.route_on(&scene, i, traced.path(), at, false);
                    traced.add(of, leg.unwrap()).unwrap();
                }
                let mut leg = |path: &[Point], at| board.route_on(&scene, i, path, at, false);
                let moved = traced.changed(0, Some(to), &mut leg);
                let (told, _) = crate::way::tell_moved(&moved);
                if moved.0.is_ok() {
                    let route = moved.1.as_ref().unwrap();
                    let unseen = known.misses(&route.points);
                    assert_eq!(told.contains("não dá para ver"), unseen, "{told}");
                    assert_eq!(told.contains(" m de movimento"), !unseen, "{told}");
                }
                out.push(format!("{moved:?} {told}"));
                let last = traced.changed(1, Some(to), &mut leg);
                out.push(format!("{last:?} {}", crate::way::tell_moved(&last).0));
                let unseen = known.misses(&r.points);
                assert!(!(unseen && matches!(r.outcome, Outcome::Climb(_))), "{r:?}");
                if !r.confirmable() {
                    continue;
                }
                assert_eq!(unseen, r.outcome == Outcome::Unseen);
                assert_eq!(unseen, r.cost.is_none());
                assert!(takes && way.contains("não dá para ver") == unseen, "{way}");
                if let Some(go) = s.go(id, &r.points) {
                    let (text, ok) = s.tell(&go, r.cost);
                    assert_eq!(text == act::UNSEEN_WAY, unseen, "{text}");
                    assert!(ok || !unseen, "{text}");
                    out.push(text);
                    if unseen { dark += 1 } else { plain += 1 }
                }
            }
        }
        (out, (dark, plain))
    }

    /// O caminho que passa por chão não visto pode virar ordem, sem preço e sem recusa de subida; o resto, como sempre. E o que
    /// a tela mostra e diz é igual, seja o que for que há no chão não visto: plano, fosso, torre, rampa ou barro.
    #[test]
    fn the_unseen_floor_never_has_a_price() {
        // o grupo num estrado de 60 cm ou de 3 m, ou no chão; atrás do muro, o canto de cima à direita
        for (radius, high, base) in [
            (25, 0, true),
            (25, 60, true),
            (25, 300, false),
            (90, 0, true),
            (90, 60, true),
        ] {
            let here = format!(
                r#"{{"tipo":"piso","pontos":[[0,0],[500,0],[500,800],[0,800]],"altura":{high}}}"#
            );
            let corner = "[[600,0],[800,0],[800,100],[600,100]]";
            let worlds = [
                String::new(),
                format!(r#",{{"tipo":"piso","pontos":{corner},"altura":-250}}"#),
                format!(r#",{{"tipo":"piso","pontos":{corner},"altura":400}}"#),
                format!(
                    r#",{{"tipo":"piso","pontos":{corner},"rampa":{{"de":[600,50,0],"ate":[800,50,75]}}}}"#
                ),
                format!(r#",{{"tipo":"terreno-dificil","pontos":{corner}}}"#),
            ];
            let seats: Vec<Seat> = worlds
                .iter()
                .map(|w| {
                    let at = [(1, 150, 300), (2, 150, 500)];
                    seen_as(radius, (&format!("{here}{w}"), WALLS), &at, None)
                })
                .collect();
            let (first, (dark, plain)) = answers(&seats[0]);
            assert!(plain > 20 && (dark > 5 || !base), "{high}: {dark} {plain}");
            for s in &seats[1..] {
                assert!(s.same_board(&seats[0]));
                assert_eq!(s.scene(&[]), seats[0].scene(&[]));
                assert_eq!(answers(s).0, first);
            }
        }
    }

    #[test]
    fn what_does_not_match_does_not_open() {
        let (v, h) = view("47");
        let open = |v: &str, h: &str, m: &str| Seat::open(v, h, m, None, Vec::new()).unwrap_err();
        assert_eq!(open(&v, "0000000000000000", &map("47")), Broken::Hash);
        assert!(matches!(open("{}", &h, &map("47")), Broken::Unread(_)));
        assert!(matches!(open(&v, &h, "{}"), Broken::Unread(_)));
        // o mapa com a secreta revelada numera os muros de outro jeito: a vista é de antes dele
        assert_eq!(open(&v, &h, &map("revelada")), Broken::Doors);
        // um muro trocado de lugar, com o mesmo número de aberturas
        let moved = map("47")
            .replace("[500,800],\"ate\":[500,900]", "[500,800],\"ate\":[500,890]")
            .replace(
                "[500,900],\"ate\":[500,1000]",
                "[500,890],\"ate\":[500,1000]",
            );
        assert_ne!(moved, map("47"));
        assert_eq!(open(&v, &h, &moved), Broken::Doors);
        // a porta e o muro vizinho trocados, sem mudar trecho nenhum: a abertura é outra
        let mut other: Value = serde_json::from_str(&map("47")).unwrap();
        let (door, wall) = (other["muros"][1].clone(), other["muros"][2].clone());
        let at = |mut w: Value, place: &Value| {
            w["de"] = place["de"].clone();
            w["ate"] = place["ate"].clone();
            w
        };
        other["muros"][1] = at(wall.clone(), &door);
        other["muros"][2] = at(door, &wall);
        assert_eq!(open(&v, &h, &other.to_string()), Broken::Doors);
    }

    /// O dono da peça é o número da mesa: 7 tem duas peças no passo 43, e 8, uma.
    #[test]
    fn the_labels_say_whose_piece_it_is_and_nothing_of_the_rest() {
        let s = seat("43", Some(7), &[]);
        let (a, b, other) = (1_634_685_445, 3_678_285_863, 60_564_992);
        assert!(s.is_mine(a) && s.is_mine(b) && !s.is_mine(other));
        assert_eq!(
            (s.label(a), s.label(b), s.label(other)),
            (
                "Sua peça 1".to_owned(),
                "Sua peça 2".to_owned(),
                "Do grupo".to_owned()
            )
        );
        let s = seat("43", Some(8), &[]);
        assert_eq!(s.label(other), "Sua peça");
        assert_eq!(
            (s.label(a), s.label(b)),
            ("Do grupo 1".into(), "Do grupo 2".into())
        );
        assert!(s.has_piece() && !s.watching());
        // quem assiste não tem peça, nem quem ainda não recebeu uma
        let s = seat("43", None, &[]);
        assert!(!s.has_piece() && s.watching() && !s.is_mine(a));
        assert_eq!(s.label(a), "Do grupo 2");
        // nem a peça do Mestre, que também não tem dono na vista, passa por dele
        let s = seat("44", None, &[]);
        assert!(s.ids().into_iter().any(|i| s.label(i) == UNKNOWN));
        assert!(!s.has_piece() && s.ids().into_iter().all(|i| !s.is_mine(i)));
        let s = seat("43", Some(9), &[]);
        assert!(!s.has_piece() && !s.watching());
    }

    #[test]
    fn the_name_is_what_the_master_gave_and_a_name_of_nobody_goes_nowhere() {
        // a peça do Mestre à vista no passo 44
        let s = seat("44", Some(7), &[]);
        let foe = s
            .ids()
            .into_iter()
            .find(|&i| s.label(i) == UNKNOWN)
            .unwrap();
        let s = seat(
            "44",
            Some(7),
            &[(foe, "Lobo"), (5, "canario-fora-da-vista")],
        );
        assert_eq!(s.label(foe), "Lobo");
        // o nome de uma peça não muda o rótulo de outra (a partida das fixtures só mostra uma por vez: a segunda é cópia dela)
        let mut pair = seat("44", Some(7), &[(foe, "Lobo")]);
        let mut twin = pair.piece(foe).unwrap().clone();
        twin.piece = foe ^ 1;
        pair.view.pieces.push(twin);
        assert_eq!(
            (pair.label(foe), pair.label(foe ^ 1)),
            ("Lobo".to_owned(), UNKNOWN.to_owned())
        );
        let s2 = seat("44", Some(7), &[(foe, "Lo\u{202e}bo")]);
        assert_eq!(s2.label(foe), "Lobo");
        let all: String = s
            .ids()
            .into_iter()
            .map(|i| s.label(i))
            .chain(marks(&s).into_iter().map(|m| m.1))
            .chain(s.scene(&[]).0.pieces.into_iter().map(|p| p.name))
            .collect();
        assert!(all.contains("Lobo") && !all.contains("canario"), "{all}");
        // o nome dado à peça de um jogador: o dono sabe que é a dele, e os outros veem o nome
        let own: Vec<u32> = s.ids().into_iter().filter(|&i| s.is_mine(i)).collect();
        let [first, second] = own[..] else {
            panic!("o jogador 7 tem duas peças");
        };
        assert_eq!(
            (s.label(first), s.label(second)),
            ("Sua peça 1".to_owned(), "Sua peça 2".to_owned())
        );
        let names = [(first, "Corvo\u{202e}")];
        let s = seat("44", Some(7), &names);
        assert_eq!(
            (s.label(first), s.label(second)),
            ("Corvo (você)".to_owned(), "Sua peça".to_owned())
        );
        let other = seat("44", Some(8), &names);
        assert_eq!(
            (other.label(first), other.label(second)),
            ("Corvo".to_owned(), "Do grupo".to_owned())
        );
        assert_eq!(seat("44", None, &names).label(first), "Corvo");
        assert_eq!(
            seat("44", Some(7), &[(first, "\u{200f}")]).label(first),
            "Sua peça 1"
        );
        // o aliado, com e sem nome
        let ally = |names: &[(u32, &str)]| {
            let s = seat("32", Some(7), names);
            let id = s
                .ids()
                .into_iter()
                .find(|&i| s.piece(i).unwrap().ally)
                .unwrap();
            (id, s.label(id))
        };
        let (id, bare) = ally(&[]);
        assert_eq!(bare, "Aliado");
        assert_eq!(ally(&[(id, "Guia")]).1, "Guia · aliado");
        // o nome só de caracteres de direção é como nenhum, na peça à vista e no aliado
        assert_eq!(ally(&[(id, "\u{200f}")]).1, "Aliado");
        let s = seat("44", Some(7), &[(foe, "\u{200f}\u{202e}")]);
        assert_eq!(s.label(foe), UNKNOWN);
    }

    #[test]
    fn the_picture_comes_only_from_the_name_on_show() {
        let row = |id: &str, name: &str, src: &str| [id, name, src].map(str::to_owned);
        let gallery = Gallery::new([row("lobo", "Lobo", "/lobo"), row("xorn", "Xorn", "/xorn")]);
        let foe = seat("44", Some(7), &[]);
        let foe = foe.ids().into_iter().find(|&i| !foe.is_mine(i)).unwrap();
        let seen = |names: &[(u32, &str)]| {
            seat("44", Some(7), names)
                .picture(foe, &gallery)
                .map(str::to_owned)
        };
        assert_eq!(seen(&[]), None);
        assert_eq!(seen(&[(foe, "Fera")]), None);
        assert_eq!(seen(&[(foe, "lobo 2")]).as_deref(), Some("/lobo"));
        assert_eq!(seen(&[(foe, "Xorn")]).as_deref(), Some("/xorn"));
        assert_eq!(seen(&[(foe + 1, "Lobo")]), None);
    }

    /// Os nomes em cima das peças: num mundo há outros dois Capangas escondidos, no outro não, e a tela do jogador é a mesma.
    #[test]
    fn the_short_names_do_not_tell_of_a_piece_out_of_sight() {
        let foe = {
            let s = seat("44", Some(7), &[]);
            s.ids().into_iter().find(|&i| s.label(i) == UNKNOWN)
        }
        .unwrap();
        let shown = |s: &Seat| -> Vec<(String, String, bool)> {
            let pieces = s.scene(&[]).0.pieces.into_iter();
            pieces.map(|p| (p.name, p.tag, p.hidden)).collect()
        };
        let mut alone = seat("44", Some(7), &[(foe, "Capanga")]);
        // os nomes vêm a mais, de um lado e do outro na ordem dos números
        let names = [(1, "Capanga"), (foe, "Capanga"), (u32::MAX, "Capanga")];
        let mut crowd = seat("44", Some(7), &names);
        assert_eq!(shown(&alone), shown(&crowd));
        assert_eq!(crowd.tag(foe), "Capanga");
        assert!(shown(&crowd).iter().all(|p| !p.2));

        // um deles aparece, com número menor na vista: o que já estava fica com o 1, nos dois mundos
        let twin = foe ^ 1;
        for s in [&mut alone, &mut crowd] {
            s.names.retain(|(n, _)| *n != twin);
            s.names.push((twin, "Capanga".to_owned()));
            let mut view = s.view.clone();
            let mut other = s.piece(foe).unwrap().clone();
            other.piece = twin;
            view.pieces.push(other);
            view.pieces.sort_by_key(|p| p.piece);
            s.see(view, s.map.clone());
            assert_eq!(
                (s.tag(foe), s.tag(twin)),
                ("Capanga 1".into(), "Capanga 2".into())
            );
            assert_eq!(s.label(twin), "Capanga 2");
        }
        assert_eq!(shown(&alone), shown(&crowd));

        // o primeiro sai da vista: o outro não vira 1. A tela que abre agora nunca viu o primeiro, e não fala dele
        let mut view = crowd.view.clone();
        view.pieces.retain(|p| p.piece != foe);
        crowd.see(view, crowd.map.clone());
        assert_eq!(crowd.tag(twin), "Capanga 2");
        let mut fresh = crowd.clone();
        fresh.tags = Tags::default();
        fresh.meet();
        assert_eq!(fresh.tag(twin), "Capanga");
        // e a que relê tudo sem fechar continua a de antes
        fresh.follow(&crowd);
        assert_eq!(fresh.tag(twin), "Capanga 2");
    }

    #[test]
    fn the_short_name_says_whose_and_is_cut() {
        let s = seat("44", Some(7), &[]);
        let tags: Vec<String> = s.ids().into_iter().map(|i| s.tag(i)).collect();
        for t in ["Sua peça 1", "Sua peça 2", "Do grupo", UNKNOWN] {
            assert!(tags.iter().any(|n| n == t), "{t}: {tags:?}");
        }
        let own = s.ids().into_iter().find(|&i| s.is_mine(i)).unwrap();
        let s = seat("44", Some(7), &[(own, "Corvo da Torre Alta")]);
        assert_eq!(s.tag(own), "Corvo da Torre…");
        assert_eq!(s.label(own), "Corvo da Torre Alta (você)");
    }

    /// A marca diz onde e quando, com o nome que se conhecia; a fita leva só quem o grupo acompanha.
    #[test]
    fn the_marks_tell_when_and_the_fita_only_has_whom_the_group_follows() {
        let with_marks = (0..=47)
            .map(|n| seat(&format!("{n:02}"), Some(7), &[]))
            .find(|s| !marks(s).is_empty())
            .unwrap();
        let (_, text, at) = marks(&with_marks)[0].clone();
        assert!(
            text.starts_with("Desconhecido: visto por último no Tick "),
            "{text}"
        );
        let pos = with_marks.view.marks[0].pos;
        let (x, z) = (pos.x() as f32 / 100.0, pos.y() as f32 / 100.0);
        assert!((at.x - x).abs() < 1e-4 && (at.z - z).abs() < 1e-4);
        assert!(!text.contains("chão"), "{text}");
        assert!(!with_marks.ids().contains(&marks(&with_marks)[0].0));
        let s = seat("44", Some(7), &[]);
        assert!(s.timed().len() < s.ids().len());
        assert!(s.timed().iter().all(|&i| s.label(i) != UNKNOWN));
    }
}
