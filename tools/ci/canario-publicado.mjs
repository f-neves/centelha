// O canário do pacote publicado: nada das provas pode estar no que o site publica (o servidor de mentira, os combates de
// teste e o `?fixture=` que os abre). Eles moram no pacote de prova (`dist-prova/`), que só a Prova 2 carrega.
//
//   node tools/ci/canario-publicado.mjs <dist> <dist-prova>
//
// Procura cada marca nos bytes do WebAssembly, da cola e do HTML do Mestre e do jogador: nenhuma pode aparecer. E procura
// as mesmas marcas no pacote de prova: todas têm de aparecer. Sem essa segunda busca, uma marca que mudou de nome passaria
// calada. O nome de um tipo do Rust não serve de marca: ele não sobra no WebAssembly otimizado.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const PUBLICADO = ['pkg/centelha_mesa_combate_bg.wasm', 'pkg/centelha_mesa_combate.js', 'mesa/combate/index.html', 'pkg/centelha_mesa_jogador_bg.wasm', 'pkg/centelha_mesa_jogador.js', 'mesa/jogador/index.html'];
const PROVA = ['pkg/centelha_mesa_combate_bg.wasm', 'pkg/centelha_mesa_combate.js', 'pkg/centelha_mesa_jogador_bg.wasm', 'pkg/centelha_mesa_jogador.js'];
const PASTA = 'mesa/combate/fixtures';
/** As marcas do servidor de mentira, da abertura dos combates de teste e do hash da vista do jogador. */
const MARCAS = ['fixture', 'mesa/combate/fixtures/', 'Versão de teste.', 'Este combate de teste não existe.', 'o id do pedido não é um UUID', 'a anotação não leva caractere de controle', 'hashDaVista'];

const [dist, prova] = process.argv.slice(2);
if (!dist || !prova) { console.error('uso: node tools/ci/canario-publicado.mjs <dist> <dist-prova>'); process.exit(2); }
let falhas = 0;
const falha = (t) => { console.log(`FALHA ${t}`); falhas += 1; };
const ler = (raiz, lista) => lista.map((rel) => {
  const p = join(raiz, rel);
  if (!existsSync(p)) { falha(`${rel}: não está em ${raiz}`); return { rel, buf: Buffer.alloc(0) }; }
  return { rel, buf: readFileSync(p) };
});
const tem = ({ buf }, marca) => buf.includes(Buffer.from(marca, 'utf8'));
const publicado = ler(dist, PUBLICADO);
const deProva = ler(prova, PROVA);
for (const marca of MARCAS) {
  for (const f of publicado) if (tem(f, marca)) falha(`${f.rel}, publicado, tem ${JSON.stringify(marca)}, que é só das provas`);
  if (!deProva.some((f) => tem(f, marca))) falha(`a marca ${JSON.stringify(marca)} não está no pacote de prova: ela mudou, e o canário não a vigia mais`);
}
if (existsSync(join(dist, PASTA))) falha(`${PASTA}/ está no site publicado`);
if (!existsSync(join(prova, PASTA, 'mapa.json'))) falha(`${PASTA}/ não está em ${prova}`);
if (falhas) process.exit(1);
console.log(`ok   o site publicado não tem nenhuma das ${MARCAS.length} marcas das provas, e o pacote de prova tem todas`);
