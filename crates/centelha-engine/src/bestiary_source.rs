//! A validação da fonte da criatura (port de `scripts/criatura-schema.mjs` e
//! `scripts/regras-poder-criatura.mjs`, e de `validarFonte`, `validarRascunho`
//! e `paraJson` de `src/lib/bestia-editor.ts`): o contrato que o editor do
//! bestiário aplica antes de salvar, copiar ou calcular.
//!
//! [`SourceContract::validate_source`] devolve a fonte **na ordem das chaves do
//! contrato** (como o Zod a devolve) ou todos os problemas, cada um com o
//! caminho e a mensagem. A mensagem é a do Zod em inglês para a forma (`Required`,
//! `Expected string, received number`, `Unrecognized key(s) in object: 'x'`) e a
//! escrita no contrato, em português, para as regras (`corpo exige massa ou
//! semMassa`, as dos poderes). O site atual mostra a lista de problemas do Zod
//! em JSON, na tela do editor; o texto de cada mensagem é este.
//!
//! O contrato é código nosso (o núcleo em `zod_like` e as expressões
//! em [`crate::js_regex`]); os catálogos que o contrato lê (as Artes, os
//! Efeitos e o vocabulário de elementos) chegam em [`SourceCatalogs`].

use std::sync::OnceLock;

use serde_json::{Map, Value};

use crate::bestiary_editor::draft_gaps;
use crate::js;
use crate::js_regex::Regex;
use crate::sheet::value::is_js_space;
pub use crate::zod_like::{Issue, PathKey};
use crate::zod_like::{NumCheck, Refine, RefineCtx, Schema, StrCheck};

// ------------------------------------------------------------ os catálogos

/// O que o contrato lê dos dados: os ids das Artes e dos Efeitos e as palavras
/// do vocabulário de elementos (as do dano, além de `fenomeno`, `eletricidade`
/// e `nao-se-aplica`), todos na ordem dos arquivos.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceCatalogs {
    pub art_ids: Vec<String>,
    pub effect_ids: Vec<String>,
    pub element_words: Vec<String>,
}

impl SourceCatalogs {
    /// Monta os catálogos dos tipos lidos pelo `centelha-data` (as Artes, os
    /// Efeitos e o vocabulário de elementos), na ordem dos arquivos.
    pub fn from_catalogs(
        arts: &[centelha_data::Art],
        effects: &[centelha_data::Effect],
        vocabulary: &centelha_data::ElementVocabulary,
    ) -> Self {
        SourceCatalogs {
            art_ids: arts.iter().map(|a| a.id.clone()).collect(),
            effect_ids: effects.iter().map(|e| e.id.clone()).collect(),
            element_words: vocabulary.words().into_iter().map(str::to_owned).collect(),
        }
    }

    /// Lê os três arquivos (`artes.json`, `efeitos.json`, `elementos-vocab.json`) do texto.
    pub fn from_json(arts: &str, effects: &str, element_vocab: &str) -> Result<Self, String> {
        let ids = |text: &str, what: &str| -> Result<Vec<String>, String> {
            let v: Value = serde_json::from_str(text).map_err(|e| format!("{what}: {e}"))?;
            v.as_array()
                .ok_or_else(|| format!("{what}: esperava uma lista"))?
                .iter()
                .map(|x| {
                    x.get("id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .ok_or_else(|| format!("{what}: item sem id"))
                })
                .collect()
        };
        let vocab: Value =
            serde_json::from_str(element_vocab).map_err(|e| format!("elementos-vocab: {e}"))?;
        let element_words = vocab
            .get("grupos")
            .and_then(Value::as_array)
            .ok_or("elementos-vocab: sem grupos")?
            .iter()
            .flat_map(|g| {
                g.get("palavras")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .map(|w| {
                w.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "elementos-vocab: palavra que não é texto".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(SourceCatalogs {
            art_ids: ids(arts, "artes")?,
            effect_ids: ids(effects, "efeitos")?,
            element_words,
        })
    }
}

// ------------------------------------------------------------ as expressões

fn cached(cell: &'static OnceLock<Regex>, source: &str, text: &str) -> bool {
    cell.get_or_init(|| Regex::new(source, "")).is_match(text)
}

fn is_id(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    cached(&R, "^[a-z0-9]+(-[a-z0-9]+)*$", text)
}

fn is_arsenal_ref(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    cached(&R, "^[ae]:[a-z0-9-]+$", text)
}

fn is_dice(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    cached(&R, r"^\d+d6([+-]\d+)?$", text)
}

// ------------------------------------------------------------ o contrato

fn text() -> Schema {
    Schema::Str(vec![])
}
fn trimmed_min1() -> Schema {
    Schema::Str(vec![StrCheck::Trim, StrCheck::Min(1)])
}
fn id() -> Schema {
    Schema::Str(vec![StrCheck::Regex(is_id)])
}
fn number() -> Schema {
    Schema::Num(vec![])
}
fn integer() -> Schema {
    Schema::Num(vec![NumCheck::Int])
}
fn non_neg() -> Schema {
    Schema::Num(vec![NumCheck::Int, NumCheck::Min(0.0, true)])
}
/// `z.number().min(0)`: real, não negativo (o alcance em metros).
fn non_neg_real() -> Schema {
    Schema::Num(vec![NumCheck::Finite, NumCheck::Min(0.0, true)])
}
fn non_neg_max(max: f64) -> Schema {
    Schema::Num(vec![
        NumCheck::Int,
        NumCheck::Min(0.0, true),
        NumCheck::Max(max),
    ])
}
fn step_number() -> Schema {
    Schema::Num(vec![NumCheck::Finite, NumCheck::Min(0.0, true)])
}
fn boolean() -> Schema {
    Schema::Bool
}
fn en(values: &[&str]) -> Schema {
    Schema::Enum(values.iter().map(|v| (*v).to_owned()).collect())
}
fn lit(v: Value) -> Schema {
    Schema::Lit(v)
}
fn opt(s: Schema) -> Schema {
    Schema::Optional(Box::new(s))
}
fn nullable(s: Schema) -> Schema {
    Schema::Nullable(Box::new(s))
}
fn array(s: Schema) -> Schema {
    Schema::Arr {
        item: Box::new(s),
        min: 0,
    }
}
fn array_min1(s: Schema) -> Schema {
    Schema::Arr {
        item: Box::new(s),
        min: 1,
    }
}
fn record(key: Schema, value: Schema) -> Schema {
    Schema::Record {
        key: Box::new(key),
        value: Box::new(value),
    }
}
fn obj(fields: &[(&str, Schema)]) -> Schema {
    Schema::Obj(
        fields
            .iter()
            .map(|(k, s)| ((*k).to_owned(), s.clone()))
            .collect(),
    )
}
fn refine(s: Schema, f: Refine) -> Schema {
    Schema::Refined(Box::new(s), f)
}

/// `.partial()`: todo campo opcional.
fn partial(s: Schema) -> Schema {
    match s {
        Schema::Obj(fields) => Schema::Obj(fields.into_iter().map(|(k, f)| (k, opt(f))).collect()),
        other => other,
    }
}

/// `.required()`: a opção sai de cada campo.
fn required(s: Schema) -> Schema {
    fn unwrap(f: Schema) -> Schema {
        match f {
            Schema::Optional(inner) => unwrap(*inner),
            other => other,
        }
    }
    match s {
        Schema::Obj(fields) => {
            Schema::Obj(fields.into_iter().map(|(k, f)| (k, unwrap(f))).collect())
        }
        other => other,
    }
}

/// `.extend({...})`: troca o campo no lugar em que ele estava, ou acrescenta no fim.
fn extend(s: Schema, more: &[(&str, Schema)]) -> Schema {
    let Schema::Obj(mut fields) = s else {
        return s;
    };
    for (k, f) in more {
        match fields.iter_mut().find(|(name, _)| name == k) {
            Some(slot) => slot.1 = f.clone(),
            None => fields.push(((*k).to_owned(), f.clone())),
        }
    }
    Schema::Obj(fields)
}

fn key(k: &str) -> PathKey {
    PathKey::Key(k.to_owned())
}

fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn is_true(v: Option<&Value>) -> bool {
    v == Some(&Value::Bool(true))
}

fn body_needs_mass(c: &Value, ctx: &mut RefineCtx<'_>) {
    if !(c.get("massa").is_some() || is_true(c.get("semMassa"))) {
        ctx.add(&[key("massa")], "corpo exige massa ou semMassa");
    }
}

fn body_mass_and_volume(c: &Value, ctx: &mut RefineCtx<'_>) {
    if is_true(c.get("semMassa")) != c.get("volume").is_some() {
        ctx.add(
            &[key("volume")],
            "semMassa e volume devem ser declarados juntos",
        );
    }
}

fn movement_not_empty(d: &Value, ctx: &mut RefineCtx<'_>) {
    if d.as_object().is_none_or(Map::is_empty) {
        ctx.add(&[], "deslocamento precisa declarar ao menos um meio");
    }
}

fn form_movement_not_empty(d: &Value, ctx: &mut RefineCtx<'_>) {
    if d.as_object().is_none_or(Map::is_empty) {
        ctx.add(
            &[],
            "deslocamento da forma precisa declarar ao menos um meio",
        );
    }
}

fn weakness_duration(f: &Value, ctx: &mut RefineCtx<'_>) {
    if (str_of(f, "forma") == Some("interrompe")) != f.get("duracao").is_some() {
        ctx.add(
            &[],
            "interrompe pede a duração, e não se regenera não a tem",
        );
    }
}

fn physiology_breath(f: &Value, ctx: &mut RefineCtx<'_>) {
    if !(f.get("respiracao").is_some() || f.get("tipoCorpo").is_some()) {
        ctx.add(&[key("respiracao")], "Required");
    }
}

const EIGHT: [&str; 8] = [
    "ativacao",
    "duracao",
    "alcance",
    "area",
    "efeito",
    "dano",
    "resistencia",
    "limiteDeUso",
];

fn special_ability_rules(h: &Value, ctx: &mut RefineCtx<'_>) {
    let class = str_of(h, "classe");
    if class == Some("regra da ficha") {
        for k in EIGHT {
            let filled = h
                .get(k)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim_matches(is_js_space).is_empty());
            if !filled {
                ctx.add(&[key(k)], "regra da ficha exige os oito campos preenchidos");
            }
        }
    }
    if class == Some("livro") {
        for k in EIGHT {
            if h.get(k).is_some() {
                ctx.add(
                    &[key(k)],
                    "campo de efeito próprio não pertence à classe livro",
                );
            }
        }
    }
    if class != Some("livro") {
        for k in ["regra", "tecnica", "arte", "texto"] {
            if h.get(k).is_some() {
                ctx.add(&[key(k)], "referência ao livro exige classe livro");
            }
        }
    }
    if class == Some("sem regra ainda") {
        let effect = h
            .get("efeito")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim_matches(is_js_space).is_empty());
        if !effect {
            ctx.add(&[key("efeito")], "sem regra ainda exige efeito");
        }
        for k in EIGHT.iter().filter(|k| **k != "efeito") {
            if h.get(*k).is_some() {
                ctx.add(&[key(k)], "sem regra ainda guarda somente efeito");
            }
        }
    }
}

fn forms_mark() -> Schema {
    Schema::Union(vec![lit(Value::from("todas")), array_min1(id())])
}

/// `estruturaCriatura`: o contrato sem as regras que cruzam campos.
#[expect(
    clippy::too_many_lines,
    reason = "port de função grande do TypeScript: a mesma forma da fonte deixa a paridade legível"
)]
fn structure(cat: &SourceCatalogs) -> Schema {
    let size = en(&[
        "minusculo",
        "miudo",
        "pequeno",
        "medio",
        "grande",
        "enorme",
        "imenso",
        "colossal",
    ]);
    let armor_profile = en(&["rigida", "couro", "mole"]);
    let body = obj(&[
        ("postura", text()),
        ("apoio", en(&["bipede", "quadrupede", "outro"])),
        ("altura", number()),
        ("largura", number()),
        ("profundidade", nullable(number())),
        ("comprimento", nullable(number())),
        ("comprimentoSemCauda", opt(number())),
        ("envergadura", opt(number())),
        ("caudaGrossa", opt(boolean())),
        ("massa", opt(number())),
        ("semMassa", opt(lit(Value::Bool(true)))),
        ("volume", opt(number())),
        ("naoErgue", opt(lit(Value::Bool(true)))),
        ("area", number()),
        ("posturaDoTamanho", trimmed_min1()),
        (
            "segundoTamanho",
            opt(obj(&[
                ("area", number()),
                ("posturaDoTamanho", trimmed_min1()),
                ("tamanhoEscolhido", opt(size.clone())),
            ])),
        ),
        ("tamanhoEscolhido", opt(size.clone())),
        ("linhaPV", opt(en(&["acima", "abaixo"]))),
        ("cargaMedida", opt(number())),
        ("linhaPVMotivo", opt(trimmed_min1())),
    ]);
    let specialties = record(
        id(),
        array(obj(&[
            ("foco", text()),
            ("valor", non_neg()),
            ("origem", en(&["natural", "livro"])),
        ])),
    );
    let step = obj(&[
        ("batalha", step_number()),
        ("arranque", opt(step_number())),
        ("corrida", opt(step_number())),
    ]);
    let movement = refine(
        obj(&[
            ("terra", opt(required(step.clone()))),
            ("voo", opt(step.clone())),
            ("nado", opt(step.clone())),
            ("escavacao", opt(step.clone())),
            ("escalada", opt(step.clone())),
        ]),
        movement_not_empty,
    );
    let form_movement = refine(
        obj(&[
            ("terra", opt(nullable(step.clone()))),
            ("voo", opt(nullable(step.clone()))),
            ("nado", opt(nullable(step.clone()))),
            ("escavacao", opt(nullable(step.clone()))),
            ("escalada", opt(nullable(step))),
        ]),
        form_movement_not_empty,
    );
    let equipment = obj(&[
        (
            "arsenal",
            array(obj(&[(
                "ref",
                Schema::Str(vec![StrCheck::Regex(is_arsenal_ref)]),
            )])),
        ),
        (
            "armaduras",
            array(obj(&[("base", id()), ("vestida", boolean())])),
        ),
        ("veneno", opt(trimmed_min1())),
    ]);
    let natural_attack = obj(&[
        ("nome", text()),
        ("parte", id()),
        ("habilidade", opt(en(&["disparo", "atirador", "arremesso"]))),
        (
            "classe",
            en(&[
                "leve",
                "media",
                "pesada",
                "haste",
                "haste-media",
                "haste-guerra",
                "distancia",
                "arremesso",
            ]),
        ),
        (
            "pgr",
            Schema::Tuple(vec![non_neg(), lit(Value::from(1)), non_neg()]),
        ),
        (
            "dado",
            nullable(Schema::Str(vec![StrCheck::Regex(is_dice)])),
        ),
        (
            "multiplicadorForca",
            Schema::Union(vec![
                lit(Value::from(0)),
                lit(Value::from(1)),
                lit(Value::from(2)),
            ]),
        ),
        (
            "tipoDano",
            Schema::Enum(
                cat.element_words
                    .iter()
                    .cloned()
                    .chain(["fenomeno", "eletricidade", "nao-se-aplica"].map(str::to_owned))
                    .collect(),
            ),
        ),
        ("nivelPerfuracao", nullable(non_neg())),
        ("acerto", integer()),
        ("bloqueiaComoArma", nullable(integer())),
        ("justificativa", opt(trimmed_min1())),
        ("alcance", opt(non_neg_real())),
    ]);
    let weapon_attack = obj(&[
        ("nome", text()),
        ("arma", id()),
        ("justificativa", opt(trimmed_min1())),
        ("tamanho", opt(size.clone())),
        ("alcance", opt(non_neg_real())),
    ]);
    let attack = Schema::Union(vec![weapon_attack, natural_attack]);
    let mut ability_fields: Vec<(&str, Schema)> = vec![
        (
            "categoria",
            opt(en(&[
                "substancia",
                "inato",
                "sobrenatural",
                "magia",
                "milagre",
            ])),
        ),
        ("nome", text()),
        ("formas", forms_mark()),
        (
            "classe",
            en(&["livro", "regra da ficha", "sem regra ainda"]),
        ),
        ("ataque", opt(text())),
        (
            "base",
            opt(obj(&[
                ("arte", id()),
                ("nivel", non_neg()),
                ("efeito", opt(Schema::Enum(cat.effect_ids.clone()))),
            ])),
        ),
        ("regra", opt(id())),
        (
            "fraqueza",
            opt(refine(
                obj(&[
                    ("forma", en(&["interrompe", "naoRegenera"])),
                    ("tipos", array_min1(trimmed_min1())),
                    ("duracao", opt(trimmed_min1())),
                ]),
                weakness_duration,
            )),
        ),
        ("tecnica", opt(obj(&[("id", id()), ("nivel", non_neg())]))),
        ("arte", opt(obj(&[("id", id()), ("nivel", non_neg())]))),
        ("texto", opt(text())),
    ];
    for k in EIGHT {
        ability_fields.push((k, opt(text())));
    }
    let ability = refine(obj(&ability_fields), special_ability_rules);
    let element_list = array(obj(&[("tipo", id()), ("formas", forms_mark())]));
    let body_type = en(&["constructo", "morto-vivo", "elemental", "incorporeo"]);
    let mental_family = en(&["medo", "sono", "dominio", "leitura-de-mente", "confusao"]);
    let physiology = obj(&[
        ("respiracao", opt(text())),
        ("prendeRespiracao", opt(text())),
        ("camuflagem", opt(text())),
        ("mente", opt(text())),
        ("tracos", opt(text())),
        ("tipoCorpo", opt(body_type)),
        ("recuperacao", opt(trimmed_min1())),
        ("familiasMentaisIgnoradas", opt(array_min1(mental_family))),
    ]);
    let aptitudes = obj(&[
        ("montaria", boolean()),
        ("carga", boolean()),
        ("tracao", boolean()),
    ]);
    let numbers = record(id(), integer());
    let arts = record(Schema::Enum(cat.art_ids.clone()), non_neg());
    let bags = array(obj(&[
        ("nome", text()),
        (
            "itens",
            array(obj(&[
                ("item", text()),
                ("peso", number()),
                ("preco", number()),
            ])),
        ),
    ]));
    let attributes = obj(&[
        ("forca", non_neg()),
        ("destreza", non_neg()),
        ("vigor", non_neg()),
        ("percepcao", non_neg()),
        ("inteligencia", non_neg()),
        ("raciocinio", non_neg()),
        ("influencia", non_neg()),
        ("perspicacia", non_neg()),
        ("compostura", non_neg()),
    ]);
    let form = obj(&[
        ("id", id()),
        ("nome", text()),
        ("bolsas", opt(bags.clone())),
        ("corpo", opt(partial(body.clone()))),
        ("couraca", opt(non_neg_max(12.0))),
        ("perfilCouraca", opt(armor_profile.clone())),
        ("atributos", opt(partial(attributes.clone()))),
        ("aparencia", opt(non_neg_max(12.0))),
        ("deslocamento", opt(form_movement)),
        ("equipamento", opt(partial(equipment.clone()))),
        ("artes", opt(arts.clone())),
        ("fisiologia", opt(physiology.clone())),
        ("aptidoes", opt(aptitudes.clone())),
        ("ataques", opt(array(attack.clone()))),
        ("outraForma", opt(trimmed_min1())),
    ]);
    let body_checked = refine(refine(body, body_needs_mass), body_mass_and_volume);
    let main_physiology = refine(
        extend(
            physiology,
            &[
                ("respiracao", opt(trimmed_min1())),
                ("mente", trimmed_min1()),
                ("tracos", trimmed_min1()),
            ],
        ),
        physiology_breath,
    );
    obj(&[
        ("id", id()),
        ("idAntigo", opt(text())),
        ("nome", text()),
        ("nomeIngles", nullable(text())),
        ("categoria", id()),
        ("papel", id()),
        (
            "ameaca",
            Schema::Num(vec![
                NumCheck::Int,
                NumCheck::Min(1.0, true),
                NumCheck::Max(6.0),
            ]),
        ),
        (
            "centelha",
            Schema::Num(vec![
                NumCheck::Int,
                NumCheck::Min(0.0, true),
                NumCheck::Max(12.0),
            ]),
        ),
        (
            "formaPrincipal",
            opt(obj(&[("id", id()), ("nome", text())])),
        ),
        (
            "enxame",
            opt(obj(&[
                (
                    "individuosPorQuadrado",
                    Schema::Num(vec![NumCheck::Int, NumCheck::Min(0.0, false)]),
                ),
                ("tamanhoEquivalente", en(&["pequeno", "medio"])),
            ])),
        ),
        ("corpo", body_checked),
        (
            "couraca",
            Schema::Num(vec![
                NumCheck::Int,
                NumCheck::Min(0.0, true),
                NumCheck::Max(12.0),
            ]),
        ),
        ("perfilCouraca", opt(armor_profile)),
        ("bonusPV", opt(integer())),
        ("atributos", attributes),
        ("habilidades", numbers.clone()),
        ("habilidadesSec", numbers),
        ("especialidades", specialties.clone()),
        ("especialidadesSec", specialties),
        (
            "virtudes",
            obj(&[
                ("bravura", non_neg()),
                ("compaixao", non_neg()),
                ("conviccao", non_neg()),
                ("temperanca", non_neg()),
            ]),
        ),
        ("vontade", non_neg()),
        ("aparencia", non_neg_max(12.0)),
        ("deslocamento", movement),
        ("equipamento", equipment),
        ("artes", arts),
        ("bolsas", opt(bags)),
        ("ataques", array(attack)),
        ("formas", opt(array_min1(form))),
        ("habilidadesEspeciais", array(ability)),
        (
            "comoLuta",
            array(obj(&[
                ("nome", text()),
                ("formas", forms_mark()),
                ("texto", text()),
            ])),
        ),
        (
            "sentidos",
            array(obj(&[
                ("nome", text()),
                ("descricao", text()),
                ("formas", forms_mark()),
                ("classe", opt(lit(Value::from("sem regra ainda")))),
            ])),
        ),
        (
            "elementos",
            obj(&[
                ("fraquezas", element_list.clone()),
                ("resistencias", element_list.clone()),
                ("imunidades", element_list),
            ]),
        ),
        ("fisiologia", main_physiology),
        ("aptidoes", aptitudes),
        (
            "comportamento",
            obj(&[
                ("social", opt(trimmed_min1())),
                ("atividade", opt(trimmed_min1())),
                ("dieta", opt(trimmed_min1())),
                ("caca", opt(trimmed_min1())),
                ("dianteDeGente", opt(trimmed_min1())),
            ]),
        ),
        (
            "ecologia",
            obj(&[("terreno", array(text())), ("clima", array(text()))]),
        ),
        ("descricao", trimmed_min1()),
        ("lore", array(obj(&[("titulo", text()), ("texto", text())]))),
        ("imagens", array(text())),
        (
            "revisao",
            array(obj(&[("campo", text()), ("motivo", text())])),
        ),
    ])
}

// ------------------------------------------------------------ as regras que cruzam campos

fn forms_of(c: &Value) -> &[Value] {
    c.get("formas")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn form_ids(c: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(id) = c.get("formaPrincipal").and_then(|f| str_of(f, "id")) {
        ids.push(id.to_owned());
    }
    ids.extend(
        forms_of(c)
            .iter()
            .filter_map(|f| str_of(f, "id").map(str::to_owned)),
    );
    ids
}

/// `item.formas`: `todas`, ou a lista de ids; `None` é o `todas`.
fn marks(item: &Value) -> Option<Vec<&str>> {
    match item.get("formas") {
        Some(Value::Array(a)) => Some(a.iter().filter_map(Value::as_str).collect()),
        _ => None,
    }
}

/// `conferirCriatura`.
fn check_creature(c: &Value, ctx: &mut RefineCtx<'_>) {
    let has_forms = c.get("formas").is_some();
    if c.get("formaPrincipal").is_some() != has_forms {
        ctx.add(
            &[key("formas")],
            "formaPrincipal e formas devem existir juntas",
        );
    }
    let ids = form_ids(c);
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != ids.len() {
        ctx.add(&[key("formas")], "ids de formas devem ser únicos");
    }
    for (i, form) in forms_of(c).iter().enumerate() {
        let body = form.get("corpo");
        if body.is_some_and(|b| b.get("tamanhoEscolhido").is_some() && b.get("area").is_none()) {
            ctx.add(
                &[
                    key("formas"),
                    PathKey::Index(i),
                    key("corpo"),
                    key("tamanhoEscolhido"),
                ],
                "Tamanho próprio da forma exige área própria",
            );
        }
    }
    // o porquê da linha de PV só existe junto da escolha da linha
    let body = c.get("corpo");
    if body.is_some_and(|b| b.get("linhaPVMotivo").is_some() && b.get("linhaPV").is_none()) {
        ctx.add(
            &[key("corpo"), key("linhaPVMotivo")],
            "linhaPVMotivo exige linhaPV",
        );
    }
    for (i, form) in forms_of(c).iter().enumerate() {
        let body = form.get("corpo");
        if body.is_some_and(|b| b.get("linhaPVMotivo").is_some() && b.get("linhaPV").is_none()) {
            ctx.add(
                &[
                    key("formas"),
                    PathKey::Index(i),
                    key("corpo"),
                    key("linhaPVMotivo"),
                ],
                "linhaPVMotivo exige linhaPV",
            );
        }
    }
    // um elemento não pode repetir nem se contradizer na mesma forma da fonte
    let each: Vec<String> = if ids.is_empty() {
        vec!["principal".to_owned()]
    } else {
        ids.clone()
    };
    let elements = c.get("elementos").and_then(Value::as_object);
    for form in &each {
        let mut seen: Vec<&str> = Vec::new();
        for (group, items) in elements.into_iter().flatten() {
            for item in items.as_array().into_iter().flatten() {
                let applies = marks(item).is_none_or(|m| m.contains(&form.as_str()));
                if !applies {
                    continue;
                }
                let kind = str_of(item, "tipo").unwrap_or("");
                if seen.contains(&kind) {
                    ctx.add(
                        &[key("elementos"), key(group)],
                        format!("elemento repetido ou conflitante na forma {form}: {kind}"),
                    );
                }
                seen.push(kind);
            }
        }
    }
    let mut lists: Vec<(String, &[Value])> = vec![
        (
            "habilidadesEspeciais".to_owned(),
            list_of(c, "habilidadesEspeciais"),
        ),
        ("comoLuta".to_owned(), list_of(c, "comoLuta")),
        ("sentidos".to_owned(), list_of(c, "sentidos")),
    ];
    for (group, items) in elements.into_iter().flatten() {
        lists.push((
            format!("elementos.{group}"),
            items.as_array().map_or(&[], Vec::as_slice),
        ));
    }
    for (name, items) in lists {
        for (i, item) in items.iter().enumerate() {
            for id in marks(item).into_iter().flatten() {
                if !ids.iter().any(|x| x == id) {
                    ctx.add(
                        &[PathKey::Key(name.clone()), PathKey::Index(i), key("formas")],
                        format!("marca aponta para forma inexistente: {id}"),
                    );
                }
            }
        }
    }
}

fn list_of<'a>(c: &'a Value, k: &str) -> &'a [Value] {
    c.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn armor_level(v: &Value) -> f64 {
    v.get("couraca").and_then(Value::as_f64).unwrap_or(0.0)
}

/// O contrato novo: `conferirCriatura`, o perfil da Couraça (R49) e os poderes.
fn check_current(c: &Value, ctx: &mut RefineCtx<'_>) {
    check_creature(c, ctx);
    let main_profile = c.get("perfilCouraca").and_then(Value::as_str);
    if armor_level(c) > 0.0 && main_profile.is_none_or(str::is_empty) {
        ctx.add(
            &[key("perfilCouraca")],
            format!(
                "Couraça nível {} sem o perfil (R49): rigida, couro ou mole",
                js::number_to_string(armor_level(c))
            ),
        );
    }
    for (i, form) in forms_of(c).iter().enumerate() {
        let profile = form
            .get("perfilCouraca")
            .and_then(Value::as_str)
            .or(main_profile);
        if armor_level(form) > 0.0 && profile.is_none_or(str::is_empty) {
            ctx.add(
                &[key("formas"), PathKey::Index(i), key("perfilCouraca")],
                format!(
                    "Couraça nível {} da forma sem o perfil (R49)",
                    js::number_to_string(armor_level(form))
                ),
            );
        }
    }
    crate::bestiary_powers::validate_powers(c, ctx);
}

// ------------------------------------------------------------ a API

/// O contrato inteiro: as duas versões que o leitor do site escolhe (a de antes
/// da categoria dos poderes e a nova).
pub struct SourceContract {
    previous: Schema,
    current: Schema,
}

// À mão: as tabelas de dentro não têm Debug (nem precisam); o nome basta.
impl std::fmt::Debug for SourceContract {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceContract").finish_non_exhaustive()
    }
}

impl SourceContract {
    pub fn new(catalogs: &SourceCatalogs) -> Self {
        let base = structure(catalogs);
        SourceContract {
            previous: refine(base.clone(), check_creature),
            current: refine(base, check_current),
        }
    }

    /// `validarFonte` (`criaturaParaLeituraSchema.parse`): a fonte na ordem das
    /// chaves do contrato, ou todos os problemas. O contrato novo vale quando
    /// algum poder tem `categoria`; senão o de antes. As fontes antigas, com o
    /// Tamanho da forma sem a área, ainda passam (e voltam como vieram).
    pub fn validate_source(&self, c: &Value) -> Result<Value, Vec<Issue>> {
        let has_category = c
            .get("habilidadesEspeciais")
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|h| h.get("categoria").is_some()));
        let schema = if has_category {
            &self.current
        } else {
            &self.previous
        };
        let strict = match schema.safe_parse(c) {
            Ok(v) => return Ok(v),
            Err(issues) => issues,
        };
        let mut legacy = c.clone();
        let mut changed = false;
        if let Some(forms) = legacy.get_mut("formas").and_then(Value::as_array_mut) {
            for form in forms {
                let Some(body) = form.get_mut("corpo").and_then(Value::as_object_mut) else {
                    continue;
                };
                if body.contains_key("tamanhoEscolhido") && !body.contains_key("area") {
                    body.shift_remove("tamanhoEscolhido");
                    changed = true;
                }
            }
        }
        if !changed || schema.safe_parse(&legacy).is_err() {
            return Err(strict);
        }
        Ok(c.clone())
    }

    /// `validarRascunho`: o rascunho sem os textos que só o autor dá também se
    /// confere (com marcadores no lugar deles) e volta como veio.
    pub fn validate_draft(&self, c: &Value) -> Result<Value, Vec<Issue>> {
        let gaps = draft_gaps(c);
        if gaps.is_empty() || !c.is_object() {
            return self.validate_source(c);
        }
        let mark = || Value::from("(falta)");
        let mut copy = c.clone();
        // Já conferido acima (`c.is_object()`); o caminho do `else` é o mesmo de lá.
        let Some(map) = copy.as_object_mut() else {
            return self.validate_source(c);
        };
        if gaps.contains(&"fisiologia") {
            let mut f = Map::new();
            for k in ["respiracao", "mente", "tracos"] {
                f.insert(k.to_owned(), mark());
            }
            map.insert("fisiologia".to_owned(), Value::Object(f));
        }
        if gaps.contains(&"comportamento") {
            map.insert("comportamento".to_owned(), Value::Object(Map::new()));
        }
        if gaps.contains(&"descricao") {
            map.insert("descricao".to_owned(), mark());
        }
        self.validate_source(&copy)?;
        Ok(c.clone())
    }

    /// `paraJson`: o JSON com recuo de dois espaços da fonte já conferida.
    pub fn to_json(&self, c: &Value) -> Result<String, Vec<Issue>> {
        Ok(js_pretty(&self.validate_source(c)?))
    }
}

/// `JSON.stringify(valor)`: o texto compacto, com os números como o JavaScript
/// os escreve (para saber se dois valores se escrevem igual, chave por chave).
pub fn js_compact(v: &Value) -> String {
    match v {
        Value::Number(n) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(js_compact).collect::<Vec<_>>().join(",")
        ),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, x)| format!("{}:{}", Value::String(k.clone()), js_compact(x)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => other.to_string(),
    }
}

/// `JSON.stringify(valor, null, 2)`.
pub fn js_pretty(v: &Value) -> String {
    let mut out = String::new();
    write_pretty(v, 0, &mut out);
    out
}

fn write_pretty(v: &Value, depth: usize, out: &mut String) {
    let pad = |n: usize| "  ".repeat(n);
    match v {
        Value::Number(n) => out.push_str(&js::number_to_string(n.as_f64().unwrap_or(f64::NAN))),
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                write_pretty(x, depth + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push(']');
        }
        Value::Object(m) if m.is_empty() => out.push_str("{}"),
        Value::Object(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                write_pretty(x, depth + 1, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}
