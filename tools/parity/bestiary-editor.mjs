// bestiary-editor.mjs · o que o editor do bestiário calcula (src/lib/bestia-editor.ts)
// na referência de paridade.
//
// Usado por gen-references.mjs. Cada caso: fn, args, out.
//
//   novaCriatura      o rascunho que "Nova criatura" abre (chaves na ordem)
//   faltasDoRascunho  quais dos três textos faltam, em fontes com e sem cada um
//                     (a chave ausente falta; `null` conta como escrito)
//   derivados         os valores da prévia: cada uma das 333 fontes; fontes sem os
//                     textos do autor (os marcadores); fontes com um valor mudado
//                     (Vigor, Força, Centelha, Vontade, Couraça, massa)
//   rolagemAtaque     o pool e o dano de cada ataque de cada fonte
//
// Fica de fora (e vai no relatório): `validarFonte`/`paraJson`, que são o contrato
// Zod (scripts/criatura-schema.mjs) e escrevem o objeto na ordem do contrato.

const TEXTOS = ['fisiologia', 'comportamento', 'descricao'];
// o que se muda numa fonte: caminho com pontos e o valor novo
const MUDANCAS = [
  { 'atributos.vigor': 1 }, { 'atributos.vigor': 4 }, { 'atributos.vigor': 7 }, { 'atributos.forca': 5 },
  { vontade: 8 }, { centelha: 4 }, { couraca: 3 }, { 'corpo.massa': 5 }, { 'corpo.massa': 400 },
  { 'atributos.vigor': 3, 'atributos.forca': 3, centelha: 2 },
];

function aplica(src, mudancas, faltas) {
  const c = structuredClone(src);
  for (const [caminho, valor] of Object.entries(mudancas)) {
    const ks = caminho.split('.');
    let o = c;
    for (const k of ks.slice(0, -1)) o = o[k] ??= {};
    o[ks[ks.length - 1]] = valor;
  }
  for (const k of faltas) delete c[k];
  return c;
}

export function buildBestiaryEditorCases({ editor, sources }) {
  const cases = [];
  const add = (fn, args, out) => cases.push({ fn, args, out: out === undefined ? null : out });
  // uma mudança que o contrato Zod recusa (a Couraça pede o perfil, por exemplo) não entra: o Rust não tem o contrato
  const tenta = (fn, args, f) => { try { add(fn, args, f()); } catch { /* recusada pelo contrato */ } };
  add('novaCriatura', [], editor.novaCriatura());

  // faltasDoRascunho: os oito subconjuntos de textos presentes, com valor, null e texto vazio
  for (let m = 0; m < 8; m++) {
    for (const valor of ['x', null, '']) {
      const c = {};
      TEXTOS.forEach((k, i) => { if (m & (1 << i)) c[k] = valor; });
      add('faltasDoRascunho', [c], editor.faltasDoRascunho(c));
    }
  }
  add('faltasDoRascunho', [editor.novaCriatura()], editor.faltasDoRascunho(editor.novaCriatura()));

  // derivados
  tenta('derivados', ['@nova', {}, []], () => editor.derivados(editor.novaCriatura()));
  for (const src of sources) tenta('derivados', [src.id, {}, []], () => editor.derivados(src));
  sources.forEach((src, i) => {
    if (i % 8 === 0) {
      for (const faltas of [['descricao'], ['fisiologia', 'descricao'], ['comportamento'], TEXTOS]) {
        tenta('derivados', [src.id, {}, faltas], () => editor.derivados(aplica(src, {}, faltas)));
      }
    }
    if (i % 12 === 0) {
      for (const m of MUDANCAS) tenta('derivados', [src.id, m, []], () => editor.derivados(aplica(src, m, [])));
    }
  });
  // a criatura nova com valores mudados
  for (const m of MUDANCAS) {
    tenta('derivados', ['@nova', m, []], () => editor.derivados(aplica(editor.novaCriatura(), m, [])));
  }

  // rolagemAtaque
  for (const src of sources) {
    for (const a of src.ataques || []) tenta('rolagemAtaque', [src.id, a.nome], () => editor.rolagemAtaque(src, { nome: a.nome }));
  }
  return cases;
}
