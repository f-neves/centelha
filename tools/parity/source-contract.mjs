// source-contract.mjs · o contrato da fonte da criatura (scripts/criatura-schema.mjs,
// com o scripts/regras-poder-criatura.mjs) na referência de paridade.
//
// Usado por gen-references.mjs. O contrato Zod da fonte roda de verdade
// (`criaturaParaLeituraSchema`, o que o `validarFonte` do editor chama), sobre:
//
//   - as fontes de content/data/bestiario (todas aceitas);
//   - fontes mudadas à mão: um caso de recusa por regra (cada `strict`, cada
//     `refine` e cada mensagem do `validarPoderes`, o perfil da Couraça, as
//     marcas de forma), e fontes com o tipo errado, chave faltando e chave a mais;
//   - fontes mudadas por sorteio (semente fixa): trocas, remoções e chaves a mais
//     em lugares sorteados, que exercitam a união, o objeto sujo e o abortado.
//
// Cada caso é { name, base, ops, out }: a fonte de `base` com as mudanças `ops`
// (as mesmas que o Rust refaz), e `out`:
//
//   { ok: true,  same: true }              aceita, e a saída é a própria fonte (mesmas chaves, mesma ordem)
//   { ok: true,  same: false, data }       aceita, e a saída é `data` (as chaves na ordem do contrato, textos aparados)
//   { ok: false, issues: [...] }           recusada: cada problema é { code, path, message, unionErrors? }
//
// As mudanças (`ops`), refeitas igual nos dois lados:
//   { op: 'set', path, value }   põe o valor (a chave nova vai para o fim; no fim da lista, acrescenta)
//   { op: 'del', path }          tira a chave (ou o item da lista)
//   { op: 'rename', path, to }   troca o nome da chave sem mudar o lugar dela
//   { op: 'reverse', path }      inverte a ordem das chaves do objeto
//   { op: 'push', path, value }  acrescenta no fim da lista
//
// Mais dois grupos, sobre os casos aceitos: `draft` (o `validarRascunho` do
// editor, sobre a fonte sem os textos do autor) e `json` (o `paraJson`: o
// tamanho e uma soma de verificação FNV-1a de 32 bits do texto, e o texto inteiro
// em alguns).

import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

export const SOURCE_SEED = 20261204;

export async function loadSourceSchema(srcDir) {
  return import(pathToFileURL(path.join(srcDir, 'scripts', 'criatura-schema.mjs')).href);
}

// ---------------------------------------------------------------- as mudanças

export function applyOps(base, ops) {
  const root = structuredClone(base);
  const isObj = (x) => x !== null && typeof x === 'object' && !Array.isArray(x);
  const fail = (why) => { throw new Error(`mudança que o Rust não refaz: ${why}`); };
  // um passo só vale numa lista com índice, ou num objeto com chave de texto
  const step = (x, k) => {
    if (Array.isArray(x) && Number.isInteger(k) && k >= 0 && k < x.length) return x[k];
    if (isObj(x) && typeof k === 'string' && Object.hasOwn(x, k)) return x[k];
    return fail(`caminho ${JSON.stringify(k)}`);
  };
  const at = (p) => p.reduce(step, root);
  for (const o of ops) {
    const last = o.path[o.path.length - 1];
    if (o.op === 'set' || o.op === 'del' || o.op === 'rename') {
      const par = at(o.path.slice(0, -1));
      if (o.op === 'set') {
        if (Array.isArray(par) && Number.isInteger(last) && last >= 0 && last <= par.length) par[last] = o.value;
        else if (isObj(par) && typeof last === 'string') par[last] = o.value;
        else fail('set');
      } else if (o.op === 'del') {
        step(par, last);
        if (Array.isArray(par)) par.splice(last, 1); else delete par[last];
      } else {
        if (!isObj(par) || typeof last !== 'string' || !Object.hasOwn(par, last)) fail('rename');
        const entries = Object.entries(par).map(([k, v]) => [k === last ? o.to : k, v]);
        for (const k of Object.keys(par)) delete par[k];
        for (const [k, v] of entries) par[k] = v;
      }
    } else if (o.op === 'push') {
      const list = at(o.path);
      if (!Array.isArray(list)) fail('push');
      list.push(o.value);
    } else if (o.op === 'reverse') {
      const target = at(o.path);
      if (!isObj(target)) fail('reverse');
      const entries = Object.entries(target).reverse();
      for (const k of Object.keys(target)) delete target[k];
      for (const [k, v] of entries) target[k] = v;
    } else fail(o.op);
  }
  return root;
}

// ---------------------------------------------------------------- o contrato

const issueOf = (i) => {
  const o = { code: i.code, path: i.path, message: i.message };
  if (i.unionErrors) o.unionErrors = i.unionErrors.map((e) => e.issues.map(issueOf));
  return o;
};

function run(schema, input) {
  const r = schema.safeParse(input);
  if (r.success) {
    const same = JSON.stringify(r.data) === JSON.stringify(input);
    return same ? { ok: true, same: true } : { ok: true, same: false, data: r.data };
  }
  return { ok: false, issues: r.error.issues.map(issueOf) };
}

// FNV-1a de 32 bits sobre os bytes UTF-8
export function fnv1a(text) {
  let h = 0x811c9dc5;
  for (const b of Buffer.from(text, 'utf8')) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

// ---------------------------------------------------------------- os casos

const set = (p, value) => ({ op: 'set', path: p, value });
const del = (p) => ({ op: 'del', path: p });
const push = (p, value) => ({ op: 'push', path: p, value });
const rename = (p, to) => ({ op: 'rename', path: p, to });
const reverse = (p) => ({ op: 'reverse', path: p });

// os poderes de teste: um poder de cada forma de pagar, para trocar e quebrar
const power = (extra = {}) => Object.fromEntries(Object.entries({
  categoria: 'inato', nome: 'Poder de teste', formas: 'todas', classe: 'regra da ficha',
  ativacao: 'Ação.', duracao: 'Instantânea.', alcance: 'Toque.', area: 'Um alvo.', efeito: 'Faz algo.',
  dano: 'Nenhum.', resistencia: 'Nenhuma.', limiteDeUso: 'Sem limite.', ...extra,
}).filter(([, v]) => v !== undefined));

const PHRASES = [
  'Guarda 3 doses.', 'Armazena duas cargas.', 'Estoque de 4 espinhos.', 'Produz 1 dose em 2 horas.', 'Recupera uma carga a cada 3 dias.',
  'Usos grátis: 2 por cena.', '3 usos grátis por dia.', 'Um uso grátis por cena.', '1 vez por semana.', 'Dois usos por história.', 'Três vezes por dia.',
  'Recarga de 6 Ticks.', 'Disponível a cada 4 Ticks.', 'Um uso a cada 10 ticks.', 'No máximo uma vez a cada 6 Ticks.', 'Pulso a cada 6 ticks.',
  'Custa 2 de Energia.', 'Gasta Mana.', 'Paga 1 Energia por uso.', 'Usos extras custam Mana.', 'Sem Energia.', 'Sem gastar Mana.', 'Não custa Mana.',
  'Não gasta Energia nem Mana.', 'Sem uso extra nem ampliação.', 'Nunca se amplia.', 'Pode ampliar o alcance.', 'Ampliação por Mana.', 'Com ampliado alcance.',
  'A Técnica do livro é ativa e custa Energia.', 'Custa 1 de Energia, como a Técnica do livro.', 'Recupera 1 uso por hora.', 'Recupera 1 PV por hora.',
  'Regenera uma dose a cada hora.', 'Recarrega em 2 horas.', 'A ativação se completa em 1 hora.', 'Volta o uso em 3 horas.', 'Usos voltam por hora.',
  'O pedido ao patrono exige uma contrapartida: aceita um sacrifício, com preparo de horas.', 'Solicita ajuda e aceita um pacto, com ritual.',
  'Suplica pelo favor, paga o preço, prepara o selo.', 'Sem repetir nem ampliação.', 'Não permite usos adicionais.', 'Repetir o milagre.',
  'Gasta a dose da Peçonha, parte da mesma dose.', 'Usa a dose de Veneno Fraco.', 'Dose única.', 'Uso extra por Mana.',
];
const CATEGORIES = ['substancia', 'inato', 'sobrenatural', 'magia', 'milagre', undefined];
const CLASSES = ['livro', 'regra da ficha', 'sem regra ainda'];
const FIELDS8 = ['ativacao', 'duracao', 'alcance', 'area', 'efeito', 'dano', 'resistencia', 'limiteDeUso'];

// uma fonte sorteada: o caminho de cada nó (objeto, lista ou valor)
function nodes(value, prefix = [], out = []) {
  if (value && typeof value === 'object') {
    out.push({ path: prefix, value });
    const keys = Array.isArray(value) ? value.map((_, i) => i) : Object.keys(value);
    for (const k of keys) nodes(value[k], [...prefix, k], out);
  } else out.push({ path: prefix, value });
  return out;
}

export function buildSourceCases({ schemas, sources, semeadoDe, editor }) {
  const cases = [];
  const skipped = { threw: 0, names: [] };
  const names = Object.keys(sources).sort();
  const schema = schemas.criaturaParaLeituraSchema;
  const add = (name, baseId, ops) => {
    let input;
    try {
      input = applyOps(sources[baseId], ops);
      const out = run(schema, input);
      cases.push({ name, base: baseId, ops, out });
      return { input, out };
    } catch (e) {
      skipped.threw++;
      skipped.names.push(name);
      return null;
    }
  };

  // 1) as fontes de content/: todas aceitas
  for (const id of names) {
    const r = add(id, id, []);
    if (!r || !r.out.ok) throw new Error(`a fonte ${id} deixou de ser aceita pelo contrato`);
  }

  // 2) uma recusa por regra
  const A = 'arconte-cao';       // formas, deslocamento e ataques de forma, elementos
  const B = 'aboleth';           // perfil da Couraça, poderes
  const E = 'enxame-de-aranhas'; // enxame
  const strictAt = (base, p, key = 'campoAMais') => [`extra:${base}:${p.join('.') || 'raiz'}`, base, [set([...p, key], 1)]];
  const targeted = [];
  const T = (name, base, ops) => targeted.push([name, base, ops]);
  for (const p of [[], ['corpo'], ['atributos'], ['virtudes'], ['deslocamento'], ['deslocamento', 'terra'], ['equipamento'], ['elementos'],
    ['fisiologia'], ['aptidoes'], ['comportamento'], ['ecologia'], ['lore', 0], ['revisao', 0], ['formaPrincipal'],
    ['elementos', 'fraquezas', 0], ['comoLuta', 0], ['sentidos', 0], ['habilidadesEspeciais', 0], ['habilidadesEspeciais', 0, 'base'],
    ['formas', 0], ['formas', 0, 'corpo'], ['formas', 0, 'fisiologia'], ['formas', 0, 'ataques', 0], ['formas', 0, 'equipamento'],
    ['especialidades', 'prontidao', 0], ['corpo', 'segundoTamanho']]) {
    for (const base of [A, B, 'aguia-real']) {
      try {
        const probe = p.reduce((x, k) => x?.[k], sources[base]);
        if (probe && typeof probe === 'object') targeted.push(strictAt(base, p));
      } catch { /* o caminho não existe nesta fonte */ }
    }
  }
  T('extra:enxame', E, [set(['enxame', 'extra'], 1)]);
  T('extra:arsenal', 'campeao-esqueletico', [set(['equipamento', 'arsenal', 0, 'extra'], 1)]);
  T('extra:armadura', 'campeao-esqueletico', [set(['equipamento', 'armaduras', 0, 'extra'], 1)]);
  // corpo
  T('corpo:sem-massa', B, [del(['corpo', 'massa'])]);
  T('corpo:semMassa-e-massa', B, [set(['corpo', 'semMassa'], true)]);
  T('corpo:semMassa-falso', B, [set(['corpo', 'semMassa'], false)]);
  T('corpo:volume-sem-semMassa', B, [set(['corpo', 'volume'], 2)]);
  T('corpo:semMassa-sem-volume', 'arconte-lanterna', [del(['corpo', 'volume'])]);
  T('corpo:nem-massa-nem-semMassa', B, [del(['corpo', 'massa']), set(['corpo', 'volume'], 1)]);
  T('corpo:posturaDoTamanho-vazia', B, [set(['corpo', 'posturaDoTamanho'], '   ')]);
  T('corpo:posturaDoTamanho-aparada', B, [set(['corpo', 'posturaDoTamanho'], '  de pé  ')]);
  T('corpo:linhaPVMotivo-sem-linha', 'aguia-real', [del(['corpo', 'linhaPV'])]);
  T('corpo:linhaPVMotivo-vazio', 'aguia-real', [set(['corpo', 'linhaPVMotivo'], ' ')]);
  T('corpo:apoio-errado', B, [set(['corpo', 'apoio'], 'voador')]);
  T('corpo:profundidade-texto', B, [set(['corpo', 'profundidade'], '1')]);
  T('corpo:profundidade-nula', B, [set(['corpo', 'profundidade'], null)]);
  T('corpo:semMassa-literal', 'arconte-lanterna', [set(['corpo', 'semMassa'], 1)]);
  T('corpo:segundoTamanho-sem-area', 'aguia-real', [del(['corpo', 'segundoTamanho', 'area'])]);
  // deslocamento
  T('desl:vazio', B, [set(['deslocamento'], {})]);
  T('desl:terra-sem-arranque', B, [del(['deslocamento', 'terra', 'arranque'])]);
  T('desl:terra-negativa', B, [set(['deslocamento', 'terra', 'batalha'], -1)]);
  T('desl:meio-desconhecido', B, [set(['deslocamento', 'asas'], { batalha: 1 })]);
  T('desl:voo-sem-batalha', B, [set(['deslocamento', 'voo'], { arranque: 1 })]);
  T('desl:terra-nula', B, [set(['deslocamento', 'terra'], null)]);
  T('desl:forma-vazio', 'bralani', [set(['formas', 0, 'deslocamento'], {})]);
  T('desl:forma-nula', 'bralani', [set(['formas', 0, 'deslocamento', 'terra'], null)]);
  // formas
  T('formas:sem-principal', A, [del(['formaPrincipal'])]);
  T('formas:sem-formas', A, [del(['formas'])]);
  T('formas:vazia', A, [set(['formas'], [])]);
  T('formas:id-repetido', A, [set(['formas', 0, 'id'], sources[A].formaPrincipal.id)]);
  T('formas:id-ruim', A, [set(['formas', 0, 'id'], 'Forma Ruim')]);
  T('formas:tamanho-sem-area', A, [set(['formas', 0, 'corpo'], { tamanhoEscolhido: 'grande' })]);
  T('formas:linhaPVMotivo-sem-linha', A, [set(['formas', 0, 'corpo'], { linhaPVMotivo: 'x' })]);
  T('formas:marca-inexistente-poder', A, [set(['habilidadesEspeciais', 0, 'formas'], ['nao-existe'])]);
  T('formas:marca-inexistente-sentido', A, [set(['sentidos', 0, 'formas'], ['nao-existe', 'outra'])]);
  T('formas:marca-inexistente-comoLuta', A, [set(['comoLuta', 0, 'formas'], ['nao-existe'])]);
  T('formas:marca-vazia', A, [set(['sentidos', 0, 'formas'], [])]);
  T('formas:marca-numero', A, [set(['sentidos', 0, 'formas'], 5)]);
  T('formas:marca-id-ruim', A, [set(['sentidos', 0, 'formas'], ['Ruim'])]);
  T('formas:tamanho-sem-area-com-outro-erro', A, [set(['formas', 0, 'corpo'], { tamanhoEscolhido: 'grande' }), set(['ameaca'], 7)]);
  T('formas:linhaPVMotivo-sem-linha-com-outro-erro', A, [set(['formas', 0, 'corpo'], { linhaPVMotivo: 'x' }), set(['ameaca'], 7)]);
  T('formas:legado-sem-area', A, [set(['formas', 0, 'corpo', 'tamanhoEscolhido'], 'enorme'), del(['formas', 0, 'corpo', 'area'])]);
  T('formas:atributos-parcial', 'ghaele-azata', [set(['formas', 0, 'atributos', 'forca'], -2)]);
  T('formas:couraca-alta', 'lobisomem', [set(['formas', 0, 'couraca'], 13)]);
  T('formas:outraForma-vazia', 'couatl', [set(['formas', 0, 'outraForma'], '  ')]);
  T('formas:min1', A, [set(['formas'], []), del(['formaPrincipal'])]);
  // elementos
  T('elem:repetido-no-grupo', A, [push(['elementos', 'fraquezas'], { tipo: sources[A].elementos.fraquezas[0].tipo, formas: 'todas' })]);
  T('elem:conflito-entre-grupos', A, [push(['elementos', 'resistencias'], { tipo: sources[A].elementos.fraquezas[0].tipo, formas: 'todas' })]);
  T('elem:forma-diferente-ok', A, [push(['elementos', 'resistencias'], { tipo: sources[A].elementos.fraquezas[0].tipo, formas: [sources[A].formas[0].id] })]);
  T('elem:tipo-ruim', A, [set(['elementos', 'fraquezas', 0, 'tipo'], 'Fogo Forte')]);
  T('elem:marca-inexistente', A, [set(['elementos', 'fraquezas', 0, 'formas'], ['nao-existe'])]);
  T('elem:sem-forma-principal-repetido', B, [push(['elementos', 'resistencias'], { tipo: 'fogo', formas: 'todas' }), push(['elementos', 'fraquezas'], { tipo: 'fogo', formas: 'todas' })]);
  // Couraça
  T('couraca:sem-perfil', B, [del(['perfilCouraca']), set(['couraca'], 3)]);
  T('couraca:zero-sem-perfil-ok', B, [del(['perfilCouraca']), set(['couraca'], 0)]);
  T('couraca:perfil-ruim', B, [set(['perfilCouraca'], 'metal')]);
  T('couraca:acima-de-12', B, [set(['couraca'], 13)]);
  T('couraca:fracao', B, [set(['couraca'], 2.5)]);
  T('couraca:negativa', B, [set(['couraca'], -1)]);
  T('couraca:forma-sem-perfil', 'lobisomem', [del(['perfilCouraca']), set(['formas', 0, 'couraca'], 4)]);
  T('couraca:forma-herda-perfil', 'lobisomem', [set(['perfilCouraca'], 'couro'), set(['formas', 0, 'couraca'], 4)]);
  T('couraca:forma-com-perfil-proprio', 'lobisomem', [del(['perfilCouraca']), set(['formas', 0, 'couraca'], 4), set(['formas', 0, 'perfilCouraca'], 'mole')]);
  // fisiologia e aptidões
  T('fis:sem-respiracao-nem-tipoCorpo', B, [del(['fisiologia', 'respiracao'])]);
  T('fis:tipoCorpo-no-lugar', B, [del(['fisiologia', 'respiracao']), set(['fisiologia', 'tipoCorpo'], 'constructo')]);
  T('fis:tipoCorpo-ruim', B, [set(['fisiologia', 'tipoCorpo'], 'planta')]);
  T('fis:mente-vazia', B, [set(['fisiologia', 'mente'], ' ')]);
  T('fis:sem-tracos', B, [del(['fisiologia', 'tracos'])]);
  T('fis:familias-vazia', B, [set(['fisiologia', 'familiasMentaisIgnoradas'], [])]);
  T('fis:familia-ruim', B, [set(['fisiologia', 'familiasMentaisIgnoradas'], ['raiva'])]);
  T('fis:sem-fisiologia', B, [del(['fisiologia'])]);
  T('apt:falta-uma', B, [del(['aptidoes', 'carga'])]);
  T('apt:tipo-errado', B, [set(['aptidoes', 'montaria'], 'sim')]);
  // fraqueza da Regeneração
  const FR = 'diabo-barbado';
  const fr = sources[FR].habilidadesEspeciais.findIndex((h) => h.fraqueza);
  T('extra:fraqueza', FR, [set(['habilidadesEspeciais', fr, 'fraqueza', 'extra'], 1)]);
  T('fraqueza:interrompe-sem-duracao', FR, [set(['habilidadesEspeciais', fr, 'fraqueza'], { forma: 'interrompe', tipos: ['prata'] })]);
  T('fraqueza:nao-regenera-com-duracao', FR, [set(['habilidadesEspeciais', fr, 'fraqueza'], { forma: 'naoRegenera', tipos: ['prata'], duracao: '1 hora' })]);
  T('fraqueza:ok-interrompe', FR, [set(['habilidadesEspeciais', fr, 'fraqueza'], { forma: 'interrompe', tipos: ['prata'], duracao: '1 hora' })]);
  T('fraqueza:forma-ruim', FR, [set(['habilidadesEspeciais', fr, 'fraqueza', 'forma'], 'para')]);
  T('fraqueza:sem-tipos', FR, [set(['habilidadesEspeciais', fr, 'fraqueza', 'tipos'], [])]);
  T('fraqueza:tipo-vazio', FR, [set(['habilidadesEspeciais', fr, 'fraqueza', 'tipos'], ['  '])]);
  // ataques
  T('ataque:arma-ruim', 'aasimar', [set(['ataques', 0, 'arma'], 'Espada Longa')]);
  T('ataque:natural-dado-ruim', B, [set(['ataques', 0, 'dado'], '1d8')]);
  T('ataque:natural-dado-nulo', B, [set(['ataques', 0, 'dado'], null)]);
  T('ataque:natural-dado-com-sinal', B, [set(['ataques', 0, 'dado'], '2d6-1')]);
  T('ataque:natural-pgr-curto', B, [set(['ataques', 0, 'pgr'], [1, 1])]);
  T('ataque:natural-pgr-longo', B, [set(['ataques', 0, 'pgr'], [1, 1, 1, 1])]);
  T('ataque:natural-pgr-meio', B, [set(['ataques', 0, 'pgr'], [1, 2, 1])]);
  T('ataque:natural-multiplicador', B, [set(['ataques', 0, 'multiplicadorForca'], 3)]);
  T('ataque:natural-tipoDano', B, [set(['ataques', 0, 'tipoDano'], 'plasma')]);
  T('ataque:natural-classe', B, [set(['ataques', 0, 'classe'], 'enorme')]);
  T('ataque:natural-justificativa-vazia', B, [set(['ataques', 0, 'justificativa'], ' ')]);
  T('ataque:natural-acerto-fracao', B, [set(['ataques', 0, 'acerto'], 0.5)]);
  T('ataque:natural-sem-nome', B, [del(['ataques', 0, 'nome'])]);
  T('ataque:arma-tamanho-ruim', 'aasimar', [set(['ataques', 0, 'tamanho'], 'gigante')]);
  T('ataque:texto', B, [set(['ataques', 0], 'ataque')]);
  T('ataque:lista-no-lugar', B, [set(['ataques'], {})]);
  // poderes: o contrato de cada poder
  const H = ['habilidadesEspeciais'];
  const only = (h) => set(H, [h]);
  T('poder:livro-com-campo', B, [only(power({ classe: 'livro' }))]);
  T('poder:livro-com-regra', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'livro', regra: 'agarrar' })]);
  T('poder:livro-com-tecnica-e-arte', B, [only({ categoria: 'magia', nome: 'X', formas: 'todas', classe: 'livro', tecnica: { id: 'golpe-pesado', nivel: 1 }, arte: { id: 'fogo', nivel: 1 }, texto: 'um detalhe' })]);
  T('poder:regra-da-ficha-com-regra', B, [only(power({ regra: 'agarrar' }))]);
  T('poder:regra-da-ficha-vazios', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'regra da ficha', ativacao: ' ', duracao: '' })]);
  T('poder:sem-regra-ainda-completo', B, [only(power({ classe: 'sem regra ainda' }))]);
  T('poder:sem-regra-ainda-sem-efeito', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'sem regra ainda' })]);
  T('poder:sem-regra-ainda-ok', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'sem regra ainda', efeito: 'Faz algo.' })]);
  T('poder:sem-categoria', B, [only(power({ categoria: undefined }))]);
  T('poder:manobra-do-livro', B, [only({ nome: 'Agarrar', formas: 'todas', classe: 'livro', regra: 'agarrar' })]);
  T('poder:livro-com-base', B, [only({ nome: 'X', formas: 'todas', classe: 'livro', base: { arte: 'fogo', nivel: 2 } })]);
  T('poder:base-efeito-ruim', B, [only({ categoria: 'magia', nome: 'X', formas: 'todas', classe: 'livro', base: { arte: 'fogo', nivel: 2, efeito: 'inexistente' } })]);
  T('poder:base-arte-ruim', B, [only({ categoria: 'magia', nome: 'X', formas: 'todas', classe: 'livro', base: { arte: 'Fogo', nivel: 2 } })]);
  T('poder:categoria-ruim', B, [only(power({ categoria: 'divino' }))]);
  T('poder:classe-ruim', B, [only(power({ classe: 'outra' }))]);
  T('poder:formas-vazias', B, [only(power({ formas: [] }))]);
  T('poder:nome-numero', B, [only(power({ nome: 7 }))]);
  T('poder:campo-a-mais', B, [only(power({ extra: 1 }))]);
  T('poder:tecnica-sem-nivel', B, [only({ categoria: 'magia', nome: 'X', formas: 'todas', classe: 'livro', tecnica: { id: 'x' } })]);
  T('poder:P3-golem-ferro', 'golem-de-ferro', [only(power({ categoria: 'inato', nome: 'Sopro de gás venenoso' }))]);
  T('poder:P3-golem-ferro-magia', 'golem-de-ferro', [only(power({ categoria: 'magia', nome: ' Sopro de Gás Venenoso ', limiteDeUso: '2 usos grátis por cena.' }))]);
  T('poder:P3-homunculus', 'homunculus', [only(power({ categoria: 'substancia', nome: 'Ferrão sonífero' }))]);
  T('poder:P3-golem-gelo', 'golem-de-gelo', [only(power({ categoria: 'inato', nome: 'Sopro congelante' }))]);
  T('poder:construto-substancia', B, [set(['categoria'], 'construto'), only(power({ categoria: 'substancia', nome: 'Peçonha', limiteDeUso: 'Guarda 3 doses. Produz 1 dose em 2 horas.' }))]);
  T('poder:enxame-pulso', E, [only(power({ nome: 'Pulso de ferroadas', limiteDeUso: 'No máximo uma vez a cada 6 Ticks.' }))]);
  T('poder:enxame-nome-sem-pulso', E, [only(power({ nome: 'Ferroadas', limiteDeUso: 'No máximo uma vez a cada 6 Ticks.' }))]);
  T('poder:pulso-sem-enxame', B, [only(power({ nome: 'Pulso de ferroadas', limiteDeUso: 'No máximo uma vez a cada 6 Ticks.' }))]);
  T('poder:Energia-sem-centelha', B, [set(['centelha'], 0), only(power({ categoria: 'magia', limiteDeUso: '2 usos grátis por cena. Custa 2 de Energia.' }))]);
  T('poder:Mana-sem-artes', B, [set(['artes'], {}), only(power({ categoria: 'magia', limiteDeUso: '2 usos grátis por cena. Gasta Mana.' }))]);
  T('poder:Mana-forma-sem-artes', A, [set(['habilidadesEspeciais'], [power({ categoria: 'magia', limiteDeUso: '2 usos grátis por cena. Gasta Mana.' })]), set(['formas', 0, 'artes'], {})]);
  T('poder:Mana-marca-so-da-forma', A, [set(['habilidadesEspeciais'], [power({ categoria: 'magia', formas: [sources[A].formas[0].id], limiteDeUso: '2 usos grátis por cena. Gasta Mana.' })]), set(['formas', 0, 'artes'], { fogo: 1 })]);
  T('poder:categoria-sem-custo', B, [only(power({ categoria: 'inato', limiteDeUso: 'Custa 1 de Energia.' }))]);
  T('poder:sem-custo-negado', B, [only(power({ categoria: 'inato', limiteDeUso: 'Não custa Energia. Sem gastar Mana.' }))]);
  // não pode ficar de fora: cada mensagem do contrato de um poder tem pelo menos um caso aqui
  T('poder:substancia-sem-estoque', B, [only(power({ categoria: 'substancia', limiteDeUso: 'Sem limite.' }))]);
  T('poder:substancia-ok', B, [only(power({ categoria: 'substancia', limiteDeUso: 'Guarda 3 doses. Produz 1 dose em 2 horas.' }))]);
  T('poder:substancia-so-estoque', B, [only(power({ categoria: 'substancia', limiteDeUso: 'Guarda 3 doses.' }))]);
  T('poder:substancia-dose-alheia', B, [set(H, [power({ categoria: 'substancia', nome: 'Peçonha', limiteDeUso: 'Guarda 3 doses. Produz 1 dose em 2 horas.' }), power({ categoria: 'substancia', nome: 'Antídoto', limiteDeUso: 'Gasta a dose da peçonha, parte da mesma dose.' })])]);
  T('poder:sobrenatural-sem-gratis', B, [only(power({ categoria: 'sobrenatural', limiteDeUso: 'Sem limite.' }))]);
  T('poder:sobrenatural-ok', B, [only(power({ categoria: 'sobrenatural', limiteDeUso: '2 usos grátis por cena.' }))]);
  T('poder:milagre-incompleto', B, [only(power({ categoria: 'milagre', limiteDeUso: 'Sem limite.' }))]);
  T('poder:milagre-ok', B, [only(power({ categoria: 'milagre', ativacao: 'Pede ajuda ao patrono, que aceita um sacrifício, com preparo de horas.', limiteDeUso: '1 vez por semana.' }))]);
  T('poder:milagre-ampliacao', B, [only(power({ categoria: 'milagre', ativacao: 'Pede ajuda ao patrono, que aceita um sacrifício, com preparo de horas.', limiteDeUso: '1 vez por semana. Pode repetir.' }))]);
  T('poder:inato-ampliacao', B, [only(power({ categoria: 'inato', limiteDeUso: 'Pode ampliar o efeito.' }))]);
  T('poder:inato-sem-ampliacao', B, [only(power({ categoria: 'inato', limiteDeUso: 'Sem ampliação. Nunca se amplia.' }))]);
  T('poder:recarga', B, [only(power({ categoria: 'inato', limiteDeUso: 'Recarga de 6 Ticks.' }))]);
  T('poder:uso-volta-por-hora', B, [only(power({ categoria: 'inato', limiteDeUso: 'Recupera 1 uso por hora.' }))]);
  T('poder:regeneracao-por-hora-ok', B, [only(power({ categoria: 'inato', limiteDeUso: 'Recupera 1 PV por hora.' }))]);
  T('poder:sem-regra-ainda-recarga', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'sem regra ainda', efeito: 'Recarrega em 2 horas.' })]);
  T('poder:sem-regra-ainda-substancia', B, [only({ categoria: 'substancia', nome: 'X', formas: 'todas', classe: 'sem regra ainda', efeito: 'Faz algo.' })]);
  T('poder:regra-da-ficha-com-referencias', B, [only(power({ tecnica: { id: 'golpe-pesado', nivel: 1 } }))]);
  T('poder:regra-da-ficha-com-arte', B, [only(power({ arte: { id: 'fogo', nivel: 1 } }))]);
  T('poder:regra-da-ficha-com-texto', B, [only(power({ texto: 'um detalhe' }))]);
  T('poder:sem-regra-ainda-com-texto', B, [only({ categoria: 'inato', nome: 'X', formas: 'todas', classe: 'sem regra ainda', efeito: 'Faz algo.', texto: 'um detalhe' })]);
  T('poder:recarga-entre-campos', B, [only(power({ ativacao: 'recarga', efeito: 'de 3 ticks' }))]);
  T('poder:custo-entre-campos', B, [only(power({ categoria: 'inato', ativacao: 'custa', efeito: 'Energia' }))]);
  T('poder:custo-na-mesma-frase', B, [only(power({ categoria: 'inato', ativacao: 'custa Energia' }))]);
  T('ataque:natural-com-arma', B, [set(['ataques', 0, 'arma'], 'espada-longa')]);
  T('ataque:arma-com-parte', 'aasimar', [set(['ataques', 0, 'parte'], 'tronco')]);
  T('poder:livro-magia-arte', 'cultista', []);
  // o tipo errado e a chave que falta, no alto
  for (const k of Object.keys(sources[B])) {
    T(`falta:${k}`, B, [del([k])]);
    T(`nulo:${k}`, B, [set([k], null)]);
  }
  T('ordem:invertida', B, [reverse([])]);
  T('ordem:corpo-invertido', B, [reverse(['corpo'])]);
  T('ordem:atributos-invertidos', B, [reverse(['atributos'])]);
  T('ordem:habilidades-invertidas', B, [reverse(['habilidades'])]);
  T('ordem:poder-invertido', B, [reverse(['habilidadesEspeciais', 0])]);
  T('ordem:forma-invertida', A, [reverse(['formas', 0])]);
  T('ordem:ataque-invertido', B, [reverse(['ataques', 0])]);
  T('ordem:elementos-invertidos', A, [reverse(['elementos'])]);
  T('ordem:fisiologia-invertida', B, [reverse(['fisiologia'])]);
  T('ordem:desl-invertido', B, [reverse(['deslocamento', 'terra']), reverse(['deslocamento'])]);
  T('record:chave-indice', B, [set(['habilidades', '7'], 1), set(['habilidades', '10'], 2), set(['habilidades', '2'], 3)]);
  T('record:chave-ruim', B, [set(['habilidades', 'Ruim'], 1)]);
  T('record:valor-fracao', B, [set(['habilidades', 'ruim-valor'], 1.5)]);
  T('record:especialidade-valor', B, [set(['especialidades', 'prontidao'], [{ foco: 'x', valor: -1, origem: 'natural' }])]);
  T('record:especialidade-origem', B, [set(['especialidades', 'prontidao'], [{ foco: 'x', valor: 1, origem: 'sorte' }])]);
  T('record:arte-ruim', B, [set(['artes', 'magia-negra'], 1)]);
  T('record:arte-nivel', B, [set(['artes', 'fogo'], -1)]);
  T('texto:descricao-vazia', B, [set(['descricao'], '  ')]);
  T('texto:descricao-aparada', B, [set(['descricao'], '  uma criatura  ')]);
  T('texto:comportamento-vazio', B, [set(['comportamento', 'social'], '')]);
  T('numero:ameaca', B, [set(['ameaca'], 7)]);
  T('numero:ameaca-zero', B, [set(['ameaca'], 0)]);
  T('numero:ameaca-fracao', B, [set(['ameaca'], 2.5)]);
  T('numero:centelha', B, [set(['centelha'], 13)]);
  T('numero:aparencia', B, [set(['aparencia'], 13)]);
  T('numero:atributo', B, [set(['atributos', 'forca'], -1)]);
  T('numero:vontade-texto', B, [set(['vontade'], '3')]);
  T('numero:enxame-zero', E, [set(['enxame', 'individuosPorQuadrado'], 0)]);
  T('numero:enxame-tamanho', E, [set(['enxame', 'tamanhoEquivalente'], 'grande')]);
  T('numero:bonusPV-fracao', 'orc', [set(['bonusPV'], 1.5)]);
  T('id:ruim', B, [set(['id'], 'Aboleth')]);
  T('id:categoria-ruim', B, [set(['categoria'], 'Aberração')]);
  T('id:hifens', B, [set(['papel'], 'a--b')]);
  T('bolsas:ok', B, [set(['bolsas'], [{ nome: 'mochila', itens: [{ item: 'corda', peso: 1, preco: 2 }] }])]);
  T('bolsas:peso-texto', B, [set(['bolsas'], [{ nome: 'mochila', itens: [{ item: 'corda', peso: '1', preco: 2 }] }])]);
  T('equip:arsenal-ref-ruim', 'campeao-esqueletico', [set(['equipamento', 'arsenal', 0, 'ref'], 'x:espada')]);
  T('equip:veneno-vazio', 'drow', [set(['equipamento', 'veneno'], ' ')]);
  T('imagens:numero', B, [set(['imagens'], [1])]);
  T('revisao:ok', B, [set(['revisao'], [{ campo: 'x', motivo: 'y' }])]);
  for (const [name, base, ops] of targeted) add(name, base, ops);

  // 3) os poderes, em combinações sorteadas das frases e das classes
  const rnd = semeadoDe(SOURCE_SEED);
  const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
  const bases = [B, A, E, 'aasimar', 'cultista', 'diabo-do-fosso-pit-fiend', 'golem-de-ferro', 'homunculus', 'aranha-das-fases'];
  for (let n = 0; n < 1800; n++) {
    const base = pick(bases);
    const cat = pick(CATEGORIES);
    const cls = pick(CLASSES);
    const h = { nome: pick(['Poder', 'Sopro de gás venenoso', 'Pulso de teste', 'Ferrão sonífero', 'Peçonha', 'Antídoto', 'Dádiva']), formas: 'todas', classe: cls };
    if (cat) h.categoria = cat;
    const fields = cls === 'livro' && rnd() < 0.7 ? [] : cls === 'sem regra ainda' ? ['efeito', ...(rnd() < 0.2 ? [pick(FIELDS8)] : [])] : FIELDS8;
    for (const f of fields) if (rnd() < 0.9) h[f] = Array.from({ length: Math.floor(rnd() * 3) }, () => pick(PHRASES)).join(' ');
    const extra = rnd() < 0.2 ? [set(['centelha'], 0)] : rnd() < 0.1 ? [set(['categoria'], 'construto')] : rnd() < 0.1 ? [set(['artes'], {})] : [];
    const list = [h];
    if (rnd() < 0.3) list.push({ ...h, nome: pick(['Peçonha', 'Antídoto']), classe: 'regra da ficha', categoria: 'substancia', limiteDeUso: pick(PHRASES) });
    add(`poderes:${n}`, base, [...extra, set(H, list)]);
  }

  // 4) mudanças sorteadas em lugares sorteados
  const wrongs = [() => 'texto', () => 7, () => -3, () => 0.5, () => null, () => true, () => [], () => ({}), () => '', () => '  ', () => 1e21, () => 'a-b', () => 'Maiúscula'];
  for (let n = 0; n < 2600; n++) {
    const base = pick(names);
    const all = nodes(sources[base]).filter((x) => x.path.length > 0);
    const ops = [];
    for (let k = 1 + Math.floor(rnd() * 3); k > 0; k--) {
      const t = pick(all);
      const kind = Math.floor(rnd() * 8);
      try {
        if (kind === 0) ops.push(del(t.path));
        else if (kind === 1 || kind === 2) ops.push(set(t.path, pick(wrongs)()));
        else if (kind === 3 && t.value && typeof t.value === 'object' && !Array.isArray(t.value)) ops.push(set([...t.path, 'campoAMais'], pick(wrongs)()));
        else if (kind === 4 && t.value && typeof t.value === 'object' && !Array.isArray(t.value) && Object.keys(t.value).length) ops.push(rename([...t.path, Object.keys(t.value)[0]], 'chaveRenomeada'));
        else if (kind === 5 && t.value && typeof t.value === 'object' && !Array.isArray(t.value)) ops.push(reverse(t.path));
        else if (kind === 6 && Array.isArray(t.value)) ops.push(push(t.path, t.value.length ? structuredClone(t.value[0]) : pick(wrongs)()));
        else if (kind === 7 && Array.isArray(t.value) && t.value.length) ops.push(set(t.path, []));
        else ops.push(set(t.path, pick(wrongs)()));
      } catch { /* sem mudança */ }
    }
    add(`sorteio:${n}`, base, ops);
  }

  // 5) o rascunho e o JSON, sobre os casos aceitos e alguns recusados
  const draft = [];
  const jsonCases = [];
  const accepted = cases.filter((c) => c.out.ok);
  const texts = ['fisiologia', 'comportamento', 'descricao'];
  let d = 0;
  for (const c of [...accepted.slice(0, 120), ...cases.filter((x) => !x.out.ok).slice(0, 200)]) {
    for (const drop of [[], ['descricao'], ['fisiologia'], ['comportamento'], texts]) {
      if (drop.length && d++ % 3 !== 0) continue;
      const ops = [...c.ops, ...drop.map((k) => del([k]))];
      let input;
      try { input = applyOps(sources[c.base], ops); } catch { continue; }
      let out;
      try {
        const r = editor.validarRascunho(structuredClone(input));
        out = { ok: true, same: JSON.stringify(r) === JSON.stringify(input) };
      } catch (e) {
        if (!e?.issues) { skipped.threw++; continue; }
        out = { ok: false, issues: e.issues.map(issueOf) };
      }
      draft.push({ name: `${c.name}|sem:${drop.join('+') || 'nada'}`, base: c.base, ops, out });
    }
  }
  for (const c of accepted) {
    let input;
    try { input = applyOps(sources[c.base], c.ops); } catch { continue; }
    if (jsonCases.length > 700 && c.ops.length) continue;
    const text = editor.paraJson(structuredClone(input));
    jsonCases.push({
      name: c.name, base: c.base, ops: c.ops, len: Buffer.byteLength(text, 'utf8'), fnv: fnv1a(text),
      ...(jsonCases.length < 12 ? { text } : {}),
    });
  }
  return { cases, draft, json: jsonCases, skipped };
}
