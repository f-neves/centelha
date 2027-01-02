//! Do desenho para o mapa do motor, e de volta.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_grid::map::{Map, ObjectKind, OpeningKind};
use centelha_mapas::make::{self, COMBAT_NAME, cut};
use centelha_mapas::{Drawing, DrawnWall, Gap, Part, check, edit, file, objects};
use common::{MAPS, READY, any_drawing, any_guide, any_wall, p, plain, without_problems};
use proptest::prelude::*;

/// A distância de `q` à reta do muro, em cm.
fn off(w: &DrawnWall, q: centelha_grid::Point) -> f64 {
    let (dx, dy) = (f64::from(w.b.x() - w.a.x()), f64::from(w.b.y() - w.a.y()));
    let (px, py) = (f64::from(q.x() - w.a.x()), f64::from(q.y() - w.a.y()));
    (dx * py - dy * px).abs() / w.length()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Os pedaços cobrem o muro de ponta a ponta, sem fresta e sem sobra, com cada abertura no lugar.
    #[test]
    fn the_cut_covers_the_wall(w in any_wall()) {
        let pieces = cut(&w);
        prop_assert_eq!(pieces.first().unwrap().0.wall.a(), w.a);
        prop_assert_eq!(pieces.last().unwrap().0.wall.b(), w.b);
        for pair in pieces.windows(2) {
            prop_assert_eq!(pair[0].0.wall.b(), pair[1].0.wall.a());
        }
        let found: Vec<usize> = pieces.iter().filter_map(|(_, g)| *g).collect();
        prop_assert_eq!(found, (0..w.gaps.len()).collect::<Vec<_>>());
        for (piece, gap) in &pieces {
            // meio centímetro para cada lado, na diagonal
            prop_assert!(off(&w, piece.wall.a()) <= 0.708, "desvio de {}", off(&w, piece.wall.a()));
            prop_assert_eq!(piece.wall.thickness(), w.thickness);
            prop_assert_eq!(piece.opening, gap.map(|g| w.gaps[g].part));
            if let Some(g) = gap {
                let g = &w.gaps[*g];
                let long = f64::from(piece.wall.b().x() - piece.wall.a().x()).hypot(f64::from(piece.wall.b().y() - piece.wall.a().y()));
                prop_assert!((long - f64::from(g.width)).abs() <= 1.5, "largura {} virou {}", g.width, long);
            }
        }
    }

    /// O desenho sem erro abre no motor; aberto de novo, dá o mesmo mapa.
    #[test]
    fn what_passes_opens_and_comes_back(d in any_drawing()) {
        let d = without_problems(d);
        let text = make::combat_text(&d).unwrap();
        let map = Map::from_json(&text).unwrap();
        prop_assert_eq!(map.regions().len(), d.regions.len());
        let back = make::from_map_text(&text).unwrap().1;
        prop_assert_eq!(make::combat_text(&back).unwrap(), text);
    }

    /// Dois desenhos que só diferem na imagem do Mestre dão, byte a byte, o mesmo combate, o mesmo mapa do grupo e os mesmos
    /// arquivos baixados.
    #[test]
    fn the_guide_goes_nowhere(d in any_drawing(), guide in prop::option::of(any_guide())) {
        let d = without_problems(d);
        let other = Drawing { guide, ..d.clone() };
        prop_assert_eq!(make::combat_text(&d).unwrap(), make::combat_text(&other).unwrap());
        prop_assert_eq!(make::download_text(&d, "a"), make::download_text(&other, "a"));
        prop_assert_eq!(file::write(&d, Some("a")), file::write(&other, Some("a")));
        let (one, two) = (check(&d).map.unwrap(), check(&other).map.unwrap());
        prop_assert_eq!(one.players_json(), two.players_json());
        prop_assert_eq!(make::group_view(&two).guide, None);
    }

    /// Dois desenhos que só diferem na fonte e na licença dão o mesmo mapa do combate.
    #[test]
    fn the_combat_says_nothing_of_where_the_map_came_from(d in any_drawing(), source in ".{1,20}", license in ".{1,20}") {
        let d = without_problems(d);
        let other = Drawing { source: Some(source), license: Some(license), ..d.clone() };
        prop_assert_eq!(make::combat_text(&d).unwrap(), make::combat_text(&other).unwrap());
    }
}

#[test]
fn a_map_opens_and_goes_back_the_same() {
    for (name, text) in MAPS {
        let (own, d) = make::from_map_text(text).unwrap();
        let back = Map::from_json(&make::download_text(&d, &own).unwrap()).unwrap();
        let was = Map::from_json(text).unwrap();
        assert_eq!(back.parts(), was.parts(), "{name}");
    }
}

#[test]
fn the_pieces_of_a_wall_are_one_wall_again() {
    // a sala: quatro muros e a mureta, com a porta e as janelas dentro deles
    let (_, d) = make::from_map_text(MAPS[0].1).unwrap();
    assert_eq!(d.walls.len(), 5);
    let gaps: Vec<usize> = d.walls.iter().map(|w| w.gaps.len()).collect();
    assert_eq!(gaps, [1, 0, 1, 1, 0]);
    let door = d.walls[3].gaps[0];
    assert_eq!(
        (door.from, door.width, door.part),
        (250, 100, plain(OpeningKind::Door))
    );
}

#[test]
fn a_wall_one_sees_through_is_one_wall_again() {
    let mut d = Drawing::blank(1400, 1000);
    edit::wall(&mut d, &[p(100, 100), p(900, 700)]).unwrap();
    d.walls[0].hides = false;
    edit::opening(&mut d, 0, OpeningKind::Door, 300).unwrap();
    edit::opening(&mut d, 0, OpeningKind::Window, 600).unwrap();
    let map = Map::from_json(&make::combat_text(&d).unwrap()).unwrap();
    assert_eq!(map.walls().len(), 5);
    assert_eq!(
        make::from_map_text(&map.to_json()).unwrap().1.walls,
        d.walls
    );
}

/// O nome, a fonte e a licença do desenho não aparecem em nada que sai para o combate: nem no texto do servidor, nem no mapa
/// dos jogadores. Tudo o que o jogador recebe do mapa sai desse texto, e ele é o mesmo, byte a byte, com qualquer nome.
#[test]
fn nothing_the_players_get_has_the_name_of_the_drawing() {
    for (case, text) in MAPS {
        let marked = {
            let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
            v["nome"] = "Emboscada do vampiro".into();
            v["fonte"] = "Cripta de Estrada".into();
            v["licenca"] = "Segredo do Mestre".into();
            v.to_string()
        };
        let (name, d) = make::from_map_text(&marked).unwrap();
        assert_eq!(name, "Emboscada do vampiro");
        let combat = make::combat_text(&d).unwrap();
        assert_eq!(
            combat,
            make::combat_text(&make::from_map_text(text).unwrap().1).unwrap(),
            "{case}"
        );
        let map = Map::from_json(&combat).unwrap();
        assert_eq!(map.name(), COMBAT_NAME);
        let players = [
            combat.clone(),
            map.players_json(),
            map.for_players().without_floor().to_json(),
        ];
        for out in players {
            for secret in ["Emboscada", "vampiro", "Cripta", "Segredo"] {
                assert!(!out.contains(secret), "{case}: {secret}");
            }
        }
        // o arquivo que o Mestre baixa traz os três
        let down = make::download_text(&d, &name).unwrap();
        for own in [
            "Emboscada do vampiro",
            "Cripta de Estrada",
            "Segredo do Mestre",
        ] {
            assert!(down.contains(own), "{case}: {own}");
        }
    }
}

#[test]
fn a_drawn_room_is_a_map() {
    let mut d = Drawing::blank(1400, 1000);
    edit::room(&mut d, p(1200, 800), p(500, 200)).unwrap();
    edit::opening(&mut d, 3, OpeningKind::Door, 300).unwrap();
    let map = Map::from_json(&make::combat_text(&d).unwrap()).unwrap();
    assert_eq!(
        (map.walls().len(), map.openings().len(), map.regions().len()),
        (6, 1, 1)
    );
    assert!(check::warnings(&d, check(&d).map.as_ref()).is_empty());
}

/// Só o teto leva o mapa à versão 7. Sem ele, o texto do desenho não fala de teto, e o do combate fica na versão que já tinha.
#[test]
fn only_the_ceiling_changes_the_version() {
    let mut d = Drawing::blank(1400, 1000);
    edit::room(&mut d, p(500, 200), p(1200, 800)).unwrap();
    let version = |d: &Drawing| {
        let text = make::combat_text(d).unwrap();
        let version = Map::from_json(&text).unwrap().version();
        assert_eq!(text.contains("teto"), version == 7);
        assert_eq!(file::write(d, None).contains("teto"), version == 7);
        version
    };
    assert_eq!(version(&d), 7);
    edit::set_ceiling(&mut d, &[Part::Region(0)].into(), None).unwrap();
    assert_eq!(version(&d), 4);
    objects::put(&mut d, ObjectKind::Chair, false, p(700, 500)).unwrap();
    assert_eq!(version(&d), 6);
}

#[test]
fn a_wall_without_length_does_not_disappear() {
    let wall = DrawnWall {
        a: p(5, 5),
        b: p(5, 5),
        thickness: 20,
        base: None,
        top: None,
        hides: true,
        gaps: Vec::new(),
    };
    assert_eq!(cut(&wall).len(), 1);
    // e a abertura até a ponta não deixa um pedaço vazio depois dela
    let gap = |from, width| Gap {
        from,
        width,
        part: plain(OpeningKind::Door),
    };
    let w = DrawnWall {
        b: p(205, 5),
        gaps: vec![gap(0, 100), gap(100, 100)],
        ..wall
    };
    assert_eq!(cut(&w).len(), 2);
}

#[test]
fn the_ready_maps_raise_no_warning() {
    for (name, text) in MAPS.iter().take(READY) {
        let (_, d) = make::from_map_text(text).unwrap();
        assert_eq!(check::warnings(&d, check(&d).map.as_ref()), [], "{name}");
    }
}

/// O editor abre cada mapa pronto com objetos, põe mais um, guarda e volta a ler sem perder nenhum, e sabe a medida de todos. Na
/// Taverna todos têm a de costume.
#[test]
fn the_ready_objects_last_in_the_editor() {
    let furnished = MAPS.iter().take(READY).filter(|m| m.1.contains("objetos"));
    let mut maps = 0;
    for (name, text) in furnished {
        let map = Map::from_json(text).unwrap();
        let (_, mut d) = make::from_map_text(text).unwrap();
        assert!(
            !d.objects.is_empty() && d.objects == map.objects(),
            "{name}"
        );
        for o in &d.objects {
            let ((w, h, height), size) = (objects::usual(o.kind), objects::size(o).unwrap());
            let usual = o.height == height && (size == (w, h) || size == (h, w));
            assert!(usual || *name != "taverna", "{o:?}");
        }
        let count = d.objects.len();
        let added = objects::put(&mut d, ObjectKind::Chair, false, p(60, 60)).unwrap();
        assert_eq!(added, Part::Object(count));
        let opened = file::read(&file::write(&d, None)).unwrap();
        assert!(!opened.locked && opened.drawing == d, "{name}");
        let saved = Map::from_json(&make::combat_text(&opened.drawing).unwrap()).unwrap();
        assert_eq!(saved.objects()[..count], *map.objects(), "{name}");
        assert_eq!((saved.version(), saved.objects().len()), (6, count + 1));
        maps += 1;
    }
    assert_eq!(maps, 6);
}

/// O que o editor mostra como sendo do grupo é o que o servidor manda a ele, e a porta secreta bem posta não muda nada ali: com
/// ela ou com a parede inteira, o grupo recebe o mesmo texto.
#[test]
fn the_group_view_is_the_players_map_and_a_good_secret_changes_nothing() {
    for (name, text) in MAPS {
        let map = Map::from_json(text).unwrap();
        let shown = make::group_view(&map);
        let texts = make::from_map_text(&map.players_json()).unwrap().1;
        assert_eq!(shown, texts, "{name}");
        assert!(shown.objects.is_empty());
    }
    let mut plain = Drawing::blank(1400, 1000);
    edit::room(&mut plain, p(200, 200), p(1000, 800)).unwrap();
    let mut with = plain.clone();
    edit::opening(&mut with, 1, OpeningKind::Door, 300).unwrap();
    with.walls[1].gaps[0].part.secret = true;
    let seen = |d: &Drawing| check(d).map.unwrap().players_json();
    assert_eq!(seen(&with), seen(&plain));
    let warned = |d: &Drawing| check::warnings(d, check(d).map.as_ref());
    assert_eq!(warned(&with), []);
    // em cada ponta da parede, e ao lado de outra porta, ela fica à vista
    for from in [0, 500] {
        with.walls[1].gaps[0].from = from;
        assert_eq!(warned(&with), [check::Warning::SecretShows(1, 0)], "{from}");
    }
    with.walls[1].gaps[0].from = 200;
    edit::opening(&mut with, 1, OpeningKind::Door, 350).unwrap();
    assert_eq!(warned(&with), [check::Warning::SecretShows(1, 0)]);
    // com o mapa por acertar, não há o que dizer dela
    assert_eq!(check::warnings(&with, None), []);
}
