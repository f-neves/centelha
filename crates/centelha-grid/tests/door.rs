//! A porta em jogo (CB12): abrir, fechar e revelar, com a porta secreta aberta à vista ("Porta secreta aberta à
//! vista (19/12/2026)", na DECISOES), o `quem_abre`, o mapa dos jogadores sem vazar as outras secretas e o hash.

use centelha_grid::compiled::{Audience, Compiled};
use centelha_grid::door::{DoorAction, DoorActor, DoorRefusal, Doors, sees_opening};
use centelha_grid::hash::Canonical;
use centelha_grid::map::{DoorState, Map, MapError};
use centelha_grid::sight::Viewer;
use centelha_grid::stance::Stance;
use centelha_grid::{GridError, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn map_of(walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// As paredes de baixo (y = 800) e de cima (y = 100) da sala, iguais em todos os mapas.
const REST: &str = r#"{"de": [100, 100], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "aberta",
    "secreta": false, "quem_abre": "todos"},
    {"de": [300, 100], "ate": [400, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": false, "quem_abre": "mestre"},
    {"de": [600, 100], "ate": [700, 100], "espessura": 10, "tipo": "janela", "estado": "fechada",
    "secreta": false, "quem_abre": "todos"}"#;

/// A parede do meio (y = 500), com a porta secreta 1 de 400 a 600 (do Mestre); a de baixo (y = 800), com a porta
/// secreta 4 de 450 a 550; e, em y = 100, a porta 6 (aberta, de todos), a porta 7 (fechada, do Mestre) e a
/// janela 8.
fn room() -> Map {
    map_of(&format!(
        r#"{{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}},
        {{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"}},
        {{"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}},
        {{"de": [0, 800], "ate": [450, 800], "espessura": 20, "tapa": true}},
        {{"de": [450, 800], "ate": [550, 800], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"}},
        {{"de": [550, 800], "ate": [1000, 800], "espessura": 20, "tapa": true}},
        {REST}"#
    ))
}

/// A mesma sala com a porta 1 já sem `secreta` (como fica depois de revelada) e a porta 4 secreta.
fn room_one_shown() -> Map {
    room().reveal(1)
}

/// A sala que o jogador deve receber depois de revelada a 1: a porta 1 comum e a parede de baixo inteira.
fn room_players_after() -> Map {
    map_of(&format!(
        r#"{{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}},
        {{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "mestre"}},
        {{"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}},
        {{"de": [0, 800], "ate": [1000, 800], "espessura": 20, "tapa": true}},
        {REST}"#
    ))
}

fn player(x: i32, y: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    }
}

/// Entre a parede do meio e a de baixo: vê a porta 1.
fn near() -> Viewer {
    player(500, 650)
}

/// Atrás da parede de baixo: não vê a porta 1.
fn far() -> Viewer {
    player(500, 920)
}

fn hash(d: &Doors) -> u64 {
    let mut c = Canonical::new();
    d.write(&mut c);
    c.hash()
}

/// Aberta pelo Mestre ou por um NPC enquanto uma peça de jogador vê o trecho, a secreta fica revelada e vira
/// porta comum no mapa dos jogadores, sem mostrar a outra secreta (a parede de baixo chega inteira, e a origem do
/// compilado dos jogadores é a da sala com a parede inteira: o canário segue valendo).
#[test]
fn opening_in_view_reveals() {
    for actor in [DoorActor::Master, DoorActor::Npc] {
        let m = room();
        let mut d = Doors::new(&m);
        assert_eq!(
            d.apply(&m, actor, DoorAction::Open, 1, &[far(), near()]),
            Ok(true),
            "{actor:?}"
        );
        let now = d.get(1).unwrap_or_else(|| bad("porta 1"));
        assert_eq!((now.state, now.revealed), (DoorState::Open, true));
        let (players, origin) = d.players_map(&m);
        assert_eq!(players.players_json(), room_players_after().players_json());
        assert_eq!(players.to_json(), room_players_after().to_json());
        assert_eq!(
            Compiled::origin_of(&players, Audience::Players),
            Compiled::origin_of(&room_players_after(), Audience::Players)
        );
        assert_eq!(
            Compiled::origin_of(&room_one_shown(), Audience::Players),
            Compiled::origin_of(&room_players_after(), Audience::Players)
        );
        assert_eq!(origin.get(3), Some(&vec![3, 4, 5]));
        assert!(players.openings().iter().all(|o| !o.secret()));
        assert!(players.openings().iter().any(|o| o.wall() == 1));
    }
}

/// Aberta longe da vista (ou sem nenhuma peça de jogador), continua secreta: o mapa dos jogadores é o de antes.
/// Fechar também não revela.
#[test]
fn opening_out_of_view_keeps_it_secret() {
    let m = room();
    for watchers in [vec![far()], Vec::new()] {
        let mut d = Doors::new(&m);
        assert_eq!(
            d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &watchers),
            Ok(false)
        );
        let now = d.get(1).unwrap_or_else(|| bad("porta 1"));
        assert_eq!((now.state, now.revealed), (DoorState::Open, false));
        assert_eq!(d.players_map(&m), m.for_players_with_origin());
        // fechar à vista não revela
        assert_eq!(
            d.apply(&m, DoorActor::Npc, DoorAction::Close, 1, &[near()]),
            Ok(false)
        );
        assert_eq!(d.get(1).map(|n| n.revealed), Some(false));
        assert_eq!(d.players_map(&m), m.for_players_with_origin());
    }
}

/// Fechar depois de revelada continua porta comum para os jogadores; o Mestre também revela sem abrir. Só o
/// Mestre revela, só a secreta, e uma vez.
#[test]
fn closing_after_the_reveal_keeps_the_door() {
    let m = room();
    let mut d = Doors::new(&m);
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &[near()]),
        Ok(true)
    );
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Close, 1, &[]),
        Ok(false)
    );
    let now = d.get(1).unwrap_or_else(|| bad("porta 1"));
    assert_eq!((now.state, now.revealed), (DoorState::Closed, true));
    assert_eq!(
        d.players_map(&m).0.players_json(),
        room_players_after().players_json()
    );

    assert_eq!(
        d.apply(&m, DoorActor::Npc, DoorAction::Reveal, 4, &[]),
        Err(DoorRefusal::MasterReveals)
    );
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Reveal, 4, &[]),
        Ok(true)
    );
    assert_eq!(
        d.get(4).map(|n| (n.state, n.revealed)),
        Some((DoorState::Closed, true))
    );
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Reveal, 4, &[]),
        Err(DoorRefusal::AlreadyRevealed)
    );
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Reveal, 6, &[]),
        Err(DoorRefusal::NotSecret)
    );
    assert_eq!(
        d.apply(&m, DoorActor::Player, DoorAction::Reveal, 6, &[]),
        Err(DoorRefusal::MasterReveals)
    );
    assert!(d.players_map(&m).0.openings().iter().any(|o| o.wall() == 4));
}

/// O `quem_abre`: o jogador só mexe na abertura de todos, e não conhece a secreta não revelada; o Mestre e o NPC
/// mexem em todas. A recusa não muda nada.
#[test]
fn who_opens() {
    let m = room();
    let mut d = Doors::new(&m);
    let before = d.clone();
    let refused = [
        (
            DoorActor::Player,
            DoorAction::Open,
            7,
            DoorRefusal::MasterOpens,
        ),
        (
            DoorActor::Player,
            DoorAction::Close,
            7,
            DoorRefusal::MasterOpens,
        ),
        (
            DoorActor::Player,
            DoorAction::Open,
            1,
            DoorRefusal::NotAnOpening,
        ),
        (
            DoorActor::Player,
            DoorAction::Open,
            4,
            DoorRefusal::NotAnOpening,
        ),
        (
            DoorActor::Player,
            DoorAction::Open,
            6,
            DoorRefusal::AlreadyOpen,
        ),
        (
            DoorActor::Master,
            DoorAction::Close,
            7,
            DoorRefusal::AlreadyClosed,
        ),
        (
            DoorActor::Master,
            DoorAction::Open,
            0,
            DoorRefusal::NotAnOpening,
        ),
        (
            DoorActor::Master,
            DoorAction::Open,
            99,
            DoorRefusal::NotAnOpening,
        ),
        (
            DoorActor::Player,
            DoorAction::Open,
            0,
            DoorRefusal::NotAnOpening,
        ),
    ];
    for (actor, action, wall, why) in refused {
        assert_eq!(
            d.apply(&m, actor, action, wall, &[near()]),
            Err(why),
            "{actor:?} {action:?} {wall}"
        );
        assert_eq!(d, before);
    }
    // a recusa ao jogador na secreta não revelada é a do muro comum, inteira: a variante, o Debug e a frase
    for action in [DoorAction::Open, DoorAction::Close, DoorAction::Reveal] {
        let wall = d.apply(&m, DoorActor::Player, action, 0, &[near()]);
        for secret in [1, 4] {
            let got = d.apply(&m, DoorActor::Player, action, secret, &[near()]);
            assert_eq!(got, wall, "{action:?} {secret}");
            assert_eq!(format!("{got:?}"), format!("{wall:?}"));
            assert_eq!(
                got.err().map(DoorRefusal::text),
                wall.err().map(DoorRefusal::text)
            );
        }
        assert_eq!(d, before);
    }
    assert_eq!(DoorRefusal::MasterOpens.text(), "só o Mestre abre esta");
    let taken = [
        (DoorActor::Player, DoorAction::Close, 6),
        (DoorActor::Player, DoorAction::Open, 6),
        (DoorActor::Player, DoorAction::Open, 8),
        (DoorActor::Player, DoorAction::Close, 8),
        (DoorActor::Npc, DoorAction::Open, 7),
        (DoorActor::Master, DoorAction::Close, 7),
        // a secreta 4 é de todos: revelada, o jogador abre
        (DoorActor::Master, DoorAction::Reveal, 4),
        (DoorActor::Player, DoorAction::Open, 4),
    ];
    for (actor, action, wall) in taken {
        assert!(
            d.apply(&m, actor, action, wall, &[]).is_ok(),
            "{actor:?} {action:?} {wall}"
        );
    }
    // revelada, a 1 continua do Mestre
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Reveal, 1, &[]),
        Ok(true)
    );
    assert_eq!(
        d.apply(&m, DoorActor::Player, DoorAction::Open, 1, &[]),
        Err(DoorRefusal::MasterOpens)
    );
}

/// O hash leva o estado e a revelação de cada abertura; os estados vão ao caminho e à visão.
#[test]
fn the_hash_and_the_states() {
    let m = room();
    let mut d = Doors::new(&m);
    let walls: Vec<usize> = d.all().iter().map(|n| n.wall).collect();
    assert_eq!(walls, [1, 4, 6, 7, 8]);
    let first = hash(&d);
    let mut seen = vec![first];
    let steps = [
        (DoorAction::Open, 1, vec![]),
        (DoorAction::Close, 6, vec![]),
        (DoorAction::Close, 1, vec![]),
        (DoorAction::Open, 1, vec![near()]),
        (DoorAction::Reveal, 4, vec![]),
    ];
    for (action, wall, watchers) in steps {
        assert!(
            d.apply(&m, DoorActor::Master, action, wall, &watchers)
                .is_ok()
        );
        let h = hash(&d);
        assert!(!seen.contains(&h), "{action:?} {wall}");
        seen.push(h);
    }
    let mut c = Canonical::new();
    c.u32(5);
    for (wall, state, revealed) in [(1, 0, 1), (4, 1, 1), (6, 1, 0), (7, 1, 0), (8, 1, 0)] {
        c.u32(wall).u8(state).u8(revealed);
    }
    assert_eq!(hash(&d), c.hash());
    assert_eq!(
        d.states(),
        [
            (1, DoorState::Open),
            (4, DoorState::Closed),
            (6, DoorState::Closed),
            (7, DoorState::Closed),
            (8, DoorState::Closed)
        ]
    );
    // a secreta 1 aberta deixa ver através da parede do meio
    assert!(m.sight_with(&d.states()).clear(p(500, 300), p(500, 700)));
    assert!(!m.sight().clear(p(500, 300), p(500, 700)));
}

/// Ver o trecho: a própria porta não tapa, os outros muros e as outras portas fechadas tapam, de qualquer lado; a
/// mureta baixa não tapa quem olha por cima; e a outra porta aberta deixa ver.
#[test]
fn seeing_the_door() {
    let m = room();
    let closed: Vec<(usize, DoorState)> = Doors::new(&m).states();
    assert!(sees_opening(&m, &closed, &[near()], 1));
    assert!(sees_opening(&m, &closed, &[player(500, 300)], 1));
    assert!(sees_opening(&m, &closed, &[player(100, 300)], 1));
    assert!(!sees_opening(&m, &closed, &[far()], 1));
    assert!(!sees_opening(&m, &closed, &[], 1));
    assert!(!sees_opening(&m, &closed, &[near()], 99));
    // com a secreta 4 aberta, quem está atrás da parede de baixo vê a 1 pelo vão
    let mut open4 = closed.clone();
    open4.push((4, DoorState::Open));
    assert!(sees_opening(&m, &open4, &[far()], 1));
    // de lado, rente à parede, a quina do vizinho tapa
    assert!(!sees_opening(&m, &closed, &[player(0, 530)], 1));

    // a mureta de 1 m na frente da porta: quem tem 1,70 m vê por cima; quem tem 50 cm não, porque na porta de
    // altura cheia o ponto mais alto olhado é o da altura do olho
    let low = map_of(
        r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"},
        {"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true},
        {"de": [0, 600], "ate": [1000, 600], "espessura": 20, "tapa": true, "topo": 100}"#,
    );
    let states = Doors::new(&low).states();
    assert!(sees_opening(&low, &states, &[player(500, 700)], 1));
    let small = Viewer {
        height: 50,
        ..player(500, 700)
    };
    assert!(!sees_opening(&low, &states, &[small], 1));
}

/// As três alturas de cada ponto do trecho contam: atrás de uma viga com base a 1 m, quem tem 1,70 m vê a porta só
/// pelo pé dela; com uma mureta de 1 m e uma viga a 2,5 m, vê a porta de 3 m só pela altura do olho.
#[test]
fn each_height_of_the_door_counts() {
    let door = |top: &str| {
        format!(
            r#"{{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}},
            {{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "mestre"{top}}},
            {{"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}}"#
        )
    };
    let beam = map_of(&format!(
        r#"{},
        {{"de": [0, 600], "ate": [1000, 600], "espessura": 20, "tapa": true, "base": 100}}"#,
        door("")
    ));
    let states = Doors::new(&beam).states();
    assert!(sees_opening(&beam, &states, &[player(500, 700)], 1));
    let both = map_of(&format!(
        r#"{},
        {{"de": [0, 600], "ate": [1000, 600], "espessura": 20, "tapa": true, "topo": 100}},
        {{"de": [0, 550], "ate": [1000, 550], "espessura": 20, "tapa": true, "base": 250}}"#,
        door(r#", "topo": 300"#)
    ));
    let states = Doors::new(&both).states();
    assert!(sees_opening(&both, &states, &[player(500, 700)], 1));
}

/// Abrir de novo a porta já revelada não revela outra vez e não a esconde, à vista ou longe; abrir a porta que não
/// é secreta à vista não revela nada.
#[test]
fn opening_again_keeps_the_reveal() {
    let m = room();
    let mut d = Doors::new(&m);
    assert_eq!(
        d.apply(
            &m,
            DoorActor::Master,
            DoorAction::Open,
            7,
            &[player(350, 300)]
        ),
        Ok(false)
    );
    assert_eq!(d.get(7).map(|n| n.revealed), Some(false));
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &[near()]),
        Ok(true)
    );
    for watchers in [vec![near()], vec![far()]] {
        assert_eq!(
            d.apply(&m, DoorActor::Master, DoorAction::Close, 1, &watchers),
            Ok(false)
        );
        assert_eq!(
            d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &watchers),
            Ok(false)
        );
        assert_eq!(d.get(1).map(|n| n.revealed), Some(true));
    }
    assert_eq!(
        d.apply(&m, DoorActor::Player, DoorAction::Reveal, 7, &[]),
        Err(DoorRefusal::MasterReveals)
    );
}

/// A vista é a do estado de antes da abertura, com as outras portas como estão na partida. A secreta 4 aberta longe da
/// vista, sem se revelar, conta como o muro que é para o grupo: quem está atrás da parede de baixo só vê a 1 pelo vão, e
/// a revela, depois de conhecer a 4.
#[test]
fn the_view_uses_the_doors_as_they_are() {
    let m = room();
    let mut d = Doors::new(&m);
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Open, 4, &[]),
        Ok(false)
    );
    let mut known = d.clone();
    let open = |d: &mut Doors| d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &[far()]);
    assert_eq!(open(&mut d), Ok(false));
    assert_eq!(d.get(4).map(|n| n.revealed), Some(false));
    let reveal = known.apply(&m, DoorActor::Master, DoorAction::Reveal, 4, &[]);
    assert_eq!(reveal, Ok(true));
    assert_eq!(open(&mut known), Ok(true));
}

/// As bordas do eixo: quem vê só o ponto de 1/8 (ou só o de 7/8) do trecho, por uma fresta, revela; quem vê só a
/// ponta exata do trecho, numa porta sem parede daquele lado, não revela, porque as pontas ficam de fora.
#[test]
fn the_ends_of_the_axis() {
    let wall_with_door = r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"},
        {"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}"#;
    // a fresta de 410 a 440 deixa ver só o (425, 500); a de 560 a 590, só o (575, 500)
    for (left, right, x) in [(405, 445, 425), (555, 595, 575)] {
        let m = map_of(&format!(
            r#"{wall_with_door},
            {{"de": [0, 600], "ate": [{left}, 600], "espessura": 10, "tapa": true}},
            {{"de": [{right}, 600], "ate": [1000, 600], "espessura": 10, "tapa": true}}"#
        ));
        let mut d = Doors::new(&m);
        assert_eq!(
            d.apply(
                &m,
                DoorActor::Master,
                DoorAction::Open,
                1,
                &[player(x, 900)]
            ),
            Ok(true),
            "{x}"
        );
    }
    // a porta sem parede à esquerda, e a fresta de 390 a 410 que deixa ver só a ponta (400, 500)
    let m = map_of(
        r#"{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"},
        {"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true},
        {"de": [0, 600], "ate": [385, 600], "espessura": 10, "tapa": true},
        {"de": [415, 600], "ate": [1000, 600], "espessura": 10, "tapa": true}"#,
    );
    let mut d = Doors::new(&m);
    assert_eq!(
        d.apply(
            &m,
            DoorActor::Master,
            DoorAction::Open,
            0,
            &[player(400, 900)]
        ),
        Ok(false)
    );
    // a mesma porta, vista de frente pelo meio, revela: a fresta é que tapava
    let mut d = Doors::new(&m);
    assert_eq!(
        d.apply(
            &m,
            DoorActor::Master,
            DoorAction::Open,
            0,
            &[player(500, 550)]
        ),
        Ok(true)
    );
}

/// A janela não é secreta: o mapa recusa a janela secreta, e por isso só a porta secreta se revela (leitura).
#[test]
fn there_is_no_secret_window() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000,
        "altura": 1000, "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "janela", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"}], "beiras": []}"#;
    assert!(matches!(
        Map::from_json(text),
        Err(GridError::Map(MapError::SecretOpening))
    ));
}

/// Os estados que o jogador conhece, nos índices do mapa dele: a secreta escondida, aberta ou fechada, dá o
/// mesmo que a parede inteira (o canário); revelada, ela entra com o estado dela.
#[test]
fn the_players_states() {
    let m = room();
    let mut d = Doors::new(&m);
    // o mapa com as duas secretas como parede: o mesmo do jogador antes de qualquer revelação
    let walls_only = m.for_players();
    let canary = Doors::new(&walls_only).players_states(&walls_only);
    assert_eq!(d.players_states(&m), canary);
    // a secreta 1 aberta longe da vista segue muro para o jogador
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Open, 1, &[]),
        Ok(false)
    );
    assert_eq!(d.players_states(&m), canary);
    // a porta comum 7 aberta muda o estado dela, no índice do mapa dos jogadores
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Open, 7, &[]),
        Ok(false)
    );
    let (players, origin) = d.players_map(&m);
    let at7 = origin.iter().position(|o| o.as_slice() == [7]);
    let states = d.players_states(&m);
    assert!(states.contains(&(at7.unwrap_or(usize::MAX), DoorState::Open)));
    assert_eq!(states.len(), players.openings().len());
    // revelada (e aberta), a 1 entra com o estado dela, e o resto é o do mapa com ela comum
    assert_eq!(
        d.apply(&m, DoorActor::Master, DoorAction::Reveal, 1, &[]),
        Ok(true)
    );
    let (players, origin) = d.players_map(&m);
    let at1 = origin.iter().position(|o| o.as_slice() == [1]);
    let states = d.players_states(&m);
    assert!(states.contains(&(at1.unwrap_or(usize::MAX), DoorState::Open)));
    assert_eq!(states.len(), players.openings().len());
    // o mesmo que o mapa com a 1 comum e a 4 como parede, com a 1 e a 7 (ali, o muro 5) abertas
    let after = room_players_after();
    let mut shown = Doors::new(&after);
    for wall in [1, 5] {
        assert_eq!(
            shown.apply(&after, DoorActor::Master, DoorAction::Open, wall, &[]),
            Ok(false)
        );
    }
    assert_eq!(players.to_json(), after.for_players().to_json());
    assert_eq!(states, shown.players_states(&after));
}
