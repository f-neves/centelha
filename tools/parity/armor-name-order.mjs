// armor-name-order.mjs · a ordem das chaves de uma peça de armadura depois de
// ganhar ou perder o `nome`, em cada caminho que a fonte percorre.
//
// Usado por gen-references.mjs. O `JSON.stringify` escreve as chaves na ordem em
// que o objeto as criou, e `chave: undefined` ocupa o lugar dela sem aparecer no
// texto. Na fonte, uma peça de armadura nasce de dois jeitos:
//
//   adicionada pela tela   `{ uid, base, vestida: true }` (ficha-engine.ts, o clique de
//                          `data-arm-add`): sem as chaves `nome`, `mod`, `item`, `img`, `enq`
//   lida (localStorage,    o `normalize` refaz cada peça como `{ uid, base, nome, mod, item,
//   `#p=`, ficha antiga)   img, enq, vestida }`, com `undefined` onde falta valor: as chaves
//                          existem, na ordem, só que não aparecem no texto
//
// e o campo de nome só faz `p.nome = valor || undefined`. Então `nome` cai depois
// de `base` numa peça lida (a chave já existe) e **no fim, depois de `vestida`**
// numa peça adicionada nesta sessão (a chave nasce ali). O texto da peça, antes
// de renomear, é o MESMO nos dois caminhos: o motor, que só vê o texto, não tem
// como saber qual dos dois vale.
//
// Cada trecho é CORTADO do arquivo da fonte (a âncora tem de ser única e o fim do
// trecho tem de ser o esperado: se a fonte mudar, o gerador para) e EXECUTADO.

import fs from 'node:fs';

const ENGINE = 'src/lib/ficha-engine.ts';
const FORMATO = 'src/lib/ficha-formato.ts';
const UID_SEGURO = 'src/lib/uid-seguro.ts';

function cut(srcDir, rel, anchor, count, mustEndWith) {
  const lines = fs.readFileSync(`${srcDir}/${rel}`, 'utf8').split('\n');
  const hits = lines.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${rel}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const code = lines.slice(hits[0], hits[0] + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) {
    throw new Error(`${rel}:${hits[0] + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  }
  return { code: code.replace(/: any/g, ''), line: hits[0] + 1 };
}

export function buildArmorNameOrderCases(srcDir) {
  const places = [];
  const take = (rel, anchor, count, end, what) => {
    const { code, line } = cut(srcDir, rel, anchor, count, end);
    places.push({ what, file: rel, line, anchor, lines: count });
    return code;
  };
  const addCode = take(ENGINE, '.push({ uid, base: escolha, vestida: true });', 1, 'vestida: true });', 'adicionar a armadura (o clique)');
  const renameCode = take(ENGINE, 'p.nome = nm.value.trim() || undefined;', 1, '|| undefined;', 'o campo de nome da armadura');
  const normalizeCode = take(ENGINE, 'const modsAntigos = ', 6, 'baseArmadura(p.base));', 'o `normalize` das armaduras');
  const toNewCode = take(FORMATO, 'const pecaNova = (p: any) => {', 6, '};', 'a peça na forma gravada (pecaNova)');
  const toOldCode = take(FORMATO, 'const pecaVelha = (p: any) => {', 6, '};', 'a peça na forma de leitura (pecaVelha)');

  const pecaNova = new Function(`${toNewCode}\nreturn pecaNova;`)();
  const pecaVelha = new Function(`${toOldCode}\nreturn pecaVelha;`)();
  let n = 0;
  const novoUid = () => `u${++n}`;
  const baseArmadura = (b) => typeof b === 'string' && b !== '' && b !== 'inexistente';
  const add = new Function('S', 'uid', 'escolha', addCode);
  // O `uidSeguro` que o `normalize` chama (src/lib/uid-seguro.ts): o texto da regra e da função, cortados da
  // fonte; só os tipos do TypeScript saem (a mão o cortaria errado se a regra mudasse).
  const uidRule = take(UID_SEGURO, 'export const UID_VALIDO =', 1, '/;', 'a regra do `uid` seguro (UID_VALIDO)');
  const uidFn = take(UID_SEGURO, 'export const uidSeguro =', 1, ': novo());', 'o `uidSeguro`');
  const uidSafe = new Function(
    `${uidRule.replace('export const', 'const')}\n${uidFn
      .replace('export const', 'const')
      .replace('(u: unknown, novo: () => string): string =>', '(u, novo) =>')}\nreturn uidSeguro;`,
  )();
  const normalize0 = new Function('S', 'novoUid', 'baseArmadura', 'uidSeguro', `${normalizeCode}`);
  const normalize = (S, nu, ba) => normalize0(S, nu, ba, uidSafe);
  const rename = (p, value) => new Function('p', 'nm', renameCode)(p, { value });

  /** O texto da peça como a tela a grava (`fichaParaGravar` põe `pecaNova` em cada peça). */
  const saved = (p) => JSON.stringify(pecaNova(p));
  /** Guardar e ler de volta: `pecaVelha` e o `normalize`, como no carregamento. */
  const reload = (text, extra = {}) => {
    const S = { equip: { armaduras: [pecaVelha(JSON.parse(text))], ...extra } };
    normalize(S, novoUid, baseArmadura);
    return S.equip.armaduras[0];
  };
  const keys = (text) => Object.keys(JSON.parse(text));

  const cases = [];
  const run = (name, path, build, names) => {
    n = 0;
    const p = build();
    const before = saved(p);
    // a peça em memória (a forma de leitura, `undefined` fora do texto): o que o motor vê
    const beforeMemory = JSON.stringify(p);
    for (const v of names) rename(p, v);
    const after = saved(p);
    cases.push({ name, path, uid: p.uid, beforeMemory, before, names, afterMemory: JSON.stringify(p), after, afterKeys: keys(after) });
  };

  const fresh = (base = 'gambeson') => () => {
    const S = { equip: {} };
    add(S, novoUid(), base);
    return S.equip.armaduras[0];
  };
  for (const base of ['gambeson', 'c']) {
    // (a) adicionada nesta sessão e renomeada
    run(`a:adicionada-e-renomeada:${base}`, 'a', fresh(base), ['Cota de aço']);
    run(`a:adicionada-renomeada-apagada-e-de-novo:${base}`, 'a', fresh(base), ['A', '', 'B']);
    run(`a:adicionada-e-renomeada-com-espacos:${base}`, 'a', fresh(base), ['  Com espaços  ']);
    run(`a:adicionada-e-nome-vazio:${base}`, 'a', fresh(base), ['   ']);
    // (b) gravada sem nome, lida de novo e renomeada
    const savedFresh = () => saved(fresh(base)());
    run(`b:gravada-lida-e-renomeada:${base}`, 'b', () => reload(savedFresh()), ['Cota de aço']);
    run(`b:gravada-lida-renomeada-apagada-e-de-novo:${base}`, 'b', () => reload(savedFresh()), ['A', '', 'B']);
    run(`b:gravada-lida-e-nome-vazio:${base}`, 'b', () => reload(savedFresh()), ['   ']);
    // a mesma peça renomeada na sessão e lida de novo, depois renomeada outra vez
    run(`b:renomeada-gravada-lida-e-renomeada:${base}`, 'b', () => {
      const p = fresh(base)();
      rename(p, 'Primeiro');
      return reload(saved(p));
    }, ['Segundo']);
  }
  // (c) vinda de ficha antiga (só o id) ou de uma peça com o item inteiro e a mod
  const oldSheet = (peca) => () => {
    const S = { equip: { armaduras: [peca], armMod: { gambeson: { penalidade: 1 } } } };
    normalize(S, novoUid, baseArmadura);
    return S.equip.armaduras[0];
  };
  run('c:ficha-antiga-so-o-id', 'c', oldSheet('gambeson'), ['Cota de aço']);
  run('c:ficha-antiga-so-o-id-e-nome-vazio', 'c', oldSheet('gambeson'), ['  ']);
  run('c:peca-com-item-e-ajuste', 'c', oldSheet({ uid: 'u9', base: 'c', item: { nome: 'Minha', soak: { corte: 2 } }, mod: { penalidade: 1 }, vestida: false }), ['Outro']);
  run('c:peca-com-nome-trocada', 'c', oldSheet({ uid: 'u9', base: 'gambeson', nome: 'Antigo', vestida: true }), ['Novo', '']);
  return { places, cases };
}
