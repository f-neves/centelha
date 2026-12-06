# 0007 · Cliente do Supabase: pedido montado sem IO, envio por alvo

Data: 26/11/2026. Estado: aceita.

## Contexto
O banco continua o do site atual (R2): PostgREST, GoTrue, Storage e Realtime do mesmo projeto. A segurança mora no banco (RLS, views que mascaram colunas, funções `security definer`). O site em Rust é estático, com ilhas em WebAssembly (ADR 0003), e o app Tauri roda o mesmo WebAssembly no WebView. `centelha-supabase` não depende do `centelha-engine` e nunca leva chave de serviço (CONTRACTS).

## Decisão
1. **Pedido como dado.** O crate monta cada pedido como valor puro: método, caminho, consulta, os cabeçalhos `apikey` e `Authorization: Bearer`, `Accept` e `Prefer`, e o corpo JSON. A resposta chega igual (situação, cabeçalhos, corpo) e o crate a interpreta: linhas, contagem pelo `Content-Range` e o erro do PostgREST (`code`, `message`, `details`, `hint`). Montar e interpretar têm teste sem rede, nos dois alvos.
2. **Envio por alvo, atrás de um trait** `Transport`: no `wasm32`, `gloo-net` (o `fetch` do navegador); no nativo, `reqwest` sem as features padrão, com `rustls` (para conferência manual e testes de integração fora do CI). Nos testes, um transporte que devolve respostas gravadas.
3. **Configuração de fora.** A URL e a chave `anon` chegam num `Config` montado por quem usa o crate (no site, das variáveis de build, como o site atual faz com `PUBLIC_SUPABASE_URL` e `PUBLIC_SUPABASE_ANON_KEY`). Nenhuma das duas fica no código, em teste ou em fixture.
4. **Dado de mesa só com sessão.** Toda leitura de tabela, view ou função pede um `Session` (o token de acesso do usuário) no tipo. A única leitura sem sessão é a de `migracoes`, a única tabela que o banco abre ao `anon`, num método próprio. O cliente não conta com o `anon` para nenhum dado de mesa.
5. **Admin (R22).** `is_admin` chama só a `eh_admin` com a sessão. Qualquer falha (rede, erro do banco, sessão ausente ou vencida, corpo que não é `true`) dá `false`. A resposta não fica guardada.
6. **Sessão do site atual (R26).** A sessão é a mesma do `supabase-js`, na mesma chave e no mesmo formato, para os dois sites a dividirem. Até o PR 91 o crate só recebia o token pronto; desde ele, o `Auth` lê, renova, grava e apaga a sessão como o `auth-js` faz, com paridade contra o `auth-js` de verdade, e a linha da tabela do R26 entrou no contrato. O armazenamento e o relógio chegam de fora (`SessionStorage`, `now_ms`), e o pedido continua montado sem IO.
7. **Fases.** A primeira entrega só lê: `select` em tabelas e views e as funções `stable` que o site chama. Gravação, GoTrue, Storage e tempo real (o WebSocket próprio do estudo) vêm depois, cada um no seu PR, sem mudar 1 e 2.

## Consequências
- As versões entram no `Cargo.toml` do crate, por `cfg(target_arch)`, e são conferidas no crates.io no dia.
- O crate entra no `centelha-web` só pela feature `supabase` (PR 136), que nenhum pacote liga ainda; a primeira tela que a ligar (F1) mede o acréscimo pelo método da ADR 0003. (Até o PR 136 o crate não entrava no `centelha-web`.)
- Os testes do CI não falam com o banco.

## Notas

- **26/11/2026, nomes.** No crate, a mesa do jogo é `Table` (o termo do glossário) e a tabela ou view do PostgREST é `Relation`. As fixtures de leitura com sessão são feitas à mão a partir das colunas das migrações, com uuids e nomes inventados; só o que o `anon` responde é gravado de verdade, com a chave lida na hora e nunca guardada.
- **03/12/2026, a sessão (PR 91).** O item 6 foi reescrito: a sessão dividida entrou, lida e renovada como o `auth-js` 2.112.3 (200 cenários, 0 diferenças). Entrar com senha e redefinir senha seguem fora: senha é de quem digita.
- **06/12/2026, o cliente no navegador (PR 136).** O gerador lê `PUBLIC_SUPABASE_URL` e `PUBLIC_SUPABASE_ANON_KEY` do ambiente na hora de gerar e grava os dois em `<meta>` no `<head>` de cada página; o WebAssembly lê a configuração de lá (`page_config`). Sem as duas variáveis, a página sai como antes e nada pede ao banco. A sessão fica no `localStorage`, na chave do `supabase-js` (R26), e o que se lê dela é tratado como não confiável. Nenhuma chave entra no repositório; a de serviço nunca.
