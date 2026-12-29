// O navegador que não fecha (tarefa 162): com os pedidos de fechar sem resposta (`NAVEGADOR_PRESO`), a prova de hidratação
// termina no prazo, avisa que encerrou o navegador à força e sai com o código das páginas: 0 com todas certas, 1 com uma
// falha (uma página com um erro posto de propósito, criada no dist e apagada no fim).
// Uso: node tools/site/prazo-do-navegador.mjs <dist>
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = process.argv[2];
if (!dist) {
  console.error('uso: node tools/site/prazo-do-navegador.mjs <dist>');
  process.exit(2);
}
const proof = fileURLToPath(new URL('./hydration.mjs', import.meta.url));
const good = 'regras/custo-mercadorias/';
const bad = 'prova-do-prazo/';
const html = readFileSync(join(dist, good, 'index.html'), 'utf8');
if (!html.includes('</body>')) throw new Error(`${good} não tem </body>: a página com erro sairia certa`);
mkdirSync(join(dist, bad));
process.on('exit', () => rmSync(join(dist, bad), { recursive: true, force: true }));
writeFileSync(join(dist, bad, 'index.html'), html.replace('</body>', "<script>throw new Error('de propósito')</script></body>"));
let failures = 0;
for (const [name, pages, code] of [['todas certas', good, 0], ['uma falha', `${good},${bad}`, 1]]) {
  const started = Date.now();
  const env = { ...process.env, PAGES: pages, NAVEGADOR_PRESO: '1' };
  delete env.HYDRATION_SHARD;
  const run = spawnSync(process.execPath, [proof, dist], { env, encoding: 'utf8', timeout: 240000 });
  const text = `${run.stdout}${run.stderr}`;
  const problems = [];
  if (run.status !== code) problems.push(`saiu com ${run.status ?? run.signal}, e o certo é ${code}`);
  if (!text.includes('encerrado à força')) problems.push('não avisou que encerrou o navegador à força');
  if (code && !text.includes('de propósito')) problems.push('a falha não é a de propósito');
  if (!/páginas (passaram|falharam)/.test(text)) problems.push('não disse o resultado das páginas');
  console.log(`${problems.length ? 'FALHA' : 'ok   '} navegador preso, ${name} (${((Date.now() - started) / 1000).toFixed(1)} s)`);
  for (const p of problems) console.log(`  ${p}`);
  if (problems.length) {
    failures++;
    console.log(text.split('\n').slice(-15).join('\n'));
  }
}
process.exit(failures ? 1 : 0);
