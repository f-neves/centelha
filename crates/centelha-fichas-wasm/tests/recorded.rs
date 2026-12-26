//! O arquivo de pedidos e respostas de `?acao=por_peca` (`tests/fixtures/por-peca.json`): a tela o usa no servidor de
//! mentira, e a função do servidor vai ter de responder o mesmo.
//!
//! Parte do estado de um passo do cenário das fixtures da mesa (o `passo` vai escrito no arquivo), e cada resposta
//! começa de onde a anterior parou. Os números saem do módulo, e os eventos, o `hash` e o `seq`, do motor. Com
//! `FICHAS_FIXTURE=regravar`, o teste grava o arquivo em vez de conferir.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_fichas_wasm::creature::from_creature_id;
use centelha_fichas_wasm::piece::from_sheet_json;
use centelha_grid::board::{Board, wire};
use serde_json::{Value, json};

/// O passo de partida: o último antes dos que declaram.
const STEP: &str = "46-";

const MASTER: &str = "00000000-0000-4000-8000-000000000001";
const PLAYER: &str = "00000000-0000-4000-8000-000000000007";

/// Os limites da peça improvisada: os tetos da ficha do site (6, e a Raça soma 1 na Destreza). O Raciocínio desce a
/// zero, como no bestiário.
const LIMITS: [(&str, &str, i64, i64); 3] = [
    ("raciocinio", "o Raciocínio", 0, 6),
    ("prontidao", "a Prontidão", 0, 6),
    ("destreza", "a Destreza", 1, 7),
];

fn sheet_id(n: u32) -> String {
    format!("00000000-0000-4000-8000-0000000001{n:02}")
}

fn grid(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../centelha-grid/tests/fixtures/mesa")
        .join(name)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn bytes(base64: &str) -> Vec<u8> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0_u32, 0);
    for c in base64.bytes().filter(|&c| c != b'=') {
        let v = A.iter().position(|&a| a == c).unwrap();
        acc = (acc << 6) | u32::try_from(v).unwrap();
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap());
        }
    }
    out
}

/// Uma ficha da mesa: a linha que a lista da tela traz, e o texto que só o servidor lê.
struct Sheet {
    row: Value,
    text: String,
}

/// O que um jogador pode escrever num nome. O servidor não o muda: quem escapa é a tela.
const MARKUP: &str = "<script>alert(1)</script>";

/// As fichas da mesa: a completa, a de baixa estatura sem altura, a vaga, as três estragadas, a por preencher, a que
/// passa do teto e a que traz marcação no nome dela e no da arma (uma adaga com a classe trocada, para o aviso).
fn sheets() -> Vec<Sheet> {
    let complete = json!({"raca": "humano", "corpo": {"altura": 1.78, "massa": 74},
        "atributos": {"raciocinio": 3, "destreza": 4, "forca": 3, "vigor": 3},
        "habilidades": {"prontidao": 2, "atletismo": 2},
        "equipamento": {}});
    let small = json!({"raca": "halfling",
        "atributos": {"raciocinio": 2, "destreza": 4, "forca": 1, "vigor": 2},
        "habilidades": {"prontidao": 3}, "equipamento": {}});
    let broken = json!({"raca": "elfo", "atributos": {"raciocinio": 2.5, "destreza": 3}});
    let slot = json!({"raca": "elfo", "corpo": {"altura": 1.62},
        "atributos": {"raciocinio": 3, "destreza": 4, "forca": 2, "vigor": 2},
        "habilidades": {"prontidao": 3}, "equipamento": {}});
    let above =
        json!({"raca": "humano", "atributos": {"raciocinio": 3, "destreza": 40, "forca": 3}});
    let marked = json!({"raca": "humano", "corpo": {"altura": 1.7, "massa": 70},
        "atributos": {"raciocinio": 2, "destreza": 3, "forca": 2, "vigor": 2},
        "habilidades": {"prontidao": 1},
        "equipamento": {"conjuntos": [{"ativo": true, "maoHabil": {"ref": "a:adaga", "item": {
            "origem": "adaga", "nome": MARKUP, "tipo": "arma", "arma": {"classe": "haste", "ticks": 6,
            "dado": 1, "danoBonus": -2, "tipoDano": "perfurante"}}}}]}});
    let empty = json!({"raca": "humano", "atributos": {"destreza": 3}});
    let long = json!({"raca": "elfo", "notas": "a".repeat(600 * 1024)});
    [
        ("Ana", PLAYER, "aprovado", None, complete.to_string()),
        ("Tomás", PLAYER, "rascunho", None, small.to_string()),
        (
            "Ficha sem nome",
            MASTER,
            "rascunho",
            Some("Vaga do arqueiro"),
            slot.to_string(),
        ),
        ("Lista", MASTER, "rascunho", None, "[]".to_owned()),
        ("Quebrada", MASTER, "enviado", None, broken.to_string()),
        ("Comprida", MASTER, "rascunho", None, long.to_string()),
        ("Por preencher", PLAYER, "rascunho", None, empty.to_string()),
        ("Exagerada", PLAYER, "enviado", None, above.to_string()),
        (MARKUP, PLAYER, "rascunho", None, marked.to_string()),
    ]
    .into_iter()
    .zip(1..)
    .map(|((name, owner, status, slot, text), n)| Sheet {
        row: json!({"id": sheet_id(n), "nome": name, "dono_id": owner, "status": status,
            "vaga": slot, "raca": parse(&text).get("raca")}),
        text,
    })
    .collect()
}

fn refusal(code: &str, phrase: &str) -> Value {
    json!({"recusa": code, "frase": phrase})
}

/// A ficha da peça improvisada. A Força é zero, como na ficha sem ela: a improvisada não ergue ninguém. A Centelha 4 é só para o teto do Atributo chegar a 7: nenhum número da peça a lê.
fn improvised(origin: &Value, spark: u32) -> Value {
    json!({"centelha": spark,
        "atributos": {"raciocinio": origin["raciocinio"], "destreza": origin["destreza"], "forca": 0},
        "habilidades": {"prontidao": origin["prontidao"]},
        "equipamento": {}})
}

/// Tudo o que os limites da improvisada deixam vira peça, e a Centelha da ficha montada não muda número nenhum.
#[test]
fn every_improvised_piece_within_the_limits_is_a_piece() {
    let [wits, alertness, dexterity] = LIMITS.map(|(_, _, min, max)| min..=max);
    for w in wits {
        for a in alertness.clone() {
            for d in dexterity.clone() {
                let origin = json!({"raciocinio": w, "prontidao": a, "destreza": d});
                let n = parse(&from_sheet_json(&improvised(&origin, 4).to_string()));
                assert_eq!(n["erro"], Value::Null, "{origin}: {n}");
                if d <= 6 {
                    let plain = from_sheet_json(&improvised(&origin, 0).to_string());
                    assert_eq!(n, parse(&plain), "{origin}");
                }
            }
        }
    }
}

/// Os números da origem, ou a recusa. A ficha que é uma vaga ainda não tem jogador: entra como peça do Mestre.
fn numbers(origin: &Value, owner: &Value, sheets: &[Sheet]) -> Result<Value, Value> {
    let text = match origin["tipo"].as_str().unwrap() {
        "criatura" => from_creature_id(origin["id"].as_str().unwrap()),
        "ficha" => match sheets.iter().find(|s| s.row["id"] == origin["id"]) {
            Some(s) if !s.row["vaga"].is_null() && owner != "mestre" => {
                return Err(refusal(
                    "vaga_sem_jogador",
                    "esta ficha é uma vaga, sem jogador: ela entra como peça do Mestre",
                ));
            }
            Some(s) => from_sheet_json(&s.text),
            None => {
                return Err(refusal("ficha_desconhecida", "a mesa não tem esta ficha"));
            }
        },
        "improvisada" => {
            for (key, name, min, max) in LIMITS {
                if !(min..=max).contains(&origin[key].as_i64().unwrap()) {
                    return Err(refusal(
                        "improvisada_fora_do_limite",
                        &format!("{name} da peça improvisada vai de {min} a {max}"),
                    ));
                }
            }
            from_sheet_json(&improvised(origin, 4).to_string())
        }
        other => panic!("{other}"),
    };
    let n = parse(&text);
    match n["erro"].as_str() {
        Some(code) => Err(refusal(code, n["detalhe"].as_str().unwrap())),
        None => Ok(n),
    }
}

/// A partida: o instantâneo, que anda a cada resposta, e a lista das peças postas.
struct Table {
    map: String,
    sheets: Vec<Sheet>,
    snapshot: Vec<u8>,
    list: Vec<Value>,
}

impl Table {
    fn answer(&mut self, ask: &Value) -> Value {
        let origin = &ask["origem"];
        let mut n = match numbers(origin, &ask["dono"], &self.sheets) {
            Ok(n) => n,
            Err(refused) => return refused,
        };
        if n["alcance"].is_null() {
            if ask["alcance"].is_null() {
                return refusal(
                    "falta_alcance",
                    "a fonte não diz o alcance desta criatura: diga você, em centímetros",
                );
            }
            n["alcance"] = ask["alcance"].clone();
        }
        let hidden = ask["escondida"] == true;
        let intent = json!({
            "v": if hidden { 2 } else { 1 },
            "tipo": if hidden { "por_escondida" } else { "por" },
            "peca": ask["peca"],
            "corpo": {
                "pos": ask["pos"], "raio": n["raio"], "direcao": ask["direcao"], "de_pe": true,
                "lado": ask["lado"], "fah": n["fah"], "alcance": n["alcance"], "altura": n["altura"],
                "apoio": n["apoio"], "dono": ask["dono"], "passos": n["passos"],
                "chaves": {"iniciativa": 0, "raciocinio": n["raciocinio"], "prontidao": n["prontidao"],
                    "destreza": n["destreza"], "d6": 0},
            },
        });
        let reply = parse(&wire::intent(
            &self.snapshot,
            &self.map,
            "mestre",
            &intent.to_string(),
        ));
        if reply.get("recusa").is_some() {
            return reply;
        }
        self.snapshot = bytes(reply["instantaneo"].as_str().unwrap());
        let of = |kind: &str| {
            if origin["tipo"] == kind {
                origin["id"].clone()
            } else {
                Value::Null
            }
        };
        let piece = json!({"peca": ask["peca"], "nome": ask["nome"], "origem": origin["tipo"],
            "ficha": of("ficha"), "criatura": of("criatura"), "numeros": n});
        self.list.push(piece.clone());
        json!({"eventos": reply["eventos"], "hash": reply["hash"], "seq": self.seq(), "peca": piece})
    }

    fn seq(&self) -> u64 {
        Board::decode(&self.snapshot).unwrap().seq()
    }
}

/// Os pedidos, na ordem: o nome, a peça, o lugar, o dono, se entra escondida, a origem e o alcance digitado.
fn requests() -> Vec<(&'static str, Value)> {
    let ask = |piece: u32, name: &str, pos: [i32; 2], origin: Value| {
        json!({"peca": piece, "nome": name, "pos": pos, "direcao": [1, 0], "lado": 1, "dono": "mestre",
            "escondida": true, "origem": origin})
    };
    let creature = |id: &str| json!({"tipo": "criatura", "id": id});
    let sheet = |n: u32| json!({"tipo": "ficha", "id": sheet_id(n)});
    let plain = |w: i64, a: i64, d: i64| json!({"tipo": "improvisada", "raciocinio": w, "prontidao": a, "destreza": d});
    let with = |mut v: Value, k: &str, x: Value| {
        v[k] = x;
        v
    };
    let shown = |v: Value, owner: u32| {
        with(
            with(with(v, "escondida", json!(false)), "dono", json!(owner)),
            "lado",
            json!(0),
        )
    };
    let xorn = || ask(24, "Xorn", [900, 500], creature("xorn"));
    vec![
        ("ficha", shown(ask(20, "Ana", [100, 900], sheet(1)), 7)),
        (
            "ficha-rascunho",
            shown(ask(21, "Tomás", [200, 900], sheet(2)), 8),
        ),
        (
            "criatura",
            ask(22, "Lobo cinzento", [900, 100], creature("lobo")),
        ),
        (
            "enxame",
            with(
                ask(
                    23,
                    "Ratos do porão",
                    [900, 300],
                    creature("enxame-de-ratos"),
                ),
                "escondida",
                json!(false),
            ),
        ),
        ("falta-alcance", xorn()),
        ("alcance-digitado", with(xorn(), "alcance", json!(120))),
        (
            "improvisada",
            ask(25, "Capanga", [900, 700], plain(2, 1, 3)),
        ),
        (
            "ficha-desconhecida",
            ask(26, "Ninguém", [900, 900], sheet(99)),
        ),
        ("ficha-vaga", ask(27, "Arqueiro", [300, 900], sheet(3))),
        (
            "vaga-sem-jogador",
            shown(ask(26, "Arqueiro", [900, 900], sheet(3)), 7),
        ),
        (
            "ficha-incompleta",
            ask(26, "Por preencher", [900, 900], sheet(7)),
        ),
        ("ficha-invalida", ask(26, "Lista", [900, 900], sheet(4))),
        (
            "ficha-numero-invalido",
            ask(26, "Quebrada", [900, 900], sheet(5)),
        ),
        (
            "ficha-longa-demais",
            ask(26, "Comprida", [900, 900], sheet(6)),
        ),
        (
            "ficha-acima-do-teto",
            ask(26, "Exagerada", [900, 900], sheet(8)),
        ),
        (
            "criatura-desconhecida",
            ask(26, "Nada", [900, 900], creature("nada")),
        ),
        (
            "improvisada-fora-do-limite",
            ask(26, "Capanga", [900, 900], plain(2, 1, 11)),
        ),
        (
            "numero-ocupado",
            ask(22, "Outro lobo", [900, 900], creature("lobo")),
        ),
        (
            "lugar-ocupado",
            ask(26, "Outro lobo", [900, 100], creature("lobo")),
        ),
        ("ficha-com-marcacao", ask(26, MARKUP, [900, 900], sheet(9))),
        // a que a prova da tela do Mestre põe
        (
            "improvisada-da-prova",
            ask(28, "Peça da prova", [700, 900], plain(3, 2, 4)),
        ),
    ]
}

fn recorded() -> Value {
    let step = std::fs::read_dir(grid("cenario"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|n| n.starts_with(STEP))
        .unwrap();
    let start = parse(&read(&grid("cenario").join(&step)))["resposta"].clone();
    let mut t = Table {
        map: read(&grid("mapa.json")),
        sheets: sheets(),
        snapshot: bytes(start["instantaneo"].as_str().unwrap()),
        list: Vec::new(),
    };
    let from = json!({"passo": STEP.trim_end_matches('-').parse::<u32>().unwrap(), "arquivo": step,
        "hash": start["hash"], "seq": t.seq()});
    let answers: Vec<Value> = requests()
        .iter()
        .map(|(name, ask)| json!({"nome": name, "pedido": ask, "resposta": t.answer(ask)}))
        .collect();
    // a leitura do banco vem pelo número da peça
    t.list.sort_by_key(|p| p["peca"].as_u64());
    let rows: Vec<&Value> = t.sheets.iter().map(|s| &s.row).collect();
    json!({"v": 1, "partida": from, "fichas": rows, "respostas": answers, "lista": t.list})
}

/// As fichas do arquivo, como o banco as guarda, para a prova da função do servidor. A comprida vai sem as letras, com
/// quantas são.
#[test]
fn the_sheets_of_the_recorded_answers_are_in_a_file() {
    let list: Vec<Value> = sheets()
        .iter()
        .map(|s| {
            let mut sheet = parse(&s.text);
            let letters = sheet["notas"].as_str().map(str::len);
            if letters.is_some() {
                sheet["notas"] = json!("");
            }
            json!({"id": s.row["id"], "ficha": sheet, "letras": letters})
        })
        .collect();
    same_as_the_file("por-peca-fichas.json", &json!(list));
}

fn same_as_the_file(name: &str, now: &Value) {
    let now = format!("{}\n", serde_json::to_string_pretty(now).unwrap());
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    if std::env::var("FICHAS_FIXTURE").as_deref() == Ok("regravar") {
        std::fs::write(&file, &now).unwrap();
    }
    assert_eq!(
        read(&file).replace("\r\n", "\n"),
        now,
        "rode com FICHAS_FIXTURE=regravar e confira o diff"
    );
}

#[test]
fn the_answers_the_screen_uses_come_from_the_engine() {
    let now = recorded();
    // cada caso dá o que o nome dele diz
    for a in now["respostas"].as_array().unwrap() {
        let (name, reply) = (a["nome"].as_str().unwrap(), &a["resposta"]);
        let accepted = [
            "ficha",
            "ficha-rascunho",
            "criatura",
            "enxame",
            "alcance-digitado",
            "improvisada",
            "improvisada-da-prova",
            "ficha-vaga",
            "ficha-com-marcacao",
        ];
        if accepted.contains(&name) {
            assert_eq!(reply["eventos"][0]["tipo"], "colocada", "{name}: {reply}");
            assert_eq!(reply["peca"]["peca"], a["pedido"]["peca"], "{name}");
        } else {
            assert_eq!(reply["recusa"], name.replace('-', "_"), "{name}: {reply}");
            assert!(!reply["frase"].as_str().unwrap().is_empty(), "{name}");
        }
    }
    let list = now["lista"].as_array().unwrap();
    let marked = list.iter().find(|p| p["nome"] == MARKUP).unwrap();
    let numbers = &marked["numeros"];
    assert_eq!(numbers["ataques"][0]["nome"], MARKUP);
    assert_eq!(
        numbers["avisos"],
        json!([{"codigo": "arma_diferente_do_livro", "ataque": MARKUP}])
    );
    let plain = now["lista"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["origem"] == "improvisada")
        .unwrap();
    for (key, n) in [("raciocinio", 2), ("prontidao", 1), ("destreza", 3)] {
        assert_eq!(plain["numeros"][key], n, "{plain}");
    }
    same_as_the_file("por-peca.json", &now);
}
