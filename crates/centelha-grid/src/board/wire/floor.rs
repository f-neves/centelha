//! O JSON do chão visto ([`crate::board::floor`]).
//!
//! Na vista, o `chao` é `{"lado":[l,a],"vistas":"...","em":n,"faltam":n,"planos":[[a,b,c,d],...],"faixas":[n,v,...],
//! "beiras":[[x,y,x,y],...],"muros":[[muro,base,topo],...]}`:
//! - `lado`: os lados do mapa, em cm. As células de 25 cm vão linha a linha, a partir da origem;
//! - `vistas`: um bit por célula, do bit baixo para o alto, em base64;
//! - `em` e `faltam`: onde a próxima passada começa, e quantas células faltam;
//! - `planos`: a altura em volta de cada célula, `(a·x + b·y + c) / d`, na forma reduzida;
//! - `faixas`: só das células vistas, em ordem, quantas seguidas têm o valor `v`: o dobro do número do plano, mais 1 no
//!   terreno difícil;
//! - `beiras`: os pedaços vistos das beiras;
//! - `muros`: a base e o topo (`null` sem eles) dos muros vistos de perto;
//! - `tetos`, só quando o grupo já viu algum: das células vistas, em ordem, quantas seguidas têm o teto nesta altura, em cm absolutos
//!   (`null` sem teto).
//!
//! No lote, a mudança `chao` traz só o que entrou: `novas` (`[primeira, quantas, ...]`) no lugar de `lado` e `vistas`,
//! com os planos, as faixas, as beiras e os `tetos` delas. Os `muros` são a lista inteira, ou `null` se ela não mudou.

use super::super::floor::{CeilingRun, FloorGain, SeenFloor, WallHeights};
use super::{Fields, Json, Out, WireError, base64, i32_of, int_of};
use crate::geometry::COORD_MAX;
use crate::ground::Plane;
use crate::known::KnownFloor;

fn write_planes(o: &mut Out, planes: &[Plane]) {
    o.key("planos").list();
    for p in planes {
        o.list().int(p.a).int(p.b).int(p.c).int(p.d).end();
    }
    o.end();
}

fn write_runs(o: &mut Out, runs: &[(usize, u32)]) {
    o.key("faixas").list();
    for &(n, v) in runs {
        o.index(n).int(i64::from(v));
    }
    o.end();
}

fn write_ceilings(o: &mut Out, runs: &[CeilingRun]) {
    if runs.is_empty() {
        return;
    }
    o.key("tetos").list();
    for &(n, z) in runs {
        o.index(n);
        write_height(o, z);
    }
    o.end();
}

fn write_height(o: &mut Out, z: Option<i32>) {
    match z {
        Some(z) => o.int(i64::from(z)),
        None => o.null(),
    };
}

fn write_edges(o: &mut Out, edges: &[[i32; 4]]) {
    o.key("beiras").list();
    for e in edges {
        o.list();
        for v in e {
            o.int(i64::from(*v));
        }
        o.end();
    }
    o.end();
}

fn write_walls(o: &mut Out, walls: &[WallHeights]) {
    o.list();
    for w in walls {
        o.list().index(w.wall);
        for z in [w.base, w.top] {
            write_height(o, z);
        }
        o.end();
    }
    o.end();
}

pub(super) fn write(o: &mut Out, f: &SeenFloor) {
    let (width, height) = f.known().sides();
    let (at, left) = f.known().rest();
    o.open().key("lado").list();
    o.int(i64::from(width)).int(i64::from(height)).end();
    o.key("vistas").word(&base64(f.known().bits()));
    o.key("em").index(at).key("faltam").index(left);
    write_planes(o, f.planes());
    write_runs(o, &f.runs());
    write_edges(o, f.edges());
    o.key("muros");
    write_walls(o, f.walls());
    write_ceilings(o, &f.ceiling_runs());
    o.close();
}

pub(super) fn write_gain(o: &mut Out, g: &FloorGain) {
    o.open().key("novas").list();
    for &(from, n) in &g.cells {
        o.index(from).index(n);
    }
    o.end();
    o.key("em").index(g.at).key("faltam").index(g.left);
    write_planes(o, &g.planes);
    write_runs(o, &g.runs);
    write_edges(o, &g.edges);
    o.key("muros");
    match &g.walls {
        Some(walls) => write_walls(o, walls),
        None => {
            o.null();
        }
    }
    write_ceilings(o, &g.ceilings);
    o.close();
}

/// Os bytes de um texto em base64 padrão, com `=` no fim; `None` fora da grafia do [`base64`].
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0_u32, 0_u32);
    for c in text.trim_end_matches('=').bytes() {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6 | u32::from(digit)) & 0xffff;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push(u8::try_from(bits >> held & 0xff).ok()?);
        }
    }
    (base64(&out) == text).then_some(out)
}

fn index_of(v: &Json, key: &'static str) -> Result<usize, WireError> {
    let n = int_of(v, key, 0, i64::from(u32::MAX))?;
    usize::try_from(n).map_err(|_| WireError::OutOfRange(key))
}

fn items<'a>(v: &'a Json, key: &'static str) -> Result<&'a [Json], WireError> {
    match v {
        Json::List(items) => Ok(items),
        _ => Err(WireError::WrongType(key)),
    }
}

fn read_planes(f: &Fields<'_>) -> Result<Vec<Plane>, WireError> {
    let key = "planos";
    let number = |v| int_of(v, key, i64::MIN, i64::MAX);
    let read = |v| match items(v, key)? {
        [a, b, c, d] => Ok(Plane {
            a: number(a)?,
            b: number(b)?,
            c: number(c)?,
            d: number(d)?,
        }),
        _ => Err(WireError::BadValue(key)),
    };
    f.list(key)?.iter().map(read).collect()
}

/// Uma lista de números, aos pares.
fn read_pairs(f: &Fields<'_>, key: &'static str) -> Result<Vec<(usize, usize)>, WireError> {
    let read = |two: &[Json]| match two {
        [a, b] => Ok((index_of(a, key)?, index_of(b, key)?)),
        _ => Err(WireError::BadValue(key)),
    };
    f.list(key)?.chunks(2).map(read).collect()
}

fn read_runs(f: &Fields<'_>) -> Result<Vec<(usize, u32)>, WireError> {
    let key = "faixas";
    let number = |v| u32::try_from(v).map_err(|_| WireError::OutOfRange(key));
    let pairs = read_pairs(f, key)?.into_iter();
    pairs.map(|(n, v)| Ok((n, number(v)?))).collect()
}

fn read_edges(f: &Fields<'_>) -> Result<Vec<[i32; 4]>, WireError> {
    let key = "beiras";
    let coord = |v| {
        let n = int_of(v, key, 0, i64::from(COORD_MAX))?;
        i32::try_from(n).map_err(|_| WireError::OutOfRange(key))
    };
    let read = |v| match items(v, key)? {
        [a, b, c, d] => Ok([coord(a)?, coord(b)?, coord(c)?, coord(d)?]),
        _ => Err(WireError::BadValue(key)),
    };
    f.list(key)?.iter().map(read).collect()
}

/// Uma altura, ou `null`.
fn height_of(v: &Json, key: &'static str) -> Result<Option<i32>, WireError> {
    match v {
        Json::Null => Ok(None),
        n => i32_of(n, key).map(Some),
    }
}

fn is_high(z: Option<i32>) -> bool {
    z.is_none_or(|z| (-COORD_MAX..=COORD_MAX).contains(&z))
}

/// Os tetos; sem a chave, nenhum. A lista vazia não se escreve.
fn read_ceilings(f: &Fields<'_>) -> Result<Vec<CeilingRun>, WireError> {
    let key = "tetos";
    if !f.has(key) {
        return Ok(Vec::new());
    }
    let read = |two: &[Json]| match two {
        [n, z] => Ok((index_of(n, key)?, height_of(z, key)?)),
        _ => Err(WireError::BadValue(key)),
    };
    let runs: Result<Vec<_>, _> = f.list(key)?.chunks(2).map(read).collect();
    let runs = runs?;
    if runs.iter().all(|r| r.1.is_none()) || !runs.iter().all(|r| is_high(r.1)) {
        return Err(WireError::BadValue(key));
    }
    Ok(runs)
}

fn read_walls(v: &Json) -> Result<Vec<WallHeights>, WireError> {
    let key = "muros";
    let read = |v| match items(v, key)? {
        [wall, base, top] => {
            let w = WallHeights {
                wall: index_of(wall, key)?,
                base: height_of(base, key)?,
                top: height_of(top, key)?,
            };
            // o muro de altura cheia não vem, e a base fica abaixo do topo, como no mapa
            let good = match (w.base, w.top) {
                (None, None) => false,
                (Some(base), Some(top)) => base < top,
                _ => true,
            };
            if good && is_high(w.base) && is_high(w.top) {
                Ok(w)
            } else {
                Err(WireError::BadValue(key))
            }
        }
        _ => Err(WireError::BadValue(key)),
    };
    items(v, key)?.iter().map(read).collect()
}

pub(super) fn read(v: &Json) -> Result<SeenFloor, WireError> {
    let f = Fields::of(
        v,
        "chao",
        &[
            "lado", "vistas", "em", "faltam", "planos", "faixas", "beiras", "muros",
        ],
        &["tetos"],
    )?;
    let side = |v| {
        let n = int_of(v, "lado", 1, i64::from(COORD_MAX))?;
        i32::try_from(n).map_err(|_| WireError::OutOfRange("lado"))
    };
    let sides = match f.list("lado")? {
        [w, h] => (side(w)?, side(h)?),
        _ => return Err(WireError::BadValue("lado")),
    };
    let Json::Str(text) = f.get("vistas")? else {
        return Err(WireError::WrongType("vistas"));
    };
    let bits = unbase64(text).ok_or(WireError::BadValue("vistas"))?;
    let (at, left) = (
        index_of(f.get("em")?, "em")?,
        index_of(f.get("faltam")?, "faltam")?,
    );
    let known =
        KnownFloor::from_parts(sides, bits, at, left).ok_or(WireError::BadValue("vistas"))?;
    let (planes, runs) = (read_planes(&f)?, read_runs(&f)?);
    let walls = read_walls(f.get("muros")?)?;
    let runs = (&runs[..], &read_ceilings(&f)?[..]);
    SeenFloor::from_parts(known, &planes, runs, read_edges(&f)?, walls)
        .ok_or(WireError::BadValue("chao"))
}

pub(super) fn read_gain(v: &Json) -> Result<FloorGain, WireError> {
    let f = Fields::of(
        v,
        "chao",
        &[
            "novas", "em", "faltam", "planos", "faixas", "beiras", "muros",
        ],
        &["tetos"],
    )?;
    Ok(FloorGain {
        cells: read_pairs(&f, "novas")?,
        planes: read_planes(&f)?,
        runs: read_runs(&f)?,
        ceilings: read_ceilings(&f)?,
        edges: read_edges(&f)?,
        walls: match f.get("muros")? {
            Json::Null => None,
            list => Some(read_walls(list)?),
        },
        at: index_of(f.get("em")?, "em")?,
        left: index_of(f.get("faltam")?, "faltam")?,
    })
}
