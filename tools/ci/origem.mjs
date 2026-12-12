// Prova de que o conteúdo e as referências de paridade vêm do mesmo commit do
// site atual.
//
//   node tools/ci/origem.mjs [raiz do repositório]
//   node tools/ci/origem.mjs --autoteste
//
// Lê o commit do `content/ORIGEM.txt` (a linha `commit: <hash>`, gravada pelo
// `cargo xtask sync-content`) e o `source` de cada referência em
// `tests/parity/*.json` (o `source.json` é o próprio bloco). Falha quando
// alguma referência traz `commit` ou `contentCommit` diferente do da origem,
// ou não traz o `commit`. Também falha quando não pode conferir: sem o
// `ORIGEM.txt`, sem a linha do commit, ou nenhuma referência lida. Uma cópia
// nova de conteúdo com uma referência esquecida no commit antigo não passa.
//
// Também confere as referências lidas do site atual montado, fora de `tests/parity/`:
// os JSON de `tools/site/` e `crates/centelha-web/tests/sheet-name-order.json` (o campo
// `fonte`, gravado pelo `tools/site/fonte.mjs`) e `crates/centelha-telas/tests/card_casos.json`
// (o `source.commit`, do `tools/parity/creature-card.mjs`). Sem esse pino, uma cópia nova
// deixava essas referências no commit antigo, e só o CI inteiro as achava. Os dois arquivos de
// nome fixo (`sheet-name-order.json` e `card_casos.json`) têm de existir: se somem, é problema, e
// não um arquivo a menos para conferir. Os de `tools/site/` entram pelo que há na pasta.
//
// Referências que não vêm do site atual entram em `EXCECOES`, com o motivo;
// hoje a lista está vazia. As referências não se editam à mão (R24): a correção
// é gerar de novo com `tools/parity/gen-references.mjs`.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

// { arquivo, motivo }
const EXCECOES = [];

/** Confere uma raiz; devolve { origem, lidas, problemas }. */
export function conferir(raiz) {
  const problemas = [];
  const arqOrigem = join(raiz, 'content', 'ORIGEM.txt');
  let origem = null;
  if (!existsSync(arqOrigem)) {
    problemas.push(`${arqOrigem} não existe`);
  } else {
    const m = readFileSync(arqOrigem, 'utf8').match(/^commit:\s*([0-9a-f]{7,40})\s*$/m);
    if (m) origem = m[1];
    else problemas.push('content/ORIGEM.txt sem a linha "commit: <hash>"');
  }
  const pasta = join(raiz, 'tests', 'parity');
  const arquivos = existsSync(pasta) ? readdirSync(pasta).filter((n) => n.endsWith('.json')).sort() : [];
  let lidas = 0;
  for (const nome of arquivos) {
    if (EXCECOES.some((e) => e.arquivo === nome)) continue;
    let j;
    try {
      j = JSON.parse(readFileSync(join(pasta, nome), 'utf8'));
    } catch (e) {
      problemas.push(`${nome}: o JSON não abre (${e.message})`);
      continue;
    }
    lidas++;
    const fonte = nome === 'source.json' ? j : j?.source;
    if (!fonte || typeof fonte !== 'object' || typeof fonte.commit !== 'string') {
      problemas.push(`${nome}: sem "source.commit" (gere de novo com tools/parity/gen-references.mjs)`);
      continue;
    }
    if (!origem) continue;
    if (fonte.commit !== origem) problemas.push(`${nome}: source.commit ${fonte.commit.slice(0, 8)}, e o content/ORIGEM.txt diz ${origem.slice(0, 8)}`);
    if (typeof fonte.contentCommit === 'string' && fonte.contentCommit !== origem) {
      problemas.push(`${nome}: source.contentCommit ${fonte.contentCommit.slice(0, 8)}, e o content/ORIGEM.txt diz ${origem.slice(0, 8)}`);
    }
  }
  if (!lidas && !problemas.some((p) => p.includes('o JSON não abre'))) problemas.push(`nenhuma referência lida em ${pasta}`);

  // as do site atual montado, fora de tests/parity: `fonte` (tools/site e a ordem dos nomes) ou `source.commit`
  const site = [];
  const pastaSite = join(raiz, 'tools', 'site');
  if (existsSync(pastaSite)) for (const n of readdirSync(pastaSite).filter((x) => x.endsWith('.json')).sort()) site.push({ rel: `tools/site/${n}`, campo: 'fonte' });
  site.push({ rel: 'crates/centelha-web/tests/sheet-name-order.json', campo: 'fonte', fixo: true });
  site.push({ rel: 'crates/centelha-telas/tests/card_casos.json', campo: 'source', fixo: true });
  let lidasSite = 0;
  for (const { rel, campo, fixo } of site) {
    const arq = join(raiz, rel);
    if (!existsSync(arq)) {
      if (fixo) problemas.push(`${rel}: não existe (é uma referência de nome fixo; gere de novo pelo gerador, que grava o commit do dist)`);
      continue;
    }
    let j;
    try {
      j = JSON.parse(readFileSync(arq, 'utf8'));
    } catch (e) {
      problemas.push(`${rel}: o JSON não abre (${e.message})`);
      continue;
    }
    lidasSite++;
    const commit = campo === 'fonte' ? j?.fonte : j?.source?.commit;
    if (typeof commit !== 'string') {
      problemas.push(`${rel}: sem "${campo === 'fonte' ? 'fonte' : 'source.commit'}" (gere de novo pelo gerador, que grava o commit do dist)`);
      continue;
    }
    if (!origem) continue;
    if (commit !== origem) problemas.push(`${rel}: ${campo === 'fonte' ? 'fonte' : 'source.commit'} ${commit.slice(0, 8)}, e o content/ORIGEM.txt diz ${origem.slice(0, 8)}`);
    if (campo === 'source' && typeof j.source.contentCommit === 'string' && j.source.contentCommit !== origem) {
      problemas.push(`${rel}: source.contentCommit ${j.source.contentCommit.slice(0, 8)}, e o content/ORIGEM.txt diz ${origem.slice(0, 8)}`);
    }
  }
  return { origem, lidas, lidasSite, problemas };
}

function relatar(r) {
  const l = [`origem: content/ORIGEM.txt em ${r.origem ? r.origem.slice(0, 8) : '?'}; ${r.lidas} referências conferidas em tests/parity e ${r.lidasSite} em tools/site e nos testes dos crates`];
  for (const p of r.problemas) l.push(`FALHA ${p}`);
  if (!r.problemas.length) l.push('todas as referências vêm do mesmo commit do conteúdo');
  return l;
}

function autoteste() {
  const raiz = mkdtempSync(join(tmpdir(), 'origem-'));
  const A = '0dbd0389d5e14cd4ecf83c845f29147bcb66054d';
  const B = '67d498490a2e07cdce9140a82c84d8515d2dfaaf';
  const fonte = (c, cc = c) => ({ commit: c, commitDate: '2026-12-03T02:08:08-03:00', contentCommit: cc, forced: false, generator: 'tools/parity/gen-references.mjs' });
  const parity = { 'arts.json': { source: fonte(A), cases: [] } };
  // as duas referências de nome fixo, que têm de existir
  const fixos = (c) => ({ 'crates/centelha-web/tests/sheet-name-order.json': { fonte: c }, 'crates/centelha-telas/tests/card_casos.json': { source: fonte(c) } });
  const casos = [
    { nome: 'tudo no mesmo commit', origem: A, refs: { 'arts.json': { source: fonte(A), cases: [] }, 'source.json': fonte(A) }, site: fixos(A), espera: null },
    { nome: 'uma referência esquecida no commit antigo', origem: A, refs: { 'arts.json': { source: fonte(A) }, 'sheets.json': { source: fonte(B) } }, espera: /sheets\.json: source\.commit 67d49849, e o content\/ORIGEM\.txt diz 0dbd0389/ },
    { nome: 'contentCommit diferente', origem: A, refs: { 'arts.json': { source: fonte(A, B) } }, espera: /arts\.json: source\.contentCommit 67d49849/ },
    { nome: 'referência sem source', origem: A, refs: { 'arts.json': { cases: [] } }, espera: /arts\.json: sem "source\.commit"/ },
    { nome: 'nenhuma referência', origem: A, refs: {}, espera: /nenhuma referência lida/ },
    { nome: 'ORIGEM.txt sem a linha do commit', origem: null, refs: { 'arts.json': { source: fonte(A) } }, espera: /sem a linha "commit: <hash>"/ },
    { nome: 'tools/site e a ordem dos nomes no mesmo commit', origem: A, refs: parity, site: { 'tools/site/bestiary-top.json': { fonte: A }, 'crates/centelha-web/tests/sheet-name-order.json': { fonte: A }, 'crates/centelha-telas/tests/card_casos.json': { source: fonte(A) } }, espera: null },
    { nome: 'referência de tools/site esquecida no commit antigo', origem: A, refs: parity, site: { 'tools/site/bestiary-forms.json': { fonte: B } }, espera: /tools\/site\/bestiary-forms\.json: fonte 67d49849, e o content/ },
    { nome: 'referência de tools/site sem fonte', origem: A, refs: parity, site: { 'tools/site/sheet-trait-modal.json': { traits: [] } }, espera: /tools\/site\/sheet-trait-modal\.json: sem "fonte"/ },
    { nome: 'ordem dos nomes da ficha esquecida no commit antigo', origem: A, refs: parity, site: { 'crates/centelha-web/tests/sheet-name-order.json': { fonte: B } }, espera: /sheet-name-order\.json: fonte 67d49849/ },
    { nome: 'amostra do card em outro commit', origem: A, refs: parity, site: { 'crates/centelha-telas/tests/card_casos.json': { source: fonte(B) } }, espera: /card_casos\.json: source\.commit 67d49849/ },
    { nome: 'a ordem dos nomes da ficha sumiu', origem: A, refs: parity, site: { 'crates/centelha-telas/tests/card_casos.json': { source: fonte(A) } }, espera: /sheet-name-order\.json: não existe/ },
    { nome: 'a amostra do card sumiu', origem: A, refs: parity, site: { 'crates/centelha-web/tests/sheet-name-order.json': { fonte: A } }, espera: /card_casos\.json: não existe/ },
    { nome: 'um arquivo de tools/site a menos não é problema', origem: A, refs: parity, site: { ...fixos(A), 'tools/site/bestiary-top.json': { fonte: A } }, espera: null },
  ];
  let erradas = 0;
  casos.forEach((c, i) => {
    const r = join(raiz, String(i));
    mkdirSync(join(r, 'content'), { recursive: true });
    mkdirSync(join(r, 'tests', 'parity'), { recursive: true });
    writeFileSync(join(r, 'content', 'ORIGEM.txt'), `Origem do conteúdo.\n\n${c.origem ? `commit: ${c.origem}\n` : ''}data do commit: 2026-12-03\n`);
    for (const [n, j] of Object.entries(c.refs)) writeFileSync(join(r, 'tests', 'parity', n), JSON.stringify(j));
    for (const [rel, j] of Object.entries(c.site ?? {})) {
      mkdirSync(join(r, ...rel.split('/').slice(0, -1)), { recursive: true });
      writeFileSync(join(r, ...rel.split('/')), JSON.stringify(j));
    }
    const linhas = relatar(conferir(r));
    const falhou = linhas.some((l) => l.startsWith('FALHA'));
    const certo = c.espera ? falhou && linhas.some((l) => c.espera.test(l)) : !falhou;
    if (!certo) erradas++;
    console.log(`${certo ? 'ok   ' : 'ERRO '} ${c.nome}: ${c.espera ? 'falhou' : 'passou'} como devia${certo ? '' : ' NÃO'}`);
    for (const l of linhas.filter((x) => x.startsWith('FALHA'))) console.log(`        ${l}`);
  });
  rmSync(raiz, { recursive: true, force: true });
  console.log(erradas ? `autoteste: ${erradas} de ${casos.length} casos errados` : `autoteste: os ${casos.length} casos certos`);
  process.exit(erradas ? 1 : 0);
}

if (process.argv[2] === '--autoteste') {
  autoteste();
} else {
  const r = conferir(resolve(process.argv[2] ?? '.'));
  for (const l of relatar(r)) console.log(l);
  process.exit(r.problemas.length ? 1 : 0);
}
