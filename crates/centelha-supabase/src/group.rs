//! O Grupo da mesa (`mesa/grupo.astro`): as funções de vaga e as escritas do mestre
//! nas tabelas `mesas`, `mesa_membros` e `personagens`, como o site atual as chama.
//!
//! O pedido é o `rpc(nome, args)` ou o `update`/`delete` do `postgrest-js`
//! ([`Mutation`]); a segurança é do banco (ADR 0007, R22): cada função confere
//! sozinha quem pode e levanta uma exceção de texto, que o site mostra como
//! `'Erro: ' + error.message` ([`crate::flow_error_text`]). Nada aqui decide
//! quem pode, e os textos que a tela de hoje põe no lugar de algumas exceções
//! (`mesa/grupo.astro:633-639`) são da tela.
//!
//! Uma **vaga** é uma ficha que o mestre abriu para alguém assumir: tem `vaga`
//! (o rótulo) e `codigo_vaga` (seis caracteres hexadecimais, único entre as vagas
//! abertas) e fica com o mestre como dono até alguém a assumir.
//!
//! ## As cinco funções (todas da `migracao-12.sql`, a vigente; `grant execute` a `authenticated`)
//!
//! | função (linha) | chamada no site | argumentos | devolve | quem pode | exceções |
//! |---|---|---|---|---|---|
//! | `criar_vaga` (`:52`) | `grupo.astro:571` | `p_mesa`, `p_nome`, `p_conceito`, `p_vaga` | a `personagens` criada (`rascunho`, dono o mestre, `codigo_vaga` novo) | o mestre da mesa (`eh_mestre`) | `nao permitido`, `nao consegui gerar um codigo` |
//! | `atribuir_ficha` (`:79`) | `grupo.astro:612` | `p_id`, `p_user` | nada | o mestre da mesa da ficha; o destinatário tem de ser membro | `nao permitido`, `essa pessoa nao esta na mesa` |
//! | `liberar_ficha` (`:93`) | `grupo.astro:457` | `p_id`, `p_vaga` | o código novo (texto) | o mestre da mesa da ficha; devolve o dono ao mestre, volta a `rascunho` | `nao permitido` |
//! | `reivindicar_ficha` (`:114`) | `grupo.astro:464`, `628` | `p_codigo` | o `id` da ficha (uuid, texto) | quem tem sessão e é membro da mesa da vaga | `nao autenticado`, `codigo invalido ou ficha ja assumida`, `entre na mesa antes de assumir a ficha` |
//! | `regerar_codigo_vaga` (`:131`) | `grupo.astro:448` | `p_id` | o código novo (texto) | o mestre da mesa da ficha; a ficha tem de ser vaga | `nao permitido`, `essa ficha nao e uma vaga` |
//!
//! `criar_vaga` e `liberar_ficha` trocam o rótulo vazio por `Vaga` no banco; a
//! tela já manda `Vaga` quando o campo está vazio e tira as bordas do nome e do
//! conceito, e estas funções passam o que recebem.
//!
//! ## As escritas
//!
//! | escrita | chamada no site | pedido | quem pode (policy vigente) |
//! |---|---|---|---|
//! | [`set_record_strikes_mutation`] | `grupo.astro:224` | `update mesas set gravar_lances where id` | o mestre (`mesas_update`, `migracao.sql:199`) |
//! | [`set_starting_xp_mutation`] | `grupo.astro:238` | `update mesas set xp_inicial where id` | o mestre |
//! | [`set_reveal_mutation`] | `mesa-revelacao.ts:162` | `update mesas set revelar where id` | o mestre |
//! | [`set_member_role_mutation`] | `grupo.astro:714` | `update mesa_membros set papel where mesa_id and user_id` | o mestre (`membros_update`, `migracao.sql:209`) |
//! | [`remove_member_mutation`] | `grupo.astro:720` | `delete mesa_membros where mesa_id and user_id` | o mestre ou o próprio membro (`membros_delete`, `migracao-26.sql:93`) |
//! | [`delete_character_mutation`] | `grupo.astro:423` | `delete personagens where id` e `select id` | o dono ou o mestre da mesa (`pers_delete`, `migracao-26.sql:118`) |
//!
//! Um `update` ou `delete` que a policy esconde **não dá erro**: o PostgREST
//! responde 204 e nada muda. Só o `delete` de ficha e o `update` dos limites da criação
//! ([`set_creation_limits_mutation`]) pedem as linhas de volta (`.select('id')`), e [`Client::delete_character`] diz se alguma foi apagada.
//! A coluna `gravar_lances` vem da `migracao-30.sql`, `xp_inicial` da
//! `migracao-8.sql` e `revelar` da `migracao-14.sql`: num banco anterior o
//! PostgREST responde `PGRST204` (coluna não encontrada).

use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::flow::js_number_value;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::rows::{Character, MemberRole};

/// `rpc('criar_vaga', { p_mesa, p_nome, p_conceito, p_vaga })`.
pub fn create_slot_mutation(
    table_id: &str,
    name: &str,
    concept: &str,
    slot_label: &str,
) -> Mutation {
    Mutation::rpc(
        "criar_vaga",
        Some(json!({
            "p_mesa": table_id,
            "p_nome": name,
            "p_conceito": concept,
            "p_vaga": slot_label,
        })),
    )
}

/// `rpc('atribuir_ficha', { p_id, p_user })`.
pub fn assign_sheet_mutation(character_id: &str, user_id: &str) -> Mutation {
    Mutation::rpc(
        "atribuir_ficha",
        Some(json!({ "p_id": character_id, "p_user": user_id })),
    )
}

/// `rpc('liberar_ficha', { p_id, p_vaga })`.
pub fn release_sheet_mutation(character_id: &str, slot_label: &str) -> Mutation {
    Mutation::rpc(
        "liberar_ficha",
        Some(json!({ "p_id": character_id, "p_vaga": slot_label })),
    )
}

/// `rpc('reivindicar_ficha', { p_codigo })`.
pub fn claim_sheet_mutation(slot_code: &str) -> Mutation {
    Mutation::rpc("reivindicar_ficha", Some(json!({ "p_codigo": slot_code })))
}

/// `rpc('regerar_codigo_vaga', { p_id })`.
pub fn regenerate_slot_code_mutation(character_id: &str) -> Mutation {
    Mutation::rpc("regerar_codigo_vaga", Some(json!({ "p_id": character_id })))
}

/// `from('mesas').update({ gravar_lances }).eq('id', id)`.
pub fn set_record_strikes_mutation(table_id: &str, record: bool) -> Mutation {
    Mutation::update("mesas", json!({ "gravar_lances": record })).eq("id", table_id)
}

/// `from('mesas').update({ xp_inicial }).eq('id', id)`. `xp` é o número como a
/// tela o calcula ([`crate::xp_from_input`]); a coluna é inteira e o banco
/// recusa fração.
pub fn set_starting_xp_mutation(table_id: &str, xp: f64) -> Mutation {
    Mutation::update("mesas", json!({ "xp_inicial": js_number_value(xp) })).eq("id", table_id)
}

/// `update mesas set limites_criacao where id`, com a linha de volta: para quem não é o Mestre o banco responde sem erro
/// e sem linha. `limits` é o objeto só com os limites que existem, em inteiros, ou nulo.
pub fn set_creation_limits_mutation(table_id: &str, limits: &Value) -> Mutation {
    Mutation::update("mesas", json!({ "limites_criacao": limits }))
        .eq("id", table_id)
        .select("id")
}

/// `from('mesas').update({ revelar }).eq('id', id)`. `reveal` é o objeto como a
/// tela o guarda (`vida`, `ficha`, `energiaColegas`...); este crate não o
/// interpreta, e as chaves vão na ordem em que vêm.
pub fn set_reveal_mutation(table_id: &str, reveal: &Value) -> Mutation {
    Mutation::update("mesas", json!({ "revelar": reveal })).eq("id", table_id)
}

/// `from('mesa_membros').update({ papel }).eq('mesa_id', m).eq('user_id', u)`.
pub fn set_member_role_mutation(table_id: &str, user_id: &str, role: MemberRole) -> Mutation {
    Mutation::update("mesa_membros", json!({ "papel": role.as_str() }))
        .eq("mesa_id", table_id)
        .eq("user_id", user_id)
}

/// `from('mesa_membros').delete().eq('mesa_id', m).eq('user_id', u)`.
pub fn remove_member_mutation(table_id: &str, user_id: &str) -> Mutation {
    Mutation::delete("mesa_membros")
        .eq("mesa_id", table_id)
        .eq("user_id", user_id)
}

/// `from('personagens').delete().eq('id', id).select('id')`.
pub fn delete_character_mutation(character_id: &str) -> Mutation {
    Mutation::delete("personagens")
        .eq("id", character_id)
        .select("id")
}

fn decode<V: serde::de::DeserializeOwned>(data: Value) -> Result<V, Error> {
    serde_json::from_value(data).map_err(|e| Error::Decode(e.to_string()))
}

impl<T: Transport> Client<T> {
    /// O mestre abre uma vaga na mesa e recebe a ficha criada (com o `slot_code`).
    pub async fn create_slot(
        &self,
        session: &Session,
        table_id: &str,
        name: &str,
        concept: &str,
        slot_label: &str,
    ) -> Result<Character, Error> {
        let w = self
            .write(
                session,
                &create_slot_mutation(table_id, name, concept, slot_label),
            )
            .await?;
        decode(w.data)
    }

    /// O mestre entrega a ficha a um membro da mesa.
    pub async fn assign_sheet(
        &self,
        session: &Session,
        character_id: &str,
        user_id: &str,
    ) -> Result<(), Error> {
        self.write(session, &assign_sheet_mutation(character_id, user_id))
            .await
            .map(|_| ())
    }

    /// O mestre devolve a ficha para a lista de vagas e recebe o código novo.
    pub async fn release_sheet(
        &self,
        session: &Session,
        character_id: &str,
        slot_label: &str,
    ) -> Result<String, Error> {
        let w = self
            .write(session, &release_sheet_mutation(character_id, slot_label))
            .await?;
        decode(w.data)
    }

    /// O jogador assume a vaga pelo código e recebe o `id` da ficha.
    pub async fn claim_sheet(&self, session: &Session, slot_code: &str) -> Result<String, Error> {
        let w = self
            .write(session, &claim_sheet_mutation(slot_code))
            .await?;
        decode(w.data)
    }

    /// O mestre troca o código da vaga e recebe o novo.
    pub async fn regenerate_slot_code(
        &self,
        session: &Session,
        character_id: &str,
    ) -> Result<String, Error> {
        let w = self
            .write(session, &regenerate_slot_code_mutation(character_id))
            .await?;
        decode(w.data)
    }

    /// Liga ou desliga a gravação dos lances da mesa (só o mestre; o banco confere).
    pub async fn set_record_strikes(
        &self,
        session: &Session,
        table_id: &str,
        record: bool,
    ) -> Result<(), Error> {
        self.write(session, &set_record_strikes_mutation(table_id, record))
            .await
            .map(|_| ())
    }

    /// O XP inicial das fichas da mesa (só o mestre).
    pub async fn set_starting_xp(
        &self,
        session: &Session,
        table_id: &str,
        xp: f64,
    ) -> Result<(), Error> {
        self.write(session, &set_starting_xp_mutation(table_id, xp))
            .await
            .map(|_| ())
    }

    /// O que a mesa revela aos jogadores (só o mestre).
    pub async fn set_reveal(
        &self,
        session: &Session,
        table_id: &str,
        reveal: &Value,
    ) -> Result<(), Error> {
        self.write(session, &set_reveal_mutation(table_id, reveal))
            .await
            .map(|_| ())
    }

    /// Promove a mestre ou rebaixa a jogador (só o mestre).
    pub async fn set_member_role(
        &self,
        session: &Session,
        table_id: &str,
        user_id: &str,
        role: MemberRole,
    ) -> Result<(), Error> {
        self.write(session, &set_member_role_mutation(table_id, user_id, role))
            .await
            .map(|_| ())
    }

    /// Tira o membro da mesa (o mestre, ou o próprio membro saindo).
    pub async fn remove_member(
        &self,
        session: &Session,
        table_id: &str,
        user_id: &str,
    ) -> Result<(), Error> {
        self.write(session, &remove_member_mutation(table_id, user_id))
            .await
            .map(|_| ())
    }

    /// Exclui a ficha. Devolve se alguma linha foi apagada: o banco não dá erro
    /// quando a policy esconde a ficha, só não apaga (`false`).
    pub async fn delete_character(
        &self,
        session: &Session,
        character_id: &str,
    ) -> Result<bool, Error> {
        let w = self
            .write(session, &delete_character_mutation(character_id))
            .await?;
        Ok(w.data.as_array().is_some_and(|rows| !rows.is_empty()))
    }
}
