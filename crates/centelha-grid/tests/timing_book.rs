//! A régua do tempo contra o livro, em três camadas (L1 da lista de lacunas da fita, aceita em 18/12/2026):
//! a tabela "Preparo, Golpe e Recuperação" do capítulo Combate Físico, a linha que a ficha mostra para cada arma
//! do catálogo (`sheet_anatomy`, em f64) e o `pgr` de cada ataque do bestiário. Se alguém mudar o livro ou os
//! dados, este teste acusa. A Rajada, a dupla e o Mirar saem das tabelas e do texto do mesmo capítulo.

use std::path::{Path, PathBuf};

use centelha_data::bestiary::{AttackClass, Timing as CreatureTiming};
use centelha_data::rules::PgrRow;
use centelha_data::{SheetRules, Weapon, load_bestiary, load_weapons, parse_sheet_rules};
use centelha_engine::sheet::{other_use_line, sheet_anatomy, sheet_book_row};
use centelha_engine::ticks::{
    BookLine, TickError, book_line, creature_line, dual_extra_ticks, flurry_cap_ticks, weapon_line,
};
use centelha_engine::timeline::TimeClass;
use centelha_grid::clock::{Action, ActionKind, Clock, ClockEvent, ClockRefusal, Mode};
use centelha_grid::timing::{
    AIM_MAX_TICKS, DUAL_BLOWS, MAX_CYCLE_TICKS, Timing, TimingError, TimingPhase,
};
use serde_json::{Value, json};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn chapter() -> String {
    std::fs::read_to_string(content().join("chapters/combate.md"))
        .unwrap_or_else(|_| bad("o capítulo não abriu"))
}

fn rules() -> SheetRules {
    let text = std::fs::read_to_string(content().join("data/regras.json"))
        .unwrap_or_else(|_| bad("regras.json"));
    parse_sheet_rules(&text).unwrap_or_else(|_| bad("regras.json não leu"))
}

fn weapons() -> Vec<Weapon> {
    load_weapons(&content()).unwrap_or_else(|_| bad("armas.json não leu"))
}

/// O texto da seção que começa em `title`, até o próximo título.
fn section<'a>(text: &'a str, title: &str) -> &'a str {
    let start = text
        .find(&format!("\n{title}\n"))
        .unwrap_or_else(|| bad(&format!("a seção {title} não está no capítulo")));
    let body = &text[start + title.len() + 2..];
    let end = body.find("\n#").unwrap_or(body.len());
    &body[..end]
}

/// A primeira tabela da seção: as linhas do corpo (sem o cabeçalho e o separador), as células sem `*`.
fn table(text: &str, title: &str) -> Vec<Vec<String>> {
    let rows: Vec<Vec<String>> = section(text, title)
        .lines()
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            l.trim_matches('|')
                .split('|')
                .map(|c| c.replace('*', "").trim().to_owned())
                .collect()
        })
        .collect();
    rows.into_iter().skip(2).collect()
}

fn int(cell: &str) -> u32 {
    cell.trim()
        .parse()
        .unwrap_or_else(|_| bad(&format!("número: {cell}")))
}

/// Os números da célula, em ordem ("5, 7 e 9").
fn ints(cell: &str) -> Vec<u32> {
    cell.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(int)
        .collect()
}

fn timing(l: BookLine) -> Timing {
    let t =
        Timing::new(l.windup, l.blow, l.recovery).unwrap_or_else(|e| bad(&format!("{l:?}: {e}")));
    assert_eq!(t.speed(), l.speed, "{l:?}");
    t
}

/// As linhas de `combate.pgr.reforma`: corpo a corpo, tiro e os graus da Arte.
fn reform(rules: &SheetRules) -> Vec<PgrRow> {
    let r = rules
        .combat
        .pgr
        .as_ref()
        .and_then(|p| p.reform.as_ref())
        .unwrap_or_else(|| bad("sem reforma"));
    r.melee
        .iter()
        .chain(&r.shot)
        .chain(r.art.iter().flat_map(|a| a.grades.iter()))
        .cloned()
        .collect()
}

fn row_named<'a>(rows: &'a [PgrRow], name: &str) -> &'a PgrRow {
    rows.iter()
        .find(|r| r.name.as_deref() == Some(name))
        .unwrap_or_else(|| bad(&format!("sem a linha {name} na reforma")))
}

const TABLE: &str = "## Preparo, Golpe e Recuperação";

/// Camada 1: cada linha da tabela do capítulo, a Arte inclusive, é a linha da `reforma` com o mesmo nome, em
/// inteiros.
#[test]
fn the_chapter_table_is_the_reform() {
    let text = chapter();
    let rules = rules();
    let rows = reform(&rules);
    assert!(
        section(&text, TABLE).contains("Toda arma tem **ao menos 1 Tick de Preparo**"),
        "a regra do Preparo mínimo"
    );
    let found = table(&text, TABLE);
    assert_eq!(
        found.len(),
        rows.len(),
        "as linhas da reforma, com as três da Arte"
    );
    let mut matched = 0;
    for row in &found {
        let (name, speed, windup, blow, recovery) = (
            &row[0],
            int(&row[1]),
            int(&row[2]),
            int(&row[3]),
            int(&row[4]),
        );
        assert_eq!(blow, 1, "o Golpe é sempre 1 Tick: {row:?}");
        let t =
            Timing::new(windup, blow, recovery).unwrap_or_else(|e| bad(&format!("{row:?}: {e}")));
        assert_eq!(t.speed(), speed, "{row:?}");
        let l = book_line(row_named(&rows, name)).unwrap_or_else(|e| bad(&format!("{name}: {e}")));
        assert_eq!(
            (l.speed, l.windup, l.blow, l.recovery),
            (speed, windup, blow, recovery),
            "{name}"
        );
        matched += 1;
    }
    assert_eq!(matched, rows.len());
}

/// A Arte pela Velocidade do maior grau: as três linhas do capítulo são o que a fronteira e a ficha dão a uma
/// peça de classe `arte`, e nenhuma cai na fórmula velha (que daria Recuperação 0).
#[test]
fn the_art_is_the_chapter() {
    let text = chapter();
    let rules = rules();
    let weapons = weapons();
    let arts: Vec<Vec<String>> = table(&text, TABLE)
        .into_iter()
        .filter(|r| r[0].starts_with("Arte"))
        .collect();
    assert_eq!(arts.len(), 3);
    for row in &arts {
        let (speed, windup, blow, recovery) =
            (int(&row[1]), int(&row[2]), int(&row[3]), int(&row[4]));
        let item = json!({ "nome": "Bola de Fogo", "ticks": speed, "classe": "arte" });
        let l =
            weapon_line(&rules, &weapons, &item).unwrap_or_else(|e| bad(&format!("{row:?}: {e}")));
        assert_eq!(
            (l.speed, l.windup, l.blow, l.recovery),
            (speed, windup, blow, recovery),
            "{row:?}"
        );
        let a = sheet_anatomy(&rules, &weapons, &item);
        assert_eq!(
            (a.windup, a.blows, a.recovery, a.cycle),
            (
                f64::from(windup),
                f64::from(blow),
                f64::from(recovery),
                f64::from(speed)
            ),
            "a ficha: {row:?}"
        );
        let t = timing(l);
        assert_eq!(t.blow_ticks().collect::<Vec<_>>(), vec![windup]);
    }
}

/// Camada 2: em cada arma do catálogo, a linha inteira é a que a ficha mostra (`sheet_anatomy`, em f64); a arma
/// sem linha no livro é recusada, e não cai na fórmula velha.
#[test]
fn every_catalog_weapon_is_the_sheet() {
    let rules = rules();
    let weapons = weapons();
    let mut with_line = 0;
    let mut without: Vec<String> = Vec::new();
    for w in &weapons {
        let ticks = w.stats.as_ref().and_then(|s| s.ticks);
        let item = json!({ "id": w.id, "nome": w.name, "ticks": ticks });
        let a = sheet_anatomy(&rules, &weapons, &item);
        match weapon_line(&rules, &weapons, &item) {
            Ok(l) => {
                let as_f64 = |v: u32| f64::from(v);
                assert_eq!(
                    (
                        as_f64(l.windup),
                        as_f64(l.blow),
                        as_f64(l.recovery),
                        as_f64(l.speed)
                    ),
                    (a.windup, a.blows, a.recovery, a.cycle),
                    "{}",
                    w.id
                );
                timing(l);
                with_line += 1;
            }
            Err(TickError::NoBookLine) => {
                assert!(sheet_book_row(&rules, &weapons, &item).is_none());
                without.push(w.id.clone());
            }
            Err(e) => bad(&format!("{}: {e}", w.id)),
        }
    }
    assert!(with_line >= 50, "só {with_line} armas com linha");
    assert_eq!(
        without, WITHOUT_BOOK_LINE,
        "as armas sem linha no livro mudaram"
    );
}

/// L10 e a Investida só corpo a corpo: a recarga é a tag `recarga` do catálogo (as três bestas) e a distância é a
/// classe de tempo da linha (`distancia` ou `arremesso`); a classe explícita do item manda (a adaga lançada). O
/// capítulo diz as duas regras.
#[test]
fn the_reload_and_the_range_are_the_catalog() {
    let rules = rules();
    let weapons = weapons();
    let mut reloads = Vec::new();
    for w in &weapons {
        let ticks = w.stats.as_ref().and_then(|s| s.ticks);
        let class = w.stats.as_ref().map(|s| s.class);
        for item in [
            json!({ "id": w.id, "ticks": ticks }),
            json!({ "nome": w.name, "ticks": ticks }),
        ] {
            let Ok(l) = weapon_line(&rules, &weapons, &item) else {
                continue;
            };
            assert_eq!(
                l.ranged,
                matches!(class, Some(AttackClass::Ranged | AttackClass::Thrown)),
                "{item}"
            );
            assert_eq!(l.reload, w.tags.iter().any(|t| t == "recarga"), "{item}");
            assert!(!l.reload || l.ranged, "{item}");
            if l.reload && item.get("id").is_some() {
                reloads.push(w.id.clone());
            }
        }
    }
    assert_eq!(reloads, ["besta-pequena", "besta-media", "besta-grande"]);
    // a classe explícita manda: a adaga lançada é arremesso, e a arma fora do catálogo não recarrega
    let thrown = json!({ "id": "adaga", "ticks": 5, "classe": "arremesso" });
    if let Ok(l) = weapon_line(&rules, &weapons, &thrown) {
        assert!(l.ranged && !l.reload);
    }
    let melee = json!({ "id": "adaga", "ticks": 5 });
    let l = weapon_line(&rules, &weapons, &melee).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(!l.ranged && !l.reload);
    let text = chapter();
    assert!(
        section(&text, "### Investida")
            .contains("A Investida é só corpo a corpo: arco, besta e arremesso não investem.")
    );
    assert!(text.contains("O Grid trava o passo da besta no Preparo, inclusive no primeiro Tick de graça, e diz por quê: para andar, a peça desiste da recarga primeiro, e então anda."));
    assert!(!text.contains("O Grid não trava o passo sozinho"));
}

/// As armas do catálogo sem linha na tabela do livro: nenhuma.
const WITHOUT_BOOK_LINE: [&str; 0] = [];

/// Toda arma do catálogo é citada pelo id numa linha da reforma, com a Velocidade dela; e o outro uso das armas de
/// mão e da azagaia é o que o livro diz, com a Efetiva.
#[test]
fn every_weapon_is_named_and_the_second_use_is_the_book() {
    let rules = rules();
    let weapons = weapons();
    let rows = reform(&rules);
    for w in &weapons {
        let ticks = w.stats.as_ref().and_then(|s| s.ticks);
        assert!(
            rows.iter()
                .any(|r| Some(r.speed) == ticks && r.weapons.contains(&w.id)),
            "{} não está em nenhuma linha",
            w.id
        );
    }
    let of = |id: &str| {
        let w = weapons
            .iter()
            .find(|w| w.id == id)
            .unwrap_or_else(|| bad(id));
        let ticks = w.stats.as_ref().and_then(|s| s.ticks);
        let l =
            other_use_line(&rules, &json!({ "id": id, "ticks": ticks })).unwrap_or_else(|| bad(id));
        (l.thrown, l.effective, l.windup, l.recovery, l.cycle)
    };
    assert_eq!(of("adaga"), (true, Some(6.0), 3.0, 1.0, 5.0));
    assert_eq!(of("lanca"), (true, Some(10.0), 3.0, 2.0, 6.0));
    assert_eq!(of("tridente"), (true, Some(8.0), 3.0, 2.0, 6.0));
    assert_eq!(of("arpao"), (true, Some(8.0), 3.0, 2.0, 6.0));
    assert_eq!(of("azagaia"), (false, None, 2.0, 3.0, 6.0));
    // a linha do Aríete é só dele: outra arma pesada de Velocidade 9 segue sem linha
    let ram = json!({ "id": "ariete", "ticks": 9 });
    let own = weapon_line(&rules, &weapons, &ram).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((own.windup, own.blow, own.recovery), (5, 1, 3));
    let homemade = json!({ "nome": "Garras", "classe": "pesada", "ticks": 9 });
    assert_eq!(
        weapon_line(&rules, &weapons, &homemade),
        Err(TickError::NoBookLine)
    );
    // o livro diz o mesmo
    let text = chapter();
    for said in [
        "A **Adaga** arremessada usa a do Arremesso médio (3/1/1).",
        "A **Lança**, o **Tridente** e o **Arpão** arremessados usam a do Arremesso pesado (3/1/2).",
        "na mão, sem arremessar, usa a da Lança (2/1/3).",
    ] {
        assert!(section(&text, TABLE).contains(said), "{said}");
    }
    let gear = std::fs::read_to_string(content().join("chapters/armas-e-armaduras.md"))
        .unwrap_or_else(|_| bad("o capítulo das armas não abriu"));
    assert!(gear.contains("A **Adaga** tem Efetiva de **6 m**; a **Lança**, de **10 m**; o **Tridente** e o **Arpão**, de **8 m**."));
    // as marcadas `arremessável` com classe de mão são as quatro
    let hand: Vec<&str> = weapons
        .iter()
        .filter(|w| w.tags.iter().any(|t| t == "arremessável"))
        .filter(|w| w.stats.as_ref().map(|s| s.class) != Some(AttackClass::Thrown))
        .map(|w| w.id.as_str())
        .collect();
    assert_eq!(hand, ["adaga", "lanca", "tridente", "arpao"]);
}

/// Camada 3: cada ataque do bestiário com `pgr` dá a mesma linha em inteiros, com a forma do livro; o que cita a
/// arma herda a linha dela.
#[test]
fn every_creature_attack_is_the_book() {
    let rules = rules();
    let weapons = weapons();
    let creatures = load_bestiary(&content()).unwrap_or_else(|_| bad("bestiário"));
    let (mut own, mut by_weapon, mut ranged) = (0, 0, 0);
    for c in &creatures {
        for a in &c.attacks {
            if let Some(t) = &a.timing {
                let l = creature_line(t, a.class)
                    .unwrap_or_else(|e| bad(&format!("{} {}: {e}", c.id, a.name)));
                // a distância vem da classe do ataque, e o ataque natural não recarrega
                assert_eq!(
                    (l.ranged, l.reload),
                    (
                        matches!(a.class, Some(AttackClass::Ranged | AttackClass::Thrown)),
                        false
                    ),
                    "{} {}",
                    c.id,
                    a.name
                );
                ranged += usize::from(l.ranged);
                let tm = timing(l);
                assert_eq!(
                    (tm.windup(), tm.blows(), tm.recovery()),
                    (
                        u32::try_from(t.windup).unwrap_or(0),
                        u32::try_from(t.blow).unwrap_or(0),
                        u32::try_from(t.recovery).unwrap_or(0)
                    ),
                    "{} {}",
                    c.id,
                    a.name
                );
                own += 1;
            } else if let Some(id) = &a.weapon {
                let w = weapons
                    .iter()
                    .find(|w| &w.id == id)
                    .unwrap_or_else(|| bad(&format!("{}: a arma {id} não existe", c.id)));
                let ticks = w.stats.as_ref().and_then(|s| s.ticks);
                let item = json!({ "id": id, "ticks": ticks });
                timing(
                    weapon_line(&rules, &weapons, &item)
                        .unwrap_or_else(|e| bad(&format!("{} {id}: {e}", c.id))),
                );
                by_weapon += 1;
            } else {
                bad::<()>(&format!("{} {}: sem pgr e sem arma", c.id, a.name));
            }
        }
    }
    assert!(
        own >= 400 && by_weapon >= 50 && ranged >= 20,
        "{own} com pgr, {by_weapon} pela arma, {ranged} a distância"
    );
}

/// A Investida da criatura: o ataque natural a distância (o sopro, o cuspe, o raio) não investe, como a arma a
/// distância; o corpo a corpo investe. A linha vem do `creature_line`, com a classe do ataque.
#[test]
fn the_creature_charge_is_melee_only() {
    let creatures = load_bestiary(&content()).unwrap_or_else(|_| bad("bestiário"));
    let (mut refused, mut taken) = (0, 0);
    for c in &creatures {
        for a in &c.attacks {
            let Some(t) = &a.timing else { continue };
            let l = creature_line(t, a.class)
                .unwrap_or_else(|e| bad(&format!("{} {}: {e}", c.id, a.name)));
            let Ok(timing) = Timing::new(l.windup, l.blow, l.recovery) else {
                continue;
            };
            let mut clock = Clock::new(Mode::Pgr);
            clock.join(1);
            let got = clock.apply(ClockEvent::Declare {
                piece: 1,
                action: Action {
                    timing,
                    kind: ActionKind::Strike {
                        charge: true,
                        jumping: false,
                        off_hand_guard: false,
                        dual: false,
                        ranged: l.ranged,
                        reload: l.reload,
                    },
                },
            });
            if l.ranged {
                assert_eq!(
                    got,
                    Err(ClockRefusal::ChargeNeedsMelee),
                    "{} {}",
                    c.id,
                    a.name
                );
                refused += 1;
            } else {
                assert_eq!(got, Ok(()), "{} {}", c.id, a.name);
                taken += 1;
            }
        }
    }
    assert!(
        refused >= 20 && taken >= 300,
        "{refused} recusadas, {taken} aceitas"
    );
}

/// A fronteira recusa número quebrado e diz o campo (CB16); a régua recusa ação sem Preparo.
#[test]
fn fractions_and_bad_lines_are_refused() {
    let rules = rules();
    let base = row_named(&reform(&rules), "Leve").clone();
    let with = |f: fn(&mut PgrRow)| {
        let mut r = base.clone();
        f(&mut r);
        book_line(&r)
    };
    assert_eq!(
        with(|r| r.windup = 1.5),
        Err(TickError::Fraction("preparo"))
    );
    assert_eq!(with(|r| r.blow = 0.5), Err(TickError::Fraction("golpe")));
    assert_eq!(
        with(|r| r.recovery = 2.5),
        Err(TickError::Fraction("recuperacao"))
    );
    assert_eq!(
        with(|r| r.speed = 5.5),
        Err(TickError::Fraction("velocidade"))
    );
    assert_eq!(with(|r| r.speed = 6.0), Err(TickError::Sum));
    assert_eq!(
        with(|r| r.windup = -1.0),
        Err(TickError::OutOfRange("preparo"))
    );
    let zero = CreatureTiming {
        windup: 0,
        blow: 1,
        recovery: 3,
    };
    let l = creature_line(&zero, None).unwrap_or_else(|_| bad("a fronteira lê o zero"));
    assert_eq!(
        Timing::new(l.windup, l.blow, l.recovery),
        Err(TimingError::NoWindup)
    );
    assert_eq!(Timing::new(1, 0, 3), Err(TimingError::NoBlow));
    // o ciclo vai até MAX_CYCLE_TICKS, e a conta não estoura
    let top = Timing::new(MAX_CYCLE_TICKS - 2, 1, 1).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(top.speed(), MAX_CYCLE_TICKS);
    assert_eq!(
        Timing::new(MAX_CYCLE_TICKS - 1, 1, 1),
        Err(TimingError::TooLong)
    );
    assert_eq!(Timing::new(u32::MAX, 1, 1), Err(TimingError::TooLong));
    assert_eq!(top.aim(1), Err(TimingError::TooLong));
    // a Arte fora das Velocidades do livro: recusada, sem cair na fórmula velha
    let weapons = weapons();
    for ticks in [4, 8] {
        let item = json!({ "nome": "Bola de Fogo", "ticks": ticks, "classe": "arte" });
        assert_eq!(
            weapon_line(&rules, &weapons, &item),
            Err(TickError::NoBookLine),
            "{item}"
        );
    }
    // a arma com a Velocidade fora do grupo da classe também
    let odd: Value = json!({ "id": "adaga", "ticks": 8 });
    assert_eq!(
        weapon_line(&rules, &weapons, &odd),
        Err(TickError::NoBookLine)
    );
}

/// A Rajada (L3): o teto pela classe e os ciclos com 1, 2 e 3 golpes, pela tabela do capítulo.
#[test]
fn the_flurry_is_the_chapter() {
    let text = chapter();
    let rules = rules();
    let rows = reform(&rules);
    let found = table(&text, "### Rajada: golpes extras com a mesma arma");
    assert_eq!(found.len(), 5);
    for row in &found {
        let class = match row[0].as_str() {
            "Leve" => TimeClass::Light,
            "Média" => TimeClass::Medium,
            "Haste média" | "Haste de Guerra" => TimeClass::Polearm,
            "Pesada" => TimeClass::Heavy,
            other => bad(other),
        };
        let cap = flurry_cap_ticks(&rules, class).unwrap_or_else(|e| bad(&format!("{row:?}: {e}")));
        assert_eq!(cap, int(&row[1]), "o teto: {row:?}");
        let one =
            timing(book_line(row_named(&rows, &row[0])).unwrap_or_else(|e| bad(&format!("{e}"))));
        let cycles: Vec<u32> = (1..=cap)
            .map(|n| {
                let f = one
                    .flurry(n, cap)
                    .unwrap_or_else(|e| bad(&format!("{row:?} {n}: {e}")));
                assert_eq!((f.windup(), f.blows()), (one.windup(), n), "{row:?}");
                f.speed()
            })
            .collect();
        assert_eq!(cycles, ints(&row[2]), "os ciclos: {row:?}");
        assert_eq!(one.flurry(cap + 1, cap), Err(TimingError::FlurryOutsideCap));
        assert_eq!(one.flurry(0, cap), Err(TimingError::FlurryOutsideCap));
    }
}

/// A dupla (L4): as linhas da tabela do capítulo saem da linha da arma e do `cicloExtra` da classe dela.
#[test]
fn the_dual_wield_is_the_chapter() {
    let text = chapter();
    let rules = rules();
    let rows = reform(&rules);
    let found = table(&text, "### Empunhadura dupla: um ataque por mão");
    assert_eq!(found.len(), 3);
    for row in &found {
        let (name, class) = if row[0].contains("leves") {
            ("Leve", TimeClass::Light)
        } else {
            ("Média", TimeClass::Medium)
        };
        let one =
            timing(book_line(row_named(&rows, name)).unwrap_or_else(|e| bad(&format!("{e}"))));
        let extra = dual_extra_ticks(&rules, class).unwrap_or_else(|e| bad(&format!("{e}")));
        let d = one
            .dual(extra)
            .unwrap_or_else(|e| bad(&format!("{row:?}: {e}")));
        assert_eq!(
            (d.windup(), d.blows(), d.recovery(), d.speed()),
            (int(&row[1]), int(&row[2]), int(&row[3]), int(&row[4])),
            "{row:?}"
        );
        assert_eq!(d.blows(), DUAL_BLOWS);
    }
    // a pesada, que a tabela não traz (L4): Preparo 3, 2 Golpes, o ciclo 7 + 1
    let heavy =
        timing(book_line(row_named(&rows, "Pesada")).unwrap_or_else(|e| bad(&format!("{e}"))));
    let extra = dual_extra_ticks(&rules, TimeClass::Heavy).unwrap_or_else(|e| bad(&format!("{e}")));
    let d = heavy.dual(extra).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        (d.windup(), d.blows(), d.recovery(), d.speed()),
        (3, 2, 3, 8)
    );
}

/// O Mirar (L3): até 3 Ticks a mais de Preparo, pelo exemplo do capítulo (a espada Média, Preparo 2 e
/// Velocidade 6: mirando 2, Preparo 4 e Velocidade 8; mirando 3, Preparo 5 e Velocidade 9).
#[test]
fn aiming_is_the_chapter() {
    let text = chapter();
    let aim = section(&text, "### Mirar: mais Preparo, mais Acerto");
    assert!(aim.contains("3 Ticks, +6, que é o teto"));
    assert!(aim.contains("leva o Preparo a 4, a Velocidade a 8"));
    assert!(aim.contains("Preparo 5, Velocidade 9"));
    let rules = rules();
    let medium = timing(
        book_line(row_named(&reform(&rules), "Média")).unwrap_or_else(|e| bad(&format!("{e}"))),
    );
    let two = medium.aim(2).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((two.windup(), two.speed()), (4, 8));
    let three = medium
        .aim(AIM_MAX_TICKS)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((three.windup(), three.speed()), (5, 9));
    assert_eq!(medium.aim(1).map(|t| (t.windup(), t.speed())), Ok((3, 7)));
    assert_eq!(medium.aim(0), Err(TimingError::AimOutsideRange));
    assert_eq!(medium.aim(4), Err(TimingError::AimOutsideRange));
    // na Rajada, o Mirar é só do primeiro golpe: o Preparo cresce, os golpes e a Recuperação ficam
    let flurry = medium.flurry(3, 3).unwrap_or_else(|e| bad(&format!("{e}")));
    let aimed = flurry.aim(1).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        (aimed.windup(), aimed.blows(), aimed.recovery()),
        (3, 3, flurry.recovery())
    );
    assert_eq!(flurry.flurry(2, 3), Err(TimingError::NotSingle));
    assert_eq!(flurry.dual(0), Err(TimingError::NotSingle));
}

/// A fase de cada Tick (L2), pelos exemplos do capítulo: a Besta Média declarada no Tick 0 fica em Preparo do 0
/// ao 8, golpeia no 9 e se recupera no 10 e no 11; duas adagas declaradas no Tick 3 golpeiam no 4.
#[test]
fn the_phase_of_each_tick_is_the_chapter() {
    let text = chapter();
    assert!(
        text.contains(
            "Ele fica dos Ticks 0 ao 8 em Preparo, sem sair do lugar, e no Tick 9 em Golpe"
        )
    );
    assert!(text.contains("e os Ticks 10 e 11 são de Recuperação"));
    assert!(text.contains("Duas adagas (Preparo 1) declaradas no <strong>Tick 3</strong> golpeiam no <strong>Tick 4</strong>"));
    let rules = rules();
    let rows = reform(&rules);
    let crossbow =
        timing(book_line(row_named(&rows, "Besta Média")).unwrap_or_else(|e| bad(&format!("{e}"))));
    let phases: Vec<TimingPhase> = (0..13).map(|t| crossbow.phase(t)).collect();
    let mut want = vec![TimingPhase::Windup; 9];
    want.extend([
        TimingPhase::Blow(0),
        TimingPhase::Recovery,
        TimingPhase::Recovery,
        TimingPhase::Idle,
    ]);
    assert_eq!(phases, want);
    let dagger =
        timing(book_line(row_named(&rows, "Leve")).unwrap_or_else(|e| bad(&format!("{e}"))));
    let declared = 3;
    assert_eq!(
        dagger
            .blow_ticks()
            .map(|k| declared + k)
            .collect::<Vec<_>>(),
        vec![4]
    );
    // a Rajada leve de 3: P no 0, Golpes no 1, 2 e 3, Recuperação do 4 ao 8, livre no 9
    let flurry = dagger.flurry(3, 3).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(flurry.blow_ticks().collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!(flurry.phase(3), TimingPhase::Blow(2));
    assert_eq!(flurry.phase(4), TimingPhase::Recovery);
    assert_eq!(flurry.phase(8), TimingPhase::Recovery);
    assert_eq!(flurry.phase(9), TimingPhase::Idle);
}
