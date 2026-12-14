// O commit do site atual de onde sai o `dist` que um gerador de referência lê.
//
// Cada referência de `tools/site/*.json` e `crates/centelha-web/tests/sheet-name-order.json`
// grava `fonte`: o commit do site atual em que o `dist` foi montado. O
// `tools/ci/origem.mjs` confere esse `fonte` contra o `content/ORIGEM.txt`, como já faz com o
// `source.commit` das referências de `tests/parity/`: uma cópia nova do conteúdo com uma
// referência esquecida no commit antigo não passa.
//
// O commit é o do git que guarda o `dist` (a fonte do site atual é um clone com o `dist/`
// montado dentro dele). Se o `dist` não está num clone, ou o commit não é o do
// `content/ORIGEM.txt`, o gerador para e não grava nada: monte o `dist` da fonte no commit
// da cópia (como o `gen-references.mjs` pede).
//
// O que isso prova é o commit do clone (o `HEAD`), e não o commit em que o `dist` foi montado:
// o `git` não sabe quando a pasta `dist/` foi feita. Um `dist` velho dentro de um clone que
// andou para o commit da cópia passa na conferência. Por isso, depois de atualizar o clone
// (`git pull` ou `git checkout <commit da cópia>`), monte o `dist` de novo (`astro build`)
// antes de rodar o gerador; essa ordem é de quem roda, e não há como o gerador a conferir.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const ORIGEM = new URL('../../content/ORIGEM.txt', import.meta.url);

/** O commit do `content/ORIGEM.txt`, ou `null` sem a linha `commit: <hash>`. */
export function commitDaOrigem(texto = readFileSync(ORIGEM, 'utf8')) {
  return (texto.match(/^commit:\s*([0-9a-f]{40})\s*$/m) || [])[1] ?? null;
}

/** O commit do `dist`, que tem de ser o do `content/ORIGEM.txt`; senão lança o motivo. */
export function fonteDoDist(dist) {
  let commit;
  try {
    commit = execFileSync('git', ['-C', resolve(dist), 'rev-parse', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  } catch (e) {
    throw new Error(`o dist ${dist} não está num clone do site atual (git rev-parse HEAD falhou): não há commit para gravar em "fonte"`);
  }
  const origem = commitDaOrigem();
  if (!origem) throw new Error('content/ORIGEM.txt sem a linha "commit: <hash>"');
  if (commit !== origem) {
    throw new Error(`o dist é do commit ${commit}, e o content/ORIGEM.txt diz ${origem}: monte o dist da fonte no commit de partida; nada foi gravado`);
  }
  return commit;
}
