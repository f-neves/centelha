// Mede o módulo das fichas no runtime de verdade do Supabase (a imagem oficial do edge-runtime, pelo Docker).
//
//   cargo xtask mesa --funcao && cargo xtask fichas && node tools/mesa/edge/medir.mjs
//
// Monta duas funções em `target/medida/`: `so-mesa`, com o motor da mesa como a função de hoje, e `com-fichas`, com o
// módulo das fichas ao lado. Empacota as duas com o próprio runtime e pede cada uma várias vezes, sempre num
// trabalhador novo. Confere também que a peça sai igual à do nativo. Fora do CI de todo PR: roda pelo
// `.github/workflows/medida-fichas.yml`.
import { execFileSync } from 'node:child_process';
import { appendFileSync, chmodSync, copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

// A versão que as funções do Supabase rodam (a mesma nota do ci.yml), presa também pelo resumo da imagem.
const IMAGEM = 'supabase/edge-runtime:v1.83.0@sha256:d32ddd1cc4e9f050997e31093c3708536a21b697594824fc3a10d2e715fd829b';
const VEZES = 15;
const PORTA = 9000;
const NOME = 'medida-fichas';

const ROOT = resolve(fileURLToPath(new URL('../../..', import.meta.url)));
const alvo = join(ROOT, 'target/medida');
const mesa = join(ROOT, 'target/mesa/funcao/supabase/functions/mesa-intencao');
const fichas = join(ROOT, 'target/fichas/pkg');
const docker = (...a) => execFileSync('docker', a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim();

rmSync(alvo, { recursive: true, force: true });
mkdirSync(alvo, { recursive: true });
for (const nome of ['main', 'so-mesa', 'com-fichas']) {
  cpSync(join(ROOT, 'tools/mesa/edge', nome), join(alvo, nome), { recursive: true });
}
for (const nome of ['so-mesa', 'com-fichas']) {
  for (const f of ['centelha_mesa.js', 'centelha_mesa.d.ts', 'wasm_embutido.ts']) copyFileSync(join(mesa, f), join(alvo, nome, f));
}
for (const f of ['centelha_fichas.js', 'centelha_fichas.d.ts']) copyFileSync(join(fichas, f), join(alvo, 'com-fichas', f));
const b64 = readFileSync(join(fichas, 'centelha_fichas_bg.wasm')).toString('base64');
writeFileSync(join(alvo, 'com-fichas/fichas_embutido.ts'), `export const WASM_BASE64 =\n  "${b64}";\n`);
chmodSync(alvo, 0o777);

const volume = `${alvo}:/medida`;
for (const nome of ['so-mesa', 'com-fichas']) {
  docker('run', '--rm', '-v', volume, IMAGEM, 'bundle', '--entrypoint', `/medida/${nome}/index.ts`, '--output', `/medida/${nome}.eszip`);
}

const fixture = JSON.parse(readFileSync(join(ROOT, 'crates/centelha-fichas-wasm/tests/fixtures/pecas.json'), 'utf8'));
const referencia = JSON.parse(readFileSync(join(ROOT, 'tests/parity/sheets.json'), 'utf8')).sheets;
const [idFicha, pecaFicha] = Object.entries(fixture.fichas)[0];
const [idCriatura, pecaCriatura] = Object.entries(fixture.criaturas)[0];
const casos = [
  { rotulo: 'só a mesa', funcao: 'so-mesa', corpo: '' },
  { rotulo: 'com as fichas, sem abrir', funcao: 'com-fichas', corpo: '' },
  { rotulo: 'com as fichas, uma ficha', funcao: 'com-fichas', corpo: JSON.stringify(referencia.find((s) => s.id === idFicha).ficha), peca: pecaFicha },
  { rotulo: 'com as fichas, uma criatura', funcao: 'com-fichas', corpo: idCriatura, peca: pecaCriatura },
];

const dorme = (ms) => new Promise((r) => setTimeout(r, ms));
const memoria = () => Number(/VmRSS:\s+(\d+)/.exec(docker('exec', NOME, 'cat', '/proc/1/status'))[1]) / 1024;
const mediana = (v) => [...v].sort((a, b) => a - b)[v.length >> 1];

docker('run', '-d', '--name', NOME, '-p', `${PORTA}:${PORTA}`, '-v', volume, IMAGEM, 'start', '--main-service', '/medida/main', '-p', String(PORTA));
try {
  let versao;
  for (let i = 0; i < 60 && !versao; i++) {
    versao = await fetch(`http://127.0.0.1:${PORTA}/`).then((r) => r.text(), () => dorme(500));
  }
  if (!versao) throw new Error('o runtime não subiu');
  const pede = async (c) => {
    const antes = memoria();
    // Sem compressão: o `main` repassa o corpo como veio do trabalhador, sem o cabeçalho que a diria.
    const r = await fetch(`http://127.0.0.1:${PORTA}/${c.funcao}`, { method: 'POST', body: c.corpo, headers: { 'accept-encoding': 'identity' } });
    const texto = await r.text();
    if (r.status !== 200) throw new Error(`${c.rotulo}: ${r.status} ${texto.slice(0, 400)}`);
    const corpo = JSON.parse(texto);
    if (c.peca !== undefined && corpo.peca !== c.peca) throw new Error(`${c.rotulo}: a peça difere da do nativo\n${corpo.peca}\n${c.peca}`);
    return { ...corpo, total: Number(r.headers.get('x-total-ms')), rss: memoria() - antes };
  };
  for (const c of casos) await pede(c); // o aquecimento do runtime não conta
  const medidas = casos.map(() => []);
  for (let i = 0; i < VEZES; i++) for (const [k, c] of casos.entries()) medidas[k].push(await pede(c));

  const col = (k, campo) => {
    const v = medidas[k].map((m) => m[campo]).filter((x) => x !== undefined);
    return v.length ? `${mediana(v).toFixed(1)} (${Math.min(...v).toFixed(1)} a ${Math.max(...v).toFixed(1)})` : '';
  };
  const mb = (nome) => (statSync(join(alvo, `${nome}.eszip`)).size / 1048576).toFixed(2);
  const linhas = [
    `### O módulo das fichas no edge-runtime (Deno ${versao}), ${VEZES} trabalhadores novos por linha`,
    '',
    `Pacote pronto: ${mb('so-mesa')} MB só com a mesa, ${mb('com-fichas')} MB com as fichas. Mediana (menor a maior).`,
    '',
    '| Caso | Do zero à resposta, ms | Abrir o módulo, ms | Primeira conta, ms | Seguinte, ms | Memória do processo, MB |',
    '|---|---:|---:|---:|---:|---:|',
    ...casos.map((c, k) => `| ${c.rotulo} | ${['total', 'abrir', 'primeira', 'seguinte', 'rss'].map((f) => col(k, f)).join(' | ')} |`),
    '',
  ];
  console.log(linhas.join('\n'));
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${linhas.join('\n')}\n`);
} catch (e) {
  console.error(docker('logs', '--tail', '60', NOME));
  throw e;
} finally {
  docker('rm', '-f', NOME);
}
