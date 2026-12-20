# mesa-intencao

A função do servidor da mesa do Grid (Edge Function do Supabase, Deno): recebe a intenção do Mestre, roda o motor em WebAssembly (`centelha-mesa-wasm`, ADR 0017), projeta o que os jogadores veem (ADR 0018) e grava tudo pelo banco (`supabase/migracoes/grid-mesa.sql`, `grid-evento-v2.sql` e `grid-vista.sql`). Até a frente 3 só o Mestre do combate usa; o jogador só lê a vista, pelas funções do banco.

## A chamada

`POST <projeto>/functions/v1/mesa-intencao`, com `Authorization: Bearer <JWT do usuário>` (e a chave publicável em `apikey`). A chamada vai na URL, e o corpo é o texto da intenção **byte a byte** (a leitura estrita do motor recusa o que o `JSON.parse` do JavaScript aceitaria, como o `-0`, o BOM e os escapes desnecessários):

| chamada | URL | corpo | resposta |
|---|---|---|---|
| abrir o combate | `?acao=novo_combate&mesa=<uuid>&mapa=<uuid>&sistema=pgr` (ou `simplificado`) | vazio | 201 `{"combate","seq":0,"hash"}`, ou 200 `{"recusa","frase"}` (mapa que o motor não lê) |
| o nome e a arte de uma peça | `?acao=aparencia&combate=<uuid>&peca=<número do motor>` | `{"nome":{"modo":"oculto"\|"bestiario"\|"proprio","texto"},"arte":{"modo":"oculta"\|"bestiario"\|"outra","ref"}}` (até 8 KiB) | 200 `{"ok":true,"mudou"}`, 400 `aparencia_invalida` com a frase, 404 |
| uma intenção | `?acao=intencao&combate=<uuid>&id=<uuid>` | o JSON da intenção (até 256 KiB) | 200 `{"eventos":[...],"hash","seq"}`, ou 200 `{"recusa","frase"}` |

- O `id` é o identificador do cliente: repetir a mesma intenção com o mesmo `id` devolve os mesmos eventos, sem passar pelo motor de novo.
- A intenção `desfazer` (`{"v":1,"tipo":"desfazer","evento":N}`) é a do motor: a função desfaz do base mais novo e desce até o mais antigo enquanto o motor responde `base_antiga`. Se a lista dos eventos passa dos tetos (100 mil eventos ou 16 MiB), a recusa é `historico_longo`.
- **A projeção para os jogadores** (`projecao.ts`). Depois de cada intenção que o motor aceita, a função chama o `filtrar` do motor sobre o estado novo, com a vista que o BANCO guardou (nunca o pedido) e a chave do combate, e grava o lote e a vista junto com os eventos (`grid_anexar_com_vista`, uma transação só). O lote e a vista vão ao banco como o motor os escreveu, byte a byte. Lote nulo (nada mudou para os jogadores): nada se grava da vista, o `aseq` não anda e nenhuma mensagem sai. A vista guardada que o motor não lê (`vista_invalida`) se refaz com `""` (vista inteira, sem memória). Qualquer outro erro do `filtrar`, ou resposta torta, recusa a intenção inteira: 500 `projecao`, sem gravar nada (a vista guardada é sempre a do `seq` do combate). A resposta ao Mestre não muda.
- **A chave do combate** só entra na chamada ao motor: nunca em resposta, em log (o log diz só o código do erro do motor) ou em mensagem de erro. Na repetição da rede ela nem é carregada.
- O papel nunca vem do pedido: é o do banco (`grid_carregar`). Quem não é o Mestre do combate recebe 404 `combate_inexistente`, igual ao combate que não existe; em `novo_combate`, 404 `mapa_inexistente`.
- Erros: 400 (`pedido_invalido`, `acao_desconhecida`, `sistema_invalido`, `utf8_invalido`), 401 (`sem_jwt`, `jwt_invalido`), 404, 405, 409 `fila_ocupada` (outro passou na frente e o prazo de 300 ms acabou), 413 (`intencao_grande`, `estado_grande`, `mapa_grande`), 500 (`erro_interno`, `projecao`), 503 `banco_indisponivel`. Nenhum erro leva texto do banco.
- CORS só para as origens de `MESA_ORIGENS` (`supabase secrets set MESA_ORIGENS=https://...,https://...`).

## Os arquivos

- `index.ts`: liga a função ao ambiente (só existe montado: importa a cola e o WebAssembly embutido).
- `http.ts`: método, CORS, tamanho do corpo, JWT e a escolha da chamada. `nucleo.ts`: a lógica, com o banco e o motor por parâmetro. `banco.ts`: o PostgREST. `projecao.ts`: o `filtrar` e a separação do texto do motor. `jwt.ts`: o `sub` do JWT (local, pelo JWKS do projeto; o segredo antigo, HS256, pergunta ao serviço de contas). `motor.ts`, `tipos.ts`.
- `*.test.ts`, `teste_*.ts`: os testes. Não vão para o pacote.

## Montar e provar

```
cargo xtask mesa --funcao        # target/mesa/funcao/: a função com a cola e o WebAssembly em base64
supabase/tests/funcao.sh         # Postgres + PostgREST + deno test (e, com FUNCAO_MONTADA=1, a função montada como servidor)
```

Os testes da vista (`vista.test.ts`) passam a partida das fixtures pela função e conferem, byte a byte, a vista e os lotes gravados contra os das fixtures do motor; um jogador simulado, que só aplica os lotes que o canal recebeu, tem de chegar à vista e ao hash do banco a cada passo. O `custo.test.ts` mede a CPU da intenção no pior caso do ADR 0018 (512 peças do grupo, 512 do Mestre, 200 portas) sem IO, e o teste afirma o teto de 600 ms (os 2 s de CPU da Edge, com folga de 3). Medido no Deno 2.1.4: de 90 a 105 ms por intenção, e 360 ms para o maior evento, o fechamento do Tick com as 1.024 peças andando (o `custo.test.ts` mede os dois).

Ordem de aplicação no projeto real: `grid-mesa.sql`, `grid-evento-v2.sql`, `grid-vista.sql`, e só então a função nova (ela chama as funções de `grid-vista.sql` e grava eventos de versão 2).

O WebAssembly vai como texto dentro do pacote (`wasm_embutido.ts`): o `static_files` do Supabase não passa pelo `--use-api` e pede o Docker. Implantar (com o login do autor): `npx supabase functions deploy mesa-intencao --use-api --project-ref <ref> --workdir target/mesa/funcao`.

O ambiente que a plataforma injeta: `SUPABASE_URL`, `SUPABASE_JWKS`, `SUPABASE_PUBLISHABLE_KEYS` (ou `SUPABASE_ANON_KEY`) e `SUPABASE_SECRET_KEYS` (ou `SUPABASE_SERVICE_ROLE_KEY`). Nenhuma chave vai para o repositório.

## Pendências

- Limite de taxa para token HS256 forjado: cada token desse vai ao serviço de contas (`/auth/v1/user`), que já se protege. Sem limite próprio na função por enquanto.
