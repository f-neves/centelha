//! O editor dos mapas do Mestre, sem o navegador: salvar com a resposta perdida e com outra aba, o quadro ao lado e a lista
//! de erros.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorState, Material, ObjectKind, Opener, OpeningKind, RegionKind, Toughness,
};
use centelha_mapas::check::{Warning, check, warnings};
use centelha_mapas::edit::{self, Chosen};
use centelha_mapas::make::from_map_text;
use centelha_mapas::{Board, Drawing, Opened, Part, Tool, objects};
use centelha_supabase::{
    DrawingError, DrawingFault, DrawingSaved, DrawingsApi, NotOpened, Remote, TableDrawing,
    WholeDrawing,
};
use centelha_telas::UNREACHABLE_TEXT;
use centelha_telas::mapas::editor::{
    Change, Kept, Sheet, apply, new_object_html, notes_html, panel_html, part_key, read_height,
    read_metres, read_part,
};

const OBJECTS: &str = include_str!("../../centelha-grid/tests/fixtures/mesa/mapa-objetos.json");

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

#[derive(Clone, Copy)]
enum Fate {
    /// O banco faz, e a resposta se perde.
    Lost,
    /// O pedido se perde antes de chegar.
    Dropped,
    Fails(DrawingFault),
    Unreachable,
    NoSession,
}

/// O banco com um mapa, pela regra dele: a versão certa grava, o texto repetido não muda nada, e a antiga não entra.
struct Bank {
    text: RefCell<(i64, String)>,
    fates: RefCell<VecDeque<Fate>>,
    asked: RefCell<Vec<String>>,
}

fn bank(fates: &[Fate]) -> Bank {
    Bank {
        text: RefCell::new((3, "velho".to_owned())),
        fates: RefCell::new(fates.iter().copied().collect()),
        asked: RefCell::default(),
    }
}

impl Bank {
    fn end<T>(&self, work: impl FnOnce() -> T) -> Remote<Result<T, DrawingError>> {
        let fail = |f| Remote::Ready(Err(DrawingError::new(f, "a frase do banco.")));
        match self.fates.borrow_mut().pop_front() {
            None => Remote::Ready(Ok(work())),
            Some(Fate::Lost) => {
                work();
                fail(DrawingFault::Unsure)
            }
            Some(Fate::Dropped) => fail(DrawingFault::Unsure),
            Some(Fate::Fails(f)) => fail(f),
            Some(Fate::Unreachable) => Remote::Unreachable,
            Some(Fate::NoSession) => Remote::NoSession,
        }
    }
    fn now(&self) -> (i64, String) {
        self.text.borrow().clone()
    }
}

fn row(id: &str, name: &str, version: i64) -> TableDrawing {
    TableDrawing {
        id: id.to_owned(),
        name: name.to_owned(),
        version,
        created: "c".to_owned(),
        changed: "m".to_owned(),
        size: 1,
    }
}

impl DrawingsApi for Bank {
    async fn save_drawing(
        &self,
        id: &str,
        version: i64,
        text: &str,
    ) -> Remote<Result<DrawingSaved, DrawingError>> {
        self.asked
            .borrow_mut()
            .push(format!("{id} {version} {text}"));
        self.end(|| {
            let mut now = self.text.borrow_mut();
            let changed = "m".to_owned();
            if now.1 == text {
                let version = now.0;
                return DrawingSaved::Saved { version, changed };
            }
            if now.0 != version {
                let version = now.0;
                return DrawingSaved::Stale { version, changed };
            }
            *now = (version + 1, text.to_owned());
            let version = now.0;
            DrawingSaved::Saved { version, changed }
        })
    }
    async fn create_drawing(
        &self,
        t: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<TableDrawing, DrawingError>> {
        self.asked
            .borrow_mut()
            .push(format!("criar {t} {id} {name} {text}"));
        self.end(|| row(id, name, 1))
    }
    async fn drawings(&self, _: &str) -> Remote<Result<Vec<TableDrawing>, DrawingError>> {
        panic!("o editor não pede a lista")
    }
    async fn drawing(&self, _: &str) -> Remote<Result<WholeDrawing, DrawingError>> {
        panic!("salvar não lê")
    }
    async fn rename_drawing(&self, _: &str, _: &str) -> Remote<Result<(), DrawingError>> {
        panic!("salvar não renomeia")
    }
    async fn delete_drawing(&self, _: &str) -> Remote<Result<(), DrawingError>> {
        panic!("salvar não apaga")
    }
    async fn new_drawn_combat(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Remote<Result<String, NotOpened>> {
        panic!("salvar não abre combate")
    }
}

fn sheet() -> Sheet {
    Sheet::of(&WholeDrawing {
        row: row("d1", "Cripta", 3),
        table_id: "m1".to_owned(),
        text: "velho".to_owned(),
    })
}

fn failed() -> Kept {
    Kept::Failed("a frase do banco.".to_owned())
}

#[test]
fn each_save_goes_over_the_version_it_knows() {
    let (b, mut s) = (bank(&[]), sheet());
    assert_eq!(block_on(s.save(&b, "um")), Kept::Saved);
    assert_eq!(block_on(s.save(&b, "dois")), Kept::Saved);
    assert_eq!(*b.asked.borrow(), ["d1 3 um", "d1 4 dois"]);
}

/// Com a resposta perdida, o texto novo só vai depois de o antigo se confirmar: nada de acusar outra aba que não existe.
#[test]
fn a_lost_answer_is_asked_again_before_the_new_text() {
    for fate in [Fate::Lost, Fate::Dropped] {
        let (b, mut s) = (bank(&[fate]), sheet());
        assert_eq!(block_on(s.save(&b, "um")), failed());
        assert_eq!(block_on(s.save(&b, "dois")), Kept::Saved);
        assert_eq!(*b.asked.borrow(), ["d1 3 um", "d1 3 um", "d1 4 dois"]);
        assert_eq!(b.now(), (5, "dois".to_owned()));
        // e o seguinte não repete mais nada
        assert_eq!(block_on(s.save(&b, "tres")), Kept::Saved);
        assert_eq!(b.asked.borrow().len(), 4);
    }
    // o mesmo texto de novo é um pedido só
    let (b, mut s) = (bank(&[Fate::Lost]), sheet());
    assert_eq!(block_on(s.save(&b, "um")), failed());
    assert_eq!(block_on(s.save(&b, "um")), Kept::Saved);
    assert_eq!(b.asked.borrow().len(), 2);
    // se o reenvio também se perde, o novo não vai
    let (b, mut s) = (bank(&[Fate::Lost, Fate::Lost]), sheet());
    assert_eq!(block_on(s.save(&b, "um")), failed());
    assert_eq!(block_on(s.save(&b, "dois")), failed());
    assert_eq!(*b.asked.borrow(), ["d1 3 um", "d1 3 um"]);
}

/// Desfazer até o texto de antes não apaga a dúvida: o banco pode ter gravado o que ficou sem resposta.
#[test]
fn going_back_after_a_lost_answer_is_still_something_to_save() {
    let (b, mut s) = (bank(&[Fate::Lost]), sheet());
    assert!(!s.unsaved(false) && s.unsaved(true));
    assert_eq!(block_on(s.save(&b, "um")), failed());
    assert_eq!(b.now(), (4, "um".to_owned()));
    assert!(s.unsaved(false));
    assert_eq!(block_on(s.save(&b, "velho")), Kept::Saved);
    assert_eq!(*b.asked.borrow(), ["d1 3 um", "d1 3 um", "d1 4 velho"]);
    assert_eq!(b.now(), (5, "velho".to_owned()));
    assert!(!s.unsaved(false));
    // guardar como outro mapa também acaba com a dúvida: a folha passa a ser a nova
    let (b, mut s) = (bank(&[Fate::Lost]), sheet());
    assert_eq!(block_on(s.save(&b, "um")), failed());
    let new = block_on(s.save_as(&b, "m1", "novo", "x", "um"));
    assert!(new == Kept::Saved && !s.unsaved(false));
}

#[test]
fn another_tab_is_never_written_over() {
    let (b, mut s) = (bank(&[]), sheet());
    *b.text.borrow_mut() = (4, "da outra".to_owned());
    for _ in 0..2 {
        assert_eq!(block_on(s.save(&b, "um")), Kept::Stale);
    }
    assert_eq!(b.now(), (4, "da outra".to_owned()));

    // também quando a resposta se perdeu e a outra aba gravou no meio
    let (b, mut s) = (bank(&[Fate::Lost]), sheet());
    assert_eq!(block_on(s.save(&b, "um")), failed());
    *b.text.borrow_mut() = (5, "da outra".to_owned());
    assert_eq!(block_on(s.save(&b, "dois")), Kept::Stale);
    assert_eq!(b.now(), (5, "da outra".to_owned()));

    // como outro mapa, guarda, e dali em diante é ele
    let new = block_on(s.save_as(&b, "m1", "novo", "Cripta (cópia)", "dois"));
    assert_eq!((new, s.id.as_str()), (Kept::Saved, "novo"));
    assert_eq!(s.name, "Cripta (cópia)");
    *b.text.borrow_mut() = (1, "dois".to_owned());
    assert_eq!(block_on(s.save(&b, "tres")), Kept::Saved);
    assert_eq!(b.asked.borrow().last().unwrap(), "novo 1 tres");
}

#[test]
fn every_refusal_keeps_the_sheet() {
    for (fate, want) in [
        (Fate::Fails(DrawingFault::Gone), Kept::Gone),
        (Fate::Fails(DrawingFault::TooBig), failed()),
        (Fate::Fails(DrawingFault::NotMaster), failed()),
        (Fate::NoSession, Kept::NoSession),
        (Fate::Unreachable, Kept::Failed(UNREACHABLE_TEXT.to_owned())),
    ] {
        let (b, mut s) = (bank(&[fate]), sheet());
        assert_eq!(block_on(s.save(&b, "um")), want);
        assert_eq!(s, sheet());
        let (b, mut s) = (bank(&[fate]), sheet());
        let kept = block_on(s.save_as(&b, "m1", "novo", "x", "um"));
        assert_ne!(kept, Kept::Saved);
        assert_eq!(s, sheet());
        assert_eq!(b.asked.borrow().len(), 1);
    }
    // a resposta perdida do mapa novo se pede de novo, com o mesmo id
    let (b, mut s) = (bank(&[Fate::Lost]), sheet());
    assert_eq!(
        block_on(s.save_as(&b, "m1", "novo", "x", "um")),
        Kept::Saved
    );
    let asked = b.asked.borrow();
    assert_eq!((asked.len(), &asked[0]), (2, &asked[1]));
}

/// Uma sala com uma porta no muro 0.
fn board() -> Board {
    let mut drawing = Drawing::blank(2000, 1500);
    let p = |x, y| centelha_grid::Point::new(x, y).unwrap();
    edit::room(&mut drawing, p(500, 500), p(900, 800)).unwrap();
    edit::opening(&mut drawing, 0, OpeningKind::Door, 200).unwrap();
    Board::open(
        Opened {
            name: None,
            drawing,
            locked: false,
        },
        (800.0, 600.0),
    )
}

fn change(b: &mut Board, field: &str, value: &str, checked: bool) -> Result<(), &'static str> {
    apply(
        b,
        Change {
            field,
            value,
            checked,
        },
    )
}

#[test]
fn metres_are_read_as_people_write_them() {
    for (text, cm) in [
        ("1,5", 150),
        (" 1.5 m ", 150),
        ("0", 0),
        ("0,256", 26),
        ("12m", 1200),
    ] {
        assert_eq!(read_metres(text), Some(cm), "{text}");
    }
    for bad in ["", "m", "-1", "1e3", "1,5,2", "nan", "inf", "20000"] {
        assert_eq!(read_metres(bad), None, "{bad}");
    }
}

#[test]
fn the_panel_writes_every_field_of_the_door() {
    let mut b = board();
    b.choose(Part::Gap(0, 0));
    let gap = |b: &Board| b.editor().drawing().walls[0].gaps[0];
    assert_eq!((gap(&b).from, gap(&b).width), (150, 100));
    change(&mut b, "largura", "1,4", false).unwrap();
    assert_eq!((gap(&b).from, gap(&b).width), (130, 140));
    change(&mut b, "estado", "aberta", false).unwrap();
    assert_eq!(gap(&b).part.initial, DoorState::Open);
    // trancar fecha
    change(&mut b, "trancada", "", true).unwrap();
    assert_eq!(gap(&b).part.initial, DoorState::Closed);
    assert!(gap(&b).part.make.locked && !gap(&b).part.make.key);
    change(&mut b, "chave", "", true).unwrap();
    assert!(gap(&b).part.make.key);
    change(&mut b, "quem-abre", "mestre", false).unwrap();
    assert_eq!(gap(&b).part.opener, Opener::Master);
    // o material novo leva a resistência própria embora
    let mut own = gap(&b);
    own.part.make.own = Some(Toughness {
        absorption: 9,
        life: 9,
    });
    b.set_opening(0, 0, own).unwrap();
    change(&mut b, "material", "carvalho", false).unwrap();
    assert_eq!(gap(&b).part.make.material, Material::Oak);
    assert_eq!(gap(&b).part.make.own, None);
    change(&mut b, "tipo", "janela", false).unwrap();
    assert_eq!(gap(&b).part.kind, OpeningKind::Window);
    assert_eq!(gap(&b).part.make.material, Material::Glass);
    // o que não se lê ou não cabe não muda nada
    let was = gap(&b);
    for (field, value) in [
        ("largura", "x"),
        ("largura", "9"),
        ("material", "papel"),
        ("nada", ""),
    ] {
        assert!(change(&mut b, field, value, false).is_err(), "{field}");
        assert_eq!(gap(&b), was);
    }
    // cada campo que o quadro escreve é um que ele lê
    let html = panel_html(b.editor().drawing(), b.chosen(), false);
    for field in html.split("data-campo=\"").skip(1) {
        let field = field.split('"').next().unwrap();
        let value = ["1", "janela", "fechada", "todos", "vidro"]
            .into_iter()
            .find(|v| change(&mut b.clone(), field, v, false).is_ok());
        assert!(value.is_some(), "{field}");
    }
}

#[test]
fn the_panel_writes_the_wall_and_the_map() {
    let mut b = board();
    b.choose(Part::Wall(1));
    let wall = |b: &Board| {
        let w = &b.editor().drawing().walls[1];
        (w.thickness, w.base, w.top, w.hides)
    };
    change(&mut b, "espessura", "0,4", false).unwrap();
    change(&mut b, "topo", "1", false).unwrap();
    change(&mut b, "base", "0,5", false).unwrap();
    change(&mut b, "tapa", "", false).unwrap();
    assert_eq!(wall(&b), (40, Some(50), Some(100), false));
    change(&mut b, "topo", " ", false).unwrap();
    change(&mut b, "base", "", false).unwrap();
    assert_eq!(wall(&b), (40, None, None, false));
    assert!(change(&mut b, "topo", "alto", false).is_err());

    b.escape().unwrap();
    change(&mut b, "mapa-largura", "30", false).unwrap();
    change(&mut b, "mapa-altura", "12", false).unwrap();
    let d = b.editor().drawing();
    assert_eq!((d.width, d.height), (3000, 1200));
    assert!(change(&mut b, "mapa-altura", "zero", false).is_err());
}

#[test]
fn the_panel_hides_a_door_and_gives_heights() {
    let mut b = board();
    b.choose(Part::Gap(0, 0));
    let part = |b: &Board| b.editor().drawing().walls[0].gaps[0].part;
    change(&mut b, "estado", "aberta", false).unwrap();
    change(&mut b, "secreta", "", true).unwrap();
    assert!(part(&b).secret && part(&b).initial == DoorState::Closed);
    // a secreta é sempre uma porta fechada: o quadro não oferece outra coisa, e o editor recusa
    let html = panel_html(b.editor().drawing(), b.chosen(), false);
    assert!(
        html.contains("<h3>Porta secreta</h3>") && html.contains("data-campo=\"secreta\" checked")
    );
    assert!(!html.contains("\"tipo\"") && !html.contains("\"estado\""));
    for (field, value) in [("estado", "aberta"), ("tipo", "janela")] {
        let why = change(&mut b, field, value, false);
        assert_eq!(why, Err(edit::Refusal::SecretOpen.text()));
    }
    change(&mut b, "secreta", "", false).unwrap();
    assert!(!part(&b).secret);
    change(&mut b, "tipo", "janela", false).unwrap();
    assert!(!panel_html(b.editor().drawing(), b.chosen(), false).contains("\"secreta\""));

    let slope = |b: &Board| b.editor().drawing().regions[0].slope;
    b.choose(Part::Region(0));
    assert!(change(&mut b, "altura", "1", false).is_err());
    change(&mut b, "forma", "nivel", false).unwrap();
    assert_eq!(slope(&b), Some(Slope::Flat(100)));
    change(&mut b, "altura", "-1,5", false).unwrap();
    assert_eq!(slope(&b), Some(Slope::Flat(-150)));
    change(&mut b, "altura", "3", false).unwrap();
    // a sala tem 4 por 3 m: a rampa corre pelo lado maior, e sobe até onde o nível estava
    change(&mut b, "forma", "rampa", false).unwrap();
    let ramp = |z_from, z_to| {
        let p = |x, y| centelha_grid::Point::new(x, y).unwrap();
        Some(Slope::Ramp {
            from: p(500, 650),
            z_from,
            to: p(900, 650),
            z_to,
        })
    };
    assert_eq!(slope(&b), ramp(0, 300));
    change(&mut b, "rampa-de", "-1", false).unwrap();
    change(&mut b, "rampa-ate", "0,5", false).unwrap();
    assert_eq!(slope(&b), ramp(-100, 50));
    let html = panel_html(b.editor().drawing(), b.chosen(), false);
    assert!(html.contains("<h3>Rampa</h3>") && html.contains("value=\"-1\""));
    assert!(change(&mut b, "altura", "1", false).is_err());
    change(&mut b, "forma", "nivel", false).unwrap();
    assert_eq!(slope(&b), Some(Slope::Flat(50)));
    assert!(change(&mut b, "forma", "morro", false).is_err());
    change(&mut b, "forma", "plano", false).unwrap();
    assert_eq!(slope(&b), None);

    for (text, cm) in [
        ("-1,5", Some(-150)),
        ("−2 m", Some(-200)),
        ("1", Some(100)),
        ("--1", None),
        ("-", None),
    ] {
        assert_eq!(read_height(text), cm, "{text}");
    }
    // o muro também desce abaixo do chão
    b.choose(Part::Wall(1));
    change(&mut b, "base", "-2", false).unwrap();
    assert_eq!(b.editor().drawing().walls[1].base, Some(-200));
}

#[test]
fn the_panel_says_what_is_chosen() {
    let b = board();
    let d = b.editor().drawing();
    let of =
        |parts: &[Part], locked| panel_html(d, &parts.iter().copied().collect::<Chosen>(), locked);
    let none = of(&[], false);
    assert!(none.contains("<h3>O mapa</h3>") && none.contains("value=\"20\""));
    assert!(
        none.contains(
            "Pisos e terrenos: 1. Com teto: 1. Muros: 4. Portas e janelas: 1. Objetos: 0."
        )
    );
    let door = of(&[Part::Gap(0, 0)], false);
    assert!(door.contains("<h3>Porta</h3>") && door.contains("value=\"tabuas\" selected"));
    // a abertura não se copia nem gira sozinha
    assert!(door.contains("\"apagar\"") && !door.contains("\"copiar\""));
    let wall = of(&[Part::Wall(1)], false);
    assert!(wall.contains("Comprimento: 3 m.") && wall.contains("data-campo=\"base\" value=\"\""));
    assert!(wall.contains("\"copiar\"") && wall.contains("data-campo=\"tapa\" checked"));
    let many = of(&[Part::Wall(1), Part::Region(0)], false);
    assert!(many.contains("2 partes escolhidas") && many.contains("\"girar\""));
    // só para ver: nada que se mude
    for parts in [
        &[][..],
        &[Part::Wall(0)],
        &[Part::Gap(0, 0)],
        &[Part::Wall(1), Part::Wall(2)],
    ] {
        let html = of(parts, true);
        assert!(!html.contains("data-campo") && !html.contains("data-faz"));
    }
    let mut with = from_map_text(OBJECTS).unwrap().1;
    with.edges.push((with.walls[0].a, with.walls[0].b));
    let html = panel_html(&with, &Chosen::from([Part::Edge(0)]), false);
    assert!(html.contains("parapeito") && html.contains("\"girar\""));
    let html = panel_html(&with, &Chosen::from([Part::Object(0)]), false);
    assert!(html.contains("data-campo=\"comprimento\"") && html.contains("\"girar\""));
    assert!(!panel_html(&with, &Chosen::from([Part::Object(0)]), true).contains("data-campo"));
}

/// O teto: o que a sala propõe, o campo com um piso ou com a sala toda, vazio, e o erro de quem sobe o piso até ele.
#[test]
fn the_panel_writes_the_ceiling() {
    let mut b = board();
    let ceiling = |b: &Board, i: usize| b.editor().drawing().regions[i].ceiling;
    let panel = |b: &Board| panel_html(b.editor().drawing(), b.chosen(), false);
    let field = |value: &str| format!("data-campo=\"teto\" value=\"{value}\"");
    b.choose(Part::Region(0));
    assert!(panel(&b).contains(&field("3")));
    change(&mut b, "teto", "4,5", false).unwrap();
    assert_eq!(ceiling(&b, 0), Some(450));
    assert!(change(&mut b, "teto", "alto", false).is_err());
    assert_eq!(ceiling(&b, 0), Some(450));
    change(&mut b, "teto", " ", false).unwrap();
    assert_eq!(ceiling(&b, 0), None);
    assert!(panel(&b).contains(&field("")));
    let empty = panel_html(b.editor().drawing(), &Chosen::new(), false);
    assert!(!empty.contains("Com teto"));
    b.undo();
    assert_eq!(ceiling(&b, 0), Some(450));
    // sem piso entre o escolhido, não há teto a dar
    b.choose(Part::Wall(0));
    assert!(!panel(&b).contains("\"teto\""));
    assert!(change(&mut b, "teto", "3", false).is_err());

    // a sala que se acabou de desenhar está toda escolhida, e o teto se muda ali mesmo
    let mut d = b.editor().drawing().clone();
    let p = |x, y| centelha_grid::Point::new(x, y).unwrap();
    edit::room(&mut d, p(1000, 500), p(1400, 800)).unwrap();
    edit::rect(&mut d, RegionKind::Difficult, p(1000, 900), p(1400, 1200)).unwrap();
    let mut b = Board::open(
        Opened {
            name: None,
            drawing: d.clone(),
            locked: false,
        },
        (800.0, 600.0),
    );
    let of = |parts: &[Part]| panel_html(&d, &parts.iter().copied().collect::<Chosen>(), false);
    let room = of(&[Part::Region(1), Part::Wall(4), Part::Region(2)]);
    assert!(room.contains(&field("3")) && room.contains("do nível 0"));
    let both = of(&[Part::Region(0), Part::Region(1)]);
    assert!(both.contains(&field("")) && both.contains("tetos diferentes"));
    assert!(!of(&[Part::Wall(0), Part::Region(2)]).contains("\"teto\""));
    assert!(!of(&[Part::Region(2)]).contains("\"teto\""));
    // o terreno difícil que veio com teto deixa mudá-lo
    let mut odd = d.clone();
    odd.regions[2].ceiling = Some(200);
    assert!(panel_html(&odd, &Chosen::from([Part::Region(2)]), false).contains(&field("2")));
    b.choose(Part::Region(1));
    change(&mut b, "teto", "2,5", false).unwrap();
    assert_eq!((ceiling(&b, 0), ceiling(&b, 1)), (Some(450), Some(250)));

    // o piso que sobe até o teto é erro dele, com a frase própria, e se acerta ali; um cm abaixo serve
    change(&mut b, "forma", "nivel", false).unwrap();
    change(&mut b, "altura", "2,5", false).unwrap();
    let notes = |b: &Board| {
        let found = check(b.editor().drawing());
        let warned = warnings(b.editor().drawing(), found.map.as_ref());
        notes_html(&found.problems, &warned)
    };
    assert!(
        notes(&b).contains("class=\"erro\"><button type=\"button\" data-parte=\"piso-1\">O teto deste piso está na altura dele, ou abaixo.")
    );
    change(&mut b, "altura", "2,49", false).unwrap();
    assert!(notes(&b).contains("já serve"));
}

#[test]
fn the_ceiling_warnings_point_at_the_part() {
    let notes = notes_html(
        &[],
        &[
            Warning::WallOverCeiling(3),
            Warning::ObjectOverCeiling(2),
            Warning::CeilingUnderFloor {
                region: 1,
                floor: 4,
            },
        ],
    );
    // avisar não impede: o mapa segue servindo para o combate
    assert!(notes.contains("já serve para um combate") && !notes.contains("\"erro\""));
    for (part, text) in [
        ("muro-3", "O topo deste muro passa do teto."),
        ("objeto-2", "Este objeto não cabe debaixo do teto."),
        ("piso-1", "O teto deste piso está baixo demais para outro"),
    ] {
        assert!(notes.contains(&format!("data-parte=\"{part}\">{text}")));
    }
}

#[test]
fn the_panel_writes_the_objects() {
    let mut b = board();
    assert!(change(&mut b, "objeto-novo", "piano", false).is_err());
    change(&mut b, "objeto-novo", "barril", false).unwrap();
    assert_eq!(b.tool(), Tool::Object(ObjectKind::Barrel));
    let html = new_object_html(ObjectKind::Barrel);
    assert!(html.contains("value=\"barril\" selected") && html.contains("data-faz=\"girar\""));
    let mut d = b.editor().drawing().clone();
    let p = |x, y| centelha_grid::Point::new(x, y).unwrap();
    objects::put(&mut d, ObjectKind::Table, false, p(700, 650)).unwrap();
    d.objects[0].own_weight = Some(9);
    let opened = Opened {
        name: None,
        drawing: d,
        locked: false,
    };
    let mut b = Board::open(opened, (800.0, 600.0));
    b.choose(Part::Object(0));
    let panel = |b: &Board| panel_html(b.editor().drawing(), b.chosen(), false);
    let html = panel(&b);
    assert!(html.contains("<h3>Mesa</h3>") && html.contains("peso, Absorção ou Vida próprios"));
    for (field, value) in [
        ("largura", "1,8"),
        ("comprimento", "0,9"),
        ("altura", "1,1"),
    ] {
        change(&mut b, field, value, false).unwrap();
        assert!(change(&mut b, field, "dois", false).is_err());
        assert!(change(&mut b, field, "11", false).is_err());
    }
    let now = |b: &Board| b.editor().drawing().objects[0].clone();
    assert_eq!(
        (objects::size(&now(&b)), now(&b).height),
        (Some((180, 90)), 110)
    );
    change(&mut b, "tipo", "estatua", false).unwrap();
    assert_eq!(
        (now(&b).kind, now(&b).own_weight),
        (ObjectKind::Statue, None)
    );
    assert!(change(&mut b, "tipo", "piano", false).is_err());
    assert!(change(&mut b, "espessura", "1", false).is_err());
    assert!(!panel(&b).contains("próprios"));
    // o contorno próprio só não muda de medida
    let mut d = b.editor().drawing().clone();
    d.objects[0].outline.pop();
    let opened = Opened {
        name: None,
        drawing: d,
        locked: false,
    };
    let mut b = Board::open(opened, (800.0, 600.0));
    b.choose(Part::Object(0));
    let html = panel(&b);
    assert!(html.contains("contorno próprio") && !html.contains("data-campo=\"largura\""));
    assert!(change(&mut b, "largura", "1", false).is_err());
    change(&mut b, "altura", "2", false).unwrap();
    // em cima do muro, o aviso escolhe o objeto
    let d = b.editor().drawing();
    let notes = notes_html(&[], &[Warning::ObjectOnWall { object: 0, wall: 0 }]);
    assert!(notes.contains("data-parte=\"objeto-0\"") && d.has(Part::Object(0)));
}

#[test]
fn the_notes_point_at_the_part() {
    let b = board();
    let mut d = b.editor().drawing().clone();
    let notes = |d: &Drawing| {
        let found = check(d);
        notes_html(&found.problems, &warnings(d, found.map.as_ref()))
    };
    assert_eq!(
        notes(&d),
        "<ul><li>Este mapa já serve para um combate.</li></ul>"
    );
    d.walls[0].gaps[0].from = 9999;
    let bad = notes(&d);
    assert!(bad.contains("class=\"erro\"") && bad.contains("data-parte=\"abertura-0-0\""));
    assert!(!bad.contains("já serve"));
    d.walls[0].gaps[0].from = 100;
    d.regions.clear();
    assert!(notes(&d).contains("data-parte=\"muro-3\">Este muro está fora de todo piso."));
    // a porta secreta no meio do muro some; na ponta, o grupo a perceberia
    d.walls[0].gaps[0].part.secret = true;
    assert!(!notes(&d).contains("porta secreta"));
    d.walls[0].gaps[0].from = 0;
    assert!(
        notes(&d).contains("data-parte=\"abertura-0-0\">O grupo perceberia esta porta secreta")
    );
    // muitos erros não enchem a tela
    let one = d.walls[0].clone();
    d.walls.extend(vec![one; 40]);
    let many = notes(&d);
    assert!(many.matches("<li").count() < 25 && many.contains("E mais "));

    for part in [
        Part::Region(3),
        Part::Wall(0),
        Part::Gap(12, 4),
        Part::Edge(1),
        Part::Object(7),
    ] {
        assert_eq!(read_part(&part_key(part)), Some(part));
    }
    for bad in ["", "muro", "muro-x", "abertura-1", "sol-1"] {
        assert_eq!(read_part(bad), None);
    }
}

/// A distância da escala se escreve no quadro, em metros.
#[test]
fn the_distance_sets_the_scale_of_the_image() {
    use centelha_mapas::Guide;
    use centelha_mapas::guide::FileId;
    let id = FileId::read("0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d").unwrap();
    let mut b = board();
    b.set_guide(Guide::new(id, (0, 0), 1000)).unwrap();
    b.take(Tool::ScaleGuide).unwrap();
    (b.view.scale, b.view.x, b.view.y) = (1.0, 0.0, 0.0);
    for x in [0.0, 200.0] {
        b.press((x, 0.0), false, false).unwrap();
    }
    assert!(change(&mut b, "guia-distancia", "dois", false).is_err());
    assert!(change(&mut b, "guia-distancia", "0", false).is_err());
    change(&mut b, "guia-distancia", "3,5", false).unwrap();
    assert_eq!(b.editor().drawing().guide.unwrap().scale(), 1750);
}
