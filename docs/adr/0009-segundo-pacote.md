# 0009 · O segundo pacote WebAssembly: a conta carregada só onde é usada

Data: 09/12/2026. Estado: aceita.

## Contexto
A fase 3 traz a conta (R41: entrar por link no e-mail) e, com ela, o cliente do Supabase dentro do site. O pacote comum é baixado por **toda** página (133.778 B com gzip no CI deste PR, base 133.763 B, teto de 137.000 B no `tools/ci/tetos.json`), e a maioria dos leitores nunca entra. O estudo da tarefa 077b mediu a opção de um segundo módulo `wasm-bindgen` independente e sem Leptos, carregado por `import()`: com o cliente dentro de outro pacote, **toda abertura** da página custava +439 ms na rede lenta; à parte, só quem clica paga, uma vez.

A tarefa 081 pôs o cliente em uso pela primeira vez (a tela `entrar/` e a barra do menu) e mediu o resto.

## Decisão
1. **Um crate próprio para a conta, `centelha-conta`**, sem Leptos, que vira o pacote `pkg/centelha_conta.js` mais `centelha_conta_bg.wasm`. Fica no `[workspace]` ao lado dos outros e o `cargo xtask site` o monta com o mesmo caminho dos demais pacotes (`opt-level = "z"`, `wasm-bindgen --target web`, `wasm-opt -Oz`). O `xtask` passou a descrever cada pacote por crate, feature, nome do arquivo e nome em `dist/pkg/`.
2. **O pacote comum não leva o cliente.** O `centelha-web` não depende do `centelha-supabase` (a feature `supabase` saiu na tarefa 083, e um teste confere). O crate da conta só entra no `centelha-web` como dependência de teste.
3. **Quem carrega o pacote e quando:**
   - a página `entrar/`, ao abrir (um `<script type="module">` dela, que só carrega o pacote se o `<head>` tem a configuração do Supabase);
   - (até a tarefa 090) o clique em "Sair · nome" do menu, por `import()`, numa página qualquer; hoje o Sair é JavaScript (item 9) e não o baixa.
   Não há `<meta>` com o endereço do pacote: `entrar/` o monta pela base do site, e o `account.js` não o carrega.
4. **A barra do menu é um JavaScript mínimo à parte, não uma ilha.** O link "Entrar" é HTML puro; `assets/account.js` (7.960 B, 3.193 B com gzip, carregado uma vez com `defer` e guardado pelo navegador) lê a sessão que o `supabase-js` deixou no `localStorage` (a chave e o texto de lá, R26) e troca o texto para "Sair · nome". Ao abrir a página não renova, não pergunta ao servidor e não confere assinatura; só fala com o servidor no clique em Sair (renovar e avisar, item 9): quem decide o que a pessoa pode é o servidor (R22). A mesma lógica como ilha do pacote comum somou **3.357 B com gzip em todos os pacotes**, e o pacote comum passou do teto; em JavaScript o custo no WebAssembly é zero.
5. **A interface do pacote é estável entre versões**: `conta_montar_entrada()` e `conta_sair()`. Os arquivos não têm hash no nome e o GitHub Pages serve com `max-age=600`: quem deixou a aba aberta antes de uma publicação e clica depois chama o pacote novo a partir de um script velho, e as duas funções não mudam de assinatura sem um aviso de versão.
6. **Cada pacote carregado sob demanda tem o seu teto** no `tools/ci/tetos.json`, na mesma regra (base do CI mais 2%, ao milhar seguinte) e uma linha na tabela do `tamanho.mjs`.

7. **O nome da barra e a tela de conta.** A barra mostra o `user_metadata.nome` da sessão guardada e, sem ele, a parte do e-mail antes do `@`; não lê o `profiles` (seria uma ida à rede por página, que o site atual faz). Regra para a F2: a tela de conta que mudar o nome grava nos **dois** lugares, o `profiles` e o `user_metadata` (`auth.updateUser`), para a barra e o perfil não divergirem.

8. **Um pacote só para as telas da conta** (decisão de 09/12/2026, estudo `pacote-conta.md`). O núcleo (cliente, sessão, JSON, async) pesa uns 100 KB com gzip e cada tela soma de 9 a 15 KB; os módulos WebAssembly não compartilham código, então dois ou três pacotes pagariam o núcleo de novo para quem usa mais de uma parte. Projeção do fim da fase 3: uns 215 KB com gzip (faixa 190 a 235), contra 106,8 KB da primeira tela. **Limite de revisão: 300 KB com gzip**; passando dele, a medida da divisão por área volta antes do merge seguinte (o `tamanho.mjs` avisa). O teto de cada PR segue a ADR 0006 (base do CI mais 2%).
9. **O Sair é JavaScript no `assets/account.js`** (tarefa 090), para o leitor do livro nunca baixar o pacote: o mesmo pedido ao `/auth/v1/logout?scope=global` e o mesmo desfecho do `signOut` do `supabase-js` (renova a sessão se faltam menos de 90 s, ignora 401, 403, 404 e `session_not_found`, apaga a chave, o `-code-verifier` e o `-user`), conferido contra os 35 casos da biblioteca em `tests/parity/session.json`. O item 3 vale agora só para `entrar/` e as telas de dados; a exportação `conta_sair()` do pacote fica (a interface é estável, item 5), sem uso do `account.js`.

## Medidas (CI, release, gzip -9)
- `centelha_conta_bg.wasm`: 106.775 B com gzip (CI); cola `centelha_conta.js`: 6.382 B. A sonda da 077b media 113.678 B para a conta do "Adicionar à Mesa".
- Pacote comum 133.778 B (-11 B, ruído), ficha 427.510 B (=) e bestiário 117.906 B (=); o editor do bestiário caiu 321 B pela base do CI (a conta não mexe nele).
- O custo por página que não usa a conta: o `<script defer>` (uns 70 B), o `<meta>` do pacote (uns 90 B) e o `account.js` uma vez por visitante.

## Alternativas
- **O cliente dentro do pacote comum**: custo em toda página; recusada pela 077b.
- **A barra como ilha do pacote comum**: +3.357 B com gzip em todos os pacotes (medido); recusada.
- **Cortar o mesmo pacote com o `#[lazy]` do Leptos**: não testada; traz o `wasm_split_cli` para o pipeline e as peças só rodam juntas. Fica como sonda própria se o segundo pacote não bastar.
- **`fetch` à mão em JavaScript**: refaria a sessão e a renovação do `supabase-js` fora do `centelha-supabase`, que já as tem provadas.

## Consequências
- Cada página nova da fase 3 que precisar do cliente carrega este pacote, ou um pacote próprio por `import()`, e nunca o pacote comum.
- Memória: cada módulo WebAssembly tem a sua, uns 1,1 MiB virtuais a mais enquanto o da conta está aberto.
- Páginas que exigem login levam `<meta name="centelha-exige-login">` (lista `site::LOGIN_REQUIRED`); o `account.js` manda quem não tem sessão para `entrar/?proximo=<a página>`.
- A entrada por link só serve às contas que já existem e, até o domínio e o servidor de e-mail próprio, às contas da equipe do projeto no Supabase (R42).
