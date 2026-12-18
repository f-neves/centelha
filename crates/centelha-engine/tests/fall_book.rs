//! Cair contra o livro: as constantes de `fall` são as do capítulo Ações · Corpo e Movimento, e a escada do
//! Amortecer, o fator do Tamanho e o exemplo de 10 m saem das contas como o livro mostra. Se alguém mudar o livro,
//! este teste acusa.

use centelha_data::bestiary::Size;
use centelha_engine::fall::{
    CUSHION_STEP_CM, CUSHION_STEP_DIFFICULTY, CushionRoll, FALL_DAMAGE_CEILING, FALL_TABLE,
    cushion_cm, cushioned_damage, fall, landing_difficulty, size_damage, size_factor, table_damage,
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

fn rolled(total: i32) -> CushionRoll {
    CushionRoll::Rolled {
        total,
        circumstance: 0,
    }
}

#[test]
fn the_fall_table_is_the_book() {
    let text = chapter();
    let mut rows: Vec<(i32, u32)> = Vec::new();
    let mut ceiling = None;
    let found = tables(&text, "### O dano");
    assert_eq!(found.len(), 1, "a seção do dano devia ter uma tabela");
    for row in &found[0] {
        for pair in row.chunks(2) {
            let [height, damage] = pair else { continue };
            if height.is_empty() {
                continue;
            }
            let h = i32::try_from(first_number(height) * 100).unwrap_or(0);
            let d = u32::try_from(first_number(damage)).unwrap_or(0);
            rows.push((h, d));
            if let Some(at) = damage.find("teto em") {
                ceiling = Some(u32::try_from(first_number(&damage[at..])).unwrap_or(0));
            }
        }
    }
    rows.sort_unstable();
    assert_eq!(rows, FALL_TABLE.to_vec());
    assert_eq!(ceiling, Some(FALL_DAMAGE_CEILING));
    assert!(text.contains("| 300 m ou mais | **304**, teto em **355** |"));
}

#[test]
fn the_cushion_ladder_is_the_book() {
    let text = chapter();
    let amortecer = section(&text, "### Amortecer · Reflexiva");
    let rule = format!(
        "**Cada Dificuldade de {CUSHION_STEP_DIFFICULTY} que o total supera tira {} metros da queda.**",
        CUSHION_STEP_CM / 100
    );
    assert!(
        amortecer.contains(&rule),
        "a regra do Amortecer mudou no livro"
    );
    assert!(amortecer.contains("lida por interpolação e arredondando para baixo"));
    assert!(amortecer.contains("Se sobrar menos de 2 metros, não há dano."));
    assert!(amortecer.contains("A escada segue sem teto, de 5 em 5."));
    let found = tables(&text, "### Amortecer · Reflexiva");
    assert_eq!(found.len(), 2, "o Amortecer devia ter a escada e o exemplo");
    let ladder = &found[0];
    assert_eq!(ladder.len(), 6, "a escada do Amortecer mudou de tamanho");
    for (k, row) in ladder.iter().enumerate() {
        let difficulty = i32::try_from(first_number(&row[0])).unwrap_or(0);
        let cut = first_number(&row[1]) * 100;
        let step = i32::try_from(k + 1).unwrap_or(0);
        assert_eq!(difficulty, step * CUSHION_STEP_DIFFICULTY, "degrau {step}");
        // superar é passar dela: a Dificuldade em si ainda é o degrau de baixo
        assert_eq!(
            cushion_cm(rolled(difficulty + 1)),
            cut,
            "supera {difficulty}"
        );
        assert_eq!(
            cushion_cm(rolled(difficulty)),
            cut - i64::from(CUSHION_STEP_CM),
            "iguala {difficulty}"
        );
    }
}

#[test]
fn the_ten_metre_example_is_the_book() {
    let text = chapter();
    assert!(text.contains("Uma queda de 10 metros para um Médio, pelo total da jogada:"));
    let found = tables(&text, "### Amortecer · Reflexiva");
    let example = &found[1];
    assert_eq!(example.len(), 6, "o exemplo de 10 m mudou de tamanho");
    for row in example {
        let total = i32::try_from(first_number(&row[0])).unwrap_or(0);
        let cut = if row[1] == "nada" {
            0
        } else {
            first_number(&row[1]) * 100
        };
        let left = i32::try_from(first_number(&row[2]) * 100).unwrap_or(0);
        let damage = u32::try_from(first_number(&row[3])).unwrap_or(0);
        let got = fall(1_000, rolled(total), Size::Medium);
        assert_eq!(cushion_cm(rolled(total)), cut, "total {total}");
        assert_eq!(got.table_cm, left, "total {total}");
        assert_eq!(got.damage, damage, "total {total}");
        assert_eq!(got.prone, damage > 0, "total {total}");
    }
}

#[test]
fn the_size_factor_is_the_book() {
    let text = chapter();
    let tamanho = section(&text, "### O Tamanho");
    assert!(tamanho.contains(
        "multiplicado pelo fator do **Tamanho da postura atual**, arredondando para baixo"
    ));
    let found = tables(&text, "### O Tamanho");
    assert_eq!(found.len(), 1);
    let rows = &found[0];
    let names: Vec<&str> = rows.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(names, ["Minúsculo", "Miúdo", "Pequeno", "Médio ou maior"]);
    let groups: [&[Size]; 4] = [
        &[Size::Minuscule],
        &[Size::Tiny],
        &[Size::Small],
        &[
            Size::Medium,
            Size::Large,
            Size::Huge,
            Size::Immense,
            Size::Colossal,
        ],
    ];
    for (row, sizes) in rows.iter().zip(groups) {
        let factor = match row[1].split(',').next().unwrap_or("").trim() {
            "0" => (0, 1),
            "¼" => (1, 4),
            "½" => (1, 2),
            "1" => (1, 1),
            other => bad(&format!("fator desconhecido no livro: {other}")),
        };
        let ten = u32::try_from(first_number(&row[2])).unwrap_or(0);
        for &size in sizes {
            assert_eq!(size_factor(size), factor, "{size:?}");
            let got = fall(1_000, CushionRoll::NotRolled, size);
            assert_eq!(got.damage, ten, "{size:?}");
            assert_eq!(got.prone, ten > 0, "{size:?}");
        }
    }
    // Size::ALL inteiro está na tabela
    let listed: usize = groups.iter().map(|g| g.len()).sum();
    assert_eq!(listed, Size::ALL.len());
}

#[test]
fn the_circumstance_moves_the_ladder_as_the_book_says() {
    let text = chapter();
    assert!(text.contains(
        "No Amortecer, a Circunstância move a escada inteira: com −2, os degraus ficam em 3, 8, 13, e assim por diante."
    ));
    let soft = |total| CushionRoll::Rolled {
        total,
        circumstance: -2,
    };
    // com −2 os degraus ficam em 3, 8, 13: superar 3 tira 2 m, superar 8 tira 4 m
    assert_eq!(cushion_cm(soft(3)), 0);
    assert_eq!(cushion_cm(soft(4)), 200);
    assert_eq!(cushion_cm(soft(8)), 200);
    assert_eq!(cushion_cm(soft(9)), 400);
    assert_eq!(cushion_cm(soft(14)), 600);
    let hard = |total| CushionRoll::Rolled {
        total,
        circumstance: 2,
    };
    assert_eq!(cushion_cm(hard(7)), 0);
    assert_eq!(cushion_cm(hard(8)), 200);
}

#[test]
fn the_table_reads_between_the_lines_rounding_down() {
    assert_eq!(table_damage(199), 0);
    assert_eq!(table_damage(0), 0);
    assert_eq!(table_damage(-500), 0);
    assert_eq!(table_damage(200), 5);
    assert_eq!(table_damage(250), 6); // 5 + 2·50/100
    assert_eq!(table_damage(299), 6); // 5 + 2·99/100 = 6,98
    assert_eq!(table_damage(600), 13); // 11 + 5·100/200 = 13,5
    assert_eq!(table_damage(29_999), 303);
    assert_eq!(table_damage(30_000), 304);
    assert_eq!(table_damage(100_000), 304);
    assert_eq!(table_damage(i32::MAX), 304);
}

#[test]
fn the_size_rounds_down() {
    // 2 m: 5 na tabela; Miúdo 5/4 = 1,25, Pequeno 2,5
    assert_eq!(size_damage(5, Size::Tiny), 1);
    assert_eq!(size_damage(5, Size::Small), 2);
    assert_eq!(size_damage(3, Size::Tiny), 0);
    assert_eq!(size_damage(304, Size::Colossal), 304);
    assert_eq!(size_damage(u32::MAX, Size::Small), u32::MAX / 2);
    assert_eq!(size_damage(u32::MAX, Size::Medium), u32::MAX);
    // Miúdo a 2 m: dano 1, Caído; a menos de 2 m, de pé
    assert_eq!(
        fall(200, CushionRoll::NotRolled, Size::Tiny),
        centelha_engine::fall::Fall {
            table_cm: 200,
            damage: 1,
            prone: true
        }
    );
    assert!(!fall(199, CushionRoll::NotRolled, Size::Colossal).prone);
    // Minúsculo nunca toma dano nem fica Caído
    assert_eq!(
        fall(i32::MAX, CushionRoll::NotRolled, Size::Minuscule).damage,
        0
    );
    assert!(!fall(i32::MAX, CushionRoll::NotRolled, Size::Minuscule).prone);
}

#[test]
fn the_damage_never_goes_down_with_the_height_nor_up_with_the_roll_or_the_size() {
    let mut before = 0;
    for h in -100..=31_000 {
        let d = table_damage(h);
        assert!(d >= before, "{h} cm: {d} < {before}");
        assert!(d <= FALL_DAMAGE_CEILING);
        before = d;
    }
    for h in (0..=31_000).step_by(37) {
        let mut last = cushioned_damage(h, CushionRoll::NotRolled);
        for total in -10..80 {
            let d = cushioned_damage(h, rolled(total));
            assert!(d <= last, "{h} cm, total {total}");
            last = d;
            let mut by_size = 0;
            for size in Size::ALL {
                let f = fall(h, rolled(total), size);
                assert!(f.damage >= by_size, "{h} cm, total {total}, {size:?}");
                assert!(f.damage <= d);
                assert_eq!(f.prone, f.damage > 0);
                by_size = f.damage;
            }
        }
    }
    assert_eq!(cushion_cm(rolled(i32::MIN)), 0);
    assert_eq!(cushion_cm(rolled(1)), 0);
    assert_eq!(cushion_cm(rolled(0)), 0);
    assert_eq!(
        cushion_cm(CushionRoll::Rolled {
            total: i32::MAX,
            circumstance: i32::MIN
        }),
        (i64::from(i32::MAX) - i64::from(i32::MIN) - 1) / 5 * 200
    );
    assert_eq!(fall(i32::MAX, rolled(i32::MAX), Size::Medium).damage, 0);
    assert_eq!(
        fall(i32::MIN, CushionRoll::NotRolled, Size::Medium).damage,
        0
    );
}

#[test]
fn the_landing_difficulty_is_the_book() {
    let text = chapter();
    let found = tables(&text, "### Amortecer · Reflexiva");
    // a escada: a linha que tira 6 m é a do Perito, e o livro diz que ele salta 6 metros e pousa de pé
    let perito = found[0]
        .iter()
        .find(|row| row[1] == "6 m")
        .unwrap_or_else(|| bad("a escada não tem a linha de 6 m"));
    assert_eq!(perito[2], "Perito");
    assert!(text.contains("Um Perito salta 6 metros e pousa de pé."));
    let perito_d = i32::try_from(first_number(&perito[0])).unwrap_or(0);
    assert_eq!(landing_difficulty(600, Size::Medium), Some(perito_d));
    // o exemplo de 10 m: o primeiro total com Dano 0 supera a D, que é (total − 1) para baixo ao múltiplo de 5
    assert!(text.contains("Uma queda de 10 metros para um Médio"));
    let clean = found[1]
        .iter()
        .find(|row| first_number(&row[3]) == 0)
        .unwrap_or_else(|| bad("o exemplo não tem total sem dano"));
    let total = i32::try_from(first_number(&clean[0])).unwrap_or(0);
    let example_d = (total - 1) / CUSHION_STEP_DIFFICULTY * CUSHION_STEP_DIFFICULTY;
    assert_eq!(landing_difficulty(1_000, Size::Medium), Some(example_d));
    // e o total anterior do exemplo, que ainda machuca, não supera essa D
    let before = found[1]
        .iter()
        .take_while(|row| first_number(&row[3]) > 0)
        .last()
        .unwrap_or_else(|| bad("o exemplo não tem total com dano"));
    assert!(first_number(&before[0]) <= i64::from(example_d));
    assert_eq!(landing_difficulty(999, Size::Medium), Some(20));
    assert_eq!(landing_difficulty(1_000, Size::Small), Some(25));
    assert_eq!(landing_difficulty(200, Size::Tiny), Some(5));
    assert_eq!(landing_difficulty(199, Size::Colossal), None);
    assert_eq!(landing_difficulty(30_000, Size::Minuscule), None);
    assert_eq!(landing_difficulty(i32::MIN, Size::Medium), None);
    assert_eq!(landing_difficulty(i32::MAX, Size::Medium), Some(53_687_090));
}

#[test]
fn the_landing_difficulty_is_the_least_that_lands_clean() {
    for h in (-50..=31_000).step_by(7) {
        for size in Size::ALL {
            let plain = fall(h, CushionRoll::NotRolled, size);
            match landing_difficulty(h, size) {
                None => assert_eq!(plain.damage, 0, "{h} cm, {size:?}"),
                Some(d) => {
                    assert_eq!(d % CUSHION_STEP_DIFFICULTY, 0);
                    // superar dá 0 e de pé; igualar ainda machuca e deixa Caído
                    assert_eq!(
                        fall(h, rolled(d + 1), size).damage,
                        0,
                        "{h} cm, {size:?}, D{d}"
                    );
                    assert!(!fall(h, rolled(d + 1), size).prone);
                    let at = fall(h, rolled(d), size);
                    assert!(at.damage > 0 && at.prone, "{h} cm, {size:?}, D{d}");
                }
            }
        }
    }
}
