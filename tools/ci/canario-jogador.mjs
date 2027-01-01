// O canário do pacote do jogador (tarefa 145): nada da tela do Mestre pode estar nos arquivos que `mesa/jogador/` baixa.
//
//   node tools/ci/canario-jogador.mjs <dist>
//
// Procura cada marca (um id da página, uma frase, o nome de uma chamada) nos bytes do WebAssembly e da cola do jogador, e
// no HTML da página dele: nenhuma pode aparecer. E procura as mesmas marcas nos arquivos do Mestre: todas têm de aparecer
// em algum. Sem essa segunda busca, uma marca que mudou de nome passaria calada. As da `grid/` de demonstração se
// procuram no pacote dela.
//
// Fica de fora, por ser do motor e não da tela: as frases de recusa e os nomes dos eventos (a prévia do jogador usa a
// mesma conta do servidor; CONTRACTS, `centelha-mesa-jogador`).
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const MESTRE = ['pkg/centelha_mesa_combate_bg.wasm', 'pkg/centelha_mesa_combate.js', 'mesa/combate/index.html'];
const GRID = ['pkg/centelha_grid_bg.wasm'];
const JOGADOR = ['pkg/centelha_mesa_jogador_bg.wasm', 'pkg/centelha_mesa_jogador.js', 'mesa/jogador/index.html'];

/** As marcas do Mestre: os ids da página dele, as frases da tela dele e as chamadas que só ele faz. */
const MARCAS = [
  // o que rolar em cada ataque
  'mesa-acao-rolagens', 'role pela ficha', 'jogada_vestida',
  // a anotação e os avisos
  'mesa-anotar', 'mesa-anotacao', 'mesa-avisos', 'Nome e anotação (tem)', 'a mesa não gravou: ', ' (peça escondida)', ': anotação ',
  // o nome que os jogadores veem, o dono da peça e o link do jogador
  'mesa-nome-gravar', ': os jogadores veem ', 'mesa-por-dono', 'mesa-link-jogador',
  // o desfazer e as consequências
  'mesa-desfazer', 'mesa-refazer', 'Desfaz', 'desfaça antes', ' andaram', 'Por causa disso',
  // esconder, aliar, revelar, pôr e tirar
  'mesa-esconder', 'mesa-mostrar', 'mesa-aliar', 'mesa-revelar', 'mesa-por-escondida', 'mesa-tirar', ' · escondida', 'aliada, com as intenções',
  // as chamadas
  'grid_visao_atual', 'grid_eventos_com_avisos', 'grid_anotacoes_do_mestre', 'grid_aparencias_do_mestre', 'grid_jogadores_da_mesa', 'grid_mapa?', 'acao=intencao', 'acao=anotacao', 'acao=aparencia',
  // a tela
  'centelhaMesa', 'mesa_combate_montar', 'O estado da tela não bate com o do servidor',
];
/** As da demonstração `grid/`, no mesmo crate do desenho. */
const MARCAS_GRID = ['abriu a porta secreta longe da vista', 'revelou a porta secreta aos jogadores'];

const dist = process.argv[2];
if (!dist) { console.error('uso: node tools/ci/canario-jogador.mjs <dist>'); process.exit(2); }
let falhas = 0;
const falha = (t) => { console.log(`FALHA ${t}`); falhas += 1; };
const ler = (lista) => lista.map((rel) => {
  const p = join(dist, rel);
  if (!existsSync(p)) { falha(`${rel}: não está no dist`); return { rel, buf: Buffer.alloc(0) }; }
  return { rel, buf: readFileSync(p) };
});
const mestre = ler(MESTRE);
const grid = ler(GRID);
const jogador = ler(JOGADOR);
const tem = ({ buf }, marca) => buf.includes(Buffer.from(marca, 'utf8'));
for (const [marcas, fonte, nome] of [[MARCAS, mestre, 'do Mestre'], [MARCAS_GRID, grid, 'da grid/']]) {
  for (const marca of marcas) {
    if (!fonte.some((f) => tem(f, marca))) falha(`a marca ${JSON.stringify(marca)} não está nos arquivos ${nome}: ela mudou, e o canário não a vigia mais`);
    for (const f of jogador) if (tem(f, marca)) falha(`${f.rel} tem ${JSON.stringify(marca)}, que é ${nome}`);
  }
}
// e o jogador não aponta para o pacote do Mestre
for (const f of jogador) if (tem(f, 'centelha_mesa_combate')) falha(`${f.rel} cita o pacote do Mestre`);
if (falhas) process.exit(1);
console.log(`ok   o pacote do jogador não tem nenhuma das ${MARCAS.length + MARCAS_GRID.length} marcas, e todas estão onde deviam`);
