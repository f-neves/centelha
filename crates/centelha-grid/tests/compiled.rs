//! O compilado do mapa em binário (ADR 0016): os bytes fixados de um compilado pequeno, um escritor do teste
//! feito só pelo ADR, a ida e a volta, cada recusa da leitura, a origem por público e o canário (a porta
//! secreta não muda a origem dos jogadores).

use std::collections::BTreeSet;

use centelha_grid::compiled::{
    Audience, Compiled, CompiledError, Layer, Polygon, RadiusClass, VERSION,
};
use centelha_grid::map::{MAX_BYTES, Map};
use proptest::prelude::*;

/// A versão do compilado sem teto.
const PLAIN: u8 = 2;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn encode(c: &Compiled) -> Vec<u8> {
    c.encode()
        .unwrap_or_else(|e| bad(&format!("devia gravar: {e}")))
}

/// O escritor do teste, feito só pelo texto do ADR 0016, sem conferir nada: serve para montar arquivos que a
/// leitura tem de recusar e para conferir o escritor do motor.
fn raw(c: &Compiled) -> Vec<u8> {
    fn u(out: &mut Vec<u8>, mut v: u64) {
        loop {
            let low = u8::try_from(v % 128).unwrap_or(0);
            v /= 128;
            if v == 0 {
                out.push(low);
                return;
            }
            out.push(low + 128);
        }
    }
    fn i(out: &mut Vec<u8>, v: i64) {
        u(
            out,
            if v >= 0 {
                2 * v.unsigned_abs()
            } else {
                2 * v.unsigned_abs() - 1
            },
        );
    }
    fn n(out: &mut Vec<u8>, len: usize) {
        u(out, u64::try_from(len).unwrap_or(u64::MAX));
    }
    fn points(out: &mut Vec<u8>, c: &[[i32; 2]]) {
        n(out, c.len());
        let (mut px, mut py) = (0_i64, 0_i64);
        for &[x, y] in c {
            i(out, i64::from(x) - px);
            i(out, i64::from(y) - py);
            (px, py) = (i64::from(x), i64::from(y));
        }
    }
    fn polygons(out: &mut Vec<u8>, ps: &[Polygon]) {
        n(out, ps.len());
        for p in ps {
            n(out, p.len());
            for c in p {
                points(out, c);
            }
        }
    }
    let mut out = b"CGM".to_vec();
    out.push(if c.ceilings.is_empty() {
        PLAIN
    } else {
        VERSION
    });
    out.extend_from_slice(&c.origin.to_le_bytes());
    u(&mut out, u64::try_from(c.width).unwrap_or(0));
    u(&mut out, u64::try_from(c.height).unwrap_or(0));
    out.push(0);
    let high = (!c.ceilings.is_empty()).then_some(&c.ceilings);
    for layers in [&c.floors, &c.difficult].into_iter().chain(high) {
        n(&mut out, layers.len());
        for l in layers {
            u(&mut out, u64::from(l.region));
            polygons(&mut out, &l.polygons);
        }
    }
    n(&mut out, c.classes.len());
    for k in &c.classes {
        i(&mut out, i64::from(k.radius));
        polygons(&mut out, &k.walkable);
        points(&mut out, &k.points);
        n(&mut out, k.triangles.len());
        let mut prev = 0_i64;
        for &t in &k.triangles {
            i(&mut out, i64::from(t) - prev);
            prev = i64::from(t);
        }
    }
    out
}

fn square(a: i32, b: i32) -> Polygon {
    vec![vec![[a, a], [b, a], [b, b], [a, b]]]
}

fn sample() -> Compiled {
    Compiled {
        origin: 0x0102_0304_0506_0708,
        width: 1000,
        height: 800,
        floors: vec![Layer {
            region: 0,
            polygons: vec![square(0, 800)],
        }],
        difficult: vec![Layer {
            region: 1,
            polygons: vec![vec![vec![[100, 100], [200, 100], [150, 200]]]],
        }],
        ceilings: Vec::new(),
        classes: vec![
            RadiusClass {
                radius: 25,
                walkable: vec![square(25, 775)],
                points: vec![[25, 25], [775, 25], [775, 775], [25, 775]],
                triangles: vec![0, 1, 2, 0, 2, 3],
            },
            RadiusClass {
                radius: 50,
                walkable: Vec::new(),
                points: Vec::new(),
                triangles: Vec::new(),
            },
        ],
    }
}

#[test]
fn the_bytes_of_a_small_compiled_are_fixed() {
    let c = Compiled {
        origin: 0x0102_0304_0506_0708,
        width: 100,
        height: 300,
        floors: vec![Layer {
            region: 2,
            polygons: vec![vec![vec![[0, 0], [100, 0], [100, 100]]]],
        }],
        difficult: Vec::new(),
        ceilings: Vec::new(),
        classes: vec![RadiusClass {
            radius: 25,
            walkable: Vec::new(),
            points: vec![[0, 0], [100, 0], [100, 100]],
            triangles: vec![2, 0, 1],
        }],
    };
    let expected: Vec<u8> = [
        b"CGM".as_slice(),
        &[2],
        // a origem em little-endian
        &[8, 7, 6, 5, 4, 3, 2, 1],
        // largura 100, altura 300 (0xac 0x02), sinais 0
        &[100, 0xac, 0x02, 0],
        // um piso: região 2, um polígono de um contorno de 3 pontos, (0, 0), (+100, 0) e (0, +100); +100 em
        // zigue-zague é 200 (0xc8 0x01)
        &[1, 2, 1, 1, 3, 0, 0, 0xc8, 0x01, 0, 0, 0xc8, 0x01],
        // nenhum terreno difícil
        &[0],
        // uma classe: raio 25 (50 em zigue-zague), sem área, os 3 pontos, e os índices 2, 0 e 1 como +2, −2 e
        // +1 (4, 3 e 2 em zigue-zague)
        &[1, 50, 0, 3, 0, 0, 0xc8, 0x01, 0, 0, 0xc8, 0x01, 3, 4, 3, 2],
    ]
    .concat();
    assert_eq!(encode(&c), expected);
    assert_eq!(raw(&c), expected);
    assert_eq!(Compiled::decode(&expected), Ok(c));
}

fn vertex(w: i32, h: i32) -> impl Strategy<Value = [i32; 2]> {
    (0..=w, 0..=h).prop_map(|(x, y)| [x, y])
}

fn polygons(w: i32, h: i32) -> impl Strategy<Value = Vec<Polygon>> {
    prop::collection::vec(
        prop::collection::vec(prop::collection::vec(vertex(w, h), 3..7), 1..3),
        0..3,
    )
}

fn layers(w: i32, h: i32) -> impl Strategy<Value = Vec<Layer>> {
    prop::collection::btree_set(0_u32..300, 0..4).prop_flat_map(move |regions: BTreeSet<u32>| {
        let regions: Vec<u32> = regions.into_iter().collect();
        prop::collection::vec(polygons(w, h), regions.len()).prop_map(move |ps| {
            regions
                .iter()
                .zip(ps)
                .map(|(&region, polygons)| Layer { region, polygons })
                .collect()
        })
    })
}

fn class(radius: i32, w: i32, h: i32) -> impl Strategy<Value = RadiusClass> {
    (polygons(w, h), prop::collection::vec(vertex(w, h), 0..9)).prop_flat_map(
        move |(walkable, points)| {
            let len = u32::try_from(points.len()).unwrap_or(0);
            let tri = if len == 0 { 0 } else { 4 };
            prop::collection::vec(0..len.max(1), 3 * tri).prop_map(move |triangles| RadiusClass {
                radius,
                walkable: walkable.clone(),
                points: points.clone(),
                triangles,
            })
        },
    )
}

fn compiled() -> impl Strategy<Value = Compiled> {
    (
        1..40_000_i32,
        1..40_000_i32,
        any::<u64>(),
        prop::collection::btree_set(1..500_i32, 0..4),
    )
        .prop_flat_map(|(w, h, origin, radii)| {
            let classes: Vec<_> = radii.into_iter().map(|r| class(r, w, h)).collect();
            let all = (layers(w, h), layers(w, h), layers(w, h), classes);
            all.prop_map(move |(floors, difficult, ceilings, classes)| Compiled {
                origin,
                width: w,
                height: h,
                floors,
                difficult,
                ceilings,
                classes,
            })
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Gravar e ler dá o mesmo valor; ler e gravar dá os mesmos bytes; e o escritor do motor grava o que o ADR
    /// manda.
    #[test]
    fn it_goes_and_comes_back(c in compiled()) {
        let bytes = encode(&c);
        prop_assert_eq!(&bytes, &raw(&c));
        let back = Compiled::decode(&bytes);
        prop_assert_eq!(back.as_ref(), Ok(&c));
        prop_assert_eq!(back.map(|b| encode(&b)), Ok(bytes.clone()));
        // cortado em qualquer ponto, nunca lê
        for cut in [0, bytes.len() / 3, bytes.len() / 2, bytes.len() - 1] {
            prop_assert!(Compiled::decode(bytes.get(..cut).unwrap_or_default()).is_err());
        }
    }
}

/// O cabeçalho da versão dada com a largura e a altura num byte cada, e o byte de sinais.
fn header(version: u8, width: u8, height: u8, flags: u8) -> Vec<u8> {
    let mut b = b"CGM".to_vec();
    b.push(version);
    b.extend_from_slice(&7_u64.to_le_bytes());
    b.extend_from_slice(&[width, height, flags]);
    b
}

fn refused(bytes: &[u8]) -> CompiledError {
    match Compiled::decode(bytes) {
        Err(e) => e,
        Ok(c) => bad(&format!("devia recusar, leu {c:?}")),
    }
}

fn with(f: impl FnOnce(&mut Compiled)) -> Compiled {
    let mut c = sample();
    f(&mut c);
    c
}

/// A recusa vem enquanto se lê, e não só no fim: depois do campo errado vem um número que nunca acaba, e quem
/// conferisse só no fim recusaria por `Truncated`.
#[test]
fn the_order_and_the_shape_are_refused_while_reading() {
    let endless = [0x80_u8; 4];
    let h = header(PLAIN, 10, 10, 0);
    // a primeira classe com raio 0 (zigue-zague 0)
    let radius = [h.clone(), vec![0, 0, 1, 0], endless.to_vec()].concat();
    assert_eq!(refused(&radius), CompiledError::RadiusOrder);
    // duas classes de raio 25 (zigue-zague 50) seguidas: a segunda não é maior que a primeira
    let twice = [h.clone(), vec![0, 0, 2, 50, 0, 0, 0, 50], endless.to_vec()].concat();
    assert_eq!(refused(&twice), CompiledError::RadiusOrder);
    // a classe de raio 25 (zigue-zague 50) com 4 índices de triângulo
    let triangles = [h.clone(), vec![0, 0, 1, 50, 0, 0, 4], endless.to_vec()].concat();
    assert_eq!(refused(&triangles), CompiledError::TriangleCount);
    // dois pisos, da região 1 e depois da 0
    let regions = [h.clone(), vec![2, 1, 0, 0], endless.to_vec()].concat();
    assert_eq!(refused(&regions), CompiledError::RegionOrder);
    // o polígono sem contorno, e o contorno de 2 pontos
    let empty = [h.clone(), vec![1, 0, 1, 0], endless.repeat(2)].concat();
    assert_eq!(refused(&empty), CompiledError::EmptyPolygon);
    let short = [h, vec![1, 0, 1, 1, 2], endless.repeat(2)].concat();
    assert_eq!(refused(&short), CompiledError::ShortContour);
    // os mesmos campos, certos, com o número que nunca acaba: aí sim, Truncated
    let fine = [
        header(PLAIN, 10, 10, 0),
        vec![0, 0, 1, 50],
        endless.to_vec(),
    ]
    .concat();
    assert_eq!(refused(&fine), CompiledError::Truncated);
}

#[test]
fn the_header_and_the_numbers_are_strict() {
    let empty = [0_u8, 0, 0];
    let ok = [header(PLAIN, 10, 10, 0), empty.to_vec()].concat();
    assert!(Compiled::decode(&ok).is_ok());
    assert_eq!(refused(&vec![0; MAX_BYTES + 1]), CompiledError::TooBig);
    assert_eq!(refused(b"CG"), CompiledError::Magic);
    assert_eq!(
        refused(&[b"CGN".as_slice(), &ok[3..]].concat()),
        CompiledError::Magic
    );
    assert_eq!(
        refused(&[header(1, 10, 10, 0), empty.to_vec()].concat()),
        CompiledError::Version(1)
    );
    assert_eq!(
        refused(&[header(4, 10, 10, 0), empty.to_vec()].concat()),
        CompiledError::Version(4)
    );
    assert_eq!(
        refused(&[header(PLAIN, 10, 10, 1), empty.to_vec()].concat()),
        CompiledError::Flags(1)
    );
    assert_eq!(
        refused(&[header(PLAIN, 10, 10, 128), empty.to_vec()].concat()),
        CompiledError::Flags(128)
    );
    // acaba na origem, ou num número pela metade
    assert_eq!(refused(&ok[..9]), CompiledError::Truncated);
    assert_eq!(
        refused(&[&ok[..12], &[0x80]].concat()),
        CompiledError::Truncated
    );
    // largura de 2^31, que não cabe no i32; e um LEB128 de 10 bytes com mais de 64 bits
    let mut big = ok[..12].to_vec();
    big.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x08]);
    big.extend_from_slice(&ok[13..]);
    assert_eq!(refused(&big), CompiledError::Overflow);
    let mut huge = ok[..12].to_vec();
    huge.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02]);
    assert_eq!(refused(&huge), CompiledError::Overflow);
    // no décimo byte só cabe 1 bit: o 2 ali não pode sumir e virar largura 0
    let mut lost = ok[..12].to_vec();
    lost.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02]);
    lost.extend_from_slice(&ok[13..]);
    assert_eq!(refused(&lost), CompiledError::Overflow);
    // o 10 escrito com um byte a mais
    let mut long = ok[..12].to_vec();
    long.extend_from_slice(&[0x8a, 0x00]);
    long.extend_from_slice(&ok[13..]);
    assert_eq!(refused(&long), CompiledError::NotMinimal);
    // 5 pisos e nenhum byte para eles
    assert_eq!(
        refused(&[header(PLAIN, 10, 10, 0), vec![5]].concat()),
        CompiledError::Count
    );
    let mut more = ok.clone();
    more.push(0);
    assert_eq!(refused(&more), CompiledError::Trailing);
    assert_eq!(
        refused(&[header(PLAIN, 0, 10, 0), empty.to_vec()].concat()),
        CompiledError::Size
    );
    assert_eq!(
        refused(&[header(PLAIN, 10, 0, 0), empty.to_vec()].concat()),
        CompiledError::Size
    );
}

#[test]
fn the_shapes_and_the_triangles_are_strict() {
    let cases = [
        (
            with(|c| c.floors[0].polygons[0][0].truncate(2)),
            CompiledError::ShortContour,
        ),
        (
            with(|c| c.classes[0].walkable[0].push(vec![[1, 1]])),
            CompiledError::ShortContour,
        ),
        (
            with(|c| c.floors[0].polygons.push(Vec::new())),
            CompiledError::EmptyPolygon,
        ),
        (
            with(|c| c.classes[0].walkable.insert(0, Vec::new())),
            CompiledError::EmptyPolygon,
        ),
        (
            with(|c| c.floors[0].polygons[0][0][1] = [1001, 0]),
            CompiledError::OutOfBounds,
        ),
        (
            with(|c| c.difficult[0].polygons[0][0][2] = [150, 801]),
            CompiledError::OutOfBounds,
        ),
        (
            with(|c| c.difficult[0].polygons[0][0][2] = [-1, 0]),
            CompiledError::OutOfBounds,
        ),
        (
            with(|c| c.classes[0].walkable[0][0][0] = [0, -1]),
            CompiledError::OutOfBounds,
        ),
        (
            with(|c| c.classes[0].points[3] = [1001, 775]),
            CompiledError::OutOfBounds,
        ),
        (
            with(|c| {
                c.floors.push(Layer {
                    region: 0,
                    polygons: Vec::new(),
                })
            }),
            CompiledError::RegionOrder,
        ),
        (
            with(|c| {
                c.difficult.insert(
                    0,
                    Layer {
                        region: 4,
                        polygons: Vec::new(),
                    },
                )
            }),
            CompiledError::RegionOrder,
        ),
        (
            with(|c| c.classes[1].radius = 25),
            CompiledError::RadiusOrder,
        ),
        (with(|c| c.classes.swap(0, 1)), CompiledError::RadiusOrder),
        (
            with(|c| c.classes[0].radius = 0),
            CompiledError::RadiusOrder,
        ),
        (
            with(|c| {
                c.classes[0].triangles.pop();
            }),
            CompiledError::TriangleCount,
        ),
        (
            with(|c| c.classes[0].triangles.truncate(4)),
            CompiledError::TriangleCount,
        ),
        (
            with(|c| c.classes[0].triangles[5] = 4),
            CompiledError::TriangleIndex,
        ),
    ];
    for (c, e) in cases {
        // o escritor do motor não grava, e a leitura recusa o que o escritor do teste grava
        assert_eq!(c.encode(), Err(e), "{c:?}");
        assert_eq!(Compiled::decode(&raw(&c)), Err(e), "{c:?}");
    }
    // nos limites, passa
    let edge = with(|c| {
        c.floors[0].polygons[0][0] = vec![[0, 0], [1000, 0], [1000, 800]];
        c.classes[0].triangles[5] = 3;
    });
    assert_eq!(Compiled::decode(&encode(&edge)), Ok(edge));
}

#[test]
fn the_writer_refuses_what_passes_four_mib() {
    // cada ponto vai de um canto ao outro: 4 bytes por coordenada
    let far: Vec<[i32; 2]> = (0..800_000)
        .map(|k| {
            if k % 2 == 0 {
                [0, 0]
            } else {
                [1_000_000, 1_000_000]
            }
        })
        .collect();
    let c = Compiled {
        origin: 0,
        width: 1_000_000,
        height: 1_000_000,
        floors: vec![Layer {
            region: 0,
            polygons: vec![vec![far]],
        }],
        difficult: Vec::new(),
        ceilings: Vec::new(),
        classes: Vec::new(),
    };
    assert_eq!(c.encode().map(|b| b.len()), Err(CompiledError::TooBig));
    assert!(raw(&c).len() > MAX_BYTES);
    assert_eq!(Compiled::decode(&raw(&c)), Err(CompiledError::TooBig));
}

/// Um mapa de 10 × 10 m com duas regiões (o piso e um terreno difícil) e a parede em y = 500.
fn map(walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}},
        {{"tipo": "terreno-dificil", "pontos": [[100, 100], [300, 100], [300, 300]]}}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// A parede com uma porta secreta fechada no vão de 400 a 600.
fn with_secret() -> Map {
    map(
        r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"},
        {"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}"#,
    )
}

/// A mesma parede inteira, sem porta.
fn whole() -> Map {
    map(r#"{"de": [0, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}"#)
}

fn for_map(m: &Map, audience: Audience) -> Vec<u8> {
    let c = Compiled {
        origin: Compiled::origin_of(m, audience),
        width: m.width(),
        height: m.height(),
        ..sample()
    };
    encode(&c)
}

#[test]
fn each_audience_reads_only_its_own() {
    let m = with_secret();
    let master = for_map(&m, Audience::Master);
    let players = for_map(&m, Audience::Players);
    assert!(Compiled::read(&master, &m, Audience::Master).is_ok());
    assert!(Compiled::read(&players, &m, Audience::Players).is_ok());
    assert_eq!(
        Compiled::read(&master, &m, Audience::Players),
        Err(CompiledError::Origin)
    );
    assert_eq!(
        Compiled::read(&players, &m, Audience::Master),
        Err(CompiledError::Origin)
    );
    assert_eq!(
        Compiled::read(&master, &whole(), Audience::Master),
        Err(CompiledError::Origin)
    );
    // a região tem de existir no mapa (ele tem duas)
    for region in [2, u32::MAX] {
        let c = Compiled {
            origin: Compiled::origin_of(&m, Audience::Master),
            difficult: vec![Layer {
                region,
                polygons: Vec::new(),
            }],
            ..sample()
        };
        assert_eq!(
            Compiled::read(&encode(&c), &m, Audience::Master),
            Err(CompiledError::UnknownRegion)
        );
        let floor = Compiled {
            floors: vec![Layer {
                region,
                polygons: Vec::new(),
            }],
            difficult: Vec::new(),
            ..c
        };
        assert_eq!(
            Compiled::read(&encode(&floor), &m, Audience::Master),
            Err(CompiledError::UnknownRegion)
        );
    }
    // o erro de leitura do arquivo vem antes da origem
    assert_eq!(
        Compiled::read(b"CG", &m, Audience::Master),
        Err(CompiledError::Magic)
    );
}

#[test]
fn the_secret_door_does_not_reach_the_players_compiled() {
    let (secret, whole) = (with_secret(), whole());
    // o canário: o compilado dos jogadores do mapa com porta secreta é o mesmo, byte a byte, do mapa com a
    // parede inteira, e cada um se lê com o outro mapa
    assert_eq!(
        for_map(&secret, Audience::Players),
        for_map(&whole, Audience::Players)
    );
    assert!(
        Compiled::read(
            &for_map(&secret, Audience::Players),
            &whole,
            Audience::Players
        )
        .is_ok()
    );
    // o do Mestre sabe da porta
    assert_ne!(
        for_map(&secret, Audience::Master),
        for_map(&whole, Audience::Master)
    );
}

/// O teto: o compilado de quem tem um é da versão 3, e a lista vem depois do terreno difícil.
#[test]
fn the_ceilings_are_version_three() {
    let c = Compiled {
        origin: 7,
        width: 10,
        height: 10,
        floors: Vec::new(),
        difficult: Vec::new(),
        ceilings: vec![Layer {
            region: 1,
            polygons: vec![vec![vec![[0, 0], [5, 0], [5, 5]]]],
        }],
        classes: Vec::new(),
    };
    let body = [0, 0, 1, 1, 1, 1, 3, 0, 0, 10, 0, 0, 10, 0];
    let bytes = [header(VERSION, 10, 10, 0), body.to_vec()].concat();
    assert_eq!(encode(&c), bytes);
    assert_eq!(Compiled::decode(&bytes), Ok(c));
    // a 3 sem teto nenhum daria dois arquivos para o mesmo compilado
    assert_eq!(
        refused(&[header(VERSION, 10, 10, 0), vec![0; 4]].concat()),
        CompiledError::NoCeiling
    );
}

#[test]
fn a_ceiling_comes_from_a_region_that_has_one() {
    let text = r#"{"version":7,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[
        {"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000]]},
        {"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000]],"teto":300}],"muros":[],"beiras":[]}"#;
    let m = Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    for audience in [Audience::Master, Audience::Players] {
        let of = |region| {
            let c = Compiled {
                origin: Compiled::origin_of(&m, audience),
                ceilings: vec![Layer {
                    region,
                    polygons: Vec::new(),
                }],
                ..sample()
            };
            Compiled::read(&encode(&c), &m, audience).map(|c| c.ceilings.len())
        };
        assert_eq!(of(1), Ok(1));
        assert_eq!(of(0), Err(CompiledError::UnknownRegion));
        assert_eq!(of(2), Err(CompiledError::UnknownRegion));
    }
}
