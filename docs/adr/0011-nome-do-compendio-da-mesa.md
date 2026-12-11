# 0011 · O nome da tabela do Códice do Mestre na varredura

Data: 11/12/2026. Estado: rascunho (proposto com a fatia F8, o Escudo do mestre; aceite pela coordenação).

## Contexto
A varredura de rastro (`cargo xtask scan`, `xtask/src/scan.rs`) barra, como trecho e sem diferença de caixa, o nome de
uma ferramenta de geração de código. O banco do site atual, que este projeto não muda, guarda o Códice do Mestre (o
compêndio da mesa, migração 11) numa tabela cujo nome contém esse trecho, e a coluna que liga um pino do mapa a uma
entrada do compêndio também. O Escudo (F8) lê os ganchos dessa tabela e conta o que ela libera aos jogadores; o Compêndio
e os Mapas (fase 5) vão ler e escrever nela. Até aqui o nome não aparecia em lugar nenhum: o `bancoAntigo` do Diário e
das Criaturas deixava de fora as duas palavras, com a diferença anotada no contrato.

Trocar o nome no banco está fora do alcance do projeto (o site atual e o banco são os mesmos), e afrouxar o termo na
varredura abriria a porta para o rastro que ela existe para pegar.

## Decisão
1. A varredura aceita exatamente três nomes (a tabela, a coluna `..._id` e o caminho com `/`), e só em três lugares:
   `crates/centelha-supabase/src/`, `crates/centelha-supabase/tests/` e o arquivo `tests/parity/shield-page.json`.
   Exatamente: sem letra, número ou `_` colado antes, nem depois (a não ser a barra do caminho). Fora disso, e para o
   termo solto mesmo dentro desses lugares, tudo continua barrado. Os nomes de arquivo e as mensagens de commit não têm
   exceção.
2. No código Rust, o nome só aparece numa constante (`GM_COMPENDIUM_TABLE`, `GM_COMPENDIUM_ID_COLUMN`, no
   `centelha-supabase`) ou num `serde(rename)`. Tipos e funções usam o termo do glossário (`gm_compendium_entry`,
   GLOSSARY.md:72): `GmCompendiumEntry`, `gm_compendium`.
3. Os geradores de paridade (`tools/parity/`) montam o nome por partes; a referência que eles escrevem é o único arquivo
   gerado com o nome inteiro.
4. Os textos (documentos, comentários, commits) falam do "Códice do Mestre" ou do "compêndio da mesa", nunca do nome da
   tabela.

## Consequências
- O `bancoAntigo` do site atual passa a ser portado inteiro no `centelha-supabase` (o Diário, as Criaturas e o Escudo
  usam o mesmo), e a diferença de propósito anotada no contrato por causa das duas palavras deixa de existir.
- O gancho pre-commit (`scripts/hooks/termos.sh` e `pre-commit`) leva a mesma regra (`LUGARES_CODICE` e `mascara_codice`); mudar uma pede mudar a outra.
- A exceção tem teste próprio em `xtask/src/scan.rs`: os três nomes exatos passam nos três lugares; o termo solto, um
  nome com letra a mais e os nomes fora dos lugares continuam barrados.
- Outra tela que precise do nome (o Compêndio, os Mapas) usa as constantes do `centelha-supabase`; se precisar dele em
  outra referência de paridade, essa referência entra na lista por nome, com novo acordo.
