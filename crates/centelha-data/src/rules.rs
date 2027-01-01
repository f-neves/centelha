//! As regras em número: `content/data/regras.json`.
//!
//! Só as chaves que os derivados da criatura e os números da ficha do jogador
//! leem. O resto do arquivo (as notas e as outras regras) é ignorado por
//! enquanto.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::DataError;
use crate::arcane::{DetourNumbers, ImprovisationCost, ManifestationNumbers, Node, StretchRow};
use crate::bestiary::Size;

/// O que a ficha do jogador lê de `regras.json`: é o que a ilha da ficha
/// desserializa no WebAssembly (o `Rules` completo leva também o que só a
/// criatura, o gerador do site e a mesa leem, e pesa uns 13 KB a mais com gzip).
/// O `serde` daqui é o mesmo da página: o gerador escreve na ficha o
/// `SheetRules` serializado, e a ilha o lê de volta ([`parse_sheet_rules`]).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SheetRules {
    /// `criatura`, só o que a ficha lê: o peso erguido (R15).
    #[serde(rename = "criatura")]
    pub creature_lift: CreatureLift,
    #[serde(rename = "porteAcerto")]
    pub size_accuracy: SizeAccuracy,
    #[serde(rename = "derivados")]
    pub derived: DerivedRules,
    #[serde(rename = "combate")]
    pub combat: CombatRules,
    /// `quaseAcerto`: as tabelas do Quase-Acerto.
    #[serde(rename = "quaseAcerto", default)]
    pub near_miss: Option<NearMissRules>,
    /// `xp`: o preço de cada trilha.
    pub xp: XpRules,
    /// `aparencia`: a curva do modificador.
    #[serde(rename = "aparencia")]
    pub appearance: AppearanceRules,
    /// `morte`: o limite da morte abaixo do zero.
    #[serde(rename = "morte", default)]
    pub death: Option<DeathRules>,
    /// `dano`: a Centelha na Absorção e o portão da Perfuração.
    #[serde(rename = "dano", default)]
    pub damage: Option<DamageRules>,
    /// `forca`: a tabela do que a Força ergue.
    #[serde(rename = "forca")]
    pub strength: StrengthRules,
    /// `escalasProeza`: quanto cada Técnica melhora pelo nível.
    #[serde(rename = "escalasProeza", default)]
    pub feat_scales: Option<FeatScales>,
    /// `arcano`: só o que a ficha lê (o teto de nível e os números do custo);
    /// o resto fica no [`ArcaneFull`] do [`Rules`].
    #[serde(rename = "arcano", default)]
    pub arcane: Option<ArcaneRules>,
    /// `acoes`: só o que a ficha lê (o intervalo do cortejo).
    #[serde(rename = "acoes", default)]
    pub actions: Option<ActionRules>,
}

/// O que a ficha lê de `acoes`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ActionRules {
    #[serde(rename = "longevidadeFirula")]
    pub courtship: CourtshipRules,
}

/// `acoes.longevidadeFirula`: o intervalo do cortejo pela longevidade da Raça.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CourtshipRules {
    #[serde(rename = "intervaloBaseDias")]
    pub base_days: f64,
    #[serde(rename = "porFaixa")]
    pub by_band: BTreeMap<String, CourtshipBand>,
}

/// Uma faixa de longevidade.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CourtshipBand {
    #[serde(rename = "multiplicador")]
    pub multiplier: f64,
}

/// O subconjunto de `regras.json` lido hoje: o [`SheetRules`] (por `Deref`, de
/// modo que `rules.derived`, `rules.combat` e os outros campos da ficha seguem
/// onde sempre estiveram) mais o que só a criatura, o gerador do site e a mesa
/// leem. Quem só precisa do que a ficha lê pede `&SheetRules`, e um `&Rules`
/// serve no lugar dele.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub sheet: SheetRules,
    /// `criatura`: as tabelas da criatura.
    pub creature: CreatureRules,
    /// `derivados.pv.massa`: a Vida pela massa, da criatura.
    pub hp_by_mass: HpByMass,
    /// `combate.escalaPorTamanho`: a arma de outro Tamanho.
    pub scale_by_size: ScaleBySize,
    /// `arcano` inteiro: os números tipados e a árvore de texto da página das
    /// regras.
    pub arcane_full: Option<ArcaneFull>,
    /// `escalaCentelha`: o que cada nível de Centelha quer dizer, de 0 a 12.
    pub spark_scale: Vec<ScaleStep>,
    /// `escalaVontade`: os degraus da Força de Vontade.
    pub willpower_scale: Vec<ScaleStep>,
}

/// `acoes.desgaste`: até onde os degraus somam e quantos dados cada um tira das jogadas. Só o gerador do site o lê
/// ([`load_strain`]): fica fora do [`Rules`], que o editor de criaturas abre do JSON enxuto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StrainRules {
    #[serde(rename = "teto")]
    pub cap: u32,
    #[serde(rename = "dadosPorDegrau")]
    pub dice_per_step: u32,
}

impl std::ops::Deref for Rules {
    type Target = SheetRules;

    fn deref(&self) -> &SheetRules {
        &self.sheet
    }
}

impl From<Rules> for SheetRules {
    fn from(r: Rules) -> SheetRules {
        r.sheet
    }
}

/// O que `regras.json` tem além do [`SheetRules`], nos lugares em que está.
#[derive(Deserialize)]
struct RulesExtra {
    #[serde(rename = "criatura")]
    creature: CreatureRules,
    #[serde(rename = "derivados")]
    derived: ExtraDerived,
    #[serde(rename = "combate")]
    combat: ExtraCombat,
    #[serde(rename = "arcano", default)]
    arcane: Option<ArcaneFull>,
    #[serde(rename = "escalaCentelha", default)]
    spark_scale: Vec<ScaleStep>,
    #[serde(rename = "escalaVontade", default)]
    willpower_scale: Vec<ScaleStep>,
}

#[derive(Deserialize)]
struct ExtraDerived {
    pv: ExtraHp,
}

#[derive(Deserialize)]
struct ExtraHp {
    #[serde(rename = "massa")]
    mass: HpByMass,
}

#[derive(Deserialize)]
struct ExtraCombat {
    #[serde(rename = "escalaPorTamanho")]
    scale_by_size: ScaleBySize,
}

/// Um degrau de uma escala de traço (`escalaCentelha`, `escalaVontade`), na
/// ordem do arquivo.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ScaleStep {
    #[serde(rename = "nivel")]
    pub level: f64,
    #[serde(rename = "rotulo")]
    pub label: String,
    #[serde(rename = "texto")]
    pub text: String,
    /// `provisorio`: o degrau ainda sem nome definitivo.
    #[serde(rename = "provisorio", default)]
    pub provisional: bool,
}

/// `arcano` inteiro: as regras das Artes. A ficha lê só o [`ArcaneRules`]; a
/// página das regras lê o resto pelos números tipados e pela árvore de texto
/// ([`Node`], com leitura por caminho: `arcane.get("improviso.graus")`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "RawArcane")]
pub struct ArcaneFull {
    /// `tetoNivelArte`: o nível máximo de uma Arte.
    pub art_level_cap: Option<ArtLevelCap>,
    /// Os ramos de `arcano` fora o `tetoNivelArte`, como árvore de texto, na
    /// ordem do arquivo e com o texto como está.
    pub tree: Node,
    /// `improviso.custoPorNivel`: o custo em pontos por nível de grau.
    pub improvisation_cost: Option<ImprovisationCost>,
    /// `cura.custoPorNivel`: o custo por nível da Cura.
    pub healing_cost_per_level: Option<f64>,
    /// `fonteElemental.desconto`: o desconto de quem conjura com o elemento
    /// ao alcance da mão.
    pub elemental_source_discount: Option<f64>,
    /// `fonteElemental.condicaoEspecial.descontoExtra`: o que a condição
    /// especial soma ao desconto da fonte comum.
    pub elemental_special_extra: Option<f64>,
    /// `fonteElemental.condicaoEspecial.tetoTotal`: o desconto total da fonte
    /// que várias condições juntas não passam.
    pub elemental_special_cap: Option<f64>,
    /// `esticar.tabela`: as linhas do esticar.
    pub stretch_table: Vec<StretchRow>,
    /// `improviso.manifestacao.numeros`.
    pub manifestation: Option<ManifestationNumbers>,
    /// `tempoDaArte.area.desvio.numeros`.
    pub detour: Option<DetourNumbers>,
}

impl ArcaneFull {
    /// Lê um ramo da árvore por caminho (`"improviso.graus"`).
    pub fn get(&self, path: &str) -> Option<&Node> {
        self.tree.get(path)
    }

    /// O texto no caminho (`"cura.nota"`).
    pub fn text(&self, path: &str) -> Option<&str> {
        self.tree.text(path)
    }

    /// O número no caminho.
    pub fn number(&self, path: &str) -> Option<f64> {
        self.tree.number(path)
    }

    /// A lista no caminho.
    pub fn list(&self, path: &str) -> Option<&[Node]> {
        self.tree.list(path)
    }
}

/// `arcano` como vem do arquivo: o teto e todo o resto.
#[derive(Deserialize)]
struct RawArcane {
    #[serde(rename = "tetoNivelArte", default)]
    art_level_cap: Option<ArtLevelCap>,
    #[serde(flatten)]
    tree: Node,
}

impl TryFrom<RawArcane> for ArcaneFull {
    type Error = String;

    fn try_from(raw: RawArcane) -> Result<Self, String> {
        let t = crate::arcane::typed(&raw.tree)?;
        Ok(ArcaneFull {
            art_level_cap: raw.art_level_cap,
            improvisation_cost: t.improvisation_cost,
            healing_cost_per_level: t.healing_cost_per_level,
            elemental_source_discount: t.elemental_source_discount,
            elemental_special_extra: t.elemental_special_extra,
            elemental_special_cap: t.elemental_special_cap,
            stretch_table: t.stretch_table,
            manifestation: t.manifestation,
            detour: t.detour,
            tree: raw.tree,
        })
    }
}

/// `arcano`, só o que a ficha lê: o teto de nível das Artes e os números do custo
/// (o improviso e a fonte do elemento). Lê e escreve `arcano` no mesmo formato do
/// arquivo (`improviso.custoPorNivel`, `fonteElemental.desconto`...), então o
/// JSON enxuto da página é o do arquivo, só com estas chaves.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(from = "SheetArcaneJson", into = "SheetArcaneJson")]
pub struct ArcaneRules {
    /// `tetoNivelArte`: o nível máximo de uma Arte.
    pub art_level_cap: Option<ArtLevelCap>,
    /// `improviso.custoPorNivel`: o custo em pontos por nível de grau.
    pub improvisation_cost: Option<ImprovisationCost>,
    /// `fonteElemental.desconto`: o desconto de quem conjura com o elemento
    /// ao alcance da mão.
    pub elemental_source_discount: Option<f64>,
    /// `fonteElemental.condicaoEspecial.descontoExtra`: o que a condição
    /// especial soma ao desconto da fonte comum.
    pub elemental_special_extra: Option<f64>,
    /// `fonteElemental.condicaoEspecial.tetoTotal`: o desconto total da fonte
    /// que várias condições juntas não passam.
    pub elemental_special_cap: Option<f64>,
}

#[derive(Deserialize, Serialize)]
struct SheetArcaneJson {
    #[serde(rename = "tetoNivelArte", default)]
    art_level_cap: Option<ArtLevelCap>,
    #[serde(rename = "improviso", default)]
    improvisation: Option<ImprovisationJson>,
    #[serde(rename = "fonteElemental", default)]
    elemental: Option<ElementalJson>,
}

#[derive(Deserialize, Serialize)]
struct ImprovisationJson {
    #[serde(rename = "custoPorNivel", default)]
    cost: Option<ImprovisationCostJson>,
}

#[derive(Deserialize, Serialize)]
struct ImprovisationCostJson {
    #[serde(rename = "padrao")]
    standard: f64,
    #[serde(rename = "cura")]
    healing: f64,
}

#[derive(Deserialize, Serialize)]
struct ElementalJson {
    #[serde(rename = "desconto", default)]
    discount: Option<f64>,
    #[serde(rename = "condicaoEspecial", default)]
    special: Option<ElementalSpecialJson>,
}

#[derive(Deserialize, Serialize)]
struct ElementalSpecialJson {
    #[serde(rename = "descontoExtra", default)]
    extra: Option<f64>,
    #[serde(rename = "tetoTotal", default)]
    cap: Option<f64>,
}

impl From<SheetArcaneJson> for ArcaneRules {
    fn from(j: SheetArcaneJson) -> Self {
        let special = j.elemental.as_ref().and_then(|e| e.special.as_ref());
        ArcaneRules {
            art_level_cap: j.art_level_cap,
            improvisation_cost: j
                .improvisation
                .and_then(|i| i.cost)
                .map(|c| ImprovisationCost {
                    standard: c.standard,
                    healing: c.healing,
                }),
            elemental_source_discount: j.elemental.as_ref().and_then(|e| e.discount),
            elemental_special_extra: special.and_then(|s| s.extra),
            elemental_special_cap: special.and_then(|s| s.cap),
        }
    }
}

impl From<ArcaneRules> for SheetArcaneJson {
    fn from(a: ArcaneRules) -> Self {
        let special = (a.elemental_special_extra.is_some() || a.elemental_special_cap.is_some())
            .then_some(ElementalSpecialJson {
                extra: a.elemental_special_extra,
                cap: a.elemental_special_cap,
            });
        let elemental =
            (a.elemental_source_discount.is_some() || special.is_some()).then_some(ElementalJson {
                discount: a.elemental_source_discount,
                special,
            });
        SheetArcaneJson {
            art_level_cap: a.art_level_cap,
            improvisation: a.improvisation_cost.map(|c| ImprovisationJson {
                cost: Some(ImprovisationCostJson {
                    standard: c.standard,
                    healing: c.healing,
                }),
            }),
            elemental,
        }
    }
}

/// `arcano.tetoNivelArte`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ArtLevelCap {
    /// `porCentelha`: o teto pelo índice da Centelha (de 0 em diante).
    #[serde(rename = "porCentelha", default)]
    pub by_spark: Vec<f64>,
}

/// `escalasProeza`: as trilhas de melhora das Técnicas.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FeatScales {
    /// `trilhas`: pela chave de melhora (`bonus`, `dano`, `estado`...).
    #[serde(rename = "trilhas", default)]
    pub tracks: BTreeMap<String, FeatScaleTrack>,
}

/// Uma trilha de `escalasProeza.trilhas`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FeatScaleTrack {
    #[serde(rename = "rotulo")]
    pub label: String,
    #[serde(rename = "unidade", default)]
    pub unit: Option<String>,
    /// `valores`: o valor de cada nível, de 1 a 6, como texto.
    #[serde(rename = "valores", default)]
    pub values: Vec<String>,
}

/// Como uma trilha de XP soma os preços dos níveis (`tipo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum XpKind {
    /// `acum`: soma os preços do piso + 1 até o nível.
    #[serde(rename = "acum")]
    Accumulated,
    /// `flat`: cobra só o preço do nível pedido.
    #[serde(rename = "flat")]
    Flat,
    /// `gratis`: não custa XP.
    #[serde(rename = "gratis")]
    Free,
}

/// Uma trilha de `xp`: o preço de um nível é `base + mult × nível`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct XpTrack {
    #[serde(rename = "tipo")]
    pub kind: XpKind,
    pub base: f64,
    pub mult: f64,
    /// `piso`: o nível que já vem pago.
    #[serde(rename = "piso", default)]
    pub floor: f64,
}

/// `xp`: as trilhas pelo nome (`atributo`, `arte`, `tecnica`...). A chave
/// `modelo`, que é texto, fica de fora.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XpRules(pub BTreeMap<String, XpTrack>);

impl XpRules {
    pub fn track(&self, key: &str) -> Option<&XpTrack> {
        self.0.get(key)
    }
}

impl Serialize for XpRules {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for XpRules {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let raw = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
        let mut tracks = BTreeMap::new();
        for (k, v) in raw {
            if k == "modelo" {
                continue;
            }
            let t = serde_json::from_value::<XpTrack>(v)
                .map_err(|e| D::Error::custom(format!("xp.{k}: {e}")))?;
            tracks.insert(k, t);
        }
        Ok(XpRules(tracks))
    }
}

/// `aparencia`: o modificador por nível, pela chave em texto (`"-1"`, `"6"`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct AppearanceRules {
    #[serde(rename = "curva")]
    pub curve: BTreeMap<String, f64>,
}

/// `morte`: o divisor do PV máximo e o lado do arredondamento.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DeathRules {
    #[serde(rename = "limiteDivisor", default)]
    pub limit_divisor: Option<f64>,
    #[serde(rename = "limiteArredonda", default)]
    pub limit_rounding: Option<DeathRounding>,
}

/// `morte.limiteArredonda`: `alto` arredonda para cima; o resto, para baixo.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DeathRounding {
    #[serde(rename = "semCentelha", default)]
    pub without_spark: Option<String>,
    #[serde(rename = "comCentelha", default)]
    pub with_spark: Option<String>,
}

/// `dano`: o que a Centelha soma em cada Absorção e os modos que passam pelo
/// portão da Perfuração.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DamageRules {
    #[serde(rename = "centelhaNoSoak", default)]
    pub spark_in_soak: Option<f64>,
    #[serde(rename = "gatePerfuracao", default)]
    pub pierce_gate: Option<PierceGate>,
}

/// `dano.gatePerfuracao`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PierceGate {
    #[serde(rename = "modos", default)]
    pub modes: Option<Vec<String>>,
}

/// `forca`: só a tabela de erguer, por enquanto (`levantamento`, do FAH 3 ao
/// 40, em kg).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct StrengthRules {
    #[serde(rename = "levantamento")]
    pub lifting: BTreeMap<String, f64>,
    /// O alcance do arremesso (`arremessoConst`, `arremessoExpFaa`...).
    #[serde(flatten)]
    pub throw: ThrowRules,
    /// A carga e a altura (`cargaCorte`, `cargaExpoente`...).
    #[serde(flatten)]
    pub load: LoadRules,
}

/// As chaves da carga em `forca`: a velocidade com carga cai como
/// `1 - (peso / máximo / corte)^expoente`, em terra e na água; acima da
/// cabeça se ergue uma fração do máximo.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, Default)]
pub struct LoadRules {
    #[serde(rename = "cargaCorte", default)]
    pub cut: Option<f64>,
    #[serde(rename = "cargaExpoente", default)]
    pub exponent: Option<f64>,
    #[serde(rename = "cargaCorteAgua", default)]
    pub water_cut: Option<f64>,
    #[serde(rename = "cargaExpoenteAgua", default)]
    pub water_exponent: Option<f64>,
    /// `levantamentoAcimaCabeca`: a fração do máximo que se ergue acima da
    /// cabeça.
    #[serde(rename = "levantamentoAcimaCabeca", default)]
    pub overhead_fraction: Option<f64>,
}

/// As chaves do arremesso em `forca`: o alcance é C × FAA^a ÷ peso^b, com o
/// ápice, o teto e a queda até o teto.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, Default)]
pub struct ThrowRules {
    #[serde(rename = "arremessoConst", default)]
    pub constant: Option<f64>,
    #[serde(rename = "arremessoExpFaa", default)]
    pub reserve_exponent: Option<f64>,
    #[serde(rename = "arremessoExpMassa", default)]
    pub mass_exponent: Option<f64>,
    #[serde(rename = "arremessoApice", default)]
    pub apex_kg: Option<f64>,
    #[serde(rename = "arremessoExpLeve", default)]
    pub light_exponent: Option<f64>,
    #[serde(rename = "arremessoTeto", default)]
    pub cap_fraction: Option<f64>,
    #[serde(rename = "arremessoQueda", default)]
    pub drop_fraction: Option<f64>,
}

/// `criatura.pesoErguido`, o único pedaço de `criatura` que a ficha lê.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct CreatureLift {
    #[serde(rename = "pesoErguido")]
    pub lifted_weight: LiftedWeight,
}

/// `criatura`: o resto das tabelas da criatura (menos o `pesoErguido`, que é do
/// [`CreatureLift`]).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CreatureRules {
    #[serde(rename = "tamanho")]
    pub size: SizeByArea,
    #[serde(rename = "faixaMassa")]
    pub mass_band: MassBand,
    #[serde(rename = "danoMedio")]
    pub average_damage: AverageDamage,
    #[serde(rename = "couraca")]
    pub carapace: CarapaceRules,
}

/// `criatura.tamanho`: o Tamanho pela área da silhueta.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SizeByArea {
    /// Os cortes em m², na ordem dos Tamanhos.
    #[serde(rename = "cortesM2")]
    pub cuts_m2: Vec<f64>,
    /// A folga perto do corte, em fração (0,05).
    #[serde(rename = "folga")]
    pub tolerance: f64,
}

/// `criatura.faixaMassa`: as faixas de massa das manobras.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct MassBand {
    #[serde(rename = "cortesKg")]
    pub cuts_kg: Vec<f64>,
    /// A densidade com que o volume do incorpóreo vira massa.
    #[serde(rename = "densidadeIncorporeoKgM3")]
    pub incorporeal_density_kg_m3: f64,
}

/// `criatura.pesoErguido`: as constantes da R15.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, Default)]
pub struct LiftedWeight {
    #[serde(rename = "curvaA")]
    pub curve_a: f64,
    #[serde(rename = "curvaB")]
    pub curve_b: f64,
    #[serde(rename = "curvaC")]
    pub curve_c: f64,
    #[serde(rename = "curvaMassaKg")]
    pub curve_mass_kg: f64,
    #[serde(rename = "piso")]
    pub floor: f64,
    pub base: f64,
    #[serde(rename = "eForca")]
    pub e_strength: f64,
    #[serde(rename = "eHalterofilismo")]
    pub e_weightlifting: f64,
    #[serde(rename = "eMusculatura")]
    pub e_musculature: f64,
    #[serde(rename = "eDivisor")]
    pub e_divisor: f64,
    #[serde(rename = "eRefForca")]
    pub e_ref_strength: f64,
    #[serde(rename = "eRefSoma")]
    pub e_ref_sum: f64,
    #[serde(rename = "forcaRef")]
    pub strength_ref: f64,
    #[serde(rename = "forcaRefInclinacao")]
    pub strength_ref_slope: f64,
    #[serde(rename = "forcaRefAbaixoKg")]
    pub strength_ref_below_kg: f64,
    #[serde(rename = "forcaRefAcimaKg")]
    pub strength_ref_above_kg: f64,
}

/// `criatura.danoMedio`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct AverageDamage {
    /// A média de cada d6.
    #[serde(rename = "porDado")]
    pub per_die: f64,
}

/// `criatura.couraca`: quanto cada perfil soma à Absorção, por nível.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CarapaceRules {
    #[serde(rename = "perfis")]
    pub profiles: CarapaceProfiles,
}

/// Os três perfis de Couraça.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct CarapaceProfiles {
    #[serde(rename = "rigida")]
    pub rigid: SoakFractions,
    #[serde(rename = "couro")]
    pub leather: SoakFractions,
    #[serde(rename = "mole")]
    pub soft: SoakFractions,
}

/// A fração do nível de Couraça em cada categoria de Absorção.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct SoakFractions {
    #[serde(rename = "impacto")]
    pub impact: f64,
    #[serde(rename = "corte")]
    pub cut: f64,
    #[serde(rename = "perfuracao")]
    pub pierce: f64,
}

/// `porteAcerto`: a ordem dos Tamanhos e o modificador por categoria.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct SizeAccuracy {
    #[serde(rename = "ordem")]
    pub order: Vec<Size>,
    #[serde(rename = "reforma")]
    pub reform: SizeAccuracyReform,
}

/// `porteAcerto.reforma`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, Default)]
pub struct SizeAccuracyReform {
    /// `porCategoria`: o modificador por categoria de diferença (3).
    #[serde(rename = "porCategoria")]
    pub per_category: f64,
}

/// `derivados`: as contas dos números da ficha.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DerivedRules {
    pub pv: HpRules,
    #[serde(rename = "defesa")]
    pub defense: DefenseRules,
    #[serde(rename = "defesaMental")]
    pub mental_defense: MentalDefenseRules,
    #[serde(rename = "defesaSocial")]
    pub social_defense: SocialDefenseRules,
    #[serde(rename = "iniciativa")]
    pub initiative: InitiativeRules,
    #[serde(rename = "energia")]
    pub energy: EnergyRules,
    pub mana: ManaRules,
    #[serde(rename = "danoForca")]
    pub strength_damage: StrengthDamage,
    /// `deslocamento`: as escadas do Deslocamento e dos saltos.
    #[serde(rename = "deslocamento")]
    pub movement: MovementRules,
}

/// `derivados.deslocamento`: cada medida é uma soma de termos (`base` mais
/// traço × peso), arredondada.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct MovementRules {
    /// `normal`: o passo de Batalha.
    #[serde(rename = "normal")]
    pub battle: Ladder,
    #[serde(rename = "arranque")]
    pub dash: Ladder,
    #[serde(rename = "corrida")]
    pub run: Ladder,
    #[serde(rename = "natacao")]
    pub swim: Ladder,
    /// `natacaoArmadura`: o que a armadura tira da Velocidade de Natação.
    #[serde(rename = "natacaoArmadura", default)]
    pub swim_armor: Option<SwimArmor>,
    #[serde(rename = "saltoVertical")]
    pub vertical_jump: Ladder,
    #[serde(rename = "saltoHorizontalParado")]
    pub standing_jump: Ladder,
    /// O que o salto correndo soma à Corrida.
    #[serde(rename = "saltoHorizontalCorrendo")]
    pub running_jump: Ladder,
}

/// `derivados.deslocamento.natacaoArmadura`: cada ponto de penalidade de
/// movimento tira essa fração da Velocidade de Natação.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, Default)]
pub struct SwimArmor {
    #[serde(rename = "porPontoDePenMov", default)]
    pub per_pen_mov: Option<f64>,
}

/// Os termos de uma escada, na ordem do JSON (a soma é feita nessa ordem,
/// como no TypeScript). A chave `base` é constante; as outras são traços.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ladder(pub Vec<(String, f64)>);

impl Serialize for Ladder {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Ladder {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Ladder;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("um objeto de números")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Ladder, A::Error> {
                let mut terms = Vec::new();
                while let Some((k, v)) = m.next_entry::<String, f64>()? {
                    terms.push((k, v));
                }
                Ok(Ladder(terms))
            }
        }
        d.deserialize_map(V)
    }
}

/// `quaseAcerto`: a classe da arma pelo dano médio e o que cada classe de arma
/// e de armadura põe na conta.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearMissRules {
    /// Por classe de Quase-Acerto da arma (`leve`, `media`, `pesada`).
    #[serde(rename = "porClasseArma", default)]
    pub by_weapon_class: BTreeMap<String, NearMissWeapon>,
    /// Por classe de armadura (`nenhuma`, `leve`, `media`, `pesada`).
    #[serde(rename = "porClasseArmadura", default)]
    pub by_armor_class: BTreeMap<String, NearMissArmor>,
    #[serde(rename = "classePorDanoMedio", default)]
    pub class_by_average_damage: Option<NearMissThresholds>,
    #[serde(rename = "ignoraSoak", default)]
    pub ignores_soak: Option<bool>,
}

/// O que uma classe de arma põe no Quase-Acerto.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct NearMissWeapon {
    #[serde(default)]
    pub bonus: Option<f64>,
    #[serde(rename = "dano", default)]
    pub damage: Option<f64>,
}

/// O que uma classe de armadura põe no Quase-Acerto.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct NearMissArmor {
    #[serde(default)]
    pub bonus: Option<f64>,
    #[serde(rename = "reducao", default)]
    pub reduction: Option<f64>,
}

/// Os limites do dano médio de cada classe de arma.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct NearMissThresholds {
    /// Até este dano médio, leve (2).
    #[serde(rename = "leveAte", default)]
    pub light_up_to: Option<f64>,
    /// Até este dano médio, média (5,5); acima, pesada.
    #[serde(rename = "mediaAte", default)]
    pub medium_up_to: Option<f64>,
}

/// `derivados.pv`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct HpRules {
    pub base: f64,
    #[serde(rename = "vigorMult")]
    pub stamina_mult: f64,
    /// A linha por Tamanho (sem ela, vale `base` e `stamina_mult`).
    #[serde(rename = "porte", default)]
    pub by_size: Option<BTreeMap<Size, HpLineRule>>,
}

/// Uma linha de `derivados.pv.porte`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct HpLineRule {
    pub base: f64,
    #[serde(rename = "vigorMult")]
    pub stamina_mult: f64,
}

/// `derivados.pv.massa`: a Vida pela massa, da criatura.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct HpByMass {
    #[serde(rename = "conta")]
    pub table: Vec<HpMassRow>,
}

/// Uma linha da tabela de PV pela massa.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct HpMassRow {
    /// Até esta massa, inclusive; `null` na última linha.
    #[serde(rename = "ateKg")]
    pub up_to_kg: Option<f64>,
    pub base: f64,
    #[serde(rename = "vigorMult")]
    pub stamina_mult: f64,
    #[serde(rename = "vigorDivisor")]
    pub stamina_divisor: f64,
    /// A zona de transição do topo da linha, em kg.
    #[serde(rename = "zonaKg")]
    pub zone_kg: Option<[f64; 2]>,
}

/// `derivados.defesa` (Esquiva e Bloqueio).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct DefenseRules {
    pub mult: f64,
}

/// `derivados.defesaMental`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct MentalDefenseRules {
    pub mult: f64,
    #[serde(rename = "maisRaciocinio", default)]
    pub plus_wits: Option<bool>,
    #[serde(rename = "maisVontade", default)]
    pub plus_willpower: Option<bool>,
}

/// `derivados.defesaSocial`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SocialDefenseRules {
    pub mult: f64,
    /// Os termos somados (`compostura`, `sociabilidade`).
    #[serde(rename = "tracos")]
    pub traits: Vec<String>,
}

/// `derivados.iniciativa`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct InitiativeRules {
    #[serde(rename = "dado")]
    pub die: f64,
    /// As chaves somadas ao dado (`raciocinio`, `prontidao`).
    #[serde(rename = "soma")]
    pub sum: Vec<String>,
}

/// `derivados.energia`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct EnergyRules {
    pub divisor: f64,
    #[serde(rename = "centelhaMult")]
    pub spark_mult: f64,
    #[serde(rename = "maisVontade", default)]
    pub plus_willpower: Option<bool>,
}

/// `derivados.mana`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct ManaRules {
    #[serde(rename = "centelhaMult")]
    pub spark_mult: f64,
    #[serde(rename = "maisVontade", default)]
    pub plus_willpower: Option<bool>,
}

/// `derivados.danoForca`: a Força no dano por número de mãos.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct StrengthDamage {
    #[serde(rename = "umaMao")]
    pub one_hand: f64,
    #[serde(rename = "duasMaos")]
    pub two_hands: f64,
}

/// `combate`: o que os derivados da criatura e a régua do tempo leem.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
pub struct CombatRules {
    #[serde(rename = "distancia", default)]
    pub ranged: Option<RangedRules>,
    #[serde(rename = "movimento", default)]
    pub movement: Option<CombatMovement>,
    /// `pgr`: a régua do Preparo por classe e a tabela do livro (`reforma`).
    #[serde(default)]
    pub pgr: Option<PgrRules>,
    /// `rajada`: a rajada de golpes.
    #[serde(rename = "rajada", default)]
    pub flurry: Option<FlurryRules>,
    /// `dupla`: a empunhadura dupla.
    #[serde(rename = "dupla", default)]
    pub dual_wield: Option<DualWieldRules>,
}

/// `combate.pgr`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrRules {
    /// `preparo`: o Preparo por classe (o id da classe, `leve`, `arte`...).
    #[serde(rename = "preparo", default)]
    pub windup: Option<BTreeMap<String, WindupRule>>,
    /// `reforma`: a tabela "Preparo, Golpe e Recuperação" do livro, que a
    /// ficha mostra.
    #[serde(rename = "reforma", default)]
    pub reform: Option<PgrReform>,
}

/// `combate.pgr.reforma`: as linhas do livro, corpo a corpo, tiro e Arte.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrReform {
    #[serde(rename = "corpoACorpo", default)]
    pub melee: Vec<PgrRow>,
    #[serde(rename = "tiro", default)]
    pub shot: Vec<PgrRow>,
    /// `arte`: as linhas da Arte, uma por faixa de grau (a Velocidade vem do
    /// maior grau investido). O TypeScript da ficha não a lê; o Rust segue o
    /// livro.
    #[serde(rename = "arte", default)]
    pub art: Option<PgrArt>,
    /// `outroUso`: as armas que servem na mão e arremessadas.
    #[serde(rename = "outroUso", default)]
    pub other_use: Option<PgrOtherUses>,
}

/// `combate.pgr.reforma.outroUso` (a nota fica de fora).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrOtherUses {
    #[serde(rename = "armas", default)]
    pub weapons: Vec<PgrOtherUse>,
}

/// O outro uso de uma arma: a classe que escolhe a linha dele e, no arremesso, a Efetiva.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrOtherUse {
    pub id: String,
    /// `arremesso` na arma de mão, `haste` na azagaia.
    #[serde(rename = "classe")]
    pub class: String,
    /// `pericia`: a Habilidade da jogada nesse uso. Sem ela, o outro uso sai sem jogada.
    #[serde(rename = "pericia", default)]
    pub skill: Option<String>,
    /// `efetiva`: em metros, só no arremesso.
    #[serde(rename = "efetiva", default)]
    pub effective: Option<f64>,
}

/// `combate.pgr.reforma.arte`: o que a ficha lê da Arte (o `esticar` e a nota
/// ficam de fora).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrArt {
    /// `graus`: as linhas `arte-0-3`, `arte-4` e `arte-5-6`, sem armas.
    #[serde(rename = "graus", default)]
    pub grades: Vec<PgrRow>,
}

/// Uma linha da tabela do livro: a Velocidade repartida e as armas dela.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PgrRow {
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "velocidade")]
    pub speed: f64,
    #[serde(rename = "preparo")]
    pub windup: f64,
    #[serde(rename = "golpe")]
    pub blow: f64,
    #[serde(rename = "recuperacao")]
    pub recovery: f64,
    #[serde(rename = "armas", default)]
    pub weapons: Vec<String>,
    /// `extra`: o item extra que dá esta linha (o atlatl).
    #[serde(default)]
    pub extra: Option<String>,
}

/// Uma linha de `combate.pgr.preparo`: um Preparo fixo, ou a Velocidade mais
/// um ajuste.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct WindupRule {
    #[serde(rename = "fixo", default)]
    pub fixed: Option<f64>,
    #[serde(rename = "daVelocidade", default)]
    pub from_speed: Option<f64>,
}

/// `combate.rajada`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FlurryRules {
    /// `penDadosPorGolpeExtra`: os dados a menos por golpe a mais (-1).
    #[serde(rename = "penDadosPorGolpeExtra", default)]
    pub dice_per_extra_blow: Option<f64>,
    /// `penDadosAcumula`: a penalidade cresce a cada golpe.
    #[serde(rename = "penDadosAcumula", default)]
    pub penalty_accumulates: Option<bool>,
    /// `velocidadePorGolpeExtra`: os Ticks a mais por golpe a mais (2).
    #[serde(rename = "velocidadePorGolpeExtra", default)]
    pub speed_per_extra_blow: Option<f64>,
    /// `teto`: o teto de golpes por classe.
    #[serde(rename = "teto", default)]
    pub cap: Option<BTreeMap<String, Option<f64>>>,
    /// `corpoACorpo`: a rajada é só corpo a corpo.
    #[serde(rename = "corpoACorpo", default)]
    pub melee_only: Option<bool>,
}

/// `combate.dupla`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DualWieldRules {
    /// `penDados`: os dados a menos no golpe da mão hábil (-1).
    #[serde(rename = "penDados", default)]
    pub dice_penalty: Option<f64>,
    /// `penDadosAmbasAsMaos`: a segunda mão paga o mesmo.
    #[serde(rename = "penDadosAmbasAsMaos", default)]
    pub penalty_both_hands: Option<bool>,
    /// `cicloExtra`: os Ticks a mais por classe, no P/G/R.
    #[serde(rename = "cicloExtra", default)]
    pub extra_cycle: Option<BTreeMap<String, Option<f64>>>,
    /// `cicloExtraNoNormal`: os Ticks a mais no sistema normal.
    #[serde(rename = "cicloExtraNoNormal", default)]
    pub extra_cycle_normal: Option<f64>,
}

/// `combate.movimento`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct CombatMovement {
    /// `investida`: a Investida.
    #[serde(rename = "investida", default)]
    pub charge: Option<Charge>,
}

/// `combate.movimento.investida`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct Charge {
    /// Quantas vezes a Força entra a mais no dano (1).
    #[serde(rename = "forcaExtra", default)]
    pub extra_strength: Option<f64>,
}

/// `combate.escalaPorTamanho`: a arma de outro Tamanho.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct ScaleBySize {
    #[serde(rename = "dadosPorCategoriaAcima")]
    pub dice_per_size_above: f64,
    #[serde(rename = "bonusPorCategoriaAbaixo")]
    pub bonus_per_size_below: f64,
}

/// `combate.distancia`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct RangedRules {
    #[serde(rename = "maxima", default)]
    pub maximum: Option<RangedMaximum>,
}

/// `combate.distancia.maxima`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct RangedMaximum {
    /// A Força acima da qual o arco conta como esta (8).
    #[serde(rename = "forcaAcimaDeContaComo", default)]
    pub bow_strength_cap: Option<f64>,
}

/// As trilhas de XP que o motor lê pelo nome.
pub const XP_NAMED: [&str; 5] = [
    "tecnica",
    "arte",
    "efeito",
    "especialidadePrimaria",
    "especialidadeSecundaria",
];

/// Lê `regras.json` a partir do texto, com tudo o que o motor lê (a ficha, a
/// criatura, o gerador do site).
pub fn parse_rules(json: &str) -> Result<Rules, DataError> {
    let sheet: SheetRules = crate::json::parse(json)?;
    let extra: RulesExtra = crate::json::parse(json)?;
    let rules = Rules {
        sheet,
        creature: extra.creature,
        hp_by_mass: extra.derived.pv.mass,
        scale_by_size: extra.combat.scale_by_size,
        arcane_full: extra.arcane,
        spark_scale: extra.spark_scale,
        willpower_scale: extra.willpower_scale,
    };
    check_sheet_rules(&rules.sheet)?;
    let check = check_fn;
    check(
        rules.size_accuracy.order.len() == rules.creature.size.cuts_m2.len() + 1,
        "porteAcerto.ordem",
        "a ordem tem um Tamanho a mais que os cortes de área",
    )?;
    check(
        !rules.hp_by_mass.table.is_empty()
            && rules
                .hp_by_mass
                .table
                .last()
                .is_some_and(|row| row.up_to_kg.is_none()),
        "derivados.pv.massa.conta",
        "a última linha não tem limite (ateKg nulo)",
    )?;
    // A zona de escolha da linha de PV olha a linha seguinte da tabela; a
    // última não tem seguinte.
    check(
        rules
            .hp_by_mass
            .table
            .last()
            .is_some_and(|row| row.zone_kg.is_none()),
        "derivados.pv.massa.conta",
        "a última linha não pode ter zonaKg (a zona olha a linha seguinte)",
    )?;
    Ok(rules)
}

/// Lê só o que a ficha lê, do `regras.json` inteiro ou do JSON enxuto que o
/// gerador escreve na página (o [`SheetRules`] serializado). É o que a ilha da
/// ficha chama: sem o resto, o WebAssembly fica uns 13 KB menor com gzip.
pub fn parse_sheet_rules(json: &str) -> Result<SheetRules, DataError> {
    let sheet: SheetRules = crate::json::parse(json)?;
    check_sheet_rules(&sheet)?;
    Ok(sheet)
}

fn check_fn(ok: bool, path: &str, reason: &str) -> Result<(), DataError> {
    if ok {
        Ok(())
    } else {
        Err(DataError::invalid(path, reason))
    }
}

/// A validação dos campos da ficha: as trilhas de XP que o motor chama pelo
/// nome (os custos de Proeza, Arte, Efeito e Especialidade).
fn check_sheet_rules(rules: &SheetRules) -> Result<(), DataError> {
    for k in XP_NAMED {
        check_fn(
            rules.xp.track(k).is_some(),
            &format!("xp.{k}"),
            "a trilha falta",
        )?;
    }
    Ok(())
}

/// O JSON enxuto da página da ficha: o [`SheetRules`] lido do `regras.json`,
/// serializado (as chaves do arquivo, sem os `null` de campo que falta). É o
/// que a ilha lê de volta com [`parse_sheet_rules`].
#[cfg(not(target_arch = "wasm32"))]
pub fn sheet_rules_json(sheet: &SheetRules) -> Result<String, serde_json::Error> {
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.retain(|_, x| !x.is_null());
                m.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(sheet)?;
    strip(&mut v);
    Ok(v.to_string())
}

/// O que o card da ficha resumida lê de `regras.json`: só os números que o `resumoFicha` usa (os derivados da
/// ficha sem o Deslocamento, e as trilhas de XP). O resto do [`SheetRules`] (Força, Quase-Acerto, Arcano, a régua
/// do Preparo, os modificadores do combate...) o card não lê, e o desserializador derivado de cada um custava uns
/// 34 KB de gzip no pacote do card (tarefa 097). Lê e escreve as mesmas chaves do arquivo; [`parse_summary_rules`]
/// devolve um [`SheetRules`] com o que falta no valor padrão, para o motor receber o mesmo tipo de sempre.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SummaryRules {
    #[serde(rename = "derivados")]
    pub derived: SummaryDerived,
    pub xp: XpRules,
    /// `quaseAcerto`: o resumo traz o Quase-Acerto da arma em uso (o card não o mostra, mas `resumoFicha` o conta).
    #[serde(rename = "quaseAcerto", default)]
    pub near_miss: Option<NearMissRules>,
}

/// `derivados`, sem o `deslocamento`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SummaryDerived {
    pub pv: HpRules,
    #[serde(rename = "defesa")]
    pub defense: DefenseRules,
    #[serde(rename = "defesaMental")]
    pub mental_defense: MentalDefenseRules,
    #[serde(rename = "defesaSocial")]
    pub social_defense: SocialDefenseRules,
    #[serde(rename = "iniciativa")]
    pub initiative: InitiativeRules,
    #[serde(rename = "energia")]
    pub energy: EnergyRules,
    pub mana: ManaRules,
    #[serde(rename = "danoForca")]
    pub strength_damage: StrengthDamage,
}

impl From<SummaryRules> for SheetRules {
    fn from(s: SummaryRules) -> Self {
        SheetRules {
            creature_lift: CreatureLift::default(),
            size_accuracy: SizeAccuracy::default(),
            derived: DerivedRules {
                pv: s.derived.pv,
                defense: s.derived.defense,
                mental_defense: s.derived.mental_defense,
                social_defense: s.derived.social_defense,
                initiative: s.derived.initiative,
                energy: s.derived.energy,
                mana: s.derived.mana,
                strength_damage: s.derived.strength_damage,
                movement: MovementRules::default(),
            },
            combat: CombatRules::default(),
            near_miss: s.near_miss,
            xp: s.xp,
            appearance: AppearanceRules::default(),
            death: None,
            damage: None,
            strength: StrengthRules::default(),
            feat_scales: None,
            arcane: None,
            actions: None,
        }
    }
}

impl From<&SheetRules> for SummaryRules {
    fn from(s: &SheetRules) -> Self {
        SummaryRules {
            derived: SummaryDerived {
                pv: s.derived.pv.clone(),
                defense: s.derived.defense,
                mental_defense: s.derived.mental_defense,
                social_defense: s.derived.social_defense.clone(),
                initiative: s.derived.initiative.clone(),
                energy: s.derived.energy,
                mana: s.derived.mana,
                strength_damage: s.derived.strength_damage,
            },
            xp: s.xp.clone(),
            near_miss: s.near_miss.clone(),
        }
    }
}

/// Lê só o que o card da ficha resumida lê: o JSON enxuto de [`summary_rules_json`] (ou o `regras.json` inteiro,
/// que tem essas chaves). O resultado é um [`SheetRules`] com o resto no valor padrão, **só para o resumo**
/// (`sheet_summary`): as contas de Força, o Quase-Acerto e o Arcano dariam zero.
pub fn parse_summary_rules(json: &str) -> Result<SheetRules, DataError> {
    let lean: SummaryRules = crate::json::parse(json)?;
    let sheet = SheetRules::from(lean);
    check_sheet_rules(&sheet)?;
    Ok(sheet)
}

/// O JSON enxuto do card: o [`SummaryRules`] do [`SheetRules`] lido do `regras.json`, serializado (as chaves do
/// arquivo, sem os `null` de campo que falta). O card o lê de volta com [`parse_summary_rules`].
#[cfg(not(target_arch = "wasm32"))]
pub fn summary_rules_json(sheet: &SheetRules) -> Result<String, serde_json::Error> {
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.retain(|_, x| !x.is_null());
                m.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(SummaryRules::from(sheet))?;
    strip(&mut v);
    Ok(v.to_string())
}

/// Lê `acoes.desgaste` de `<content_dir>/data/regras.json`.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_strain(content_dir: &std::path::Path) -> Result<StrainRules, DataError> {
    #[derive(Deserialize)]
    struct File {
        #[serde(rename = "acoes")]
        actions: Actions,
    }
    #[derive(Deserialize)]
    struct Actions {
        #[serde(rename = "desgaste")]
        strain: StrainRules,
    }
    let (name, text) = crate::json::read_data_file(content_dir, "regras.json")?;
    let file: File = crate::json::parse(&text).map_err(|e| e.in_file(name))?;
    Ok(file.actions.strain)
}

/// Lê `<content_dir>/data/regras.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_rules(content_dir: &std::path::Path) -> Result<Rules, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "regras.json")?;
    parse_rules(&text).map_err(|e| e.in_file(name))
}
