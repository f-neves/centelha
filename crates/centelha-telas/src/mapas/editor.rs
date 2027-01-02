//! O editor de um mapa do Mestre, sem o navegador: o quadro ao lado do desenho, a lista de erros e o caminho até o banco. As
//! ferramentas são do `centelha-mapas`.
//!
//! **Salvar.** O banco só aceita por cima da versão que se abriu. Quando a resposta se perde, não se sabe se ele gravou: o texto
//! sem resposta vai de novo antes do texto novo (o pedido repetido não faz nada, e devolve a versão). Sem isso, o texto novo
//! iria com a versão antiga, e o banco acusaria outra aba que não existe.

use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorState, Material, Object, ObjectKind, Opener, OpeningKind, RegionKind, RegionPart,
};
use centelha_mapas::board::metres;
use centelha_mapas::edit::{self, Chosen, Refusal, WallLook};
use centelha_mapas::{Board, Drawing, DrawnWall, Gap, Part, Problem, Tool, Warning, objects};
use centelha_supabase::{DrawingFault, DrawingSaved, DrawingsApi, Remote, WholeDrawing};

use crate::{UNREACHABLE_TEXT, escape};

// ------------------------------------------------------------ salvar

/// O mapa no banco, como esta aba o conhece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub id: String,
    pub name: String,
    version: i64,
    /// O texto que foi e ficou sem resposta.
    unsure: Option<String>,
}

/// O que o salvar deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    Saved,
    /// Outra aba salvou antes. Nada se gravou.
    Stale,
    /// O mapa foi apagado.
    Gone,
    /// A sessão acabou. O desenho segue na tela.
    NoSession,
    /// Não deu, com a frase.
    Failed(String),
}

impl Sheet {
    /// O mapa que se acabou de abrir.
    pub fn of(whole: &WholeDrawing) -> Self {
        Self {
            id: whole.row.id.clone(),
            name: whole.row.name.clone(),
            version: whole.row.version,
            unsure: None,
        }
    }

    /// Se há o que salvar. `dirty` diz se a tela difere do último texto confirmado. Com um texto sem resposta, há sempre: o banco
    /// pode tê-lo gravado, mesmo que a tela já tenha voltado ao de antes.
    pub fn unsaved(&self, dirty: bool) -> bool {
        dirty || self.unsure.is_some()
    }

    async fn send(&mut self, api: &impl DrawingsApi, text: &str) -> Kept {
        match api.save_drawing(&self.id, self.version, text).await {
            Remote::Ready(Ok(DrawingSaved::Saved { version, .. })) => {
                self.version = version;
                self.unsure = None;
                Kept::Saved
            }
            Remote::Ready(Ok(DrawingSaved::Stale { .. })) => Kept::Stale,
            Remote::Ready(Err(e)) => match e.fault {
                DrawingFault::Gone => Kept::Gone,
                DrawingFault::Unsure => {
                    self.unsure = Some(text.to_owned());
                    Kept::Failed(e.text)
                }
                _ => Kept::Failed(e.text),
            },
            Remote::NoSession => Kept::NoSession,
            Remote::Unreachable => Kept::Failed(UNREACHABLE_TEXT.to_owned()),
        }
    }

    /// Salva o texto por cima do que se abriu. O que ficou sem resposta vai antes.
    pub async fn save(&mut self, api: &impl DrawingsApi, text: &str) -> Kept {
        if let Some(lost) = self.unsure.clone()
            && lost != text
        {
            let first = self.send(api, &lost).await;
            if first != Kept::Saved {
                return first;
            }
        }
        self.send(api, text).await
    }

    /// Guarda o texto como outro mapa, de `id` novo, e passa a ser ele. A resposta perdida se pede de novo uma vez, com o
    /// mesmo `id`, que não cria dois.
    pub async fn save_as(
        &mut self,
        api: &impl DrawingsApi,
        table: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Kept {
        let mut answer = api.create_drawing(table, id, name, text).await;
        if matches!(&answer, Remote::Ready(Err(e)) if e.fault == DrawingFault::Unsure) {
            answer = api.create_drawing(table, id, name, text).await;
        }
        match answer {
            Remote::Ready(Ok(row)) => {
                *self = Self {
                    id: row.id,
                    name: row.name,
                    version: row.version,
                    unsure: None,
                };
                Kept::Saved
            }
            Remote::Ready(Err(e)) => Kept::Failed(e.text),
            Remote::NoSession => Kept::NoSession,
            Remote::Unreachable => Kept::Failed(UNREACHABLE_TEXT.to_owned()),
        }
    }
}

// ------------------------------------------------------------ os erros

/// A parte num atributo: `muro-3`, `abertura-3-0`.
pub fn part_key(part: Part) -> String {
    match part {
        Part::Region(i) => format!("piso-{i}"),
        Part::Wall(i) => format!("muro-{i}"),
        Part::Gap(w, i) => format!("abertura-{w}-{i}"),
        Part::Edge(i) => format!("beira-{i}"),
        Part::Object(i) => format!("objeto-{i}"),
    }
}

/// A parte de um [`part_key`].
pub fn read_part(key: &str) -> Option<Part> {
    let mut words = key.split('-');
    let kind = words.next()?;
    let mut number = || words.next()?.parse::<usize>().ok();
    match kind {
        "piso" => number().map(Part::Region),
        "muro" => number().map(Part::Wall),
        "abertura" => Some(Part::Gap(number()?, number()?)),
        "beira" => number().map(Part::Edge),
        "objeto" => number().map(Part::Object),
        _ => None,
    }
}

/// Quantas linhas a lista mostra.
const LINES: usize = 20;

/// Os erros e os avisos do desenho. Cada um é um botão que escolhe a parte.
pub fn notes_html(problems: &[Problem], warnings: &[Warning]) -> String {
    let line = |class: &str, part: Option<Part>, text: &str| {
        let text = escape(text);
        match part {
            Some(part) => format!(
                "<li class=\"{class}\"><button type=\"button\" data-parte=\"{}\">{text}</button></li>",
                part_key(part)
            ),
            None => format!("<li class=\"{class}\">{text}</li>"),
        }
    };
    let errors = problems.iter().map(|p| line("erro", p.part, &p.text()));
    let hints = warnings.iter().map(|w| match *w {
        Warning::Chink { wall, .. } => line(
            "vazio",
            Some(Part::Wall(wall)),
            "Há uma fresta entre este muro e o vizinho.",
        ),
        Warning::OffFloor(i) => line(
            "vazio",
            Some(Part::Wall(i)),
            "Este muro está fora de todo piso.",
        ),
        Warning::SecretShows(w, g) => line(
            "erro",
            Some(Part::Gap(w, g)),
            "O grupo perceberia esta porta secreta: ela não some dentro da parede. Ponha-a no meio de um muro, longe das pontas.",
        ),
        Warning::ObjectOnWall { object, .. } => line(
            "vazio",
            Some(Part::Object(object)),
            "Este objeto está em cima de um muro, de uma porta ou de uma janela.",
        ),
        Warning::WallOverCeiling(i) => line(
            "vazio",
            Some(Part::Wall(i)),
            "O topo deste muro passa do teto.",
        ),
        Warning::ObjectOverCeiling(i) => line(
            "vazio",
            Some(Part::Object(i)),
            "Este objeto não cabe debaixo do teto.",
        ),
        Warning::CeilingUnderFloor { region, .. } => line(
            "vazio",
            Some(Part::Region(region)),
            "O teto deste piso está baixo demais para outro piso que ele cobre.",
        ),
    });
    let mut all: Vec<String> = errors.chain(hints).collect();
    let rest = all.len().saturating_sub(LINES);
    all.truncate(LINES);
    if rest > 0 {
        all.push(format!("<li>E mais {rest}.</li>"));
    }
    if problems.is_empty() {
        all.insert(0, "<li>Este mapa já serve para um combate.</li>".to_owned());
    }
    format!("<ul>{}</ul>", all.concat())
}

// ------------------------------------------------------------ o quadro ao lado

const MATERIALS: [(Material, &str, &str); 6] = [
    (Material::Light, "leve", "Madeira leve"),
    (Material::Planks, "tabuas", "Tábuas"),
    (Material::Reinforced, "reforcada", "Reforçada"),
    (Material::Oak, "carvalho", "Carvalho"),
    (Material::Metal, "metal", "Metal"),
    (Material::Glass, "vidro", "Vidro"),
];

/// Os campos do quadro. O nome de cada um é o `data-campo` dele.
fn select<T: PartialEq>(field: &str, label: &str, now: &T, all: &[(T, &str, &str)]) -> String {
    let options: String = all
        .iter()
        .map(|(v, key, text)| {
            let on = if v == now { " selected" } else { "" };
            format!("<option value=\"{key}\"{on}>{text}</option>")
        })
        .collect();
    format!("<label>{label} <select data-campo=\"{field}\">{options}</select></label>")
}

fn number(field: &str, label: &str, cm: Option<i32>) -> String {
    let value = cm.map_or_else(String::new, |cm| {
        let text = metres(f64::from(cm));
        text.trim_end_matches(" m").to_owned()
    });
    format!(
        "<label>{label} (m) <input type=\"text\" inputmode=\"decimal\" size=\"6\" data-campo=\"{field}\" value=\"{value}\"></label>"
    )
}

fn check(field: &str, label: &str, on: bool) -> String {
    let on = if on { " checked" } else { "" };
    format!(
        "<label class=\"chk\"><input type=\"checkbox\" data-campo=\"{field}\"{on}> {label}</label>"
    )
}

fn button(act: &str, text: &str) -> String {
    format!("<button type=\"button\" class=\"btn mini\" data-faz=\"{act}\">{text}</button>")
}

const KINDS: [(OpeningKind, &str, &str); 2] = [
    (OpeningKind::Door, "porta", "Porta"),
    (OpeningKind::Window, "janela", "Janela"),
];
const STATES: [(DoorState, &str, &str); 2] = [
    (DoorState::Closed, "fechada", "Fechada"),
    (DoorState::Open, "aberta", "Aberta"),
];
const OPENERS: [(Opener, &str, &str); 2] = [
    (Opener::Everyone, "todos", "Todos"),
    (Opener::Master, "mestre", "Só o Mestre"),
];

/// A forma do piso: sem altura própria, um nível ou uma rampa.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Plain,
    Level,
    Ramp,
}

const SHAPES: [(Shape, &str, &str); 3] = [
    (Shape::Plain, "plano", "A de baixo"),
    (Shape::Level, "nivel", "Um nível"),
    (Shape::Ramp, "rampa", "Uma rampa"),
];

fn shape_of(slope: Option<Slope>) -> Shape {
    match slope {
        None => Shape::Plain,
        Some(Slope::Ramp { .. }) => Shape::Ramp,
        Some(_) => Shape::Level,
    }
}

/// O teto dos pisos escolhidos. Com tetos diferentes, o campo fica vazio e diz por quê. Sem piso nenhum, nada.
fn ceiling_html<'a>(floors: impl Iterator<Item = &'a RegionPart>) -> String {
    let mut floors = floors.filter(|r| edit::takes_ceiling(r));
    let Some(first) = floors.next().map(|r| r.ceiling) else {
        return String::new();
    };
    let same = floors.all(|r| r.ceiling == first);
    let note = if same {
        "O teto se mede do nível 0, como a altura. Vazio, o lugar é aberto."
    } else {
        "Os pisos escolhidos têm tetos diferentes. O que você escrever vale para todos."
    };
    number("teto", "Teto", first.filter(|_| same)) + &format!("<p class=\"nota-mini\">{note}</p>")
}

fn floor_html(r: &RegionPart) -> String {
    let slope = r.slope;
    let mut out = select("forma", "Altura", &shape_of(slope), &SHAPES);
    match slope {
        Some(Slope::Flat(z)) => out.push_str(&number("altura", "Do nível", Some(z))),
        Some(Slope::Ramp { z_from, z_to, .. }) => {
            out.push_str(&number("rampa-de", "No começo", Some(z_from)));
            out.push_str(&number("rampa-ate", "No fim", Some(z_to)));
        }
        _ => {}
    }
    out.push_str("<p class=\"nota-mini\">Um fosso tem altura negativa. Onde dois pisos se cobrem, vale o de cima.</p>");
    out.push_str(&ceiling_html(std::iter::once(r)));
    out.push_str(&button("por-cima", "Pôr por cima"));
    out
}

fn gap_html(g: &Gap) -> String {
    let (p, make) = (&g.part, &g.part.make);
    // a porta secreta é sempre uma porta, e começa fechada
    let open = if p.secret {
        String::new()
    } else {
        let kind = select("tipo", "Tipo", &p.kind, &KINDS);
        kind + &select("estado", "Começa", &p.initial, &STATES)
    };
    let secret = if p.kind == OpeningKind::Door {
        check("secreta", "Secreta: o grupo vê um muro", p.secret)
    } else {
        String::new()
    };
    [
        number("largura", "Largura", Some(g.width)),
        open,
        secret,
        select("quem-abre", "Quem abre", &p.opener, &OPENERS),
        select("material", "Material", &make.material, &MATERIALS),
        check("trancada", "Trancada", make.locked),
        check("chave", "Tem chave", make.key),
    ]
    .concat()
}

fn wall_html(w: &DrawnWall) -> String {
    format!(
        "<p>Comprimento: {}.</p>{}{}{}{}<p class=\"nota-mini\">Sem base, ele vem do chão. Sem topo, vai até o teto.</p>",
        metres(w.length().round()),
        number("espessura", "Espessura", Some(w.thickness)),
        number("base", "Base", w.base),
        number("topo", "Topo", w.top),
        check("tapa", "Tapa a visão", w.hides),
    )
}

const OBJECTS: [(ObjectKind, &str, &str); 8] = [
    (ObjectKind::Table, "mesa", "Mesa"),
    (ObjectKind::OakTable, "mesa-de-carvalho", "Mesa de carvalho"),
    (ObjectKind::Chair, "cadeira", "Cadeira"),
    (ObjectKind::Crate, "caixote", "Caixote ou baú"),
    (
        ObjectKind::BoundChest,
        "bau-com-ferragens",
        "Baú com ferragens",
    ),
    (ObjectKind::Barrel, "barril", "Barril"),
    (ObjectKind::Shelf, "estante", "Estante"),
    (ObjectKind::Statue, "estatua", "Estátua"),
];

pub(crate) fn object_name(kind: ObjectKind) -> &'static str {
    OBJECTS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map_or("Objeto", |(_, _, name)| *name)
}

/// O quadro do objeto novo, com a ferramenta dele na mão e nada escolhido.
pub fn new_object_html(kind: ObjectKind) -> String {
    format!(
        "<h3>Objeto novo</h3>{}<p class=\"nota-mini\">Cada clique no mapa põe um.</p><div class=\"bloco-acoes\">{}</div>",
        select("objeto-novo", "Tipo", &kind, &OBJECTS),
        button("girar", "Girar"),
    )
}

fn object_html(o: &Object) -> String {
    let size = objects::size(o).map_or_else(
        || "<p class=\"nota-mini\">Este objeto tem um contorno próprio, e a medida dele não se muda aqui.</p>".to_owned(),
        |(w, h)| number("largura", "Largura", Some(w)) + &number("comprimento", "Comprimento", Some(h)),
    );
    let own = if o.own.is_some() || o.own_weight.is_some() {
        "<p class=\"nota-mini\">Ele tem peso, Absorção ou Vida próprios. Trocar o tipo os tira.</p>"
    } else {
        ""
    };
    [
        select("tipo", "Tipo", &o.kind, &OBJECTS).as_str(),
        &size,
        &number("altura", "Altura", Some(o.height)),
        own,
    ]
    .concat()
}

/// O nome da parte, para o título do quadro.
fn title(d: &Drawing, part: Part) -> &'static str {
    match part {
        Part::Region(i) => match d.regions.get(i).map(|r| r.kind) {
            Some(RegionKind::Difficult) => "Terreno difícil",
            _ => match shape_of(d.regions.get(i).and_then(|r| r.slope)) {
                Shape::Plain => "Piso",
                Shape::Level => "Nível",
                Shape::Ramp => "Rampa",
            },
        },
        Part::Wall(_) => "Muro",
        Part::Gap(w, i) => match d.walls.get(w).and_then(|w| w.gaps.get(i)) {
            Some(g) if g.part.secret => "Porta secreta",
            Some(g) if g.part.kind == OpeningKind::Window => "Janela",
            _ => "Porta",
        },
        Part::Edge(_) => "Beira",
        Part::Object(i) => d.objects.get(i).map_or("Objeto", |o| object_name(o.kind)),
    }
}

/// O quadro ao lado: o que está escolhido e o que se muda nele. Sem escolha, o tamanho do mapa.
pub fn panel_html(d: &Drawing, chosen: &Chosen, locked: bool) -> String {
    let first = chosen.first().copied();
    let Some(part) = first else {
        let fields = [
            number("mapa-largura", "Largura", Some(d.width)),
            number("mapa-altura", "Altura", Some(d.height)),
        ]
        .concat();
        let gaps: usize = d.walls.iter().map(|w| w.gaps.len()).sum();
        let covered = d.regions.iter().filter(|r| r.ceiling.is_some()).count();
        let covered = match covered {
            0 => String::new(),
            n => format!(" Com teto: {n}."),
        };
        let count = format!(
            "<p class=\"nota-mini\">Pisos e terrenos: {}.{covered} Muros: {}. Portas e janelas: {gaps}. Objetos: {}.</p>",
            d.regions.len(),
            d.walls.len(),
            d.objects.len(),
        );
        return format!(
            "<h3>O mapa</h3>{}{count}",
            if locked { "" } else { &fields }
        );
    };
    if chosen.len() > 1 {
        let acts = if locked {
            String::new()
        } else {
            let floors = chosen.iter().filter_map(|p| match p {
                Part::Region(i) => d.regions.get(*i),
                _ => None,
            });
            ceiling_html(floors) + &acts_html(true)
        };
        return format!("<h3>{} partes escolhidas</h3>{acts}", chosen.len());
    }
    let name = title(d, part);
    if locked {
        return format!("<h3>{name}</h3>");
    }
    let (fields, whole) = match part {
        Part::Gap(w, i) => {
            let gap = d.walls.get(w).and_then(|w| w.gaps.get(i));
            (gap.map(gap_html), false)
        }
        Part::Wall(i) => (d.walls.get(i).map(wall_html), true),
        Part::Region(i) => {
            let html = d.regions.get(i).map(|r| match r.kind {
                RegionKind::Floor => floor_html(r),
                RegionKind::Difficult => ceiling_html(std::iter::once(r)),
            });
            (html, true)
        }
        Part::Edge(_) => {
            let about = "<p class=\"nota-mini\">A beira barra a passagem, como um parapeito, e não tapa a visão.</p>";
            (Some(about.to_owned()), true)
        }
        Part::Object(i) => (d.objects.get(i).map(object_html), true),
    };
    format!(
        "<h3>{name}</h3>{}{}",
        fields.unwrap_or_default(),
        acts_html(whole)
    )
}

/// Os botões do que está escolhido. A abertura sozinha só se apaga: ela anda com o muro.
fn acts_html(whole: bool) -> String {
    let mut out = String::from("<div class=\"bloco-acoes\">");
    if whole {
        out.push_str(&button("copiar", "Copiar"));
        out.push_str(&button("girar", "Girar"));
    }
    out.push_str(&button("apagar", "Apagar"));
    out.push_str("</div>");
    out
}

// ------------------------------------------------------------ o que se escreve no quadro

const BAD_NUMBER: &str = "Escreva a medida em metros, como 1,5.";

/// Os metros que a pessoa escreveu, em cm: `1,5`, `1.5` ou `1,5 m`.
pub fn read_metres(text: &str) -> Option<i32> {
    let text = text.trim().trim_end_matches('m').trim_end();
    let plain = |c: char| c.is_ascii_digit() || c == ',' || c == '.';
    if text.is_empty() || !text.chars().all(plain) {
        return None;
    }
    let value: f64 = text.replace(',', ".").parse().ok()?;
    let cm = (value * 100.0).round();
    // até 10 km: cabe no i32
    #[allow(clippy::cast_possible_truncation)]
    (0.0..=1e6).contains(&cm).then_some(cm as i32)
}

/// A altura, que pode ser negativa: `-1,5`.
pub fn read_height(text: &str) -> Option<i32> {
    let text = text.trim();
    match text.strip_prefix(['-', '−']) {
        Some(rest) => read_metres(rest).map(|cm| -cm),
        None => read_metres(text),
    }
}

/// O valor de um campo que mudou no quadro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change<'a> {
    pub field: &'a str,
    pub value: &'a str,
    pub checked: bool,
}

fn pick<T: Copy>(all: &[(T, &str, &str)], key: &str) -> Option<T> {
    all.iter().find(|(_, k, _)| *k == key).map(|(v, ..)| *v)
}

/// A abertura com o campo mudado. Trocar o material ou o tipo volta à resistência de costume.
fn changed_gap(mut g: Gap, c: Change<'_>) -> Option<Gap> {
    let (p, value) = (&mut g.part, c.value);
    match c.field {
        "largura" => {
            // cresce e encolhe pelo meio
            let width = read_metres(value)?;
            g.from = (g.from - (width - g.width) / 2).max(0);
            g.width = width;
        }
        "tipo" => {
            p.kind = pick(&KINDS, value)?;
            p.make = centelha_grid::map::DoorMake::usual(p.kind);
        }
        "estado" => p.initial = pick(&STATES, value)?,
        "secreta" => {
            p.secret = c.checked;
            // só a porta fechada se esconde
            if c.checked {
                p.initial = DoorState::Closed;
            }
        }
        "quem-abre" => p.opener = pick(&OPENERS, value)?,
        "material" => {
            p.make.material = pick(&MATERIALS, value)?;
            p.make.own = None;
        }
        "trancada" => {
            p.make.locked = c.checked;
            // trancada, ela começa fechada
            if c.checked {
                p.initial = DoorState::Closed;
            }
        }
        "chave" => p.make.key = c.checked,
        _ => return None,
    }
    Some(g)
}

/// A altura do piso com o campo mudado. O nível que vira rampa sobe até a altura que tinha, e a rampa que vira nível fica na do
/// alto.
fn changed_slope(
    points: &[centelha_grid::Point],
    now: Option<Slope>,
    c: Change<'_>,
) -> Option<Option<Slope>> {
    let z = match now {
        Some(Slope::Flat(z)) => z,
        Some(Slope::Ramp { z_from, z_to, .. }) => z_from.max(z_to),
        _ => edit::LEVEL,
    };
    let to = match (c.field, now) {
        ("forma", _) => match pick(&SHAPES, c.value)? {
            Shape::Plain => None,
            Shape::Level => Some(Slope::Flat(z)),
            Shape::Ramp => Some(edit::ramp_over(points, 0, z)?),
        },
        ("altura", Some(Slope::Flat(_))) => Some(Slope::Flat(read_height(c.value)?)),
        (
            "rampa-de" | "rampa-ate",
            Some(Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            }),
        ) => {
            let z = read_height(c.value)?;
            let (z_from, z_to) = if c.field == "rampa-de" {
                (z, z_to)
            } else {
                (z_from, z)
            };
            Some(Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            })
        }
        _ => return None,
    };
    Some(to)
}

/// A altura escrita, ou nenhuma, com o campo vazio.
fn read_level(text: &str) -> Option<Option<i32>> {
    if text.trim().is_empty() {
        Some(None)
    } else {
        read_height(text).map(Some)
    }
}

fn changed_wall(w: &DrawnWall, c: Change<'_>) -> Option<WallLook> {
    let mut look = WallLook {
        thickness: w.thickness,
        base: w.base,
        top: w.top,
        hides: w.hides,
    };
    match c.field {
        "espessura" => look.thickness = read_metres(c.value)?,
        "base" => look.base = read_level(c.value)?,
        "topo" => look.top = read_level(c.value)?,
        "tapa" => look.hides = c.checked,
        _ => return None,
    }
    Some(look)
}

/// O objeto com o campo mudado, ou a frase da recusa.
fn changed_object(o: &Object, c: Change<'_>) -> Result<Object, &'static str> {
    let cm = || read_metres(c.value).ok_or(BAD_NUMBER);
    let to = match (c.field, objects::size(o)) {
        ("tipo", _) => objects::retyped(o, pick(&OBJECTS, c.value).ok_or(BAD_NUMBER)?),
        ("largura", Some((_, h))) => objects::resized(o, (cm()?, h)),
        ("comprimento", Some((w, _))) => objects::resized(o, (w, cm()?)),
        ("altura", _) => objects::raised(o, cm()?),
        _ => return Err(BAD_NUMBER),
    };
    to.map_err(Refusal::text)
}

/// Aplica no quadro o campo que a pessoa mudou.
///
/// # Errors
///
/// A frase: a medida que não se lê, ou a recusa do editor.
pub fn apply(board: &mut Board, c: Change<'_>) -> Result<(), &'static str> {
    let d = board.editor().drawing();
    let done = match (c.field, board.chosen().first().copied()) {
        ("mapa-largura", _) => {
            let (width, height) = (read_metres(c.value).ok_or(BAD_NUMBER)?, d.height);
            board.resize(width, height)
        }
        ("mapa-altura", _) => {
            let (width, height) = (d.width, read_metres(c.value).ok_or(BAD_NUMBER)?);
            board.resize(width, height)
        }
        ("guia-distancia", _) => board.scale_guide(read_metres(c.value).ok_or(BAD_NUMBER)?),
        ("objeto-novo", _) => board.take(Tool::Object(pick(&OBJECTS, c.value).ok_or(BAD_NUMBER)?)),
        ("teto", _) => board.set_ceiling(read_level(c.value).ok_or(BAD_NUMBER)?),
        (_, Some(Part::Object(i))) => {
            let now = d.objects.get(i).ok_or(Refusal::Missing.text())?;
            let to = changed_object(now, c)?;
            board.set_object(i, to)
        }
        (_, Some(Part::Gap(w, i))) => {
            let now = d.walls.get(w).and_then(|w| w.gaps.get(i)).copied();
            let to = now.and_then(|g| changed_gap(g, c)).ok_or(BAD_NUMBER)?;
            board.set_opening(w, i, to)
        }
        (_, Some(Part::Wall(i))) => {
            let now = d.walls.get(i).and_then(|w| changed_wall(w, c));
            board.set_wall(i, now.ok_or(BAD_NUMBER)?)
        }
        (_, Some(part @ Part::Region(i))) => {
            let now = d.regions.get(i);
            let to = now.and_then(|r| changed_slope(&r.points, r.slope, c));
            board.set_slope(part, to.ok_or(BAD_NUMBER)?)
        }
        _ => Ok(()),
    };
    done.map_err(Refusal::text)
}
