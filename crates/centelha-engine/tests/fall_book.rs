//! Quedas contra o livro: as constantes de `fall` são as do capítulo Ações · Corpo e Movimento, e o exemplo de 7 m,
//! o fator do Tamanho, a altura que mata e o tempo saem das contas como o livro mostra. Se alguém mudar o livro,
//! este teste acusa.

use centelha_data::bestiary::Size;
use centelha_engine::fall::{
    AIR_TICK_EVERY_CM_ABOVE, AIR_TICKS, Damage, FALL_DAMAGE_CEILING, HIGH_TABLE, LADDER, Landing,
    RECOVERY_MAX_TICKS, air_ticks, clean_total, difficulty, fall, final_damage, full_damage,
    high_damage, interrupts, recovery_ticks, size_damage, size_factor, spark_absorption,
};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn chapter() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/chapters/acoes-corpo-e-movimento.md");
    std::fs::read_to_string(path).unwrap_or_else(|_| bad("o capítulo não abriu"))
}

/// O texto da seção que começa em `title`, até o próximo título.
fn section<'a>(text: &'a str, title: &str) -> &'a str {
    let start = text
        .find(&format!("\n{title}\n"))
        .unwrap_or_else(|| bad("a seção não está no capítulo"));
    let body = &text[start + title.len() + 2..];
    let end = body.find("\n#").unwrap_or(body.len());
    &body[..end]
}

/// As tabelas da seção, cada uma com as linhas do corpo (sem o cabeçalho e o separador), as células sem `*`.
fn tables(text: &str, title: &str) -> Vec<Vec<Vec<String>>> {
    let mut out: Vec<Vec<Vec<String>>> = Vec::new();
    let mut current: Option<Vec<Vec<String>>> = None;
    for line in section(text, title).lines() {
        if !line.starts_with('|') {
            out.extend(current.take());
            continue;
        }
        let cells: Vec<String> = line
            .trim_matches('|')
            .split('|')
            .map(|c| c.replace('*', "").trim().to_string())
            .collect();
        match current.as_mut() {
            // a primeira linha é o cabeçalho
            None => current = Some(Vec::new()),
            Some(_)
                if cells
                    .iter()
                    .all(|c| c.chars().all(|ch| matches!(ch, '-' | ':'))) => {}
            Some(rows) => rows.push(cells),
        }
    }
    out.extend(current.take());
    out
}

/// O primeiro número inteiro do texto.
fn first_number(cell: &str) -> i64 {
    let digits: String = cell
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or_else(|_| bad("célula sem número"))
}

fn land(total: i32) -> Landing {
    Landing::Land {
        total,
        circumstance: 0,
    }
}

const fn dmg(dice: u32, flat: u32) -> Damage {
    Damage { dice, flat }
}

/// O dano como o livro escreve: "0", "2", "3d6".
fn parse_damage(cell: &str) -> Damage {
    match cell.split_once("d6") {
        Some((n, _)) => dmg(n.trim().parse().unwrap_or_else(|_| bad("dados")), 0),
        None => dmg(0, u32::try_from(first_number(cell)).unwrap_or(0)),
    }
}

#[test]
fn the_ladder_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### Aterrissar · Reflexiva");
    assert_eq!(found.len(), 1, "o Aterrissar devia ter uma tabela");
    let rows: Vec<(i32, i32, u32, u32)> = found[0]
        .iter()
        .map(|r| {
            let d = parse_damage(&r[2]);
            (
                i32::try_from(first_number(&r[0]) * 100).unwrap_or(0),
                i32::try_from(first_number(&r[1])).unwrap_or(0),
                d.dice,
                d.flat,
            )
        })
        .collect();
    assert_eq!(rows, LADDER.to_vec());
    let aterrissar = section(&text, "### Aterrissar · Reflexiva");
    assert!(aterrissar.contains("Cada **6 acima** da Dificuldade tira **1d6** do dano."));
    assert!(aterrissar.contains("a Dificuldade sobe 5 a cada 10 m (40 m, 55; 50 m, 60)"));
    assert!(aterrissar.contains("cada 6 acima da Dificuldade tira 3 dele"));
}

#[test]
fn the_high_table_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### O dano");
    assert_eq!(found.len(), 1, "a seção do dano devia ter uma tabela");
    let mut ceiling = None;
    let rows: Vec<(i32, u32)> = found[0]
        .iter()
        .map(|r| {
            if let Some(at) = r[1].find("teto em") {
                ceiling = Some(u32::try_from(first_number(&r[1][at..])).unwrap_or(0));
            }
            (
                i32::try_from(first_number(&r[0]) * 100).unwrap_or(0),
                u32::try_from(first_number(&r[1])).unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(rows, HIGH_TABLE.to_vec());
    assert_eq!(ceiling, Some(FALL_DAMAGE_CEILING));
    // os 63 dos 30 m são a média dos 18d6 da escada
    assert_eq!(dmg(18, 0).mean_tenths(), u64::from(HIGH_TABLE[0].1) * 10);
    assert!(section(&text, "### O dano").contains("menos <b>2 × Centelha</b>"));
}

#[test]
fn the_seven_metre_example_is_the_book() {
    let text = chapter();
    assert!(text.contains("**Exemplo, 7 m** (Dificuldade 10, 3d6). Com total 9, fica Caído e toma 3d6. Com 10, chega de pé e toma 3d6. Com 28, chega de pé sem dano. Com Centelha 3 e total 18: o 8 acima da Dificuldade tira 1d6, e o Mestre rola 2d6 − 6."));
    let m = Size::Medium;
    assert_eq!(difficulty(700), Some(10));
    assert_eq!(fall(700, land(9), m), fall(700, Landing::Plummet, m));
    assert_eq!(fall(700, land(9), m).damage, dmg(3, 0));
    assert!(fall(700, land(9), m).prone);
    assert_eq!(fall(700, land(10), m).damage, dmg(3, 0));
    assert!(!fall(700, land(10), m).prone);
    assert_eq!(fall(700, land(15), m).damage, dmg(3, 0));
    assert_eq!(fall(700, land(16), m).damage, dmg(2, 0));
    assert_eq!(fall(700, land(18), m).damage, dmg(2, 0));
    assert_eq!(fall(700, land(27), m).damage, dmg(1, 0));
    assert_eq!(fall(700, land(28), m).damage, dmg(0, 0));
    assert_eq!(clean_total(700, m), Some(28));
    // 2d6 − 6: a Centelha 3 tira 6 do que se rolou, nunca abaixo de 0
    assert_eq!(spark_absorption(3), 6);
    assert_eq!(
        (final_damage(9, 3), final_damage(6, 3), final_damage(2, 3)),
        (3, 0, 0)
    );
}

#[test]
fn the_ladder_reads_the_line_below_and_the_margin_as_the_book_says() {
    let m = Size::Medium;
    // entre duas linhas, a de baixo; abaixo de 1 m, nada
    assert_eq!((difficulty(99), full_damage(99)), (None, dmg(0, 0)));
    assert_eq!(fall(99, Landing::Plummet, m), fall(99, land(-50), m));
    assert!(!fall(99, Landing::Plummet, m).prone);
    assert_eq!(
        (difficulty(100), difficulty(299), difficulty(399)),
        (Some(2), Some(5), Some(5))
    );
    assert_eq!(
        (full_damage(299), full_damage(300), full_damage(399)),
        (dmg(0, 0), dmg(0, 2), dmg(0, 2))
    );
    assert_eq!(full_damage(2_999), dmg(15, 0));
    assert_eq!(
        (difficulty(3_000), full_damage(3_000)),
        (Some(50), dmg(18, 0))
    );
    // acima de 30 m: o fixo interpolado e +5 a cada 10 m completos
    assert_eq!(
        (difficulty(3_001), full_damage(3_001)),
        (Some(50), dmg(0, 63))
    );
    assert_eq!(
        (difficulty(3_999), difficulty(4_000), difficulty(5_000)),
        (Some(50), Some(55), Some(60))
    );
    assert_eq!(full_damage(3_500), dmg(0, 72));
    // a tabela até 30 m dá a linha de 30 m, e o total sem dano conta os fixos
    assert_eq!((high_damage(0), high_damage(3_000)), (63, 63));
    assert_eq!(clean_total(300, m), Some(11));
    assert_eq!(clean_total(4_000, m), Some(217));
    assert_eq!(clean_total(99, m), None);
    assert_eq!(full_damage(100_000), dmg(0, 304));
    // os 2 dos 3 m saem com 6 acima; acima de 30 m, cada 6 tira 3
    assert_eq!(fall(300, land(10), m).damage, dmg(0, 2));
    assert_eq!(fall(300, land(11), m).damage, dmg(0, 0));
    assert_eq!(fall(4_000, land(55), m).damage, dmg(0, 81));
    assert_eq!(fall(4_000, land(61), m).damage, dmg(0, 78));
    assert_eq!(fall(4_000, land(54), m), fallen(81));
    // a Circunstância soma à Dificuldade: na neve (−2), a de 10 vira 8
    let snow = |total| Landing::Land {
        total,
        circumstance: -2,
    };
    assert!(!fall(700, snow(8), m).prone);
    assert!(fall(700, snow(7), m).prone);
    assert_eq!(fall(700, snow(14), m).damage, dmg(2, 0));
}

fn fallen(flat: u32) -> centelha_engine::fall::Fall {
    centelha_engine::fall::Fall {
        damage: dmg(0, flat),
        prone: true,
    }
}

#[test]
fn the_size_factor_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### O Tamanho");
    assert_eq!(found.len(), 1, "o Tamanho devia ter uma tabela");
    let sizes = [Size::Minuscule, Size::Tiny, Size::Small, Size::Medium];
    let fractions = ["0", "¼", "½", "1"];
    assert_eq!(found[0].len(), sizes.len());
    for ((row, size), fraction) in found[0].iter().zip(sizes).zip(fractions) {
        assert!(row[1].starts_with(fraction), "{row:?}");
        let ten = size_damage(full_damage(1_000), size);
        let want = if ten.is_zero() {
            "0".to_owned()
        } else {
            format!("{}d6", ten.dice)
        };
        assert_eq!(row[2], want, "{row:?}");
    }
    assert_eq!(size_factor(Size::Small), (1, 2));
    for big in [Size::Large, Size::Huge, Size::Immense, Size::Colossal] {
        assert_eq!(size_factor(big), (1, 1));
    }
    // o fixo se divide igual, para baixo
    assert_eq!(size_damage(dmg(0, 2), Size::Small), dmg(0, 1));
    assert_eq!(size_damage(dmg(0, 2), Size::Tiny), dmg(0, 0));
    assert_eq!(size_damage(dmg(7, 81), Size::Tiny), dmg(1, 20));
    // a margem vem antes do Tamanho
    assert_eq!(fall(700, land(16), Size::Small).damage, dmg(1, 0));
    assert_eq!(clean_total(1_000, Size::Small), Some(49));
    assert_eq!(clean_total(1_000, Size::Minuscule), Some(25));
}

/// A menor altura, em metros inteiros, em que despencar (pela média) menos a Centelha chega a `need` décimos.
fn first_height(spark: u32, need: u64) -> i64 {
    (1..=400)
        .find(|&m: &i64| {
            let h = i32::try_from(m * 100).unwrap_or(0);
            let mean = fall(h, Landing::Plummet, Size::Medium).damage.mean_tenths();
            mean.saturating_sub(u64::from(spark_absorption(spark)) * 10) >= need
        })
        .unwrap_or_else(|| bad("nenhuma altura"))
}

#[test]
fn the_height_that_kills_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### A altura que mata um não mata outro");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), 4);
    for row in &found[0] {
        // a Centelha da linha, no texto de quem cai ("Herói · Vigor 6, Centelha 2"); sem ela, 0
        let spark = row[0].find("Centelha").map_or(0, |at| {
            u32::try_from(first_number(&row[0][at..])).unwrap_or_else(|_| bad("Centelha"))
        });
        let hp = u64::try_from(first_number(&row[1])).unwrap_or(0);
        assert_eq!(
            first_number(&row[2]),
            i64::from(spark_absorption(spark)),
            "{row:?}"
        );
        // desmaia: o dano iguala o PV; morre: chega a −(PV ÷ 2), o dano chega a 1,5 × PV
        assert_eq!(
            first_height(spark, hp * 10),
            first_number(&row[3]),
            "desmaia {row:?}"
        );
        assert_eq!(
            first_height(spark, hp * 15),
            first_number(&row[4]),
            "morre {row:?}"
        );
    }
}

#[test]
fn the_time_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### Quanto tempo a queda leva");
    assert_eq!(found.len(), 1);
    let rows = &found[0];
    assert_eq!(rows.len(), AIR_TICKS.len() + 1);
    let m = Size::Medium;
    // o teto da Recuperação, lido do texto ("no máximo 5")
    let cap = |cell: &str| {
        let at = cell
            .find("no máximo")
            .unwrap_or_else(|| bad("célula sem teto"));
        u32::try_from(first_number(&cell[at..])).unwrap_or_else(|_| bad("teto"))
    };
    for (row, &(top, ticks)) in rows.iter().zip(AIR_TICKS.iter()) {
        // a faixa fecha no número dela: o topo é o último número da célula
        let last: i64 = row[0]
            .split(|c: char| !c.is_ascii_digit())
            .rfind(|s| !s.is_empty())
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| bad("altura"));
        assert_eq!(last * 100, i64::from(top), "{row:?}");
        let air = if ticks == 0 {
            "instantâneo".to_owned()
        } else {
            format!("{ticks} Tick")
        };
        assert!(row[1].starts_with(&air), "{row:?}");
        assert_eq!(air_ticks(top), ticks);
        let rec = recovery_ticks(top, m, 170);
        if rec == 0 {
            assert_eq!(row[2], "nenhuma", "{row:?}");
        } else if top <= 2_000 {
            assert_eq!(row[2], format!("{rec} Tick"), "{row:?}");
        } else {
            assert!(row[2].starts_with("igual aos Ticks no ar"), "{row:?}");
            assert_eq!(cap(&row[2]), RECOVERY_MAX_TICKS, "{row:?}");
            assert_eq!(rec, ticks.min(cap(&row[2])), "{row:?}");
        }
        let cont = if interrupts(top, m, 170) {
            "é interrompida"
        } else {
            "continua"
        };
        assert_eq!(row[3], cont, "{row:?}");
    }
    // a última linha: acima do topo da tabela, +1 Tick a cada 50 m (ou fração; o número que fecha a faixa é dela)
    let last = rows.last().unwrap_or_else(|| bad("tabela vazia"));
    let (top, ticks) = AIR_TICKS[AIR_TICKS.len() - 1];
    assert!(last[0].starts_with("acima de"), "{last:?}");
    assert_eq!(first_number(&last[0]) * 100, i64::from(top), "{last:?}");
    assert!(last[1].contains("+1 Tick a cada 50 m"), "{last:?}");
    let every = last[1]
        .find("a cada")
        .map(|at| first_number(&last[1][at..]))
        .unwrap_or_else(|| bad("passo"));
    assert_eq!(every * 100, i64::from(AIR_TICK_EVERY_CM_ABOVE), "{last:?}");
    for k in 1..=4_i32 {
        let step = AIR_TICK_EVERY_CM_ABOVE * k;
        assert_eq!(air_ticks(top + step), ticks + k.unsigned_abs(), "{k}");
        assert_eq!(
            air_ticks(top + step - AIR_TICK_EVERY_CM_ABOVE + 1),
            ticks + k.unsigned_abs(),
            "{k}"
        );
    }
    assert_eq!(cap(&last[2]), RECOVERY_MAX_TICKS, "{last:?}");
    assert_eq!(recovery_ticks(top + 1, m, 170), cap(&last[2]));
    assert_eq!(last[3], "é interrompida", "{last:?}");
    // acima de 300 m, +1 a cada 50 m ou fração
    assert_eq!(
        (air_ticks(30_001), air_ticks(35_000), air_ticks(35_001)),
        (10, 10, 11)
    );
    assert_eq!(recovery_ticks(100_000, m, 170), 5);
    assert_eq!(
        (
            air_ticks(200),
            air_ticks(201),
            air_ticks(800),
            air_ticks(801)
        ),
        (0, 1, 1, 2)
    );
}

#[test]
fn the_size_moves_the_recovery_as_the_book_says() {
    let text = chapter();
    assert!(text.contains(
        "um Grande de 3 m continua a ação até 9 m e tem 1 Tick de Recuperação de 9 m a 15 m"
    ));
    let l = Size::Large;
    assert_eq!(
        (interrupts(900, l, 300), recovery_ticks(900, l, 300)),
        (false, 0)
    );
    assert_eq!(
        (interrupts(901, l, 300), recovery_ticks(901, l, 300)),
        (true, 1)
    );
    assert_eq!(
        (
            recovery_ticks(1_500, l, 300),
            recovery_ticks(2_000, l, 300),
            recovery_ticks(2_001, l, 300)
        ),
        (1, 1, 3)
    );
    // o Enorme de 6 m: 1 Tick de 18 m a 30 m
    let h = Size::Huge;
    assert_eq!(
        (recovery_ticks(1_800, h, 600), recovery_ticks(1_801, h, 600)),
        (0, 1)
    );
    assert_eq!(
        (recovery_ticks(3_000, h, 600), recovery_ticks(3_001, h, 600)),
        (1, 4)
    );
    // o Médio e os menores usam os metros; o Minúsculo nunca entra em Recuperação
    assert_eq!(
        (
            recovery_ticks(500, Size::Small, 60),
            recovery_ticks(501, Size::Small, 60)
        ),
        (0, 1)
    );
    assert_eq!(recovery_ticks(5_000, Size::Minuscule, 5), 0);
    assert!(interrupts(501, Size::Minuscule, 5));
}

#[test]
fn the_damage_never_goes_down_with_the_height_nor_up_with_the_roll_or_the_size() {
    let sizes = [
        Size::Minuscule,
        Size::Tiny,
        Size::Small,
        Size::Medium,
        Size::Large,
    ];
    let mut last = 0;
    for h in (0..=40_000).step_by(25) {
        let mean = fall(h, Landing::Plummet, Size::Medium).damage.mean_tenths();
        assert!(mean >= last, "{h}");
        last = mean;
        assert!(full_damage(h).flat == 0 || full_damage(h).dice == 0);
        if h > 3_000 {
            assert_eq!(full_damage(h).flat, high_damage(h));
        }
        let mut before = u64::MAX;
        for total in -5..=250 {
            let f = fall(h, land(total), Size::Medium);
            assert!(f.damage.mean_tenths() <= before, "{h} {total}");
            before = f.damage.mean_tenths();
            if let Some(clean) = clean_total(h, Size::Medium) {
                assert_eq!(
                    f.damage.is_zero() && !f.prone,
                    total >= clean,
                    "{h} {total}"
                );
            }
        }
        for pair in sizes.windows(2) {
            let (a, b) = (
                size_damage(full_damage(h), pair[0]),
                size_damage(full_damage(h), pair[1]),
            );
            assert!(a.mean_tenths() <= b.mean_tenths(), "{h}");
        }
    }
}

/// L9 (resposta do autor de 19/12/2026): a Recuperação da queda no capítulo, como o relógio do Grid a conta (sem
/// ação nova, só a fora de hora e o desvio de área; sem abrir a guarda; do Tick seguinte ao pouso; a dívida soma).
#[test]
fn the_fall_rest_is_the_book() {
    let text = chapter();
    assert!(text.contains(
        "Nos Ticks de Recuperação da queda, não se declara ação nova; cabem a ação fora de hora e o desvio de área. \
         Esses Ticks não abrem a guarda: a Defesa só cai pelas condições (Caído, por exemplo). A contagem começa \
         depois do pouso: o primeiro Tick de Recuperação é o seguinte ao Tick em que a peça toca o chão. A dívida \
         soma: a que a peça já devia e a das ações fora de hora feitas nesses Ticks se pagam depois deles."
    ));
}
