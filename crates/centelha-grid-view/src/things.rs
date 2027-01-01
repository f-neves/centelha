//! Os objetos do mapa no combate, nas duas telas: a mesa, o baú, o barril. Aqui ficam o nome, o desenho que sai do tabuleiro e,
//! só na do Mestre, o que ele faz com cada um.
//!
//! O jogador só tem o que a vista traz: o que o objeto parece, se está tombado e se está danificado. A Absorção, a Vida, o peso e
//! a madeira nunca chegam a esta tela.

use centelha_grid::board::Board;
use centelha_grid::board::objects::{KnownObject, Objects, Standing};
use centelha_grid::known::{CELL_CM, KnownFloor};
use centelha_grid::map::{Map, ObjectKind};

use crate::scene::{Region, Scene, Thing, ThingLook, height_at};

/// O nome do objeto, com a inicial maiúscula.
pub(crate) const fn kind_name(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Chair => "Cadeira",
        ObjectKind::Table => "Mesa",
        ObjectKind::OakTable => "Mesa de carvalho",
        ObjectKind::Crate => "Caixote ou baú",
        ObjectKind::BoundChest => "Baú com ferragens",
        ObjectKind::Barrel => "Barril",
        ObjectKind::Shelf => "Estante",
        ObjectKind::Statue => "Estátua",
    }
}

/// O chão visto mais perto de `at`, a até 6 m, em metros.
fn nearest_floor(at: (f32, f32), regions: &[Region], known: &KnownFloor) -> Option<f32> {
    const REACH: usize = 24;
    let cell = CELL_CM as f32 / 100.0;
    let (i, j) = ((at.0 / cell) as usize, (at.1 / cell) as usize);
    let across = |n: usize| n.saturating_sub(REACH)..=n + REACH;
    let middle = |n: usize| (n as f32 + 0.5) * cell;
    let far = |(i, j): (usize, usize)| (middle(i) - at.0).powi(2) + (middle(j) - at.1).powi(2);
    let (i, j) = across(j)
        .flat_map(|j| across(i).map(move |i| (i, j)))
        .filter(|&(i, j)| known.has(i, j))
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))?;
    Some(height_at(regions, middle(i), middle(j)))
}

/// O chão mais baixo debaixo do objeto e aquele de que se conta a altura dele, como no motor.
///
/// Na tela do jogador o objeto tapa o chão em que está, e o que não se viu não tem altura: vale o que se viu debaixo dele ou, sem
/// nenhum, o que se viu mais perto.
fn floor_under(
    outline: &[(f32, f32)],
    middle: (f32, f32),
    regions: &[Region],
    known: Option<&KnownFloor>,
) -> (f32, f32) {
    let floor = |(x, z): (f32, f32)| {
        let cell = |v: f32| (v * 100.0 / CELL_CM as f32) as usize;
        let seen = known.is_none_or(|k| k.has(cell(x), cell(z)));
        seen.then(|| height_at(regions, x, z))
    };
    let center = floor(middle);
    let under: Vec<f32> = outline.iter().filter_map(|&p| floor(p)).collect();
    let all = || under.iter().copied().chain(center);
    let near = || known.and_then(|k| nearest_floor(middle, regions, k));
    let low = all().reduce(f32::min).or_else(near).unwrap_or(0.0);
    let high = all().reduce(f32::max).unwrap_or(low);
    (low, center.unwrap_or(high))
}

/// Os objetos do tabuleiro para o desenho. `known` é o chão que o grupo viu, na tela do jogador. `remembered` diz quais a tela só lembra.
fn drawn(
    board: &Board,
    map: &Map,
    (regions, known): (&[Region], Option<&KnownFloor>),
    remembered: &dyn Fn(u32) -> bool,
) -> Vec<Thing> {
    let thing = |s: Standing<'_>| {
        let m = |v: i32| v as f32 / 100.0;
        let outline: Vec<(f32, f32)> = s.outline.iter().map(|p| (m(p.x()), m(p.y()))).collect();
        let n = outline.len().max(1) as f32;
        let sum = outline
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
        let (base, middle) = floor_under(&outline, (sum.0 / n, sum.1 / n), regions, known);
        let look = if remembered(s.id) {
            ThingLook::Remembered
        } else if s.is_broken() {
            ThingLook::Rubble
        } else if s.object.kind == ObjectKind::Statue {
            ThingLook::Stone
        } else {
            ThingLook::Wood
        };
        Thing {
            id: s.id,
            // o pé no chão mais baixo e o topo pelo chão do meio, como no motor
            base,
            top: middle + if s.is_broken() { RUBBLE_M } else { m(s.height) },
            legs: !s.is_broken() && s.fallen.is_none() && s.object.open_below(),
            broken: s.is_broken(),
            look,
            outline,
        }
    };
    board.objects().standing(map).map(thing).collect()
}

/// Põe na cena os objetos do tabuleiro: o desenho, o que barra, o que tapa e os escombros. `known` são os da vista do jogador, na
/// ordem do número de cada um; no do Mestre, vazio.
pub(crate) fn furnish(scene: &mut Scene, board: &Board, map: &Map, known: &[KnownObject]) {
    let remembered = |id: u32| {
        let i = usize::try_from(id).ok();
        i.and_then(|i| known.get(i)).is_some_and(|k| k.remembered)
    };
    scene.things = drawn(
        board,
        map,
        (&scene.regions, scene.known.as_ref()),
        &remembered,
    );
    if scene.things.is_empty() {
        return;
    }
    let all = board.objects().furnish(map).into_owned();
    let rubble = all.regions().iter().skip(map.regions().len());
    let rubble = rubble.map(|r| r.points().iter().map(|p| (p.x(), p.y())).collect());
    scene.difficult.extend(rubble);
    let sure = known.iter().any(|k| k.remembered).then(|| {
        let seen: Vec<KnownObject> = known.iter().filter(|k| !k.remembered).cloned().collect();
        Objects::from_known(map, &seen).furnish(map).into_owned()
    });
    if let Some(d) = scene.doors.as_mut() {
        d.furnish(Some(all), sure);
    }
}

/// A altura dos escombros no desenho, em metros.
const RUBBLE_M: f32 = 0.08;

/// O que o título diz do objeto `s`, com o nome `kind` e se a tela só o lembra.
pub(crate) fn title(s: &Standing<'_>, remembered: bool) -> String {
    let mut t = kind_name(s.object.kind).to_owned();
    let hurt = s.hurt.is_some();
    for (on, word) in [
        (s.fallen.is_some() && !s.is_broken(), "no chão"),
        (s.is_broken(), "em pedaços"),
        (hurt && !s.is_broken(), "com estrago"),
        (remembered, "visto antes"),
    ] {
        if on {
            t.push_str(" · ");
            t.push_str(word);
        }
    }
    t
}

/// A linha do golpe da peça `me` no objeto `id`, nas duas telas. Nada no quebrado, nem na estátua, que só o Romper quebra.
pub(crate) fn strike(
    (board, map): (&Board, &Map),
    id: u32,
    me: u32,
    tell: &dyn Fn(&centelha_grid::board::Intent) -> (String, bool),
    prices: bool,
) -> Option<crate::menu::Line> {
    let s = board.objects().standing(map).find(|s| s.id == id)?;
    if s.is_broken() || !s.object.breaks_by_blow() {
        return None;
    }
    let title = format!("Golpear: {}", kind_name(s.object.kind).to_lowercase());
    let what = crate::breach::Struck::Object(s.outline.to_vec());
    Some(crate::breach::strike_line(title, me, what, tell, prices))
}

#[cfg(feature = "mestre")]
mod master {
    use centelha_grid::board::Intent;
    use centelha_grid::board::objects::{Arranged, Kept};
    use centelha_grid::map::Object;
    use centelha_grid::{Dir, Point};

    use super::*;
    use crate::breach::Form;
    use crate::menu::{Does, Line, Menu};

    /// O gesto do Mestre que ainda espera o clique no chão.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Carry {
        /// Levar o objeto até o ponto.
        Move(u32),
        /// Tombar o objeto para o lado do ponto.
        Topple(u32),
    }

    impl Carry {
        /// O que se pede ao Mestre.
        pub fn ask(self) -> &'static str {
            match self {
                Self::Move(_) => "Clique no chão: o objeto vai para lá. Esc desiste.",
                Self::Topple(_) => "Clique no lado para onde ele cai. Esc desiste.",
            }
        }

        /// O que o clique faria com o ponteiro ali.
        pub fn go(self) -> &'static str {
            match self {
                Self::Move(_) => "Clique para pôr o objeto aqui",
                Self::Topple(_) => "Clique para tombar o objeto para cá",
            }
        }
    }

    /// Se o Mestre pode pôr objetos neste combate: o mapa que já os traz, ou o combate que já tem algum. Nos outros a linha não
    /// aparece, porque a mesa poderia recusar.
    pub fn allowed(board: &Board, map: &Map) -> bool {
        map.version() >= 6 || !board.objects().is_empty()
    }

    fn found<'a>(board: &'a Board, map: &'a Map, id: u32) -> Option<Standing<'a>> {
        board.objects().standing(map).find(|s| s.id == id)
    }

    /// Como o objeto está, do jeito que o gesto o diz.
    pub(crate) fn now(board: &Board, map: &Map, id: u32) -> Option<Arranged> {
        let s = found(board, map, id)?;
        let pose = board
            .objects()
            .kept(id)
            .and_then(|k: &Kept| k.pose.as_ref());
        Some(Arranged {
            center: pose.map(|p| p.center).or_else(|| s.object.center())?,
            turn: pose.map_or_else(|| Dir::new(1, 0).ok(), |p| Some(p.turn))?,
            fallen: s.fallen,
            left: s.hurt.map(|h| h.left),
        })
    }

    /// O meio do contorno de agora: o do tombado não é o lugar de onde ele caiu.
    fn middle(s: &Standing<'_>) -> Option<Point> {
        let n = i32::try_from(s.outline.len()).ok().filter(|&n| n > 0)?;
        let sum = s
            .outline
            .iter()
            .fold((0, 0), |a, p| (a.0 + p.x(), a.1 + p.y()));
        Point::new(sum.0 / n, sum.1 / n).ok()
    }

    /// O gesto `carry` com o clique em `at`.
    pub fn carried(board: &Board, map: &Map, carry: Carry, at: Point) -> Option<Intent> {
        let (Carry::Move(id) | Carry::Topple(id)) = carry;
        let from = middle(&found(board, map, id)?)?;
        let is = now(board, map, id)?;
        let to = match carry {
            Carry::Move(_) => Arranged {
                center: Point::new(
                    is.center.x() + at.x() - from.x(),
                    is.center.y() + at.y() - from.y(),
                )
                .ok()?,
                ..is
            },
            Carry::Topple(_) => Arranged {
                fallen: Some(Dir::between(from, at).ok()?),
                ..is
            },
        };
        Some(Intent::ArrangeObject { id, to })
    }

    /// Um oitavo de volta a mais, no giro e no rumo da queda.
    fn eighth(d: Dir) -> Option<Dir> {
        let (x, y) = d.components();
        Dir::new(x.checked_sub(y)?, x.checked_add(y)?).ok()
    }

    /// A largura, o comprimento e a altura de cada um que o Mestre põe, em cm. O barril é um octógono.
    const fn size(kind: ObjectKind) -> (i32, i32, i32) {
        match kind {
            ObjectKind::Chair => (45, 45, 90),
            ObjectKind::Table => (150, 80, 80),
            ObjectKind::OakTable => (200, 90, 80),
            ObjectKind::Crate => (80, 50, 50),
            ObjectKind::BoundChest => (90, 60, 60),
            ObjectKind::Barrel => (60, 60, 90),
            ObjectKind::Shelf => (120, 40, 200),
            ObjectKind::Statue => (80, 80, 200),
        }
    }

    /// Um objeto novo com o meio em `at`.
    pub(crate) fn fresh(kind: ObjectKind, at: Point) -> Option<Object> {
        let (w, l, height) = size(kind);
        let corners: Vec<(i32, i32)> = if kind == ObjectKind::Barrel {
            // o lado do octógono de 60 cm de largura tem perto de 25
            let (far, near) = (w / 2, 12);
            vec![
                (far, -near),
                (far, near),
                (near, far),
                (-near, far),
                (-far, near),
                (-far, -near),
                (-near, -far),
                (near, -far),
            ]
        } else {
            let (x, y) = (w / 2, l / 2);
            vec![(-x, -y), (x, -y), (x, y), (-x, y)]
        };
        let outline = corners
            .into_iter()
            .map(|(x, y)| Point::new(at.x() + x, at.y() + y).ok())
            .collect::<Option<_>>()?;
        Some(Object {
            kind,
            outline,
            height,
            own_weight: None,
            own: None,
        })
    }

    /// "40 kg, Absorção 2, Vida 20".
    fn numbers(o: &Object) -> String {
        let weight = o
            .weight()
            .map(|kg| format!("{kg} kg, "))
            .unwrap_or_default();
        match o.toughness() {
            Some(t) => format!("{weight}Absorção {}, Vida {}", t.absorption, t.life),
            None => format!("{weight}golpe não quebra"),
        }
    }

    /// O segundo menu de "Pôr um objeto…", com o meio dele em `at`. `line` monta a linha com a prévia da mesa.
    pub(crate) fn put_menu(at: Point, line: &dyn Fn(&str, Intent) -> Line) -> Menu {
        let put = |kind| {
            let object = fresh(kind, at)?;
            let price = Some(numbers(&object));
            let line = line(kind_name(kind), Intent::AddObject { object });
            Some(Line { price, ..line })
        };
        Menu {
            title: "Pôr um objeto".to_owned(),
            lines: ObjectKind::ALL.into_iter().filter_map(put).collect(),
        }
    }

    /// O menu do Mestre no objeto `id`: tudo na hora, sem Ticks.
    pub(crate) fn menu(
        (board, map): (&Board, &Map),
        id: u32,
        line: &dyn Fn(&str, Intent) -> Line,
    ) -> Option<Menu> {
        let s = found(board, map, id)?;
        let is = now(board, map, id)?;
        let set = |to| Intent::ArrangeObject { id, to };
        let here = |text, does| Line::here(text, does).by_master();
        let mut lines = vec![here("Mover para…", Does::Carry(Carry::Move(id)))];
        if !s.is_broken() {
            if let Some(turn) = eighth(is.turn) {
                let fallen = is.fallen.and_then(eighth);
                lines.push(line(
                    "Girar um oitavo de volta",
                    set(Arranged { turn, fallen, ..is }),
                ));
            }
            lines.push(if is.fallen.is_some() {
                line("Pôr de pé", set(Arranged { fallen: None, ..is }))
            } else {
                here("Tombar para…", Does::Carry(Carry::Topple(id)))
            });
        }
        if s.hurt.is_some() {
            lines.push(line("Consertar", set(Arranged { left: None, ..is })));
        }
        if let Some(whole) = s
            .hurt
            .map(|h| h.max)
            .or(s.object.toughness().map(|t| t.life))
        {
            if !s.is_broken() {
                lines.push(line(
                    "Quebrar",
                    set(Arranged {
                        left: Some(0),
                        ..is
                    }),
                ));
            }
            let form = Form::object_life(id, is, whole);
            lines.push(here("Mudar a Vida…", Does::Form(form)));
        }
        lines.push(line("Tirar do mapa", Intent::RemoveObject { id }));
        let life = match s.hurt {
            Some(h) => format!(", resta {} de {}", h.left, h.max),
            None => String::new(),
        };
        let title = format!("{}: {}{life}", title(&s, false), numbers(s.object));
        Some(Menu { title, lines })
    }

    /// O objeto quebrado em cima do qual está o ponto: os escombros não tapam o chão, e o clique ali é do chão.
    pub(crate) fn rubble_at(board: &Board, map: &Map, at: Point) -> Option<(u32, &'static str)> {
        let broken = board.objects().standing(map).filter(|s| s.is_broken());
        let spot = (at.x() as f32, at.y() as f32);
        let mut on = broken.filter(|s| {
            let points: Vec<(f32, f32)> = s
                .outline
                .iter()
                .map(|p| (p.x() as f32, p.y() as f32))
                .collect();
            crate::pick::covers(&points, spot)
        });
        on.next().map(|s| (s.id, kind_name(s.object.kind)))
    }
}
#[cfg(feature = "mestre")]
pub use master::{Carry, allowed, carried};
#[cfg(feature = "mestre")]
pub(crate) use master::{menu, now, put_menu, rubble_at};

#[cfg(test)]
#[cfg(all(feature = "mestre", feature = "jogador"))]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::Intent;
    use centelha_grid::clock::Mode;

    use super::*;
    use crate::board::Outcome;
    use crate::math::Vec3;
    use crate::menu::{Does, Menu, Under};
    use crate::mesa::{Table, scene_of};
    use crate::pick::{Hit, ray_thing};

    const MAP: &str = r#"{"version":6,"nome":"T","fonte":"t","licenca":"t","largura":2000,"altura":1000,
        "regioes":[{"tipo":"piso","pontos":[[0,0],[2000,0],[2000,1000],[0,1000]]}],"muros":[],"beiras":[],"objetos":[
        {"tipo":"mesa-de-carvalho","pontos":[[900,300],[1100,300],[1100,700],[900,700]],"altura":80}]}"#;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    fn table() -> Table {
        Table::open(MAP, Mode::Pgr, "[]").unwrap()
    }

    fn act(t: &mut Table, i: &Intent) {
        let events = t.preview(i).unwrap();
        t.take(&events).unwrap();
    }

    fn menu_of(t: &Table, under: Under) -> Menu {
        let (scene, _) = scene_of(t, &[], &mut Default::default());
        let tiles = crate::board::Board::new(&scene);
        t.menu((&tiles, &scene), None, under).unwrap()
    }

    fn texts(m: &Menu) -> Vec<&str> {
        assert!(m.lines.iter().all(|l| l.master));
        let lines = m.lines.iter().map(|l| l.text.as_str());
        std::iter::once(m.title.as_str()).chain(lines).collect()
    }

    fn does(m: Menu, text: &str) -> Does {
        m.lines.into_iter().find(|l| l.text == text).unwrap().does
    }

    fn ask(m: Menu, text: &str) -> Intent {
        match does(m, text) {
            Does::Ask(i) => i,
            other => panic!("{other:?}"),
        }
    }

    fn floor() -> Under<'static> {
        Under::Floor {
            at: p(300, 300),
            stop: None,
            pass: None,
        }
    }

    /// Com uma peça escolhida, o golpe vem primeiro: aceso, que de longe ainda há o projétil, e fora no quebrado. O registro diz a conta.
    #[test]
    fn the_blow_is_the_first_line_of_the_chosen_piece() {
        use centelha_grid::board::Owner;
        let mut t = table();
        let new = crate::mesa::NewPiece {
            at: p(700, 500),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        act(&mut t, &crate::mesa::place_intent(1, &new).unwrap());
        let first = |t: &Table| {
            let (scene, _) = scene_of(t, &[], &mut Default::default());
            let tiles = crate::board::Board::new(&scene);
            let m = t.menu((&tiles, &scene), Some((0, 1)), Under::Thing(0));
            m.unwrap().lines.remove(0)
        };
        assert!(first(&t).refused.is_none(), "de longe, só o projétil");
        let to = p(840, 500);
        act(&mut t, &Intent::Reposition { piece: 1, to });
        let line = first(&t);
        assert_eq!((line.text.as_str(), line.refused), ("Golpear…", None));
        let Does::Form(form) = line.does else {
            panic!("a caixa do golpe")
        };
        assert_eq!(form.title, "Golpear: mesa de carvalho");
        let said = ["14", "0", "3"].map(str::to_owned);
        act(&mut t, &form.intent(&said).unwrap());
        let row = t.rows(t.log()).pop().unwrap();
        assert!(
            row.text.ends_with(
                "golpeou mesa de carvalho com machado, dano 14 mais 3 de bônus: Vida 12 de 25."
            ),
            "{}",
            row.text
        );
        assert!(t.undoes(t.last_valid().unwrap()));
        act(
            &mut t,
            &form.intent(&["99", "0", "0"].map(str::to_owned)).unwrap(),
        );
        assert_eq!(first(&t).text, "Mover para…");
    }

    #[test]
    fn the_master_changes_an_object_from_its_menu() {
        let mut t = table();
        let whole = "Mesa de carvalho: 100 kg, Absorção 4, Vida 25";
        let turn = "Girar um oitavo de volta";
        assert_eq!(
            texts(&menu_of(&t, Under::Thing(0))),
            [
                whole,
                "Mover para…",
                turn,
                "Tombar para…",
                "Quebrar",
                "Mudar a Vida…",
                "Tirar do mapa"
            ]
        );
        // tomba para o x crescente, e o que se move depois é o que se vê, e não o lugar de onde ele caiu
        let fall = carried(t.board(), t.map(), Carry::Topple(0), p(1500, 500)).unwrap();
        act(&mut t, &fall);
        let outline = |t: &Table| {
            let s = t.board().objects().standing(t.map()).next().unwrap();
            s.outline.to_vec()
        };
        assert_eq!(
            outline(&t),
            [p(1100, 300), p(1180, 300), p(1180, 700), p(1100, 700)]
        );
        let go = carried(t.board(), t.map(), Carry::Move(0), p(440, 500)).unwrap();
        act(&mut t, &go);
        assert_eq!(
            outline(&t),
            [p(400, 300), p(480, 300), p(480, 700), p(400, 700)]
        );
        let legs = |t: &Table| scene_of(t, &[], &mut Default::default()).0.things[0].legs;
        assert!(!legs(&t) && legs(&table()));
        // o que está no chão gira com o lado para onde caiu: um oitavo de volta não muda as medidas dele
        let mut turned = t.clone();
        let one = ask(menu_of(&t, Under::Thing(0)), turn);
        act(&mut turned, &one);
        let s = turned.board().objects().standing(turned.map()).next();
        let s = s.unwrap();
        assert_eq!((s.height, s.outline.len()), (200, 4));
        assert_eq!(s.fallen.unwrap().components(), (1, 1));
        let m = menu_of(&t, Under::Thing(0));
        assert_eq!(
            m.title,
            "Mesa de carvalho · no chão: 100 kg, Absorção 4, Vida 25"
        );
        act(&mut t, &ask(m, "Pôr de pé"));
        // oito oitavos dão a volta inteira
        let before = outline(&t);
        for _ in 0..8 {
            let turned = ask(menu_of(&t, Under::Thing(0)), turn);
            act(&mut t, &turned);
        }
        assert_eq!(outline(&t), before);
        let Does::Form(form) = does(menu_of(&t, Under::Thing(0)), "Mudar a Vida…") else {
            panic!();
        };
        assert!(!form.of_the_piece());
        assert!(form.intent(&["26".to_owned()]).is_err());
        act(&mut t, &form.intent(&["9".to_owned()]).unwrap());
        assert_eq!(outline(&t), before);
        let m = menu_of(&t, Under::Thing(0));
        assert!(
            m.title.contains("com estrago") && m.title.ends_with("resta 9 de 25"),
            "{}",
            m.title
        );
        // a caixa que já estava aberta não desfaz o que mudou
        let mut old = form;
        assert!(old.renew(t.board(), t.map()).is_some());
        assert!(old.renew(t.board(), t.map()).is_none());
        act(&mut t, &ask(m, "Consertar"));
        let away = ask(menu_of(&t, Under::Thing(0)), "Tirar do mapa");
        act(&mut t, &away);
        assert!(t.menu_none(Under::Thing(0)));
        assert_eq!(
            old.renew(t.board(), t.map()).as_deref(),
            Some("O objeto já não está no mapa.")
        );
    }

    impl Table {
        fn menu_none(&self, under: Under) -> bool {
            let (scene, _) = scene_of(self, &[], &mut Default::default());
            let tiles = crate::board::Board::new(&scene);
            self.menu((&tiles, &scene), None, under).is_none()
        }
    }

    /// Todos os tipos cabem no motor como a tela os põe, com os números da regra, e o que se põe aparece na cena.
    #[test]
    fn every_kind_can_be_put_on_the_floor() {
        let t = table();
        let Does::Menu(put) = does(menu_of(&t, floor()), "Pôr um objeto…") else {
            panic!();
        };
        assert_eq!(put.lines.len(), ObjectKind::ALL.len());
        for l in put.lines {
            assert_eq!(l.refused, None, "{}", l.text);
            let Does::Ask(i) = l.does else { panic!() };
            let mut t = table();
            act(&mut t, &i);
            let (scene, _) = scene_of(&t, &[], &mut Default::default());
            assert_eq!(scene.things.len(), 2);
            assert_eq!(scene.near((300, 300)), Some(Hit::Thing(1)), "{}", l.text);
        }
    }

    /// No combate sem objeto nenhum, sobre um mapa que não os traz, nada aparece.
    #[test]
    fn a_combat_without_objects_offers_none() {
        let map = MAP.replace("\"version\":6", "\"version\":4");
        let bare = map.split(",\"objetos\"").next().unwrap();
        let map = format!("{bare}}}");
        let t = Table::open(&map, Mode::Pgr, "[]").unwrap();
        assert!(!allowed(t.board(), t.map()));
        assert!(t.menu_none(floor()));
    }

    /// Em pedaços, o objeto é chão: o clique passa, o caminho cobra em dobro, e o Mestre o acha pelo menu do chão.
    #[test]
    fn the_rubble_is_floor() {
        let mut t = table();
        let hit = |t: &Table| {
            let (scene, _) = scene_of(t, &[], &mut Default::default());
            (scene.near((1000, 500)), scene.difficult.len())
        };
        assert_eq!(hit(&t), (Some(Hit::Thing(0)), 0));
        let broken = ask(menu_of(&t, Under::Thing(0)), "Quebrar");
        act(&mut t, &broken);
        assert_eq!(hit(&t), (None, 1));
        let there = Under::Floor {
            at: p(1000, 500),
            stop: None,
            pass: None,
        };
        let Does::Menu(m) = does(menu_of(&t, there), "Escombros: mesa de carvalho…") else {
            panic!();
        };
        assert_eq!(
            texts(&m)[1..],
            ["Mover para…", "Consertar", "Mudar a Vida…", "Tirar do mapa"]
        );
        assert!(matches!(
            does(menu_of(&t, floor()), "Pôr um objeto…"),
            Does::Menu(_)
        ));
    }

    #[test]
    fn the_ray_stops_at_the_object_it_sees() {
        let (scene, _) = scene_of(&table(), &[], &mut Default::default());
        let ray = |x: f32, y: f32, dz: f32| crate::camera::Ray {
            origin: Vec3::new(x, y, 0.0),
            dir: Vec3::new(0.0, 0.0, dz),
        };
        let mut table = scene.things[0].clone();
        let at = |t: &Thing, r| ray_thing(&r, t);
        assert!(at(&table, ray(10.0, 0.5, 1.0)).is_some_and(|t| (t - 3.0).abs() < 1e-4));
        assert_eq!(at(&table, ray(10.0, 0.9, 1.0)), None);
        assert_eq!(at(&table, ray(8.9, 0.5, 1.0)), None);
        assert_eq!(at(&table, ray(10.0, 0.5, -1.0)), None);
        // a volta do contorno não importa
        table.outline.reverse();
        assert!(at(&table, ray(10.0, 0.5, 1.0)).is_some_and(|t| (t - 3.0).abs() < 1e-4));
        assert!(crate::pick::covers(&table.outline, (10.0, 5.0)));
        assert!(!crate::pick::covers(&table.outline, (8.0, 5.0)));
        // os vértices são triângulos inteiros
        let (bytes, n) = crate::mesh::walls(&scene);
        assert_eq!((bytes.len() / 16, n % 3), (n as usize, 0));
    }

    /// O lembrado se contorna; onde não há volta, o caminho vai por cima do lugar dele, porque ele pode já não estar.
    #[test]
    fn the_remembered_object_is_walked_around_and_never_refuses() {
        use crate::mesa::tests::{log_through, map};
        use centelha_grid::board::Owner;
        use centelha_grid::board::view::{Audience, project};
        let mut t = table();
        let other = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let body = centelha_grid::board::Piece {
            pos: p(300, 500),
            radius: 50,
            owner: Owner::Player(7),
            ..*other.board().pieces().iter().next().unwrap().1
        };
        let piece = Intent::Place { piece: 1, body };
        act(&mut t, &piece);
        // o mapa do jogador não traz objeto nenhum
        let (players, _) = t.board().doors().players_map(t.map());
        assert!(players.objects().is_empty());
        let route = |goal: Point, remembered: bool| {
            let known: Vec<KnownObject> = {
                let mut v = project(t.board(), t.map(), Audience::Players, None).objects;
                assert_eq!(v.len(), 1);
                v[0].remembered = remembered;
                v
            };
            let (mut scene, _) = scene_of(&t, &[], &mut Default::default());
            scene.doors = Some(crate::doors::Doors::new(&players));
            let board = {
                let mut b = t.board().clone();
                *b.objects_mut() = Objects::from_known(&players, &known);
                b
            };
            furnish(&mut scene, &board, &players, &known);
            let r = crate::board::Board::new(&scene).route_on(&scene, 0, &[], goal, true);
            r.unwrap()
        };
        for remembered in [false, true] {
            let r = route(p(1700, 500), remembered);
            assert!(matches!(r.outcome, Outcome::Ok | Outcome::Over));
            assert!(r.points.len() > 2, "{:?}", r.points);
        }
        assert!(!route(p(1000, 500), false).confirmable());
        let over = route(p(1000, 500), true);
        assert!(over.confirmable());
        assert_eq!(over.points, [p(300, 500), p(1000, 500)]);
    }
}
