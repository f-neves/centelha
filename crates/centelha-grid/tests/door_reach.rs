//! O alcance para abrir porta ("Alcance para abrir porta (19/12/2026)", na DECISOES): a borda da base chega ao
//! vão dentro do alcance de toque, com a altura contada como no ataque (CB4).

use centelha_grid::door::{
    DoorAction, DoorActor, Doors, OPENING_HEIGHT_CM, reaches_opening, touch_reach,
};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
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

fn map_with(regions: &str, walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// A porta do muro 1, de (400, 500) a (600, 500), de espessura `thick`, com a altura dada (`""` para a cheia),
/// entre dois muros comuns; e uma janela no muro 3.
fn door(thick: i32, heights: &str) -> String {
    format!(
        r#"{{"de": [0, 500], "ate": [400, 500], "espessura": {thick}, "tapa": true}},
        {{"de": [400, 500], "ate": [600, 500], "espessura": {thick}, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"{heights}}},
        {{"de": [600, 500], "ate": [1000, 500], "espessura": {thick}, "tapa": true}},
        {{"de": [100, 100], "ate": [200, 100], "espessura": 10, "tipo": "janela", "estado": "aberta",
        "secreta": false, "quem_abre": "todos"}}"#
    )
}

fn piece(x: i32, y: i32, radius: i32, foot: i32, height: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius,
        foot,
        height,
        stance: Stance::Upright,
    }
}

/// O alcance do Mestre, com as portas no estado inicial.
fn reach(m: &Map, v: Viewer, r: i32, wall: usize) -> bool {
    reaches_opening(m, &Doors::new(m), DoorActor::Master, v, r, wall)
        .unwrap_or_else(|e| bad(&format!("{e}")))
}

/// No plano: a borda da base até a borda do vão (o eixo mais a metade da espessura), borda incluída, de frente,
/// pela ponta e com espessura ímpar.
#[test]
fn the_edge_reaches_the_opening() {
    let m = map_with("", &door(20, ""));
    // de frente: o centro a 10 + 30 + 40 do eixo, com raio 30: a folga é 40
    let front = piece(500, 580, 30, 0, 170);
    assert!(reach(&m, front, 40, 1));
    assert!(!reach(&m, front, 39, 1));
    // pela ponta: o centro a 50 da ponta (300, 400 → 3, 4 → 5), raio 20 e metade da espessura 10: a folga é 20
    let side = piece(370, 460, 20, 0, 170);
    assert!(reach(&m, side, 20, 1));
    assert!(!reach(&m, side, 19, 1));
    // espessura ímpar: 21 cm, metade 10,5; o centro a 61 do eixo com raio 30 dá folga 20,5
    let m = map_with("", &door(21, ""));
    let odd = piece(500, 561, 30, 0, 170);
    assert!(reach(&m, odd, 21, 1));
    assert!(!reach(&m, odd, 20, 1));
    // a meia espessura conta inteira: com 1 cm de folga vertical, a distância é √(20,5² + 1) < 21, e com a
    // espessura arredondada para baixo seria √(21² + 1) > 21
    let m21 = map_with("", &door(21, r#", "base": 171, "topo": 500"#));
    assert!(reach(&m21, piece(500, 561, 30, 0, 170), 21, 1));
    // encostada e dentro do vão, com alcance 0
    assert!(reach(&m, piece(500, 540, 30, 0, 170), 0, 1));
    assert!(reach(&m, piece(500, 500, 30, 0, 170), 0, 1));
    // a criatura grande alcança mais longe: o mesmo centro, raio e alcance maiores
    let far = piece(500, 800, 30, 0, 170);
    assert!(!reach(&m, far, 100, 1));
    assert!(reach(&m, piece(500, 800, 150, 0, 340), 150, 1));
}

/// A altura: a folga vertical entre o corpo e o vão entra como no ataque, `√(g² + v²)` (3, 4, 5).
#[test]
fn the_height_counts_as_in_the_attack() {
    // o vão de 200 a 500: a peça no chão, de 170 cm, fica 30 abaixo; a folga no plano é 40
    let m = map_with("", &door(20, r#", "base": 200, "topo": 500"#));
    let below = piece(500, 580, 30, 0, 170);
    assert!(reach(&m, below, 50, 1));
    assert!(!reach(&m, below, 49, 1));
    // a peça que voa com o pé a 530 fica 30 acima do topo
    let above = piece(500, 580, 30, 530, 170);
    assert!(reach(&m, above, 50, 1));
    assert!(!reach(&m, above, 49, 1));
    // dentro da faixa do vão, só o plano conta
    let level = piece(500, 580, 30, 250, 170);
    assert!(reach(&m, level, 40, 1));
    assert!(!reach(&m, level, 39, 1));
    // a folga vertical sozinha passa do alcance: nem colada no plano alcança
    assert!(!reach(&m, piece(500, 540, 30, 0, 100), 99, 1));
    assert!(reach(&m, piece(500, 540, 30, 0, 100), 100, 1));
    // no meio do vão, mas 100 abaixo da base: o alcance 99 não chega
    assert!(!reach(&m, piece(500, 500, 30, 0, 100), 99, 1));
    // a altura 0 conta como 1 cm: a cabeça fica 199 abaixo da base
    assert!(reach(&m, piece(500, 540, 30, 0, 0), 199, 1));
    assert!(!reach(&m, piece(500, 540, 30, 0, 0), 198, 1));
    // sem topo no mapa, o vão vai do piso a OPENING_HEIGHT_CM: quem voa 5 m acima da porta não alcança
    assert_eq!(OPENING_HEIGHT_CM, 200);
    let m = map_with("", &door(20, ""));
    assert!(!reach(&m, piece(500, 580, 30, 500, 170), 100, 1));
    // com o pé a 230, fica 30 acima do vão de 0 a 200: 3, 4, 5 de novo
    let over = piece(500, 580, 30, 230, 170);
    assert!(reach(&m, over, 50, 1));
    assert!(!reach(&m, over, 49, 1));
    // colada no plano (g = 0), 50 acima do vão de 0 a 200: o alcance 50 chega, o 49 não
    let touching = piece(500, 540, 30, 250, 170);
    assert!(reach(&m, touching, 50, 1));
    assert!(!reach(&m, touching, 49, 1));
    // só com base: o vão vai de 100 a 300
    let m = map_with("", &door(20, r#", "base": 100"#));
    let over = piece(500, 580, 30, 330, 170);
    assert!(reach(&m, over, 50, 1));
    assert!(!reach(&m, over, 49, 1));
}

/// O chão do vão é o de quem abre, e o pé da peça sobe a ele.
#[test]
fn the_ground_of_the_opening() {
    // um fosso de −200 sob a peça e um piso de 100 sob o vão
    let regions = r#", {"tipo": "piso", "altura": -200, "pontos": [[0, 520], [390, 520], [390, 1000], [0, 1000]]},
        {"tipo": "piso", "altura": 100, "pontos": [[405, 0], [1000, 0], [1000, 1000], [405, 1000]]}"#;
    let m = map_with(regions, &door(20, ""));
    // no fosso só conta o plano: o centro está a √4000 da ponta, e a folga é √4000 − 20, entre 43,2 e 43,3
    let pit = piece(380, 560, 10, -1000, 170);
    assert!(reach(&m, pit, 44, 1));
    assert!(!reach(&m, pit, 43, 1));
    // a mesma peça fora do fosso, no chão 0: o pé dado abaixo sobe ao chão
    let up = piece(380, 470, 10, -1000, 170);
    assert!(reach(&m, up, 17, 1));
    assert!(!reach(&m, up, 16, 1));
    // a base do muro acima do chão da peça vale: de −200 a −30, o corpo fica 130 abaixo de 100
    let m = map_with(regions, &door(20, r#", "base": 100"#));
    assert!(!reach(&m, pit, 130, 1));
    assert!(reach(&m, pit, 138, 1));
}

/// O chão atrás da porta não muda a resposta em ponto nenhum, seja a porta de altura cheia, a janela com peitoril ou
/// a com peitoril e topo. Na reta do eixo o chão é o de baixo da peça, e a divisa pode passar por ela: ali só conta
/// que a peça alcança.
#[test]
fn what_is_behind_the_door_is_not_told() {
    for heights in ["", r#", "base": 90"#, r#", "base": 90, "topo": 210"#] {
        let map = |behind: Option<i32>| {
            let region = behind.map_or(String::new(), |z| {
                format!(
                    r#", {{"tipo": "piso", "altura": {z}, "pontos": [[0, 500], [1000, 500], [1000, 1000], [0, 1000]]}}"#
                )
            });
            map_with(&region, &door(20, heights))
        };
        let plain = map(None);
        let mut reached = 0;
        for z in [0, -150, 60, -250, -300, -400, 300] {
            let m = map(Some(z));
            for x in (300..=700).step_by(10) {
                for y in 380..500 {
                    let v = piece(x, y, 25, 0, 170);
                    let near = reach(&plain, v, 68, 1);
                    assert_eq!(reach(&m, v, 68, 1), near, "{heights} {z} em {x}, {y}");
                    reached += usize::from(near);
                }
            }
            // no vão, com a divisa sob o centro; o peitoril alto demais para quem está embaixo não entra na conta
            if heights.is_empty() {
                assert!(reach(&m, piece(500, 500, 25, z, 170), 0, 1), "{z}");
            }
            // do lado de lá também: o mesmo que no plano, com o chão de lá
            if heights.is_empty() {
                for y in 501..620 {
                    let there = reach(&m, piece(500, y, 25, z, 170), 68, 1);
                    assert_eq!(there, reach(&plain, piece(500, y, 25, 0, 170), 68, 1));
                }
            }
        }
        assert!(reached > 1000, "{heights} {reached}");
    }
}

/// Só a abertura conta, e o erro de medida é o do `within`.
#[test]
fn only_openings_and_the_limits() {
    let m = map_with("", &door(20, ""));
    let v = piece(300, 520, 30, 0, 170);
    // o muro comum colado e o muro que não existe
    assert!(!reach(&m, v, 100, 0));
    assert!(!reach(&m, v, 100, 99));
    // a janela também é abertura
    assert!(reach(&m, piece(150, 140, 20, 0, 170), 15, 3));
    assert!(!reach(&m, piece(150, 140, 20, 0, 170), 14, 3));
    assert_eq!(
        reaches_opening(&m, &Doors::new(&m), DoorActor::Master, v, -1, 1),
        Err(GridError::BadReach)
    );
    assert_eq!(
        reaches_opening(&m, &Doors::new(&m), DoorActor::Master, v, 100_001, 1),
        Err(GridError::BadReach)
    );
    assert_eq!(
        reaches_opening(
            &m,
            &Doors::new(&m),
            DoorActor::Master,
            piece(300, 520, 4097, 0, 170),
            10,
            1
        ),
        Err(GridError::BadRadius)
    );
    assert_eq!(
        reaches_opening(
            &m,
            &Doors::new(&m),
            DoorActor::Master,
            piece(300, 520, -1, 0, 170),
            10,
            1
        ),
        Err(GridError::BadRadius)
    );
}

/// A conta exata contra a de ponto flutuante, longe da borda, em casos sorteados por todo o mapa e com as
/// medidas grandes (o pior caso dos 256 bits).
#[test]
fn the_exact_count_agrees_with_the_real_one() {
    let mut s = 0x5eed_u64;
    let mut next = |n: u64| {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i32::try_from((s >> 33) % n).unwrap_or(0)
    };
    let mut checked = 0;
    for _ in 0..40 {
        let thick = next(8193);
        let (ax, ay) = (next(32_768), next(32_768));
        let (bx, by) = (next(32_768), next(32_768));
        if (ax, ay) == (bx, by) {
            continue;
        }
        let (base, top) = (next(20_000) - 10_000, next(20_000) + 10_001);
        let text = format!(
            r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 32767,
            "altura": 32767, "regioes": [], "muros": [{{"de": [{ax}, {ay}], "ate": [{bx}, {by}],
            "espessura": {thick}, "tipo": "porta", "estado": "fechada", "secreta": false,
            "quem_abre": "todos", "base": {base}, "topo": {top}}}], "beiras": []}}"#
        );
        let Ok(m) = Map::from_json(&text) else {
            continue;
        };
        for _ in 0..200 {
            let v = piece(
                next(32_768),
                next(32_768),
                next(4097),
                next(40_000) - 20_000,
                next(1000) + 1,
            );
            let r = next(100_001);
            // a conta real
            let (px, py) = (f64::from(v.pos.x()), f64::from(v.pos.y()));
            let (fx, fy, gx, gy) = (f64::from(ax), f64::from(ay), f64::from(bx), f64::from(by));
            let (ux, uy) = (gx - fx, gy - fy);
            let t = (((px - fx) * ux + (py - fy) * uy) / (ux * ux + uy * uy)).clamp(0.0, 1.0);
            let d = (px - fx - t * ux).hypot(py - fy - t * uy);
            let g = (d - f64::from(v.radius) - f64::from(thick) / 2.0).max(0.0);
            let (foot, head) = (
                f64::from(v.foot.max(0)),
                f64::from(v.foot.max(0) + v.height),
            );
            let vert = (f64::from(base) - head).max(foot - f64::from(top)).max(0.0);
            let dist = g.hypot(vert);
            if (dist - f64::from(r)).abs() < 0.01 {
                continue;
            }
            assert_eq!(reach(&m, v, r, 0), dist < f64::from(r), "{v:?} {r} {dist}");
            checked += 1;
        }
    }
    assert!(checked > 5000, "{checked}");
}

/// Para o jogador, a secreta não revelada responde como o muro comum, em todas as distâncias e nos erros; para o
/// Mestre e o NPC, e para o jogador depois de revelada, ela é porta.
#[test]
fn the_hidden_secret_answers_like_a_wall() {
    // o muro comum 0 de (0, 500) a (200, 500) e a porta secreta 1 de (400, 500) a (600, 500), com a mesma
    // espessura: a peça a (100 + x, y) do muro e a (500 + x, y) da porta está à mesma distância dos dois
    let m = map_with(
        "",
        r#"{"de": [0, 500], "ate": [200, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"}"#,
    );
    let hidden = Doors::new(&m);
    let mut shown = Doors::new(&m);
    assert_eq!(
        shown.apply(&m, DoorActor::Master, DoorAction::Reveal, 1, &[]),
        Ok(true)
    );
    let ask = |doors: &Doors, actor, x: i32, y: i32, r: i32, wall: usize| {
        reaches_opening(&m, doors, actor, piece(x, y, 30, 0, 170), r, wall)
    };
    let mut close = 0;
    for dx in [-90, 0, 90] {
        for y in [500, 540, 560, 600, 900] {
            for r in [-1, 0, 20, 100, 500, 100_001] {
                let wall = ask(&hidden, DoorActor::Player, 100 + dx, y, r, 0);
                let secret = ask(&hidden, DoorActor::Player, 500 + dx, y, r, 1);
                assert_eq!(secret, wall, "{dx} {y} {r}");
                // o Mestre, o NPC e o jogador depois da revelação veem a porta
                let door = ask(&hidden, DoorActor::Master, 500 + dx, y, r, 1);
                assert_eq!(ask(&hidden, DoorActor::Npc, 500 + dx, y, r, 1), door);
                assert_eq!(ask(&shown, DoorActor::Player, 500 + dx, y, r, 1), door);
                close += usize::from(door == Ok(true));
            }
        }
    }
    // os casos passam por portas alcançadas, que para o jogador escondido dão false
    assert!(close > 10, "{close}");
}

/// O toque do bípede arredonda ao centímetro mais perto.
#[test]
fn the_touch_of_the_biped_rounds() {
    for (height, touch) in [
        (1, 0),
        (2, 1),
        (3, 1),
        (4, 2),
        (5, 2),
        (84, 34),
        (170, 68),
        (1500, 600),
    ] {
        assert_eq!(touch_reach(Support::Biped, height, 999), touch, "{height}");
    }
}
