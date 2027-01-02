//! Os desenhos de mapa da mesa (ADR 0023): a lista "Meus mapas", o desenho que se edita e o combate que se abre nele. Só o
//! Mestre da mesa lê e grava, e quem confere é o banco: para os outros, a recusa é a de mesa que não existe.
//!
//! | função | argumentos | devolve |
//! |---|---|---|
//! | `grid_desenhos_da_mesa` | `p_mesa` | as linhas, sem o texto, da última salva à mais antiga |
//! | `grid_ler_desenho` | `p_desenho` | a linha, com a `mesa` e o `texto` |
//! | `grid_criar_desenho` | `p_mesa`, `p_id`, `p_nome`, `p_texto` | a linha, na versão 1 |
//! | `grid_salvar_desenho` | `p_desenho`, `p_versao`, `p_texto` | `{ok, versao, mudado_em}`, com `recusa: "versao_velha"` se outra aba salvou antes |
//! | `grid_renomear_desenho` | `p_desenho`, `p_nome` | nada; a versão não muda |
//! | `grid_apagar_desenho` | `p_desenho` | nada |
//! | `grid_guardar_mapa` | `p_mesa`, `p_nome`, `p_texto` | o `id` do mapa: o igual que já existe, ou o novo |
//!
//! **A resposta perdida.** Criar com o mesmo `id`, nome e texto, salvar o texto que já está lá e guardar o mapa que já existe
//! não fazem nada de novo. Por isso o pedido que ficou sem resposta ([`DrawingFault::Unsure`]) se repete igual, sem medo. Abrir o
//! combate, não: quem diz se ele abriu é a lista.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::table_combats::NotOpened;

/// O nome mais comprido de um desenho, em letras.
pub const DRAWING_NAME_MAX: usize = 120;

/// Um desenho na lista da mesa.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TableDrawing {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    /// A versão do texto, que o salvar pede de volta.
    #[serde(rename = "versao")]
    pub version: i64,
    #[serde(rename = "criado_em")]
    pub created: String,
    /// Quando o texto mudou (a hora do banco, em ISO).
    #[serde(rename = "mudado_em")]
    pub changed: String,
    /// O tamanho do texto, em bytes.
    #[serde(rename = "tamanho")]
    pub size: u64,
}

/// Um desenho inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WholeDrawing {
    #[serde(flatten)]
    pub row: TableDrawing,
    #[serde(rename = "mesa")]
    pub table_id: String,
    #[serde(rename = "texto")]
    pub text: String,
}

/// O que o banco respondeu ao salvar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawingSaved {
    /// Está lá, nesta versão.
    Saved { version: i64, changed: String },
    /// Outra aba salvou antes, e nada se gravou. A versão é a que está lá.
    Stale { version: i64, changed: String },
}

/// Por que um pedido dos desenhos não deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingFault {
    /// Sem resposta que se leia: pode ter gravado. Repetir o mesmo pedido é seguro.
    Unsure,
    /// Não é o Mestre desta mesa, ou ela não existe.
    NotMaster,
    /// O desenho foi apagado, ou não é desta pessoa.
    Gone,
    /// O texto passa do teto.
    TooBig,
    /// A mesa chegou ao máximo de desenhos.
    Full,
    /// O `id` já tem dono: tentar com outro.
    IdTaken,
    /// O nome não serve.
    BadName,
    /// O banco do site ainda não tem os desenhos.
    NotYet,
    /// Outra recusa.
    Refused,
}

/// A falha, com a frase para quem lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingError {
    pub fault: DrawingFault,
    pub text: String,
}

impl DrawingError {
    /// A falha com a frase dada.
    pub fn new(fault: DrawingFault, text: &str) -> Self {
        Self {
            fault,
            text: text.to_owned(),
        }
    }
}

impl From<&Error> for DrawingError {
    fn from(e: &Error) -> Self {
        use DrawingFault as F;
        let (code, message) = match e {
            Error::Transport { .. } => {
                return Self::new(
                    F::Unsure,
                    "Sem conexão com o servidor. Confira a rede e tente de novo.",
                );
            }
            Error::Decode(_) => {
                return Self::new(
                    F::Unsure,
                    "A resposta do servidor chegou incompleta. Tente de novo.",
                );
            }
            Error::Http { code, message, .. } => (code.as_deref(), message.as_str()),
        };
        match (message, code) {
            ("mesa_inexistente", _) => {
                Self::new(F::NotMaster, "Só o Mestre da mesa vê os mapas dela.")
            }
            ("desenho_inexistente", _) => Self::new(F::Gone, "Este mapa não existe mais."),
            ("desenho_grande", _) => {
                Self::new(F::TooBig, "O mapa ficou grande demais: o máximo é 1 MB.")
            }
            ("desenhos_demais", _) => Self::new(
                F::Full,
                "Esta mesa já tem 50 mapas. Apague um antes de guardar outro.",
            ),
            ("id_recusado", _) => Self::new(
                F::IdTaken,
                "O servidor não aceitou o mapa novo. Tente de novo.",
            ),
            // as conferências da tabela: a única que chega aqui é a do nome
            (_, Some("23514" | "23502")) => Self::new(
                F::BadName,
                "O nome tem de ter de 1 a 120 letras, sem quebra de linha.",
            ),
            // a função ou a tabela que o PostgREST não conhece
            (_, Some("PGRST202" | "PGRST205")) => Self::new(
                F::NotYet,
                "Os mapas da mesa ainda não estão ligados no site.",
            ),
            // a falha do próprio servidor, no meio do caminho. Só depois das recusas conhecidas: as de código P0002 (a mesa ou
            // o desenho que não existe) também chegam com a situação 500
            _ if matches!(e, Error::Http { status: 500.., .. }) => Self::new(
                F::Unsure,
                "O servidor falhou. Tente de novo em um instante.",
            ),
            _ => Self {
                fault: F::Refused,
                text: format!("O servidor não aceitou: {message}"),
            },
        }
    }
}

/// O nome como o banco o aceita, sem os espaços das pontas; nada, se ele não serve.
pub fn drawing_name(text: &str) -> Option<&str> {
    let name = text.trim();
    let size = name.chars().count();
    ((1..=DRAWING_NAME_MAX).contains(&size) && !name.chars().any(char::is_control)).then_some(name)
}

/// `rpc('grid_desenhos_da_mesa', { p_mesa })`.
pub fn table_drawings_mutation(table_id: &str) -> Mutation {
    Mutation::rpc("grid_desenhos_da_mesa", Some(json!({ "p_mesa": table_id })))
}

/// `rpc('grid_ler_desenho', { p_desenho })`.
pub fn read_drawing_mutation(drawing_id: &str) -> Mutation {
    Mutation::rpc("grid_ler_desenho", Some(json!({ "p_desenho": drawing_id })))
}

/// `rpc('grid_criar_desenho', { p_mesa, p_id, p_nome, p_texto })`. O `id` é de quem pede.
pub fn create_drawing_mutation(table_id: &str, id: &str, name: &str, text: &str) -> Mutation {
    Mutation::rpc(
        "grid_criar_desenho",
        Some(json!({ "p_mesa": table_id, "p_id": id, "p_nome": name, "p_texto": text })),
    )
}

/// `rpc('grid_salvar_desenho', { p_desenho, p_versao, p_texto })`.
pub fn save_drawing_mutation(drawing_id: &str, version: i64, text: &str) -> Mutation {
    Mutation::rpc(
        "grid_salvar_desenho",
        Some(json!({ "p_desenho": drawing_id, "p_versao": version, "p_texto": text })),
    )
}

/// `rpc('grid_renomear_desenho', { p_desenho, p_nome })`.
pub fn rename_drawing_mutation(drawing_id: &str, name: &str) -> Mutation {
    Mutation::rpc(
        "grid_renomear_desenho",
        Some(json!({ "p_desenho": drawing_id, "p_nome": name })),
    )
}

/// `rpc('grid_apagar_desenho', { p_desenho })`.
pub fn delete_drawing_mutation(drawing_id: &str) -> Mutation {
    Mutation::rpc(
        "grid_apagar_desenho",
        Some(json!({ "p_desenho": drawing_id })),
    )
}

/// `rpc('grid_guardar_mapa', { p_mesa, p_nome, p_texto })`.
pub fn keep_map_mutation(table_id: &str, name: &str, text: &str) -> Mutation {
    Mutation::rpc(
        "grid_guardar_mapa",
        Some(json!({ "p_mesa": table_id, "p_nome": name, "p_texto": text })),
    )
}

/// A resposta do salvar.
#[derive(Deserialize)]
struct SaveAnswer {
    ok: bool,
    #[serde(rename = "recusa", default)]
    refusal: Option<String>,
    #[serde(rename = "versao")]
    version: i64,
    #[serde(rename = "mudado_em")]
    changed: String,
}

fn read<R: serde::de::DeserializeOwned>(data: Value) -> Result<R, Error> {
    serde_json::from_value(data).map_err(|e| Error::Decode(e.to_string()))
}

/// Por que a cópia do mapa não entrou na mesa: sem ela, nada abriu.
fn kept_error(e: &Error) -> NotOpened {
    let text = match e {
        Error::Http { message, .. } if message == "mapas_demais" => {
            "O combate não abriu: esta mesa já tem o máximo de mapas guardados para combates."
                .to_owned()
        }
        Error::Http { message, .. } if message == "mapas_sem_espaco" => {
            "O combate não abriu: os mapas guardados para combates desta mesa já ocupam todo o espaço dela."
                .to_owned()
        }
        Error::Http { message, .. } if message == "mapa_grande" => {
            "O combate não abriu: o mapa é grande demais.".to_owned()
        }
        Error::Http { message, .. } if message == "mesa_inexistente" => {
            "Só o Mestre da mesa abre um combate nela.".to_owned()
        }
        other => DrawingError::from(other).text,
    };
    NotOpened { text, maybe: false }
}

impl<T: Transport> Client<T> {
    /// Os desenhos da mesa, na ordem do banco.
    pub async fn table_drawings(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<Vec<TableDrawing>, Error> {
        let m = table_drawings_mutation(table_id);
        read(self.write(session, &m).await?.data)
    }

    /// Um desenho, com o texto.
    pub async fn read_drawing(
        &self,
        session: &Session,
        drawing_id: &str,
    ) -> Result<WholeDrawing, Error> {
        let m = read_drawing_mutation(drawing_id);
        read(self.write(session, &m).await?.data)
    }

    /// Guarda um desenho novo com o `id` dado, e devolve a linha dele.
    pub async fn create_drawing(
        &self,
        session: &Session,
        table_id: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Result<TableDrawing, Error> {
        let m = create_drawing_mutation(table_id, id, name, text);
        read(self.write(session, &m).await?.data)
    }

    /// Salva o texto por cima da versão que se abriu.
    pub async fn save_drawing(
        &self,
        session: &Session,
        drawing_id: &str,
        version: i64,
        text: &str,
    ) -> Result<DrawingSaved, Error> {
        let m = save_drawing_mutation(drawing_id, version, text);
        let a: SaveAnswer = read(self.write(session, &m).await?.data)?;
        let (version, changed) = (a.version, a.changed);
        match (a.ok, a.refusal.as_deref()) {
            (true, _) => Ok(DrawingSaved::Saved { version, changed }),
            (false, Some("versao_velha")) => Ok(DrawingSaved::Stale { version, changed }),
            (false, why) => Err(Error::Http {
                status: 200,
                code: None,
                message: why.unwrap_or("sem motivo").to_owned(),
            }),
        }
    }

    /// Troca o nome do desenho.
    pub async fn rename_drawing(
        &self,
        session: &Session,
        drawing_id: &str,
        name: &str,
    ) -> Result<(), Error> {
        let m = rename_drawing_mutation(drawing_id, name);
        self.write(session, &m).await.map(|_| ())
    }

    /// Apaga o desenho. Os combates abertos nele têm a própria cópia e seguem.
    pub async fn delete_drawing(&self, session: &Session, drawing_id: &str) -> Result<(), Error> {
        let m = delete_drawing_mutation(drawing_id);
        self.write(session, &m).await.map(|_| ())
    }

    /// Abre um combate no mapa de texto `text`, feito de um desenho chamado `name`, e devolve o `id` dele.
    ///
    /// O nome vai só para a lista do Mestre. O texto chega ao navegador do jogador: quem chama não põe o nome nele.
    pub async fn new_drawn_combat(
        &self,
        session: &Session,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Result<String, NotOpened> {
        let w = self
            .write(session, &keep_map_mutation(table_id, name, text))
            .await
            .map_err(|e| kept_error(&e))?;
        let map_id = w
            .data
            .as_str()
            .ok_or_else(|| kept_error(&Error::Decode("o mapa voltou sem id".to_owned())))?;
        self.combat_on(session, table_id, map_id).await
    }
}

/// O que a página dos mapas pede à sessão.
pub trait DrawingsApi {
    fn drawings(
        &self,
        table_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<Vec<TableDrawing>, DrawingError>>>;
    fn drawing(
        &self,
        drawing_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<WholeDrawing, DrawingError>>>;
    fn create_drawing(
        &self,
        table_id: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> impl Future<Output = crate::Remote<Result<TableDrawing, DrawingError>>>;
    fn save_drawing(
        &self,
        drawing_id: &str,
        version: i64,
        text: &str,
    ) -> impl Future<Output = crate::Remote<Result<DrawingSaved, DrawingError>>>;
    fn rename_drawing(
        &self,
        drawing_id: &str,
        name: &str,
    ) -> impl Future<Output = crate::Remote<Result<(), DrawingError>>>;
    fn delete_drawing(
        &self,
        drawing_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<(), DrawingError>>>;
    fn new_drawn_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> impl Future<Output = crate::Remote<Result<String, NotOpened>>>;
}
