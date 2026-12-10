// ficha-card.mjs · a ficha resumida (src/lib/ficha-card.ts): o HTML que o `cardFichaHTML` monta.
//
// Usado por gen-references.mjs. O card é EXECUTADO, não copiado: o ficha-card.ts sai pelo esbuild
// da fonte, e o dicionário de nomes é o que o próprio src/pages/dados/nomes-ficha.json.ts devolve no
// `GET()` (o arquivo que o site serve em dados/nomes-ficha.json). O `fetch` do `carregarNomes` é
// trocado por um que devolve esse dicionário; nada vai à rede.
//
//   fichas    cada ficha do lote de sheets.json (tools/parity/sheets.mjs), sem opções; a ficha fica lá
//             (aqui só o id)
//   opcoes    uma grade de opções sobre a primeira ficha: retrato (ausente, vazio, com & e aspas), mesa,
//             nome (ausente, vazio, com etiqueta) e enquadramento (ausente, vazio, parcial, completo,
//             com texto, que não é objeto)
//   hostis    fichas com HTML em todo texto livre que o card escreve (nome, conceito, jogador, título,
//             raça, Secundária livre, especialidades, peça do arsenal, ids sem nome), e as vazias
//   semNomes  algumas fichas (pelo id) e as hostis num segundo pacote, sem o dicionário (o `carregarNomes` falhou:
//             o card usa os ids)
//
// O HTML é gravado sem os espaços entre etiquetas (`>\s+<` vira `><`, e as pontas aparadas): é a
// indentação do template, que o navegador não mostra. O teste do Rust compara do mesmo jeito.

const squeeze = (html) => html.replace(/>\s+</g, '><').trim();

const HOSTILE = '<img src=x onerror="alert(1)">&amp;\'';

function hostileSheets(base) {
  const out = [];
  const add = (nome, ficha) => out.push({ id: `hostil/${nome}`, ficha });
  add('vazia', {});
  add('nula', null);
  add('so-nome', { id: { nome: 'Lia' } });
  add('nome-espaco', { id: { nome: '   ' } });
  const h = structuredClone(base);
  h.id = { ...(h.id || {}), nome: `Kael ${HOSTILE}`, conceito: `O ${HOSTILE}`, jogador: `J ${HOSTILE}`, titulo: `T ${HOSTILE}` };
  h.raca = `elfo ${HOSTILE}`;
  h.skills2 = { ...(h.skills2 || {}), [`livre-x`]: 2, 'id-sem-nome': 1 };
  h.livreNome = { ...(h.livreNome || {}), 'livre-x': `Livre ${HOSTILE}` };
  h.spec = { ...(h.spec || {}), armas: [`Espada ${HOSTILE}`, { s: `Arco ${HOSTILE}`, v: 2 }, { foco: 'Lança', valor: `"3"` }, null, ''] };
  h.spec2 = { 'livre-x': [{ s: `S ${HOSTILE}`, v: 1 }] };
  h.arsenal = [...(h.arsenal || []), { uid: 'h1', ref: 'a:espada-longa', nome: `Lâmina ${HOSTILE}` },
    { uid: 'h2', ref: `a:nao-existe-${'<b>'}` }, { uid: 'h3', ref: 'e:broquel' }, { uid: 'h4', ref: 'x:outra' }];
  h.efeito = { ...(h.efeito || {}), [`efeito-${'<i>'}`]: true, desligado: false };
  add('html', h);
  return out;
}

const OPT_SHEETS = 1;
function optionGrid() {
  const retratos = [undefined, '', 'https://ex.supabase.co/storage/v1/object/sign/a.png?token=x&t="1"'];
  const mesas = [undefined, 'Mesa <b>&</b> "Um"'];
  const nomes = [undefined, '', '<script>alert(1)</script>'];
  const poses = [undefined, null, {}, { x: 10 }, { x: 0, y: 80, z: 1.5 }, { x: '5', y: '7' }, 'texto'];
  const grid = [];
  for (const retrato of retratos) for (const mesa of mesas) for (const nome of nomes) for (const pos of poses) {
    const o = {};
    if (retrato !== undefined) o.retrato = retrato;
    if (mesa !== undefined) o.mesa = mesa;
    if (nome !== undefined) o.nome = nome;
    if (pos !== undefined) o.pos = pos;
    grid.push(o);
  }
  return grid;
}

export async function buildFichaCardCases({ loadTs, loadBundle, sheets }) {
  const nomesModule = await loadTs('src/pages/dados/nomes-ficha.json.ts');
  const names = await nomesModule.GET().json();
  const realFetch = globalThis.fetch;
  const card = await loadTs('src/lib/ficha-card.ts');
  const bare = await loadBundle('ficha-card-sem-nomes', "export * from './ficha-card';");
  try {
    globalThis.fetch = async () => ({ json: async () => structuredClone(names) });
    await card.carregarNomes();
  } finally {
    globalThis.fetch = realFetch;
  }
  const run = (mod, ficha, opts) => squeeze(mod.cardFichaHTML(structuredClone(ficha), structuredClone(opts)));

  const fichas = sheets.map((s) => ({ id: s.id, html: run(card, s.ficha, {}) }));
  const grid = optionGrid();
  const opcoes = [];
  for (const s of sheets.slice(0, OPT_SHEETS)) {
    for (const opts of grid) opcoes.push({ id: s.id, opts, html: run(card, s.ficha, opts) });
  }
  const hostis = hostileSheets(sheets[0].ficha).map((h) => ({ ...h, html: run(card, h.ficha, {}) }));
  const semNomes = [...sheets.slice(0, 8), ...hostileSheets(sheets[0].ficha)]
    .map((s) => ({ id: s.id, html: run(bare, s.ficha, {}) }));
  return { names, fichas, opcoes, hostis, semNomes };
}
