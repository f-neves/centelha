//! O texto do desenho, como o banco o guarda e como ele se baixa.
//!
//! ```json
//! {"desenho":1,"largura":2000,"altura":1500,
//!  "regioes":[{"tipo":"piso","pontos":[[0,0],[400,0],[400,300]]}],
//!  "muros":[{"de":[0,0],"ate":[400,0],"espessura":20,"tapa":true,
//!            "aberturas":[{"em":100,"largura":100,"tipo":"porta","estado":"fechada","secreta":false,
//!                          "quem_abre":"todos","material":"tabuas","trancada":false,"chave":false}]}],
//!  "beiras":[],"objetos":[]}
//! ```
//!
//! As palavras são as do `mapa.json`. Opcionais: `nome` (só no arquivo baixado), `fonte` e `licenca`; `altura` ou `rampa` no
//! piso; `base` e `topo` no muro; `absorcao` e `vida` na abertura e no objeto; `peso` no objeto.
//!
//! A imagem do Mestre ([`Guide`]), se há uma: `"imagem":{"arquivo":"<uuid>","x":0,"y":0,"escala":2540}`, com `x` e `y` em cm e a
//! escala em milésimos de cm por ponto. Só vale o uuid exato e os números dentro dos limites: o resto tranca o desenho. Ela não
//! vai no arquivo baixado.
//!
//! **Nada se perde calado.** A leitura é larga: o que ela não entende, pula. Depois ela escreve o que entendeu e compara com
//! o que veio. Se falta alguma coisa (uma versão mais nova, um campo, um tipo), o desenho abre trancado, só para ver.

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorMake, DoorState, Material, Object, ObjectKind, Opener, OpeningKind, OpeningPart,
    RegionKind, RegionPart, Toughness,
};
use serde_json::{Map as Fields, Value, json};

use crate::drawing::{Drawing, DrawnWall, Gap};
use crate::guide::{FileId, Guide};

/// A versão que este editor escreve.
pub const VERSION: i64 = 1;

/// O maior texto de desenho, em bytes (o teto do banco).
pub const MAX_BYTES: usize = 1024 * 1024;

/// O campo da imagem do Mestre.
const IMAGE: &str = "imagem";

const MATERIALS: [(Material, &str); 6] = [
    (Material::Light, "leve"),
    (Material::Planks, "tabuas"),
    (Material::Reinforced, "reforcada"),
    (Material::Oak, "carvalho"),
    (Material::Metal, "metal"),
    (Material::Glass, "vidro"),
];
const OBJECTS: [(ObjectKind, &str); 8] = [
    (ObjectKind::Chair, "cadeira"),
    (ObjectKind::Table, "mesa"),
    (ObjectKind::OakTable, "mesa-de-carvalho"),
    (ObjectKind::Crate, "caixote"),
    (ObjectKind::BoundChest, "bau-com-ferragens"),
    (ObjectKind::Barrel, "barril"),
    (ObjectKind::Shelf, "estante"),
    (ObjectKind::Statue, "estatua"),
];
const REGIONS: [(RegionKind, &str); 2] = [
    (RegionKind::Floor, "piso"),
    (RegionKind::Difficult, "terreno-dificil"),
];
const KINDS: [(OpeningKind, &str); 2] = [
    (OpeningKind::Door, "porta"),
    (OpeningKind::Window, "janela"),
];
const STATES: [(DoorState, &str); 2] =
    [(DoorState::Open, "aberta"), (DoorState::Closed, "fechada")];
const OPENERS: [(Opener, &str); 2] = [(Opener::Master, "mestre"), (Opener::Everyone, "todos")];

/// Um desenho lido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// O nome que veio no arquivo baixado; o banco não o guarda no texto.
    pub name: Option<String>,
    pub drawing: Drawing,
    /// Tem algo que este editor não conhece: só para ver, e nunca se salva por cima.
    pub locked: bool,
}

/// O texto não é um desenho: nem para ver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

fn word<T: PartialEq>(list: &[(T, &'static str)], v: &T) -> &'static str {
    list.iter().find(|(k, _)| k == v).map_or("", |(_, w)| w)
}

fn read_word<T: Copy>(list: &[(T, &'static str)], v: Option<&Value>) -> Option<T> {
    let text = v?.as_str()?;
    list.iter().find(|(_, w)| *w == text).map(|(k, _)| *k)
}

fn xy(p: Point) -> Value {
    json!([p.x(), p.y()])
}

fn toughness(out: &mut Fields<String, Value>, own: Option<Toughness>) {
    if let Some(own) = own {
        out.insert("absorcao".to_owned(), own.absorption.into());
        out.insert("vida".to_owned(), own.life.into());
    }
}

fn region_value(r: &RegionPart) -> Value {
    let mut out = Fields::new();
    out.insert("tipo".to_owned(), word(&REGIONS, &r.kind).into());
    out.insert(
        "pontos".to_owned(),
        r.points.iter().map(|p| xy(*p)).collect(),
    );
    match r.slope {
        Some(Slope::Flat(z)) => {
            out.insert("altura".to_owned(), z.into());
        }
        Some(Slope::Ramp {
            from,
            z_from,
            to,
            z_to,
        }) => {
            let ramp = json!({ "de": [from.x(), from.y(), z_from], "ate": [to.x(), to.y(), z_to] });
            out.insert("rampa".to_owned(), ramp);
        }
        // o plano só existe no chão montado do que o grupo viu, e nunca num mapa lido
        None | Some(Slope::Plane(_)) => {}
    }
    if let Some(z) = r.ceiling {
        out.insert("teto".to_owned(), z.into());
    }
    Value::Object(out)
}

fn gap_value(g: &Gap) -> Value {
    let (p, make) = (&g.part, &g.part.make);
    let mut out = Fields::new();
    out.insert("em".to_owned(), g.from.into());
    out.insert("largura".to_owned(), g.width.into());
    out.insert("tipo".to_owned(), word(&KINDS, &p.kind).into());
    out.insert("estado".to_owned(), word(&STATES, &p.initial).into());
    out.insert("secreta".to_owned(), p.secret.into());
    out.insert("quem_abre".to_owned(), word(&OPENERS, &p.opener).into());
    out.insert(
        "material".to_owned(),
        word(&MATERIALS, &make.material).into(),
    );
    toughness(&mut out, make.own);
    out.insert("trancada".to_owned(), make.locked.into());
    out.insert("chave".to_owned(), make.key.into());
    Value::Object(out)
}

fn wall_value(w: &DrawnWall) -> Value {
    let mut out = Fields::new();
    out.insert("de".to_owned(), xy(w.a));
    out.insert("ate".to_owned(), xy(w.b));
    out.insert("espessura".to_owned(), w.thickness.into());
    out.insert("tapa".to_owned(), w.hides.into());
    if let Some(z) = w.base {
        out.insert("base".to_owned(), z.into());
    }
    if let Some(z) = w.top {
        out.insert("topo".to_owned(), z.into());
    }
    out.insert(
        "aberturas".to_owned(),
        w.gaps.iter().map(gap_value).collect(),
    );
    Value::Object(out)
}

fn object_value(o: &Object) -> Value {
    let mut out = Fields::new();
    out.insert("tipo".to_owned(), word(&OBJECTS, &o.kind).into());
    out.insert(
        "pontos".to_owned(),
        o.outline.iter().map(|p| xy(*p)).collect(),
    );
    out.insert("altura".to_owned(), o.height.into());
    if let Some(kg) = o.own_weight {
        out.insert("peso".to_owned(), kg.into());
    }
    toughness(&mut out, o.own);
    Value::Object(out)
}

fn guide_value(g: &Guide) -> Value {
    let (x, y) = g.corner();
    json!({ "arquivo": g.file().to_string(), "x": x, "y": y, "escala": g.scale() })
}

fn value(d: &Drawing, name: Option<&str>, guide: Option<&Guide>) -> Value {
    let mut out = Fields::new();
    out.insert("desenho".to_owned(), VERSION.into());
    for (key, text) in [
        ("nome", name),
        ("fonte", d.source.as_deref()),
        ("licenca", d.license.as_deref()),
    ] {
        if let Some(text) = text {
            out.insert(key.to_owned(), text.into());
        }
    }
    out.insert("largura".to_owned(), d.width.into());
    out.insert("altura".to_owned(), d.height.into());
    out.insert(
        "regioes".to_owned(),
        d.regions.iter().map(region_value).collect(),
    );
    out.insert("muros".to_owned(), d.walls.iter().map(wall_value).collect());
    let edge = |&(a, b): &(Point, Point)| json!({ "de": xy(a), "ate": xy(b) });
    out.insert("beiras".to_owned(), d.edges.iter().map(edge).collect());
    out.insert(
        "objetos".to_owned(),
        d.objects.iter().map(object_value).collect(),
    );
    if let Some(g) = guide {
        out.insert(IMAGE.to_owned(), guide_value(g));
    }
    Value::Object(out)
}

/// O texto de um desenho sem a imagem do Mestre, e o resto como estava. Nada, se não há imagem nele. É para o desenho trancado,
/// que não se escreve de novo.
pub fn without_guide(text: &str) -> Option<String> {
    let mut v: Value = serde_json::from_str(text).ok()?;
    v.as_object_mut()?.shift_remove(IMAGE)?;
    Some(v.to_string())
}

/// O texto do desenho. Com nome, é o arquivo que se baixa, sem a imagem do Mestre; sem nome, é o que o banco guarda.
///
/// Quem salva passa pelo [`crate::Editor::text`], que não o dá no desenho trancado.
pub fn write(d: &Drawing, name: Option<&str>) -> String {
    let guide = d.guide.as_ref().filter(|_| name.is_none());
    value(d, name, guide).to_string()
}

fn int(v: Option<&Value>) -> Option<i32> {
    v?.as_i64().and_then(|n| i32::try_from(n).ok())
}

fn count(v: Option<&Value>) -> Option<u32> {
    v?.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn point(v: Option<&Value>) -> Option<Point> {
    match v?.as_array()?.as_slice() {
        [x, y] => Point::new(int(Some(x))?, int(Some(y))?).ok(),
        _ => None,
    }
}

/// O que se leu de uma lista: o que não se entende fica de fora, e a comparação do fim o acusa.
fn list<T>(v: Option<&Value>, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let items = v.and_then(Value::as_array).map(Vec::as_slice);
    items.unwrap_or_default().iter().filter_map(read).collect()
}

fn read_toughness(v: &Value) -> Option<Toughness> {
    Some(Toughness {
        absorption: count(v.get("absorcao"))?,
        life: count(v.get("vida"))?,
    })
}

fn read_slope(v: &Value) -> Option<Slope> {
    if let Some(z) = int(v.get("altura")) {
        return Some(Slope::Flat(z));
    }
    let end = |key: &str| match v.get("rampa")?.get(key)?.as_array()?.as_slice() {
        [x, y, z] => Some((
            Point::new(int(Some(x))?, int(Some(y))?).ok()?,
            int(Some(z))?,
        )),
        _ => None,
    };
    let ((from, z_from), (to, z_to)) = (end("de")?, end("ate")?);
    Some(Slope::Ramp {
        from,
        z_from,
        to,
        z_to,
    })
}

fn read_region(v: &Value) -> Option<RegionPart> {
    Some(RegionPart {
        kind: read_word(&REGIONS, v.get("tipo"))?,
        points: list(v.get("pontos"), |p| point(Some(p))),
        slope: read_slope(v),
        ceiling: int(v.get("teto")),
    })
}

fn read_gap(v: &Value) -> Option<Gap> {
    Some(Gap {
        from: int(v.get("em"))?,
        width: int(v.get("largura"))?,
        part: OpeningPart {
            kind: read_word(&KINDS, v.get("tipo"))?,
            initial: read_word(&STATES, v.get("estado"))?,
            secret: v.get("secreta")?.as_bool()?,
            opener: read_word(&OPENERS, v.get("quem_abre"))?,
            make: DoorMake {
                material: read_word(&MATERIALS, v.get("material"))?,
                own: read_toughness(v),
                locked: v.get("trancada")?.as_bool()?,
                key: v.get("chave")?.as_bool()?,
            },
        },
    })
}

fn read_wall(v: &Value) -> Option<DrawnWall> {
    Some(DrawnWall {
        a: point(v.get("de"))?,
        b: point(v.get("ate"))?,
        thickness: int(v.get("espessura"))?,
        base: int(v.get("base")),
        top: int(v.get("topo")),
        hides: v.get("tapa")?.as_bool()?,
        gaps: list(v.get("aberturas"), read_gap),
    })
}

fn read_object(v: &Value) -> Option<Object> {
    Some(Object {
        kind: read_word(&OBJECTS, v.get("tipo"))?,
        outline: list(v.get("pontos"), |p| point(Some(p))),
        height: int(v.get("altura"))?,
        own_weight: count(v.get("peso")),
        own: read_toughness(v),
    })
}

fn read_guide(v: &Value) -> Option<Guide> {
    let corner = (int(v.get("x"))?, int(v.get("y"))?);
    let file = FileId::read(v.get("arquivo")?.as_str()?)?;
    Guide::new(file, corner, int(v.get("escala"))?)
}

/// Lê o texto de um desenho. O que não se conhece o tranca.
///
/// # Errors
///
/// [`Unreadable`], se o texto não é um desenho: outro formato, sem medidas, ou maior que [`MAX_BYTES`].
pub fn read(text: &str) -> Result<Opened, Unreadable> {
    if text.len() > MAX_BYTES {
        return Err(Unreadable);
    }
    let v: Value = serde_json::from_str(text).map_err(|_| Unreadable)?;
    if !v.get("desenho").is_some_and(Value::is_number) {
        return Err(Unreadable);
    }
    let words = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
    let name = words("nome");
    let drawing = Drawing {
        width: int(v.get("largura")).ok_or(Unreadable)?,
        height: int(v.get("altura")).ok_or(Unreadable)?,
        source: words("fonte"),
        license: words("licenca"),
        regions: list(v.get("regioes"), read_region),
        walls: list(v.get("muros"), read_wall),
        edges: list(v.get("beiras"), |e| {
            Some((point(e.get("de"))?, point(e.get("ate"))?))
        }),
        objects: list(v.get("objetos"), read_object),
        guide: v.get(IMAGE).and_then(read_guide),
    };
    let locked = value(&drawing, name.as_deref(), drawing.guide.as_ref()) != v;
    Ok(Opened {
        name,
        drawing,
        locked,
    })
}
