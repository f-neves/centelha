//! O pedido do jogador sobre chão que o grupo não viu: o chão corta a rota e não recusa, e nenhuma resposta conta de longe o que
//! há ali.
#![allow(dead_code)]

mod table;

use centelha_grid::board::view::{Audience, Memory, View, project_with};
use centelha_grid::board::{
    Board, Event, EventKind, Intent, Owner, Refusal, Role, apply, validate, validate_seen, wire,
};
use centelha_grid::clock::{ClockEvent, Mode, OffBeat};
use centelha_grid::door::DoorAction;
use centelha_grid::geometry::Point;
use centelha_grid::map::Map;
use proptest::prelude::*;
use table::{bad, p, piece};

const ME: Owner = Owner::Player(7);
const PLAYER: Role = Role::Player(7);

/// Uma parede em x = 500 com uma porta aberta (muro 1) e uma janela aberta (muro 3), um biombo de cada lado da porta, e o que `more`
/// puser do lado de lá: `regioes`, `beiras` e muros a mais.
fn map(regions: &str, edges: &str, walls: &str) -> Map {
    let text = format!(
        r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{regions}],"beiras":[{edges}],"muros":[
        {{"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true}},
        {{"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"}},
        {{"de":[500,500],"ate":[500,700],"espessura":10,"tapa":true}},
        {{"de":[500,700],"ate":[500,800],"espessura":10,"tipo":"janela","estado":"aberta","secreta":false,"quem_abre":"todos"}},
        {{"de":[500,800],"ate":[500,1000],"espessura":10,"tapa":true}},
        {{"de":[600,330],"ate":[600,570],"espessura":10,"tapa":true}},
        {{"de":[600,650],"ate":[600,850],"espessura":10,"tapa":true}}{walls}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

fn block(z: i32, [x0, y0, x1, y1]: [i32; 4]) -> String {
    format!(
        r#"{{"tipo":"piso","pontos":[[{x0},{y0}],[{x1},{y0}],[{x1},{y1}],[{x0},{y1}]],"altura":{z}}}"#
    )
}

#[derive(Clone)]
struct Eyes {
    map: Map,
    board: Board,
    view: View,
}

impl Eyes {
    fn new(map: Map) -> Self {
        let board = Board::new(&map, Mode::Pgr);
        let view = project_with(&board, &map, Audience::Players, Memory::Floor);
        Self { map, board, view }
    }

    fn act(&mut self, intent: &Intent) -> bool {
        let Ok(events) = validate(&self.board, &self.map, Role::Master, intent) else {
            return false;
        };
        self.take(&events);
        true
    }

    fn take(&mut self, events: &[Event]) {
        for e in events {
            apply(&mut self.board, &self.map, e).unwrap_or_else(|e| bad(&format!("{e}")));
        }
        self.view = project_with(
            &self.board,
            &self.map,
            Audience::Players,
            Memory::View(&self.view),
        );
    }

    fn put(&mut self, id: u32, x: i32, y: i32, owner: Owner) -> bool {
        let body = piece(x, y, owner);
        self.act(&Intent::Place { piece: id, body })
    }

    fn at(&self, id: u32) -> Point {
        self.board.pieces().get(id).map_or(p(0, 0), |q| q.pos)
    }

    /// O pedido do jogador 7, sem aplicar.
    fn ask(&self, intent: &Intent) -> Result<Vec<EventKind>, Refusal> {
        let floor = self.view.floor.as_ref().unwrap_or_else(|| bad("sem chão"));
        let events = validate_seen(&self.board, &self.map, PLAYER, intent, floor)?;
        Ok(events.into_iter().map(|e| e.kind).collect())
    }

    fn go(&self, route: &[(i32, i32)]) -> Result<Vec<EventKind>, Refusal> {
        self.ask(&walk(self.at(1), route))
    }

    /// Todas entram na luta, livres: a peça 1 pode desviar de uma área fora de hora.
    fn fight(&mut self) {
        let rolls = self.board.pieces().iter().map(|(&id, _)| (id, 10, 0));
        let rolls = rolls.collect();
        assert!(self.act(&Intent::Initiative { rolls }));
    }
}

/// O desvio de área pela rota.
fn dodge(from: Point, route: &[(i32, i32)]) -> Intent {
    let Intent::Move {
        piece,
        route,
        expect,
    } = walk(from, route)
    else {
        bad("a rota")
    };
    Intent::OffBeatMove {
        piece,
        route,
        expect,
        area: true,
    }
}

fn through() -> Intent {
    Intent::Door {
        piece: Some(1),
        wall: 3,
        action: DoorAction::Pass,
    }
}

fn walk(from: Point, route: &[(i32, i32)]) -> Intent {
    let route = std::iter::once(from).chain(route.iter().map(|&(x, y)| p(x, y)));
    Intent::Move {
        piece: 1,
        route: route.collect(),
        expect: from,
    }
}

fn stop(kinds: &[EventKind]) -> Option<Point> {
    kinds.iter().find_map(|k| match k {
        EventKind::Moved { path, .. } => path.last().copied(),
        _ => None,
    })
}

/// Os cm que o relógio cobrou.
fn paid(kinds: &[EventKind]) -> Option<i32> {
    kinds.iter().find_map(|k| match k {
        EventKind::Clock(ClockEvent::OffBeat {
            what: OffBeat::AreaDodge { cm },
            ..
        }) => Some(*cm),
        _ => None,
    })
}

/// Quem não olha o chão não lê a vista: a resposta é a do pedido sem ela, com qualquer texto no lugar, na luta ou fora dela. Quem
/// olha segue lendo, e a vista estragada é falha do servidor.
#[test]
fn only_who_asks_the_floor_reads_the_view() {
    const KEY: &str = "00112233445566778899aabbccddeeff";
    let json = |text: &str| -> serde_json::Value {
        serde_json::from_str(text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
    };
    let map = map(&block(-300, [510, 0, 1000, 1000]), "", "");
    let map_json = map.players_text();
    let mut calm = Eyes::new(map);
    assert!(calm.put(1, 450, 450, ME) && calm.put(2, 450, 750, ME));
    let mut fight = calm.clone();
    fight.fight();
    let number = |n: u32| {
        let read = json(&wire::audience_number(KEY, "jogadores", n));
        read["numero"].to_string()
    };
    let one = number(1);
    let asks = |tail: &str| format!(r#"{{"v":1,{tail}}}"#);
    let order = |what: &str| {
        asks(&format!(
            r#""tipo":"ordem","peca":{one},"ordem":{{{what}}}"#
        ))
    };
    let door = |wall: u32, action: &str, who: &str| {
        asks(&format!(
            r#""tipo":"porta","peca":{who},"muro":{wall},"acao":"{action}""#
        ))
    };
    let turn = asks(&format!(r#""tipo":"virar","peca":{one},"direcao":[0,-1]"#));
    let walk = asks(&format!(
        r#""tipo":"mover","peca":{one},"rota":[[450,450],[550,450]],"visto":[450,450]"#
    ));
    let use_it = |what: &str, wall: u32| {
        order(&format!(
            r#""tipo":"usar","muro":{wall},"acao":"{what}","pontos":[],"passo":250"#
        ))
    };
    let cases = [
        (turn, false),
        (door(1, "abrir", &one), false),
        (door(1, "fechar", &one), false),
        (door(3, "passar", &number(2)), true),
        (use_it("fechar", 1), false),
        (use_it("fechar_depressa", 1), false),
        (use_it("passar", 3), true),
        (
            order(r#""tipo":"ir","destino":[550,450],"passo":250,"salto":false"#),
            false,
        ),
        (
            order(r#""tipo":"caminho","pontos":[[550,450]],"passo":250,"salto":false"#),
            false,
        ),
        (walk, true),
        (asks(r#""tipo":"fechar_tick""#), false),
    ];
    let mut accepted = 0;
    for (eyes, when) in [(&calm, "fora da luta"), (&fight, "na luta")] {
        let state = eyes.board.encode();
        let state = state.unwrap_or_else(|e| bad(&format!("{e}")));
        let view = wire::view(&state, &map_json, "jogadores", "chao", KEY);
        let view = json(&view)["vista"].to_string();
        assert!(view.contains(r#""chao":{"#), "{view}");
        let ask = |intent: &str, view: &str| {
            wire::player_intent_seen(&state, &map_json, "jogador:7", intent, KEY, view)
        };
        for (intent, floor) in &cases {
            let plain = wire::player_intent(&state, &map_json, "jogador:7", intent, KEY);
            assert!(
                !plain.contains("json_invalido"),
                "{when}: {intent}: {plain}"
            );
            let broken = ask(intent, "{}");
            if *floor {
                assert!(
                    broken.starts_with(r#"{"recusa":"vista_invalida""#),
                    "{when}: {broken}"
                );
                continue;
            }
            assert_eq!(broken, plain, "{when}: {intent}");
            // e com o chão lido a resposta do motor seria a mesma
            let engine = wire::intent_from_json(&intent.replace(&one, "1"));
            let engine = engine.unwrap_or_else(|e| bad(&format!("{e}: {intent}")));
            let blind = validate(&eyes.board, &eyes.map, PLAYER, &engine);
            let blind = blind.map(|es| es.into_iter().map(|e| e.kind).collect::<Vec<_>>());
            accepted += usize::from(blind.is_ok());
            assert_eq!(eyes.ask(&engine), blind, "{when}: {intent}");
            assert_eq!(ask(intent, "chao"), plain, "{when}: {intent}");
            assert_eq!(ask(intent, &view), plain, "{when}: {intent}");
        }
    }
    assert!(accepted >= 6, "só {accepted} aceitos");
}

/// O fosso, a torre e a beira atrás da parede não recusam: a peça anda e para antes, onde a rota até ali passa.
#[test]
fn the_unseen_floor_stops_the_piece() {
    let far = [700, 0, 1000, 300];
    let rim = r#"{"de":[700,0],"ate":[700,300]}"#;
    let route = [(450, 450), (550, 450), (550, 200), (900, 200)];
    let flat = Eyes::new(map("", "", ""));
    for (regions, edges, reach) in [
        (block(-300, far), "", 600..701),
        (block(300, far), "", 600..701),
        (String::new(), rim, 670..676),
    ] {
        let (mut t, mut flat) = (Eyes::new(map(&regions, edges, "")), flat.clone());
        assert!(t.put(1, 300, 200, ME) && flat.put(1, 300, 200, ME));
        assert_eq!(t.view, flat.view);
        let went = t.go(&route).unwrap_or_else(|e| bad(&format!("{e}")));
        let at = stop(&went).unwrap_or_else(|| bad("não andou"));
        assert!(reach.contains(&at.x()) && at.y() == 200, "{at:?}");
        assert_eq!(
            stop(&flat.go(&route).unwrap_or_default()),
            Some(p(900, 200))
        );
        // sem o chão na vista, a recusa de sempre
        let plain = validate(&t.board, &t.map, PLAYER, &walk(p(300, 200), &route));
        assert!(plain.is_err());
        // a rota cortada passa inteira na conta de sempre
        let cut = walk(
            p(300, 200),
            &[(450, 450), (550, 450), (550, 200), (at.x(), at.y())],
        );
        assert!(validate(&t.board, &t.map, PLAYER, &cut).is_ok());
        // encostada, a recusa é uma só
        let events = validate(&t.board, &t.map, PLAYER, &cut).unwrap_or_default();
        t.take(&events);
        assert_eq!(t.go(&[(900, 200)]), Err(Refusal::NoWay));
    }
}

/// O muro, a porta e a peça à vista recusam como sempre, também depois de um chão que barraria antes.
#[test]
fn what_the_map_shows_still_refuses() {
    let pit = block(-300, [520, 0, 1000, 1000]);
    for regions in ["", pit.as_str()] {
        let mut t = Eyes::new(map(regions, "", ""));
        assert!(t.put(1, 300, 200, ME) && t.put(9, 420, 300, Owner::Master));
        let blocked = |route: &[(i32, i32)]| matches!(t.go(route), Err(Refusal::Blocked { segment }) if segment as usize == route.len() - 1);
        assert!(blocked(&[(700, 200)]));
        assert!(blocked(&[(430, 330)]));
        assert!(blocked(&[(450, 450), (550, 450), (700, 450)]));
    }
}

/// Fora de hora, o relógio cobra o que a peça andou: a lama e a rampa depois da parada não entram, nem o que faltou andar.
#[test]
fn off_beat_pays_for_the_walk() {
    let far = [700, 0, 1000, 300];
    let route = [(450, 450), (550, 450), (550, 200), (900, 200)];
    let pit = block(-300, far);
    let mud = r#",{"tipo":"terreno-dificil","pontos":[[750,0],[1000,0],[1000,300],[750,300]]}"#;
    let bills = [pit.clone(), format!("{pit}{mud}")].map(|regions| {
        let mut t = Eyes::new(map(&regions, "", ""));
        assert!(t.put(1, 300, 200, ME));
        t.fight();
        t.ask(&dodge(p(300, 200), &route))
            .unwrap_or_else(|e| bad(&format!("{e}")))
    });
    assert_eq!(bills[0], bills[1]);
    let mut flat = Eyes::new(map("", "", ""));
    assert!(flat.put(1, 300, 200, ME));
    flat.fight();
    let whole = flat.ask(&dodge(p(300, 200), &route)).unwrap_or_default();
    let (cut, whole) = (paid(&bills[0]), paid(&whole));
    // 291,5 + 100 + 250 e o trecho até a parada, ou até o fim
    assert!(cut.is_some_and(|cm| (770..=800).contains(&cm)), "{cut:?}");
    assert_eq!(whole, Some(992));
}

/// A lama não vista encarece o que a peça andou, mas o pedido que cabia no limite do relógio pelo que o grupo sabia não vira recusa.
#[test]
fn off_beat_never_refuses_by_the_unseen_price() {
    let mud = r#"{"tipo":"terreno-dificil","pontos":[[620,0],[1000,0],[1000,300],[620,300]]}"#;
    let route = [(450, 450), (550, 450), (550, 200), (900, 200)];
    // a peça já deve 988 Ticks dos 1.000, e pede 9,9 m; com a lama são 12,7 m
    let asked = ["", mud].map(|regions| {
        let mut t = Eyes::new(map(regions, "", ""));
        assert!(t.put(1, 300, 200, ME));
        t.fight();
        for legs in [246, 246, 2] {
            let back: Vec<_> = (0..legs)
                .map(|k| (if k % 2 == 0 { 100 } else { 300 }, 200))
                .collect();
            let events = validate(&t.board, &t.map, PLAYER, &dodge(p(300, 200), &back));
            t.take(&events.unwrap_or_else(|e| bad(&format!("{e}"))));
        }
        let plain = validate(&t.board, &t.map, PLAYER, &dodge(p(300, 200), &route));
        (t.ask(&dodge(p(300, 200), &route)), plain.is_ok())
    });
    assert_eq!((asked[0].1, asked[1].1), (true, false), "{asked:?}");
    // com a lama, paga o que o pedido custava pelo que se sabia
    for (asked, _) in &asked {
        assert_eq!(asked.as_ref().ok().and_then(|k| paid(k)), Some(992));
    }
}

/// O enxame e os muros baixos: o que o grupo já mediu e ele não sobe corta a rota, o que ele sobe não atrapalha, e o que
/// ninguém mediu recusa como o de altura cheia, tenha a altura que tiver.
#[test]
fn the_swarm_and_the_low_walls() {
    let wall = |x: i32, more: &str| {
        format!(r#",{{"de":[{x},100],"ate":[{x},300],"espessura":10,"tapa":true{more}}}"#)
    };
    let swarm = |walls: &str| {
        let mut t = Eyes::new(map("", "", walls));
        let mut body = piece(300, 200, ME);
        body.swarm = Some(3);
        assert!(t.act(&Intent::Place { piece: 1, body }));
        t
    };
    // à vista: o que ele sobe
    let t = swarm(&wall(400, r#","base":0,"topo":10"#));
    let went = t.go(&[(450, 200)]).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(stop(&went), Some(p(450, 200)));
    // o que ele não sobe, medido: anda até perto e para
    let mut t = swarm(&wall(400, r#","base":0,"topo":150"#));
    let went = t.go(&[(450, 200)]).unwrap_or_else(|e| bad(&format!("{e}")));
    let at = stop(&went).unwrap_or_else(|| bad("não andou"));
    assert!((340..400).contains(&at.x()), "{at:?}");
    let near = walk(p(300, 200), &[(at.x(), at.y())]);
    let events = validate(&t.board, &t.map, PLAYER, &near).unwrap_or_default();
    t.take(&events);
    assert_eq!(t.go(&[(450, 200)]), Err(Refusal::NoWay));
    // atrás da parede ninguém mediu
    let route = [(450, 450), (550, 450), (550, 200), (900, 200)];
    let asked = [r#","base":0,"topo":10"#, r#","base":0,"topo":150"#, ""]
        .map(|more| swarm(&wall(800, more)).go(&route));
    assert!(
        matches!(asked[2], Err(Refusal::Blocked { .. })),
        "{asked:?}"
    );
    assert_eq!(asked[0], asked[2]);
    assert_eq!(asked[1], asked[2]);
}

/// A janela: na luta, a ordem não diz o que há do outro lado; fora dela, a peça que não pode passar para em frente.
#[test]
fn the_window_does_not_tell_the_other_side() {
    let far = [505, 600, 595, 900];
    for z in [-300, 0, 300] {
        let mut t = Eyes::new(map(&block(z, far), "", ""));
        assert!(t.put(1, 420, 740, ME));
        let went = t.ask(&through()).unwrap_or_else(|e| bad(&format!("{e}")));
        let at = stop(&went).unwrap_or_else(|| bad("não andou"));
        assert_eq!(at.x() > 500, z == 0, "{z}: {at:?}");
        if z != 0 {
            assert_eq!(at, p(469, 740));
            let near = walk(p(420, 740), &[(469, 740)]);
            let events = validate(&t.board, &t.map, PLAYER, &near).unwrap_or_default();
            t.take(&events);
            assert_eq!(t.ask(&through()), Err(Refusal::NoWay));
        }
        let mut t = Eyes::new(map(&block(z, far), "", ""));
        assert!(t.put(1, 420, 740, ME));
        t.fight();
        assert!(t.ask(&through()).is_ok());
    }
}

/// O pedido da peça 1 de passar pela janela, com o chão de lá em `z` e as peças `others`, a de dono `None` escondida. Sem `seen`,
/// a vista é a de quem ainda não olhou chão nenhum. Com quantas peças o grupo vê.
fn at_the_window(
    map: Map,
    me: (i32, i32),
    others: &[(i32, i32, Option<Owner>)],
    seen: bool,
) -> Option<(usize, Result<Vec<EventKind>, Refusal>)> {
    let mut t = Eyes::new(map);
    let blank = t.view.floor.clone();
    if !t.put(1, me.0, me.1, ME) {
        return None;
    }
    for (id, &(x, y, owner)) in (2..).zip(others) {
        if !t.put(id, x, y, owner.unwrap_or(Owner::Master)) {
            return None;
        }
        if owner.is_none()
            && !t.act(&Intent::Hide {
                piece: id,
                mark: false,
            })
        {
            return None;
        }
    }
    if !seen {
        t.view.floor = blank;
    }
    Some((t.view.pieces.len(), t.ask(&through())))
}

fn beyond(z: i32) -> Map {
    map(&block(z, [505, 600, 595, 900]), "", "")
}

const HEIGHTS: [i32; 5] = [0, 49, 50, 51, 119];

/// A peça que o grupo vê no lugar de chegada barra igual, seja qual for a altura do chão de lá que ele não viu. A que ele não vê
/// não muda a resposta. Com o chão já visto, nada mudou: a peça que não sobe para em frente à janela.
#[test]
fn who_stands_beyond_bars_before_the_unseen_floor() {
    let ask = |z, me, others: &[_], seen| {
        at_the_window(beyond(z), me, others, seen)
            .unwrap_or_else(|| bad("não coube"))
            .1
    };
    let front = |z, me, others: &[_], seen| ask(z, me, others, seen).map(|k| stop(&k));
    for (me, segment) in [((420, 740), 1), ((469, 740), 0)] {
        for (owner, says) in [
            (Owner::Master, Refusal::Blocked { segment }),
            (ME, Refusal::OnAlly),
        ] {
            let there = [(531, 740, Some(owner))];
            for z in HEIGHTS {
                assert_eq!(ask(z, me, &there, false), Err(says), "{z}");
                // visto, o alto não chega a olhar quem está lá
                let stays = if segment == 0 {
                    Err(Refusal::NoWay)
                } else {
                    Ok(Some(p(469, 740)))
                };
                let known = if z > 50 { stays } else { Err(says) };
                assert_eq!(front(z, me, &there, true), known, "{z}");
            }
        }
        for z in HEIGHTS {
            let alone = ask(z, me, &[], false);
            assert_eq!(alone, ask(z, me, &[], true), "{z}");
            if z > 50 {
                let hidden = [(531, 740, None)];
                assert_eq!(ask(z, me, &hidden, false), alone, "{z}");
            }
        }
    }
}

/// O peitoril que ninguém mediu também não muda a recusa de quem está do outro lado.
#[test]
fn who_stands_beyond_bars_before_the_unseen_sill() {
    let window = r#""de":[500,700],"ate":[500,800],"espessura":10,"#;
    let there = [(531, 740, Some(Owner::Master))];
    let tall = |base: i32| {
        let text = map("", "", "").players_text();
        assert_eq!(text.matches(window).count(), 1, "{text}");
        let tall = text.replace(window, &format!(r#"{window}"base":{base},"#));
        Map::from_json(&tall).unwrap_or_else(|e| bad(&format!("{e}: {tall}")))
    };
    let ask = |base, seen| {
        at_the_window(tall(base), (420, 740), &there, seen)
            .unwrap_or_else(|| bad("não coube"))
            .1
    };
    let says = Err(Refusal::Blocked { segment: 1 });
    for base in [10, 90, 150, 200] {
        assert_eq!(ask(base, false), says, "{base}");
    }
    assert_eq!(ask(10, true), says);
    let high = ask(200, true).map(|k| stop(&k));
    assert_eq!(high, Ok(Some(p(469, 740))));
    // o chão todo visto, e só a altura do peitoril por medir
    let on = |map| {
        let mut t = Eyes::new(map);
        assert!(t.put(1, 420, 740, ME) && t.put(2, 531, 740, Owner::Master));
        t
    };
    let mut t = on(tall(200));
    t.view.floor = on(map("", "", "")).view.floor;
    let floor = t.view.floor.as_ref().unwrap_or_else(|| bad("sem chão"));
    assert!(
        !floor
            .known()
            .misses(&[p(420, 740), p(469, 740), p(531, 740)])
    );
    assert_eq!(t.ask(&through()), says);
}

proptest! {
    /// Dois chãos que o grupo não viu do outro lado da janela, com uma peça à vista e uma escondida por ali: a peça à vista que
    /// barra num barra no outro, com a mesma recusa, e a escondida só conta para quem de fato passa.
    #[test]
    fn the_unseen_floor_does_not_choose_the_refusal(
        me in (400..470_i32, 700..800_i32),
        foe in (520..600_i32, 700..800_i32),
        ally in any::<bool>(),
        hidden in (520..600_i32, 700..800_i32),
        (low, high) in (-50..51_i32, prop_oneof![1 => -300..-150_i32, 4 => 51..300_i32]),
    ) {
        let there = (foe.0, foe.1, Some(if ally { ME } else { Owner::Master }));
        let ask = |z, others: &[_]| at_the_window(beyond(z), me, others, false);
        let (Some((2, a)), Some((2, b))) = (ask(low, &[there]), ask(high, &[there])) else {
            return Err(TestCaseError::reject("não coube, ou o grupo não a vê nos dois"));
        };
        match (&a, &b) {
            (Err(_), _) => prop_assert_eq!(&a, &b),
            (Ok(k), _) => {
                prop_assert!(stop(k).is_some_and(|at| at.x() > 500));
                prop_assert!(matches!(b, Ok(_) | Err(Refusal::NoWay | Refusal::OnAlly)), "{:?}", b);
            }
        }
        // nem toda descida para: a que se faz andando passa, e aí a escondida barra de verdade
        let across = b.as_ref().is_ok_and(|k| stop(k).is_some_and(|at| at.x() > 500));
        if !across && let Some((_, c)) = ask(high, &[there, (hidden.0, hidden.1, None)])
        {
            prop_assert_eq!(&b, &c);
        }
    }
}

/// O que o grupo não viu num mundo.
#[derive(Debug, Clone)]
struct World {
    blocks: Vec<(i32, [i32; 4])>,
    edges: Vec<[i32; 4]>,
    mud: Vec<[i32; 4]>,
}

impl World {
    /// Só o que cai em células que o grupo, com a peça 1 em `at`, não vê num mapa plano.
    fn out_of_sight(mut self, at: (i32, i32)) -> Self {
        let mut flat = Eyes::new(map("", "", ""));
        flat.put(1, at.0, at.1, ME);
        let floor = flat.view.floor.as_ref().unwrap_or_else(|| bad("sem chão"));
        let cell = |v: i32| usize::try_from(v.max(0) / 25).unwrap_or(0);
        let dark = |&[x0, y0, x1, y1]: &[i32; 4]| {
            let (columns, rows) = (cell(x0 - 1)..=cell(x1 + 1), cell(y0 - 1)..=cell(y1 + 1));
            !rows
                .into_iter()
                .any(|j| columns.clone().any(|i| floor.known().has(i, j)))
        };
        self.blocks.retain(|b| dark(&b.1));
        self.edges.retain(dark);
        self.mud.retain(dark);
        self
    }

    fn map(&self) -> Option<Map> {
        let mut regions: Vec<String> = self.blocks.iter().map(|&(z, r)| block(z, r)).collect();
        regions.extend(self.mud.iter().map(|[x0, y0, x1, y1]| {
            format!(r#"{{"tipo":"terreno-dificil","pontos":[[{x0},{y0}],[{x1},{y0}],[{x1},{y1}],[{x0},{y1}]]}}"#)
        }));
        let edges = self
            .edges
            .iter()
            .map(|[x0, y0, x1, y1]| format!(r#"{{"de":[{x0},{y0}],"ate":[{x1},{y1}]}}"#));
        Some(map(
            &regions.join(","),
            &edges.collect::<Vec<_>>().join(","),
            "",
        ))
    }
}

fn area() -> impl Strategy<Value = [i32; 4]> {
    (505..900i32, 0..900i32, 20..260i32, 20..260i32)
        .prop_map(|(x, y, w, h)| [x, y, (x + w).min(1000), (y + h).min(1000)])
}

fn world() -> impl Strategy<Value = World> {
    let high = prop_oneof![
        Just(-300),
        Just(-90),
        Just(-40),
        Just(30),
        Just(60),
        Just(200)
    ];
    (
        prop::collection::vec((high, area()), 0..4),
        prop::collection::vec(area(), 0..3),
        prop::collection::vec(area(), 0..2),
    )
        .prop_map(|(blocks, edges, mud)| World { blocks, edges, mud })
}

/// Um pedido: a rota, e se é a de sempre (0), a fora de hora (1) ou a janela (2).
fn request() -> impl Strategy<Value = (u8, Vec<(i32, i32)>)> {
    let free = (30..970i32, 30..970i32).prop_map(|q| vec![q]);
    let gate = (510..590i32, 30..970i32, 510..970i32, 30..970i32)
        .prop_map(|(x, y, u, v)| vec![(450, 450), (550, 450), (x.clamp(540, 560), y), (u, v)]);
    prop_oneof![
        1 => (Just(0u8), free),
        4 => (0..2u8, gate),
        1 => Just((2u8, Vec::new())),
    ]
}

fn from() -> impl Strategy<Value = (i32, i32)> {
    prop_oneof![
        3 => (30..460i32, 30..970i32),
        2 => (540..960i32, 30..320i32),
        1 => (400..460i32, 720..780i32),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Dois mundos com a mesma vista, que só diferem no chão não visto: os pedidos repetidos sem sair do lugar têm as mesmas
    /// recusas. Só o encostado (`NoWay`) separa os dois, e aí no outro a peça andou.
    #[test]
    fn a_refused_request_is_no_probe(
        a in world(),
        b in world(),
        at in from(),
        fights in any::<bool>(),
        asks in prop::collection::vec(request(), 1..12),
    ) {
        let (a, b) = (a.out_of_sight(at), b.out_of_sight(at));
        let (Some(a), Some(b)) = (a.map(), b.map()) else { return Ok(()) };
        let (mut a, mut b) = (Eyes::new(a), Eyes::new(b));
        if !(a.put(1, at.0, at.1, ME) && b.put(1, at.0, at.1, ME)) {
            return Ok(());
        }
        if fights {
            a.fight();
            b.fight();
        }
        // o bloco alto que não se vê ainda tapa o que há atrás dele
        if a.view != b.view {
            return Ok(());
        }
        for (kind, route) in &asks {
            let intent = match kind {
                0 => walk(a.at(1), route),
                1 => dodge(a.at(1), route),
                _ => through(),
            };
            let (x, y) = (a.ask(&intent), b.ask(&intent));
            let hard = |r: &Result<Vec<EventKind>, Refusal>| {
                r.as_ref().err().copied().filter(|r| *r != Refusal::NoWay)
            };
            prop_assert_eq!(hard(&x), hard(&y));
            // o caminho dado pela mesa passa na conta de sempre
            for (w, r) in [(&a, &x), (&b, &y)] {
                let Ok(kinds) = r else { continue };
                if *kind != 2
                    && let Some(EventKind::Moved { path, .. }) =
                        kinds.iter().find(|k| matches!(k, EventKind::Moved { .. }))
                {
                    let route: Vec<(i32, i32)> = path.iter().skip(1).map(|q| (q.x(), q.y())).collect();
                    let same = match kind {
                        0 => walk(w.at(1), &route),
                        _ => dodge(w.at(1), &route),
                    };
                    let plain = validate(&w.board, &w.map, PLAYER, &same);
                    let plain = plain.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
                    prop_assert_eq!(plain.as_ref(), Ok(kinds));
                }
            }
        }
    }

    /// O que há depois da parada não muda nada: a mesma `movida`, o mesmo custo e a mesma vista.
    #[test]
    fn what_lies_beyond_the_stop_is_not_told(
        a in world(),
        more in world(),
        at in from(),
        ask in request(),
    ) {
        let (a, more) = (a.out_of_sight(at), more.out_of_sight(at));
        let Some(one) = a.map() else { return Ok(()) };
        let mut one = Eyes::new(one);
        if !one.put(1, at.0, at.1, ME) {
            return Ok(());
        }
        if ask.0 == 1 {
            one.fight();
        }
        let intent = match ask.0 {
            0 => walk(one.at(1), &ask.1),
            1 => dodge(one.at(1), &ask.1),
            _ => through(),
        };
        let Ok(first) = one.ask(&intent) else { return Ok(()) };
        let mut path = vec![one.at(1)];
        for k in &first {
            if let EventKind::Moved { path: walked, .. } = k {
                path.clone_from(walked);
            }
        }
        // longe do caminho andado, e do que parou a peça: a beira do desnível que a barra não muda
        let far = |[x0, y0, x1, y1]: &[i32; 4]| {
            path.windows(2).chain([[path[path.len() - 1]; 2].as_slice()]).all(|w| {
                let (l, r) = (w[0].x().min(w[1].x()) - 60, w[0].x().max(w[1].x()) + 60);
                let (t, b) = (w[0].y().min(w[1].y()) - 60, w[0].y().max(w[1].y()) + 60);
                *x1 < l || *x0 > r || *y1 < t || *y0 > b
            })
        };
        let mut b = a.clone();
        // por baixo dos outros, para a divisa que parou a peça continuar igual
        let extra: Vec<_> = more.blocks.into_iter().filter(|(_, r)| far(r)).collect();
        b.blocks.extend(extra);
        b.edges.extend(more.edges.into_iter().filter(|e| far(e)));
        b.mud.extend(more.mud.into_iter().filter(&far));
        let Some(two) = b.map() else { return Ok(()) };
        let mut two = Eyes::new(two);
        prop_assert!(two.put(1, at.0, at.1, ME));
        if ask.0 == 1 {
            two.fight();
        }
        // o bloco alto que não se vê ainda tapa o que há atrás dele
        if one.view != two.view {
            return Ok(());
        }
        prop_assert_eq!(two.ask(&intent), Ok(first));
    }
}
