// Prova 2 do ADR 0003: a hidratação das ilhas não duplica nem apaga conteúdo.
//
//   node tools/site/hydration.mjs [dist]
//
// Para cada página de `dist/`, num Chrome ou Edge sem janela:
//   1. lê o texto visível com o JavaScript desligado (a página como sai do
//      gerador, sem WebAssembly);
//   2. abre de novo com o JavaScript ligado, espera as ilhas hidratarem
//      (`<html data-islands="hydrated">`) e lê o texto visível outra vez;
//   3. exige os dois textos iguais, e também o `textContent` do conteúdo
//      (`<main>`, onde está o corpo do capítulo): um bloco duplicado e
//      escondido por CSS não aparece no texto visível, mas aparece aqui;
//   4. clica num botão do seletor de tema e exige o tema trocado (no
//      `<html data-theme>`, no `localStorage` e no botão marcado); recolhe e
//      expande a barra lateral; no celular (375 px), abre a gaveta e fecha
//      com Esc; onde há "Nesta página", abre o sumário e escolhe um título; e,
//      onde há termos do glossário marcados, abre e fecha o cartão pelo mouse
//      e pelo teclado (foco e Esc) e abre e fecha o diálogo do termo;
//   5. exige nenhuma exceção da página e nenhum erro ou aviso no console (em
//      release um descasamento de hidratação vira pânico sem mensagem, por isso
//      as exceções contam; o WebAssembly de depuração escreve o aviso).
//
// Com `CENTELHA_CONFIG` (um JSON), grava essa preferência de diagramação no
// `localStorage` antes de cada página com JavaScript, como faria quem ajustou
// o site atual: o texto tem de continuar igual e sem exceção.
//
// As páginas rodam em `HYDRATION_TABS` abas ao mesmo tempo (padrão 4), cada
// aba num contexto de navegador próprio. A saída sai na ordem das páginas; uma
// página que lança erro ou passa de `HYDRATION_PAGE_TIMEOUT_MS` (padrão 120 s)
// falha com o motivo, e as outras seguem. A ficha entra na fila em partes
// (`SHEET_PARTS`), cada uma com aba e limite próprios, e conta como uma
// página por parte. A linha de cada página diz o tempo dela; a da ficha, o de
// cada conferência.
//
// Sai com código 1 se qualquer página falhar. Só Node 22+ e um navegador
// (`BROWSER` aponta outro executável; `BROWSER_ARGS` acrescenta argumentos,
// como `--no-sandbox` no Linux do CI).

import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { HYDRATED, NAVIGATING, detectBase, lastStep, launch, listPages, serve, trackSteps, waitSelfTest as cdpWaitSelfTest } from './cdp.mjs';
import { READ_PAGE as BESTIARY_READ_PAGE, READ_REFS as BESTIARY_READ_REFS, READ_TOP as BESTIARY_READ_TOP, diffPage as bestiaryDiffPage, diffTops as bestiaryDiffTops } from './bestiary-top.mjs';
import { FORM_WIDTHS, FORMS_READY, READ_FORMS, diffForms } from './bestiary-forms.mjs';
import { MOUNTED_RUST, diffScript as bestiaryDiffScript, runScript as bestiaryRunScript, waitReport as bestiaryWaitReport, watchPackage as bestiaryWatchPackage, waitSelfTest as bestiaryWaitSelfTest } from './bestiary-filters.mjs';
import { READ_VIEWER as BESTIARY_READ_VIEWER, SCROLL_TO as bestiaryScrollTo, clickAt as bestiaryClickAt, diffViewer as bestiaryDiffViewer, press as bestiaryPress, runViewer as bestiaryRunViewer, stepsOf as bestiaryStepsOf } from './bestiary-viewer.mjs';
import { ACCOUNT_LINK_SHOWN, BAR_READ, BAR_SELECTOR, FAKE_ANON, HOST_RESOLVER_RULES, META_URL, checkMarked, fakeMetaTransform, guardNetwork, markedPages, selfTest as sessionSelfTest, sessionScript, startFakeAuth, storageKeyFor } from './p2-sessao.mjs';
import { ACCOUNT_ENTRIES, checkAccountPart, isAccountViewer } from './p2-conta.mjs';
import { CONTA_ADMIN_ENTRIES, CONTA_ADMIN_RELS, checkContaAdminPart, expectedFailure as contaAdminFailure, isContaAdminEntry } from './p2-conta-admin.mjs';
import { MESA_ENTRIES, MESA_RELS, checkMesaPart, isMesaEntry } from './p2-mesa.mjs';
import { COMBAT_ENTRIES, COMBAT_REL, checkCombatPart, isCombatEntry, isProofFile } from './p2-mesa-combate.mjs';
import { checkPhoneBoard } from './p2-tabuleiro-no-celular.mjs';
import { checkFitaStays } from './p2-fita-parada.mjs';
import { checkGridFullScreen } from './p2-tela-cheia.mjs';
import { checkSymbol } from './p2-simbolo.mjs';
import { PLAYER_ENTRIES, PLAYER_REL, checkPlayerPart, isPlayerEntry } from './p2-mesa-jogador.mjs';
import { BESTIARY_TABLE_ENTRIES, checkBestiaryTablePart, expectedFailure as tableFailure, isBestiaryTableEntry } from './p2-bestiario-mesa.mjs';
import { MENU_REL, checkSideMenu } from './p2-menu-lateral.mjs';
import { checkFixedToc, checkReading, checkPanel, checkWide } from './p2-sumario-fixo.mjs';
import { PREFS_ENTRIES, PREFS_REL, checkPrefsPart, expectedFailure as prefsFailure, isPrefsEntry } from './p2-preferencias.mjs';
import { MESAS_ENTRIES, MESAS_REL, checkMesasPart, expectedFailure as mesasFailure, isMesasEntry } from './p2-mesas.mjs';
import { PERSONAGEM_ENTRIES, PERSONAGEM_REL, checkPersonagemPart, expectedPersonagemFailure, isPersonagemEntry } from './p2-personagem.mjs';
import { expectedFailure as portraitFailure } from './p2-personagem-retrato.mjs';
import { READ_MODAL as TRAIT_READ_MODAL, PREPARE as TRAIT_PREPARE, clickName as traitClickName, NAME_NOMEADO as TRAIT_NAME_NOMEADO, traitReference } from './sheet-trait-modal.mjs';

// Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
// Os cliques que não chegaram ao alvo, por aba (`click`): entram no relatório
// da página só se ela reprovar, junto com o problema que causaram.
const clickNotes = new WeakMap();

// Diagnóstico da tarefa 058 (o vigia, até o P2_WATCH_READ): tirar junto com o diagnóstico da tarefa 056, quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir: se nenhuma falha da P2 anotada no registro se repetir até 20/12/2026, sai o PR que tira os dois.
// As chamadas que rolam a página ou dão foco, em toda página da prova
// (`openWithIslands`), com a hora, o alvo e o começo da pilha (`<anonymous>`
// é a própria prova). Só anota e chama a original.
const P2_DESC = "(e) => !e ? '-' : e === document ? 'document' : e.nodeType === 1 ? e.tagName + (e.id ? '#' + e.id : '') + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/)[0] : '') : '#'";
const P2_SCROLL_CALLS = `window.__p2calls = []; (() => {
  const d = ${P2_DESC};
  const log = (name, el) => { const s = (new Error().stack || '').split('\\n').slice(3, 5).map((l) => l.trim().replace(/^at /, '').slice(0, 90)).join(' < '); window.__p2calls.push([Math.round(performance.now()), name, d(el), s]); if (window.__p2calls.length > 60) window.__p2calls.shift(); };
  const wrap = (obj, key, name) => { const f = obj && obj[key]; if (typeof f !== 'function') return; obj[key] = function (...a) { log(name, this === window ? null : this); return f.apply(this, a); }; };
  for (const k of ['scrollIntoView', 'scrollTo', 'scrollBy', 'scroll']) wrap(Element.prototype, k, 'el.' + k);
  for (const k of ['scrollTo', 'scrollBy', 'scroll']) wrap(window, k, k);
  wrap(HTMLElement.prototype, 'focus', 'focus');
  wrap(window.HTMLDialogElement && HTMLDialogElement.prototype, 'showModal', 'dialog.showModal');
  wrap(window.HTMLDialogElement && HTMLDialogElement.prototype, 'close', 'dialog.close');
  const st = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
  if (st && st.set) Object.defineProperty(Element.prototype, 'scrollTop', { ...st, set(v) { log('scrollTop=' + Math.round(v), this); st.set.call(this, v); } });
})();`;
// Em volta de cada clique (`click`): cada evento de rolagem (hora, scrollY,
// o elemento com foco) e cada bloco de `main` que mudou de altura (hora,
// alvo, altura antes e depois, topo na página).
const P2_WATCH_START = `(() => { window.__p2watchOff?.(); const d = ${P2_DESC}; const t0 = performance.now();
  const w = window.__p2watch = { t0: Math.round(t0), rolagens: [], alturas: [] };
  const fr = () => { const a = document.activeElement; const r = a && a !== document.body ? a.getBoundingClientRect() : null; return r ? Math.round(r.top) : null; };
  const on = () => { if (w.rolagens.length < 40) w.rolagens.push([Math.round(performance.now() - t0), Math.round(scrollY), d(document.activeElement), document.documentElement.scrollHeight, fr()]); };
  addEventListener('scroll', on, true);
  // Tarefa 064: a altura do documento, o topo do elemento com foco e os
  // deslocamentos de layout (com a fonte) durante o clique. Diagnóstico:
  // tirar junto com os da 056 em 20/12/2026, se nenhuma falha da P2 voltar.
  w.inicio = [Math.round(scrollY), document.documentElement.scrollHeight, d(document.activeElement), fr()];
  w.desloc = [];
  const po = new PerformanceObserver((l) => { for (const e of l.getEntries()) if (w.desloc.length < 20) w.desloc.push([Math.round(e.startTime - t0), +e.value.toFixed(4), e.hadRecentInput, (e.sources || []).slice(0, 3).map((s) => d(s.node && s.node.nodeType === 1 ? s.node : s.node?.parentElement) + ' ' + Math.round(s.previousRect.y) + '>' + Math.round(s.currentRect.y) + ' h' + Math.round(s.previousRect.height) + '>' + Math.round(s.currentRect.height))]); });
  try { po.observe({ type: 'layout-shift' }); } catch {}
  const seen = new WeakMap();
  const ro = new ResizeObserver((es) => { for (const e of es) { const h = Math.round(e.borderBoxSize?.[0]?.blockSize ?? e.contentRect.height); const old = seen.get(e.target); seen.set(e.target, h); if (old !== undefined && old !== h && w.alturas.length < 40) w.alturas.push([Math.round(performance.now() - t0), d(e.target), old + '>' + h, Math.round(e.target.getBoundingClientRect().top + scrollY)]); } });
  for (const el of document.querySelectorAll('main section, main details, main div, main h2, main h3, main ul, main table')) ro.observe(el);
  // Tarefa 064: também o que fica fora do main (os filhos do body) e o próprio
  // documento. Sai com o resto do diagnóstico da 064, em 20/12/2026.
  for (const el of [document.documentElement, ...document.body.children]) ro.observe(el);
  window.__p2watchOff = () => { removeEventListener('scroll', on, true); ro.disconnect(); po.disconnect(); window.__p2watchOff = null; };
  return true; })()`;
// O que o vigia juntou desde o começo do clique, com as chamadas do
// `P2_SCROLL_CALLS` na mesma régua de tempo; desliga o vigia.
const P2_WATCH_READ = `(() => { const w = window.__p2watch; window.__p2watchOff?.(); if (!w) return null;
  return { aperto: w.aperto ?? null, inicio: w.inicio, fim: [Math.round(scrollY), document.documentElement.scrollHeight], rolagens: w.rolagens, alturas: w.alturas, desloc: w.desloc, chamadas: (window.__p2calls || []).filter((c) => c[0] >= w.t0).map((c) => [c[0] - w.t0, c[1], c[2], c[3]]) }; })()`;

// O autoteste da divisão em partes (`splitQueue`, tarefa 069) roda no começo
// de toda prova, sem navegador; com `--autoteste`, mostra cada caso e sai.
// O da sessão falsa (`p2-sessao.mjs`, tarefa 070) roda junto, com o servidor de
// contas falso de verdade, em 127.0.0.1. O das esperas da montagem do
// bestiário (`bestiary-filters.mjs`, tarefa 071) também, e o da espera do
// navegador (`waitFor` do `cdp.mjs`, tarefa 074: a navegação no meio não a derruba).
{
  const suites = [['divisão', splitSelfTest()], ['sessão falsa', await sessionSelfTest()], ['espera do bestiário', await bestiaryWaitSelfTest()], ['espera do navegador', await cdpWaitSelfTest()]];
  const bad = suites.flatMap(([, lines]) => lines.filter((l) => l.startsWith('FALHA')));
  if (process.argv[2] === '--autoteste') {
    for (const [name, lines] of suites) {
      for (const l of lines) console.log(l);
      const n = lines.filter((l) => l.startsWith('FALHA')).length;
      console.log(n ? `${n} casos da ${name} falharam` : `os ${lines.length} casos da ${name} passaram`);
    }
    process.exit(bad.length ? 1 : 0);
  }
  if (bad.length) {
    for (const l of bad) console.error(`autoteste: ${l}`);
    process.exit(2);
  }
  // Uma linha no sucesso, para o log mostrar que o autoteste rodou.
  for (const [name, lines] of suites) console.log(`autoteste da ${name}: os ${lines.length} casos certos`);
}

const dist = resolve(process.argv[2] ?? 'dist');
const base = detectBase(dist);
// `PAGES` (caminhos separados por vírgula) limita a prova a essas páginas. No
// bestiário, `bestiario/[visor]` (ou `[cartão]`, `[cartão 2]`, `[imagens]`,
// `[filtros]`, `[página]`; mais de uma, repetindo o caminho) roda só essas
// entradas: o Repetir mede uma entrada sem as outras.
// A vírgula dentro dos colchetes é do nome da entrada (`personagem/[com sessão, retrato 375]`), não separa páginas.
// O campo vazio é a página inicial (`PAGES=',ficha/'`) e fica, como no split antigo (tarefa 128).
const pageItems = process.env.PAGES ? process.env.PAGES.split(/,(?![^[]*\])/) : null;
const onlyEntry = new Map();
for (const item of pageItems ?? []) {
  const m = item.match(/^(.*?)\[(.+)\]$/);
  if (m) onlyEntry.set(m[1], [...(onlyEntry.get(m[1]) ?? []), m[2]]);
}
const allPages = pageItems ? [...new Set(pageItems.map((p) => p.replace(/\[.*\]$/, '')))] : listPages(dist);
// `HYDRATION_SHARD=i/n` roda só a parte i de n (as páginas de posição i, i+n,
// i+2n... na lista): o CI divide a prova em jobs paralelos, e juntas as partes
// são todas as páginas, com as mesmas conferências.
const shard = (process.env.HYDRATION_SHARD ?? '1/1').split('/').map(Number);
if (!(shard[1] >= 1 && shard[0] >= 1 && shard[0] <= shard[1])) {
  console.error(`HYDRATION_SHARD inválido: ${process.env.HYDRATION_SHARD} (use i/n, 1 <= i <= n)`);
  process.exit(2);
}
// A ficha (a página com `#ficha-regras`) é a mais longa da prova: as
// conferências dela se dividem em partes (`SHEET_PARTS`), e cada parte vira
// uma entrada da fila, com aba, contexto e limite de tempo próprios. A
// primeira parte roda com as conferências de toda página; as outras abrem a
// ficha limpa e só conferem a ficha (e o console). Juntas, são as mesmas
// conferências; as partes caem em abas e partes do CI diferentes.
// As partes se equilibram pelo tempo medido (a linha da ficha na saída mostra
// o de cada conferência). O tempo depende do tema de partida: no clássico e no
// escuro, o fundo decorativo (`.cfundo`) desenhado sem GPU no CI deixa as
// conferências de muitos cliques de 2 a 3 vezes mais lentas que no legível
// (tarefa 061: a parte 4 ia de 22 s no legível a 49 s no clássico, em release).
// Por isso o modal do traço (de 17 a 24 s fora do legível) saiu da parte 4, e
// as Artes saíram da parte 1, que leva também as conferências de toda página e
// chegou a 78 s, perto do aviso: as duas formam a quinta parte. A parte 2
// chegou a 73,8 s em 10 repetições por build (depuração, quatro abas na
// ficha); a marca do cabeçalho e as marcas da ficha cheia (até 5 s) passaram
// para a parte 3, que não passou de 32,5 s.
// O símbolo da Centelha, que confere a passagem quadro a quadro, é a sexta.
// O `checkSheet` chama o `sheetHideOnThisPage` antes de todas elas (ver a
// função); o "Nesta página" é conferido antes dele, na parte 2.
const SHEET_PARTS = [
  [checkSheetDots, checkSheetSkills, checkSheetTechniques],
  [checkSheetBackgrounds, checkSheetArsenal, checkSheetLayoutShift, checkSheetLayoutShiftMid, checkSheetLayoutShiftPhone],
  [checkSheetIslands, checkSheetArmor, checkSheetStrength, checkSheetEvil, checkSheetLinkReset, checkSheetDerived, checkSheetTheadRef, checkSheetFullRefs],
  [checkSheetPhoto, checkSheetRefs, checkSheetFrame],
  [checkSheetArts, checkSheetTraitModal, checkSheetModalNoScroll, checkSheetArsenalFocus],
  [checkSheetSymbol],
];
// As marcas do glossário na ficha vazia (fatia 11, parte 1): a lista do site
// atual, tirada do `dist-real` com a ficha sem `localStorage`, na ordem do
// DOM, como `id|texto` e, nas que a ilha escreve, `|raiz`. O gerador gasta
// os ids na raiz de cada trecho da ilha (`IslandText`), e a ilha embrulha o
// que está no `data-refs` da raiz.
const SHEET_REFS = [
  "mana|Mana|fvitais", "virtude|Virtudes|xpBreak", "vontade|Vontade|xpBreak", "forca|Força|attrs",
  "destreza|Destreza|attrs", "vigor|Vigor|attrs", "influencia|Influência|attrs",
  "perspicacia|Perspicácia|attrs", "compostura|Compostura|attrs", "percepcao|Percepção|attrs",
  "inteligencia|Inteligência|attrs", "raciocinio|Raciocínio|attrs", "centelha|Centelha|power",
  "compaixao|Compaixão|power", "conviccao|Convicção|power", "temperanca|Temperança|power",
  "bravura|Bravura|power", "especialidade|especialidade", "armas|Armas|skills", "arremesso|Arremesso|skills",
  "atirador|Atirador|skills", "defesa|Bloqueio|skills", "briga|Briga|skills", "esquiva|Esquiva|skills",
  "atletismo|Atletismo|skills", "furtividade|Furtividade|skills", "integridade|Integridade|skills",
  "prestidigitacao|Prestidigitação|skills", "prontidao|Prontidão|skills", "resistencia|Resistência|skills",
  "empatia|Empatia|skills", "manha|Manha|skills", "oratoria|Oratória|skills", "persuasao|Persuasão|skills",
  "politica|Política|skills", "sociabilidade|Sociabilidade|skills", "burocracia|Burocracia|skills",
  "conhecimentos|Conhecimentos Gerais|skills", "investigacao|Investigação|skills",
  "ocultismo|Ocultismo|skills", "oficios-gerais|Ofícios Gerais|skills", "sobrevivencia|Sobrevivência|skills",
  "sec-acerto-arcano|Acerto Arcano|secondary", "sec-contacao-de-historias|Contação de Histórias|secondary",
  "sec-tocar-instrumento|Tocar Instrumento|secondary", "sec-abrir-mecanismos|Abrir Mecanismos|secondary",
  "sec-energia-espiritual|Energia Espiritual|secondary",
  "sec-interpretacao-de-sonhos|Interpretação de Sonhos|secondary",
  "sec-leitura-corporal|Leitura Corporal|secondary", "punho-de-ferro|Punho de Ferro", "ticks|Velocidade",
  "tecnica|Técnica", "margem|Margem", "soak|Absorção", "modos-de-dano|Impacto", "pele-de-pedra|Pele de Pedra",
  "quebra-muralhas|Quebra-Muralhas", "pool|pool", "dificuldade|Dificuldade", "penetracao|Penetração",
  "bloqueio|Bloqueio", "agarrao-do-urso|Agarrão do Urso", "firula|Firula", "porte|tamanho",
  "sangue-fervente|Sangue Fervente", "energia|Energia", "banda|banda", "defesa-social|Defesa Social",
  "caminho|caminho", "mao-veloz|Mão Veloz", "olho-de-aguia|Olho de Águia", "perfuracao|Nível de Perfuração",
  "danca-da-lamina|Dança da Lâmina", "valor-passivo|Percepção Passiva", "fio-da-navalha|Fio da Navalha",
  "margem-qa|Margem de Quase-Acerto", "coracao-incansavel|Coração Incansável", "sangue-imune|Sangue Imune",
  "carne-teimosa|Carne Teimosa", "cerne-vital|Cerne Vital", "voz-de-mel|Voz de Mel", "lenda-viva|Lenda Viva",
  "arte|arte", "defesa-mental|Defesa Mental", "serpente-das-palavras|Serpente das Palavras",
  "leitor-de-almas|Leitor de Almas", "olho-da-verdade|Olho da Verdade", "beleza-cativante|Beleza Cativante",
  "mascara-impassivel|Máscara Impassível", "porte-inabalavel|Porte Inabalável", "olho-agucado|Olho Aguçado",
  "vinculo-animal|Vínculo Animal", "mente-afiada|Mente Afiada", "reflexo-mental|Reflexo Mental",
  "iniciativa|Iniciativa", "leitura-fria|Leitura Fria", "mente-serena|Mente Serena", "forca|Força",
  "ticks|Velocidade|forca-arremesso",
];
const SHEET_REF_ROOTS = '#fvitais, #xpBreak, #attrs, #power, #skills, #secondary, #forca-arremesso';
// (a `404.html` é arquivo, não pasta com `index.html`). A ficha é a página que carrega o pacote dela
// (`centelha_ficha`): ter os catálogos da ficha (`ficha-regras`...) não basta, porque outra página pode trazê-los
// sem ser a ficha.
// `personagem/` tem o esqueleto da ficha, mas é a ficha salva: tem as entradas próprias (`p2-personagem.mjs`)
const isSheet = (rel) => {
  if (rel === PERSONAGEM_REL) return false;
  const html = readFileSync(rel.endsWith('.html') ? join(dist, rel) : join(dist, rel, 'index.html'), 'utf8');
  return html.includes('id="ficha-regras"') && html.includes('centelha_ficha');
};
// `SHEET_PART` (números de 1 ao total de `SHEET_PARTS`, separados por vírgula) roda só essas partes
// da ficha, e `SHEET_REPEAT=n` repete cada uma n vezes: para medir uma
// oscilação (o job "Repetir a ficha" do CI, por "Run workflow").
const sheetOnly = process.env.SHEET_PART ? process.env.SHEET_PART.split(',').map((n) => Number(n) - 1) : SHEET_PARTS.map((_, i) => i);
if (sheetOnly.some((p) => !SHEET_PARTS[p])) {
  console.error(`SHEET_PART inválido: ${process.env.SHEET_PART} (use de 1 a ${SHEET_PARTS.length})`);
  process.exit(2);
}
const sheetRepeat = Math.max(1, Number.parseInt(process.env.SHEET_REPEAT ?? '1', 10) || 1);
// `SHEET_CHECK` (nomes sem o `checkSheet`, como `Arsenal`, separados por vírgula)
// roda, nas partes escolhidas, só essas conferências da ficha: para medir uma
// oscilação numa conferência só (tarefa 061). A abertura da ficha roda sempre.
const sheetChecks = process.env.SHEET_CHECK ? process.env.SHEET_CHECK.split(',').map((s) => s.trim()) : null;
if (sheetChecks) {
  const known = SHEET_PARTS.flat().map((f) => f.name.replace('checkSheet', ''));
  const unknown = sheetChecks.filter((c) => !known.includes(c));
  if (unknown.length) {
    console.error(`SHEET_CHECK inválido: ${unknown.join(', ')} (as conferências são ${known.join(', ')})`);
    process.exit(2);
  }
}
const cpuRate = Math.max(1, Number(process.env.P2_CPU ?? '1') || 1);
// `PAGE_REPEAT=n` faz o mesmo com as outras páginas (com `PAGES`, para medir uma
// oscilação numa página só).
const pageRepeat = Math.max(1, Number.parseInt(process.env.PAGE_REPEAT ?? '1', 10) || 1);
// O bestiário tem mais cinco entradas (`viewer`, tarefas 054, 055, 058 e 063),
// cada uma com aba e limite próprios: o visor com o voltar ao topo, o cartão
// flutuante em duas metades das criaturas (`CARD_PARTS` em
// bestiary-viewer.mjs), as várias imagens de uma criatura no visor (pedido
// do autor de 16/12/2026: a arte abre direto o visor; o carrossel e as
// quatro entradas dele saíram), e os filtros (o roteiro de
// bestiary-filters.mjs; separados na tarefa 063: com eles, a entrada da
// página levava de 75 a 78 s em release no CI, 45 s só dos filtros). Numa
// entrada só com a página, o CI em depuração levava 108 s.
const entries = allPages.flatMap((rel) => (isSheet(rel) ? sheetOnly.flatMap((part) => Array.from({ length: sheetRepeat }, () => ({ rel, part }))) : Array.from({ length: pageRepeat }, () => (rel === 'bestiario/' ? [{ rel, part: null }, { rel, part: null, viewer: 'visor' }, { rel, part: null, viewer: 'cartão' }, { rel, part: null, viewer: 'cartão 2' }, { rel, part: null, viewer: 'imagens' }, { rel, part: null, viewer: 'filtros' }].filter((e) => !onlyEntry.has(rel) || onlyEntry.get(rel).includes(e.viewer ?? 'página')) : [{ rel, part: null }])).flat()));
// As páginas que pedem login trocam a entrada simples pelas dos cenários: com `PAGE_REPEAT`, saem todas as cópias da
// simples, e os cenários da mesa e do personagem se repetem o mesmo número de vezes (tarefa G010: medir uma
// oscilação num cenário só, como `PAGES='mesa/grupo/[com sessão]' PAGE_REPEAT=30`).
const dropPlain = (rel) => {
  for (let i = entries.length - 1; i >= 0; i--) if (entries[i].rel === rel && !entries[i].viewer) entries.splice(i, 1);
};
// Os outros cenários não se repetem: o servidor falso deles guarda estado por conta durante a prova inteira (a conta
// excluída no admin/ some da lista seguinte), e a segunda volta acharia o mundo mudado.
const repeated = (list) => list.flatMap((e) => Array.from({ length: pageRepeat }, () => e));
// A conta (tarefa 081, `p2-conta.mjs`): a barra do menu e a página `entrar/`, uma entrada por cenário, contra o
// servidor de contas falso. Com `PAGES`, entram as das páginas pedidas (e `entrar/[entrar retorno]` pede uma só).
entries.push(...ACCOUNT_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer))));
// `mesas/` (tarefa 068) pede login: sem sessão a entrada simples só iria para `entrar/`. Ela sai, e entram as quatro
// de `p2-mesas.mjs` (sem configuração, sem sessão, com sessão, e com sessão sem assinatura).
{
  dropPlain(MESAS_REL);
  entries.push(...MESAS_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer))));
}
// `conta/` e `admin/` (F2 e F11, tarefa 106) pedem login: saem as entradas simples e entram as de `p2-conta-admin.mjs`.
for (const rel of CONTA_ADMIN_RELS) {
  dropPlain(rel);
}
entries.push(...CONTA_ADMIN_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer))));
// As páginas da mesa (F5) também pedem login: saem as entradas simples e entram as de `p2-mesa.mjs`.
for (const rel of MESA_RELS) {
  dropPlain(rel);
}
entries.push(...repeated(MESA_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer)))));
// `mesa/combate/` (tarefa 135) pede login: a entrada simples sai, e entram as de `p2-mesa-combate.mjs` (os passos das
// fixtures da mesa pela tela do Mestre).
{
  dropPlain(COMBAT_REL);
  entries.push(...repeated(COMBAT_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer)))));
}
// `mesa/jogador/` (tarefa 145), o mesmo combate do lado do jogador: também pede login, e entram as de `p2-mesa-jogador.mjs`.
{
  dropPlain(PLAYER_REL);
  entries.push(...repeated(PLAYER_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer)))));
}
// O "Adicionar à Mesa" do bestiário (tarefa 108, `p2-bestiario-mesa.mjs`): uma entrada por cenário, contra o servidor
// de contas falso. Com `PAGES`, `bestiario/[mesa: com mesas]` roda só a dela.
entries.push(...BESTIARY_TABLE_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer))));
// `personagem/` (tarefa 071) também pede login: a entrada simples sai, e entram as de `p2-personagem.mjs`.
{
  dropPlain(PERSONAGEM_REL);
  entries.push(...repeated(PERSONAGEM_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer)))));
}
// `configuracoes/` (tarefa 105): a tela muda o texto ao montar (as saídas e a linha da conta); a entrada simples sai, e
// entram as de `p2-preferencias.mjs` (a página sem o Supabase, sem conta e com conta, e um capítulo com a config, sem e com conta).
{
  dropPlain(PREFS_REL);
  entries.push(...PREFS_ENTRIES.filter((e) => allPages.includes(e.rel) && (!onlyEntry.has(e.rel) || onlyEntry.get(e.rel).includes(e.viewer))));
}
// `HYDRATION_ALONE` (caminhos separados por vírgula) põe essas páginas sozinhas
// na última parte, e as outras se dividem entre as demais: o CI dá ao
// bestiário uma parte própria (tarefa 053: o roteiro dos filtros o levou a uns
// 73 s em depuração, e ele somava com a ficha e o resto da fila).
// `HYDRATION_ALONE_PARTS=k` (padrão 1) dá a elas as k últimas partes, uma
// entrada por parte em rodízio: o bestiário tem três entradas (a página, o
// visor e o cartão, tarefa 054), e juntas numa máquina de 2 núcleos, em
// depuração, passavam de 70 s cada.
// Os nomes são aparados (tarefa 069): "bestiario/, bestiario/editor/" vale o
// mesmo que sem o espaço. A divisão e as conferências dela ficam em
// `splitQueue`, no fim do arquivo, com o autoteste.
const alone = parseAlone(process.env.HYDRATION_ALONE);
const aloneParts = Math.max(1, Number.parseInt(process.env.HYDRATION_ALONE_PARTS ?? '1', 10) || 1);
if (alone.length && shard[1] > 1 && aloneParts >= shard[1]) {
  console.error(`HYDRATION_ALONE_PARTS=${aloneParts} não deixa parte para as outras páginas (HYDRATION_SHARD=${shard.join('/')})`);
  process.exit(2);
}
// Sem partes (o modo economia roda a prova inteira num job só) e com
// `HYDRATION_ALONE`, as entradas dessas páginas ficam para o fim e rodam uma
// de cada vez, em 1 aba, como cada uma roda na sua parte da Prova 2; as
// outras vêm antes, nas abas de sempre (tarefa 068: as entradas do bestiário
// juntas em 4 abas encostavam nos 120 s). A lista é a mesma da Prova 2.
const { pages, shared, solo, errors: splitErrors } = splitQueue({ entries, alone, aloneParts, shard, filtered: pageItems !== null, known: listPages(dist) });
if (splitErrors.length) {
  for (const m of splitErrors) console.error(`FALHA na divisão da prova: ${m}`);
  process.exit(2);
}
// A regra da marca de login (tarefa 070): cada página com
// `<meta name="centelha-exige-login">` tem as entradas `[sem sessão]` e
// `[com sessão]`, e nenhuma dessas fica numa página sem a marca.
{
  const loginErrors = checkMarked(markedPages(dist, listPages(dist)), entries, pageItems !== null);
  if (loginErrors.length) {
    for (const m of loginErrors) console.error(`FALHA nas páginas de login: ${m}`);
    process.exit(2);
  }
}
const THEMES = ['classico', 'escuro', 'legivel'];
// As medidas das tabelas que ordenam no tema legível (`checkSortArrow`, tarefa G020): da linha de base do Rust, medidas
// no `dist/` do main, e não do site atual (as do clássico e do escuro, sim, vêm do atual e do `pagina-texto.json`).
const SORT_LEGIBLE = { header: 63.6, wrap: 1166 };
// O tema de partida de cada página: pelo lugar dela na lista completa da
// prova (todas as páginas de `dist`, a ficha contada por parte), rodando os
// três temas. Cada tema cobre sempre o mesmo terço, e uma página repetida
// (`PAGES`, `PAGE_REPEAT`, `SHEET_PART`) começa no mesmo tema da rodada
// normal. Uma página fora da lista cai num tema pelo nome: é o caso de `grid/` (tarefa G003) e de `grid/fita/`
// (tarefa G006), as versões de teste
// fora do menu, que fica fora da rodada para não deslocar o tema de partida das páginas depois dela (as alturas
// conferidas em regras/combate/ e regras/armas-e-armaduras/ dependem do tema).
const fullOrder = listPages(dist).filter((rel) => !rel.startsWith('grid/')).flatMap((rel) => (isSheet(rel) ? SHEET_PARTS.map((_, part) => `${rel}|${part}`) : [`${rel}|null`]));
function startTheme(rel, part) {
  const i = fullOrder.indexOf(`${rel}|${part}`);
  return THEMES[(i >= 0 ? i : [...rel].reduce((h, c) => h + c.charCodeAt(0), 0)) % THEMES.length];
}
// O texto inteiro do conteúdo, visível ou não.
const CONTENT = "document.querySelector('main').textContent";
// O texto visível da página, com o rótulo da barra da conta (`BAR_SELECTOR`,
// tarefa 070) trocado por uma marca fixa: com sessão ele muda depois da
// hidratação ("Entrar" vira "Sair · nome"), de propósito. A barra se confere
// à parte (`BAR_READ`). A troca dura só a leitura.
const BODY_TEXT = `(() => {
  const l = document.querySelector('${BAR_SELECTOR} .auth-label');
  if (!l) return document.body.innerText;
  const kids = [...l.childNodes];
  l.replaceChildren('[conta]');
  try { return document.body.innerText; } finally { l.replaceChildren(...kids); }
})()`;
// A regra de ordenação do site atual (src/pages/regras/[slug].astro), como
// oráculo: a ordem esperada sai desta cópia, e não do código em Rust.
const ORACLE = `(table, col, dir) => {
  const FRAC = { '½': 0.5, '¼': 0.25, '¾': 0.75, '⅓': 1 / 3, '⅔': 2 / 3 };
  const CUR = { pc: 1, pp: 10, po: 100, pl: 1000 };
  const numOf = (raw) => {
    const s = raw.replace(/[−–]/g, '-').trim();
    const cm = s.match(/(-?)\\s*([½¼¾⅓⅔]|\\d{1,3}(?:\\.\\d{3})+(?:,\\d+)?|\\d+(?:[.,]\\d+)?)\\s*(pc|pp|po|pl)\\b/i);
    if (cm) {
      const base = FRAC[cm[2]] ?? parseFloat((/^\\d{1,3}(?:\\.\\d{3})+/.test(cm[2]) ? cm[2].replace(/\\./g, '') : cm[2]).replace(',', '.'));
      return (cm[1] === '-' ? -1 : 1) * base * CUR[cm[3].toLowerCase()];
    }
    if (FRAC[s] != null) return FRAC[s];
    const m = s.match(/-?\\d+(?:[.,]\\d+)?/);
    return m ? parseFloat(m[0].replace(',', '.')) : null;
  };
  const rows = Array.from(table.tBodies[0].rows);
  const val = (r) => (r.cells[col]?.textContent || '').trim();
  const vazio = (s) => s === '' || s === '\u2014' || s === '\u2013';
  const numerico = rows.every((r) => { const v = val(r); return vazio(v) || numOf(v) !== null; });
  rows.sort((a, b) => {
    const A = val(a), B = val(b);
    let c;
    if (numerico) c = (vazio(A) ? -Infinity : numOf(A)) - (vazio(B) ? -Infinity : numOf(B));
    else c = A.localeCompare(B, 'pt', { numeric: true, sensitivity: 'base' });
    return dir === 'asc' ? c : -c;
  });
  return rows.map((r) => r.textContent);
}`;
// As duas leituras do texto usam a mesma tela (a de desktop, com a barra
// lateral à vista); a gaveta do celular é conferida à parte.
// O corpo do capítulo usa `content-visibility: auto` (o navegador só faz o
// layout do que está na tela), e o `innerText` deixa de fora o que não teve
// layout. Antes de cada leitura, esta folha desliga o layout preguiçoso, e a
// comparação fica a mesma.
// O que a ilha das abas dos Efeitos esconde ou abre depois de montar: desfeito
// para comparar o texto com o de antes das ilhas, e refeito depois.
// O limite da diferença média por canal (0 a 255) entre a ilustração no cartão e a original, as duas a 48 px. A imagem
// inteira dá 2; com 2% cortados de um lado, mais de 8 (medido com e sem placa de vídeo).
const GRID_CARD_DIFF = 5;

const UNDO_ISLAND_VIEW = `(() => {
  const saved = [];
  document.querySelectorAll('.ef-grupo, .ef-grupo-tit, .ef-grupo-sub').forEach((e) => { saved.push([e, 'hidden', e.hidden]); e.hidden = false; });
  document.querySelectorAll('details.ef-bloco, details.tec-grupo').forEach((d) => { saved.push([d, 'open', d.open]); d.open = false; });
  // O rolador escreve a linha do pool ao ligar: volta ao que o gerador escreveu.
  document.querySelectorAll('[data-rd="pool"]').forEach((e) => { saved.push([e, 'textContent', e.textContent]); e.textContent = ''; });
  // O contador do bestiário (fatia 6): o gerador o deixa vazio, como a fonte.
  document.querySelectorAll('.bf-count').forEach((e) => { saved.push([e, 'textContent', e.textContent]); e.textContent = ''; });
  // A ficha escreve a barra de XP, o seletor e a linha da Raça, as bolinhas
  // e os Derivados a partir da ficha guardada: volta ao que o gerador
  // escreveu.
  for (const [sel, text] of [['#xpSpent', '0'], ['#xpRem', '1500'], ['#xpBreak', ''], ['#raca-info', ''], ['#raca-sel', ''], ['#attrs', ''], ['#power', ''], ['#skills', ''], ['#secondary', ''], ['#artes', ''], ['#efeitos-esp', ''], ['#antecedentes', ''], ['#eq-arsenal', ''], ['#eq-arsenal-add', ''], ['#eq-armaduras', ''], ['#eq-armaduras-add', ''], ['#eq-absorcao', ''], ['div.panel#combate', ''], ['#eq-bolsas', ''], ['#corpo-massa-nota', ''], ['#forca-arremesso', ''], ['#fvitais', ''], ['#fx-xp', ''], ['#derived', ''], ['#cortejo', ''], ['#queda-corpo', ''], ['#oficio-corpo', ''], ['#deriv-toggle', 'Expandir'], ['#ed-titulo', 'Editar criatura'], ['#ed-der', ''], ['#ed-validacao', ''], ['#ed-problemas', ''], ['#ed-status', ''], ['#grid-qualidade', ''], ['#grid-passo', ''], ['#grid-fita-grade', ''], ['#grid-fita-peca', ''], ['#grid-fita-ordem', '']]) {
    const e = document.querySelector(sel);
    if (e) { saved.push([e, 'innerHTML', e.innerHTML]); e.innerHTML = text; }
  }
  window.__islandView = saved;
  return saved.length;
})()`;
const REDO_ISLAND_VIEW = `(() => { for (const [e, k, v] of window.__islandView ?? []) e[k] = v; return true; })()`;

const ALL_VISIBLE = `(() => {
  if (!document.getElementById('test-all-visible')) {
    const s = document.createElement('style');
    s.id = 'test-all-visible';
    s.textContent = '* { content-visibility: visible !important; }';
    document.head.appendChild(s);
  }
  return true;
})()`;
// As fichas adiadas do bestiário postas na página, na ordem, como a ilha da
// montagem faz (para a leitura sem JavaScript).
const EXPAND_DEFERRED = `(() => { for (const t of document.querySelectorAll('template.besta-adiada')) t.replaceWith(t.content); return true; })()`;
// A soma do layout-shift do documento (ver `openWithIslands`).
const BESTIARY_SHIFT_PROBE = "window.__p2cls = { total: 0, last: 0, list: [] }; try { new PerformanceObserver((l) => { for (const e of l.getEntries()) { const s = window.__p2cls; s.total += e.value; s.last = performance.now(); if (e.value > 0.01) s.list.push(e.value.toFixed(3) + ' ' + (e.sources || []).slice(0, 2).map((x) => { const n = x.node && x.node.nodeType === 1 ? x.node : x.node?.parentElement; return n ? n.tagName.toLowerCase() + (n.id ? '#' + n.id : '') + ' ' + Math.round(x.previousRect.y) + '>' + Math.round(x.currentRect.y) : '?'; }).join(', ')); } }).observe({ type: 'layout-shift', buffered: true }); } catch {}";
// O fim da montagem do bestiário (ver `waitBestiaryMounted`).
const BESTIARY_MOUNTED = "document.documentElement?.hasAttribute('data-bestiario-montado')";
// A lista do bestiário (ver `checkBestiaryMount`).
const BESTIARY_LIST = "(() => { const l = document.querySelector('.besta-list'); return l ? { ids: [...l.querySelectorAll(':scope > article.besta')].map((a) => a.id), left: document.querySelectorAll('template.besta-adiada').length, cv: l.classList.contains('sem-cv') } : null; })()";
// As ilhas que a página pede e as que o pacote dela tem (ver `checkSheetIslands`).
const ISLANDS_IN_PACKAGE = `(async () => {
  const loader = [...document.scripts].find((s) => s.textContent.includes('Could not find WASM function'));
  const args = loader && loader.textContent.match(/[(]"([^"]*)", "([^"]*)", "([^"]*)"/);
  if (!args) return null;
  const mod = await import(args[1] + '/' + args[2] + '/' + args[3] + '.js');
  const asked = [...new Set([...document.querySelectorAll('leptos-island[data-component]')].map((e) => e.dataset.component))];
  const islands = Object.keys(mod).filter((k) => /_[0-9]+$/.test(k) && typeof mod[k] === 'function').map((k) => k.replace(/_[0-9]+$/, ''));
  return { pkg: args[3], asked: asked.length, missing: asked.filter((id) => typeof mod[id] !== 'function'), islands };
})()`;
// As exceções dos filtros do bestiário (ver `checkBestiaryFilters`).
const BESTIARY_SAME_NAME = [['crocodilo-do-nilo', 'crocodilo-do-nilo-femea'], ['leao-das-cavernas', 'leao-das-cavernas-tardio'], ['lula-de-humboldt', 'lula-de-humboldt-grande'], ['urso-pardo', 'urso-pardo-litoral']];
const BESTIARY_FILTER_EXCEPTIONS = { 'terreno: qualquer; pântano e imundície': 'R35' };
const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };
const PHONE = { width: 375, height: 812, deviceScaleFactor: 1, mobile: true };

// Quantas abas ao mesmo tempo (`HYDRATION_TABS`). Cada aba tem o seu contexto
// de navegador (armazenamento próprio) e pega a próxima página da fila; dentro
// de uma aba as páginas seguem em ordem, como na prova em série. Sem o número
// (ou vazio, a caixa abas do Repetir): 1 quando a fila é uma entrada só, por
// mais repetida que seja, como a entrada roda na Prova 2; 4 com mais de uma
// (a ficha inteira são cinco, o bestiário inteiro são nove). A regra fica só
// aqui (tarefa 067): 4 abas da mesma entrada é prova mais dura que o CI.
// As entradas sozinhas do fim (`solo`) não contam: rodam sempre em 1 aba.
const distinctEntries = new Set(shared.map((e) => `${e.rel}|${e.part}|${e.viewer ?? ''}`)).size;
const TABS = Math.max(1, Number.parseInt(process.env.HYDRATION_TABS || (distinctEntries === 1 ? '1' : '4'), 10) || 1);
// Uma página que trava não segura as outras: passou disto, falha com o motivo.
const PAGE_TIMEOUT_MS = Number.parseInt(process.env.HYDRATION_PAGE_TIMEOUT_MS ?? '120000', 10);
// Uma página (ou parte da ficha) que passa disto ainda passa, mas sai com um
// aviso (`HYDRATION_SLOW_MS`, padrão 80 s, dois terços do limite): no CI, uma
// anotação `::warning::` do GitHub; fora dele, a mesma mensagem no console.
const SLOW_MS = Number.parseInt(process.env.HYDRATION_SLOW_MS ?? '80000', 10);
// O aviso do permalink do bestiário (tarefa 063): o card chegou mais de 3 s
// depois da montagem. `HYDRATION_PERMALINK_SLOW_MS` muda o número (o teste do aviso).
const PERMALINK_SLOW_MS = Number.parseInt(process.env.HYDRATION_PERMALINK_SLOW_MS ?? '3000', 10);
const IN_CI = process.env.GITHUB_ACTIONS === 'true';

// O servidor de contas falso (tarefa 070): toda página sai com os `<meta>` da
// configuração apontando para ele (como a prévia terá, sem tocar no Supabase
// de verdade), e cada aba tem a guarda de rede (`newTab`). A chave da sessão
// no navegador é a do endereço dele (`sb-127-auth-token`). Quem faz uma
// entrada com sessão registra o token (`fakeAuth.register`) e põe em
// `ctx.session` `{ scenario, kind }` antes de abrir a aba.
const fakeAuth = await startFakeAuth();
const SESSION_KEY = storageKeyFor(fakeAuth.url);
const server = await serve(dist, base, { transformHtml: fakeMetaTransform(fakeAuth.url, FAKE_ANON) });
// O mesmo site com o pacote de prova do combate no lugar do publicado (`dist-prova/`, ao lado do `dist/`): só as entradas
// que abrem um combate de teste o usam. O HTML é o publicado.
const proofDir = `${dist}-prova`;
const proofServer = await serve(dist, base, { transformHtml: fakeMetaTransform(fakeAuth.url, FAKE_ANON), swap: { dir: proofDir, only: isProofFile } });
// Abas em segundo plano não podem ter o relógio nem o desenho freados.
const BROWSER_ARGS = [
  '--disable-background-timer-throttling',
  '--disable-backgrounding-occluded-windows',
  '--disable-renderer-backgrounding',
  // Nenhum nome de fora resolve (tarefa 070): um pedido para fora falha antes
  // de sair da máquina; a guarda de cada aba (`newTab`) acusa.
  HOST_RESOLVER_RULES,
];
const browser = await launch(undefined, BROWSER_ARGS);
// O Grid local desenha em WebGL2 (tarefa G003): sem placa de vídeo (o CI), o Chrome só cria o contexto com o
// SwiftShader liberado (a queda automática para ele saiu no Chrome 137). Para não mudar o navegador em que as
// outras páginas rodam, a página grid/ roda num navegador à parte, aberto só se ela estiver na fila. A página
// mesa/combate/ (tarefa 135) desenha com o mesmo código e roda no mesmo navegador.
let webglBrowser = null;
const browserFor = (rel) => (rel === 'grid/' || rel === COMBAT_REL || rel === PLAYER_REL ? (webglBrowser ??= launch(undefined, ['--enable-unsafe-swiftshader', ...BROWSER_ARGS])) : Promise.resolve(browser));

// A ligação da sessão falsa, conferida antes de qualquer página (tarefa 070):
// uma aba aberta pelo `newTab` acusa um pedido para fora (a guarda está
// ligada) e recebe o `<meta>` do endereço apontando para o servidor falso (a
// troca do HTML está ligada). Se faltar uma das duas, a prova não vale.
{
  const { browserContextId } = await browser.send('Target.createBrowserContext');
  const probe = { opened: [], problems: [], messages: [], offs: [], times: [] };
  const wiring = [];
  try {
    const p = await newTab(browserContextId, probe);
    await p.send('Page.enable');
    await p.goto(`${server.origin}${base}`);
    const meta = await p.eval(`document.querySelector('meta[name="${META_URL}"]')?.content ?? null`);
    if (meta !== fakeAuth.url) wiring.push(`o <meta name="${META_URL}"> da página é ${JSON.stringify(meta)}, e não o servidor falso ${fakeAuth.url} (a troca do HTML no serve não está ligada)`);
    await p.eval("fetch('https://p2-guarda.invalid/').catch(() => 0), true");
    const end = Date.now() + 3000;
    while (Date.now() < end && !probe.problems.some((m) => m.includes('p2-guarda.invalid'))) await new Promise((ok) => setTimeout(ok, 25));
    if (!probe.problems.some((m) => m.includes('p2-guarda.invalid'))) wiring.push('um fetch para https://p2-guarda.invalid/ não foi acusado (a guarda de rede do newTab não está ligada)');
    // A regra do resolvedor está ativa: "localhost" só chega ao servidor falso
    // sem ela (funciona sem internet).
    const via = await p.eval(`fetch('http://localhost:${new URL(fakeAuth.url).port}/', { mode: 'no-cors' }).then(() => 'chegou', () => 'bloqueado')`);
    if (via !== 'bloqueado') wiring.push('"localhost" resolveu: a regra --host-resolver-rules não está nos argumentos do navegador');
  } catch (e) {
    wiring.push(`a conferência não rodou: ${e.message}`);
  } finally {
    await browser.disposeContext(browserContextId);
  }
  if (wiring.length) {
    for (const m of wiring) console.error(`FALHA na ligação da sessão falsa: ${m}`);
    await browser.close();
    await server.close();
    await proofServer.close();
    await fakeAuth.close();
    process.exit(2);
  }
  console.log('ligação da sessão falsa: a guarda acusa o pedido para fora, o <meta> aponta para o servidor falso e localhost não resolve');
}
let failures = 0;
// Quantas páginas tiveram termo do glossário marcado (a prova falha se
// nenhuma tiver: a conferência do cartão não pode passar calada).
let pagesWithTerms = 0;
// Quantas páginas tinham um cabeçalho que ordena com marca do glossário (tarefa 115).
let markedHeaders = 0;
// Os capítulos sem nenhum termo do glossário no texto (na comparação com o
// auto-link do site atual, os outros 27 têm termo marcado).
const CHAPTERS_WITHOUT_TERMS = ['regras/custo-montarias-e-viagens/'];

const tabs = Math.min(TABS, shared.length) || 1;
console.log(`hidratação: ${pages.length} páginas de ${dist} (base ${base}), navegador ${browser.executable}, ${tabs} abas`
  + `${shard[1] > 1 ? `, parte ${shard[0]} de ${shard[1]} (de ${entries.length} páginas)` : ''}`
  + `${solo.length ? ` (as ${solo.length} últimas sozinhas, em 1 aba: ${alone.join(', ')})` : ''}`);

// As linhas saem na ordem das páginas, como na prova em série: cada resultado
// espera os de antes dele.
const results = new Array(pages.length);
let printed = 0;
const flush = () => {
  while (printed < pages.length && results[printed]) {
    const r = results[printed++];
    if (r.problems.length) {
      failures++;
      console.log(`FALHA ${base}${r.rel}\n  ${r.problems.join('\n  ')}`);
    } else {
      console.log(`ok    ${base}${r.rel} (${r.summary})`);
    }
    if (r.ms > SLOW_MS) {
      const hint = r.part === null ? '' : '; abra mais uma lista em SHEET_PARTS (tools/site/hydration.mjs) e passe conferências para ela';
      const msg = `${base}${r.rel} levou ${(r.ms / 1000).toFixed(1)} s, acima do aviso de ${(SLOW_MS / 1000).toFixed(0)} s (o limite é ${(PAGE_TIMEOUT_MS / 1000).toFixed(0)} s)${hint}`;
      console.log(IN_CI ? `::warning title=Prova 2: página lenta::${msg}` : `AVISO ${msg}`);
    }
    for (const w of r.warnings ?? []) console.log(IN_CI ? `::warning title=Prova 2: ${w.title}::${base}${r.rel}: ${w.msg}` : `AVISO ${base}${r.rel}: ${w.msg}`);
  }
};

let next = 0;
// O custo direto do contexto novo por página (tarefa 061): o tempo de criar e
// descartar, somado em todas as abas.
let contextMs = 0;
const runStarted = Date.now();
// Uma aba pega a próxima página da fila até `limit`: primeiro as `shared` nas
// abas todas, depois as `solo` numa aba só.
const worker = async (limit) => {
  while (next < limit) {
    const i = next++;
    // Cada página num contexto novo do navegador: armazenamento limpo
    // (localStorage, sessionStorage, cookies), e não o que a página anterior
    // da mesma aba deixou (o tema trocado no passo 4, por exemplo). O
    // servidor manda `no-store`, então não há cache a perder.
    const owner = await browserFor(pages[i].rel);
    let mark = Date.now();
    const { browserContextId } = await owner.send('Target.createBrowserContext');
    contextMs += Date.now() - mark;
    try {
      results[i] = await runPage(browserContextId, pages[i], owner);
    } finally {
      mark = Date.now();
      await owner.disposeContext(browserContextId);
      contextMs += Date.now() - mark;
    }
    flush();
  }
};
await Promise.all(Array.from({ length: tabs }, () => worker(shared.length)));
const sharedMs = Date.now() - runStarted;
await worker(pages.length);
if (solo.length) console.log(`(as ${shared.length} primeiras em ${(sharedMs / 1000).toFixed(1)} s com ${tabs} abas; as ${solo.length} sozinhas em ${((Date.now() - runStarted - sharedMs) / 1000).toFixed(1)} s)`);
flush();

if (pages.some((e) => e.rel === 'regras/combate/') && markedHeaders === 0) {
  failures++;
  console.log('FALHA nenhum cabeçalho que ordena com marca do glossário (regras/combate/ tem)');
}

if (pages.some((e) => e.rel.startsWith('regras/')) && pagesWithTerms === 0) {
  failures++;
  console.log('FALHA nenhuma página com termo do glossário marcado (o cartão não foi conferido)');
}

// Um pedido que o servidor de contas falso não conhece (ou sem a chave de
// mentira) reprova a prova, mesmo que nenhuma página tenha acusado.
if (fakeAuth.unexpected.length) {
  failures++;
  console.log(`FALHA servidor de contas falso\n  ${[...new Set(fakeAuth.unexpected)].join('\n  ')}`);
}

await browser.close();
if (webglBrowser) await (await webglBrowser).close();
await server.close();
await proofServer.close();
await fakeAuth.close();
console.log(`(${((Date.now() - runStarted) / 1000).toFixed(1)} s com ${tabs} abas; criar e descartar os ${pages.length} contextos somou ${(contextMs / 1000).toFixed(2)} s, ${(contextMs / Math.max(1, pages.length)).toFixed(0)} ms por página)`);
console.log(failures ? `${failures} de ${pages.length} páginas falharam` : `todas as ${pages.length} páginas passaram`);
process.exit(failures ? 1 : 0);

/**
 * Uma página, com as abas dela no contexto `contextId`. Qualquer erro (uma
 * conferência que lança, a página que passa do tempo) vira problema desta
 * página, e as abas dela fecham; as outras seguem.
 */
async function runPage(contextId, { rel, part, viewer }, owner = browser) {
  // As abas abertas, os problemas e as mensagens do console e as exceções da
  // página: as mensagens entram no fim mesmo se a prova parar no meio.
  // O tema de partida (`startTheme`): toda aba da página começa nele, até o
  // passo 4 trocar.
  const ctx = { opened: [], problems: [], messages: [], offs: [], times: [], theme: startTheme(rel, part), themeChecked: false, viewer, browser: owner };
  const label = viewer ? `${rel} [${viewer === 'visor' ? 'visor e topo' : viewer}]` : part === null ? rel : `${rel} [ficha, parte ${part + 1} de ${SHEET_PARTS.length}]`;
  let summary = '';
  let timer;
  const pageStarted = Date.now();
  const timeout = new Promise((_, fail) => {
    timer = setTimeout(() => fail(new Error(`a página passou de ${PAGE_TIMEOUT_MS} ms`)), PAGE_TIMEOUT_MS);
  });
  try {
    const run = viewer ? (isAccountViewer(viewer) ? checkAccountPart({ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isCombatEntry(rel, viewer) ? checkCombatPart({ server, proofServer, proofDir, base, fakeAuth, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isPlayerEntry(rel, viewer) ? checkPlayerPart({ server, proofServer, proofDir, base, fakeAuth, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isContaAdminEntry(rel, viewer) ? checkContaAdminPart({ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isMesasEntry(rel, viewer) ? checkMesasPart({ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isPrefsEntry(rel, viewer) ? checkPrefsPart({ server, base, fakeAuth, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isPersonagemEntry(rel, viewer) ? checkPersonagemPart({ server, base, fakeAuth, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isMesaEntry(rel, viewer) ? checkMesaPart({ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }, rel, ctx, viewer) : isBestiaryTableEntry(rel, viewer) ? checkBestiaryTablePart({ server, base, fakeAuth, openWithIslands, newTab, contextId }, rel, ctx, viewer) : checkBestiaryViewerPart(contextId, rel, ctx, viewer)) : part ? checkSheetPart(contextId, rel, ctx, part) : checkPage(contextId, rel, ctx, part ?? 0);
    summary = await Promise.race([run, timeout]);
    // A reabertura do tema conta no limite da página, e o tempo dela sai à
    // parte na linha da página (`reabrir N ms`, tarefa 063).
    if (ctx.reopen) {
      const reopenStarted = Date.now();
      await Promise.race([reopenTheme(contextId, ctx), timeout]);
      ctx.reopenMs = Date.now() - reopenStarted;
    }
  } catch (e) {
    ctx.problems.push(`a prova parou nesta página: ${e.message}`);
    // onde cada aba estava, antes de elas fecharem
    ctx.opened.forEach((p, i) => { const step = lastStep(p); if (step) ctx.problems.push(`o último passo da aba ${i + 1}: ${step}`); });
  } finally {
    clearTimeout(timer);
    for (const off of ctx.offs) off();
    for (const p of ctx.opened) await p.close().catch(() => {});
  }
  // 5. Console limpo.
  const problems = [...ctx.problems, ...ctx.messages];
  // Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
  if (problems.length) for (const p of ctx.opened) for (const n of clickNotes.get(p) ?? []) problems.push(`(diagnóstico) ${n}`);
  // O tempo da página e, na ficha, o de cada conferência (em segundos).
  const took = `em ${((Date.now() - pageStarted) / 1000).toFixed(1)} s`
    + (ctx.reopenMs !== undefined ? `, reabrir ${ctx.reopenMs} ms` : '')
    + (() => {
      const w = ctx.opened.reduce((a, p) => ({ ms: a.ms + (p.waits?.ms ?? 0), expired: a.expired + (p.waits?.expired ?? 0) }), { ms: 0, expired: 0 });
      return w.ms ? `, esperas ${w.ms} ms (${w.expired} no limite)` : '';
    })()
    + (ctx.times.length ? `; ${ctx.times.join(', ')}` : '');
  const start = `tema de partida ${ctx.theme}`;
  return { rel: label, part, ms: Date.now() - pageStarted, problems, warnings: ctx.warnings ?? [], summary: summary ? `${summary}, ${took}, ${start}` : `${took}, ${start}` };
}

/**
 * O tema escolhido no passo 4 volta quando a página abre de novo (gravar e
 * ler, tarefa 061): uma aba nova do mesmo contexto abre o endereço, e o
 * script do <head> escreve o `data-theme` do `localStorage`.
 */
async function reopenTheme(contextId, ctx) {
  const { theme, url } = ctx.reopen;
  const again = await newTab(contextId, ctx);
  await again.send('Page.enable');
  await again.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await again.goto(`${server.origin}${url}`);
  if ((await until(again, `document.documentElement?.dataset.theme === ${JSON.stringify(theme)}`, 10000)) === null) {
    const seen = await again.eval('document.documentElement.dataset.theme ?? null').catch(() => null);
    ctx.problems.push(late(`a página aberta de novo não voltou no tema ${theme} escolhido (veio ${seen})`, 10000));
  }
}

/** Uma aba nova no contexto, fechada no fim da página. */
async function newTab(contextId, ctx) {
  const p = await (ctx.browser ?? browser).newPage({ browserContextId: contextId, newWindow: true });
  trackSteps(p);
  ctx.opened.push(p);
  // `P2_CPU=n` desacelera a CPU de cada aba n vezes (o job de repetir, para
  // pôr à prova uma corrida que só aparece com a máquina ocupada; tarefa 065).
  if (cpuRate > 1) await p.send('Emulation.setCPUThrottlingRate', { rate: cpuRate });
  // A aba se comporta como a da frente (foco, eventos de foco e teclado),
  // mesmo com outras abertas ao mesmo tempo.
  await p.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  // O tema de partida, gravado antes do primeiro script da página e só se o
  // contexto (novo a cada página) ainda não tiver tema: a troca do passo 4
  // continua valendo nas abas e recargas seguintes.
  if (ctx.theme) await p.send('Page.addScriptToEvaluateOnNewDocument', { source: `try { if (localStorage.getItem('tema') === null) localStorage.setItem('tema', '${ctx.theme}'); } catch {}` });
  // Nenhum pedido sai da máquina (tarefa 070): um host que não seja
  // 127.0.0.1 vira problema da página.
  await guardNetwork(p, (m) => { if (!ctx.problems.includes(m)) ctx.problems.push(m); });
  // A sessão falsa da entrada, se houver, gravada uma vez por contexto.
  if (ctx.session) await p.send('Page.addScriptToEvaluateOnNewDocument', { source: sessionScript({ key: SESSION_KEY, ...ctx.session }) });
  return p;
}

/**
 * Abre `url` com o JavaScript ligado, guardando as mensagens do console e as
 * exceções em `ctx.messages`, e espera as ilhas hidratarem. Devolve a aba e
 * o tempo da hidratação.
 */
async function openWithIslands(contextId, ctx, url, tab = null) {
  const { messages } = ctx;
  // `tab`: uma aba já aberta (a de fundo da tarefa 065); sem ela, uma nova
  const page = tab ?? (await newTab(contextId, ctx));
  const on = (method, fn) => ctx.offs.push(page.on(method, fn));
  on('Runtime.consoleAPICalled', (p) => {
    if (['error', 'warning', 'assert'].includes(p.type)) {
      messages.push(`console.${p.type}: ${p.args.map((a) => a.value ?? a.description ?? '').join(' ')}`);
    }
  });
  on('Runtime.exceptionThrown', (p) => {
    const d = p.exceptionDetails;
    messages.push(`exceção: ${d.exception?.description ?? d.text}`);
  });
  on('Log.entryAdded', (p) => {
    // O campo numérico do ajuste com o texto malicioso que a própria
    // conferência planta (checkSheetEvil): o navegador avisa que não lê o
    // valor, e é isso mesmo.
    if (p.entry.text.includes('cannot be parsed') && p.entry.text.includes('window.__pwn')) return;
    // O id desconhecido que a conferência do editor do bestiário pede de
    // propósito: o 404 é a resposta certa.
    if (p.entry.url?.endsWith('/dados/criatura/nao-existe.json')) return;
    // As recusas que as entradas da conta provocam de propósito (o limite de e-mails, a renovação recusada, o
    // código errado):
    // o navegador as anota como erro de carga.
    if (isAccountViewer(ctx.viewer) && p.entry.url?.startsWith(fakeAuth.url) && /status of (400|403|429)/.test(p.entry.text)) return;
    // A senha fraca e o e-mail que já tem conta que a entrada de criar conta manda de propósito (tarefa 134).
    if (ctx.viewer === 'entrar criar conta' && p.entry.url?.startsWith(`${fakeAuth.url}/auth/v1/signup`) && /status of 422/.test(p.entry.text)) return;
    // O código de convite recusado que a entrada de `mesas/` com sessão manda de propósito (tarefa 068).
    if (ctx.viewer === 'com sessão' && p.entry.url?.startsWith(`${fakeAuth.url}/rest/v1/rpc/entrar_na_mesa`) && /status of 400/.test(p.entry.text)) return;
    // A ficha que a entrada de `mesas/` com sessão faz falhar de propósito em 'Ver ficha resumida' (tarefa 072), e o
    // pacote do card que ela bloqueia numa aba à parte.
    if (ctx.viewer === 'com sessão' && p.entry.url?.startsWith(`${fakeAuth.url}/rest/v1/personagens?select=ficha&id=eq.p2-ficha-2`) && /status of 500/.test(p.entry.text)) return;
    if (ctx.viewer === 'com sessão' && p.entry.url?.includes('/pkg/centelha_ficha_card') && /ERR_BLOCKED_BY_CLIENT/.test(p.entry.text)) return;
    // O código de ficha recusado que a entrada do Grupo com sessão manda de propósito (F6).
    if (ctx.viewer === 'com sessão' && p.entry.url?.startsWith(`${fakeAuth.url}/rest/v1/rpc/reivindicar_ficha`) && /status of 400/.test(p.entry.text)) return;
    // As recusas que a entrada do erro do "Adicionar à Mesa" provoca de propósito (tarefa 108).
    if (tableFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    // A assinatura dos retratos que a entrada de `mesas/` sem assinatura recusa de propósito (tarefa 104).
    if (mesasFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    // As recusas que as entradas de `conta/` e `admin/` provocam de propósito (tarefa 106).
    if (contaAdminFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    // A leitura das preferências que a entrada "leitura falha" recusa de propósito (tarefa 123).
    if (prefsFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    // As recusas que as entradas do retrato e dos arquivos de `personagem/` provocam de propósito (tarefa 103).
    if (portraitFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    if (expectedPersonagemFailure(ctx.viewer, p.entry.url, p.entry.text, fakeAuth.url)) return;
    if (['error', 'warning'].includes(p.entry.level)) messages.push(`log.${p.entry.level}: ${p.entry.text} ${p.entry.url ?? ''}`);
  });
  await page.send('Page.enable');
  await page.send('Runtime.enable');
  await page.send('Log.enable');
  if (process.env.CENTELHA_CONFIG) {
    await page.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `localStorage.setItem('centelha:config', ${JSON.stringify(process.env.CENTELHA_CONFIG)});`,
    });
  }
  // Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
  // Os últimos deslocamentos de layout, com a hora e o que se mexeu, em toda
  // página que esta aba abrir: entram no rastro do clique que não chegou
  // (`click`). Só observa.
  await page.send('Page.addScriptToEvaluateOnNewDocument', {
    source: "window.__p2shifts = []; try { new PerformanceObserver((l) => { for (const e of l.getEntries()) { window.__p2shifts.push([Math.round(e.startTime), +e.value.toFixed(3), e.hadRecentInput, (e.sources || []).slice(0, 2).map((s) => (s.node && s.node.nodeType === 1 ? s.node.tagName + '.' + (typeof s.node.className === 'string' ? s.node.className.split(' ')[0] : '') : '#') + ' ' + Math.round(s.previousRect.y) + '>' + Math.round(s.currentRect.y))]); if (window.__p2shifts.length > 6) window.__p2shifts.shift(); } }).observe({ type: 'layout-shift', buffered: true }); } catch {}",
  });
  // Diagnóstico da tarefa 058: tirar junto com o diagnóstico da tarefa 056, quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir: se nenhuma falha da P2 anotada no registro se repetir até 20/12/2026, sai o PR que tira os dois.
  // Quem rola a página: as chamadas que rolam ou dão foco (da página ou da
  // prova), com a hora, o alvo e o começo da pilha; entram no rastro do
  // clique que não chegou.
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: P2_SCROLL_CALLS });
  // A soma do layout-shift desde o começo do documento, com a hora do último
  // e os maiores, para quem quiser medir o pulo do próprio carregamento sem
  // recarregar (o bestiário, fatia 5). Só observa.
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: BESTIARY_SHIFT_PROBE });
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await page.goto(url);
  const started = Date.now();
  try {
    await page.waitFor(HYDRATED, 30000);
  } catch (e) {
    ctx.problems.push(`as ilhas não hidrataram: ${e.message}`);
  }
  const hydrateMs = Date.now() - started;
  // A primeira aba com JavaScript da página começa no tema de partida.
  if (!ctx.themeChecked) {
    ctx.themeChecked = true;
    // A página pode estar trocando de documento sozinha nessa hora: o Escudo do jogador (`mesa/?id=`) troca para o
    // Grupo com location.replace uns 60 a 120 ms depois de abrir. A leitura que caía na troca falhava ("Execution
    // context was destroyed") e virava "tema null" (tarefa 127). Agora a leitura é uma avaliação só, repetida a cada
    // 25 ms (até 5 s) enquanto der erro de navegação ou o documento novo ainda não tiver o tema; o valor comparado é
    // o dessa mesma leitura. O tema do documento novo vem do mesmo localStorage. Outro erro, ou o tema que não chega,
    // segue para a conferência como antes.
    let theme;
    for (const end = Date.now() + 5000; ;) {
      try {
        theme = await page.eval('document.documentElement?.dataset.theme');
        if (theme !== undefined || Date.now() > end) break;
      } catch (e) {
        theme = `(erro: ${e.message})`;
        if (!NAVIGATING.test(e.message) || Date.now() > end) break;
      }
      await new Promise((ok) => setTimeout(ok, 25));
    }
    if (theme !== ctx.theme) ctx.problems.push(`a página começou no tema ${theme}, e não no de partida (${ctx.theme}): o estado da página anterior passou`);
  }
  await sheetDrawn(page).catch((e) => ctx.problems.push(e.message));
  return { page, hydrateMs };
}

/**
 * Uma parte da ficha depois da primeira: a ficha aberta limpa, num contexto
 * próprio, só com as conferências da parte (e o console limpo, em `runPage`).
 */
async function checkSheetPart(contextId, rel, ctx, part) {
  const { page, hydrateMs } = await openWithIslands(contextId, ctx, `${server.origin}${base}${rel}`);
  ctx.problems.push(...(await checkSheet(page, ctx.times, part)));
  return `ilhas em ${hydrateMs} ms`;
}

async function checkBestiaryViewerPart(contextId, rel, ctx, part) {
  const { page, hydrateMs } = await openWithIslands(contextId, ctx, `${server.origin}${base}${rel}`);
  const t = Date.now();
  if (part === 'filtros') {
    ctx.problems.push(...(await waitBestiaryMounted(page)));
    ctx.problems.push(...(await checkBestiaryFilters(page, ctx.times)));
    ctx.times.push(`bestiário Filters ${((Date.now() - t) / 1000).toFixed(1)}`);
    return `ilhas em ${hydrateMs} ms`;
  }
  ctx.problems.push(...(await (part === 'imagens' ? checkBestiaryImages(page) : checkBestiaryViewer(page, part))));
  ctx.times.push(`bestiário Viewer ${((Date.now() - t) / 1000).toFixed(1)}`);
  return `ilhas em ${hydrateMs} ms`;
}

/** A cor da barra do navegador (o `theme-color`) e a da barra do topo (`--bg-soft`), que têm de ser a mesma. */
function readThemeBar(page) {
  return page.eval("[document.querySelector('meta[name=theme-color]')?.content ?? null, getComputedStyle(document.documentElement).getPropertyValue('--bg-soft').trim()]");
}

/**
 * A cor da barra do navegador na aba aberta em segundo plano, que não desenha quadro nenhum até aparecer, e com as cores
 * editadas da conta que chegam depois (tarefa 173). Num contexto próprio: o tema gravado aqui não passa para a página.
 */
async function checkHiddenThemeBar(url) {
  const problems = [];
  const { browserContextId } = await browser.send('Target.createBrowserContext');
  try {
    const hidden = await browser.newPage({ browserContextId });
    await browser.newPage({ browserContextId }); // a da frente
    await guardNetwork(hidden, (m) => problems.push(m));
    await hidden.send('Page.enable');
    await hidden.send('Page.addScriptToEvaluateOnNewDocument', {
      source: "localStorage.setItem('tema', 'classico'); window.__p2frame = false; requestAnimationFrame(() => { window.__p2frame = true; });",
    });
    await hidden.goto(url);
    const [bar, soft] = await readThemeBar(hidden);
    const [state, frame, start] = await hidden.eval("[document.visibilityState, window.__p2frame, document.documentElement.dataset.theme]");
    if (state !== 'hidden' || frame || start !== 'classico') problems.push(`a cor da barra na aba de fundo: a aba não ficou escondida, sem quadro e no Clássico (${state}, ${frame}, ${start}), e a conferência não vale`);
    if (!soft || bar !== soft) problems.push(`a cor da barra do navegador na aba de fundo: ${bar}, e a do topo é ${soft}`);
    await hidden.eval("window.centelhaAplicarConfig({ cores: { classico: { 'bg-soft': '#123456' } } })");
    const [edited, editedSoft] = await readThemeBar(hidden);
    if (edited !== '#123456' || editedSoft !== '#123456') problems.push(`a cor da barra do navegador com as cores da conta: ${edited}, a do topo é ${editedSoft}, e a editada é #123456`);
  } finally {
    await browser.send('Target.disposeBrowserContext', { browserContextId });
  }
  return problems;
}

async function checkPage(contextId, rel, ctx, sheetPart) {
  const { problems, opened } = ctx;
  const url = `${server.origin}${base}${rel}`;
  const newPage = () => newTab(contextId, ctx);

  // 1. Sem JavaScript.
  const plain = await newPage();
  await plain.send('Page.enable');
  await plain.send('Runtime.enable');
  await plain.send('Emulation.setScriptExecutionDisabled', { value: true });
  await plain.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await plain.goto(url);
  await plain.eval(ALL_VISIBLE);
  // O bestiário monta as fichas adiadas (fatia 5): sem JavaScript, o texto a
  // comparar é o de todas elas, tiradas do `<template>` aqui.
  if (rel === 'bestiario/') await plain.eval(EXPAND_DEFERRED);
  const before = await plain.eval(BODY_TEXT);
  // A barra da conta sem JavaScript: sempre "Entrar" (tarefa 070).
  const barPlain = await plain.eval(BAR_READ);
  if (barPlain && (barPlain.label !== 'Entrar' || barPlain.sessao)) problems.push(`a barra da conta sem JavaScript: ${JSON.stringify(barPlain)}, e não "Entrar" sem data-sessao`);
  const contentBefore = await plain.eval(CONTENT);
  await plain.close();
  opened.splice(opened.indexOf(plain), 1);

  // 2. Com JavaScript e as ilhas.
  const { page, hydrateMs } = await openWithIslands(contextId, ctx, url);
  await new Promise((ok) => setTimeout(ok, 150));
  if (rel === 'bestiario/') {
    problems.push(...(await waitBestiaryMounted(page)));
    // O pulo ao montar, neste mesmo carregamento, antes de a prova mexer na
    // página (a folha que mostra tudo, o tema, a gaveta).
    const t = Date.now();
    problems.push(...(await checkBestiaryLayoutShift(page)));
    ctx.times.push(`bestiário LayoutShift ${((Date.now() - t) / 1000).toFixed(1)}`);
  }
  // As abas dos Efeitos mudam o que se vê depois de montar (de propósito, como
  // no site atual): confere esse estado e o desfaz só para comparar o texto.
  problems.push(...(await checkTabsMounted(page)));
  // Sem sessão, o "Minha Conta" do menu fica escondido (tarefa 106); lido antes de a prova mostrar tudo.
  if (!ctx.session && (await page.eval(ACCOUNT_LINK_SHOWN)) !== false) problems.push('o "Minha Conta" do menu à vista sem sessão');
  await page.eval(UNDO_ISLAND_VIEW);
  await page.eval(ALL_VISIBLE);
  const after = await page.eval(BODY_TEXT);
  // Sem sessão gravada, a barra continua "Entrar" e sem data-sessao; com sessão,
  // quem fez a entrada confere (ctx.session).
  if (!ctx.session) {
    const bar = await page.eval(BAR_READ);
    if (bar && (bar.label !== 'Entrar' || bar.sessao)) problems.push(`a barra da conta sem sessão: ${JSON.stringify(bar)}, e não "Entrar" sem data-sessao`);
  }
  const contentAfter = await page.eval(CONTENT);

  // 3. Mesmo texto.
  if (before !== after) problems.push(`o texto mudou na hidratação:\n${firstDiff(before, after)}`);
  if (contentBefore !== contentAfter) {
    problems.push(`o textContent do conteúdo mudou na hidratação:\n${firstDiff(contentBefore, contentAfter)}`);
  }
  if (before.trim().length < 50) problems.push('texto quase vazio antes da hidratação');

  // 4. O seletor de tema, e a barra do navegador com a cor da barra do topo daquele tema.
  // A página já passou do `load`, que pinta a cor mesmo sem quadro nenhum: vale também com a aba escondida.
  const checkBar = async (when) => {
    const [bar, soft] = await readThemeBar(page);
    if (!soft || bar !== soft) problems.push(`a cor da barra do navegador ${when}: ${bar}, e a do topo é ${soft}`);
  };
  await checkBar('ao abrir');
  const current = await page.eval('document.documentElement.dataset.theme');
  const target = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
  const rect = await page.eval(`(() => {
    const b = document.querySelector('.theme-switcher button[data-theme-key="${target}"]');
    if (!b) return null;
    b.scrollIntoView({ block: 'center', behavior: 'instant' });
    const r = b.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  })()`);
  if (!rect) {
    problems.push(`sem o botão do tema ${target}`);
  } else {
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', { type, x: rect.x, y: rect.y, button: 'left', clickCount: 1 });
    }
    const state = await page.eval(`({
      theme: document.documentElement.dataset.theme,
      stored: localStorage.getItem('tema'),
      pressed: document.querySelector('.theme-switcher button[aria-pressed="true"]')?.dataset.themeKey ?? null,
    })`);
    if (state.theme !== target || state.stored !== target || state.pressed !== target) {
      problems.push(`o clique no tema ${target} não trocou: ${JSON.stringify(state)}`);
    }
    await checkBar(`no tema ${target}`);
    const afterClick = await page.eval(BODY_TEXT);
    if (afterClick !== before) problems.push(`o texto mudou ao trocar o tema:\n${firstDiff(before, afterClick)}`);
    const contentAfterClick = await page.eval(CONTENT);
    if (contentAfterClick !== contentBefore) {
      problems.push(`o textContent do conteúdo mudou ao trocar o tema:\n${firstDiff(contentBefore, contentAfterClick)}`);
    }
    // O tema gravado volta na próxima abertura: no fim da página, outra aba
    // do mesmo contexto abre o endereço e lê o `data-theme` (`reopenTheme`).
    // No fim, e não aqui: a aba nova vem para a frente e mexe no hover e no
    // desenho desta, e as conferências seguintes erravam o clique.
    ctx.reopen = { theme: target, url: await page.eval('location.pathname') };
  }

  await page.eval(REDO_ISLAND_VIEW);
  // No bestiário montado (333 fichas, uns 270.000 px), a folha que desliga o
  // `content-visibility` faz cada leiaute seguinte (a gaveta no celular, o
  // cartão, a rolagem) dispor a página inteira: sai depois da comparação do
  // texto.
  if (rel === 'bestiario/') await page.eval("(() => { document.getElementById('test-all-visible')?.remove(); return true; })()");

  // 4b. A barra lateral (desktop) e a gaveta (celular).
  problems.push(...(await checkShell(page)));

  // 4c. O cartão do glossário (antes do "Nesta página": escolher um título
  // muda a âncora, e a página rola de novo até ela por um segundo e meio, o
  // que fecha o cartão).
  problems.push(...(await checkCards(page, rel)));

  // 4c2. O pulo ao abrir, num capítulo (antes do "Nesta página", que deixa
  // âncora no endereço e faria o recarregar rolar até ela).
  if (rel === 'regras/combate/') problems.push(...(await checkChapterLayoutShift(page)));
  if (rel === MENU_REL) problems.push(...(await checkSideMenu(page)), ...(await checkHiddenThemeBar(url)));
  // 4c2a. As tabelas largas do Mestre no celular (tarefa 060).
  if (rel === 'mestre/') problems.push(...(await checkMasterTables(page)));
  // 4c2b. O editor do bestiário (tarefa 059).
  if (rel === 'bestiario/editor/') {
    const t = Date.now();
    problems.push(...(await checkBestiaryEditor(contextId, page, url)));
    ctx.times.push(`editor ${((Date.now() - t) / 1000).toFixed(1)}`);
  }
  // 4c3. O bestiário: o card fechado contra o site atual, e as artes.
  if (rel === 'bestiario/') {
    // o tempo de cada conferência entra na linha da página
    for (const [name, f] of [['Top', () => checkBestiaryTop(page)], ['Art', () => checkBestiaryArt(page)], ['Mount', () => checkBestiaryMount(page)], ['Islands', () => checkBestiaryIslands(page)], ['Forms', () => checkBestiaryForms(page)], ['Permalinks', () => checkBestiaryPermalinks(contextId, ctx, url)]]) {
      const t = Date.now();
      problems.push(...(await f()));
      ctx.times.push(`bestiário ${name} ${((Date.now() - t) / 1000).toFixed(1)}`);
    }
  }

  // 4d. O "Nesta página".
  // antes do `checkToc`, que escolhe um título e deixa a âncora no endereço
  if (await page.eval("!!document.getElementById('otp') && !document.querySelector('#conteudo .ftab-bar')")) {
    problems.push(...(await checkFixedToc(page, rel.startsWith('regras/'))));
    if (await page.eval("!!document.querySelector('.com-sumario') && !document.querySelector('#conteudo .ftab-bar')")) problems.push(...(await checkWide(page)));
    if (rel === 'regras/combate/' || rel === MENU_REL) problems.push(...(await checkReading(page, rel.split('/').at(-2))), ...(await checkPanel(page, rel.split('/').at(-2))));
  }
  problems.push(...(await checkToc(page)));

  // 4e. As tabelas que ordenam.
  problems.push(...(await checkTables(page)));
  problems.push(...(await checkMarkedHeader(page)));
  if (['regras/combate/', 'regras/acoes-e-sistema/', 'regras/armas-e-armaduras/'].includes(rel)) problems.push(...(await checkSortArrowByTheme(page, rel)));
  if (rel === 'regras/criacao-de-personagem/') problems.push(...(await checkCodeSize(page)));

  // 4f. O filtro de Equipamentos.
  problems.push(...(await checkFilter(page)));

  // 4g. O cartão das formas, o voltar ao topo e o painel dos fixados.
  problems.push(...(await checkShapes(page)));
  problems.push(...(await checkBackToTop(page)));
  problems.push(...(await checkBookmarks(page, rel)));

  // 4h. As Artes: o filtro e o marcador do catálogo; as abas, a âncora e a
  // troca de largura dos Efeitos.
  problems.push(...(await checkArtFilter(page)));
  problems.push(...(await checkTechniqueFilter(page)));
  problems.push(...(await checkRoller(page)));
  problems.push(...(await checkSheet(page, ctx.times, sheetPart)));
  problems.push(...(await checkWasm(page)));
  problems.push(...(await checkFeatTree(page)));
  problems.push(...(await checkEffectTabs(page, url, contentBefore, newPage, opened)));

  // 4h2. As duas últimas páginas públicas da fase 2 (tarefa 067).
  if (rel === 'marcadores/') problems.push(...(await checkMarkersPage(contextId, ctx, page, url)));
  if (rel === 'recompensa/') problems.push(...(await checkRewardPage(page)));
  if (rel === 'armorium/') problems.push(...(await checkArmoriumPage(page)));
  // 4h3. O Grid local (tarefa G003).
  if (rel === 'grid/') {
    const t = Date.now();
    problems.push(...(await checkGridPage(contextId, ctx, page, url)));
    ctx.times.push(`grid ${((Date.now() - t) / 1000).toFixed(1)}`);
  }
  if (rel === 'grid/fita/') problems.push(...(await checkFitaPage(page)));

  // 4i. A busca (por último: escolher um resultado sai da página).
  problems.push(...(await checkSearch(page, rel)));

  // 5. Console limpo: as mensagens entram em `runPage`.
  return `${before.length} caracteres, ilhas em ${hydrateMs} ms, tema ${current} -> ${target}`;
}

/**
 * O centro de um elemento depois que ele parou de mexer (com a página em
 * duas colunas, ou logo depois de trocar a tela, o layout assenta aos
 * poucos e um clique medido cedo cairia noutro ponto). Rola até ele antes.
 */
async function stableCenter(page, selector) {
  let last = null;
  for (let i = 0; i < 20; i++) {
    const r = await page.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return null;
      // O primeiro pedaço: um link que quebra de linha tem o meio da caixa
      // entre as duas linhas, fora dele.
      const box = () => el.getClientRects()[0] ?? el.getBoundingClientRect();
      // Rola na primeira vez e de novo sempre que o meio está fora da janela:
      // depois de um recarregar, o navegador restaura a rolagem de antes
      // quando a página termina de carregar, e no build de depuração isso
      // chegava depois do scrollIntoView (o meio ficava estável, mas fora da
      // tela, e o mouse ia para um ponto sem elemento).
      const out = (b) => { const cx = b.x + b.width / 2, cy = b.y + b.height / 2; return cx < 0 || cy < 0 || cx > innerWidth || cy > innerHeight; };
      if (${i} === 0 || out(box())) el.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = box();
      return r.width && r.height ? { x: r.x + r.width / 2, y: r.y + r.height / 2 } : null;
    })()`);
    if (!r) return null;
    if (last && Math.abs(last.x - r.x) < 0.5 && Math.abs(last.y - r.y) < 0.5) return r;
    last = r;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  return last;
}

/**
 * Dá o foco a um campo como quem o toca: se ele está fora da janela, a página
 * rola até ele de uma vez, e o foco vem sem rolar (`preventScroll`).
 *
 * O `focus()` sem `preventScroll` num campo fora da janela começa uma rolagem
 * suave (o site tem `html { scroll-behavior: smooth }`), e um scrollIntoView
 * instantâneo feito logo depois (o do `click` seguinte) não a cancela de
 * todo: a página ainda anda depois dele, com o alvo já medido como parado
 * (tarefa 064; numa página sintética, o foco seguido do scrollIntoView 30 a
 * 80 ms depois tirou a página do lugar em 39 de 40 vezes, e assim, em 0 de
 * 60). Na ficha, parte 3, em depuração, isso tirava o botão dos gráficos e o
 * do Arsenal de baixo do clique.
 */
async function focusSteady(page, selector, select = false) {
  await page.eval(`(() => {
    const i = document.querySelector(${JSON.stringify(selector)});
    const r = i.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight) i.scrollIntoView({ block: 'center', behavior: 'instant' });
    i.focus({ preventScroll: true });
    if (${select}) i.select();
    return true;
  })()`);
}

/** Clica no meio do elemento, como um dedo (sem `element.click()`). */
async function click(page, selector) {
  await page.eval(P2_WATCH_START).catch(() => {});
  let rect = await stableCenter(page, selector);
  if (!rect) return false;
  // A rolagem do scrollIntoView passa o ponteiro parado por cima de outra
  // coisa, e o Chrome refaz o hover: um cartão de hover (o da Arte, o do
  // Efeito) pode abrir em cima do alvo e engolir o clique. Se o ponto não é
  // do alvo, o ponteiro sai para o canto e o cartão fecha.
  // Se depois de três tentativas o ponto ainda é de outro elemento, a prova
  // para e diz quem cobre o alvo, em vez de clicar no lugar errado.
  for (let i = 0; ; i++) {
    const cover = await page.eval(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); const h = document.elementFromPoint(${rect.x}, ${rect.y}); return !e || e === h || e.contains(h) ? '' : (h ? h.outerHTML.slice(0, 160) : 'nada'); })()`);
    if (!cover) break;
    if (i === 3) throw new Error(`o clique em ${selector} cairia em ${cover}`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    await new Promise((ok) => setTimeout(ok, 350));
    rect = (await stableCenter(page, selector)) ?? rect;
  }
  // Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
  // Para o relatório, se a página reprovar: os eventos que o aperto gerou e
  // onde caíram. Só observa (os ouvintes saem logo depois).
  await page.eval(`(() => { const sel = ${JSON.stringify(selector)}; const log = window.__p2click = []; const t0 = performance.now();
    const f = (e) => { const el = document.querySelector(sel); log.push([Math.round(performance.now() - t0), e.type, !!el && (el === e.target || el.contains(e.target)), e.target && e.target.tagName ? e.target.tagName + '.' + (e.target.className || '') : String(e.target)]); };
    for (const k of ['pointerdown', 'mousedown', 'mouseup', 'click']) addEventListener(k, f, true);
    window.__p2clickOff = () => { for (const k of ['pointerdown', 'mousedown', 'mouseup', 'click']) removeEventListener(k, f, true); };
    window.__p2clickT0 = Math.round(t0);
    if (window.__p2watch) window.__p2watch.aperto = Math.round(t0 - window.__p2watch.t0);
    const el = document.querySelector(sel); const b = el && el.getBoundingClientRect();
    window.__p2clickAntes = { scrollY: Math.round(scrollY), alvo: b ? [Math.round(b.x + b.width / 2), Math.round(b.y + b.height / 2)] : null };
    return true; })()`).catch(() => {});
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: rect.x, y: rect.y, button: 'left', clickCount: 1 });
  }
  const trace = await page.eval(`(() => { window.__p2clickOff?.(); const el = document.querySelector(${JSON.stringify(selector)}); const b = el && el.getBoundingClientRect();
    return { eventos: window.__p2click ?? null, antes: window.__p2clickAntes, depois: { scrollY: Math.round(scrollY), alvo: b ? [Math.round(b.x + b.width / 2), Math.round(b.y + b.height / 2)] : null }, t0: window.__p2clickT0, deslocamentos: window.__p2shifts ?? null }; })()`).catch(() => null);
  const watch = await page.eval(P2_WATCH_READ).catch(() => null);
  if (trace) trace.vigia = watch;
  if (process.env.P2_CLICK_LOG && trace) console.log(`clique em ${selector}: scrollY ${trace.antes?.scrollY} -> ${trace.depois?.scrollY}, ${JSON.stringify(watch)}`);
  const landed = trace?.eventos && trace.eventos.some((e) => e[1] === 'click' && e[2]);
  if (!landed) {
    const notes = clickNotes.get(page) ?? [];
    notes.push(`o clique em ${selector} (${Math.round(rect.x)}, ${Math.round(rect.y)}) não chegou como click no alvo: ${JSON.stringify(trace)}`);
    clickNotes.set(page, notes);
  }
  return true;
}

async function checkShell(page) {
  const problems = [];
  const state = () => page.eval(`({
    collapsed: document.documentElement.classList.contains('sidebar-collapsed'),
    stored: localStorage.getItem('sidebar'),
    open: document.body.classList.contains('drawer-open'),
    expanded: document.querySelector('.drawer-toggle')?.getAttribute('aria-expanded'),
  })`);
  if (!(await click(page, '.sidebar-collapse'))) problems.push('sem o botão de recolher a barra lateral');
  let s = await state();
  if (!s.collapsed || s.stored !== 'collapsed') problems.push(`recolher não recolheu: ${JSON.stringify(s)}`);
  if (!(await click(page, '.sidebar-expand'))) problems.push('sem o botão de expandir a barra lateral');
  s = await state();
  if (s.collapsed || s.stored !== 'open') problems.push(`expandir não expandiu: ${JSON.stringify(s)}`);

  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  // A barra lateral desliza para fora da tela em 0,22 s ao virar gaveta;
  // antes disso ela ainda cobre o botão do menu. Num navegador sem janela e
  // sem placa de vídeo, com o fundo animado, a transição pode demorar mais:
  // espera o botão ficar à mostra (até 5 s).
  try {
    await page.waitFor(`(() => {
      const b = document.querySelector('.drawer-toggle');
      if (!b) return true;
      const r = b.getBoundingClientRect();
      return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('.drawer-toggle') === b;
    })()`, 5000);
  } catch { /* segue, e a conferência abaixo diz o que houve */ }
  if (!(await click(page, '.drawer-toggle'))) problems.push('sem o botão do menu no celular');
  s = await state();
  if (!s.open || s.expanded !== 'true') problems.push(`o menu não abriu a gaveta: ${JSON.stringify(s)}`);
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  s = await state();
  if (s.open || s.expanded !== 'false') problems.push(`Esc não fechou a gaveta: ${JSON.stringify(s)}`);
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await new Promise((ok) => setTimeout(ok, 100));
  return problems;
}


/**
 * A seta do cabeçalho que ordena (tarefas 132 e 133), a 1280. Em cada `th.ord` do capítulo, a seta é o `::after` do
 * botão (o do `<th>` cairia fora dele, numa linha só dela) e vem depois de um espaço comum, como no atual: ela segue
 * a última palavra quando cabe e cai para a linha de baixo quando a palavra enche a célula. No cabeçalho com marca do
 * glossário o botão só tem a seta, com o espaço que não quebra. Contra as medidas do atual (contando as tabelas de
 * zero, na ordem do capítulo):
 *   `regras/combate/`: a linha de cabeçalho da tabela 1 mede 61,3 px, com a seta de "Tipo de ação" na linha da última
 *   palavra; a da tabela 5 também mede 61,3 px, com a seta de "Preparo" na linha de baixo;
 *   `regras/armas-e-armaduras/`: a altura do contêiner da tabela 0 (`.table-wrap`) vem de `pagina-texto.json`;
 *   `regras/acoes-e-sistema/`: tem o cabeçalho com marca.
 * A linha da seta é medida pelos nós de texto do botão (um Range neles não pega o `::after`): a seta está numa linha
 * própria quando o botão desce além do último texto.
 *
 * As medidas dependem do tema: as do atual (e do `pagina-texto.json`) valem no clássico e no escuro, e o legível, com
 * a entrelinha maior (`--lh-tema: 1.7`), tem as dele (`SORT_LEGIBLE`): da linha de base do Rust, medidas no `dist/`
 * do main na tarefa G020, e não do site atual. Por isso a conta roda
 * nos três temas, cada um contra a referência dele (`checkSortArrowByTheme`), e depois o tema volta. Antes, a conta
 * pegava só o tema deixado pela troca do passo 4, que depende do lugar da página na lista do `dist/`: uma página nova
 * antes de `regras/` deslocava a rodada, e estas páginas passavam a ser medidas no legível contra as referências do
 * escuro (tarefa G020: a sonda do editor, com `grid-mapa-sonda/`).
 */
async function checkSortArrowByTheme(page, rel) {
  const problems = [];
  const was = await page.eval('document.documentElement.dataset.theme ?? null');
  for (const theme of THEMES) {
    await page.eval(`(() => { document.documentElement.dataset.theme = '${theme}'; return true; })()`);
    for (const m of await checkSortArrow(page, rel, theme)) problems.push(`${m} (no tema ${theme})`);
  }
  await page.eval(`(() => { const d = document.documentElement; const was = ${JSON.stringify(was)}; if (was === null) delete d.dataset.theme; else d.dataset.theme = was; return true; })()`);
  return problems;
}
async function checkSortArrow(page, rel, theme) {
  const problems = [];
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  if (rel === 'regras/armas-e-armaduras/') await page.eval('document.fonts.ready.then(() => true)');
  await new Promise((ok) => setTimeout(ok, 100));
  const got = await page.eval(`(() => {
    const out = { bad: [], ths: 0, marked: 0, rows: {}, below: {}, height: {} };
    const tables = [...document.querySelectorAll('main table')];
    // a seta numa linha própria: o botão desce além do último nó de texto dele
    const arrowBelow = (b) => {
      const walk = document.createTreeWalker(b, NodeFilter.SHOW_TEXT);
      let last = -Infinity;
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        const r = document.createRange();
        r.selectNodeContents(n);
        for (const x of r.getClientRects()) if (x.width > 0 && x.height > 0) last = Math.max(last, x.bottom);
      }
      return b.getBoundingClientRect().bottom - last > 5;
    };
    for (const [i, t] of tables.entries()) {
      out.rows[i] = Math.round(t.tHead.rows[0].getBoundingClientRect().height * 10) / 10;
      out.height[i] = Math.round(t.parentElement.getBoundingClientRect().height * 10) / 10;
      for (const th of t.querySelectorAll('th.ord')) {
        out.ths++;
        const marked = th.classList.contains('ord-marca');
        if (marked) out.marked++;
        const b = th.querySelector('.ord-btn');
        const arrow = b ? getComputedStyle(b, '::after').content : 'none';
        const after = getComputedStyle(th, '::after').content;
        const space = marked ? '\u00a0' : ' ';
        if (!b || after !== 'none' || !/^"[ \u00a0][⇅↑↓]"$/.test(arrow) || arrow[1] !== space) {
          out.bad.push({ tabela: i, th: th.textContent.trim(), seta: arrow, th_after: after });
        } else if (!marked) {
          out.below[i + ':' + th.textContent.trim()] = arrowBelow(b);
        }
      }
    }
    return out;
  })()`);
  if (!got.ths) problems.push(`${rel}: nenhum cabeçalho que ordena`);
  if (got.bad.length) problems.push(`${rel}: a seta do cabeçalho fora do botão ou sem o espaço do atual: ${JSON.stringify(got.bad.slice(0, 4))}`);
  const near = (x, want) => typeof x === 'number' && Math.abs(x - want) <= 1;
  const legible = theme === 'legivel';
  if (rel === 'regras/combate/') {
    const header = legible ? SORT_LEGIBLE.header : 61.3;
    const shown = String(header).replace('.', ',');
    if (!near(got.rows[1], header) || got.below['1:Tipo de ação'] !== false) problems.push(`${rel}: a tabela 1 devia ter o cabeçalho de ${shown} px e a seta de "Tipo de ação" na linha da última palavra: ${got.rows[1]} px, seta embaixo ${got.below['1:Tipo de ação']}`);
    if (!near(got.rows[5], header) || got.below['5:Preparo'] !== true) problems.push(`${rel}: a tabela 5 devia ter o cabeçalho de ${shown} px e a seta de "Preparo" na linha de baixo: ${got.rows[5]} px, seta embaixo ${got.below['5:Preparo']}`);
  }
  if (rel === 'regras/armas-e-armaduras/') {
    const ref = JSON.parse(readFileSync(new URL('./pagina-texto.json', import.meta.url), 'utf8'));
    const height = legible ? SORT_LEGIBLE.wrap : ref.paginas['regras/armas-e-armaduras'].tableHeight;
    if (!Number.isFinite(height)) problems.push(`${rel}: falta a altura da tabela 0 na referência, gere com tools/site/pagina-texto.mjs`);
    else if (!near(got.height[0], height)) problems.push(`${rel}: o contêiner da tabela 0 mede ${got.height[0]} px, e no atual ${height} px`);
  }
  if (rel === 'regras/acoes-e-sistema/' && !got.marked) problems.push(`${rel}: sem o cabeçalho com marca do glossário`);
  return problems;
}

/**
 * O `code` no meio do texto tem o tamanho do texto em volta, como no atual (tarefa 132). Em
 * `regras/criacao-de-personagem/`, cada `code` do capítulo contra o elemento que o contém.
 */
async function checkCodeSize(page) {
  const got = await page.eval(`[...document.querySelectorAll('main code')].map((c) => [getComputedStyle(c).fontSize, getComputedStyle(c.parentElement).fontSize])`);
  if (!got.length) return ['criacao-de-personagem: nenhum code no capítulo'];
  const bad = got.filter(([c, p]) => c !== p);
  return bad.length ? [`criacao-de-personagem: o code com tamanho diferente do texto em volta: ${JSON.stringify(bad)}`] : [];
}

async function checkTables(page) {
  const problems = [];
  // O passo anterior escolhe um título no "Nesta página", e a página rola de
  // novo até a âncora por um segundo e meio (a ilha do sumário segura a
  // âncora no lugar); um clique nesse meio-tempo cairia noutro ponto. Espera
  // o último temporizador dela (`checkToc` marca um depois dele, até 5 s) e
  // a rolagem assentar.
  if ((await page.eval('Promise.race([window.__p2tocHold ?? true, new Promise((ok) => setTimeout(() => ok(false), 5000))])')) === false) {
    problems.push(late('tabelas: a âncora do "Nesta página" não terminou de ser segurada', 5000));
  }
  await settleScroll(page);
  const count = await page.eval("[...document.querySelectorAll('main table')].filter((t) => t.querySelector('th.ord')).length");
  for (let t = 0; t < Math.min(2, count); t++) {
    const sel = `[...document.querySelectorAll('main table')].filter((t) => t.querySelector('th.ord'))[${t}]`;
    const label = `tabela ${t + 1}`;
    // A ordem que a regra do site atual daria a partir da ordem de agora
    // (a ordenação é estável, então o ponto de partida conta).
    // `NEGATIVE_SORT_ORACLE=1` troca a direção do oráculo: o teste negativo
    // da própria prova (ela tem de falhar).
    const flip = (dir) => (process.env.NEGATIVE_SORT_ORACLE ? (dir === 'asc' ? 'desc' : 'asc') : dir);
    const expected = (col, dir) => page.eval(`(${ORACLE})(${sel}, ${col}, '${flip(dir)}')`);
    const actual = () => page.eval(`Array.from(${sel}.tBodies[0].rows).map((r) => r.textContent)`);
    const sortState = () => page.eval(`[...${sel}.tHead.rows[0].cells].map((c) => c.getAttribute('aria-sort'))`);
    const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    const press = async (key, code, keyCode, text) => {
      for (const type of ['keyDown', 'keyUp']) {
        await page.send('Input.dispatchKeyEvent', { type, key, code, windowsVirtualKeyCode: keyCode, ...(type === 'keyDown' ? { text } : {}) });
      }
      await new Promise((r) => setTimeout(r, 50));
    };

    // Clique no primeiro cabeçalho que ordena: crescente.
    const first = await page.eval(`(() => {
      const ths = [...${sel}.tHead.rows[0].cells];
      const k = ths.findIndex((c) => c.classList.contains('ord'));
      const b = k >= 0 ? ths[k].querySelector('.ord-btn') : null;
      if (!b) return null;
      b.scrollIntoView({ block: 'center', behavior: 'instant' });
      return k;
    })()`);
    if (first === null) {
      problems.push(`${label}: cabeçalho que ordena sem o botão`);
      continue;
    }
    await new Promise((r) => setTimeout(r, 100));
    // No canto direito do cabeçalho, no espaço do `<th>` fora do botão: prova
    // que o ouvinte está no `<th>` inteiro.
    const rect = await page.eval(`(() => {
      const th = ${sel}.tHead.rows[0].cells[${first}];
      const r = th.getBoundingClientRect();
      const x = r.right - 4, y = r.y + r.height / 2;
      const hit = document.elementFromPoint(x, y);
      return { x, y, onTh: hit === th || (th.classList.contains('ord-marca') && hit === th.querySelector('.ord-btn')), hit: hit ? hit.outerHTML.slice(0, 120) : null, scrollY: Math.round(scrollY) };
    })()`);
    if (!rect.onTh) problems.push(`${label}: o canto direito do cabeçalho não é o próprio <th> (em ${Math.round(rect.x)}, ${Math.round(rect.y)}, scrollY ${rect.scrollY}, está ${rect.hit})`);
    // Com o ponteiro em cima, o texto do cabeçalho não fica na cor do fundo: ele continua legível, como no atual depois de 3d5d7fe7 (tarefa 120).
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: rect.x, y: rect.y });
    const hovered = await page.eval(`(() => {
      const th = ${sel}.tHead.rows[0].cells[${first}];
      const b = th.querySelector('.ord-btn');
      return { hover: th.matches(':hover'), text: getComputedStyle(b ?? th).color, background: getComputedStyle(th).backgroundColor };
    })()`);
    if (!hovered.hover || hovered.text === hovered.background) problems.push(`${label}: no hover o texto do cabeçalho fica na cor do fundo ${JSON.stringify(hovered)}`);
    let want = await expected(first, 'asc');
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', { type, x: rect.x, y: rect.y, button: 'left', clickCount: 1 });
    }
    if (!same(await actual(), want)) problems.push(`${label}: o clique não ordenou como o site atual`);
    if ((await sortState())[first] !== 'ascending') problems.push(`${label}: aria-sort não ficou ascending depois do clique`);

    // Teclado: no segundo cabeçalho que ordena, se houver, Enter dá crescente
    // e espaço inverte; se só um ordena, Enter inverte e espaço volta.
    const second = await page.eval(`(() => { const ths = [...${sel}.tHead.rows[0].cells]; return ths.findIndex((c, i) => i > ${first} && c.classList.contains('ord')); })()`);
    const col = second > 0 ? second : first;
    // O ponteiro sai do cabeçalho antes do foco: a cor vale também no foco pelo teclado, sem o hover (tarefa 128).
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    await page.eval(`${sel}.tHead.rows[0].cells[${col}].querySelector('.ord-btn').focus({ preventScroll: true })`);
    const focused = await page.eval(`(() => {
      const th = ${sel}.tHead.rows[0].cells[${col}];
      const b = th.querySelector('.ord-btn');
      return { focus: th.matches(':focus-within'), hover: th.matches(':hover'), text: getComputedStyle(b ?? th).color, background: getComputedStyle(th).backgroundColor };
    })()`);
    if (!focused.focus || focused.hover || focused.text === focused.background) problems.push(`${label}: no foco pelo teclado, sem o ponteiro, o texto do cabeçalho fica na cor do fundo ${JSON.stringify(focused)}`);
    const afterEnterDir = col === first ? 'desc' : 'asc';
    want = await expected(col, afterEnterDir);
    await press('Enter', 'Enter', 13, '\r');
    if (!same(await actual(), want)) problems.push(`${label}: Enter na coluna ${col + 1} não ordenou como o site atual`);
    let state = await sortState();
    const enterAria = afterEnterDir === 'asc' ? 'ascending' : 'descending';
    if (state[col] !== enterAria || (col !== first && state[first] !== 'none')) {
      problems.push(`${label}: aria-sort depois do Enter: ${JSON.stringify(state)}`);
    }
    const afterSpaceDir = afterEnterDir === 'asc' ? 'desc' : 'asc';
    want = await expected(col, afterSpaceDir);
    await press(' ', 'Space', 32, ' ');
    if (!same(await actual(), want)) problems.push(`${label}: espaço na coluna ${col + 1} não ordenou como o site atual`);
    state = await sortState();
    if (state[col] !== (afterSpaceDir === 'asc' ? 'ascending' : 'descending')) {
      problems.push(`${label}: aria-sort depois do espaço: ${JSON.stringify(state)}`);
    }
  }
  return problems;
}

/**
 * O cabeçalho que ordena e tem marca do glossário (tarefa 115): a marca fica no `<th>`, fora do botão (nenhum link
 * dentro de botão); o botão vai no fim, com o nome "Ordenar por <texto>"; o clique de mouse na marca ordena e abre o
 * diálogo do termo, como no site atual; no teclado a marca e o botão são duas paradas, e o Enter no botão ordena.
 * O diálogo tem de ser o do termo da marca (o nome pelo `data-ref`, como no `checkCards`), e o clique e o Enter
 * têm de pôr as linhas na ordem que o site atual daria (o mesmo oráculo do `checkTables`), não só mudar o
 * `aria-sort` (tarefa 120).
 */
async function checkMarkedHeader(page) {
  const problems = [];
  const sel = "document.querySelector('main th.ord.ord-marca')";
  const info = await page.eval(`(() => {
    const th = ${sel};
    if (!th) return null;
    const b = th.querySelector('.ord-btn');
    const ref = th.querySelector('.ref');
    const nested = document.querySelectorAll('main button a, main button .ref').length;
    th.scrollIntoView({ block: 'center', behavior: 'instant' });
    return {
      label: b?.getAttribute('aria-label') ?? null, want: 'Ordenar por ' + th.textContent.trim().split(/\\s+/).join(' '),
      last: th.lastElementChild === b, empty: (b?.textContent ?? 'x') === '', nested, ref: !!ref, name: ref?.textContent ?? null,
      linkFocus: ref ? ref.tabIndex >= 0 : false, sort: th.getAttribute('aria-sort'),
    };
  })()`);
  if (!info) return problems;
  markedHeaders++;
  if (!info.ref) problems.push('cabeçalho com marca: a marca saiu do <th>');
  if (info.nested) problems.push(`cabeçalho com marca: ${info.nested} marca(s) dentro de um botão`);
  if (info.label !== info.want || !info.last || !info.empty) problems.push(`cabeçalho com marca: o botão de ordenar ${JSON.stringify(info)}`);
  if (!info.linkFocus) problems.push('cabeçalho com marca: a marca não recebe o foco');
  await new Promise((r) => setTimeout(r, 150));
  // O termo esperado no diálogo e a ordem esperada das linhas (a tabela pode já estar ordenada por esta coluna: o
  // clique inverte o que havia; a ordenação é estável, então a ordem de agora é o ponto de partida).
  const name = await page.eval(`(() => {
    const a = ${sel}.querySelector('.ref');
    const data = JSON.parse(document.getElementById('ref-data').textContent);
    return data.find((d) => d.id === a.dataset.ref && (d.via ?? 'ref') === 'ref')?.name ?? null;
  })()`);
  if (name === null) problems.push('cabeçalho com marca: o termo da marca não está no ref-data');
  const table = `${sel}.closest('table')`;
  const oracleFlip = (dir) => (process.env.NEGATIVE_SORT_ORACLE ? (dir === 'asc' ? 'desc' : 'asc') : dir);
  const expectedRows = (dir) => page.eval(`(${ORACLE})(${table}, ${sel}.cellIndex, '${oracleFlip(dir)}')`);
  const rows = () => page.eval(`Array.from(${table}.tBodies[0].rows).map((r) => r.textContent)`);
  const dirOf = (aria) => (aria === 'ascending' ? 'asc' : 'desc');
  const clickWant = await expectedRows(dirOf(info.sort === 'ascending' ? 'descending' : 'ascending'));
  // Clique de mouse no meio da marca (na primeira linha dela: a marca pode quebrar em duas): ordena e abre o
  // diálogo do termo.
  const at = await page.eval(`(() => { const r = ${sel}.querySelector('.ref').getClientRects()[0]; return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', clickCount: 1 });
  }
  const opened = await until(page, `document.querySelector('.ref-modal').open && document.querySelector('.ref-modal .rm-head b')?.textContent === ${JSON.stringify(name)}`);
  const after = await page.eval(`${sel}.getAttribute('aria-sort')`);
  if (opened === null) {
    const hit = await page.eval(`document.elementFromPoint(${at.x}, ${at.y})?.outerHTML.slice(0, 160) ?? null`);
    const shown = await page.eval("({ open: document.querySelector('.ref-modal').open, name: document.querySelector('.ref-modal .rm-head b')?.textContent ?? null })");
    problems.push(late(`cabeçalho com marca: o clique na marca não abriu o diálogo do termo ${name} (${JSON.stringify(shown)}; em ${Math.round(at.x)}, ${Math.round(at.y)} está ${hit})`));
  }
  if (JSON.stringify(await rows()) !== JSON.stringify(clickWant)) problems.push('cabeçalho com marca: o clique na marca não ordenou as linhas como o site atual');
  // A tabela pode já estar ordenada por esta coluna (o passo das tabelas, antes): o clique inverte o que havia.
  const flip = (s) => (s === 'ascending' ? 'descending' : 'ascending');
  if (after !== flip(info.sort)) problems.push(`cabeçalho com marca: o clique na marca não ordenou (aria-sort ${after}, antes ${info.sort})`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  if ((await until(page, "!document.querySelector('.ref-modal').open")) === null) problems.push(late('cabeçalho com marca: Esc não fechou o diálogo'));
  const enterWant = await expectedRows(dirOf(flip(after)));
  // Teclado: da marca, o Tab vai ao botão do mesmo cabeçalho; o Enter nele inverte a ordem.
  await page.eval(`${sel}.querySelector('.ref').focus({ preventScroll: true })`);
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
  }
  const onButton = await page.eval(`document.activeElement === ${sel}.querySelector('.ord-btn')`);
  if (!onButton) problems.push(`cabeçalho com marca: o Tab da marca não foi ao botão (${await page.eval('document.activeElement?.outerHTML.slice(0, 120)')})`);
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' ? { text: '\r' } : {}) });
  }
  await new Promise((r) => setTimeout(r, 100));
  const flipped = await page.eval(`${sel}.getAttribute('aria-sort')`);
  if (flipped !== flip(after)) problems.push(`cabeçalho com marca: o Enter no botão não inverteu (aria-sort ${flipped})`);
  if (JSON.stringify(await rows()) !== JSON.stringify(enterWant)) problems.push('cabeçalho com marca: o Enter no botão não ordenou as linhas como o site atual');
  if (await page.eval("document.querySelector('.ref-modal').open")) problems.push('cabeçalho com marca: o Enter no botão abriu o diálogo');
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  return problems;
}

async function checkCards(page, rel) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('main .ref')"))) {
    if (rel.startsWith('regras/') && !CHAPTERS_WITHOUT_TERMS.includes(rel)) {
      problems.push('capítulo sem nenhum termo do glossário marcado');
    }
    return problems;
  }
  pagesWithTerms++;
  // O primeiro termo que aparece na tela, fora do nome de um traço da ficha:
  // ali o clique abre o modal do traço, não o do glossário (como no site
  // atual; `checkSheetTraitModal`). Na ficha é o "Mana" dos vitais, que só
  // aparecem no celular; no desktop, o "Virtudes" do detalhe do XP.
  await page.eval("(() => { const a = [...document.querySelectorAll('main .ref')].find((e) => e.getClientRects().length && !e.closest('.trow .nm')); a?.setAttribute('data-p2-ref', ''); return true; })()");
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  const pop = () => page.eval("document.querySelector('.ref-pop b')?.textContent ?? null");
  // Espera o cartão mostrar `want` (o nome, ou null para fechado), até 2 s.
  const popIs = async (want) => {
    for (let i = 0; i < 20; i++) {
      if ((await pop()) === want) return true;
      await new Promise((ok) => setTimeout(ok, 100));
    }
    return false;
  };
  const name = await page.eval(`(() => {
    const a = document.querySelector('[data-p2-ref]');
    const data = JSON.parse(document.getElementById('ref-data').textContent);
    return data.find((d) => d.id === a.dataset.ref && (d.via ?? 'ref') === 'ref')?.name ?? null;
  })()`);
  // Mouse: passar por cima abre; sair fecha.
  const rect = await stableCenter(page, '[data-p2-ref]');
  // A rolagem fecha o cartão (como no site atual): espera o evento de
  // rolagem do scrollIntoView passar antes de mover o mouse.
  await settleScroll(page);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: rect.x, y: rect.y });
  if (!(await popIs(name))) problems.push(`o cartão não abriu pelo mouse (esperava ${name}, veio ${await pop()})`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  if (!(await popIs(null))) problems.push('o cartão não fechou ao tirar o mouse');
  // Teclado: o foco abre; Esc fecha.
  await page.eval("document.querySelector('[data-p2-ref]').focus({ preventScroll: true })");
  if (!(await popIs(name))) problems.push('o cartão não abriu pelo foco');
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  if (!(await popIs(null))) problems.push('Esc não fechou o cartão');
  // Clique: abre o diálogo do termo; Esc fecha.
  if (!(await click(page, '[data-p2-ref]'))) {
    problems.push('sem termo para clicar');
    return problems;
  }
  const opened = await until(page, `document.querySelector('.ref-modal').open && document.querySelector('.ref-modal .rm-head b')?.textContent === ${JSON.stringify(name)}`);
  const modal = await page.eval("({ open: document.querySelector('.ref-modal').open, name: document.querySelector('.ref-modal .rm-head b')?.textContent ?? null, url: location.href })");
  if (opened === null) problems.push(late(`o clique não abriu o diálogo do termo ${name} (${JSON.stringify(modal)})`));
  // O ponteiro ficou em cima do termo clicado: ao fechar o diálogo, o
  // navegador manda um mouseover para ele, e o cartão reabriria depois do Esc
  // seguinte. Tira o ponteiro de cima antes.
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  if ((await until(page, "!document.querySelector('.ref-modal').open")) === null) problems.push(late('Esc não fechou o diálogo'));
  // Fechar o diálogo devolve o foco ao termo, e o foco abre o cartão de novo
  // (como no site atual); mais um Esc fecha, para o passo seguinte achar a
  // tela limpa. Antes, espera o foco voltar.
  for (let i = 0; i < 20; i++) {
    if (await page.eval("document.activeElement?.classList.contains('ref') ?? false")) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  // Com as outras abas trabalhando, o cartão pode reabrir depois do Esc:
  // espera ele reabrir (até 1 s) antes de fechar.
  for (let i = 0; i < 10; i++) {
    if (await page.eval("!!document.querySelector('.ref-pop')")) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  if (!(await popIs(null))) problems.push('Esc não fechou o cartão depois do diálogo');
  // Nenhuma marca (nem outro botão) dentro de link, na página viva, depois
  // das ilhas (tarefa 061: o termo dentro de link fica como texto; a
  // conferência do dist, botao-em-link.mjs, olha o HTML gravado).
  const inLink = await page.eval("[...document.querySelectorAll('main a[href] :is(.ref, button, [role=button])')].slice(0, 3).map((x) => x.closest('a').getAttribute('href') + ': ' + x.outerHTML.slice(0, 120))");
  if (inLink.length) problems.push(`botão dentro de link: ${JSON.stringify(inLink)}`);
  return problems;
}

async function checkToc(page) {
  const problems = [];
  const has = await page.eval("!!document.getElementById('otp')");
  if (!has) return problems;
  // O ponteiro sai de cima do texto (o passo anterior o deixou sobre um termo),
  // e o cartão do termo fecha (até 3 s; se não fechar, o estado abaixo mostra).
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  await until(page, "!document.querySelector('.ref-pop')");
  // No alto, o botão volta (a ilha tira o `otp-hidden` no evento de rolagem) e
  // sobe de baixo da tela com uma transição. A página fechou um diálogo no
  // passo anterior, e a rolagem que ela devolve pode chegar depois da subida e
  // descer a página de novo, escondendo o botão: sobe, espera parar, e se não
  // ficou no alto sobe de novo (até 3 vezes); então espera o botão à mostra e
  // recebendo o clique no meio dele (até 5 s).
  const fabReady = `(() => {
    const f = document.getElementById('otp-fab');
    if (f.classList.contains('otp-hidden')) return false;
    const r = f.getBoundingClientRect();
    return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('#otp-fab') === f;
  })()`;
  let fabAt = null;
  for (let k = 0; k < 3 && fabAt === null; k++) {
    await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
    await settleScroll(page);
    if (!(await page.eval('scrollY === 0'))) continue;
    fabAt = await until(page, fabReady, 5000);
  }
  const fabState = await page.eval(`(() => {
    const f = document.getElementById('otp-fab');
    const r = f.getBoundingClientRect();
    const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
    return {
      cls: f.className, top: top ? top.outerHTML.slice(0, 80) : null, pop: !!document.querySelector('.ref-pop'), dialog: document.querySelector('.ref-modal')?.open ?? null,
      rect: [r.x, r.y, r.width, r.height].map(Math.round), tela: [innerWidth, innerHeight], foco: document.hasFocus(), visivel: document.visibilityState,
    };
  })()`);
  if (fabAt === null) {
    problems.push(late(`o botão do "Nesta página" não ficou à mostra no alto da página (${JSON.stringify(fabState)})`, 5000));
    return problems;
  }
  if (!(await click(page, '#otp-fab'))) return ['sem o botão do "Nesta página"'];
  if ((await until(page, "document.getElementById('otp').open")) === null) {
    problems.push(late(`o "Nesta página" não abriu (antes do clique: ${JSON.stringify(fabState)})`));
  }
  const id = await page.eval("document.querySelector('#otp-panel a')?.dataset.id ?? null");
  // A ilha do sumário segura a âncora com temporizadores de 0 a 1500 ms,
  // marcados no evento `hashchange` (`hold_anchor`, em toc.rs), que chega
  // depois do clique. Um ouvinte do mesmo evento, posto depois do da ilha,
  // marca um temporizador de 1500 ms que roda depois do último dela (a ordem
  // dos temporizadores no HTML, como na tarefa 058): `checkTables` espera
  // ele. Marcar no clique, antes do evento, deixava o último da ilha para
  // depois (tarefa 063: a página rolava de volta entre a subida até o
  // cabeçalho da tabela e o clique nele).
  await page.eval(`(() => {
    window.__p2tocHold = decodeURIComponent(location.hash) === ${JSON.stringify(`#${id}`)}
      ? Promise.resolve(true)
      : new Promise((ok) => addEventListener('hashchange', () => setTimeout(() => ok(true), 1500), { once: true }));
    return true;
  })()`);
  if (!(await click(page, '#otp-panel a'))) {
    problems.push('sem título no "Nesta página"');
  } else {
    const went = await until(page, `!document.getElementById('otp').open && decodeURIComponent(location.hash) === ${JSON.stringify(`#${id}`)}`);
    const after = await page.eval("({ open: document.getElementById('otp').open, hash: decodeURIComponent(location.hash) })");
    if (went === null) problems.push(late(`escolher um título não levou a ele (${JSON.stringify(after)})`));
  }
  return problems;
}

async function checkFilter(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('[data-ef]')"))) return problems;
  const state = () => page.eval(`({
    visible: [...document.querySelectorAll('tr[data-arma]')].filter((r) => r.style.display !== 'none').length,
    total: document.querySelectorAll('tr[data-arma]').length,
    count: document.querySelector('.ef-count')?.textContent ?? null,
    hiddenBlocks: [...document.querySelectorAll('[data-bloco]')].filter((b) => b.hidden).length,
  })`);
  let s = await state();
  if (s.visible !== s.total || s.count !== `${s.total} armas`) problems.push(`filtro, ao abrir: ${JSON.stringify(s)}`);
  // Busca pelo teclado: digitar "adaga" no campo.
  await page.eval("document.querySelector('[data-ef=\"q\"]').focus({ preventScroll: true })");
  const expected = await page.eval("[...document.querySelectorAll('tr[data-arma]')].filter((r) => r.dataset.txt.includes('adaga')).length");
  await page.send('Input.insertText', { text: 'adaga' });
  if ((await untilTrue(async () => { s = await state(); return s.visible === expected && s.count === `${expected} arma${expected === 1 ? '' : 's'}`; })) === null) {
    problems.push(late(`filtro pela busca: ${JSON.stringify(s)} (esperava ${expected})`));
  }
  // Limpa a busca e marca a classe "distancia" pelo mouse: a tabela de corpo a corpo some.
  await page.eval("(() => { const q = document.querySelector('[data-ef=\"q\"]'); q.value = ''; q.dispatchEvent(new Event('input')); return true; })()");
  const ranged = await page.eval("document.querySelectorAll('tr[data-arma][data-classe=\"distancia\"]').length");
  if (!(await click(page, '[data-ef="classe"][value="distancia"]'))) problems.push('sem a caixa da classe Distância');
  if ((await untilTrue(async () => { s = await state(); return s.visible === ranged && s.hiddenBlocks === 1; })) === null) {
    problems.push(late(`filtro pela classe: ${JSON.stringify(s)} (esperava ${ranged} e um bloco escondido)`));
  }
  await click(page, '[data-ef="classe"][value="distancia"]');
  return problems;
}

async function checkShapes(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('[data-formas]')"))) return problems;
  const title = () => page.eval("document.querySelector('.formas-pop .formas-tit')?.textContent ?? null");
  const until = async (want) => {
    for (let i = 0; i < 20; i++) {
      if ((await title()) === want) return true;
      await new Promise((ok) => setTimeout(ok, 100));
    }
    return false;
  };
  // Pelo mouse, no rótulo de Volume (toda página com o cartão das formas tem
  // um). Desde a cópia 0f0c6e3e a Área saiu da tabela dos graus de
  // artes/regras (nenhum Efeito a declara mais), e lá o único rótulo é o de
  // Volume, como no site atual: a Área de volta nessa página é diferença da
  // fonte, e a prova a aponta. A página de teste das ilhas tem os dois de
  // propósito.
  if (await page.eval("location.pathname.endsWith('/artes/regras/') && !!document.querySelector('[data-formas=\"area\"]')")) problems.push('artes/regras: o rótulo da Área voltou ao cartão das formas (saiu da fonte em 0f0c6e3e)');
  const rect = await stableCenter(page, '[data-formas="volume"]');
  // A rolagem do stableCenter fecharia o cartão logo depois de abrir pelo
  // mouse (como no site atual): espera a página parar de rolar.
  await settleScroll(page);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: rect.x, y: rect.y });
  if (!(await until('Volume'))) problems.push('o cartão das formas não abriu pelo mouse (rótulo de Volume)');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  if (!(await until(null))) problems.push('o cartão das formas não fechou ao tirar o mouse');
  // Teclado: um botão de prova logo antes do primeiro rótulo de Volume; o Tab
  // a partir dele chega ao rótulo e abre o cartão; Esc fecha.
  // O rótulo vem para o meio da tela antes. Se ele estivesse fora da tela, o
  // foco do Tab rolaria a página até ele (com rolagem suave, uns 400 ms), e a
  // rolagem fecha o cartão logo depois de abrir: era a falha que aparecia às
  // vezes, conforme onde o passo do mouse tinha deixado a página.
  await page.eval(`(() => {
    const label = [...document.querySelectorAll('[data-formas="volume"]')].find((e) => e.offsetParent) ?? document.querySelector('[data-formas="volume"]');
    label.scrollIntoView({ block: 'center', behavior: 'instant' });
    const probe = document.createElement('button');
    probe.id = 'tab-probe';
    label.before(probe);
    probe.focus({ preventScroll: true });
    return true;
  })()`);
  // Uma rolagem atrasada (do passo do mouse, ou a de cima) fecharia o cartão
  // logo depois de abrir: espera a página ficar 400 ms sem rolar antes do Tab.
  await settleScroll(page);
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
  }
  await page.eval("document.getElementById('tab-probe').remove()");
  if (!(await until('Volume'))) {
    const state = await page.eval("({ active: (document.activeElement?.className || document.activeElement?.tagName) + ': ' + (document.activeElement?.textContent ?? '').slice(0, 30), pop: !!document.querySelector('.formas-pop'), title: document.querySelector('.formas-pop .formas-tit')?.textContent ?? null, scrolls: window.__scrolls })");
    problems.push(`o Tab não abriu o cartão das formas no rótulo de Volume: ${JSON.stringify(state)}`);
  }
  // E fica aberto: o fechamento que o elemento anterior agendou ao perder o
  // foco não vale para o rótulo que o recebeu.
  await new Promise((ok) => setTimeout(ok, 600));
  if ((await title()) !== 'Volume') problems.push('o cartão das formas aberto pelo Tab fechou sozinho');
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  }
  if (!(await until(null))) problems.push('Esc não fechou o cartão das formas');
  problems.push(...(await checkShapesScroll(page, title, until)));
  return problems;
}

/**
 * O cartão das formas e a rolagem: o Tab até um rótulo fora da tela rola a
 * página até ele, e o cartão fica aberto; a roda do mouse fecha (o leitor
 * rolou), e fecha também o cartão aberto pelo mouse.
 */
async function checkShapesScroll(page, title, until) {
  const problems = [];
  const far = await page.eval(`(() => {
    window.scrollTo({ top: 0, behavior: 'instant' });
    const label = [...document.querySelectorAll('[data-formas]')].find((e) => e.offsetParent && e.getBoundingClientRect().top > innerHeight * 1.5);
    if (!label) return null;
    const probe = document.createElement('button');
    probe.id = 'tab-probe';
    label.before(probe);
    probe.focus({ preventScroll: true });
    return label.dataset.formas === 'area' ? 'Área' : 'Volume';
  })()`);
  if (!far) return problems;
  await settleScroll(page);
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
  }
  await page.eval("document.getElementById('tab-probe').remove()");
  if (!(await until(far))) problems.push('o Tab até um rótulo fora da tela não abriu o cartão das formas');
  // O foco rola a página até o rótulo, com rolagem suave. Com a máquina
  // ocupada, essa rolagem começava a até 1,2 s do Tab e ainda corria quando a
  // roda chegava: a animação levava a página ao destino dela, a roda não
  // rolava nada depois disso, e o cartão (que pela R37 só fecha com rolagem
  // do leitor) ficava aberto (tarefa 059). Espera o rótulo na tela e a página
  // 400 ms sem rolar; o cartão continua aberto depois.
  try {
    await page.waitFor("(() => { const e = document.activeElement; if (!e || !e.matches('[data-formas]')) return false; const r = e.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()", 10000);
  } catch {
    problems.push('o foco do Tab não trouxe o rótulo das formas para a tela em 10 s');
  }
  await settleScroll(page);
  if ((await title()) !== far) problems.push('a rolagem causada pelo foco fechou o cartão das formas');
  // O leitor rola com a roda: fecha.
  // Diagnóstico da tarefa 059: tirar junto com o diagnóstico da tarefa 056, quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir: se nenhuma falha da P2 anotada no registro se repetir até 20/12/2026, sai o PR que tira os dois.
  // Antes da roda: a rolagem, quanto falta até o fim, o que está sob o ponto
  // (e se rola por conta própria); depois: as rolagens (de quem) e as rodas
  // que chegaram. Entra na mensagem se o cartão não fechar.
  await page.eval(`(() => { const d = ${P2_DESC}; const el = document.elementFromPoint(640, 450); let own = null; for (let e = el; e && e !== document.documentElement; e = e.parentElement) { const s = getComputedStyle(e); if (/(auto|scroll)/.test(s.overflowY) && e.scrollHeight > e.clientHeight) { own = d(e) + ' ' + e.scrollTop + '/' + (e.scrollHeight - e.clientHeight); break; } }
    const pop = document.querySelector('.formas-pop'); const r = pop && pop.getBoundingClientRect();
    const w = window.__p2wheel = { antes: { scrollY: Math.round(scrollY), max: Math.round(document.documentElement.scrollHeight - innerHeight), ponto: d(el), rolavel: own, cartao: r ? [Math.round(r.top), Math.round(r.bottom)] : null }, t0: performance.now(), rolagens: [], rodas: [] };
    const on = (e) => { if (w.rolagens.length < 20) w.rolagens.push([Math.round(performance.now() - w.t0), e.target === document ? 'document' : d(e.target), Math.round(scrollY)]); };
    const wh = (e) => { if (w.rodas.length < 5) w.rodas.push([Math.round(performance.now() - w.t0), d(e.target), e.defaultPrevented]); };
    addEventListener('scroll', on, true); addEventListener('wheel', wh, true);
    w.off = () => { removeEventListener('scroll', on, true); removeEventListener('wheel', wh, true); };
    return true; })()`).catch(() => {});
  // Gira para o lado que tem espaço (no fim da página, a roda para baixo não
  // rolaria), e confere que o cartão fechou porque a página rolou.
  const [y0, room] = await page.eval('[Math.round(scrollY), Math.round(document.documentElement.scrollHeight - innerHeight - scrollY)]');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 640, y: 450, deltaX: 0, deltaY: room >= 300 ? 300 : -300 });
  const closed = await until(null);
  const moved = (await page.eval('Math.round(scrollY)')) !== y0;
  if (!closed || !moved) {
    const w = await page.eval('(() => { const w = window.__p2wheel; w?.off?.(); return w ? { antes: w.antes, depois: Math.round(scrollY), rolagens: w.rolagens, rodas: w.rodas } : null; })()').catch(() => null);
    const what = !moved && !closed ? 'a roda do mouse não rolou a página (o cartão das formas aberto pelo Tab ficou aberto, como na R37)'
      : !moved ? 'o cartão das formas aberto pelo Tab fechou com a roda sem a página rolar'
        : 'a página rolou com a roda e o cartão das formas aberto pelo Tab não fechou';
    problems.push(`${what}: ${JSON.stringify(w)}`);
  } else {
    const w = await page.eval('(() => { const w = window.__p2wheel; w?.off?.(); return w ? { antes: w.antes, depois: Math.round(scrollY), rolagens: w.rolagens.length, rodas: w.rodas.length } : null; })()').catch(() => null);
    if (process.env.P2_CLICK_LOG) console.log(`roda nas formas: ${JSON.stringify(w)}`);
  }
  await page.eval('(() => { document.activeElement?.blur(); return true; })()');
  // Pelo mouse: abre ao passar e a roda fecha.
  const rect = await stableCenter(page, '[data-formas]');
  await settleScroll(page);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: rect.x, y: rect.y });
  let opened = false;
  for (let i = 0; i < 20 && !opened; i++) {
    opened = (await title()) !== null;
    if (!opened) await new Promise((ok) => setTimeout(ok, 100));
  }
  if (!opened) problems.push('o cartão das formas não abriu pelo mouse (rolagem)');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: rect.x, y: rect.y, deltaX: 0, deltaY: 300 });
  if (!(await until(null))) problems.push('rolar com o mouse não fechou o cartão das formas');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  return problems;
}

/**
 * Recarrega e espera a página nova hidratar (e não a velha, ainda na tela).
 * O navegador restaura a rolagem de antes do recarregar depois do load, e
 * com a rolagem suave da página isso vira uma animação de meio segundo que
 * chegava no meio da conferência seguinte (no CI, o aperto caiu na bolinha e
 * o soltar, com a página 935 px adiante, em outro elemento). Voltar ao topo
 * antes não basta (medido: 2 de 3 recargas restauraram mesmo assim); a prova
 * desliga a restauração (`scrollRestoration = 'manual'`), que ela não confere.
 */
async function reloadAndWait(page) {
  await page.eval("(() => { history.scrollRestoration = 'manual'; window.scrollTo(0, 0); window.__old = true; location.reload(); return true; })()");
  const ready = `!window.__old && document.readyState === 'complete' && ${HYDRATED}`;
  for (let i = 0; i < 300; i++) {
    // No meio da troca de documento, a avaliação pode falhar: tenta de novo.
    if (await page.eval(ready).catch(() => false)) return sheetDrawn(page);
    await new Promise((ok) => setTimeout(ok, 100));
  }
  throw new Error('a página recarregada não hidratou em 30 s');
}

/**
 * Na ficha, espera a própria ficha desenhar: a marca das ilhas vem do seletor
 * de tema, e a ficha desenha depois dela (medido: 70 a 330 ms depois, nos
 * dois builds, e o desenho desloca a página). O sinal é o seletor de raça,
 * que só a ficha preenche. Fora da ficha, não espera nada.
 */
async function sheetDrawn(page) {
  // o seletor de raça é só da ficha (os catálogos `ficha-regras` podem vir em outra página); a ficha salva
  // (`personagem/`) só desenha quando a ficha chega do banco: quem espera é a entrada dela
  if (!(await page.eval("!!document.getElementById('raca-sel') && !document.querySelector('[data-ficha=salva]')").catch(() => false))) return;
  try {
    await page.waitFor("document.querySelectorAll('#raca-sel option').length > 0", 10000);
  } catch {
    throw new Error('a ficha não desenhou em 10 s depois da marca das ilhas');
  }
}

/**
 * Espera a expressão `expr` ficar verdadeira na página, até `ms`. Devolve os
 * ms que levou, ou null se não chegou no prazo: quem chama diz no problema o
 * que faltou e o prazo (`late`). Troca as esperas fixas que liam o estado
 * logo depois de um evento (tarefa 061): a leitura sai assim que o estado
 * chega, e não antes nem muito depois.
 */
async function until(page, expr, ms = 3000) {
  const started = Date.now();
  for (;;) {
    if (await page.eval(expr).catch(() => false)) return noteWait(page, started, false);
    if (Date.now() - started >= ms) return noteWait(page, started, true);
    await new Promise((ok) => setTimeout(ok, 25));
  }
}

/**
 * Soma na aba o tempo de `until` e de `settleScroll`, e conta as esperas que
 * foram até o limite (tarefa 063): a linha da página mostra
 * `esperas N ms (K no limite)`. Devolve o que `until` devolve.
 */
function noteWait(page, started, expired) {
  const w = (page.waits ??= { ms: 0, expired: 0 });
  const took = Date.now() - started;
  w.ms += took;
  if (expired) w.expired++;
  return expired ? null : took;
}

/**
 * Como `until`, com a condição do lado da prova: `test` lê o estado (pode
 * guardar a última leitura para a mensagem) e diz se ele já chegou.
 */
async function untilTrue(test, ms = 3000) {
  const started = Date.now();
  for (;;) {
    if (await test()) return Date.now() - started;
    if (Date.now() - started >= ms) return null;
    await new Promise((ok) => setTimeout(ok, 25));
  }
}

/** O texto do problema quando `until` não chegou: o que faltou e o prazo. */
function late(what, ms = 3000) {
  return `${what}: não chegou em ${ms} ms`;
}

/** Espera a página ficar 400 ms sem evento de rolagem (até 3 s). */
async function settleScroll(page) {
  // O evento de rolagem chega no quadro seguinte ao `scrollIntoView` (ou
  // depois, com a máquina ocupada): o relógio começa quando o ouvinte entra,
  // para "nenhuma rolagem ainda" não contar como "400 ms sem rolar".
  await page.eval("(() => { if (!window.__scrolls) { window.__scrolls = { n: 0, at: performance.now() }; addEventListener('scroll', () => { window.__scrolls.n++; window.__scrolls.at = performance.now(); }, true); } return true; })()");
  // Da segunda vez em diante o relógio já vem da rolagem anterior, e a do
  // scrollIntoView de agora ainda não chegou (ela sai no próximo quadro): sem
  // esperar o quadro, a conta dava "400 ms sem rolar" na hora, o hover vinha
  // antes da rolagem e a rolagem fechava o cartão logo depois de abrir. Dois
  // quadros entregam a rolagem pendente (até 3 s, se o quadro demorar).
  const started = Date.now();
  await page.eval('new Promise((ok) => { const t = setTimeout(() => ok(false), 3000); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(t); ok(true); })); })');
  for (let i = 0; i < 30; i++) {
    const quiet = await page.eval("performance.now() - (window.__scrolls.at ?? 0) > 400");
    if (quiet) return void noteWait(page, started, false);
    await new Promise((ok) => setTimeout(ok, 100));
  }
  noteWait(page, started, true);
}

async function checkBackToTop(page) {
  const problems = [];
  if (!(await page.eval("!!document.getElementById('topo-btn')"))) return problems;
  const hidden = () => page.eval("document.getElementById('topo-btn').hidden");
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  // O botão só se esconde no evento de rolagem, que chega no quadro seguinte;
  // com as outras abas trabalhando, isso passava dos 200 ms fixos de antes
  // (tarefa 060: 3 de 60 em artes/regras). Espera o quadro e a página quieta.
  await settleScroll(page);
  if (!(await hidden())) problems.push('o voltar ao topo aparece no alto da página');
  await page.eval("window.scrollTo({ top: innerHeight * 2.5, behavior: 'instant' })");
  // O evento de rolagem chega no quadro seguinte, que demora com as outras
  // abas trabalhando: espera até 3 s.
  for (let i = 0; i < 30 && (await hidden()); i++) await new Promise((ok) => setTimeout(ok, 100));
  if (await hidden()) problems.push('o voltar ao topo não apareceu depois de duas telas');
  await page.eval("history.replaceState(null, '', location.pathname + '#algum-lugar')");
  if (!(await click(page, '#topo-btn'))) problems.push('sem o botão de voltar ao topo');
  for (let i = 0; i < 30 && (await page.eval('scrollY')) > 0; i++) await new Promise((ok) => setTimeout(ok, 100));
  const after = await page.eval("({ y: scrollY, hash: location.hash })");
  if (after.y > 0 || after.hash !== '') problems.push(`o voltar ao topo não levou ao alto sem a âncora: ${JSON.stringify(after)}`);
  return problems;
}

async function checkBookmarks(page, rel) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('main .ref')"))) return problems;
  // O primeiro termo que aparece na tela (como em `checkCards`).
  await page.eval("(() => { const a = [...document.querySelectorAll('main .ref')].find((e) => e.getClientRects().length); a?.setAttribute('data-p2-ref', ''); return true; })()");
  const id = await page.eval("document.querySelector('[data-p2-ref]').dataset.ref");
  const here = await page.eval('location.pathname');
  // O ponteiro sai de cima do texto, e a página sobe ao alto. A rolagem fecha o
  // cartão, e o evento dela chega um quadro depois: espera a página parar e o
  // cartão sair (até 3 s) antes de abrir.
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  await settleScroll(page);
  if ((await until(page, "!document.querySelector('.ref-pop')")) === null) {
    problems.push(late('fixados: o cartão do termo não fechou depois de subir ao alto'));
  }
  // O termo pode já estar com o foco (o passo do cartão o deixou assim), e
  // focar de novo não dispara o evento: tira o foco antes.
  await page.eval("(() => { document.activeElement?.blur(); document.querySelector('[data-p2-ref]').focus({ preventScroll: true }); return true; })()");
  // Sem fixados, o índice dos fixados não é baixado.
  const fetched = "performance.getEntriesByType('resource').some((e) => e.name.endsWith('/ref-index.json'))";
  if (await page.eval(fetched)) problems.push('o ref-index.json foi baixado sem nenhum termo fixado');
  let name = null;
  for (let i = 0; i < 20 && !name; i++) {
    name = await page.eval("document.querySelector('.ref-pop b')?.textContent ?? null");
    if (!name) await new Promise((ok) => setTimeout(ok, 100));
  }
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key: 'f', code: 'KeyF', windowsVirtualKeyCode: 70, ...(type === 'keyDown' ? { text: 'f' } : {}) });
  }
  // O painel baixa o índice (`ref-index.json`) no primeiro fixado: espera.
  for (let i = 0; i < 30 && !(await page.eval("!!document.querySelector('#consulta .cs-card')")); i++) {
    await new Promise((ok) => setTimeout(ok, 100));
  }
  if (!(await page.eval(fetched))) problems.push('o ref-index.json não foi baixado ao fixar o primeiro termo');
  const panel = await page.eval(`({
    names: [...document.querySelectorAll('#consulta .cs-card b')].map((b) => b.textContent),
    pinned: !!document.querySelector('main .ref.ref-pinned'),
    stored: sessionStorage.getItem('centelha:consulta'),
  })`);
  if (!name || !panel.names.includes(name) || !panel.pinned) problems.push(`a tecla f não fixou o termo no painel: ${JSON.stringify({ name, ...panel })}`);
  if (!(await click(page, '#consulta .cs-x'))) problems.push('sem o ✕ no painel dos fixados');
  let after;
  if ((await untilTrue(async () => { after = await page.eval("({ panel: !!document.getElementById('consulta'), stored: sessionStorage.getItem('centelha:consulta') })"); return !after.panel && after.stored === '[]'; })) === null) {
    problems.push(late(`o ✕ não tirou o termo do painel: ${JSON.stringify(after)}`));
  }
  // Num capítulo só (é lento): o download que falha tenta de novo no próximo
  // fixado, e a página aberta já com um fixado na sessão mostra o painel.
  if (rel !== 'regras/combate/') return problems;
  if ((await page.eval('location.pathname')) !== here) {
    problems.push(`o teste dos fixados saiu da página: ${await page.eval('location.href')}`);
    return problems;
  }
  const pin = (list) => page.eval(`(() => { sessionStorage.setItem('centelha:consulta', '${JSON.stringify(list)}'); dispatchEvent(new Event('rs:consulta')); return true; })()`);
  const cards = () => page.eval("document.querySelectorAll('#consulta .cs-card').length");
  const waitCards = async (n) => {
    for (let i = 0; i < 30 && (await cards()) !== n; i++) await new Promise((ok) => setTimeout(ok, 100));
    return cards();
  };
  await page.send('Network.enable');
  await page.send('Network.setBlockedURLs', { urls: ['*ref-index.json'] });
  await reloadAndWait(page);
  await pin([`termo:${id}`]);
  await new Promise((ok) => setTimeout(ok, 500));
  if ((await cards()) !== 0) problems.push('o painel apareceu sem o índice');
  await page.send('Network.setBlockedURLs', { urls: [] });
  await pin([`termo:${id}`]);
  if ((await waitCards(1)) !== 1) problems.push('depois de uma falha, o painel não baixou o índice de novo');
  // Abrir a página já com o fixado na sessão.
  await reloadAndWait(page);
  if ((await waitCards(1)) !== 1) problems.push('a página aberta com um fixado na sessão não mostrou o painel');
  await pin([]);
  if ((await waitCards(0)) !== 0) problems.push('o painel não sumiu ao esvaziar a lista');
  return problems;
}

async function checkTabsMounted(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('.ef-aba')"))) return problems;
  const s = await page.eval(`({
    titles: [...document.querySelectorAll('.ef-grupo-tit, .ef-grupo-sub')].every((e) => e.hidden),
    groups: [...document.querySelectorAll('.ef-grupo')].map((g) => g.dataset.cat + ':' + (g.hidden ? 'oculto' : 'visivel')).join(' '),
    open: [...document.querySelectorAll('details.ef-bloco')].every((d) => d.open),
    selected: document.querySelector('.ef-aba[aria-selected="true"]')?.dataset.aba ?? null,
  })`);
  if (!s.titles || s.groups !== 'elemental:visivel universal:oculto' || !s.open || s.selected !== 'elemental') {
    problems.push(`abas dos Efeitos, ao montar na tela larga: ${JSON.stringify(s)}`);
  }
  return problems;
}

async function checkEffectTabs(page, url, contentBefore, newPage, opened) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('.ef-aba')"))) return problems;
  const group = () => page.eval("[...document.querySelectorAll('.ef-grupo')].filter((g) => !g.hidden).map((g) => g.dataset.cat).join(' ')");
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  if (!(await click(page, '.ef-aba[data-aba="universal"]'))) problems.push('sem a aba das universais');
  if ((await group()) !== 'universal') problems.push(`a aba das universais não trocou o grupo: ${await group()}`);
  await click(page, '.ef-aba[data-aba="elemental"]');
  if ((await group()) !== 'elemental') problems.push(`a aba das elementais não voltou: ${await group()}`);
  // A âncora de um Efeito do outro grupo troca de aba, abre o bloco e rola até ele.
  const target = await page.eval("document.querySelector('.ef-grupo[data-cat=\"universal\"] .efeito')?.id ?? null");
  if (!target) {
    problems.push('sem cartão de Efeito nas universais');
    return problems;
  }
  await page.eval(`(() => { document.querySelector('details.ef-bloco:has(#${target})').open = false; location.hash = '${target}'; return true; })()`);
  let st = null;
  for (let i = 0; i < 20; i++) {
    st = await page.eval(`(() => {
      const t = document.getElementById('${target}');
      const r = t.getBoundingClientRect();
      return { group: [...document.querySelectorAll('.ef-grupo')].filter((g) => !g.hidden).map((g) => g.dataset.cat).join(' '),
        open: t.closest('details').open, top: Math.round(r.top), inView: r.top >= -2 && r.top < innerHeight };
    })()`);
    if (st.group === 'universal' && st.open && st.inView) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  if (st.group !== 'universal' || !st.open || !st.inView) problems.push(`a âncora ${target} não abriu o Efeito: ${JSON.stringify(st)}`);
  // Troca de largura: no celular os blocos abrem fechados, sem descasamento.
  // A aba do celular sai do contexto da página (armazenamento isolado, foco
  // emulado) e fecha junto se a prova parar.
  const phone = await newPage();
  const errors = [];
  phone.on('Runtime.consoleAPICalled', (p) => { if (['error', 'warning'].includes(p.type)) errors.push(p.args.map((a) => a.value ?? a.description ?? '').join(' ')); });
  phone.on('Runtime.exceptionThrown', (p) => errors.push(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text));
  await phone.send('Page.enable');
  await phone.send('Runtime.enable');
  await phone.send('Emulation.setDeviceMetricsOverride', PHONE);
  await phone.goto(url);
  try {
    await phone.waitFor(HYDRATED, 30000);
    await new Promise((ok) => setTimeout(ok, 150));
    const m = await phone.eval(`({
      closed: [...document.querySelectorAll('details.ef-bloco')].every((d) => !d.open),
      content: document.querySelector('main').textContent,
    })`);
    if (!m.closed) problems.push('no celular, os blocos dos Efeitos não abriram fechados');
    if (m.content !== contentBefore) problems.push(`no celular, o textContent mudou na hidratação:\n${firstDiff(contentBefore, m.content)}`);
    if (errors.length) problems.push(`no celular, o console falou: ${errors.join(' | ')}`);
  } catch (e) {
    problems.push(`no celular, as ilhas não hidrataram: ${e.message}`);
  }
  await phone.close();
  opened.splice(opened.indexOf(phone), 1);
  return problems;
}

async function checkTechniqueFilter(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('.tec-row')"))) return problems;
  const state = () => page.eval(`({
    shown: [...document.querySelectorAll('.tec-row')].filter((r) => r.style.display !== 'none').length,
    total: document.querySelectorAll('.tec-row').length,
    count: document.querySelector('[data-f="count"]').textContent,
    open: [...document.querySelectorAll('details.tec-grupo')].filter((g) => !g.hidden).every((g) => g.open),
    hiddenGroups: [...document.querySelectorAll('details.tec-grupo')].filter((g) => g.hidden).length,
  })`);
  let s = await state();
  if (s.shown !== s.total || s.count !== `${s.total} Técnicas` || !s.open) problems.push(`Técnicas, ao abrir na tela larga: ${JSON.stringify(s)}`);
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  await page.eval("document.querySelector('[data-f=\"q\"]').focus({ preventScroll: true })");
  const expected = await page.eval("[...document.querySelectorAll('.tec-row')].filter((r) => r.dataset.nome.includes('escudo') || r.dataset.texto.includes('escudo')).length");
  await page.send('Input.insertText', { text: 'escudo' });
  if ((await untilTrue(async () => { s = await state(); return s.shown === expected && expected > 0 && s.count === `${expected} Técnica${expected === 1 ? '' : 's'}` && s.hiddenGroups > 0; })) === null) {
    problems.push(late(`filtro das Técnicas pela busca: ${JSON.stringify(s)} (esperava ${expected})`));
  }
  // O Atributo restringe a lista de Proezas às dele.
  const attr = await page.eval(`(() => {
    const a = document.querySelector('[data-f="atributo"]');
    a.value = a.options[1].value;
    a.dispatchEvent(new Event('change'));
    const opts = [...document.querySelectorAll('[data-f="caminho"] option')].filter((o) => o.dataset.atr);
    return { value: a.value, wrong: opts.filter((o) => !o.hidden && o.dataset.atr !== a.value).length, kept: opts.filter((o) => !o.hidden).length };
  })()`);
  if (attr.wrong || !attr.kept) problems.push(`o Atributo não restringiu as Proezas: ${JSON.stringify(attr)}`);
  if (!(await click(page, '[data-f="clear"]'))) problems.push('sem o Limpar das Técnicas');
  if ((await untilTrue(async () => { s = await state(); return s.shown === s.total && !s.hiddenGroups; })) === null) {
    problems.push(late(`o Limpar das Técnicas não voltou tudo: ${JSON.stringify(s)}`));
  }
  return problems;
}

async function checkArtFilter(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('[data-fa]')"))) return problems;
  const state = () => page.eval(`({
    shown: [...document.querySelectorAll('.arte[data-cat]')].filter((c) => c.style.display !== 'none').map((c) => c.id),
    sections: [...document.querySelectorAll('.arte-sec')].filter((s) => s.style.display !== 'none').length,
    on: document.querySelectorAll('.f-chip.on').length,
  })`);
  const total = await page.eval("document.querySelectorAll('.arte[data-cat]').length");
  await page.eval("window.scrollTo({ top: 0, behavior: 'instant' })");
  await page.eval("document.querySelector('[data-fa=\"q\"]').focus({ preventScroll: true })");
  const expected = await page.eval("[...document.querySelectorAll('.arte[data-cat]')].filter((c) => c.dataset.txt.includes('cura')).map((c) => c.id)");
  await page.send('Input.insertText', { text: 'cura' });
  let s;
  if ((await untilTrue(async () => { s = await state(); return JSON.stringify(s.shown) === JSON.stringify(expected) && expected.length > 0; })) === null) {
    problems.push(late(`filtro das Artes pela busca: ${JSON.stringify(s)} (esperava ${expected})`));
  }
  if (!(await click(page, '#limpar-filtros'))) problems.push('sem o Limpar');
  s = await state();
  if (s.shown.length !== total) problems.push(`o Limpar não voltou tudo: ${s.shown.length} de ${total}`);
  // O título do grupo marca o grupo inteiro: só as universais, e a seção das elementais some.
  if (!(await click(page, '.f-tit[data-grupo="Universais"]'))) problems.push('sem o título das Universais');
  s = await state();
  const universal = await page.eval("[...document.querySelectorAll('.arte[data-cat=\"universal\"]')].map((c) => c.id)");
  if (JSON.stringify(s.shown) !== JSON.stringify(universal) || s.sections !== 1 || s.on !== universal.length) {
    problems.push(`o título das Universais não filtrou o grupo: ${JSON.stringify(s)}`);
  }
  await click(page, '#limpar-filtros');
  // O marcador: ☆ vira ★ e a lista gravada ganha a Arte; outro clique desfaz.
  const id = await page.eval("document.querySelector('.bm').dataset.bm");
  await click(page, '.bm');
  let m = await page.eval("({ text: document.querySelector('.bm').textContent, pressed: document.querySelector('.bm').getAttribute('aria-pressed'), stored: localStorage.getItem('centelha:marcadores') })");
  if (m.text !== '★' || m.pressed !== 'true' || m.stored !== JSON.stringify([id])) problems.push(`o marcador não marcou: ${JSON.stringify(m)}`);
  await click(page, '.bm');
  m = await page.eval("({ text: document.querySelector('.bm').textContent, stored: localStorage.getItem('centelha:marcadores') })");
  if (m.text !== '☆' || m.stored !== '[]') problems.push(`o marcador não desmarcou: ${JSON.stringify(m)}`);
  return problems;
}

async function checkSearch(page, rel) {
  const problems = [];
  // Num capítulo só: precisa do índice do Pagefind no dist/.
  if (rel !== 'regras/combate/' || !(await page.eval("!!document.querySelector('.busca-modal')"))) return problems;
  const fetched = "performance.getEntriesByType('resource').some((e) => e.name.includes('/pagefind/'))";
  if (await page.eval(fetched)) problems.push('a busca baixou o Pagefind sem o leitor abrir a caixa');
  const key = async (k, code, vk, text) => {
    for (const type of ['keyDown', 'keyUp']) {
      await page.send('Input.dispatchKeyEvent', { type, key: k, code, windowsVirtualKeyCode: vk, ...(type === 'keyDown' && text ? { text } : {}) });
    }
  };
  const until = async (expr, ms = 5000) => {
    for (let i = 0; i < ms / 100; i++) {
      // Escolher um resultado troca de página: no meio da troca, a avaliação
      // falha ("target navigated"); tenta de novo.
      if (await page.eval(expr).catch(() => false)) return true;
      await new Promise((ok) => setTimeout(ok, 100));
    }
    return false;
  };
  await page.eval("(() => { document.activeElement?.blur(); window.scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  // A tecla / abre a caixa com o foco no campo.
  await key('/', 'Slash', 191, '/');
  if (!(await until("document.querySelector('.busca-modal').open && document.activeElement === document.querySelector('.busca-entrada')", 2000))) {
    problems.push('a tecla / não abriu a busca com o foco no campo');
    return problems;
  }
  if (!(await until(fetched))) problems.push('abrir a busca não baixou o Pagefind');
  await page.send('Input.insertText', { text: 'iniciativa' });
  if (!(await until("document.querySelectorAll('.busca-res').length > 0", 15000))) {
    problems.push(`a busca por "iniciativa" não trouxe resultado: ${await page.eval("document.querySelector('.busca-msg').textContent")}`);
    return problems;
  }
  const message = await page.eval("document.querySelector('.busca-msg').textContent");
  if (!/^\d+ resultados? para “iniciativa”$/.test(message)) problems.push(`a mensagem da busca: ${message}`);
  // A seta para baixo vai do campo ao primeiro resultado; a de cima volta.
  await key('ArrowDown', 'ArrowDown', 40);
  if (!(await page.eval("document.activeElement === document.querySelector('.busca-lista a')"))) problems.push('a seta para baixo não levou ao primeiro resultado');
  await key('ArrowUp', 'ArrowUp', 38);
  if (!(await page.eval("document.activeElement === document.querySelector('.busca-entrada')"))) problems.push('a seta para cima não voltou ao campo');
  // Esc: com texto no campo de busca, o primeiro Esc limpa o campo (o
  // navegador faz isso no <input type="search">, como no site atual) e o
  // segundo fecha. Aberta pelo botão, o foco volta ao botão.
  await key('Escape', 'Escape', 27);
  if (await page.eval("document.querySelector('.busca-modal').open")) {
    if (!(await until("document.querySelector('.busca-entrada').value === '' && document.querySelectorAll('.busca-res').length === 0", 1000))) {
      problems.push('o primeiro Esc não limpou o campo e os resultados');
    }
    await key('Escape', 'Escape', 27);
  }
  if (!(await until("!document.querySelector('.busca-modal').open", 1000))) problems.push('Esc não fechou a busca');
  if (!(await click(page, '.sidebar .busca-abrir'))) problems.push('sem o botão Buscar da barra lateral');
  if (!(await until("document.querySelector('.busca-modal').open", 1000))) problems.push('o botão Buscar não abriu a caixa');
  await key('Escape', 'Escape', 27);
  await until("!document.querySelector('.busca-modal').open", 1000);
  if (!(await page.eval("document.activeElement === document.querySelector('.sidebar .busca-abrir')"))) problems.push('ao fechar, o foco não voltou ao botão Buscar');
  // Escolher uma seção de um resultado leva à âncora dela.
  await page.eval("document.activeElement?.blur()");
  await key('/', 'Slash', 191, '/');
  await until("document.querySelector('.busca-modal').open", 1000);
  await page.send('Input.insertText', { text: 'iniciativa' });
  await until("document.querySelectorAll('.busca-subs a').length > 0", 15000);
  const target = await page.eval("(() => { const a = [...document.querySelectorAll('.busca-subs a')].find((x) => x.getAttribute('href').includes('#')); if (!a) return null; a.dataset.p2Alvo = ''; return a.getAttribute('href'); })()");
  if (!target) {
    problems.push('nenhum resultado com seção (âncora) para "iniciativa"');
    return problems;
  }
  // O resultado fica num diálogo fixo e quase sempre já está à vista; o foco
  // vem sem rolar mesmo assim, como nos outros (tarefa 065).
  await focusSteady(page, '[data-p2-alvo]');
  await key('Enter', 'Enter', 13, '\r');
  const hash = decodeURIComponent(target.split('#')[1]);
  if (!(await until(`decodeURIComponent(location.hash.slice(1)) === ${JSON.stringify(hash)} && !!document.getElementById(${JSON.stringify(hash)})`, 10000))) {
    problems.push(`escolher ${target} não levou à âncora: ${await page.eval('location.href')}`);
  }
  return problems;
}

// O símbolo da Centelha e a passagem entre os níveis (`p2-simbolo.mjs`).
function checkSheetSymbol(page) {
  return checkSymbol(page, click);
}

// As bolinhas da ficha: clique, setas, teto e piso; o XP e os Derivados
// acompanham; recarregar volta igual.
async function checkSheetDots(page, read) {
  const problems = [];
  const counts = await page.eval("[document.querySelectorAll('#attrs .dots').length, document.querySelectorAll('#power .dots').length, document.querySelectorAll('#attrs .rollv').length, document.querySelectorAll('#derived .derv').length]");
  if (counts.join() !== '9,7,0,16') problems.push(`ficha, bolinhas e Derivados (Atributos, poder, rolar, Derivados): ${counts.join()}`);
  const val = (key) => page.eval(`+document.querySelector('.dots[data-key="${key}"]').getAttribute('aria-valuenow')`);
  const derived = (label) => page.eval(`[...document.querySelectorAll('#derived .derv')].find((r) => r.querySelector('.dl').textContent === ${JSON.stringify(label)})?.querySelector('.dv').textContent ?? null`);
  const key = async (sel, k, code) => {
    await page.eval(`document.querySelector(${JSON.stringify(sel)}).focus({ preventScroll: true })`);
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: k, code: k, windowsVirtualKeyCode: code });
  };
  // Clique: a Destreza vai a 4, o XP sobe e a Esquiva acompanha.
  const s0 = await read();
  const dodge0 = await derived('Defesa (Esquiva)');
  await click(page, '.dots[data-key="destreza"] .dot[data-d="4"]');
  // A Destreza em 4, o XP e a Esquiva acompanhando (até 3 s).
  let s1, dodge1;
  if ((await untilTrue(async () => {
    s1 = await read();
    dodge1 = await derived('Defesa (Esquiva)');
    return (await val('destreza')) === 4 && +s1.spent > +s0.spent && dodge1 !== dodge0;
  })) === null) problems.push(late(`ficha, clique na bolinha: Destreza ${await val('destreza')}, XP ${s0.spent} \u2192 ${s1.spent}, Esquiva ${dodge0} \u2192 ${dodge1}`));
  // Setas: a Vontade sobe uma; a Virtude no piso não desce.
  const will = await val('willpower');
  await key('.dots[data-key="willpower"]', 'ArrowRight', 39);
  const virtue = await page.eval("document.querySelector('.dots[data-kind=\"virtue\"]').dataset.key");
  await key(`.dots[data-key="${virtue}"]`, 'ArrowLeft', 37);
  await key(`.dots[data-key="${virtue}"]`, 'ArrowLeft', 37);
  if ((await val('willpower')) !== will + 1) problems.push(`ficha, seta na Vontade: ${will} \u2192 ${await val('willpower')}`);
  if ((await val(virtue)) !== 1) problems.push(`ficha, a Virtude desceu do piso: ${await val(virtue)}`);
  // O teto: toda régua de Atributo tem tantas bolinhas quanto o maior teto da
  // ficha, e as de cima do teto de cada Atributo vêm marcadas. A parte 0 já trocou a Raça (a primeira diferente do humano).
  problems.push(...(await sheetAttrDots(page, 'na Raça da ficha')));
  // O piso: clicar na primeira bolinha leva ao piso, não abaixo.
  const floor = await page.eval("+document.querySelector('.dots[data-key=\"forca\"]').getAttribute('aria-valuemin')");
  await click(page, '.dots[data-key="forca"] .dot[data-d="1"]');
  if ((await val('forca')) !== floor) problems.push(`ficha, o clique abaixo do piso: Força ${await val('forca')}, piso ${floor}`);
  const spark = '.dots[data-kind="centelha"]';
  const sparkTrack = await page.eval(`(() => {
    const track = document.querySelector(${JSON.stringify(spark)});
    return [track.getAttribute('aria-valuemin'), track.getAttribute('aria-valuemax'), track.querySelectorAll('.dot').length];
  })()`);
  if (sparkTrack.join() !== '0,6,6') problems.push(`ficha, piso, teto e bolinhas da Centelha: ${sparkTrack.join()}`);
  await click(page, `${spark} .dot[data-d="6"]`);
  if ((await untilTrue(async () => (await val('centelha')) === 6)) === null) problems.push(late('ficha, o clique na última bolinha não levou a Centelha a 6'));
  await key(spark, 'ArrowRight', 39);
  if ((await val('centelha')) !== 6) problems.push(`ficha, Centelha no teto: ${await val('centelha')}`);
  // A queda e o cortejo: o dado do Aterrissar, as sete alturas, e os dias que acompanham a Raça.
  const actions = await page.eval("[document.querySelector('#queda-corpo .dv')?.textContent ?? '', document.querySelectorAll('#queda-corpo tbody tr').length, document.querySelector('#queda-corpo tbody tr:nth-child(3)')?.cells[1].textContent ?? '', document.querySelector('#queda-corpo p')?.textContent.includes('A Centelha tira 12 do dano.')]");
  if (!/^\d+d6( [+−] \d+)?$/.test(actions[0]) || actions[1] !== 7 || actions[2] !== '10' || actions[3] !== true) problems.push(`ficha, a queda: ${JSON.stringify(actions)}`);
  // As peças do ofício: sem ofício o bloco não aparece; com Ofícios Gerais 4 vem o que ele alcança, e a escolha refaz a conta.
  const general = (d) => page.eval(`document.querySelector('.dots[data-kind="skill"][data-key="oficios-gerais"] .dot[data-d="${d}"]').click()`);
  const crafts = () => page.eval("[document.getElementById('oficio').hidden, document.querySelectorAll('#oficio-corpo tbody tr').length, document.querySelectorAll('#oficio-fora li').length, document.querySelector('#oficio-corpo tbody tr')?.cells[1].textContent ?? '']");
  const none = await crafts();
  if (none[0] !== true || none[1] + none[2] !== 0) problems.push(`ficha, as peças sem ofício: ${JSON.stringify(none)}`);
  await general(4);
  const some = await crafts();
  if (some[0] !== false || some[1] === 0 || some[1] + some[2] !== 32 || some[3] !== '1 (Gerais)') problems.push(`ficha, as peças de Ofícios Gerais 4: ${JSON.stringify(some)}`);
  await page.eval("(() => { const g = document.getElementById('oficio-grau'); g.value = '3'; g.dispatchEvent(new Event('input', { bubbles: true })); })()");
  const finest = await crafts();
  if (finest[1] >= some[1] || finest[1] + finest[2] !== 32) problems.push(`ficha, as peças em Excelente: ${JSON.stringify(finest)}`);
  if (process.env.FOTOS) {
    await page.eval("(() => { const g = document.getElementById('oficio-grau'); g.value = '0'; g.dispatchEvent(new Event('input', { bubbles: true })); const d = document.getElementById('oficio'); d.open = true; document.getElementById('oficio-fora').open = true; d.scrollIntoView({ block: 'start', behavior: 'instant' }); })()");
    writeFileSync(join(process.env.FOTOS, 'oficio.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  }
  await general(1);
  await general(1);
  if ((await crafts())[0] !== true) problems.push('ficha, sem Ofícios Gerais de novo, as peças ficaram');
  // Os Derivados contraem e expandem. Como no site atual, isso não vai para
  // a ficha gravada (o `fichaParaGravar` tira o `derivCol`): ao abrir de
  // novo, voltam contraídos.
  const collapsed = () => page.eval("document.getElementById('derived').classList.contains('collapsed')");
  const c0 = await collapsed();
  await click(page, '#deriv-toggle');
  if ((await collapsed()) === c0) problems.push('ficha, o botão dos Derivados não contraiu nem expandiu');
  // O Desgaste fica no navegador, fora da ficha guardada (a que se exporta).
  const degree = () => page.eval("document.querySelector('#desgaste input:checked')?.value ?? null");
  if ((await degree()) !== '0') problems.push(`ficha, o Desgaste ao abrir: ${await degree()}`);
  await page.eval("document.querySelector('#desgaste input[value=\"2\"]').click()");
  const keptSheet = await page.eval("localStorage.getItem('centelha:ficha') ?? ''");
  if (/desgaste/i.test(keptSheet)) problems.push('ficha, o Desgaste entrou na ficha guardada');
  // Recarregar volta igual.
  const before = { spent: (await read()).spent, destreza: await val('destreza'), willpower: await val('willpower'), forca: await val('forca'), centelha: 6, collapsed: true, dodge: await derived('Defesa (Esquiva)') };
  await reloadAndWait(page);
  await page.waitFor("document.querySelectorAll('#derived .derv').length === 16", 10000).catch(() => {});
  const after = { spent: (await read()).spent, destreza: await val('destreza'), willpower: await val('willpower'), forca: await val('forca'), centelha: await val('centelha'), collapsed: await collapsed(), dodge: await derived('Defesa (Esquiva)') };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, as bolinhas ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  if ((await degree()) !== '2') problems.push(`ficha, o Desgaste ao recarregar: ${await degree()}`);
  // A troca de Raça redesenha as réguas; de volta à Raça de antes, como
  // antes. Com a Centelha em 6, todo Atributo vai a 9.
  const race = await page.eval("document.getElementById('raca-sel').value");
  const setRace = (id) => page.eval(`(() => { const s = document.getElementById('raca-sel'); s.value = ${JSON.stringify(id)}; s.dispatchEvent(new Event('change')); return s.value; })()`);
  await setRace('humano');
  const court = () => page.eval("document.querySelector('#cortejo .dv')?.textContent ?? ''");
  if ((await court()) !== '8 dias') problems.push(`ficha, o cortejo do humano: ${await court()}`);
  await setRace('elfo');
  if ((await court()) !== '32 dias') problems.push(`ficha, o cortejo do elfo: ${await court()}`);
  await setRace('humano');
  problems.push(...(await sheetAttrDots(page, 'trocada para humano')));
  await setRace(race);
  problems.push(...(await sheetAttrDots(page, `de volta a ${race}`)));
  return problems;
}

// As réguas de Atributo da ficha contra o `racas.json`: o teto de cada um é o
// maior entre o da Raça (6 + modificador) e 3 + Centelha; todas vão até o maior
// teto ou valor da ficha, e as bolinhas acima do teto de cada um levam `.cap`.
async function sheetAttrDots(page, when) {
  const races = JSON.parse(readFileSync(new URL('../../content/data/racas.json', import.meta.url), 'utf8'));
  let got;
  const want = async () => {
    const id = await page.eval("document.getElementById('raca-sel').value");
    const mods = races.find((r) => r.id === id)?.atributos ?? {};
    const spark = await page.eval("+document.querySelector('.dots[data-kind=\"centelha\"]').getAttribute('aria-valuenow')");
    got = await page.eval("[...document.querySelectorAll('#attrs .dots')].map((s) => [s.dataset.key, s.querySelectorAll('.dot').length, s.querySelectorAll('.dot.cap').length, +s.getAttribute('aria-valuenow')])");
    const cap = (k) => Math.max(6 + (mods[k] ?? 0), 3 + spark);
    const top = Math.max(6, ...got.map(([k, , , v]) => Math.max(cap(k), v)));
    return got.length === 9 && got.every(([k, n, c]) => n === top && c === top - cap(k));
  };
  if ((await untilTrue(want)) === null) return [late(`ficha, bolinhas dos Atributos ${when} (chave, bolinhas, acima do teto, valor): ${JSON.stringify(got)}`)];
  return [];
}

// As contagens da ficha tiradas do conteúdo (`content/data`), para a Prova 2 não ficar velha a cada Habilidade nova:
// as primárias e os grupos delas; as Secundárias mais as três livres (os campos de nome que a pessoa preenche, que
// também têm bolinhas) e os grupos delas mais o das livres; e as livres. As três livres são da página, não do dado.
function sheetSkillCounts() {
  const freeSlots = 3; // dentro da função: o `main` deste arquivo roda antes das `const` de fora
  const read = (name) => JSON.parse(readFileSync(new URL(`../../content/data/${name}`, import.meta.url), 'utf8'));
  const primary = read('habilidades.json');
  const secondary = read('habilidades-secundarias.json');
  const groups = (list) => new Set(list.map((s) => s.grupo)).size;
  return [primary.length, secondary.length + freeSlots, groups(primary), groups(secondary) + 1, freeSlots].join();
}

// As Habilidades, as Secundárias e o modal de especialidades: bolinhas,
// setas, o teto das especialidades, abrir, nomear, acrescentar, tirar, Esc e
// clique fora; o nome da livre; recolher a seção; recarregar volta igual.
async function checkSheetSkills(page, read) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const counts = await page.eval("[document.querySelectorAll('#skills .dots').length, document.querySelectorAll('#secondary .dots').length, document.querySelectorAll('#skills .hgrupo').length, document.querySelectorAll('#secondary .hgrupo').length, document.querySelectorAll('[data-livre]').length]");
  const wanted = sheetSkillCounts();
  if (counts.join() !== wanted) problems.push(`ficha, Habilidades (primárias, Secundárias, grupos, grupos, livres): ${counts.join()}, e não ${wanted}`);
  const val = (kind, key) => page.eval(`+document.querySelector('.dots[data-kind="${kind}"][data-key="${key}"]').getAttribute('aria-valuenow')`);
  const btn = (spec) => page.eval(`(() => { const b = document.querySelector('[data-specbtn="${spec}"]'); return b.disabled ? 'off' : b.title; })()`);
  const active = () => page.eval("(() => { const a = document.activeElement; return a ? (a.dataset.key || a.dataset.specbtn || (a.dataset.spname != null ? 'nome ' + a.dataset.spname : '') || a.tagName) : null; })()");
  const pop = () => page.eval("(() => { const p = document.querySelector('.specpop'); if (!p || p.style.display === 'none') return null; return { head: p.querySelector('.specpop-h').textContent, rows: [...p.querySelectorAll('.specpop-row')].map((r) => r.querySelector('input').value + ':' + r.querySelectorAll('.sq.on').length), add: !!p.querySelector('[data-spadd]') }; })()");
  const key = async (sel, k, code) => {
    await page.eval(`document.querySelector(${JSON.stringify(sel)}).focus({ preventScroll: true })`);
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: k, code: k, windowsVirtualKeyCode: code });
    await sleep(50);
  };
  const briga = '.dots[data-kind="skill"][data-key="briga"]';
  // Clique e seta: a Briga vai a 4 e a 5, o XP sobe, o foco fica na régua.
  const s0 = await read();
  await click(page, `${briga} .dot[data-d="4"]`);
  await key(briga, 'ArrowRight', 39);
  const s1 = await read();
  if ((await val('skill', 'briga')) !== 5 || +s1.spent <= +s0.spent) problems.push(`ficha, Briga com clique e seta: ${await val('skill', 'briga')}, XP ${s0.spent} → ${s1.spent}`);
  if ((await active()) !== 'briga') problems.push(`ficha, o foco depois da seta na Habilidade: ${await active()}`);
  if ((await btn('p:briga')) !== 'Especialidades') problems.push(`ficha, o ✦ da Briga no nível 5: ${await btn('p:briga')}`);
  // O modal: abre com o foco no nome; o quadradinho acima do teto não responde.
  await click(page, '[data-specbtn="p:briga"]');
  let p = await pop();
  if (!p || !p.head.includes('Briga') || !p.head.includes('até 2') || (await active()) !== 'nome 0') problems.push(`ficha, abrir o modal: ${JSON.stringify(p)}, foco ${await active()}`);
  await click(page, '.specpop [data-spsq="0:3"]');
  await click(page, '.specpop [data-spsq="0:2"]');
  await focusSteady(page, '.specpop input[data-spname="0"]');
  await page.send('Input.insertText', { text: 'socos' });
  await click(page, '.specpop [data-spadd]');
  if ((await active()) !== 'nome 1') problems.push(`ficha, o foco depois do "+ Nova": ${await active()}`);
  p = await pop();
  if (JSON.stringify(p?.rows) !== '["socos:2",":0"]' || p.add) problems.push(`ficha, quadradinho, nome e "+ Nova" (teto 2): ${JSON.stringify(p)}`);
  await click(page, '.specpop [data-sprm="1"]');
  p = await pop();
  if (JSON.stringify(p?.rows) !== '["socos:2"]') problems.push(`ficha, tirar a especialidade: ${JSON.stringify(p)}`);
  const s2 = await read();
  if (+s2.spent <= +s1.spent) problems.push(`ficha, o XP da especialidade: ${s1.spent} → ${s2.spent}`);
  // Esc fecha e devolve o foco ao ✦.
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(50);
  if ((await pop()) || (await active()) !== 'p:briga' || (await btn('p:briga')) !== 'Especialidades (2)') problems.push(`ficha, Esc no modal: ${JSON.stringify(await pop())}, foco ${await active()}, ${await btn('p:briga')}`);
  // Descer a Briga a 2 recorta a especialidade ao novo teto (1).
  for (let i = 0; i < 3; i++) await key(briga, 'ArrowLeft', 37);
  if ((await btn('p:briga')) !== 'Especialidades (1)') problems.push(`ficha, o teto da especialidade ao descer a Briga: ${await btn('p:briga')}`);
  // A Secundária livre: nome escrito, bolinhas, e o modal com o nome dela;
  // o clique fora fecha.
  await focusSteady(page, '[data-livre="livre-1"]');
  await page.send('Input.insertText', { text: 'Pescar' });
  await click(page, '.dots[data-kind="skill2"][data-key="livre-1"] .dot[data-d="2"]');
  await click(page, '[data-specbtn="s:livre-1"]');
  p = await pop();
  if (!p?.head.includes('Pescar')) problems.push(`ficha, o modal da livre: ${JSON.stringify(p)}`);
  await click(page, '#xpBudget');
  if (await pop()) problems.push('ficha, o clique fora não fechou o modal');
  // Recolher e abrir as Secundárias.
  const hidden = () => page.eval("document.getElementById('sec-secondary').classList.contains('sec-hidden')");
  await click(page, 'h2.barh-tog[data-sec="secondary"]');
  const h1 = await hidden();
  await click(page, 'h2.barh-tog[data-sec="secondary"]');
  if (!h1 || (await hidden())) problems.push(`ficha, recolher as Secundárias: ${h1}, ${await hidden()}`);
  // Recarregar volta igual.
  const snap = async () => ({ spent: (await read()).spent, briga: await val('skill', 'briga'), spec: await btn('p:briga'), livre: await page.eval("document.querySelector('[data-livre=\"livre-1\"]').value"), livreV: await val('skill2', 'livre-1') });
  const before = await snap();
  await reloadAndWait(page);
  await page.waitFor("document.querySelectorAll('#skills .dots').length === 24", 10000).catch(() => {});
  const after = await snap();
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, as Habilidades ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  return problems;
}

// As Proezas e as Técnicas: as pílulas (bloqueio por Centelha e por
// pré-requisito), comprar e devolver pelo clique e pelo teclado, o XP, abrir
// a Proeza, o "Expandir todos", as marcas do cartão que ficam depois da
// compra e recarregar.
async function checkSheetTechniques(page, read) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const counts = await page.eval("[document.querySelectorAll('#tecnicas .camgrupo').length, document.querySelectorAll('#tecnicas .cam').length, document.querySelectorAll('#tecnicas .tpill').length]");
  if (counts[0] < 5 || counts[1] < 20 || counts[2] < 100) problems.push(`ficha, Proezas (grupos, Proezas, Técnicas): ${counts.join()}`);
  const pill = (id) => page.eval(`(() => { const p = document.querySelector('.tpill[data-tech="${id}"]'); return { cls: p.className, title: p.getAttribute('title') || '', text: p.textContent.trim(), pressed: p.getAttribute('aria-pressed') }; })()`);
  const refs = () => page.eval("document.querySelectorAll('#tecnicas .ref[data-ref]').length");
  const refs0 = await refs();
  if (!refs0) problems.push('ficha, as Técnicas sem nenhuma marca do cartão');
  // Centelha 1.
  if ((await page.eval("+document.querySelector('.dots[data-key=\"centelha\"]').getAttribute('aria-valuenow')")) !== 1) await click(page, '.dots[data-key="centelha"] .dot[data-d="1"]');
  // O redesenho da régua vem depois do clique (no build de depuração, às
  // vezes depois de 50 ms): espera o valor, até 3 s, com o mesmo critério.
  await page.waitFor("document.querySelector('.dots[data-key=\"centelha\"]').getAttribute('aria-valuenow') === '1'", 3000).catch(() => {});
  const spark = await page.eval("document.querySelector('.dots[data-key=\"centelha\"]').getAttribute('aria-valuenow')");
  if (spark !== '1') problems.push(`ficha, a Centelha não foi a 1 antes das Técnicas: ${spark}`);
  let gp = await pill('golpe-pesado'), qg = await pill('quebrar-guarda'), st = await pill('soco-trovejante');
  if (gp.cls !== 'tpill' || gp.text.startsWith('🔒')) problems.push(`ficha, Golpe Pesado com Centelha 1: ${JSON.stringify(gp)}`);
  if (!qg.cls.includes('locked') || !qg.title.includes('pré: Golpe Pesado')) problems.push(`ficha, Quebrar Guarda sem o pré-requisito: ${JSON.stringify(qg)}`);
  if (!st.title.includes('Centelha 3')) problems.push(`ficha, Soco Trovejante com Centelha 1: ${JSON.stringify(st)}`);
  // Abrir a Proeza (clique) e comprar.
  await click(page, '[data-camtog="punho-de-ferro"] .chev');
  const open = await page.eval("[document.querySelector('[data-camtog=\"punho-de-ferro\"]').getAttribute('aria-expanded'), document.querySelector('[data-camtog=\"punho-de-ferro\"]').nextElementSibling.style.display]");
  if (open.join() !== 'true,block') problems.push(`ficha, abrir a Proeza: ${open.join()}`);
  const s0 = await read();
  await click(page, '.tpill[data-tech="golpe-pesado"]');
  const s1 = await read();
  gp = await pill('golpe-pesado'); qg = await pill('quebrar-guarda');
  if (gp.cls !== 'tpill on' || gp.pressed !== 'true' || +s1.spent <= +s0.spent) problems.push(`ficha, comprar Golpe Pesado: ${JSON.stringify(gp)}, XP ${s0.spent} → ${s1.spent}`);
  if (qg.cls !== 'tpill') problems.push(`ficha, Quebrar Guarda depois do pré-requisito: ${JSON.stringify(qg)}`);
  // A bloqueada não responde; Enter compra.
  await click(page, '.tpill[data-tech="soco-trovejante"]');
  if ((await pill('soco-trovejante')).cls !== 'tpill locked') problems.push('ficha, a Técnica bloqueada respondeu ao clique');
  await page.eval("document.querySelector('.tpill[data-tech=\"quebrar-guarda\"]').focus({ preventScroll: true })");
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
  await sleep(50);
  if ((await pill('quebrar-guarda')).cls !== 'tpill on') problems.push(`ficha, Enter na pílula: ${JSON.stringify(await pill('quebrar-guarda'))}`);
  if ((await refs()) !== refs0) problems.push(`ficha, as marcas das Técnicas mudaram depois da compra: ${refs0} → ${await refs()}`);
  // Expandir todos e recolher.
  await click(page, '#cam-all');
  const all = await page.eval("[document.getElementById('cam-all').textContent, [...document.querySelectorAll('#tecnicas .cam-body')].every((b) => b.style.display === 'block')]");
  await click(page, '#cam-all');
  const none = await page.eval("[document.getElementById('cam-all').textContent, [...document.querySelectorAll('#tecnicas .cam-body')].every((b) => b.style.display === 'none')]");
  if (all.join() !== 'Recolher todos,true' || none.join() !== 'Expandir todos,true') problems.push(`ficha, Expandir todos: ${all.join()} / ${none.join()}`);
  // Recarregar volta igual; devolver o pré-requisito deixa a outra inválida.
  const before = { spent: (await read()).spent, gp: await pill('golpe-pesado'), qg: await pill('quebrar-guarda') };
  await reloadAndWait(page);
  await page.waitFor("document.querySelector('.tpill[data-tech=\"golpe-pesado\"]')?.classList.contains('on')", 10000).catch(() => {});
  const after = { spent: (await read()).spent, gp: await pill('golpe-pesado'), qg: await pill('quebrar-guarda') };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, as Técnicas ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  await click(page, '[data-camtog="punho-de-ferro"] .chev');
  // A Proeza abre no redesenho seguinte: antes dele a pílula não tem caixa e
  // o clique nela não acontece. Espera a Proeza aberta, até 3 s, e o clique
  // que não acontece vira problema em vez de passar calado.
  await page.waitFor("(() => { const t = document.querySelector('[data-camtog=\"punho-de-ferro\"]'); return t.getAttribute('aria-expanded') === 'true' && t.nextElementSibling.style.display === 'block'; })()", 3000).catch(() => {});
  // Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
  // Para o relatório, se reprovar: os eventos do mouse e do clique, os nós
  // trocados nas Técnicas e o estado da Proeza do clique em diante, em ms.
  // Só observa; não muda a página.
  await page.eval(`(() => { const t0 = performance.now(); const ms = () => Math.round(performance.now() - t0); const log = window.__p2tec = { ev: [], trocas: 0, primeiraTroca: null };
    const desc = (n) => n && n.closest ? (n.closest('.tpill[data-tech]')?.dataset.tech ?? n.closest('[data-camtog]')?.dataset.camtog ?? n.tagName + '.' + n.className) : String(n);
    const ev = (e) => log.ev.push([ms(), e.type, desc(e.target)]); for (const k of ['mousedown', 'mouseup', 'click']) addEventListener(k, ev, true);
    const mo = new MutationObserver((ls) => { for (const l of ls) if (l.type === 'childList' && (l.removedNodes.length || l.addedNodes.length)) { log.trocas++; if (log.primeiraTroca === null) log.primeiraTroca = ms(); } });
    mo.observe(document.getElementById('tecnicas'), { childList: true, subtree: true });
    log.off = () => { for (const k of ['mousedown', 'mouseup', 'click']) removeEventListener(k, ev, true); mo.disconnect(); };
    return true; })()`);
  if (!(await click(page, '.tpill[data-tech="golpe-pesado"]'))) problems.push('ficha, devolver o pré-requisito: a pílula do Golpe Pesado sem caixa para o clique');
  // No build de depuração com quatro abas o redesenho pode vir depois da
  // leitura: espera a marca (o mesmo critério, só sem pressa).
  await page.waitFor("document.querySelector('.tpill[data-tech=\"quebrar-guarda\"]')?.classList.contains('invalid')", 3000).catch(() => {});
  qg = await pill('quebrar-guarda');
  const seen = await page.eval(`(() => { const l = window.__p2tec; l.off(); const h = document.querySelector('[data-camtog="punho-de-ferro"]'); const g = document.querySelector('.tpill[data-tech="golpe-pesado"]'); const r = g?.getBoundingClientRect(); return { ev: l.ev.slice(0, 8), trocas: l.trocas, primeiraTroca: l.primeiraTroca, proeza: [h?.getAttribute('aria-expanded'), h?.nextElementSibling?.style.display], golpe: g ? [g.className, Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)] : null, scrollY: Math.round(scrollY) }; })()`);
  if (qg.cls !== 'tpill on invalid' || !qg.title.includes('pré: Golpe Pesado')) problems.push(`ficha, devolver o pré-requisito: ${JSON.stringify(qg)}, ${JSON.stringify(seen)}`);
  return problems;
}

// As Artes e os Efeitos Especiais (fatia 5): o teto pela Centelha, os
// níveis impressos, o cartão da Arte, os Efeitos ao alcance, comprar pelo
// cartão e devolver pela caixinha, o filtro, recolher e recarregar.
async function checkSheetArts(page, read) {
  const problems = [];
  const art = (id) => page.eval(`(() => { const c = document.querySelector('.arte-nm[data-artepop="${id}"]').closest('.cam'); const d = c.querySelector('.dots'); return { now: d.getAttribute('aria-valuenow'), max: d.getAttribute('aria-valuemax'), print: (c.querySelector('.arte-print')?.textContent || '').slice(0, 40) }; })()`);
  const head = () => page.eval("(document.querySelector('#efeitos-esp .ef-esp-head')?.textContent || '').replace(/\\s+/g, ' ').trim()");
  const n = await page.eval("[document.querySelectorAll('#artes > div').length, document.querySelectorAll('#artes .cam').length]");
  if (n.join() !== '3,24') problems.push(`ficha, Artes (colunas, Artes): ${n.join()}`);
  // Centelha 1: teto 3.
  if ((await page.eval("+document.querySelector('.dots[data-key=\"centelha\"]').getAttribute('aria-valuenow')")) !== 1) await click(page, '.dots[data-key="centelha"] .dot[data-d="1"]');
  let fogo = await art('fogo');
  if (fogo.max !== '3') problems.push(`ficha, o teto das Artes com Centelha 1: ${JSON.stringify(fogo)}`);
  if (fogo.now === '0' && !(await page.eval("!!document.querySelector('#efeitos-esp .ef-vazio')"))) problems.push('ficha, os Efeitos sem a mensagem de lista vazia');
  // Fogo 1: o nível impresso e os Efeitos ao alcance.
  await click(page, '.dots[data-kind="arte2"][data-key="fogo"] .dot[data-d="1"]');
  fogo = await art('fogo');
  const groups = await page.eval("[...document.querySelectorAll('#efeitos-esp .ef-g-head')].map((h) => h.dataset.eftog).join()");
  if (fogo.now !== '1' || !fogo.print.startsWith('1 · Faísca') || !groups.includes('fogo') || !/ao alcance · nenhum comprado/.test(await head())) problems.push(`ficha, Fogo 1: ${JSON.stringify(fogo)}, grupos ${groups}, ${await head()}`);
  await click(page, '.dots[data-kind="arte2"][data-key="fogo"] .dot[data-d="4"]');
  if ((await art('fogo')).now !== '1') problems.push('ficha, a Arte passou do teto');
  // O cartão da Arte no hover.
  const r = await stableCenter(page, '.arte-nm[data-artepop="fogo"]');
  // O ponteiro só entra no nome quando ele está desenhado no ponto (a ficha
  // tem `content-visibility`): espera o ponto cair no nome (até 3 s).
  if ((await until(page, `document.elementFromPoint(${r.x}, ${r.y})?.closest('.arte-nm') === document.querySelector('.arte-nm[data-artepop="fogo"]')`)) === null) {
    problems.push(late(`ficha, o nome da Arte não ficou no ponto do hover (${Math.round(r.x)}, ${Math.round(r.y)})`));
  }
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r.x, y: r.y });
  // O cartão abre no hover: espera o texto dele (até 3 s).
  const popText = "document.querySelector('.ficha-pop.arte-pop')?.textContent || ''";
  if ((await until(page, `(${popText}).startsWith('Fogonível 1')`)) === null) {
    problems.push(late(`ficha, o cartão da Arte no hover (veio ${JSON.stringify((await page.eval(popText)).slice(0, 60))})`));
  }
  // O ponteiro sai, e o cartão fecha 200 ms depois (`schedule_pop_close`):
  // espera ele sair da página (até 3 s).
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 5, y: 5 });
  if ((await until(page, "!document.querySelector('.ficha-pop.arte-pop')")) === null) {
    problems.push(late('ficha, o cartão da Arte não fechou com o ponteiro fora'));
  }
  // Comprar pelo cartão, devolver pela caixinha.
  const card = '#efeitos-esp .ef-card[data-efkey^="fogo:"]';
  const id = await page.eval(`document.querySelector('${card}').dataset.efbuy`);
  const s0 = await read();
  await click(page, `${card} .ef-c-tx`);
  const s1 = await read();
  const on = () => page.eval(`(() => { const c = document.querySelector('.ef-card[data-efkey="fogo:${id}"]'); return c.className + ' ' + c.querySelector('input').checked; })()`);
  if ((await on()) !== 'ef-card on true' || +s1.spent <= +s0.spent || !/1 comprado ·/.test(await head())) problems.push(`ficha, comprar o Efeito ${id}: ${await on()}, XP ${s0.spent} → ${s1.spent}, ${await head()}`);
  await click(page, `.ef-card[data-efkey="fogo:${id}"] input[data-efeito]`);
  if ((await on()) !== 'ef-card false' || (await read()).spent !== s0.spent) problems.push(`ficha, devolver o Efeito pela caixinha: ${await on()}`);
  await click(page, `.ef-card[data-efkey="fogo:${id}"] .ef-c-tx`);
  // O filtro, um grupo e o Recolher todos.
  await click(page, '#efeitos-esp .ef-so');
  const only = await page.eval("[document.querySelector('[data-ef-so]').checked, document.querySelectorAll('#efeitos-esp .ef-card').length, document.querySelectorAll('#efeitos-esp .ef-card.on').length]");
  await click(page, '#efeitos-esp .ef-so');
  if (only.join() !== 'true,1,1') problems.push(`ficha, o filtro só os comprados: ${only.join()}`);
  await click(page, '#efeitos-esp .ef-g-head[data-eftog="fogo"]');
  const closed = await page.eval("[document.querySelector('.ef-g-head[data-eftog=\"fogo\"]').getAttribute('aria-expanded'), document.querySelector('.ef-g-head[data-eftog=\"fogo\"]').nextElementSibling.style.display]");
  await click(page, '[data-ef-all]');
  const all = await page.eval("[document.querySelector('[data-ef-all]').textContent, [...document.querySelectorAll('#efeitos-esp .ef-esp-list')].every((l) => l.style.display === 'none')]");
  await click(page, '[data-ef-all]');
  if (closed.join() !== 'false,none' || all.join() !== 'Expandir todos,true') problems.push(`ficha, recolher os Efeitos: ${closed.join()} / ${all.join()}`);
  // Recarregar volta igual.
  const before = { spent: (await read()).spent, fogo: await art('fogo'), head: await head() };
  await reloadAndWait(page);
  await page.waitFor("document.querySelectorAll('#efeitos-esp .ef-card.on').length > 0", 10000).catch(() => {});
  const after = { spent: (await read()).spent, fogo: await art('fogo'), head: await head() };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, as Artes ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  return problems;
}

// Os Antecedentes (fatia 6): os Únicos com a régua; os Nomeados criados,
// com nome (como texto), régua e remover; recarregar volta igual.
async function checkSheetBackgrounds(page, read) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const n = await page.eval("[document.querySelectorAll('#antecedentes .ante-bloco').length, document.querySelectorAll('#antecedentes .dots[data-kind=\"ante\"]').length, document.querySelectorAll('#antecedentes .ante-grupo').length]");
  if (n[0] !== 2 || n[1] < 2 || n[2] < 5) problems.push(`ficha, Antecedentes (blocos, Únicos, Nomeados): ${n.join()}`);
  const uni = await page.eval("document.querySelector('#antecedentes .dots[data-kind=\"ante\"]').dataset.key");
  await click(page, `.dots[data-kind="ante"][data-key="${uni}"] .dot[data-d="2"]`);
  const v = await page.eval(`document.querySelector('.dots[data-kind="ante"][data-key="${uni}"]').getAttribute('aria-valuenow')`);
  if (v !== '2') problems.push(`ficha, o Antecedente Único ${uni}: ${v}`);
  // Dois Nomeados do mesmo Antecedente.
  const id = await page.eval("document.querySelector('[data-ante-add]').dataset.anteAdd");
  const rows = () => page.eval(`[...document.querySelectorAll('[data-ante-nome^="${id}~"]')].map((i) => [i.dataset.anteNome, i.value, i.closest('.trow').querySelector('.dots').getAttribute('aria-valuenow')])`);
  const count0 = (await rows()).length;
  await click(page, `[data-ante-add="${id}"]`);
  const focused = await page.eval("document.activeElement?.dataset?.anteNome || ''");
  await page.send('Input.insertText', { text: '<b>Ana</b> & Cia' });
  await click(page, `[data-ante-add="${id}"]`);
  await page.send('Input.insertText', { text: 'Tom' });
  await sleep(50);
  let r = await rows();
  if (r.length !== count0 + 2 || focused !== r[count0][0] || r[count0][1] !== '<b>Ana</b> & Cia' || r[count0 + 1][1] !== 'Tom') problems.push(`ficha, criar dois Nomeados: ${JSON.stringify(r)}, foco ${focused}`);
  if (await page.eval("!!document.querySelector('#antecedentes b')")) problems.push('ficha, o nome do Nomeado entrou como HTML');
  // A régua sobe e desce.
  await click(page, `.dots[data-kind="anten"][data-key="${r[count0 + 1][0]}"] .dot[data-d="3"]`);
  await click(page, `.dots[data-kind="anten"][data-key="${r[count0 + 1][0]}"] .dot[data-d="2"]`);
  r = await rows();
  if (r[count0 + 1][2] !== '2') problems.push(`ficha, a régua do Nomeado: ${JSON.stringify(r[count0 + 1])}`);
  // Remover o primeiro novo; o outro fica.
  await click(page, `[data-ante-rm="${r[count0][0]}"]`);
  r = await rows();
  if (r.length !== count0 + 1 || r[count0][1] !== 'Tom') problems.push(`ficha, remover o Nomeado: ${JSON.stringify(r)}`);
  // Recarregar volta igual.
  const before = { spent: (await read()).spent, rows: await rows(), v };
  await reloadAndWait(page);
  await page.waitFor(`document.querySelectorAll('[data-ante-nome^="${id}~"]').length === ${count0 + 1}`, 10000).catch(() => {});
  const after = { spent: (await read()).spent, rows: await rows(), v: await page.eval(`document.querySelector('.dots[data-kind="ante"][data-key="${uni}"]').getAttribute('aria-valuenow')`) };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, os Antecedentes ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  // Um uid malicioso vindo do link #p=: nenhum atributo nem elemento novo nasce
  // na seção, o uid que não tem o formato da ficha (`[A-Za-z0-9_-]{1,40}`) é
  // trocado por um novo (o `uidSeguro` da fonte, f2225bd6), e a régua do
  // Nomeado continua respondendo ao clique.
  const evil = 'x" onmouseover="window.__pwn=1" data-pwn="<i>z</i>';
  const link = await page.eval(`(() => {
    const s = JSON.parse(localStorage.getItem('centelha:ficha'));
    s.antecedentesNomeados = s.antecedentesNomeados || {};
    s.antecedentesNomeados['${id}'] = [{ uid: ${JSON.stringify(evil)}, nome: 'Mal', valor: 1 }];
    return '#p=' + btoa(unescape(encodeURIComponent(JSON.stringify(s))));
  })()`);
  // Volta ao topo antes, como no reloadAndWait (a rolagem restaurada chega
  // depois do load), e espera o load terminar.
  await page.eval(`(() => { history.scrollRestoration = 'manual'; window.scrollTo(0, 0); window.__old = true; location.hash = '${link}'; location.reload(); return true; })()`);
  for (let i = 0; i < 300; i++) {
    if (await page.eval(`!window.__old && document.readyState === 'complete' && ${HYDRATED}`).catch(() => false)) break;
    await sleep(100);
  }
  await sheetDrawn(page);
  await page.waitFor("document.querySelectorAll('#antecedentes .dots[data-kind=\"anten\"]').length > 0", 10000).catch(() => {});
  const bad = await page.eval("[document.querySelectorAll('#antecedentes [onmouseover], #antecedentes [data-pwn], #antecedentes i').length, document.querySelectorAll('#antecedentes .dots[data-kind=\"anten\"]').length]");
  const evilKey = `${id}~${evil}`;
  // A régua do Nomeado é a única da seção, com a chave `<id>~<uid novo>`.
  const rulerSel = '#antecedentes .dots[data-kind="anten"]';
  const evilNow = () => page.eval(`document.querySelector(${JSON.stringify(rulerSel)})?.getAttribute('aria-valuenow') ?? null`);
  const rulerKey = await page.eval(`document.querySelector(${JSON.stringify(rulerSel)})?.dataset.key ?? null`);
  if (rulerKey === null || rulerKey === evilKey || !rulerKey.startsWith(`${id}~`) || !/^[A-Za-z0-9_-]{1,40}$/.test(rulerKey.slice(id.length + 1))) problems.push(`ficha, o uid malicioso do link não foi trocado por um uid seguro: ${JSON.stringify(rulerKey)}`);
  const v0 = await evilNow();
  const mark = () => page.eval(`(() => { const d = document.querySelector(${JSON.stringify(rulerSel)}); if (d) d.setAttribute('data-p2-evil', ''); return !!d; })()`);
  const found = await mark();
  // Um redesenho entre a marca e o clique troca a régua por outra sem a
  // marca, e o clique não acontece (passava calado, com valor 1 → 1): marca
  // de novo, até três vezes, e o clique que não acontece vira problema.
  let clicked = false;
  for (let i = 0; found && !clicked && i < 3; i++) {
    if (i) { await sleep(300); await mark(); }
    clicked = await click(page, '[data-p2-evil] .dot[data-d="3"]');
  }
  if (found && !clicked) problems.push('ficha, o uid malicioso do link: a régua sem caixa para o clique');
  // O redesenho pode vir depois do clique no build de depuração: espera o
  // valor 3, até 3 s (o mesmo critério).
  if (found) await page.waitFor(`document.querySelector(${JSON.stringify(rulerSel)})?.getAttribute('aria-valuenow') === '3'`, 3000).catch(() => {});
  const v1 = await evilNow();
  if (bad[0] !== 0 || bad[1] !== 1 || v0 !== '1' || v1 !== '3') problems.push(`ficha, o uid malicioso do link: injetados ${bad[0]}, réguas ${bad[1]}, valor ${v0} → ${v1}`);
  return problems;
}

// O arsenal (fatia 7): adicionar pelo catálogo do site (arma, escudo e a
// peça personalizada), o nome como texto, a mão, a ordem pelo teclado e pelo
// arrasto, o ajuste com a marca de diferença e o restaurar, excluir pela
// confirmação da página e recarregar.
async function checkSheetArsenal(page, read) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const cards = () => page.eval("[...document.querySelectorAll('#eq-arsenal .eq-peca')].map((c) => [c.querySelector('.eq-peca-nome').textContent, c.className, [...c.querySelectorAll('input[data-uso]')].findIndex((i) => i.checked)])");
  const stored = () => page.eval("(JSON.parse(localStorage.getItem('centelha:ficha')).equipamento?.arsenal || []).map((p) => p.ref + (p.nome ? ':' + p.nome : ''))");
  const add = async (v) => {
    await click(page, '[data-ars-add]');
    await page.waitFor("!!document.querySelector('dialog.eq-catalogo[open]')", 5000).catch(() => {});
    await click(page, `dialog.eq-catalogo .ui-dlg-op[data-v="${v}"]`);
    await page.waitFor("!document.querySelector('dialog.eq-catalogo')", 5000).catch(() => {});
  };
  // A conferência anterior abriu a ficha por um link #p=, que ganharia da
  // guardada no recarregar do fim: o endereço volta a ser só a página.
  await page.eval("(() => { history.replaceState(null, '', location.pathname); return true; })()");
  const n0 = (await cards()).length;
  // O filtro do catálogo: o nome manda, a descrição entra quando nome nenhum casa.
  await click(page, '[data-ars-add]');
  await page.waitFor("!!document.querySelector('dialog.eq-catalogo[open]')", 5000).catch(() => {});
  await page.send('Input.insertText', { text: 'lanca' });
  await sleep(50);
  const f = await page.eval("[[...document.querySelectorAll('dialog.eq-catalogo .ui-dlg-op')].filter((o) => !o.hidden).map((o) => o.dataset.v).join(), document.activeElement.className]");
  await click(page, 'dialog.eq-catalogo .ui-dlg-cancelar');
  await page.waitFor("!document.querySelector('dialog.eq-catalogo')", 5000).catch(() => {});
  if (f[0] !== 'c,ce,a:lanca,a:lanca-longa' || f[1] !== 'ui-dlg-filtro') problems.push(`ficha, o filtro do catálogo: ${f.join(' / ')}`);
  if ((await cards()).length !== n0) problems.push('ficha, cancelar o catálogo adicionou uma peça');
  await add('a:espada-longa');
  await add('e:redondo');
  await add('c');
  // Sem as duas esperas, com a CPU 4x, 200 de 200 repetições e 0 cliques com
  // a página andando em 1800 por build (tarefa 065, três braços sobre o main
  // 4ebf181; com uma ou com as duas, também 200 de 200). Pelo número, uma
  // falha ainda possível é rara, abaixo de uns 1,5%; uma espera aqui
  // esconderia um pulo que voltasse.
  const focus = await page.eval("document.activeElement?.classList.contains('eq-nome-in')");
  await page.send('Input.insertText', { text: '<b>Faca</b> & cia' });
  await sleep(50);
  let c = await cards();
  if (c.length !== n0 + 3 || c[n0][0] !== 'Espada Longa' || c[n0 + 2][0] !== '<b>Faca</b> & cia' || !focus) problems.push(`ficha, adicionar ao arsenal: ${JSON.stringify(c)}, foco no nome ${focus}`);
  if (await page.eval("!!document.querySelector('#eq-arsenal .eq-peca-nome b')")) problems.push('ficha, o nome da peça entrou como HTML');
  // a Espada Longa tem imagem no Armorium (ADR 0014): a versão comum, inteira, no lugar da folha antiga
  if (!(await page.eval("!!document.querySelector('#eq-arsenal .eq-img.armorium img.eq-arte-img[src$=\"armorium/comum/espada-longa.webp\"]')"))) problems.push('ficha, a Espada Longa sem a imagem comum do Armorium');
  // a versão da imagem: no ajuste, a miniatura da Relíquia nórdica; a peça guarda `versao` e o quadro troca
  {
    const sword = `#eq-arsenal .eq-peca:nth-of-type(${n0 + 1})`;
    await click(page, `${sword} [data-eqm-tog]`);
    await page.waitFor(`!!document.querySelector('${sword} .eqv-op[data-v="nordico-reliquia"]')`, 3000).catch(() => {});
    await click(page, `${sword} .eqv-op[data-v="nordico-reliquia"]`);
    await sleep(50);
    const v = await page.eval(`[document.querySelector('${sword} img.eq-arte-img')?.getAttribute('src') || '', document.querySelector('${sword} .eqv-op.on')?.dataset.v || '', (JSON.parse(localStorage.getItem('centelha:ficha')).equipamento?.arsenal || []).some((p) => p.ref === 'a:espada-longa' && p.versao === 'nordico-reliquia')]`);
    if (!v[0].endsWith('armorium/nordico/espada-longa-reliquia.webp') || v[1] !== 'nordico-reliquia' || !v[2]) problems.push(`ficha, a versão da imagem da Espada Longa: ${JSON.stringify(v)}`);
    await click(page, `${sword} [data-eqm-tog]`);
  }
  // A mão: a espada na hábil, o escudo na inábil.
  await click(page, `#eq-arsenal .eq-peca:nth-of-type(${n0 + 1}) .eq-uso-op:nth-child(2)`);
  await click(page, `#eq-arsenal .eq-peca:nth-of-type(${n0 + 2}) .eq-uso-op:nth-child(3)`);
  c = await cards();
  if (c[n0][2] !== 1 || c[n0 + 1][2] !== 2 || !c[n0][1].includes('em-uso')) problems.push(`ficha, a mão das peças: ${JSON.stringify(c)}`);
  // A ordem pelo teclado: o escudo uma casa para a esquerda, e o foco fica nele.
  await focusSteady(page, `#eq-arsenal .eq-peca:nth-of-type(${n0 + 2})`);
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'ArrowLeft', code: 'ArrowLeft', windowsVirtualKeyCode: 37 });
  await sleep(50);
  c = await cards();
  const kf = await page.eval("document.activeElement?.querySelector('.eq-peca-nome')?.textContent");
  if (c[n0][0] !== 'Hoplon' || kf !== 'Hoplon' || (await stored())[n0] !== 'e:redondo') problems.push(`ficha, a ordem pelo teclado: ${JSON.stringify(c)}, foco ${kf}, guardado ${await stored()}`);
  // A ordem pelo arrasto: a espada (agora a segunda) volta para antes do escudo.
  // O stableCenter rola até o elemento: medir o destino depois rolava a
  // página de novo, e a origem medida antes podia ficar fora da espada (o
  // arrasto nem começava). Rola uma vez, mede as duas sem rolar e só aperta
  // quando o ponto da origem cai na espada (até 3 s).
  await stableCenter(page, `#eq-arsenal .eq-peca:nth-of-type(${n0 + 2}) .eq-peca-nome`);
  const centerNow = (s) => page.eval(`(() => { const r = document.querySelector('${s}').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  // A origem e o destino medidos de novo quando o ponto da origem já cai na
  // espada (até 3 s): uma mudança de leiaute entre a medida e o aperto
  // deixava o aperto fora dela, e o arrasto nem começava (tarefas 056 e 061).
  const fromSel = `#eq-arsenal .eq-peca:nth-of-type(${n0 + 2}) .eq-peca-nome`;
  const toSel = `#eq-arsenal .eq-peca:nth-of-type(${n0 + 1}) .eq-peca-nome`;
  let from;
  let to;
  const onSword = await untilTrue(async () => {
    from = await centerNow(fromSel);
    to = await centerNow(toSel);
    return page.eval(`document.elementFromPoint(${from.x}, ${from.y})?.closest('.eq-peca')?.querySelector('.eq-peca-nome')?.textContent === 'Espada Longa'`);
  });
  if (onSword === null) problems.push(late(`ficha, o arrasto: o ponto da origem (${Math.round(from.x)}, ${Math.round(from.y)}) não caiu na espada`));
  const mouse = (type, x, y) => page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
  await mouse('mousePressed', from.x, from.y);
  for (let i = 1; i <= 12; i++) { await mouse('mouseMoved', from.x + (to.x - from.x) * i / 12, from.y + (to.y - from.y) * i / 12); await sleep(30); }
  // O arrasto começou: o card da espada virou vaga (`arrastando`).
  if ((await until(page, "!!document.querySelector('#eq-arsenal .eq-peca.arrastando')")) === null) {
    problems.push(late(`ficha, o arrasto não começou (aperto em ${Math.round(from.x)}, ${Math.round(from.y)}: ${await page.eval(`document.elementFromPoint(${from.x}, ${from.y})?.outerHTML.slice(0, 120) ?? null`)})`));
  }
  await mouse('mouseMoved', to.x - 2, to.y);
  // A vaga muda num quadro de animação, com a troca animada (FLIP) dos cards:
  // solta quando a espada já está na vaga (até 3 s) e mais dois quadros.
  if ((await until(page, `[...document.querySelectorAll('#eq-arsenal .eq-peca .eq-peca-nome')].map((e) => e.textContent).indexOf('Espada Longa') === ${n0}`)) === null) {
    problems.push(late(`ficha, o arrasto não levou a espada à vaga ${n0 + 1}: ${JSON.stringify(await cards())}`));
  }
  await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  await mouse('mouseReleased', to.x - 2, to.y);
  // O fantasma sai por um temporizador do pouso (a animação e um setTimeout),
  // que atrasa com a máquina ocupada: espera ele sumir, até 3 s, e o critério
  // de baixo continua exigindo zero fantasmas.
  await page.waitFor("document.querySelectorAll('.eq-fantasma').length === 0", 3000).catch(() => {});
  c = await cards();
  const ghost = await page.eval("document.querySelectorAll('.eq-fantasma').length");
  if (c[n0][0] !== 'Espada Longa' || (await stored())[n0] !== 'a:espada-longa' || ghost) problems.push(`ficha, a ordem pelo arrasto: ${JSON.stringify(c)}, guardado ${await stored()}, fantasmas ${ghost}`);
  // O ajuste: abrir, mudar o Acerto (marca a diferença), restaurar.
  const card = `#eq-arsenal .eq-peca:nth-of-type(${n0 + 1})`;
  await click(page, `${card} [data-eqm-tog]`);
  const opened = await page.eval(`[!document.querySelector('${card} .eq-mod').hidden, document.querySelector('${card} [data-eqm-tog]').getAttribute('aria-expanded')]`);
  const acc = `${card} input[data-eqm$=":acerto"]`;
  // sem o campo (a peça não é a espada), a conferência para com a ordem lida
  if (!(await page.eval(`!!document.querySelector('${acc}')`))) {
    problems.push(`ficha, o ajuste da espada: sem o campo de Acerto no card ${n0 + 1}, ${JSON.stringify(await cards())}`);
    return problems;
  }
  await focusSteady(page, acc, true);
  await page.send('Input.insertText', { text: '3' });
  await sleep(50);
  const adj = await page.eval(`[document.querySelector('${card}').classList.contains('ajustado'), document.querySelector('${acc}').closest('.eqm-c').classList.contains('dif'), document.activeElement === document.querySelector('${acc}'), document.querySelector('${card} .eq-n:nth-child(2)').textContent]`);
  if (opened.join() !== 'true,true' || adj.join() !== 'true,true,true,Acerto+3') problems.push(`ficha, ajustar o Acerto: aberto ${opened.join()}, ${adj.join()}`);
  await click(page, `${card} [data-eqm-reset]`);
  const reset = await page.eval(`[document.querySelector('${card}').classList.contains('ajustado'), document.querySelector('${card} .eq-n:nth-child(2)').textContent, !document.querySelector('${card} .eq-mod').hidden]`);
  if (reset.join() !== 'false,Acerto+1,true') problems.push(`ficha, restaurar: ${reset.join()}`);
  // Excluir a espada empunhada: a confirmação da página avisa, cancelar não tira.
  await click(page, `${card} [data-ars-rm]`);
  await page.waitFor("!!document.querySelector('dialog.ui-dlg.perigo[open]')", 5000).catch(() => {});
  const msg = await page.eval("document.querySelector('dialog.ui-dlg.perigo[open] .ui-dlg-msg')?.textContent || ''");
  await click(page, 'dialog.ui-dlg.perigo[open] .ui-dlg-cancelar');
  // Espera negativa (tarefa 063): prova que a peça NÃO sai depois de
  // Cancelar, e não há evento de "não saiu" para esperar; 100 ms pegam uma
  // exclusão atrasada, como as outras esperas negativas da prova.
  await sleep(100);
  const kept = (await cards()).length;
  await click(page, `${card} [data-ars-rm]`);
  await page.waitFor("!!document.querySelector('dialog.ui-dlg.perigo[open]')", 5000).catch(() => {});
  await click(page, 'dialog.ui-dlg.perigo[open] .ui-dlg-ok');
  // A peça sai quando o diálogo fecha: espera a contagem final (até 3 s).
  await page.waitFor(`document.querySelectorAll('#eq-arsenal .eq-peca').length === ${n0 + 2}`, 3000).catch(() => {});
  c = await cards();
  if (msg !== 'Descartar Espada Longa? Ela está empunhada, e a mão fica livre.' || kept !== n0 + 3 || c.length !== n0 + 2 || c[n0][0] !== 'Hoplon') problems.push(`ficha, excluir com a confirmação: "${msg}", ${kept}, ${JSON.stringify(c)}`);
  // Recarregar volta igual.
  const before = { cards: await cards(), stored: await stored(), spent: (await read()).spent };
  await reloadAndWait(page);
  await page.waitFor(`document.querySelectorAll('#eq-arsenal .eq-peca').length === ${n0 + 2}`, 10000).catch(() => {});
  const after = { cards: await cards(), stored: await stored(), spent: (await read()).spent };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, o arsenal ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  return problems;
}

// As armaduras (fatia 8): adicionar pelo catálogo (a do livro e a
// personalizada), o nome como texto, vestir e despir, o ajuste com a marca
// de diferença e o restaurar, a ordem pelo teclado, a Absorção combinada e
// o Combate mudando com a armadura, a arma e o escudo, excluir pela
// confirmação da página e recarregar.
async function checkSheetArmor(page, read) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  await page.eval("(() => { history.replaceState(null, '', location.pathname); return true; })()");
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('[data-arm-add]')", 10000).catch(() => {});
  const cards = () => page.eval("[...document.querySelectorAll('#eq-armaduras .eq-peca')].map((c) => [c.querySelector('.eq-peca-nome').textContent, c.className, c.querySelector('.eq-vestir').textContent, [...c.querySelectorAll('.eq-n')].map((n) => n.textContent).join(' ')])");
  const stored = () => page.eval("(JSON.parse(localStorage.getItem('centelha:ficha')).equipamento?.armaduras || []).map((p) => p.base + (p.vestida ? '+' : '-') + (p.nome ? ':' + p.nome : ''))");
  const abs = () => page.eval("[...document.querySelectorAll('#eq-absorcao .abs-t')].map((t) => t.textContent).join(' | ') + ' | ' + document.querySelector('#eq-absorcao .abs-nota').textContent");
  const combat = () => page.eval("[...document.querySelectorAll('#combate .cmb')].map((d) => d.textContent)");
  const add = async (btn, v) => {
    await click(page, btn);
    await page.waitFor("!!document.querySelector('dialog.eq-catalogo[open]')", 5000).catch(() => {});
    await click(page, `dialog.eq-catalogo .ui-dlg-op[data-v="${v}"]`);
    await page.waitFor("!document.querySelector('dialog.eq-catalogo')", 5000).catch(() => {});
  };
  const typeIn = async (sel, text) => {
    await focusSteady(page, sel, true);
    await page.send('Input.insertText', { text });
    await sleep(80);
  };
  const n0 = (await cards()).length;
  const card = (i) => `#eq-armaduras .eq-peca:nth-of-type(${n0 + i + 1})`;
  await add('[data-arm-add]', 'couro');
  let c = await cards();
  if (c.length !== n0 + 1 || c[n0][0] !== 'Couro endurecido' || !c[n0][1].includes('vestida') || c[n0][2] !== '✓ Vestida') problems.push(`ficha, adicionar o Couro: ${JSON.stringify(c)}`);
  // o Couro tem imagem do Armorium (ADR 0014): a versão comum, no lugar da folha armaduras.webp
  if (!(await page.eval(`!!document.querySelector('${card(0)} .eq-img.armorium img.eq-arte-img[src$="armorium/comum/couro.webp"]')`))) problems.push('ficha, o Couro sem a imagem comum do Armorium');
  const a1 = await abs();
  if (!a1.includes('1 peça vestida')) problems.push(`ficha, a Absorção com o Couro: ${a1}`);
  if (!(await combat()).includes('Armadura: Couro endurecido.')) problems.push(`ficha, o Combate sem o Couro: ${JSON.stringify(await combat())}`);
  // A personalizada nasce com o ajuste aberto; o nome entra como texto.
  await add('[data-arm-add]', 'c');
  const opened = await page.eval(`!document.querySelector('${card(1)} .eq-mod').hidden`);
  await typeIn(`${card(1)} input[data-arm-nome]`, '<b>Gib</b> & cia');
  await typeIn(`${card(1)} input[data-eqm$=":corte"]`, '9');
  const focusKept = await page.eval(`document.activeElement === document.querySelector('${card(1)} input[data-eqm$=":corte"]')`);
  c = await cards();
  const a2 = await abs();
  if (!opened || c[n0 + 1][0] !== '<b>Gib</b> & cia' || !focusKept || !a2.includes('Corte9') || !a2.includes('2 peças vestidas')) problems.push(`ficha, a armadura personalizada: aberta ${opened}, ${JSON.stringify(c[n0 + 1])}, foco ${focusKept}, ${a2}`);
  if (await page.eval("!!document.querySelector('#eq-armaduras .eq-peca-nome b, #combate b b')")) problems.push('ficha, o nome da armadura entrou como HTML');
  // Despir a personalizada: a Absorção volta à do Couro.
  await click(page, `${card(1)} [data-arm-vestir]`);
  c = await cards();
  if (c[n0 + 1][1].includes('vestida') || c[n0 + 1][2] !== 'Vestir' || (await abs()) !== a1) problems.push(`ficha, despir: ${JSON.stringify(c[n0 + 1])}, ${await abs()}`);
  // O ajuste do Couro: Impacto 9 marca a diferença; restaurar desfaz.
  await click(page, `${card(0)} [data-eqm-tog]`);
  await typeIn(`${card(0)} input[data-eqm$=":impacto"]`, '9');
  const adj = await page.eval(`[document.querySelector('${card(0)}').classList.contains('ajustado'), document.querySelector('${card(0)} input[data-eqm$=":impacto"]').closest('.eqm-c').classList.contains('dif'), document.querySelector('${card(0)} .eq-n').textContent]`);
  const a3 = await abs();
  await click(page, `${card(0)} [data-eqm-reset]`);
  const reset = await page.eval(`[document.querySelector('${card(0)}').classList.contains('ajustado'), !document.querySelector('${card(0)} .eq-mod').hidden]`);
  if (adj.join() !== 'true,true,Imp9' || !a3.includes('Impacto9') || reset.join() !== 'false,true' || (await abs()) !== a1) problems.push(`ficha, ajustar o Couro: ${adj.join()}, ${a3}, restaurar ${reset.join()}, ${await abs()}`);
  // A ordem pelo teclado.
  await focusSteady(page, card(1));
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'ArrowLeft', code: 'ArrowLeft', windowsVirtualKeyCode: 37 });
  await sleep(80);
  c = await cards();
  const st = await stored();
  if (c[n0][0] !== '<b>Gib</b> & cia' || st[n0] !== 'c-:<b>Gib</b> & cia') problems.push(`ficha, a ordem das armaduras: ${JSON.stringify(c)}, ${st}`);
  // O Combate com a espada e o escudo.
  // A peça nova entra no arsenal depois que o catálogo fecha: antes dela, o
  // "último card" é o anterior, e a mão ia para a peça errada (no CI em
  // depuração, "Conjunto em uso:  + Hoplon"). Espera a peça no fim, até 3 s.
  const lastIs = (name) => page.waitFor(`document.querySelector('#eq-arsenal .eq-peca:last-of-type .eq-peca-nome')?.textContent === ${JSON.stringify(name)}`, 3000).catch(() => {});
  await add('[data-ars-add]', 'a:espada-longa');
  await lastIs('Espada Longa');
  await click(page, '#eq-arsenal .eq-peca:last-of-type .eq-uso-op:nth-child(2)');
  await add('[data-ars-add]', 'e:redondo');
  await lastIs('Hoplon');
  await click(page, '#eq-arsenal .eq-peca:last-of-type .eq-uso-op:nth-child(3)');
  // O Combate se refaz depois do clique da mão: espera o conjunto em uso,
  // até 3 s; o critério de baixo é o mesmo.
  await page.waitFor("[...document.querySelectorAll('#combate .cmb')][0]?.textContent === 'Conjunto em uso: Espada Longa + Hoplon'", 3000).catch(() => {});
  const cb = await combat();
  if (cb[0] !== 'Conjunto em uso: Espada Longa + Hoplon' || !cb[1].startsWith('Ataque: Espada Longa') || !cb.some((l) => l.startsWith('Projétil rápido: você tem escudo hábil')) || !cb.some((l) => l.startsWith('Defesa por Bloqueio'))) problems.push(`ficha, o Combate com espada e escudo: ${JSON.stringify(cb)}`);
  // Excluir a personalizada: a confirmação da página; cancelar não tira.
  await click(page, `${card(0)} [data-arm-rm]`);
  await page.waitFor("!!document.querySelector('dialog.ui-dlg.perigo[open]')", 5000).catch(() => {});
  const msg = await page.eval("document.querySelector('dialog.ui-dlg.perigo[open] .ui-dlg-msg')?.textContent || ''");
  await click(page, 'dialog.ui-dlg.perigo[open] .ui-dlg-cancelar');
  // Espera negativa (tarefa 063): prova que a peça NÃO sai depois de
  // Cancelar, e não há evento de "não saiu" para esperar; 100 ms pegam uma
  // exclusão atrasada, como as outras esperas negativas da prova.
  await sleep(100);
  const kept = (await cards()).length;
  await click(page, `${card(0)} [data-arm-rm]`);
  await page.waitFor("!!document.querySelector('dialog.ui-dlg.perigo[open]')", 5000).catch(() => {});
  await click(page, 'dialog.ui-dlg.perigo[open] .ui-dlg-ok');
  // A armadura sai quando o diálogo fecha: espera a contagem final (até 3 s).
  await page.waitFor(`document.querySelectorAll('#eq-armaduras .eq-peca').length === ${n0 + 1}`, 3000).catch(() => {});
  c = await cards();
  if (msg !== 'Descartar <b>Gib</b> & cia?' || kept !== n0 + 2 || c.length !== n0 + 1 || c[n0][0] !== 'Couro endurecido') problems.push(`ficha, excluir a armadura: "${msg}", ${kept}, ${JSON.stringify(c)}`);
  // Recarregar volta igual.
  const before = { cards: await cards(), stored: await stored(), abs: await abs(), combat: await combat(), spent: (await read()).spent };
  await reloadAndWait(page);
  await page.waitFor(`document.querySelectorAll('#eq-armaduras .eq-peca').length === ${n0 + 1}`, 10000).catch(() => {});
  const after = { cards: await cards(), stored: await stored(), abs: await abs(), combat: await combat(), spent: (await read()).spent };
  if (JSON.stringify(before) !== JSON.stringify(after)) problems.push(`ficha, as armaduras ao recarregar: antes ${JSON.stringify(before)}, depois ${JSON.stringify(after)}`);
  return problems;
}

// Uma armadura e uma arma empunhada vindas de uma ficha importada (link #p=)
// com HTML e aspas no nome, na Absorção da armadura, no nome e na descrição
// da arma: nada nasce como elemento nem como atributo nas armaduras, na
// Absorção nem no Combate.
// (A ficha maliciosa: `plantArmorEvil`, em `checkSheetEvil`.)
function plantArmorEvil() {
  const evil = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const quote = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  return `
    s.equipamento = s.equipamento || {};
    s.equipamento.armaduras = [{ uid: 'mal2', base: 'couro', vestida: true, nome: ${JSON.stringify(evil)}, item: { origem: 'couro', nome: ${JSON.stringify(quote)}, tipo: 'armadura', tags: [], armadura: { classe: 'leve', soak: { impacto: ${JSON.stringify(quote)}, corte: 2, perfuracao: 1 }, resistPerf: 0, penalidade: 1 } } }];
    const w = { uid: 'mal3', ref: 'a:espada-longa', item: { origem: 'espada-longa', nome: ${JSON.stringify(evil)}, tipo: 'arma', descricao: ${JSON.stringify(quote)}, tags: [], arma: { classe: 'media', atrib: 'destreza', pericia: 'armas', dado: 1, danoBonus: 0, acerto: 1, defesaArma: 1, maos: 1, ticks: 6, tipoDano: 'corte', pen: 0 } } };
    s.equipamento.arsenal = [...(s.equipamento.arsenal || []), w];
    s.equipamento.conjuntos = [{ ativo: true, maoHabil: w, maoInabil: { ref: 'nada' } }];`;
}
async function checkSheetArmorEvil(page) {
  const problems = [];
  const evil = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const quote = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  await page.waitFor("!!document.querySelector('#eq-armaduras [data-arm-peca=\"mal2\"]')", 10000).catch(() => {});
  await page.eval("(() => { document.querySelectorAll('dialog[open]').forEach((d) => d.close()); document.querySelector('#eq-armaduras [data-arm-peca=\"mal2\"] [data-eqm-tog]')?.click(); return true; })()");
  // Espera o ajuste aberto (até 3 s) e mais 50 ms, para ainda pegar um
  // elemento malicioso que nasça depois.
  await page.waitFor("document.querySelector('#eq-armaduras [data-arm-peca=\"mal2\"] .eq-mod')?.hidden === false", 3000).catch(() => {});
  await new Promise((ok) => setTimeout(ok, 50));
  const r = await page.eval(`(() => {
    const boxes = ['eq-armaduras', 'eq-absorcao', 'combate'].map((id) => document.getElementById(id));
    const c = document.querySelector('#eq-armaduras [data-arm-peca="mal2"]');
    if (!c) return null;
    const cmb = document.getElementById('combate').textContent;
    // as imagens do Armorium (ADR 0014) vêm do índice, não do texto do jogador
    return {
      bad: boxes.reduce((n, b) => n + b.querySelectorAll('img:not(.eq-img.armorium > img.eq-arte-img):not(.eqv-op > img), [data-pwn], [onerror]').length, 0),
      nome: c.querySelector('.eq-peca-nome').textContent === ${JSON.stringify(evil)},
      open: !c.querySelector('.eq-mod').hidden,
      campo: c.querySelector('input[data-eqm="arm:mal2:impacto"]')?.getAttribute('value') === ${JSON.stringify(quote)},
      combate: cmb.includes('Ataque: ' + ${JSON.stringify(evil)}) && cmb.includes(${JSON.stringify(quote)}) && cmb.includes('Armadura: ' + ${JSON.stringify(evil)}),
      pwn: !!window.__pwn,
    };
  })()`);
  if (!r || r.bad || !r.open || !r.nome || !r.campo || !r.combate || r.pwn) problems.push(`ficha, armadura e arma com texto malicioso: ${JSON.stringify(r)}`);
  return problems;
}

// A foto da peça (fatia 10) entra na ficha guardada antes de recarregar: a
// primeira peça do arsenal ganha uma imagem do próprio site com
// enquadramento, e uma Cota de malha dá a arte do sistema para a ampliação.
async function seedSheetPhoto(page) {
  await page.eval(`(() => {
    const s = JSON.parse(localStorage.getItem('centelha:ficha'));
    const eq = (s.equipamento = s.equipamento || {});
    eq.arsenal = eq.arsenal && eq.arsenal.length ? eq.arsenal : [{ uid: 'foto1', ref: 'a:espada-longa' }];
    eq.arsenal[0].imagem = location.pathname.replace(/ficha\\/?$/, '') + 'assets/equipamento/escudos.webp';
    eq.arsenal[0].enquadramento = { zoom: 2, x: 0.5, y: -0.3 };
    eq.armaduras = [...(eq.armaduras || []), { uid: 'foto2', base: 'malha', vestida: false }];
    localStorage.setItem('centelha:ficha', JSON.stringify(s));
    return true;
  })()`);
}

// A fatia 10: o quadro da foto com o enquadramento guardado, a barra de zoom,
// o arrasto, o recarregar, o reenquadrar, a ampliação da foto
// e da arte (inteira, fecha com Esc e no fundo), as abas a
// 375 px com o teclado, os vitais e a barra fixa.
async function checkSheetPhoto(page) {
  const problems = [];
  await seedSheetPhoto(page);
  await reloadAndWait(page);
  const quad = '#eq-arsenal .eq-img.tem';
  await page.waitFor(`!!document.querySelector('${quad} .eq-foto') && document.querySelector('${quad} .eq-foto').complete`, 10000).catch(() => {});
  // A foto enquadrada (o critério do f0 logo abaixo), até 3 s.
  const styled = (z) => `(() => { const q = document.querySelector('${quad}'); const i = q?.querySelector('.eq-foto'); const tx = i?.style.getPropertyValue('--tx') || ''; return i.style.getPropertyValue('--z') === '${z}' && q.classList.contains('desloca') && tx.endsWith('px') && tx !== '0px'; })()`;
  await page.waitFor(styled('2'), 3000).catch(() => {});
  const frame = () => page.eval(`(() => { const q = document.querySelector('${quad}'); const i = q?.querySelector('.eq-foto'); const e = JSON.parse(localStorage.getItem('centelha:ficha')).equipamento.arsenal[0].enquadramento;
    return q && { cls: q.className, z: i.style.getPropertyValue('--z'), tx: i.style.getPropertyValue('--tx'), ty: i.style.getPropertyValue('--ty'), enq: e ? [e.zoom, e.x, e.y] : null, out: q.closest('.eq-peca, [data-ars-peca]')?.querySelector('[data-enq-v]')?.textContent }; })()`);
  const f0 = await frame();
  if (!f0 || f0.z !== '2' || !f0.cls.includes('desloca') || f0.tx === '0px' || !f0.tx.endsWith('px')) problems.push(`ficha, a foto guardada não abriu enquadrada: ${JSON.stringify(f0)}`);
  await page.eval(`(() => { document.querySelector('${quad}').closest('[data-ars-peca], .eq-peca').querySelector('[data-eqm-tog]').click(); return true; })()`);
  // o ajuste aberto põe a foto em enquadramento
  await page.waitFor(`!!document.querySelector('${quad}.enq') && !!document.querySelector('#eq-arsenal input[data-enq-z]')`, 3000).catch(() => {});
  await page.eval(`(() => { const r = document.querySelector('#eq-arsenal input[data-enq-z]'); r.value = '300'; r.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  await page.waitFor(styled('3'), 3000).catch(() => {});
  const f1 = await frame();
  if (!f1 || !f1.cls.includes('enq') || f1.z !== '3' || !f1.enq || f1.enq[0] !== 3 || f1.out !== '300%') problems.push(`ficha, o zoom da foto: ${JSON.stringify(f1)}`);
  const r = await stableCenter(page, `${quad}.enq`);
  if (r) {
    // O quadro da ficha (`.sheet-frame`) tem `content-visibility: auto`: logo
    // depois de rolar até a foto, antes de o navegador desenhar um quadro, o
    // conteúdo dele ainda está pulado e o clique cai no próprio quadro, não
    // na foto. Espera o ponto do clique cair na foto, até 3 s (como um dedo,
    // que só toca no que já está desenhado).
    await page.waitFor(`document.elementFromPoint(${r.x}, ${r.y})?.closest('.eq-img.enq') === document.querySelector('${quad}')`, 3000).catch(() => {});
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: r.x, y: r.y, button: 'left', clickCount: 1 });
    for (let k = 1; k <= 4; k++) await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r.x - 10 * k, y: r.y + 5 * k, button: 'left', buttons: 1 });
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: r.x - 40, y: r.y + 20, button: 'left', clickCount: 1 });
    // o enquadramento guardado muda e o quadro solta (o critério de baixo), até 3 s
    await page.waitFor(`(() => { const e = JSON.parse(localStorage.getItem('centelha:ficha')).equipamento.arsenal[0].enquadramento; return !!e && e.x !== ${JSON.stringify(f1?.enq?.[1] ?? null)} && e.y !== ${JSON.stringify(f1?.enq?.[2] ?? null)} && !document.querySelector('${quad}').classList.contains('puxando'); })()`, 3000).catch(() => {});
  }
  const f2 = await frame();
  if (!f2 || !f2.enq || f2.enq[1] === f1.enq?.[1] || f2.enq[2] === f1.enq?.[2] || f2.tx === f1.tx || f2.cls.includes('puxando')) problems.push(`ficha, o arrasto da foto: antes ${JSON.stringify(f1)}, depois ${JSON.stringify(f2)}`);
  await reloadAndWait(page);
  await page.waitFor(`!!document.querySelector('${quad} .eq-foto') && document.querySelector('${quad} .eq-foto').complete`, 10000).catch(() => {});
  // Cada passo daqui em diante espera o estado que ele confere (até 3 s), e a
  // mensagem, se não vier, diz o que veio (tarefa 063).
  const J = JSON.stringify;
  const settled = async (get, ok, what) => {
    let v;
    if ((await untilTrue(async () => ok((v = await get())))) === null) problems.push(late(what(v)));
    return v;
  };
  const f3 = await settled(frame, (f) => !!f && f.z === '3' && f.tx === f2?.tx && f.ty === f2?.ty && J(f.enq) === J(f2?.enq),
    (f) => `ficha, o enquadramento ao recarregar: antes ${J(f2)}, depois ${J(f)}`);
  await page.eval(`(() => { document.querySelector('${quad}').closest('[data-ars-peca], .eq-peca').querySelector('[data-eqm-tog]').click(); document.querySelector('#eq-arsenal [data-enq-reset]').click(); return true; })()`);
  await settled(frame, (f) => !!f && f.z === '1' && f.enq === null && f.out === '100%', (f) => `ficha, o reenquadrar: ${J(f)}`);
  // A ampliação: a foto, Esc; a arte inteira (na proporção da peça), o fundo.
  const lb = () => page.eval(`(() => { const lb = document.getElementById('eq-lightbox'), i = document.getElementById('eq-lb-img'), a = document.getElementById('eq-lb-arte'); const b = a.getBoundingClientRect();
    return { lb: lb.hidden, img: i.hidden ? '' : i.getAttribute('src'), arte: a.hidden ? '' : a.className, ar: b.height ? b.width / b.height : 0, cab: b.bottom <= innerHeight && b.right <= innerWidth, cap: document.getElementById('eq-lb-cap').textContent, ov: document.body.style.overflow }; })()`);
  await page.eval(`(() => { document.querySelector('${quad} .eq-img-zoom').click(); return true; })()`);
  await settled(lb, (l) => !l.lb && l.img.endsWith('escudos.webp') && !!l.cap && l.ov === 'hidden', (l) => `ficha, a ampliação da foto não abriu: ${J(l)}`);
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await settled(lb, (l) => l.lb && !l.ov, (l) => `ficha, o Esc não fechou a ampliação da foto: ${J(l)}`);
  // as armaduras do catálogo têm imagem do Armorium (ADR 0014): a lupa amplia a imagem inteira
  const piece = await page.eval("(() => { const z = document.querySelector('#eq-armaduras .eq-img.armorium [data-eq-zoom]'); if (!z) return null; z.click(); return z.getAttribute('data-eq-zoom'); })()");
  if (!piece) problems.push('ficha, sem a imagem de armadura para ampliar');
  else await settled(lb, (l) => !l.lb && l.img === piece && /armorium\/comum\/[a-z-]+\.webp$/.test(l.img) && !!l.cap && l.ov === 'hidden', (l) => `ficha, a ampliação da imagem da armadura: ${piece}, ${J(l)}`);
  await page.eval("(() => { document.getElementById('eq-lightbox').click(); return true; })()");
  await settled(lb, (l) => l.lb && !l.ov, (l) => `ficha, o clique no fundo não fechou a ampliação da arte: ${J(l)}`);
  // Vitais e barra fixa.
  const vit = await page.eval("[document.getElementById('fvitais').textContent, document.getElementById('fx-xp').textContent, document.getElementById('xpRem').textContent]");
  if (!/^PV.+Def.+En.+Mana/.test(vit[0]) || vit[0].includes('\u2014') || vit[1] !== `Restam ${vit[2]} XP`) problems.push(`ficha, os vitais e a barra: ${JSON.stringify(vit)}`);
  // As abas a 375 px: ARIA, clique, teclado; e de volta à mesa.
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  const tabs = () => page.eval(`(() => { const on = [...document.querySelectorAll('.ftab.on')].map((t) => t.dataset.ftab); const sel = document.querySelector('.ftab-bar [aria-selected="true"]');
    return { abas: document.body.classList.contains('ficha-abas'), on: [...new Set(on)].join(), sel: sel?.id, foco: document.activeElement?.id, hist: !!document.querySelector('.ftab-bar [data-ftab="historia"]'), aria: [...document.querySelectorAll('.ftab-bar button')].every((b) => b.id === 'ftab-bt-' + b.dataset.ftab && (b.getAttribute('aria-controls') || '').split(' ').every((id) => document.getElementById(id)?.getAttribute('aria-labelledby') === b.id)), fita: !document.querySelector('.ftab-fita')?.hidden, last: [...document.querySelectorAll('.ftab-bar button')].pop()?.id }; })()`);
  await settled(tabs, (t) => t.abas && t.on === 'atrib' && !t.hist && t.aria && t.fita, (t) => `ficha, as abas do celular a 375 px: ${J(t)}`);
  await click(page, '#ftab-bt-equip');
  await settled(tabs, (t) => t.on === 'equip' && t.sel === 'ftab-bt-equip', (t) => `ficha, o clique na aba do equipamento: ${J(t)}`);
  await focusSteady(page, '#ftab-bt-equip');
  const key = async (key, code) => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code });
  };
  await key('ArrowRight', 39);
  await settled(tabs, (t) => !!t.sel && t.sel !== 'ftab-bt-equip' && t.foco === t.sel, (t) => `ficha, a seta para a direita nas abas: ${J(t)}`);
  await key('End', 35);
  await settled(tabs, (t) => t.sel === t.last && t.foco === t.sel, (t) => `ficha, o End nas abas: ${J(t)}`);
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await settled(tabs, (t) => !t.abas && t.on.split(',').length >= 5, (t) => `ficha, as abas de volta à mesa: ${J(t)}`);
  return problems;
}

// A foto vinda de um link #p= (plantada no `checkSheetEvil`): `javascript:`,
// `data:` e o caminho de outro servidor não viram `src` (a peça mostra a
// arte); a aspa no endereço do próprio site fica dentro do atributo. A aspa
// vai na consulta de uma imagem que existe, para o carregamento não falhar.
function photoEvil() {
  return "location.pathname.split('ficha')[0] + 'assets/equipamento/escudos.webp?\"><b data-pwn onerror=window.__pwn=1>x</b>'";
}
function plantPhotoEvil() {
  return `
    const wp = (uid, imagem) => ({ uid, ref: 'a:espada-longa', imagem, enquadramento: { zoom: 2, x: 1, y: 1 } });
    s.equipamento.arsenal = [...(s.equipamento.arsenal || []), wp('img1', 'javascript:window.__pwn=1'), wp('img2', 'data:image/svg+xml,<svg onload=window.__pwn=1>'), wp('img3', '//x.invalid/a.webp'), wp('img4', ${photoEvil()})];`;
}
async function checkSheetPhotoEvil(page) {
  const problems = [];
  await page.waitFor("!!document.querySelector('#eq-arsenal [data-ars=\"img4\"]')", 10000).catch(() => {});
  const r = await page.eval(`(() => {
    const quote = ${photoEvil()};
    const b = document.getElementById('eq-arsenal');
    // as imagens do Armorium (ADR 0014) são do sistema: só a foto do jogador conta
    const imgs = [...b.querySelectorAll('img')].filter((i) => !i.matches('.eq-img.armorium > img.eq-arte-img, .eqv-op > img'));
    const q = b.querySelector('[data-eq-quadro="ars:img4"]');
    return { n: imgs.length, src: q?.querySelector('img')?.getAttribute('src') === quote, zoom: q?.querySelector('[data-eq-zoom]')?.getAttribute('data-eq-zoom') === quote, arte: ['img1', 'img2', 'img3'].filter((u) => b.querySelector('[data-ars="' + u + '"] > .eq-img.arte')).length, bad: b.querySelectorAll('[data-pwn], [onerror], [onload]').length, pwn: !!window.__pwn };
  })()`);
  if (!r || r.n !== 1 || !r.src || !r.zoom || r.arte !== 3 || r.bad || r.pwn) problems.push(`ficha, a foto com endereço malicioso: ${JSON.stringify(r)}`);
  return problems;
}

// As bolsas, a massa e a seção de Peso, Arremesso e Corrida (fatia 9): o
// nome da bolsa como texto, as linhas (peso, + linha, remover), a carga
// mudando com a bolsa e com a armadura, a massa escrita e apagada, a carga
// escrita à mão sem perder o foco, os dois gráficos e recarregar.
async function checkSheetStrength(page) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  await page.eval("(() => { history.replaceState(null, '', location.pathname); return true; })()");
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('#eq-bolsas .bolsa') && !!document.querySelector('#forca-arremesso .fa-head')", 10000).catch(() => {});
  const typeIn = async (sel, text) => {
    await focusSteady(page, sel, true);
    if (text) await page.send('Input.insertText', { text });
    else await page.eval(`(() => { const i = document.querySelector('${sel}'); i.value = ''; i.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    await sleep(80);
  };
  const ph = () => page.eval("document.querySelector('[data-fa-carga]').placeholder");
  const rows = (i) => page.eval(`document.querySelectorAll('#eq-bolsas .bolsa:nth-of-type(${i + 1}) tbody tr').length`);
  const stored = () => page.eval("JSON.stringify(JSON.parse(localStorage.getItem('centelha:ficha')).bolsas)");
  const load0 = await ph();
  await typeIn('[data-bolsa-nome="0"]', '<b>Saco</b> & cia');
  await typeIn('[data-bolsa="0:0:peso"]', '2,5');
  const focusKept = await page.eval("document.activeElement === document.querySelector('[data-bolsa=\"0:0:peso\"]')");
  const load1 = await ph();
  const kgOf = (t) => Number(String(t).replace(',', '.'));
  if (Math.abs(kgOf(load1) - kgOf(load0) - 2.5) > 0.05 || !focusKept || !(await stored()).includes('"nome":"<b>Saco</b> & cia"')) problems.push(`ficha, a bolsa: carga ${load0} e ${load1}, foco ${focusKept}, ${await stored()}`);
  if (await page.eval("!!document.querySelector('#eq-bolsas b')")) problems.push('ficha, o nome da bolsa entrou como HTML');
  const r0 = await rows(1);
  await click(page, '[data-bolsa-add="1"]');
  const r1 = await rows(1);
  await click(page, '[data-bolsa-rm="1:0"]');
  const r2 = await rows(1);
  if (r1 !== r0 + 1 || r2 !== r0) problems.push(`ficha, + linha e remover: ${r0}, ${r1}, ${r2}`);
  await typeIn('#corpo-massa', '90');
  const m1 = await page.eval("[document.querySelector('#forca-arremesso .fa-linha').textContent, document.getElementById('corpo-massa-nota').textContent]");
  await typeIn('#corpo-massa', '');
  const m2 = await page.eval("[document.querySelector('#forca-arremesso .fa-linha').textContent, document.getElementById('corpo-massa-nota').textContent]");
  if (!m1[0].includes('Massa 90 kg') || !m1[1].startsWith('Massa escrita por você') || m2[0].includes('Massa 90 kg') || !m2[1].startsWith('Campo vazio')) problems.push(`ficha, a massa: ${JSON.stringify([m1, m2])}`);
  // A armadura vestida pesa na carga.
  await click(page, '[data-arm-add]');
  await page.waitFor("!!document.querySelector('dialog.eq-catalogo[open]')", 5000).catch(() => {});
  await click(page, 'dialog.eq-catalogo .ui-dlg-op[data-v="malha"]');
  // O catálogo fecha e a carga muda: espera os dois (até 3 s), como o `add`
  // das outras conferências.
  await page.waitFor(`!document.querySelector('dialog.eq-catalogo') && document.querySelector('[data-fa-carga]').placeholder !== ${JSON.stringify(load1)}`, 3000).catch(() => {});
  const load2 = await ph();
  if (load2 === load1) problems.push(`ficha, a carga sem a armadura vestida: ${load2}`);
  const v0 = await page.eval("document.querySelector('[data-fa-velatual]').textContent");
  await typeIn('[data-fa-carga]', '60');
  const carga = await page.eval("[document.activeElement === document.querySelector('[data-fa-carga]'), document.querySelector('[data-fa-velatual]').textContent, JSON.parse(localStorage.getItem('centelha:ficha')).cargaAtual]");
  if (!carga[0] || carga[1] === v0 || carga[2] !== '60') problems.push(`ficha, a carga atual: ${JSON.stringify(carga)}, antes ${v0}`);
  // Os gráficos.
  await click(page, '[data-fa-graf="arremesso"]');
  const g1 = await page.eval("(() => { const d = document.querySelector('dialog.fa-painel[open]'); return d && [d.querySelector('.ui-dlg-tit').textContent, d.querySelector('polyline.curve').getAttribute('points').split(' ').length, d.querySelector('[data-fa-esc=\"lin\"]').getAttribute('aria-pressed')]; })()");
  await click(page, 'dialog.fa-painel[open] [data-fa-esc="log"]');
  const g2 = await page.eval("document.querySelector('dialog.fa-painel[open] [data-fa-esc=\"log\"]')?.getAttribute('aria-pressed')");
  await click(page, 'dialog.fa-painel[open] .ui-dlg-x');
  await click(page, '[data-fa-graf="velocidade"]');
  const g3 = await page.eval("(() => { const d = document.querySelector('dialog.fa-painel[open]'); return d && [d.querySelector('.ui-dlg-tit').textContent, d.querySelector('polyline.curve').getAttribute('points').split(' ').length]; })()");
  await click(page, 'dialog.fa-painel[open] .ui-dlg-x');
  await page.waitFor("!document.querySelector('dialog.fa-painel')", 3000).catch(() => {});
  if (!g1 || !g1[0].startsWith('Arremesso × Peso · FAA') || g1[1] !== 242 || g1[2] !== 'true' || g2 !== 'true' || !g3 || !g3[0].startsWith('Velocidade × Peso · P') || g3[1] !== 245 || (await page.eval("!!document.querySelector('dialog.fa-painel')"))) problems.push(`ficha, os gráficos: ${JSON.stringify([g1, g2, g3])}`);
  // Recarregar volta igual.
  const snap = () => page.eval("[document.getElementById('eq-bolsas').innerHTML, [...document.querySelectorAll('#eq-bolsas input')].map((i) => i.value).join('|'), document.getElementById('forca-arremesso').innerHTML.replace(/<a class=\"ref\"[^>]*>([^<]*)<\\/a>/g, '$1').replace(/(data-fa-carga=\"\") value=\"[^\"]*\"/, '$1'), document.querySelector('[data-fa-carga]').value, document.getElementById('corpo-massa-nota').textContent]");
  const before = await snap();
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('#forca-arremesso .fa-head')", 10000).catch(() => {});
  const after = await snap();
  if (JSON.stringify(before) !== JSON.stringify(after)) {
    const [x, y] = [JSON.stringify(before), JSON.stringify(after)];
    let i = 0;
    while (i < x.length && x[i] === y[i]) i++;
    problems.push(`ficha, as bolsas e a força ao recarregar: antes ...${x.slice(Math.max(0, i - 200), i + 200)}, depois ...${y.slice(Math.max(0, i - 200), i + 200)}`);
  }
  return problems;
}

// Bolsas e carga de uma ficha importada (link #p=) com HTML e aspas no nome
// da bolsa, no item, no peso, no preço, no total e na carga atual: nada nasce
// como elemento nem como atributo nas bolsas nem na seção de força.
function plantStrengthEvil() {
  const evil = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const quote = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  return `
    s.bolsas = [{ nome: ${JSON.stringify(evil)}, pesoTotal: ${JSON.stringify(quote)}, itens: [{ item: ${JSON.stringify(evil)}, peso: ${JSON.stringify(quote)}, preco: ${JSON.stringify(quote)} }] }];
    s.cargaAtual = ${JSON.stringify(quote)};`;
}
async function checkSheetStrengthEvil(page) {
  const problems = [];
  const evil = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const quote = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  await page.waitFor("!!document.querySelector('#eq-bolsas [data-bolsa-nome=\"0\"]')", 10000).catch(() => {});
  const r = await page.eval(`(() => {
    const boxes = ['eq-bolsas', 'forca-arremesso'].map((id) => document.getElementById(id));
    const v = (sel) => document.querySelector(sel)?.getAttribute('value');
    return {
      bad: boxes.reduce((n, b) => n + b.querySelectorAll('img, [data-pwn], [onerror]').length, 0),
      nome: v('[data-bolsa-nome="0"]') === ${JSON.stringify(evil)},
      aria: document.querySelector('[data-bolsa-peso="0"]')?.getAttribute('aria-label') === 'Peso total de ' + ${JSON.stringify(evil)} + ', em quilos',
      campos: v('[data-bolsa="0:0:item"]') === ${JSON.stringify(evil)} && v('[data-bolsa="0:0:peso"]') === ${JSON.stringify(quote)} && v('[data-bolsa="0:0:preco"]') === ${JSON.stringify(quote)} && v('[data-bolsa-peso="0"]') === ${JSON.stringify(quote)},
      carga: v('[data-fa-carga]') === ${JSON.stringify(quote)},
      pwn: !!window.__pwn,
    };
  })()`);
  if (!r || r.bad || !r.nome || !r.aria || !r.campos || !r.carga || r.pwn) problems.push(`ficha, bolsas e carga com texto malicioso: ${JSON.stringify(r)}`);
  return problems;
}

// Uma peça de catálogo cujo item guardado traz HTML e aspas no dado e no
// acerto (ficha importada ou link #p=): nada nasce como elemento nem como
// atributo em #eq-arsenal, nem no card nem no painel de ajuste aberto.
function plantArsenalEvil() {
  const dice = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const acc = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  return `
    s.equipamento = s.equipamento || {};
    s.equipamento.arsenal = [{ uid: 'mal1', ref: 'a:espada-longa', item: { origem: 'espada-longa', nome: 'Espada Longa', tipo: 'arma', tags: [], arma: { classe: 'media', atrib: 'destreza', pericia: 'armas', dado: ${JSON.stringify(dice)}, danoBonus: 0, acerto: ${JSON.stringify(acc)}, defesaArma: 1, maos: 1, ticks: 6, tipoDano: 'corte', pen: 0 } } }];`;
}
async function checkSheetArsenalEvil(page) {
  const problems = [];
  const dice = '<img src=x onerror=window.__pwn=1 data-pwn>';
  const acc = '"><b data-pwn onerror=window.__pwn=1>x</b>';
  await page.waitFor("!!document.querySelector('#eq-arsenal [data-ars=\"mal1\"]')", 10000).catch(() => {});
  // o aviso do piso abre por cima (a mesma ficha traz os Atributos maliciosos)
  await page.eval("(() => { document.querySelectorAll('dialog[open]').forEach((d) => d.close()); return true; })()");
  await page.eval("(() => { document.querySelector('#eq-arsenal [data-ars=\"mal1\"] [data-eqm-tog]')?.click(); return true; })()");
  // Espera o ajuste aberto (até 3 s) e mais 50 ms, para ainda pegar um
  // elemento malicioso que nasça depois.
  await page.waitFor("document.querySelector('#eq-arsenal [data-ars=\"mal1\"] .eq-mod')?.hidden === false", 3000).catch(() => {});
  await new Promise((ok) => setTimeout(ok, 50));
  const r = await page.eval(`(() => {
    const c = document.querySelector('#eq-arsenal [data-ars="mal1"]');
    if (!c) return null;
    const box = document.getElementById('eq-arsenal');
    const field = (k) => c.querySelector('input[data-eqm="ars:mal1:' + k + '"]')?.getAttribute('value');
    return {
      bad: box.querySelectorAll('img:not([data-eq-foto="ars:img4"]):not(.eq-img.armorium > img.eq-arte-img):not(.eqv-op > img), [data-pwn], [onerror], b b, .eq-n b:not(:first-child)').length,
      open: !c.querySelector('.eq-mod').hidden,
      dano: c.querySelectorAll('.eq-n')[2]?.textContent.includes('<img src=x'),
      dado: field('dado') === ${JSON.stringify(dice)},
      acerto: field('acerto') === ${JSON.stringify(acc)},
      pwn: !!window.__pwn,
    };
  })()`);
  if (!r || r.bad || !r.open || !r.dano || !r.dado || !r.acerto || r.pwn) problems.push(`ficha, uma peça com dado e acerto maliciosos: ${JSON.stringify(r)}`);
  return problems;
}

// O aviso do piso racial com um Atributo de texto malicioso vindo do link
// #p=: o texto fica abaixo do piso e abre o aviso, que o mostra como texto,
// sem elemento nem atributo novo.
// sem aspas: o aviso mostra o valor em JSON, e aspas sairiam com barra
function floorEvil() {
  return '<img src=x onerror=window.__pwn=1 data-pwn>';
}
function plantFloorNotice() {
  return `
    for (const k of Object.keys(s.atributos || {})) s.atributos[k] = ${JSON.stringify(floorEvil())};`;
}
async function checkSheetFloorNotice(page) {
  const problems = [];
  const evil = floorEvil();
  await page.waitFor("!!document.querySelector('dialog.ui-dlg-painel[open]')", 10000).catch(() => {});
  const r = await page.eval(`(() => {
    const d = document.querySelector('dialog.ui-dlg-painel[open]');
    if (!d) return null;
    const out = { items: d.querySelectorAll('li').length, bad: d.querySelectorAll('img, [data-pwn], [onerror]').length, text: d.querySelector('li')?.textContent.includes(${JSON.stringify(evil)}), pwn: !!window.__pwn };
    d.close();
    return out;
  })()`);
  if (!r || !r.items || r.bad || !r.text || r.pwn) problems.push(`ficha, o aviso do piso com um Atributo de texto malicioso: ${JSON.stringify(r)}`);
  return problems;
}

// As marcas do glossário da ficha vazia contra `SHEET_REFS`, o cartão do
// hover, o diálogo, o redesenho e o escape (fatia 11, parte 1).
/** O centro de `sel` depois de a rolagem assentar, conferido com
 * `elementFromPoint`: se o ponto não cai no alvo, rola de novo e espera. */
async function pointOf(page, sel, rect) {
  let at = rect;
  for (let i = 0; i < 5; i++) {
    await settleScroll(page);
    const hit = await page.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); const h = document.elementFromPoint(${at.x}, ${at.y}); return !!e && (e === h || e.contains(h)); })()`);
    if (hit) return at;
    at = (await stableCenter(page, sel)) ?? at;
  }
  return at;
}

async function checkSheetRefs(page) {
  const problems = [];
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); history.replaceState(null, '', location.pathname); return true; })()");
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('#forca-arremesso th a.ref') && !!document.querySelector('#fvitais a.ref')", 10000).catch(() => {});
  const list = () => page.eval(`[...document.querySelectorAll('main a.ref[data-ref]')].map((a) => { const r = a.closest('${SHEET_REF_ROOTS}'); return a.dataset.ref + '|' + a.textContent + (r ? '|' + r.id : ''); })`);
  const same = (got, label) => {
    if (JSON.stringify(got) === JSON.stringify(SHEET_REFS)) return;
    const i = SHEET_REFS.findIndex((x, k) => got[k] !== x);
    problems.push(`ficha, as marcas ${label}: ${got.length} de ${SHEET_REFS.length}, a primeira diferente na posição ${i}: ${got[i]} em vez de ${SHEET_REFS[i]}`);
  };
  same(await list(), 'da ficha vazia');
  // O cartão do hover num nome de cada trecho: o nome do item do ref-data.
  const names = await page.eval("Object.fromEntries(JSON.parse(document.getElementById('ref-data').textContent).map((x) => [x.id, x.name]))");
  // (os vitais só aparecem no celular: a marca deles está na lista acima)
  for (const [root, id] of [['xpBreak', 'virtude'], ['attrs', 'forca'], ['power', 'compaixao'], ['skills', 'armas'], ['secondary', 'sec-acerto-arcano'], ['forca-arremesso', 'ticks']]) {
    const sel = `#${root} a.ref[data-ref="${id}"]`;
    // O ponteiro de verdade. A rolagem fecha o cartão, como no site atual: a
    // marca vem à vista, a rolagem assenta e o ponto é conferido antes do
    // hover (se não for da marca, rola de novo e espera).
    const rect = await stableCenter(page, sel);
    if (!rect) { problems.push(`ficha, sem a marca ${sel}`); continue; }
    const at = await pointOf(page, sel, rect);
    // Diagnóstico da tarefa 056: tirar quando o caso do clique perdido nas Técnicas fechar ou ficar 2 semanas sem repetir.
    // Para o relatório, se reprovar: o que acontece do hover em diante (as
    // rolagens, o mouseover nas marcas e o cartão entrando e saindo), em ms
    // desde o hover. Só observa; não muda a página.
    await page.eval(`(() => { const t0 = performance.now(); const ms = () => Math.round(performance.now() - t0); const log = window.__p2refs = { rolagens: [], over: [], cartao: [] };
      const sc = () => log.rolagens.push([ms(), Math.round(scrollY)]); addEventListener('scroll', sc, true);
      const ov = (e) => { const a = e.target.closest && e.target.closest('a.ref'); log.over.push([ms(), a ? a.dataset.ref : e.target.tagName]); }; addEventListener('mouseover', ov, true);
      const mo = new MutationObserver((ls) => { for (const l of ls) { for (const n of l.addedNodes) if (n.classList?.contains('ref-pop')) log.cartao.push([ms(), 'abriu']); for (const n of l.removedNodes) if (n.classList?.contains('ref-pop')) log.cartao.push([ms(), 'fechou']); } }); mo.observe(document.body, { childList: true });
      log.off = () => { removeEventListener('scroll', sc, true); removeEventListener('mouseover', ov, true); mo.disconnect(); };
      return true; })()`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y });
    await page.waitFor(`document.querySelector('.ref-pop')?.textContent.includes(${JSON.stringify(names[id] ?? '')}) ?? false`, 3000).catch(() => {});
    const pop = await page.eval("document.querySelector('.ref-pop')?.textContent ?? ''");
    const seen = await page.eval(`(() => { const l = window.__p2refs; l.off(); const a = document.querySelector('${sel}'); const r = a.getBoundingClientRect(); const h = document.elementFromPoint(${at.x}, ${at.y}); return { ponto: [${Math.round(at.x)}, ${Math.round(at.y)}], centro: [Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)], alvo: h ? h.outerHTML.slice(0, 80) : null, scrollY: Math.round(scrollY), rolagens: l.rolagens.slice(0, 8), nRolagens: l.rolagens.length, over: l.over.slice(0, 6), cartao: l.cartao.slice(0, 6) }; })()`);
    if (!names[id] || !pop.includes(names[id])) problems.push(`ficha, o cartão de ${sel}: ${JSON.stringify(pop.slice(0, 120))}, esperado ${names[id]}, ${JSON.stringify(seen)}`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    await page.waitFor("!document.querySelector('.ref-pop')", 3000).catch(() => {});
  }
  // O clique abre o diálogo com a régua, sem sair da página (no nome de um
  // traço é o modal do traço, igual ao verbete no caso da Força).
  const path = await page.eval('location.pathname');
  await click(page, '#attrs a.ref[data-ref="forca"]');
  await page.waitFor("document.querySelector('.ref-modal')?.open", 3000).catch(() => {});
  const dlg = await page.eval("(() => { const m = document.querySelector('.ref-modal'); return [m.open, m.querySelector('.ref-modal-body b')?.textContent, m.querySelectorAll('.rm-niveis .rm-lv').length, location.pathname]; })()");
  if (!dlg[0] || dlg[1] !== 'Força' || dlg[2] !== 6 || dlg[3] !== path) problems.push(`ficha, o clique em Força: ${JSON.stringify(dlg)}`);
  await page.eval("(() => { document.querySelector('.ref-modal').close(); return true; })()");
  // Diferença de propósito: a marca sobrevive ao redesenho (no site atual o
  // clique numa bolinha apaga as dos vitais, do XP e da tabela de força).
  const xp = () => page.eval("document.getElementById('xpSpent').textContent");
  const xp0 = await xp();
  await click(page, '#attrs .dots[data-key="forca"] .dot:nth-child(3)');
  // O XP muda quando a ficha redesenha; as marcas vêm no mesmo desenho (se não
  // vierem em 3 s, a comparação abaixo mostra a diferença).
  if ((await untilTrue(async () => (await xp()) !== xp0)) === null) problems.push(late(`ficha, o clique na bolinha de Força não mudou o XP (${xp0})`));
  let after;
  await untilTrue(async () => JSON.stringify(after = await list()) === JSON.stringify(SHEET_REFS));
  same(after, 'depois de redesenhar');
  // Escape: o nome de uma Secundária livre igual a um nome marcado, com HTML,
  // fica no campo, sem marca e sem virar elemento.
  const evil = '<b data-pwn>Acerto Arcano</b>';
  await focusSteady(page, '[data-livre="livre-1"]', true);
  await page.send('Input.insertText', { text: evil });
  await page.eval("(() => { const i = document.querySelector('[data-livre=\"livre-1\"]'); i.dispatchEvent(new Event('change', { bubbles: true })); i.blur(); return true; })()");
  // O nome gravado na ficha guardada, antes de recarregar.
  if ((await until(page, `(localStorage.getItem('centelha:ficha') ?? '').includes(${JSON.stringify(JSON.stringify(evil).slice(1, -1))})`)) === null) {
    problems.push(late('ficha, o nome da Secundária livre não foi guardado'));
  }
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('[data-livre=\"livre-1\"]')", 10000).catch(() => {});
  const free = await page.eval("[document.querySelector('[data-livre=\"livre-1\"]').value, !!document.querySelector('main [data-pwn]'), document.querySelectorAll('#secondary a.ref[data-ref=\"sec-acerto-arcano\"]').length]");
  if (free[0] !== evil || free[1] || free[2] !== 1) problems.push(`ficha, a Secundária livre com HTML: ${JSON.stringify(free)}`);
  return problems;
}

// A 375 px, a ficha fora do layout preguiçoso (`content-visibility: auto`,
// que faz do quadro o contêiner dos `fixed` e recorta a pintura): o painel do
// ⋯ fica preso à janela (o mesmo lugar depois de rolar, dentro da tela, sem
// ancestral que o recorte) e os oito cantos da moldura saem inteiros.
async function checkSheetFrame(page) {
  const problems = [];
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  await reloadAndWait(page);
  await page.waitFor("document.body.classList.contains('ficha-abas') && !!document.getElementById('fx-mais')", 10000).catch(() => {});
  const READ = `(() => {
    const clips = (e) => { const out = []; for (let a = e.parentElement; a && a !== document.documentElement; a = a.parentElement) { const s = getComputedStyle(a); if (s.contentVisibility === 'auto' || /paint|strict|content/.test(s.contain) || s.overflow !== 'visible') { const A = a.getBoundingClientRect(), B = e.getBoundingClientRect(); if (B.left < A.left - 0.5 || B.top < A.top - 0.5 || B.right > A.right + 0.5 || B.bottom > A.bottom + 0.5) out.push((a.className || a.tagName).toString().split(' ')[0]); } } return out; };
    const p = document.getElementById('painel'); const b = p.getBoundingClientRect();
    return { rect: [b.left, b.top, b.right, b.bottom].map(Math.round), tela: [innerWidth, innerHeight], pos: getComputedStyle(p).position, painel: clips(p),
      cantos: [...document.querySelectorAll('.sheet-frame .corner')].map((c) => clips(c).join()).filter(Boolean), n: document.querySelectorAll('.sheet-frame .corner').length,
      cv: [...document.querySelectorAll('.fdeck, .sheet-frame, .fx-bar, .eq-lb')].filter((e) => getComputedStyle(e).contentVisibility === 'auto').length };
  })()`;
  const inside = (r, t) => r[0] >= 0 && r[1] >= 0 && r[2] <= t[0] && r[3] <= t[1] && r[2] > r[0] && r[3] > r[1];
  await page.eval("(() => { window.scrollTo({ top: 0, behavior: 'instant' }); document.getElementById('fx-mais').click(); return true; })()");
  // O painel aberto: preso à janela e dentro dela.
  let a;
  if ((await untilTrue(async () => { a = await page.eval(READ); return a.pos === 'fixed' && inside(a.rect, a.tela); })) === null) {
    problems.push(late(`ficha, o painel do ⋯ a 375 px não abriu preso à janela: ${JSON.stringify(a)}`));
  }
  await page.eval("window.scrollTo({ top: 1500, behavior: 'instant' })");
  // A rolagem feita e desenhada: o scrollY chegou e passaram dois quadros.
  if ((await until(page, 'Math.abs(scrollY - 1500) < 1 || scrollY >= document.documentElement.scrollHeight - innerHeight - 1')) === null) problems.push(late('ficha, a rolagem a 1500 px com o painel do ⋯ aberto'));
  await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const b = await page.eval(READ);
  if (a.pos !== 'fixed' || !inside(a.rect, a.tela) || JSON.stringify(a.rect) !== JSON.stringify(b.rect) || a.painel.length || b.painel.length) problems.push(`ficha, o painel do ⋯ a 375 px não ficou preso à janela: ${JSON.stringify([a, b])}`);
  if (a.n !== 8 || a.cantos.length || a.cv) problems.push(`ficha, os cantos da moldura a 375 px: ${a.n} cantos, recortados por ${JSON.stringify(a.cantos)}, ${a.cv} blocos com content-visibility`);
  await page.eval("(() => { document.getElementById('fx-mais').click(); window.scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await reloadAndWait(page);
  return problems;
}

// Os balões dos Derivados (fatia 11, parte 2): em três fichas da referência
// (`tests/parity/derived-terms.json`, gerada do site atual), o rótulo, o valor
// e o `data-calc` das 16 linhas, caractere a caractere: a ficha nova (a
// página sem ficha guardada contra `nova-humano`), uma com armadura e escudo
// (`arma/espada-longa`) e uma de Raça com fração de deslocamento (`raca/gnomo`).
// E o balão: o mouse num valor mostra a frase no `.calcpop`, e sair esconde.
async function checkSheetDerived(page) {
  const problems = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const ref = JSON.parse(readFileSync(new URL('../../tests/parity/derived-terms.json', import.meta.url), 'utf8'));
  const rowsOf = (id) => ref.cases.find((c) => c.id === id)?.rows;
  const read = () => page.eval("[...document.querySelectorAll('#derived .derv')].map((d) => ({ label: d.querySelector('.dl').textContent, value: d.querySelector('.dv').textContent, calc: d.querySelector('.dv').getAttribute('data-calc') }))");
  for (const id of ['nova-humano', 'arma/espada-longa', 'raca/gnomo']) {
    const sheet = id === 'nova-humano' ? null : ref.cases.find((c) => c.id === id)?.sheet;
    await page.eval(`(() => { ${sheet ? `localStorage.setItem('centelha:ficha', ${JSON.stringify(JSON.stringify(sheet))});` : "localStorage.removeItem('centelha:ficha');"} history.replaceState(null, '', location.pathname); return true; })()`);
    await reloadAndWait(page);
    await page.waitFor("document.querySelectorAll('#derived .derv').length === 16", 10000).catch(() => {});
    const got = await read();
    const want = rowsOf(id);
    if (!want) { problems.push(`ficha, os Derivados: sem a ficha ${id} na referência`); continue; }
    const i = want.findIndex((w, k) => !got[k] || got[k].label !== w.label || got[k].value !== w.value || got[k].calc !== w.calc);
    if (got.length !== want.length || i >= 0) problems.push(`ficha, os Derivados de ${id}: ${got.length} linhas, a primeira diferente é a ${i}: ${JSON.stringify(got[i])} em vez de ${JSON.stringify(want[i])}`);
  }
  // O balão, pelo mouse (a ficha da Raça com fração está aberta, com os
  // Derivados contraídos: a primeira linha fica à vista).
  const sel = '#derived .derv:nth-child(1) .dv';
  const rect = await stableCenter(page, sel);
  if (!rect) return [...problems, 'ficha, o balão dos Derivados: o primeiro valor não está à vista'];
  await settleScroll(page);
  // O ponteiro de verdade, depois de a rolagem assentar, e só num ponto que
  // é do valor (se não for, rola de novo e espera). As esperas são pelo
  // estado final, sem sono fixo.
  const display = "(() => { const c = document.querySelector('.calcpop'); return c ? getComputedStyle(c).display : null; })()";
  const at = await pointOf(page, sel, rect);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y });
  await page.waitFor(`${display} === 'block'`, 3000).catch(() => {});
  const open = await page.eval(`(() => { const c = document.querySelector('.calcpop'); return c && [getComputedStyle(c).display, c.textContent === document.querySelector('${sel}').getAttribute('data-calc'), c.children.length, c.parentElement === document.body]; })()`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await page.waitFor(`${display} === 'none'`, 3000).catch(() => {});
  const shut = await page.eval("(() => { const c = document.querySelector('.calcpop'); return c && getComputedStyle(c).display; })()");
  if (!open || open[0] !== 'block' || !open[1] || open[2] || !open[3] || shut !== 'none') problems.push(`ficha, o balão dos Derivados: aberto ${JSON.stringify(open)}, depois ${shut}`);
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); return true; })()");
  await reloadAndWait(page);
  return problems;
}

// O "Nesta página" fica fixo no canto de baixo e volta à vista quando a
// página rola para cima (como no site atual). Nas conferências da ficha com o
// ponteiro de verdade, ele deslizava por cima do alvo depois de o ponto ser
// conferido, e o clique ou o hover caíam nele (em laço local, 4 de 6 rodadas
// falharam em Dots, no rolador e no cartão das marcas; sem ele, 6 de 6
// passaram). Esta função o esconde na aba da parte, também depois de
// recarregar; o próprio "Nesta página" é conferido antes dela
// (`checkSheetOnThisPage`).
// Tira também a âncora do endereço: o `checkToc` da parte 1 escolhe um
// título, e a ilha do "Nesta página" rola de novo até a âncora no primeiro
// segundo e meio depois de cada recarga (o `hold_anchor` de `toc.rs`), o que
// movia a página entre a medida e o clique das conferências seguintes (no CI,
// as partes 1 das duas provas falharam no clique logo depois de recarregar).
async function sheetHideOnThisPage(page) {
  await page.eval("(() => { history.replaceState(null, '', location.pathname + location.search); return true; })()");
  const js = "(() => { const add = () => { if (document.getElementById('p2-sem-otp')) return; const s = document.createElement('style'); s.id = 'p2-sem-otp'; s.textContent = '#otp { display: none !important; }'; document.head.appendChild(s); }; if (document.head) add(); else document.addEventListener('DOMContentLoaded', add); return true; })()";
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: js });
  await page.eval(js);
  return [];
}

// O "Nesta página" da ficha (tarefa 043): as 12 seções, com o título limpo
// (sem o <small> nem o rótulo dos botões, diferença de propósito com o site
// atual), cada uma levando ao seu h2; abre pelo botão e fecha ao escolher.
// No celular as abas fazem o papel dele, e ele fica escondido.
async function checkSheetOnThisPage(page) {
  const problems = [];
  const SHEET_SECTIONS = [
    ['secao-atributos', 'Atributos'], ['secao-centelha', 'Centelha, Virtudes & Vontade'],
    ['secao-derivados', 'Derivados'], ['secao-habilidades', 'Habilidades'],
    ['secao-secundarias', 'Habilidades Secundárias'], ['secao-proezas', 'Proezas & Técnicas'],
    ['secao-artes', 'Arcano · Artes'], ['secao-antecedentes', 'Antecedentes'],
    ['secao-equipamento', 'Equipamento'], ['secao-mochila', 'Mochila & Bagagem'],
    ['secao-peso', 'Peso, Arremesso e Corrida'], ['secao-rolar', 'Rolar'],
  ];
  const got = await page.eval("[...document.querySelectorAll('#otp-panel a')].map((a) => [a.getAttribute('href'), a.textContent.trim(), document.getElementById(a.dataset.id)?.tagName ?? null])");
  const want = SHEET_SECTIONS.map(([id, text]) => [`#${id}`, text, 'H2']);
  if (JSON.stringify(got) !== JSON.stringify(want)) {
    const i = want.findIndex((w, k) => JSON.stringify(w) !== JSON.stringify(got[k]));
    problems.push(`ficha, "Nesta página": ${got.length} de ${want.length} entradas, a ${i} é ${JSON.stringify(got[i])} em vez de ${JSON.stringify(want[i])}`);
    return problems;
  }
  await page.eval("(() => { window.scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  if (!(await click(page, '#otp-fab'))) return [...problems, 'ficha, "Nesta página": o botão não está à vista'];
  if (!(await page.waitFor("document.getElementById('otp').open === true", 3000).then(() => true, () => false))) problems.push('ficha, "Nesta página": o botão não abriu a lista');
  if (!(await click(page, '#otp-panel a[href="#secao-antecedentes"]'))) return [...problems, 'ficha, "Nesta página": a entrada Antecedentes não está à vista'];
  const at = "(() => { const t = document.getElementById('secao-antecedentes').getBoundingClientRect().top; return location.hash === '#secao-antecedentes' && t >= -2 && t < innerHeight / 2 && !document.getElementById('otp').open; })()";
  if (!(await page.waitFor(at, 5000).then(() => true, () => false))) {
    const s = await page.eval("[location.hash, Math.round(document.getElementById('secao-antecedentes').getBoundingClientRect().top), document.getElementById('otp').open]");
    problems.push(`ficha, "Nesta página": a entrada Antecedentes não levou à seção (hash, topo, aberta): ${JSON.stringify(s)}`);
  }
  await page.eval("(() => { history.replaceState(null, '', location.pathname); window.scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  return problems;
}

// A marca do glossário no cabeçalho da tabela (tarefa 043): o "Velocidade"
// do deslocamento com carga tem a cor do texto do cabeçalho, legível sobre o
// fundo de destaque. O contraste sai do estilo computado (WCAG), sem pixel.
async function checkSheetTheadRef(page) {
  const sel = '#forca-arremesso thead th a.ref';
  if (!(await page.waitFor(`!!document.querySelector('${sel}')`, 5000).then(() => true, () => false))) return [`ficha, sem a marca ${sel}`];
  const c = await page.eval(`(() => {
    const a = document.querySelector('${sel}'), th = a.closest('th');
    const rgb = (s) => s.match(/[0-9.]+/g).slice(0, 3).map(Number);
    const lum = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
    const fg = lum(rgb(getComputedStyle(a).color)), bg = lum(rgb(getComputedStyle(th).backgroundColor));
    return { ratio: (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05), color: getComputedStyle(a).color, th: getComputedStyle(th).color, bg: getComputedStyle(th).backgroundColor };
  })()`);
  return c.ratio >= 4.5 && c.color === c.th ? [] : [`ficha, a marca no cabeçalho da tabela: contraste ${c.ratio.toFixed(2)} (cor ${c.color}, a do cabeçalho ${c.th}, fundo ${c.bg})`];
}

// As marcas da ficha cheia (tarefa 043): a `formato/arsenal-gravada` da
// referência de paridade tem armadura vestida, e a nota da Absorção combinada
// ganha a marca "Absorção", como no site atual. A lista do site atual com
// essa ficha é a da ficha vazia (`SHEET_REFS`) mais essa marca, antes do
// cabeçalho da tabela de deslocamento.
async function checkSheetFullRefs(page) {
  const problems = [];
  const roots = '#fvitais, #xpBreak, #attrs, #power, #skills, #secondary, #eq-absorcao, #forca-arremesso';
  const sheets = JSON.parse(readFileSync(new URL('../../tests/parity/sheets.json', import.meta.url), 'utf8')).sheets;
  const full = sheets.find((s) => s.id === 'formato/arsenal-gravada').ficha;
  const want = [...SHEET_REFS];
  want.splice(want.indexOf('ticks|Velocidade|forca-arremesso'), 0, 'soak|Absorção|eq-absorcao');
  await page.eval(`(() => { localStorage.setItem('centelha:ficha', ${JSON.stringify(JSON.stringify(full))}); history.replaceState(null, '', location.pathname); return true; })()`);
  await reloadAndWait(page);
  await page.waitFor("!!document.querySelector('#eq-absorcao .abs-nota') && !!document.querySelector('#forca-arremesso th a.ref')", 10000).catch(() => {});
  const got = await page.eval(`[...document.querySelectorAll('main a.ref[data-ref]')].map((a) => { const r = a.closest('${roots}'); return a.dataset.ref + '|' + a.textContent + (r ? '|' + r.id : ''); })`);
  if (JSON.stringify(got) !== JSON.stringify(want)) {
    const i = want.findIndex((x, k) => got[k] !== x);
    problems.push(`ficha, as marcas da ficha cheia: ${got.length} de ${want.length}, a primeira diferente na posição ${i}: ${got[i]} em vez de ${want[i]}`);
  }
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); return true; })()");
  await reloadAndWait(page);
  return problems;
}

// As ilhas da ficha e o pacote dela (tarefa 045): o WebAssembly da ficha
// (`centelha_ficha`) deixa de fora as ilhas que a página não usa. Toda ilha
// que a página pede (`leptos-island[data-component]`) tem de estar no pacote
// que o carregador dela importa; sem isso o carregador só avisa no console
// ("Could not find WASM function") e a ilha fica morta. Confere também que o
// corte vale: as oito ilhas de fora não estão no pacote.
async function checkSheetIslands(page) {
  const SHEET_LEFT_OUT = ['ArtFilter', 'BackToTop', 'EffectTabs', 'EquipmentFilter', 'FeatTree', 'Markers', 'TechniqueFilter', 'TableSorter'];
  const r = await page.eval(ISLANDS_IN_PACKAGE);
  if (!r) return ['ficha, sem o carregador das ilhas na página'];
  const problems = [];
  if (r.pkg !== 'centelha_ficha') problems.push(`ficha, o carregador importa ${r.pkg}, e não o centelha_ficha`);
  if (!r.asked || r.missing.length) problems.push(`ficha, ilhas que a página pede e o pacote ${r.pkg} não tem: ${r.missing.join(', ') || '(a página não pede nenhuma)'}`);
  const extra = SHEET_LEFT_OUT.filter((n) => r.islands.includes(n));
  if (extra.length) problems.push(`ficha, ilhas que a página não usa e seguem no pacote: ${extra.join(', ')}`);
  return problems;
}

// O layout-shift do recarregar até a página pronta e parada (tarefas 044 e
// 046), pelo `PerformanceObserver` posto no documento novo. Mede do alto da
// página, como quem abre: o recarregar não devolve a rolagem (o
// `reloadAndWait` desliga a restauração, `scrollRestoration = 'manual'`), mas
// as conferências anteriores deixam a página no meio, e a prova sobe ao topo
// antes de recarregar (no CI, com a tela no meio
// da ficha, entravam na conta as seções de baixo). Com `cold`, o cache do
// navegador fica desligado durante a medida, para as fontes chegarem como na
// primeira visita (na mesma aba elas já estariam na memória e a troca da
// fonte de reserva não apareceria). Devolve a soma, a parte em que o que
// mexe está no `.cols2` da ficha, e os deslocamentos acima de 0,01.
async function measureShift(page, ready, cold = false) {
  const js = "(() => { window.__p2ls = { total: 0, cols2: 0, last: performance.now(), list: [] }; new PerformanceObserver((l) => { for (const e of l.getEntries()) { const s = window.__p2ls; const nodes = (e.sources || []).map((x) => x.node && x.node.nodeType === 1 ? x.node : x.node?.parentElement); s.total += e.value; if (nodes.some((n) => n?.closest?.('.cols2'))) s.cols2 += e.value; s.last = performance.now(); if (e.value > 0.01) s.list.push(e.value.toFixed(3) + ' ' + (e.sources || []).map((x, k) => { const n = nodes[k]; return n ? n.tagName.toLowerCase() + (n.id ? '#' + n.id : '') + (typeof n.className === 'string' && n.className ? '.' + n.className.trim().split(/\\s+/).join('.') : '') + ' ' + Math.round(x.previousRect.y) + '>' + Math.round(x.currentRect.y) : '?'; }).slice(0, 3).join(', ')); } }).observe({ type: 'layout-shift', buffered: true }); })();";
  const { identifier } = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: js });
  if (cold) {
    await page.send('Network.enable');
    await page.send('Network.setCacheDisabled', { cacheDisabled: true });
  }
  await page.eval("(() => { window.scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  await page.waitFor('scrollY === 0', 3000).catch(() => {});
  await reloadAndWait(page);
  // Pronta: o critério de quem chama, as fontes carregadas e 500 ms sem deslocar.
  const ok = await page.waitFor(`(${ready}) && document.fonts.status === 'loaded' && !!window.__p2ls && performance.now() - window.__p2ls.last > 500`, 10000).then(() => true, () => false);
  await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  if (cold) await page.send('Network.setCacheDisabled', { cacheDisabled: false });
  const s = await page.eval('window.__p2ls ?? null');
  return ok && s ? s : null;
}

// A ficha pronta: a ilha desenhou o detalhe de XP e as opções da Raça.
function sheetReady() { return "(document.getElementById('xpBreak')?.textContent || '').startsWith('Atrib ') && document.getElementById('raca-sel')?.options.length > 0"; }

// O estado da ficha, para achar a causa de um pulo (tema, fundo, alturas).
function sheetWhy() { return `[document.documentElement.dataset.theme, document.documentElement.dataset.fundo ?? '-', document.documentElement.className, innerWidth + 'x' + innerHeight, ...['painel', 'raca-info', 'attrs', 'power', 'derived'].map((id) => { const e = document.getElementById(id); const r = e.getBoundingClientRect(); return id + ' ' + Math.round(r.top + scrollY) + '/' + r.height.toFixed(1); }), 'derived ' + document.getElementById('derived').className].join(', ')`; }

// O pulo da ficha ao desenhar (tarefa 044), em 1280px: a soma fica abaixo de
// 0,1, o limite do navegador para "bom". Antes da reserva de altura em
// `site.css` (os blocos que o gerador deixa vazios), a ficha somava 0,52, quase
// tudo num quadro em que o `.cols2` descia 214px.
async function checkSheetLayoutShift(page) {
  const LIMIT = 0.1;
  const s = await measureShift(page, sheetReady());
  if (!s) return ['ficha, o layout-shift ao abrir: a ilha não ficou pronta e parada em 10 s'];
  if (s.total <= LIMIT) return [];
  return [`ficha, o layout-shift ao abrir: ${s.total.toFixed(3)}, acima de ${LIMIT} (${s.list.join(' | ')}) [${await page.eval(sheetWhy())}]`];
}

// A ficha a 1024px (tarefa 046): na faixa de 901 a 1200px a reserva de altura
// tem outros números (duas colunas de Atributos). Conta só o que mexe no
// `.cols2`, sem a fonte nem a barra lateral, e reprova acima de 0,01.
async function checkSheetLayoutShiftMid(page) {
  const LIMIT = 0.01;
  await page.send('Emulation.setDeviceMetricsOverride', { ...DESKTOP, width: 1024 });
  const s = await measureShift(page, sheetReady());
  const why = s && s.cols2 > LIMIT ? await page.eval(sheetWhy()) : '';
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await reloadAndWait(page);
  if (!s) return ['ficha a 1024px, o layout-shift ao abrir: a ilha não ficou pronta e parada em 10 s'];
  return s.cols2 <= LIMIT ? [] : [`ficha a 1024px, o layout-shift do .cols2 ao abrir: ${s.cols2.toFixed(3)}, acima de ${LIMIT} (${s.list.join(' | ')}) [${why}]`];
}

// A ficha no celular (tarefa 046): o modo de abas nasce no gerador (o script
// logo depois do `<body>` e a aba Atributos já `on`), e a página não se
// rearruma quando a ilha chega. Era 0,98 (o mesmo do site atual); reprova
// acima de 0,05. Com o cache desligado, como na primeira visita.
async function checkSheetLayoutShiftPhone(page) {
  const LIMIT = 0.05;
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  const s = await measureShift(page, sheetReady(), true);
  const tabs = s ? await page.eval("[document.body.classList.contains('ficha-abas'), [...document.querySelectorAll('.ftab.on')].map((t) => t.dataset.ftab).join()]") : null;
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await reloadAndWait(page);
  if (!s) return ['ficha a 375px, o layout-shift ao abrir: a ilha não ficou pronta e parada em 10 s'];
  const problems = [];
  if (!tabs[0] || tabs[1] !== 'atrib') problems.push(`ficha a 375px, o modo de abas ao abrir: ${JSON.stringify(tabs)}`);
  if (s.total > LIMIT) problems.push(`ficha a 375px, o layout-shift ao abrir: ${s.total.toFixed(3)}, acima de ${LIMIT} (${s.list.join(' | ')})`);
  return problems;
}

// O pulo de um capítulo (tarefa 046), com o cache desligado: sem a pré-carga
// das quatro fontes, a troca da fonte de reserva quebrava de outro jeito o
// negrito do primeiro parágrafo e os botões do tema, e o Combate somava 0,23
// em 1280px. Reprova acima de 0,05.
async function checkChapterLayoutShift(page) {
  const LIMIT = 0.05;
  const s = await measureShift(page, HYDRATED, true);
  if (!s) return ['capítulo, o layout-shift ao abrir: a página não ficou pronta e parada em 10 s'];
  return s.total <= LIMIT ? [] : [`capítulo, o layout-shift ao abrir: ${s.total.toFixed(3)}, acima de ${LIMIT} (${s.list.join(' | ')})`];
}

// O fim da montagem do bestiário (ADR 0006, item 3): a ilha da página monta as
// fichas adiadas em fatias e marca o fim em `<html data-bestiario-montado>`.
// Desde a fatia 5 (tarefa 051) o atributo é obrigatório: sem ele em 10 s, a
// página reprova.
async function waitBestiaryMounted(page) {
  for (let i = 0; i < 100; i++) {
    if (await page.eval(BESTIARY_MOUNTED).catch(() => false)) return [];
    await new Promise((ok) => setTimeout(ok, 100));
  }
  const left = await page.eval("document.querySelectorAll('template.besta-adiada').length").catch(() => '?');
  return [`bestiário, a montagem: sem o data-bestiario-montado em 10 s (${left} fichas ainda adiadas)`];
}

// As fichas do bestiário depois da montagem (fatia 5): os 333 cards da
// referência na lista, na ordem dela, sem nenhum `<template class="besta-adiada">`.
function bestiaryOrder(got, label) {
  const ref = JSON.parse(readFileSync(new URL('./bestiary-top.json', import.meta.url), 'utf8'));
  const want = ref.cards.map((c) => c.id);
  if (!got) return [`bestiário, ${label}: sem a lista`];
  const problems = [];
  if (got.left) problems.push(`bestiário, ${label}: ${got.left} fichas ainda em <template class="besta-adiada">`);
  if (got.ids.length !== want.length) problems.push(`bestiário, ${label}: ${got.ids.length} cards na lista, e não ${want.length}`);
  const at = want.findIndex((id, i) => got.ids[i] !== id);
  if (at >= 0) problems.push(`bestiário, ${label}: na posição ${at}, ${got.ids[at]} em vez de ${want[at]}`);
  return problems;
}
// A troca de Forma (tarefa 107): as 36 combinações das 16 criaturas com o seletor, a 1280 e a 375 px, contra o site
// atual (`bestiary-forms.json`, do `bestiary-forms.mjs`): o painel à vista, o texto dele e os botões de Poderes e
// Habilidades. Volta à largura de antes no fim.
async function checkBestiaryForms(page) {
  const ref = JSON.parse(readFileSync(new URL('./bestiary-forms.json', import.meta.url), 'utf8'));
  const problems = [];
  try {
    for (const metrics of FORM_WIDTHS) {
      await page.send('Emulation.setDeviceMetricsOverride', metrics);
      const ready = await page.waitFor(FORMS_READY, 15000).then(() => true, () => false);
      if (!ready) { problems.push(`bestiário, Formas a ${metrics.width} px: as fichas não montaram`); continue; }
      const got = await page.eval(READ_FORMS);
      problems.push(...diffForms(ref.widths[metrics.width], got, `bestiário, Formas a ${metrics.width} px`));
    }
  } finally {
    await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  }
  return problems;
}

async function checkBestiaryMount(page) {
  const got = await page.eval(BESTIARY_LIST);
  const problems = bestiaryOrder(got, 'a montagem');
  if (got?.cv) problems.push('bestiário, a montagem: o .sem-cv sem permalink no endereço');
  return problems;
}

// As ilhas do bestiário e o pacote dele (fatia 5): toda ilha que a página
// pede está no `centelha_bestiario`, e o corte vale (as ilhas que a página não
// usa ficam fora), como na ficha.
async function checkBestiaryIslands(page) {
  const LEFT_OUT = ['ArtFilter', 'BackToTop', 'EffectTabs', 'EquipmentFilter', 'FeatTree', 'Markers', 'TechniqueFilter', 'TableSorter', 'DiceRoller', 'ShapesPopover', 'OnThisPageControls', 'SheetEditor'];
  const r = await page.eval(ISLANDS_IN_PACKAGE);
  if (!r) return ['bestiário, sem o carregador das ilhas na página'];
  const problems = [];
  if (r.pkg !== 'centelha_bestiario') problems.push(`bestiário, o carregador importa ${r.pkg}, e não o centelha_bestiario`);
  if (!r.asked || r.missing.length) problems.push(`bestiário, ilhas que a página pede e o pacote ${r.pkg} não tem: ${r.missing.join(', ') || '(a página não pede nenhuma)'}`);
  if (!r.islands.includes('BestiaryMount')) problems.push('bestiário, o pacote sem a ilha da montagem');
  const extra = LEFT_OUT.filter((n) => r.islands.includes(n));
  if (extra.length) problems.push(`bestiário, ilhas que a página não usa e seguem no pacote: ${extra.join(', ')}`);
  return problems;
}

// O pulo do bestiário (fatia 5), medido no próprio carregamento da aba, sem
// recarregar (a página tem 4,8 MB e 333 fichas, e cada carga a mais pesa nas
// outras abas da prova): a soma do `layout-shift` desde o começo do documento
// (`BESTIARY_SHIFT_PROBE`, posto pelo `openWithIslands`) até a página montada,
// com as fontes carregadas e 500 ms sem pulo. O limite é o dos capítulos, 0,05.
async function bestiaryShift(page, ready, label) {
  const LIMIT = 0.05;
  const ok = await page.waitFor(`(${ready}) && document.fonts.status === 'loaded' && !!window.__p2cls && performance.now() - window.__p2cls.last > 500`, 10000).then(() => true, () => false);
  const s = await page.eval('window.__p2cls ?? null');
  if (!ok || !s) return [`bestiário, o layout-shift ${label}: a página não ficou montada e parada em 10 s`];
  // a medida também quando passa (tarefa G018): o Repetir mostra o maior valor das rodadas, e não só as falhas
  console.log(`  bestiário, layout-shift ${label}: ${s.total.toFixed(3)}${s.list.length ? ` (${s.list.join(' | ')})` : ''}`);
  return s.total <= LIMIT ? [] : [`bestiário, o layout-shift ${label}: ${s.total.toFixed(3)}, acima de ${LIMIT} (${s.list.join(' | ')})`];
}
async function checkBestiaryLayoutShift(page) {
  return bestiaryShift(page, BESTIARY_MOUNTED, 'ao montar');
}

// O permalink do bestiário (fatia 5), numa aba só, aberta com o primeiro
// `#id` e recarregada com os outros (cada carga monta tudo de uma vez):
// - A última criatura da lista: a página rola até ela (o topo do card no alto
//   da janela, descontado o `scroll-margin`, parado), sem o `content-visibility`
//   (`.sem-cv`), e o `:target` é ela. O pulo, no mesmo carregamento.
// - Um id antigo (`ids-antigos`), o de card novo mais abaixo na lista: o
//   endereço passa a mostrar o id novo e a página rola até ele.
// - Um id que não existe: nada quebra (o console limpo entra em `runPage`), a
//   página fica no alto e sem o `.sem-cv`.
async function checkBestiaryPermalinks(contextId, ctx, url) {
  const problems = [];
  const ref = JSON.parse(readFileSync(new URL('./bestiary-top.json', import.meta.url), 'utf8'));
  const ids = ref.cards.map((c) => c.id);
  let page = null;
  // O rolar até o card (suave, pela folha) começa num quadro depois do
  // `data-bestiario-montado`, e a primeira posição nova pode demorar: medido
  // na tarefa 063, de 200 ms (máquina local) a 800 ms (CPU 3x) entre a marca e
  // o primeiro evento de rolagem; no CI em release passou do meio segundo de
  // posição parada e a prova leu a página ainda em y 0, com o endereço já
  // trocado, em 5 de 10 repetições, enquanto 22 aberturas de verdade fora da
  // prova chegaram todas ao card. Com um card esperado (`want`), a posição
  // parada só conta depois de o card chegar ao topo; sem card (o id que não
  // existe), conta desde a marca. O limite continua o mesmo (10 s).
  const settle = async (hash, want) => {
    const wait = await waitBestiaryMounted(page);
    const started = Date.now();
    const probe = `(() => { const e = ${JSON.stringify(want)} && document.getElementById(${JSON.stringify(want)}); const m = e ? parseFloat(getComputedStyle(e).scrollMarginTop) || 0 : 0; return { y: Math.round(scrollY), there: !e || Math.abs(e.getBoundingClientRect().top - m) <= 2 }; })()`;
    let last = null;
    let still = 0;
    let arrived = want ? null : 0;
    for (let i = 0; i < 100 && still < 5; i++) {
      await new Promise((ok) => setTimeout(ok, 100));
      const { y, there } = await page.eval(probe);
      if (there && arrived === null) arrived = Date.now() - started;
      still = there && y === last ? still + 1 : 0;
      last = y;
    }
    if (want) ctx.times.push(`permalink #${hash}${hash === want ? '' : ` em #${want}`} ${arrived === null ? 'sem chegar' : `chegou ${arrived} ms`}`);
    // Sem reprovar abaixo dos 10 s (o runner varia até 1,6 vezes), mas com
    // aviso acima de 3 s: se aparecer de verdade, vira tarefa.
    if (want && arrived !== null && arrived > PERMALINK_SLOW_MS) (ctx.warnings ??= []).push({ title: 'permalink lento', msg: `o permalink #${hash} chegou ao card ${arrived} ms depois da montagem, acima do aviso de ${PERMALINK_SLOW_MS} ms` });
    return wait;
  };
  const open = async (hash, want) => {
    if (!page) {
      ({ page } = await openWithIslands(contextId, ctx, `${url}#${hash}`));
    } else {
      await page.eval(`(() => { history.replaceState(null, '', '#' + ${JSON.stringify(hash)}); return true; })()`);
      await reloadAndWait(page);
    }
    return settle(hash, want);
  };
  const at = (id) => page.eval(`(() => { const e = document.getElementById(${JSON.stringify(id)}); if (!e) return null; const m = parseFloat(getComputedStyle(e).scrollMarginTop) || 0; return { top: Math.round(e.getBoundingClientRect().top - m), target: document.querySelector(':target')?.id ?? null, hash: decodeURIComponent(location.hash.slice(1)), y: Math.round(scrollY), cv: document.querySelector('.besta-list').classList.contains('sem-cv') }; })()`);

  // A última criatura.
  const last = ids[ids.length - 1];
  {
    const wait = await open(last, last);
    problems.push(...wait.map((w) => `${w} (permalink #${last})`));
    problems.push(...bestiaryOrder(await page.eval(BESTIARY_LIST), `o permalink #${last}`));
    const r = await at(last);
    if (!r || Math.abs(r.top) > 2 || r.y < 10000) problems.push(`bestiário, o permalink #${last}: não rolou até o card (${JSON.stringify(r)})`);
    if (r && r.target !== last) problems.push(`bestiário, o permalink #${last}: o :target é ${r.target}`);
    if (r && !r.cv) problems.push(`bestiário, o permalink #${last}: sem o .sem-cv`);
    problems.push(...(await bestiaryShift(page, BESTIARY_MOUNTED, `do permalink #${last}`)));
  }

  // Um id antigo: o do card novo mais abaixo na lista.
  const old = JSON.parse(readFileSync(new URL('../../content/data/ids-antigos.json', import.meta.url), 'utf8'));
  const [oldId, newId] = Object.entries(old).filter(([, n]) => ids.includes(n)).sort((a, b) => ids.indexOf(b[1]) - ids.indexOf(a[1]))[0];
  {
    const wait = await open(oldId, newId);
    problems.push(...wait.map((w) => `${w} (permalink #${oldId})`));
    const r = await at(newId);
    if (!r || r.hash !== newId) problems.push(`bestiário, o id antigo #${oldId}: o endereço mostra #${r?.hash}, e não #${newId}`);
    if (!r || Math.abs(r.top) > 2 || r.y < 1000) problems.push(`bestiário, o id antigo #${oldId}: não rolou até #${newId} (${JSON.stringify(r)})`);
  }

  // Um id que não existe.
  {
    const missing = 'nao-existe-criatura';
    const wait = await open(missing, null);
    problems.push(...wait.map((w) => `${w} (permalink #${missing})`));
    problems.push(...bestiaryOrder(await page.eval(BESTIARY_LIST), `o permalink #${missing}`));
    const r = await page.eval("({ y: Math.round(scrollY), cv: document.querySelector('.besta-list').classList.contains('sem-cv'), hash: location.hash })");
    if (r.y !== 0 || r.cv || r.hash !== `#${missing}`) problems.push(`bestiário, o permalink #${missing}: ${JSON.stringify(r)}`);
  }
  await page.close();
  ctx.opened.splice(ctx.opened.indexOf(page), 1);

  // A aba de fundo (tarefa 065): o permalink aberto com a aba escondida (o
  // clique do meio) e mostrado depois. Escondida, a página não desenha nenhum
  // quadro: o `content-visibility: auto` dos blocos do artigo fica na altura
  // estimada, e a rolagem, que só sai no primeiro quadro à vista, era
  // calculada com os blocos de cima no tamanho errado (o card parava 160 px
  // abaixo do topo). Duas abas na mesma janela: a segunda fica na frente e a
  // primeira, escondida, até ser ativada.
  {
    const hidden = await browser.newPage({ browserContextId: contextId });
    ctx.opened.push(hidden);
    const cover = await browser.newPage({ browserContextId: contextId });
    ctx.opened.push(cover);
    ({ page } = await openWithIslands(contextId, ctx, `${url}#${last}`, hidden));
    problems.push(...(await waitBestiaryMounted(page)).map((w) => `${w} (permalink #${last} na aba de fundo)`));
    const before = await page.eval('document.visibilityState');
    await browser.send('Target.activateTarget', { targetId: page.targetId });
    const shown = await until(page, "document.visibilityState === 'visible'", 5000);
    await cover.close();
    ctx.opened.splice(ctx.opened.indexOf(cover), 1);
    if (before !== 'hidden' || shown === null) {
      problems.push(`bestiário, o permalink #${last} na aba de fundo: a aba não ficou escondida e depois à vista (${before}, ${shown}), e a conferência não vale`);
    } else {
      problems.push(...(await settle(`${last} na aba de fundo`, last)));
      const r = await at(last);
      if (!r || Math.abs(r.top) > 2 || r.y < 10000) problems.push(`bestiário, o permalink #${last} na aba de fundo: não chegou ao card (${JSON.stringify(r)})`);
    }
    await page.close();
    ctx.opened.splice(ctx.opened.indexOf(page), 1);
  }
  return problems;
}

// Os filtros do bestiário (fatia 6, tarefa 053): o roteiro fixo de
// `tools/site/bestiary-filters.mjs` (cada caixa de cada filtro, cada
// Centelha, combinações, a busca com e sem acento, cada ordem nos dois
// sentidos, fixar, o aviso do limite, desfixar, recarregar com fixadas, e
// filtro e ordem durante a montagem), passo a passo contra o do site atual
// (`tools/site/bestiary-filters.json`): os ids à vista na ordem, o contador,
// as fixadas gravadas e o botão de cada uma, a seta e o aviso.
// - Os quatro pares de criaturas com o mesmo nome não comparam a ordem entre
//   si (diferença aceita no CONTRACTS, `bestiary_page`: aqui saem na ordem de
//   chegada; no site atual, na da ordenação anterior). O lugar do par na
//   lista ainda se compara.
// - R35: a caixa de terreno "qualquer; pântano e imundície", se o conteúdo a
//   tiver, não se compara: aqui ela acha quem tem o terreno, e o site atual
//   nunca acha.
// - As esperas (tarefa 071): cada recarga (até a hidratação, prazo de 30 s) e
//   cada espera da montagem (o `data-bestiario-montado` e o contador, prazo de
//   20 s) saem com o tempo em `times`; a que sai pelo prazo é falha, com as
//   fichas ainda adiadas e o texto do contador. Antes, a da montagem seguia em
//   silêncio depois de 20 s (os degraus de 20 s do `[filtros]` no CI).
// - O pedido do pacote na recarga com a CPU lenta, com o movimento ligado (o
//   celular fraco): a linha diz quando o `_bg.wasm` foi pedido e, se a recarga
//   não hidratou sem o pedido, a falha diz "o pacote não foi pedido: a página
//   não ficou ociosa". É a volta do defeito do site da tarefa 071: o carregador
//   das ilhas pede o pacote num `requestIdleCallback`, e o fundo animado pode
//   não deixar a página ociosa (a tarefa 069 corrige). A hora do
//   pedido vem do `Network.requestWillBeSent` (a guarda de rede já liga o
//   domínio em toda aba), contada do começo da recarga (tarefa 073): o
//   `performance.getEntriesByType('resource')` guarda só 250 entradas, e as
//   imagens do bestiário podem enchê-lo antes do pacote.
async function checkBestiaryFilters(page, times) {
  const ref = JSON.parse(readFileSync(new URL('./bestiary-filters.json', import.meta.url), 'utf8'));
  // As mudanças aprovadas pelo autor (ADR 0013): a ficha que passou a casar
  // com uma busca entra na posição registrada, e o contador muda junto. Uma
  // entrada que não acha o passo, ou o contador antigo, falha.
  const approvedProblems = [];
  for (const a of JSON.parse(readFileSync(new URL('../parity/approved-changes.json', import.meta.url), 'utf8')).bestiaryFilters) {
    const s = ref.steps.find((x) => x.step === a.step);
    if (!s || s.state.count !== a.count[0]) { approvedProblems.push(`bestiário, os filtros: a mudança aprovada da resposta ${a.question} não casa com o passo "${a.step}"`); continue; }
    s.state.ids.splice(a.at, 0, a.insert);
    s.state.count = a.count[1];
  }
  const waits = [];
  let reloads = 0;
  let slowRate = 0;
  const reload = async () => {
    const name = `recarga ${++reloads}${slowRate ? ', com a CPU lenta' : ''}`;
    const t0 = Date.now();
    const pkg = slowRate > 0 ? bestiaryWatchPackage(page, t0) : null;
    try {
      await reloadAndWait(page);
      waits.push([name, { ms: Date.now() - t0, timedOut: false, ...(pkg ? { pkgMs: pkg.stop() } : {}) }]);
    } catch (e) {
      const where = await page.eval("({ left: document.querySelectorAll('template.besta-adiada').length, count: document.querySelector('.bf-count')?.textContent ?? null, doc: [window.__old ? 'documento antigo' : 'documento novo', document.readyState, `ilhas ${document.documentElement.dataset.islands ?? 'sem marca'}`].join(', ') })").catch(() => ({}));
      if (pkg) where.pkgMs = pkg.stop();
      waits.push([name, { ms: Date.now() - t0, timedOut: true, limitS: 30, ...where }]);
      const { line, problems } = bestiaryWaitReport(waits);
      throw new Error(`${e.message} (${problems.at(-1).replace('bestiário, os filtros: ', '')}; ${where.doc ?? 'a página não respondeu'}; ${line})`);
    }
  };
  const got = await bestiaryRunScript(page, {
    reload,
    slow: (rate) => { slowRate = rate || 0; return page.send('Emulation.setCPUThrottlingRate', { rate: rate || 1 }); },
    mounted: MOUNTED_RUST,
    onWait: (name, info) => waits.push([name, info]),
  });
  const { line, problems } = bestiaryWaitReport(waits);
  times.push(line);
  return [...approvedProblems, ...problems, ...bestiaryDiffScript(ref.steps, got, { exceptions: BESTIARY_FILTER_EXCEPTIONS, pairs: BESTIARY_SAME_NAME }).slice(0, 20).map((d) => `bestiário, os filtros: ${d}`)];
}

// O editor do bestiário, `bestiario/editor/` (tarefa 059): a página nova, sem
// comparação com uma página do site atual (lá é uma janela sobre a lista), mas
// com os valores calculados e o JSON para exportar contra as referências do
// site atual (`derivados` em tests/parity/bestiary-editor.json, `paraJson` em
// tests/parity/source-contract.json). Em ordem: o pacote e as ilhas; a página
// sem `id` (a criatura nova); um erro de JSON com linha e coluna e o "Ir para
// o erro"; três criaturas da amostra coladas no campo; salvar, recarregar com
// `?id` e ver o rascunho; o aviso de sair; apagar com a confirmação e voltar
// à fonte publicada; copiar; e o `id` inválido ou desconhecido. O tempo do
// recálculo com a CPU 4x na maior fonte sai no log (medida, sem limite).
function fnv1a(text) {
  let h = 0x811c9dc5;
  for (const b of Buffer.from(text, 'utf8')) { h ^= b; h = Math.imul(h, 0x01000193) >>> 0; }
  return h >>> 0;
}
async function checkBestiaryEditor(contextId, page, url) {
  const EDITOR_LEFT_OUT = ['ArtFilter', 'BackToTop', 'EffectTabs', 'EquipmentFilter', 'FeatTree', 'Markers', 'TechniqueFilter', 'TableSorter', 'DiceRoller', 'ShapesPopover', 'OnThisPageControls', 'SheetEditor', 'BestiaryMount'];
  const EDITOR_SAMPLE = ['aasimar', 'aboleth', 'arqueiro'];
  const problems = [];
  const say = (m) => problems.push(`editor do bestiário, ${m}`);
  const J = JSON.stringify;
  const READY = "document.getElementById('ed')?.hasAttribute('data-editor-pronto')";
  const text = (id) => page.eval(`document.getElementById(${J(id)})?.textContent ?? null`);
  const value = (id) => page.eval(`document.getElementById(${J(id)})?.value ?? null`);
  // troca o texto do campo como quem cola: tudo selecionado e o texto inserido
  const paste = async (t) => {
    await page.eval("(() => { const f = document.getElementById('ed-fonte'); f.focus({ preventScroll: true }); f.select(); return true; })()");
    await page.send('Input.insertText', { text: t });
  };
  // o recálculo vai no quadro seguinte (ou depois de uma pausa, se o último foi lento)
  const settled = (expr, ms = 5000) => until(page, expr, ms);
  const ref = JSON.parse(readFileSync(new URL('../../tests/parity/bestiary-editor.json', import.meta.url), 'utf8'));
  const refJson = JSON.parse(readFileSync(new URL('../../tests/parity/source-contract.json', import.meta.url), 'utf8')).json;
  const sourceOf = (id) => readFileSync(new URL(`../../content/data/bestiario/${id}.json`, import.meta.url), 'utf8');

  // o pacote e as ilhas
  const isl = await page.eval(ISLANDS_IN_PACKAGE);
  if (!isl) say('sem o carregador das ilhas na página');
  else {
    if (isl.pkg !== 'centelha_bestiario_editor') say(`o carregador importa ${isl.pkg}, e não o centelha_bestiario_editor`);
    if (!isl.asked || isl.missing.length) say(`ilhas que a página pede e o pacote não tem: ${isl.missing.join(', ') || '(nenhuma pedida)'}`);
    if (!isl.islands.includes('BestiaryEditorScreen')) say('o pacote sem a ilha da tela');
    const extra = EDITOR_LEFT_OUT.filter((n) => isl.islands.includes(n));
    if (extra.length) say(`ilhas que a página não usa e seguem no pacote: ${extra.join(', ')}`);
  }

  // sem id: a criatura nova, com o foco no campo e sem rolar
  if ((await until(page, READY, 10000)) === null) return [...problems, 'editor do bestiário: a tela não ficou pronta em 10 s'];
  const fresh = await page.eval("({ title: document.getElementById('ed-titulo').textContent, line: document.getElementById('ed-validacao').textContent, json: document.getElementById('ed-json').value, der: document.getElementById('ed-der').textContent.length, robots: document.querySelector('meta[name=robots]')?.content, pf: document.querySelector('main')?.getAttribute('data-pagefind-ignore') })");
  const nova = ref.cases.find((c) => c.fn === 'novaCriatura').out;
  if (fresh.title !== `Editar ${nova.nome}`) say(`sem id, o título ${J(fresh.title)} (devia ser "Editar ${nova.nome}")`);
  if (!fresh.line.startsWith('Rascunho incompleto: faltam ') || fresh.json !== '' || !fresh.der) say(`sem id, a criatura nova não ficou como rascunho incompleto: ${J(fresh)}`);
  if (fresh.robots !== 'noindex' || fresh.pf !== 'all') say(`a página na busca ou sem noindex: ${J(fresh)}`);

  // o erro de JSON: a frase com linha e coluna, e o "Ir para o erro"
  const novaText = await value('ed-fonte');
  const broken = novaText.replace('"papel"', '"papel" x');
  await paste(broken);
  if ((await settled("!document.getElementById('ed-ir-erro').hidden")) === null) say(`o erro de JSON não mostrou o "Ir para o erro" (${J(await text('ed-problemas'))})`);
  else {
    const msg = await text('ed-problemas');
    const m = msg.match(/linha (\d+), coluna (\d+)/);
    const lines = broken.split('\n');
    const line = lines.findIndex((l) => l.includes('"papel" x')) + 1;
    const col = lines[line - 1].indexOf('x') + 1;
    if (!m || Number(m[1]) !== line || Number(m[2]) !== col) say(`a frase do erro ${J(msg)} (devia dizer linha ${line}, coluna ${col})`);
    await page.eval("(() => { document.getElementById('ed-fonte').blur(); window.scrollTo(0, 0); return true; })()");
    await bestiaryClickAt(page, '#ed-ir-erro');
    const at = await page.eval("({ focus: document.activeElement?.id, pos: document.getElementById('ed-fonte').selectionStart })");
    const want = lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0) + col - 1;
    if (at.focus !== 'ed-fonte' || at.pos !== want) say(`"Ir para o erro": foco em ${at.focus}, cursor em ${at.pos} (devia ser o campo, em ${want})`);
  }
  await paste(novaText);
  if ((await settled("document.getElementById('ed-validacao').textContent.startsWith('Rascunho incompleto') && document.getElementById('ed-ir-erro').hidden")) === null) say('corrigido o erro, a tela não voltou ao rascunho incompleto');

  // três criaturas da amostra, contra o site atual
  for (const id of EDITOR_SAMPLE) {
    await paste(sourceOf(id));
    if ((await settled(`document.getElementById('ed-validacao').textContent === 'Fonte válida.' && document.getElementById('ed-titulo') && document.getElementById('ed-json').value.includes('"id": "${id}"')`)) === null) {
      say(`${id}: a fonte colada não ficou válida (${J(await text('ed-validacao'))}, ${J(await text('ed-problemas'))})`);
      continue;
    }
    const der = JSON.parse(await text('ed-der'));
    const want = ref.cases.find((c) => c.fn === 'derivados' && c.args[0] === id && !Object.keys(c.args[1]).length && !c.args[2].length)?.out;
    if (J(der) !== J(want)) say(`${id}: os valores calculados diferentes do site atual:\n${firstDiff(J(want, null, 2), J(der, null, 2))}`);
    const out = await value('ed-json');
    const wantJson = refJson.find((j) => j.name === id && !j.ops.length);
    const len = Buffer.byteLength(out, 'utf8');
    if (!wantJson || len !== wantJson.len || fnv1a(out) !== wantJson.fnv || (wantJson.text !== undefined && out !== wantJson.text)) say(`${id}: o JSON para exportar diferente do site atual (${len} B, fnv ${fnv1a(out)}; o site atual: ${wantJson?.len} B, fnv ${wantJson?.fnv})`);
  }

  // salvar, recarregar com ?id e ver o rascunho
  const KEY = 'centelha:bestiario:edicoes-v3';
  // Sair de verdade: a navegação dispara o beforeunload do navegador, e o
  // aviso, quando vem, é o diálogo dele. `stay` recusa o diálogo (a página
  // fica); sem `stay`, ele é aceito e a navegação segue. Um Event sintético
  // não serve: nele, o `returnValue = ""` do código cancela o evento pelo
  // setter antigo, e tirar o `preventDefault` passava sem ser visto.
  // Fora do `tryLeave`, um aviso em qualquer outra navegação da conferência
  // é aceito (senão a navegação trava) e conta como problema.
  let leaving = null;
  const offDialog = page.on('Page.javascriptDialogOpening', (p) => {
    if (p.type !== 'beforeunload') return;
    if (leaving) leaving.asked = true;
    else say('a página avisou ao sair numa navegação sem mudança por guardar');
    page.send('Page.handleJavaScriptDialog', { accept: !leaving?.stay }).catch(() => {});
  });
  const tryLeave = async (to, stay) => {
    leaving = { stay, asked: false };
    try {
      await page.send('Page.navigate', { url: to });
      await new Promise((r) => setTimeout(r, 300));
    } catch { /* a navegação recusada pelo diálogo */ }
    const { asked } = leaving;
    leaving = null;
    return asked;
  };
  await paste(sourceOf('aasimar').replace('"nome": "Aasimar"', '"nome": "Aasimar P2"'));
  await settled("document.getElementById('ed-validacao').textContent === 'Fonte válida.'");
  if (!(await tryLeave('about:blank', true))) { offDialog(); return [...problems, 'editor do bestiário, sair com a fonte diferente da guardada não avisou (a página saiu, e o resto da conferência não roda)']; }
  await bestiaryClickAt(page, '#ed-salvar');
  const saved = await page.eval(`({ status: document.getElementById('ed-status').textContent, draft: JSON.parse(localStorage.getItem(${J(KEY)}) ?? '{}').aasimar?.nome ?? null })`);
  if (saved.status !== 'Rascunho salvo neste navegador.' || saved.draft !== 'Aasimar P2') say(`salvar: ${J(saved)}`);
  if (await tryLeave(`${url}?id=aasimar`, false)) say('sair logo depois de salvar avisou');
  await page.goto(`${url}?id=aasimar`);
  if ((await until(page, `${READY} && document.getElementById('ed-titulo').textContent !== 'Editar criatura'`, 10000)) === null) say('com ?id=aasimar, a tela não ficou pronta');
  else {
    const back = await page.eval("({ title: document.getElementById('ed-titulo').textContent, back: document.getElementById('ed-voltar').getAttribute('href'), focus: document.activeElement?.id, y: scrollY })");
    // na abertura (as conferências gerais da página já mexeram no foco da primeira)
    if (back.focus !== 'ed-fonte' || back.y !== 0) say(`ao abrir, o foco em ${back.focus || 'body'} e a página rolada ${back.y} px (devia ser o campo da fonte, sem rolar)`);
    if (back.title !== 'Editar Aasimar P2') say(`recarregado com ?id=aasimar, o título ${J(back.title)}: o rascunho guardado não voltou`);
    if (!back.back.endsWith('bestiario/#aasimar')) say(`o "Voltar ao bestiário" leva a ${back.back}`);
  }

  // apagar: a confirmação, e a fonte publicada de volta
  await bestiaryClickAt(page, '#ed-apagar');
  if ((await until(page, "!!document.querySelector('dialog.ui-dlg[open]')")) === null) say('"Apagar rascunho" não pediu confirmação');
  else {
    await bestiaryClickAt(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
    if ((await until(page, "document.getElementById('ed-status').textContent === 'Rascunho removido.'", 8000)) === null) say(`apagar: ${J(await text('ed-status'))}`);
    const after = await page.eval(`({ title: document.getElementById('ed-titulo').textContent, draft: JSON.parse(localStorage.getItem(${J(KEY)}) ?? '{}').aasimar ?? null })`);
    if (after.title !== 'Editar Aasimar' || after.draft !== null) say(`depois de apagar, ${J(after)} (devia voltar à fonte publicada, sem rascunho)`);
  }

  // o rascunho dos dois sites: o gravado pelo site atual (o objeto do
  // `paraJson`, como o `salvarEdicao` grava) abre aqui, e o que esta tela
  // grava é o mesmo objeto, que o `validarFonte` do site atual lê igual
  const atual = refJson.find((j) => j.name === 'aasimar' && !j.ops.length)?.text;
  if (!atual) say('a referência do paraJson sem o texto do aasimar');
  else {
    const planted = atual.replace('"nome": "Aasimar"', '"nome": "Aasimar Atual"');
    await page.eval(`(localStorage.setItem(${J(KEY)}, JSON.stringify({ aasimar: JSON.parse(${J(planted)}) })), true)`);
    await page.goto(`${url}?id=aasimar`);
    if ((await until(page, `${READY} && document.getElementById('ed-titulo').textContent !== 'Editar criatura'`, 10000)) === null) say('o rascunho do site atual: a tela não ficou pronta');
    else {
      if ((await value('ed-fonte')) !== planted) say(`o rascunho gravado pelo site atual não abriu igual (título ${J(await text('ed-titulo'))})`);
      await bestiaryClickAt(page, '#ed-salvar');
      const back = await page.eval(`JSON.stringify(JSON.parse(localStorage.getItem(${J(KEY)}) ?? '{}').aasimar ?? null, null, 2)`);
      if (back !== planted) say(`o rascunho que esta tela grava não é o do site atual:
${firstDiff(planted, back)}`);
    }
    await page.eval(`(localStorage.removeItem(${J(KEY)}), true)`);
  }

  // copiar
  // a área de transferência pede a permissão e a página com o foco
  await browser.send('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'], origin: new URL(url).origin, browserContextId: contextId }).catch(() => {});
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: true }).catch(() => {});
  await bestiaryClickAt(page, '#ed-copiar');
  if ((await until(page, "document.getElementById('ed-status').textContent === 'JSON copiado.'", 3000)) === null) say(`copiar: ${J(await text('ed-status'))}`);

  // a maior fonte com a CPU 4x: o tempo do recálculo, no log
  const sizes = readdirSync(new URL('../../content/data/bestiario/', import.meta.url)).filter((f) => f.endsWith('.json')).map((f) => [f, readFileSync(new URL(`../../content/data/bestiario/${f}`, import.meta.url)).length]).sort((a, b) => b[1] - a[1]);
  const big = sourceOf(sizes[0][0].replace(/\.json$/, ''));
  const orig = await value('ed-fonte');
  await page.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  try {
    const ms = [];
    for (let i = 0; i < 3; i++) {
      // a marca sai antes de colar e volta com o recálculo da fonte nova
      await page.eval("(document.getElementById('ed').removeAttribute('data-recalculo-ms'), true)");
      await paste(i % 2 ? sourceOf('aasimar') : big);
      await settled("document.getElementById('ed').hasAttribute('data-recalculo-ms')", 8000);
      ms.push(await page.eval("Number(document.getElementById('ed').getAttribute('data-recalculo-ms'))"));
    }
    console.log(`   editor do bestiário: o recálculo com a CPU 4x, ${sizes[0][0]} (${sizes[0][1]} B): ${ms[0]} e ${ms[2]} ms; aasimar: ${ms[1]} ms`);
  } finally {
    await page.send('Emulation.setCPUThrottlingRate', { rate: 1 });
  }
  // de volta ao texto guardado, para sair sem o aviso
  await paste(orig);
  await settled(`document.getElementById('ed-fonte').value.length === ${orig.length}`);

  // o id inválido e o desconhecido
  for (const bad of ['..%2Fx', 'nao-existe']) {
    await page.goto(`${url}?id=${bad}`);
    if ((await until(page, `${READY} && document.getElementById('ed-status').textContent !== ''`, 10000)) === null) { say(`?id=${bad}: a tela não ficou pronta`); continue; }
    const st = await page.eval("({ status: document.getElementById('ed-status').textContent, value: document.getElementById('ed-fonte').value })");
    if (st.status !== 'Não foi possível abrir a fonte.' || st.value !== '') say(`?id=${bad}: ${J(st)}`);
  }
  offDialog();
  return problems;
}

// As tabelas largas de `mestre/` no celular (tarefa 060): a página não rola
// na horizontal, e cada tabela mais larga que o quadro rola dentro dele, com
// a primeira coluna presa nas de classe `fixa`. Sem o `overflow-x` do quadro,
// a tabela vaza e um ancestral a corta: a página continua com 375 px, e a
// conferência de rolagem das capturas não vê nada. A leitura repete até a
// página assentar (a fonte e as ilhas mexem na largura logo depois de abrir).
async function checkMasterTables(page) {
  const problems = [];
  // a barra lateral assentada depois de virar gaveta, como no bestiário (tarefa 127)
  await setViewportSettled(page, PHONE);
  try {
    let last = null;
    const ok = await untilTrue(async () => {
      last = await page.eval(`(() => {
        const out = { doc: document.documentElement.scrollWidth, wraps: [] };
        for (const w of document.querySelectorAll('main .tab-wrap')) {
          const t = w.querySelector('table');
          const first = t.querySelector('tbody tr > :first-child');
          const x0 = first.getBoundingClientRect().left;
          w.scrollLeft = 100000;
          const moved = Math.round(first.getBoundingClientRect().left - x0);
          out.wraps.push({ table: t.getAttribute('aria-labelledby'), wide: w.scrollWidth > w.clientWidth + 1, scrolled: w.scrollLeft, fixed: t.classList.contains('fixa'), moved });
          w.scrollLeft = 0;
        }
        return out;
      })()`);
      return last.doc <= PHONE.width && last.wraps.some((w) => w.wide) && last.wraps.every((w) => !w.wide || (w.scrolled > 0 && (!w.fixed || w.moved === 0)));
    }, 5000);
    if (ok === null) problems.push(`mestre/, as tabelas no celular: ${JSON.stringify(last)} (a página com até ${PHONE.width} px; cada tabela larga rola no quadro, e a primeira coluna das fixas não anda)`);
    // O mapa de calor: o número de cada célula sobre a cor dela passa em AA
    // (4,5:1). A cor do fundo vem do motor e não muda com o tema; o texto, sim.
    const heat = await page.eval(`(() => {
      const rgb = (s) => (s.match(/[0-9.]+/g) || []).slice(0, 3).map(Number);
      const lum = (c) => { const [r, g, b] = c.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
      let worst = null;
      for (const td of document.querySelectorAll('main .heat tbody td')) {
        const cs = getComputedStyle(td);
        const [a, b] = [lum(rgb(cs.color)), lum(rgb(cs.backgroundColor))];
        const r = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
        if (!worst || r < worst.r) worst = { r: Math.round(r * 100) / 100, color: cs.color, bg: cs.backgroundColor, text: td.textContent };
      }
      return worst;
    })()`);
    if (!heat) problems.push('mestre/, o mapa de calor sem células');
    else if (heat.r < 4.5) problems.push(`mestre/, o mapa de calor: o pior par tem contraste ${heat.r}:1, abaixo de 4,5 (${JSON.stringify(heat)})`);
  } finally {
    await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  }
  return problems;
}

// Troca a largura da janela e espera a barra lateral parar. Ao passar de 900 px para o celular ela vira gaveta e
// desliza para fora da tela em 0,22 s; com o CI carregado o deslize demora mais que as três tentativas do clique, e
// ela cobria a arte ("coberto por <aside id="nav" ...>", tarefa 127). Dois quadros para a transição começar e
// depois até ela acabar (até 5 s; a conferência seguinte diz o que houve).
async function setViewportSettled(page, metrics) {
  await page.send('Emulation.setDeviceMetricsOverride', metrics);
  await page.eval("new Promise((ok) => { const t0 = performance.now(); const s = document.querySelector('.sidebar'); const go = () => (!s || !s.getAnimations().length || performance.now() - t0 > 5000 ? ok(true) : requestAnimationFrame(go)); requestAnimationFrame(() => requestAnimationFrame(go)); })");
}

// As várias imagens de uma criatura no visor, numa entrada própria da prova
// (`part` 'imagens'). Pedido do autor de 16/12/2026: a arte abre direto o
// visor; o carrossel do site atual (`#galeria`, tarefa 056) saiu, e com ele a
// comparação com a referência dele (`bestiary-gallery.json`). Sem referência:
// - o clique na arte do aasimar abre o visor, com todas as imagens dele na
//   coluna à direita da imagem e a primeira marcada; não há `#galeria`;
// - ↓ e ↑ trocam a imagem; o clique numa miniatura volta a ela;
// - → abre a criatura seguinte no próprio visor, e ← volta ao aasimar;
// - o arrasto com o mouse (pressionar, mover e soltar), de 120 px para os
//   lados, troca a imagem e não amplia; o de 10 px é clique e amplia; o
//   arrasto de um dedo também troca, e o de dois dedos não;
// - a imagem cabe inteira no visor no celular, em 1024 px e na tela larga;
// - o foco volta à lupa do aasimar, com o visor aberto pela arte e pela lupa
//   e fechado pelo ✕, pelo fundo e pelo `Esc`; cinco Tabs não saem do visor;
//   a criatura de uma imagem só abre pela lupa com o Enter; a legenda é
//   região viva.
async function checkBestiaryImages(page) {
  const problems = [];
  const say = (m) => problems.push(`bestiário, ${m}`);
  await page.waitFor("!document.querySelector('template.besta-adiada') && document.documentElement?.hasAttribute('data-bestiario-montado')", 20000).catch(() => {});
  const open = "!!document.getElementById('lightbox')?.open";
  const LB = `(() => { const d = document.getElementById('lightbox'), m = document.getElementById('lb-minis'), all = [...m.querySelectorAll('.lb-mini')];
    return { open: d.open, zoom: d.classList.contains('zoom-mais'), src: document.getElementById('lb-img').getAttribute('src'), cap: document.getElementById('lb-cap').textContent,
      minis: m.hidden ? 0 : all.length, at: all.findIndex((b) => b.classList.contains('atual')), current: all.filter((b) => b.getAttribute('aria-current') === 'true').length,
      side: m.hidden ? null : m.getBoundingClientRect().left >= document.querySelector('#lightbox .lb-moldura').getBoundingClientRect().right - 0.5 };
  })()`;
  const frames = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))';
  const closeLb = async () => {
    await bestiaryPress(page, 'Escape', 'Escape', 27);
    await until(page, `!(${open})`);
  };
  if (await page.eval("!!document.getElementById('galeria') || !!document.querySelector('[id^=\"gal-\"]')")) say('o carrossel antigo (#galeria) ainda está na página');
  const total = await page.eval("(() => { const i = document.querySelector('#aasimar .arte img[data-galeria]'); return i ? JSON.parse(i.dataset.galeria).itens.length : 0; })()");
  if (total < 2) say('o visor com as imagens: o aasimar sem data-galeria');
  else if ((await bestiaryClickAt(page, '#aasimar .arte img')) !== true || (await until(page, `${open} && !document.getElementById('lb-minis').hidden && document.getElementById('lb-img').complete`)) === null) say(`o visor com as imagens: o clique na arte do aasimar não abriu o visor com as miniaturas (${JSON.stringify(await page.eval(LB))})`);
  else {
    const a = await page.eval(LB);
    if (a.minis !== total || a.at !== 0 || a.current !== 1 || a.side !== true) say(`o visor com as imagens: ${JSON.stringify(a)} (eram ${total} miniaturas à direita da imagem, a primeira marcada)`);
    const first = a.src;
    await bestiaryPress(page, 'ArrowDown', 'ArrowDown', 40);
    if ((await until(page, `(${LB}).at === 1`)) === null) say(`o visor com as imagens: ↓ não passou à segunda (${JSON.stringify(await page.eval(LB))})`);
    if ((await page.eval(LB)).src === first) say('o visor com as imagens: ↓ não trocou a imagem');
    await bestiaryPress(page, 'ArrowUp', 'ArrowUp', 38);
    if ((await until(page, `(${LB}).at === 0 && (${LB}).src === ${JSON.stringify(first)}`)) === null) say(`o visor com as imagens: ↑ não voltou à primeira (${JSON.stringify(await page.eval(LB))})`);
    await bestiaryClickAt(page, `#lb-minis .lb-mini:nth-child(${total})`);
    if ((await until(page, `(${LB}).at === ${total - 1}`)) === null) say(`o visor com as imagens: o clique na última miniatura não passou a ela (${JSON.stringify(await page.eval(LB))})`);
    if (!(await page.eval(LB)).open) say('o visor com as imagens: o clique na miniatura fechou o visor');
    await bestiaryClickAt(page, '#lb-minis .lb-mini:nth-child(1)');
    await until(page, `(${LB}).at === 0`);
    // o arrasto com o mouse
    const center = await page.eval("(() => { const b = document.getElementById('lb-img').getBoundingClientRect(); return { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height / 2) }; })()");
    const drag = async (dx, y = center.y) => {
      const mouse = (type, x, extra = {}) => page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', ...extra });
      await mouse('mouseMoved', center.x, { button: 'none' });
      await mouse('mousePressed', center.x, { buttons: 1, clickCount: 1 });
      for (let k = 1; k <= 4; k++) await mouse('mouseMoved', center.x + Math.round((dx * k) / 4), { buttons: 1 });
      await mouse('mouseReleased', center.x + dx, { buttons: 0, clickCount: 1 });
      await page.eval(frames);
    };
    await drag(-120);
    if ((await until(page, `(${LB}).at === 1`)) === null) say(`o arrasto com o mouse para a esquerda não passou à imagem seguinte (${JSON.stringify(await page.eval(LB))})`);
    if ((await page.eval(LB)).zoom) say('o arrasto com o mouse ligou o zoom');
    if (!(await page.eval(LB)).open) say('o arrasto com o mouse fechou o visor');
    await drag(120);
    if ((await until(page, `(${LB}).at === 0`)) === null) say(`o arrasto com o mouse para a direita não voltou à primeira imagem (${JSON.stringify(await page.eval(LB))})`);
    // a trava do clique depois do arrasto vale uma vez só: o arrasto curto,
    // logo em seguida, é clique e amplia
    await drag(10);
    const short = await page.eval(LB);
    if (short.at !== 0 || !short.zoom) say(`o arrasto curto com o mouse (10 px) devia ser clique: ampliar sem trocar a imagem (${JSON.stringify(short)})`);
    if (short.zoom) {
      await bestiaryClickAt(page, '#lb-img');
      await until(page, `!(${LB}).zoom`);
    }
    // o arrasto que termina fora da imagem, no fundo escuro, troca e não fecha
    {
      const left = await page.eval("Math.round(document.getElementById('lb-img').getBoundingClientRect().left)");
      const before = (await page.eval(LB)).at;
      await drag(Math.max(5, left - 15) - center.x);
      if ((await until(page, `(${LB}).at === ${(before + 1) % total}`)) === null) say(`o arrasto com o mouse até o fundo não trocou a imagem (${JSON.stringify(await page.eval(LB))})`);
      if (!(await page.eval(LB)).open) say('o arrasto com o mouse até o fundo fechou o visor');
      // o clique numa miniatura logo depois de um arrasto é aceito
      await drag(-120);
      await bestiaryClickAt(page, '#lb-minis .lb-mini:nth-child(1)');
      if ((await until(page, `(${LB}).at === 0`)) === null) say(`o clique numa miniatura logo depois do arrasto não foi aceito (${JSON.stringify(await page.eval(LB))})`);
      if ((await page.eval(LB)).zoom) {
        await bestiaryClickAt(page, '#lb-img');
        await until(page, `!(${LB}).zoom`);
      }
    }
    // o arrasto com o dedo: um dedo troca, dois não
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 2 });
    try {
      const touch = (type, points) => page.send('Input.dispatchTouchEvent', { type, touchPoints: points });
      const before = (await page.eval(LB)).at;
      await touch('touchStart', [{ x: center.x, y: center.y, id: 0 }, { x: center.x + 30, y: center.y, id: 1 }]);
      await touch('touchMove', [{ x: center.x - 60, y: center.y, id: 0 }, { x: center.x - 30, y: center.y, id: 1 }]);
      await touch('touchEnd', []);
      await page.eval(frames);
      await page.send('Emulation.resetPageScaleFactor').catch(() => {});
      const two = (await page.eval(LB)).at;
      if (two !== before) say(`o arrasto com dois dedos trocou a imagem (${before} → ${two})`);
      await touch('touchStart', [{ x: center.x, y: center.y, id: 0 }]);
      await touch('touchMove', [{ x: center.x - 30, y: center.y + 2, id: 0 }]);
      await touch('touchMove', [{ x: center.x - 70, y: center.y + 2, id: 0 }]);
      await touch('touchEnd', []);
      if ((await until(page, `(${LB}).at === ${(two + 1) % total}`)) === null) say(`o arrasto de um dedo, de 70 px, não trocou a imagem (${JSON.stringify(await page.eval(LB))})`);
    } finally {
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    }
    // andar de criatura no próprio visor
    const name = (await page.eval(LB)).cap;
    await bestiaryPress(page, 'ArrowRight', 'ArrowRight', 39);
    if ((await until(page, `(${LB}).open && (${LB}).cap !== ${JSON.stringify(name)}`)) === null) say(`o visor com as imagens: → não abriu a criatura seguinte no visor (${JSON.stringify(await page.eval(LB))})`);
    await bestiaryPress(page, 'ArrowLeft', 'ArrowLeft', 37);
    if ((await until(page, `(${LB}).open && (${LB}).cap === ${JSON.stringify(name)} && (${LB}).minis === ${total} && (${LB}).at === 0`)) === null) say(`o visor com as imagens: ← não voltou ao aasimar com as miniaturas e a primeira imagem (${JSON.stringify(await page.eval(LB))})`);
    await closeLb();
  }
  // os botões de andar: o nome da vizinha, o aria-label e o title, e
  // desligados nas pontas (a primeira e a última ficha à vista com arte)
  const NAV = `(() => ['ant', 'prox'].map((k) => { const b = document.getElementById('lb-crt-' + k); return b ? { off: b.disabled, name: b.querySelector('.crt-nome')?.textContent ?? '', aria: b.getAttribute('aria-label'), title: b.title } : null; }))()`;
  const ENDS = "(() => { const v = [...document.querySelectorAll('.besta')].filter((c) => c.style.display !== 'none' && c.querySelector('.arte img[data-full]')); return v.length ? v.map((c) => [c.id, c.querySelector('.arte img').dataset.nome, c.getAttribute('data-nome') ?? '']) : null; })()";
  const walk = async (label, steps) => {
    const v = await page.eval(ENDS);
    if (!v || v.length < 2) { say(`o andar ${label}: menos de duas fichas à vista (${JSON.stringify(v)})`); return; }
    const [first, second] = v;
    const last = v[v.length - 1];
    const prev = v[v.length - 2];
    if ((await bestiaryClickAt(page, `#${first[0]} .arte img`)) !== true || (await until(page, open)) === null) { say(`o andar ${label}: a primeira ficha (${first[0]}) não abriu o visor`); return; }
    let n = await page.eval(NAV);
    if (!n[0]?.off || n[1]?.off || n[1]?.name !== second[2] || n[1]?.aria !== `Próxima criatura: ${second[2]}` || n[1]?.title !== 'Próxima criatura (→)' || n[0]?.aria !== 'Criatura anterior' || n[0]?.title !== 'Criatura anterior (←)') say(`o andar ${label}, na primeira (${first[1]}): botões ${JSON.stringify(n)} (anterior desligado; próxima com ${second[2]})`);
    for (let k = 1; k < Math.min(steps, v.length); k++) {
      await bestiaryPress(page, 'ArrowRight', 'ArrowRight', 39);
      if ((await until(page, `(${LB}).cap === ${JSON.stringify(v[k][1])}`)) === null) { say(`o andar ${label}: o passo ${k} foi para ${(await page.eval(LB)).cap}, e não para ${v[k][1]}`); break; }
    }
    await closeLb();
    if ((await bestiaryClickAt(page, `#${last[0]} .arte img`)) !== true || (await until(page, open)) === null) { say(`o andar ${label}: a última ficha (${last[0]}) não abriu o visor`); return; }
    n = await page.eval(NAV);
    if (!n[1]?.off || n[0]?.off || n[0]?.name !== prev[2] || n[0]?.aria !== `Criatura anterior: ${prev[2]}`) say(`o andar ${label}, na última (${last[1]}): botões ${JSON.stringify(n)} (próxima desligada; anterior com ${prev[2]})`);
    await bestiaryPress(page, 'ArrowRight', 'ArrowRight', 39);
    await page.eval(frames);
    if ((await page.eval(LB)).cap !== last[1]) say(`o andar ${label}: → na última saiu dela (${(await page.eval(LB)).cap})`);
    await closeLb();
  };
  await walk('na ordem', 3);
  const search = (q) => page.eval(`(() => { const q = document.querySelector('[data-bf="q"]'); if (!q) return false; q.value = ${JSON.stringify(q)}; q.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  if (!(await search('zumbi'))) say('o andar com filtro: a busca do bestiário não foi achada');
  else {
    await page.eval(frames);
    const shown = await page.eval(ENDS);
    const all = await page.eval("document.querySelectorAll('.besta .arte img[data-full]').length");
    if (!shown || shown.length >= all) say(`o andar com filtro: a busca "zumbi" não filtrou (${shown?.length} de ${all})`);
    else await walk('com a busca "zumbi"', shown.length);
    await search('');
    await page.eval(frames);
  }
  // abrir o visor e trocar de imagem não pulam a página
  {
    await page.eval("(() => { document.querySelector('#aasimar .arte img')?.scrollIntoView({ block: 'center', behavior: 'instant' }); return true; })()");
    await page.eval("new Promise((ok) => { let last = performance.now(); const o = new PerformanceObserver(() => { last = performance.now(); }); o.observe({ type: 'layout-shift' }); const go = () => (performance.now() - last > 300 ? (o.disconnect(), ok(true)) : setTimeout(go, 50)); setTimeout(go, 50); setTimeout(() => { o.disconnect(); ok(false); }, 5000); })");
    await page.eval("(() => { window.__p2icls = 0; window.__p2isrc = []; new PerformanceObserver((l) => { for (const e of l.getEntries()) if (!e.hadRecentInput) { window.__p2icls += e.value; for (const x of e.sources ?? []) { const n = x.node; window.__p2isrc.push(n ? (n.id ? '#' + n.id : n.nodeName) : '?'); } } }).observe({ type: 'layout-shift' }); return true; })()");
    await bestiaryClickAt(page, '#aasimar .arte img');
    await until(page, `${open} && document.getElementById('lb-img').complete`);
    for (let k = 1; k < total; k++) { await bestiaryPress(page, 'ArrowDown', 'ArrowDown', 40); await until(page, `(${LB}).at === ${k} && document.getElementById('lb-img').complete`); }
    await page.eval(frames);
    const cls = await page.eval('window.__p2icls');
    if (cls >= 0.01) say(`abrir o visor e trocar de imagem pula a página: layout-shift ${cls.toFixed(4)} (${[...new Set(await page.eval('window.__p2isrc'))].slice(0, 6).join(', ') || 'sem fonte'})`);
    await closeLb();
  }
  // a imagem inteira no visor, com as miniaturas, nas três larguras
  try {
    for (const m of [PHONE, { ...DESKTOP, width: 1024 }, { ...DESKTOP, width: 1440 }]) {
      await setViewportSettled(page, m);
      await page.eval(frames);
      const hit = await bestiaryClickAt(page, '#aasimar .arte img');
      if (hit !== true || (await until(page, `${open} && document.getElementById('lb-img').complete`)) === null) { say(`o visor em ${m.width} px: o clique na arte do aasimar não o abriu (${hit})`); continue; }
      for (let k = 0; k < total; k++) {
        if (k) { await bestiaryPress(page, 'ArrowDown', 'ArrowDown', 40); await until(page, `(${LB}).at === ${k} && document.getElementById('lb-img').complete`); }
        const f = (await page.eval(BESTIARY_READ_VIEWER('aasimar'))).frame;
        if (!f || !f.inFrame || !f.inWindow || !f.ratio || f.fit !== 'contain') say(`o visor em ${m.width} px, imagem ${k + 1} do aasimar: a imagem não cabe inteira (${JSON.stringify(f)})`);
      }
      await closeLb();
    }
  } finally {
    await setViewportSettled(page, DESKTOP);
  }
  // o foco ao fechar, o Tab preso e a lupa pelo teclado
  const focusIs = (sel) => page.eval(`(() => { const e = document.activeElement; return e === document.querySelector(${JSON.stringify(sel)}) ? true : (e === document.body ? 'body' : e.tagName.toLowerCase() + '.' + e.className); })()`);
  const lens = '#aasimar .arte-lupa';
  for (const [how, opener] of [['pela arte', '#aasimar .arte img'], ['pela lupa', lens]]) {
    for (const [by, close] of [['no ✕', () => bestiaryClickAt(page, '#lightbox .lb-fechar')], ['no fundo', async () => { for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: 6, y: 450, button: 'left', clickCount: 1 }); }], ['no Esc', () => bestiaryPress(page, 'Escape', 'Escape', 27)]]) {
      await bestiaryClickAt(page, opener);
      if ((await until(page, open)) === null) { say(`o foco ao fechar: o visor não abriu ${how}`); continue; }
      await close();
      if ((await until(page, `!(${open})`)) === null) { say(`o foco ao fechar: o visor aberto ${how} não fechou ${by}`); continue; }
      const f = await focusIs(lens);
      if (f !== true) say(`o foco ao fechar o visor aberto ${how}, ${by}: em ${f}, e não na lupa do aasimar`);
    }
  }
  const tabs = async () => {
    const out = [];
    for (let i = 0; i < 5; i++) {
      await bestiaryPress(page, 'Tab', 'Tab', 9);
      // o diálogo modal passa o foco pela barra do navegador (o `body` na
      // página) depois do último botão: isso não é sair
      out.push(await page.eval("(() => { const a = document.activeElement; return !a || a === document.body || !!a.closest('#lightbox'); })()"));
    }
    return out;
  };
  await bestiaryClickAt(page, lens);
  if ((await until(page, open)) === null) say('o Tab: o visor do aasimar não abriu');
  else {
    const t = await tabs();
    if (t.includes(false)) say(`o Tab saiu do visor do aasimar (dentro a cada Tab: ${t.join(', ')})`);
  }
  await closeLb();
  const single = await page.eval("(() => { const c = [...document.querySelectorAll('.besta')].find((c) => c.querySelector('.arte img[data-full]:not([data-galeria])') && c.querySelector('.arte-lupa')); if (!c) return null; const l = c.querySelector('.arte-lupa'); l.scrollIntoView({ block: 'center', behavior: 'instant' }); l.focus({ preventScroll: true }); return c.id; })()");
  if (!single) say('a lupa da criatura de uma imagem só: nenhuma criatura de uma imagem tem lupa');
  else {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' ? { text: '\r' } : {}) });
    if ((await until(page, open)) === null) say(`a lupa do ${single}: o Enter não abriu o visor`);
    else {
      if (!(await page.eval("document.getElementById('lb-minis').hidden"))) say(`o visor do ${single}, de uma imagem só, mostra miniaturas`);
      const t = await tabs();
      if (t.includes(false)) say(`o Tab saiu do visor aberto (dentro a cada Tab: ${t.join(', ')})`);
      await bestiaryPress(page, 'Escape', 'Escape', 27);
      if ((await until(page, `!(${open})`)) === null) say(`o visor do ${single} não fechou no Esc`);
      const f = await focusIs(`#${single} .arte-lupa`);
      if (f !== true) say(`o foco ao fechar o visor do ${single} pelo Esc: em ${f}, e não na lupa`);
    }
  }
  const live = await page.eval("document.getElementById('lb-cap')?.getAttribute('aria-live')");
  if (live !== 'polite') say(`a legenda do visor com aria-live ${live} (devia ser "polite")`);
  // por último: o andar a partir da última ficha montada chega à primeira
  // das adiadas, que monta antes. A página monta as adiadas sozinha, quadro a
  // quadro, logo depois de abrir (rápido demais para pegar no meio): aqui as
  // três fichas depois da terceira voltam a ser `<template class="besta-adiada">`,
  // como o gerador as escreve, e a ilha as monta de novo pelo `montarTodas`.
  const edge = await page.eval(`(() => { const v = [...document.querySelectorAll('.besta')].filter((c) => c.style.display !== 'none' && c.querySelector('.arte img[data-full]')); if (v.length < 6) return null;
    for (const c of v.slice(3, 6)) { const t = document.createElement('template'); t.className = 'besta-adiada'; t.innerHTML = c.outerHTML; c.replaceWith(t); }
    return [v[2].id, v[2].querySelector('.arte img').dataset.nome, v[3].querySelector('.arte img').dataset.nome]; })()`);
  if (!edge) say('o andar até as fichas adiadas: menos de seis fichas à vista');
  else if ((await bestiaryClickAt(page, `#${edge[0]} .arte img`)) !== true || (await until(page, open)) === null) say(`o andar até as fichas adiadas: a ficha ${edge[0]} não abriu o visor`);
  else {
    const n = await page.eval(NAV);
    if (n[1]?.off) say(`o andar até as fichas adiadas: com adiadas depois, a próxima ficou desligada (${JSON.stringify(n)})`);
    await bestiaryPress(page, 'ArrowRight', 'ArrowRight', 39);
    if ((await until(page, `(${LB}).cap === ${JSON.stringify(edge[2])} && !document.querySelector('template.besta-adiada')`, 10000)) === null) say(`o andar até as fichas adiadas: → na ${edge[1]} não foi para ${edge[2]}, ou as adiadas não montaram (${JSON.stringify(await page.eval(LB))})`);
    await closeLb();
  }
  return problems;
}

// O visor da arte, o cartão flutuante, o voltar ao topo e as faíscas do
// bestiário (fatia 7, tarefa 054), em duas entradas próprias da prova (`part`:
// 'visor', com o voltar ao topo, ou 'cartão'; cada uma numa aba nova, sem
// fixadas): a parte do roteiro de `bestiary-viewer.mjs` comparada com a do
// site atual (`bestiary-viewer.json`), e o que aqui é diferente de propósito,
// sem referência. No cartão: o foco volta ao botão que o abriu, e o Tab não
// sai dele. No visor: a faísca fora da tela fica parada e a da tela anda; a
// moldura cabe na janela no celular, em 1024 px e na tela larga, nas três
// formas de imagem; e, com movimento
// reduzido, nenhuma faísca animada à vista nem rodando, e o voltar ao topo
// some ao voltar ao alto. Nos dois, abrir e fechar não pulam.
async function checkBestiaryViewer(page, part) {
  const problems = [];
  const say = (m) => problems.push(`bestiário, ${m}`);
  const sparks = `[...document.querySelectorAll('.besta svg.centelha-spark.animated')]`;
  const frames = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))';
  await page.waitFor("!document.querySelector('template.besta-adiada') && document.documentElement?.hasAttribute('data-bestiario-montado')", 20000).catch(() => {});
  const ref = JSON.parse(readFileSync(new URL('./bestiary-viewer.json', import.meta.url), 'utf8'));
  const parts = part === 'visor' ? ['visor', 'topo'] : [part];
  const got = await bestiaryRunViewer(page, parts);
  const vdiff = bestiaryDiffViewer(bestiaryStepsOf(ref.steps, parts), got);
  for (const d of vdiff.diffs.slice(0, 20)) say(`o ${parts.join(' e o ')}: ${d}`);
  // a diferença de propósito do foco (tarefa 058) tem de aparecer no visor
  if (part === 'visor' && !vdiff.focusOnLens) say('o visor: nenhum passo com o foco na lupa ao fechar (tarefa 058)');
  if (part === 'visor' && !vdiff.focusInDialog) say('o visor: nenhum passo com o foco dentro do visor aberto (tarefa 058)');
  // abrir e fechar não pulam (layout-shift). Antes de medir, o card vem à
  // tela e a página para de se mexer: as fichas vizinhas com
  // `content-visibility` ganham a altura de verdade ao entrar na tela, e
  // sob carga isso caía dentro da medida (0,0021 no modo economia, run
  // 47965066178), sem nada a ver com o visor. A falha diz o que se mexeu.
  const shift = async (open) => {
    await page.eval(`(() => { document.querySelector(${JSON.stringify(open)})?.scrollIntoView({ block: 'center', behavior: 'instant' }); return true; })()`);
    await page.eval("new Promise((ok) => { let last = performance.now(); const o = new PerformanceObserver(() => { last = performance.now(); }); o.observe({ type: 'layout-shift' }); const go = () => (performance.now() - last > 300 ? (o.disconnect(), ok(true)) : setTimeout(go, 50)); setTimeout(go, 50); setTimeout(() => { o.disconnect(); ok(false); }, 5000); })");
    await page.eval("(() => { window.__p2vcls = 0; window.__p2vsrc = []; new PerformanceObserver((l) => { for (const e of l.getEntries()) if (!e.hadRecentInput) { window.__p2vcls += e.value; for (const s of e.sources ?? []) { const n = s.node; window.__p2vsrc.push(n ? (n.id ? '#' + n.id : (n.className && typeof n.className === 'string' ? n.tagName?.toLowerCase() + '.' + n.className.split(' ')[0] : n.nodeName)) : '?'); } } }).observe({ type: 'layout-shift' }); return true; })()");
    await bestiaryClickAt(page, open);
    await bestiaryPress(page, 'Escape', 'Escape', 27);
    await page.eval(frames);
    const cls = await page.eval('window.__p2vcls');
    if (cls > 0.001) say(`abrir e fechar (${open}) pula a página: layout-shift ${cls.toFixed(4)} (${[...new Set(await page.eval('window.__p2vsrc'))].slice(0, 6).join(', ') || 'sem fonte'})`);
  };

  if (part === 'cartão') {
    // o foco volta ao botão de origem, e o Tab fica no cartão
    const focus = "(() => { const e = document.activeElement; return !e || e === document.body ? 'body' : e.closest('#infobox') ? 'cartão' : e.matches('#aboleth .besta-foot .besta-mech') ? 'origem' : e.outerHTML.slice(0, 80); })()";
    if ((await bestiaryClickAt(page, '#aboleth .besta-foot .besta-mech')) === true) {
      const seen = [];
      for (let i = 0; i < 5; i++) { await bestiaryPress(page, 'Tab', 'Tab', 9); seen.push(await page.eval(focus)); }
      // depois do último botão o foco passa pela barra do navegador (`body` na
      // página) e volta ao cartão
      if (seen.some((f) => f !== 'cartão' && f !== 'body')) say(`o Tab saiu do cartão: ${JSON.stringify(seen)}`);
      await bestiaryPress(page, 'Escape', 'Escape', 27);
      const after = await page.eval(focus);
      if (after !== 'origem') say(`o cartão fechou e o foco foi para ${after}, e não para o botão que o abriu`);
    } else say('o cartão: o clique em Poderes do aboleth não caiu no botão');
    await shift('#aboleth .besta-foot .besta-mech');
    return problems;
  }
  // a segunda metade do cartão só compara os passos dela
  if (part !== 'visor') return problems;

  await shift('#aboleth .arte img');
  // a faísca fora da tela fica parada, a da tela anda. A mira fica dentro da
  // espera: a cada leitura, se nenhuma faísca está à vista, a ficha da
  // primeira faísca animada abaixo de 6000 px vem ao meio da tela pelo próprio
  // elemento (as fichas fora da tela têm altura estimada, com
  // content-visibility, e a posição anda quando elas ganham a altura de
  // verdade), e o observador responde depois da rolagem. Até 5 s.
  const SPARKS = `(() => { const r = { on: 0, onPaused: 0, off: 0, offRunning: 0 }; for (const s of ${sparks}) { const b = s.getBoundingClientRect(); if (b.bottom > -150 && b.top < innerHeight + 150) { r.on++; if (s.animationsPaused() || s.classList.contains('fora-de-vista')) r.onPaused++; } else if (b.bottom < -260 || b.top > innerHeight + 260) { r.off++; if (!s.animationsPaused() || !s.classList.contains('fora-de-vista')) r.offRunning++; } } return r; })()`;
  const AIM = `(() => { const all = ${sparks}; const t = all.find((e) => e.getBoundingClientRect().top + scrollY > 6000) ?? all[all.length - 1]; const card = t?.closest('.besta'); if (!t || !card) return null; const seen = all.some((e) => { const b = e.getBoundingClientRect(); return b.bottom > 0 && b.top < innerHeight; }); if (!seen) card.scrollIntoView({ block: 'center', behavior: 'instant' }); return { ficha: card.id, scrollY: Math.round(scrollY), altura: document.documentElement.scrollHeight, faisca: Math.round(t.getBoundingClientRect().top), overflow: getComputedStyle(document.body).overflow, visor: !document.getElementById('lightbox')?.hidden }; })()`;
  let sp = null;
  let aim = null;
  const sparksTook = await untilTrue(async () => {
    aim = await page.eval(AIM);
    sp = await page.eval(SPARKS);
    return sp.on > 0 && sp.off > 0 && !sp.onPaused && !sp.offRunning;
  }, 5000);
  if (sparksTook === null) {
    if (!sp.on || !sp.off) say(late(`as faíscas: a conferência não achou faísca na tela e fora dela (${JSON.stringify(sp)}; a mira: ${JSON.stringify(aim)})`, 5000));
    else say(late(`as faíscas: ${sp.onPaused} paradas na tela e ${sp.offRunning} rodando fora dela (${JSON.stringify(sp)})`, 5000));
  }

  // a moldura cabe na janela no celular, em 1024 px e na tela larga, sem
  // cortar a imagem
  try {
    for (const m of [PHONE, { ...DESKTOP, width: 1024 }, { ...DESKTOP, width: 1440 }]) {
      await setViewportSettled(page, m);
      await page.eval(frames);
      // as três formas: deitada (aboleth), em pé (medusa) e quadrada (corvo)
      for (const id of ['aboleth', 'medusa', 'corvo']) {
        const hit = await bestiaryClickAt(page, `#${id} .arte img`);
        if (hit !== true) { say(`o visor em ${m.width} px: o clique na arte de ${id} não caiu nela (${hit})`); continue; }
        const f = (await page.eval(BESTIARY_READ_VIEWER(id))).frame;
        if (!f || !f.inFrame || !f.inWindow || !f.ratio || f.fit !== 'contain') say(`o visor em ${m.width} px, ${id}: a imagem não cabe inteira (${JSON.stringify(f)})`);
        await bestiaryPress(page, 'Escape', 'Escape', 27);
      }
    }
  } finally {
    await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  }
  // o zoom a mais (pedido do autor de 16/12/2026, PR 368): o clique na
  // imagem do visor amplia e o segundo volta; o clique fora dela fecha, e o
  // visor abre de novo sem o zoom
  {
    const LB = "(() => { const d = document.getElementById('lightbox'); return { open: d.open, zoom: d.classList.contains('zoom-mais'), ov: document.body.style.overflow }; })()";
    const outside = async () => {
      for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: 8, y: 450, button: 'left', clickCount: 1 });
    };
    if ((await bestiaryClickAt(page, '#aboleth .arte img')) !== true || (await until(page, "document.getElementById('lightbox').open && document.getElementById('lb-img').complete")) === null) say('o zoom do visor: o clique na arte do aboleth não abriu o visor');
    else {
      await bestiaryClickAt(page, '#lb-img');
      if ((await until(page, "document.getElementById('lightbox').classList.contains('zoom-mais')")) === null) say(`o zoom do visor: o clique na imagem não ampliou (${JSON.stringify(await page.eval(LB))})`);
      await bestiaryClickAt(page, '#lb-img');
      if ((await until(page, "!document.getElementById('lightbox').classList.contains('zoom-mais')")) === null) say(`o zoom do visor: o segundo clique na imagem não voltou (${JSON.stringify(await page.eval(LB))})`);
      if (!(await page.eval(LB)).open) say('o zoom do visor: o clique na imagem fechou o visor');
      await bestiaryClickAt(page, '#lb-img');
      await until(page, "document.getElementById('lightbox').classList.contains('zoom-mais')");
      await outside();
      if ((await until(page, "!document.getElementById('lightbox').open && document.body.style.overflow === ''")) === null) say(`o zoom do visor: o clique fora da imagem não fechou (${JSON.stringify(await page.eval(LB))})`);
      await bestiaryClickAt(page, '#aboleth .arte img');
      await until(page, "document.getElementById('lightbox').open");
      const again = await page.eval(LB);
      if (!again.open || again.zoom) say(`o zoom do visor: aberto de novo, ${JSON.stringify(again)} (o zoom tinha de sair)`);
      await bestiaryPress(page, 'Escape', 'Escape', 27);
    }
  }
  // por último (recarrega a página), com movimento reduzido: nenhuma faísca
  // animada à vista nem rodando, e o voltar ao topo some de novo ao voltar ao
  // alto mesmo sem transição (no site atual ele fica invisível e clicável)
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  try {
    await reloadAndWait(page);
    await page.waitFor("!document.querySelector('template.besta-adiada') && document.documentElement?.hasAttribute('data-bestiario-montado')", 20000).catch(() => {});
    const r = await page.eval(`(() => { const all = ${sparks}; return { total: all.length, running: all.filter((s) => !s.animationsPaused()).length, shown: all.filter((s) => getComputedStyle(s).display !== 'none').length }; })()`);
    if (!r.total) say('as faíscas: nenhuma faísca animada nas fichas');
    if (r.running || r.shown) say(`as faíscas com movimento reduzido: ${r.running} rodando e ${r.shown} à vista, de ${r.total}`);
    const top = [];
    for (const y of [3000, 0]) {
      await page.eval(bestiaryScrollTo(y));
      top.push(await page.eval("document.getElementById('ao-topo').hidden"));
    }
    if (top[0] !== false || top[1] !== true) say(`o voltar ao topo com movimento reduzido: hidden ${JSON.stringify(top)} em 3000 e 0 px, em vez de [false,true]`);
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
  }
  return problems;
}

// O card fechado do bestiário (tarefas 047 e 048): o texto de cada card, lido
// do HTML gravado (as abertas e as de `<template>`), igual ao do site atual
// (`tools/site/bestiary-top.json`, de `tools/site/bestiary-top.mjs`), na mesma
// ordem: Ameaça, Centelha, nome, selos, porte, deslocamento, descrição, os
// atributos de combate, a nota de PV e "Com o equipamento"; Fraqueza, Resiste
// e Imune, os Atributos, a Vontade, a Aparência, as Virtudes, o Veneno, os
// ataques, os poderes naturais, o Como luta e os Sentidos; e a impressão do
// texto inteiro do painel. Desde a fatia 4 (tarefa 050), também o topo da
// página (o `.lead`, os avisos e o painel de filtros), os 15 atributos de cada
// card e as marcas do glossário, por card e de fora da lista.
async function checkBestiaryTop(page) {
  const ref = JSON.parse(readFileSync(new URL('./bestiary-top.json', import.meta.url), 'utf8'));
  const got = await page.eval(BESTIARY_READ_TOP);
  if (!got) return ['bestiário, o card fechado: sem a lista na página'];
  // As marcas daqui saem do gerador: a página viva tem as mesmas do HTML.
  const refs = await page.eval(BESTIARY_READ_REFS);
  for (const c of got) c.refs = refs?.cards[c.id] ?? [];
  const top = await page.eval(BESTIARY_READ_PAGE);
  return [
    ...bestiaryDiffPage(ref.pagina, top, refs?.topo).map((d) => `bestiário, ${d}`),
    ...bestiaryDiffTops(ref.cards, got).map((d) => `bestiário, o card fechado: ${d}`),
  ];
}

// As artes do bestiário (tarefa 047, ADR 0006, item 2): cada imagem aberta
// tem `width` e `height` no HTML, fica inteira no quadro (`object-fit:
// contain`, a altura do quadro, nunca `auto`) e o quadro é 3:2; o capitular
// fica no quadro das que não têm imagem.
async function checkBestiaryArt(page) {
  const r = await page.eval(`(() => {
    const bad = [];
    const figs = [...document.querySelectorAll('.besta-list > .besta > figure.arte')];
    for (const f of figs) {
      const id = f.closest('.besta').id;
      const b = f.getBoundingClientRect();
      if (Math.abs(b.width / b.height - 1.5) > 0.02) bad.push(id + ': quadro ' + b.width.toFixed(1) + 'x' + b.height.toFixed(1));
      const img = f.querySelector('img');
      if (!img) { if (!f.querySelector('.capitular')) bad.push(id + ': sem imagem e sem capitular'); continue; }
      if (!(+img.getAttribute('width') > 0 && +img.getAttribute('height') > 0)) bad.push(id + ': sem width e height');
      const cs = getComputedStyle(img);
      if (cs.objectFit !== 'contain') bad.push(id + ': object-fit ' + cs.objectFit);
      if (Math.abs(img.getBoundingClientRect().height - b.height) > 1.5) bad.push(id + ': a imagem não ocupa a altura do quadro');
    }
    return { n: figs.length, bad };
  })()`);
  const problems = r.bad.slice(0, 10).map((b) => `bestiário, a arte: ${b}`);
  // depois da montagem (fatia 5), as 333
  if (r.n !== 333) problems.push(`bestiário, a arte: ${r.n} cards na lista, e não 333`);
  return problems;
}

// O modal do traço: clicar no nome de uma linha de traço abre o diálogo das
// marcas com tipo, nome, descrição, níveis e endereço, iguais aos do site atual
// (`tools/site/sheet-trait-modal.json`, gerado do site atual por
// `tools/site/sheet-trait-modal.mjs`; os endereços com a base daqui e sem a
// barra final). Um traço de cada tipo pelo nome (o clique cai no `.nm`, fora
// da marca); dois pela marca dentro do nome, com o mouse: abre o modal do
// traço, não o glossário, e a página não sai do lugar. E clicar no campo do
// nome da Secundária livre não abre nada, com o mouse. Pelo nome, o clique
// é de DOM. O Nomeado ganha um nome digitado antes, e o modal tem de
// mostrar o do catálogo.
// Ao abrir o diálogo das marcas, a página guarda a rolagem e a devolve logo
// depois e de novo em temporizadores de 0, 16 e 50 ms (`open_item`, em
// `crates/centelha-web/src/cards.rs`), para o foco do diálogo não rolar a
// página. A prova fecha o diálogo na hora e rola até o próximo alvo; com a
// máquina ocupada, esses temporizadores saíam centenas de ms depois, já no
// clique seguinte, e um deles caiu entre o apertar e o soltar (a página voltou
// 26 px e o clique se perdeu: tarefa 058). Um temporizador de 50 ms marcado
// depois de o diálogo abrir só roda depois dos da página com espera igual ou
// menor (a ordem dos temporizadores na especificação do HTML): esperar por ele
// é esperar a última devolução, e não um tempo. Antes dele, quatro quadros
// (requestAnimationFrame): a devolução pode passar a ser por quadro, com
// preventScroll, como no site atual, e a espera cobre as duas formas. Se o
// quadro não vier em 3 s (aba parada), segue para o temporizador.
function refModalRestored(page) {
  return page.eval("new Promise((ok) => { let n = 0; const go = () => setTimeout(() => ok(true), 50); const t = setTimeout(go, 3000); const f = () => { if (++n === 4) { clearTimeout(t); go(); } else requestAnimationFrame(f); }; requestAnimationFrame(f); })").catch(() => false);
}

// O modal das marcas abre sem rolar a página (tarefa 052), como o
// `openNoScroll` do site atual: foco no próprio diálogo com `preventScroll` e
// a rolagem devolvida na hora e por até três quadros. Com a página no meio da
// ficha e a linha da Habilidade Armas na tela:
// - um clique no nome abre o modal do traço; do clique até a última
//   devolução, a página não tem nenhum evento de rolagem nem sai do lugar;
// - o modal aberto e fechado no mesmo instante, e a página rolada 200 px logo
//   depois (o leitor, ou o próximo clique da prova): 150 ms depois, a página
//   segue onde o leitor a deixou. As devoluções param quando o diálogo fecha;
//   antes, temporizadores de 0, 16 e 50 ms a puxavam de volta, e numa máquina
//   ocupada um deles caía entre o apertar e o soltar do clique seguinte
//   (tarefa 058).
async function checkSheetModalNoScroll(page) {
  const row = `document.querySelector('.dots[data-kind="skill"][data-key="armas"]')?.closest('.trow')?.querySelector('.nm')`;
  const close = "(() => { const m = document.querySelector('.ref-modal'); if (m?.open) m.close(); return true; })()";
  await page.eval(close);
  if (!(await page.eval(`(() => { const n = ${row}; if (!n) return false; n.scrollIntoView({ block: 'center', behavior: 'instant' }); return true; })()`))) return ['ficha, o modal sem rolar: sem a linha de Armas'];
  // A rolagem assentada (sem evento por 300 ms). O relógio só começa depois de dois quadros: o evento de rolagem do
  // scrollIntoView sai no quadro seguinte, e com a máquina ocupada o quadro pode demorar mais que os 300 ms. Antes,
  // no CI, o relógio vencia antes de o evento chegar, e ele caía dentro da medida da abertura do modal ("de 970 para
  // 970; scrollY nos eventos: 970", tarefa 127).
  await page.eval("new Promise((ok) => { const cap = setTimeout(() => ok(false), 3000); requestAnimationFrame(() => requestAnimationFrame(() => { let t = setTimeout(done, 300); function done() { removeEventListener('scroll', on); clearTimeout(cap); ok(true); } function on() { clearTimeout(t); t = setTimeout(done, 300); } addEventListener('scroll', on, { passive: true }); })); })");
  // O foco do diálogo, anotado (no Chromium o diálogo fixo não rola nem sem o
  // `preventScroll`: a opção é conferida na chamada).
  const y0 = await page.eval(`(() => { window.__p2ms = []; window.__p2msOn = () => window.__p2ms.push(Math.round(scrollY)); addEventListener('scroll', window.__p2msOn, { passive: true }); window.__p2focus = []; const f = HTMLElement.prototype.focus; window.__p2focusOrig = f; HTMLElement.prototype.focus = function (o) { window.__p2focus.push([this.tagName, !!o?.preventScroll]); return f.call(this, o); }; const y = scrollY; ${row}.click(); return y; })()`);
  await page.waitFor("document.querySelector('.ref-modal')?.open === true", 3000).catch(() => {});
  await refModalRestored(page);
  const r = await page.eval("(() => { removeEventListener('scroll', window.__p2msOn); HTMLElement.prototype.focus = window.__p2focusOrig; return { open: document.querySelector('.ref-modal')?.open === true, y: scrollY, events: window.__p2ms, focus: window.__p2focus }; })()");
  await page.eval(close);
  const problems = [];
  if (!r.open) problems.push('ficha, o modal sem rolar: o clique no nome de Armas não abriu o modal');
  if (r.events.length || Math.round(r.y) !== Math.round(y0)) problems.push(`ficha, o modal sem rolar: a página rolou ao abrir (de ${Math.round(y0)} para ${Math.round(r.y)}; scrollY nos eventos: ${r.events.slice(0, 8).join(', ') || 'nenhum'})`);
  const dlgFocus = r.focus.filter(([tag]) => tag === 'DIALOG');
  if (r.open && (!dlgFocus.length || dlgFocus.some(([, prevent]) => !prevent))) problems.push(`ficha, o modal sem rolar: o foco do diálogo sem o preventScroll (${JSON.stringify(r.focus)})`);
  // Aberto, fechado e a página rolada pelo leitor, no mesmo instante.
  const late = await page.eval(`new Promise((ok) => { const y = scrollY; ${row}.click(); const m = document.querySelector('.ref-modal'); const opened = m?.open === true; m?.close(); window.scrollTo({ top: y + 200, behavior: 'instant' }); const want = scrollY; setTimeout(() => ok({ opened, want: Math.round(want), y: Math.round(scrollY) }), 150); })`);
  if (!late.opened) problems.push('ficha, o modal sem rolar: o segundo clique no nome de Armas não abriu o modal');
  else if (late.y !== late.want) problems.push(`ficha, o modal sem rolar: depois de fechado, o modal puxou a página de volta (de ${late.want} para ${late.y})`);
  return problems;
}

async function checkSheetTraitModal(page) {
  const problems = [];
  const ref = traitReference();
  const norm = (u) => (u ?? '').replace(ref.base, '/').replace(base, '/').replace(/\/(#|$)/, '$1');
  const same = (got, want, label) => {
    if (!got) { problems.push(`ficha, o modal do traço de ${label}: não abriu`); return; }
    for (const k of ['tipo', 'nome', 'descricao']) {
      if (got[k] !== want[k]) problems.push(`ficha, o modal do traço de ${label}: ${k} ${JSON.stringify(got[k])} em vez de ${JSON.stringify(want[k])}`);
    }
    if (JSON.stringify(got.niveis) !== JSON.stringify(want.niveis)) {
      const i = want.niveis.findIndex((w, j) => JSON.stringify(w) !== JSON.stringify(got.niveis[j]));
      problems.push(`ficha, o modal do traço de ${label}: ${got.niveis.length} níveis, o ${i} é ${JSON.stringify(got.niveis[i])} em vez de ${JSON.stringify(want.niveis[i])}`);
    }
    if (norm(got.url) !== norm(want.url)) problems.push(`ficha, o modal do traço de ${label}: url ${got.url} em vez de ${want.url}`);
  };
  const isOpen = "document.querySelector('.ref-modal')?.open === true";
  const close = "(() => { const m = document.querySelector('.ref-modal'); if (m?.open) m.close(); return true; })()";
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); history.replaceState(null, '', location.pathname); return true; })()");
  await reloadAndWait(page);
  await page.waitFor("document.querySelectorAll('#skills .trow').length > 0", 10000);
  await page.eval(TRAIT_PREPARE);
  await page.waitFor("!!document.querySelector('.dots[data-kind=\"anten\"]')", 5000).catch(() => {});
  // Um nome digitado no Nomeado: o modal tem de mostrar o do catálogo.
  if (!(await page.eval(TRAIT_NAME_NOMEADO))) problems.push('ficha, o modal do traço: sem o campo do nome do Nomeado');
  for (const t of ref.traits) {
    if (!(await page.eval(traitClickName(t)))) { problems.push(`ficha, o modal do traço: sem a linha de ${t.label}`); continue; }
    await page.waitFor(isOpen, 3000).catch(() => {});
    await refModalRestored(page);
    same(await page.eval(TRAIT_READ_MODAL), t.modal, t.label);
    await page.eval(close);
  }
  // Pela marca, com o mouse: a Habilidade (verbete igual ao modal) e a
  // Centelha (o verbete do glossário é outro: o modal do traço tem de ganhar).
  const href = await page.eval('location.href');
  for (const [label, sel] of [['Habilidade', '.dots[data-kind="skill"][data-key="armas"]'], ['Centelha', '.dots[data-kind="centelha"]']]) {
    const mark = `${sel}`;
    await page.eval(`(() => { document.querySelector(${JSON.stringify(mark)}).closest('.trow').querySelector('.nm a.ref')?.setAttribute('data-p2-mark', ''); return true; })()`);
    if (!(await click(page, '[data-p2-mark]'))) { problems.push(`ficha, o modal do traço de ${label}: sem a marca no nome`); continue; }
    await page.waitFor(isOpen, 3000).catch(() => {});
    await refModalRestored(page);
    same(await page.eval(TRAIT_READ_MODAL), ref.traits.find((t) => t.label === label).modal, `${label}, pela marca`);
    if ((await page.eval('location.href')) !== href) problems.push(`ficha, a marca de ${label} saiu da página`);
    await page.eval(`(() => { document.querySelector('[data-p2-mark]')?.removeAttribute('data-p2-mark'); return true; })()`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
    await page.eval(close);
  }
  // O campo do nome da Secundária livre: clicar nele é para escrever.
  await page.eval(`(() => { document.querySelector('.dots[data-kind="skill2"][data-key="livre-1"]').closest('.trow').querySelector('.nm input').setAttribute('data-p2-free', ''); return true; })()`);
  if (await click(page, '[data-p2-free]')) {
    // O estado final esperado é o diálogo fechado: espera um quadro e confere.
    await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
    if (await page.eval(isOpen)) problems.push('ficha, clicar no campo do nome da Secundária livre abriu o modal');
  } else problems.push('ficha, sem o campo do nome da Secundária livre');
  await page.eval(close);
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); return true; })()");
  await reloadAndWait(page);
  return problems;
}

// As conferências malignas (texto com HTML e aspas vindo de uma ficha
// importada) numa ficha só: um link #p= com os cinco casos, um recarregar
// só, e cada conferência com o critério de antes. A ordem do plantio
// importa: o arsenal do primeiro caso recebe a arma empunhada do segundo.
async function checkSheetEvil(page) {
  const problems = [];
  const link = await page.eval(`(() => {
    const s = JSON.parse(localStorage.getItem('centelha:ficha'));
    ${plantFloorNotice()}
    ${plantArsenalEvil()}
    ${plantArmorEvil()}
    ${plantStrengthEvil()}
    ${plantPhotoEvil()}
    return '#p=' + btoa(unescape(encodeURIComponent(JSON.stringify(s))));
  })()`);
  await page.eval(`(() => { window.__old = true; location.hash = '${link}'; location.reload(); return true; })()`);
  for (let i = 0; i < 300; i++) {
    if (await page.eval(`!window.__old && ${HYDRATED}`).catch(() => false)) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  // o aviso do piso primeiro: as outras fecham os diálogos abertos
  problems.push(...(await checkSheetFloorNotice(page)));
  problems.push(...(await checkSheetArsenalEvil(page)));
  problems.push(...(await checkSheetArmorEvil(page)));
  problems.push(...(await checkSheetStrengthEvil(page)));
  problems.push(...(await checkSheetPhotoEvil(page)));
  return problems;
}


/** As conferências da parte `part` da ficha (nada, fora da ficha). */
async function checkSheet(page, times, part) {
  const problems = [];
  const t0 = Date.now();
  if (!(await page.eval("!!document.getElementById('ficha-regras')"))) return problems;
  const read = () => page.eval(`({
    spent: document.getElementById('xpSpent').textContent,
    rem: document.getElementById('xpRem').textContent,
    brk: document.getElementById('xpBreak').textContent,
    race: document.getElementById('raca-sel').value,
    options: document.getElementById('raca-sel').options.length,
    info: document.getElementById('raca-info').textContent.slice(0, 40),
    nome: document.querySelector('.idrow .txt[data-id="nome"]').value,
    stored: localStorage.getItem('centelha:ficha'),
  })`);
  // A ficha pronta: a barra de XP escrita e a ficha guardada (na primeira
  // parte as conferências de toda página já deram esse tempo; nas outras, a
  // ficha acabou de abrir).
  if (part > 0) await page.waitFor("document.getElementById('xpBreak').textContent.startsWith('Atrib ') && !!localStorage.getItem('centelha:ficha')", 10000).catch(() => {});
  const s = await read();
  if (!s.options || !s.brk.startsWith('Atrib ') || !s.stored) problems.push(`ficha, ao abrir: ${JSON.stringify({ ...s, stored: !!s.stored })}`);
  // O "Nesta página" e a âncora saem do caminho do ponteiro, logo ao abrir a
  // ficha (ver `sheetHideOnThisPage`); na parte 2 ele é conferido antes.
  if (part === 1) problems.push(...(await checkSheetOnThisPage(page)));
  await sheetHideOnThisPage(page);
  if (part === 0) {
    // Nome e Raça: mudam, guardam e voltam iguais ao recarregar.
    await focusSteady(page, '.idrow .txt[data-id="nome"]');
    await page.send('Input.insertText', { text: 'Kael' });
    const other = await page.eval("(() => { const s = document.getElementById('raca-sel'); const o = [...s.options].find((x) => x.value !== s.value); s.value = o.value; s.dispatchEvent(new Event('change')); return o.value; })()");
    let before;
    if ((await untilTrue(async () => { before = await read(); return before.nome === 'Kael' && before.race === other && JSON.parse(before.stored ?? '{}').nome === 'Kael'; })) === null) {
      problems.push(late(`ficha, nome e Raça: ${JSON.stringify({ ...before, stored: before.stored?.slice(0, 80) })}`));
    }
    await reloadAndWait(page);
    const after = await read();
    if (after.nome !== 'Kael' || after.race !== other || after.spent !== before.spent) problems.push(`ficha, ao recarregar: antes ${JSON.stringify({ ...before, stored: 0 })}, depois ${JSON.stringify({ ...after, stored: 0 })}`);
  }
  for (const f of SHEET_PARTS[part]) {
    if (sheetChecks && !sheetChecks.includes(f.name.replace('checkSheet', ''))) continue;
    const t = Date.now();
    problems.push(...(await f(page, read)));
    times.push(`${f.name.replace('checkSheet', '')} ${((Date.now() - t) / 1000).toFixed(1)}`);
  }
  times.unshift(`ficha ${((Date.now() - t0) / 1000).toFixed(1)}`);
  return problems;
}

// O link #p= ganha da ficha guardada; o Resetar abre o diálogo, o clique no
// fundo fecha sem limpar, e o confirmar limpa a ficha e o endereço.
async function checkSheetLinkReset(page, read) {
  const problems = [];
  // Pelo link #p=: a ficha do link ganha da guardada.
  const link = await page.eval(`(() => {
    const s = JSON.parse(localStorage.getItem('centelha:ficha'));
    s.nome = 'Do Link';
    return '#p=' + btoa(unescape(encodeURIComponent(JSON.stringify(s))));
  })()`);
  await page.eval(`(() => { window.__old = true; location.hash = '${link}'; location.reload(); return true; })()`);
  for (let i = 0; i < 300; i++) {
    if (await page.eval(`!window.__old && ${HYDRATED}`).catch(() => false)) break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  const fromLink = await read();
  if (fromLink.nome !== 'Do Link') problems.push(`ficha pelo link #p=: ${fromLink.nome}`);
  // Resetar: o diálogo abre com o foco no Cancelar, e o clique no fundo
  // fecha sem limpar (o `fecharNoFundo` do site atual).
  const openReset = async () => {
    await page.eval("document.getElementById('f-reset').click()");
    for (let i = 0; i < 30; i++) {
      if (await page.eval("!!document.querySelector('dialog.ui-dlg[open]')")) return true;
      await new Promise((ok) => setTimeout(ok, 100));
    }
    return false;
  };
  if (await openReset()) {
    const focused = await page.eval("document.activeElement?.className ?? ''");
    if (!focused.includes('ui-dlg-cancelar')) problems.push(`Resetar: o foco não abriu no Cancelar (${focused})`);
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: 3, y: 3, button: 'left', clickCount: 1 });
    // Espera o diálogo fechar (até 3 s) e mais 50 ms, para ainda pegar uma
    // limpeza atrasada da ficha.
    await page.waitFor("!document.querySelector('dialog.ui-dlg[open]')", 3000).catch(() => {});
    await new Promise((ok) => setTimeout(ok, 50));
    const still = await page.eval("({ open: !!document.querySelector('dialog.ui-dlg[open]'), nome: document.querySelector('.idrow .txt[data-id=\"nome\"]').value })");
    if (still.open || still.nome !== 'Do Link') problems.push(`Resetar: o clique no fundo ${still.open ? 'não fechou o diálogo' : 'limpou a ficha'}`);
  } else problems.push('Resetar não abriu o diálogo');
  // Resetar: confirma, apaga a chave e limpa o endereço.
  await page.eval("document.getElementById('f-reset').click()");
  let confirm = null;
  for (let i = 0; i < 30 && !confirm; i++) {
    await new Promise((ok) => setTimeout(ok, 100));
    confirm = await page.eval("(() => { const d = document.querySelector('dialog.ui-dlg[open]'); return d ? d.querySelector('.ui-dlg-tit').textContent : null; })()");
  }
  if (confirm !== 'Limpar ficha') problems.push(`Resetar não pediu confirmação: ${confirm}`);
  await page.eval("document.querySelector('dialog.ui-dlg[open] .ui-dlg-ok')?.click()");
  // O diálogo fecha e só então a ficha se limpa: com 4 abas na CI isso pode
  // passar de um quadro, então espera até 3 s.
  let reset;
  for (let i = 0; i < 30; i++) {
    reset = await page.eval("({ nome: document.querySelector('.idrow .txt[data-id=\"nome\"]').value, hash: location.hash, spent: document.getElementById('xpSpent').textContent })");
    if (reset.nome === '' && reset.hash === '') break;
    await new Promise((ok) => setTimeout(ok, 100));
  }
  if (reset.nome !== '' || reset.hash !== '') problems.push(`Resetar não limpou: ${JSON.stringify(reset)}`);
  return problems;
}

async function checkFeatTree(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('.arv-node')"))) return problems;
  const state = () => page.eval(`(() => {
    const nodes = [...document.querySelectorAll('.arv-node')];
    const edges = nodes.reduce((n, el) => n + el.dataset.prereq.split(' ').filter((p) => p && document.querySelector('.arv-node[data-id="' + p + '"]')).length, 0);
    return {
      shown: [...document.querySelectorAll('.arv-detalhe')].filter((p) => !p.hidden).map((p) => p.dataset.for),
      pressed: nodes.filter((n) => n.getAttribute('aria-pressed') === 'true').map((n) => n.dataset.id),
      chain: nodes.filter((n) => n.classList.contains('chain')).map((n) => n.dataset.id).sort().join(' '),
      paths: document.querySelectorAll('.arv-edges path').length,
      edges,
    };
  })()`);
  let s = await state();
  if (s.shown.length || s.pressed.length) problems.push(`árvore, ao abrir: ${JSON.stringify(s)}`);
  if (s.paths !== s.edges) problems.push(`a árvore desenhou ${s.paths} setas, e os pré-requisitos da Proeza pedem ${s.edges}`);
  // O nó com a maior cadeia: o painel dele aparece e a cadeia acende.
  const target = await page.eval(`(() => {
    const nodes = [...document.querySelectorAll('.arv-node')];
    nodes.sort((a, b) => b.dataset.chain.split(' ').length - a.dataset.chain.split(' ').length);
    return { id: nodes[0].dataset.id, chain: nodes[0].dataset.chain.split(' ').filter((c) => c !== nodes[0].dataset.id && document.querySelector('.arv-node[data-id="' + c + '"]')).sort().join(' ') };
  })()`);
  if (!(await click(page, `.arv-node[data-id="${target.id}"]`))) problems.push('sem nó para clicar na árvore');
  if ((await untilTrue(async () => { s = await state(); return s.shown.join() === target.id && s.pressed.join() === target.id && s.chain === target.chain; })) === null) {
    problems.push(late(`o clique no nó ${target.id} não mostrou o painel e a cadeia: ${JSON.stringify(s)} (cadeia esperada: ${target.chain})`));
  }
  // O ✕ fecha. O clique no nó rola a página até o painel, com rolagem suave e `block: 'nearest'`: ela acaba com o
  // painel inteiro na janela. Antes de medir o ✕, a prova espera esse estado (até 5 s) e a rolagem parada. No CI
  // carregado, a rolagem suave ficava sem quadro durante a medida e chegava ao alvo entre a conferência do ponto e
  // o apertar: o clique caía 48 px abaixo, no painel, e não no ✕ (tarefa 127).
  await page.waitFor(`(() => { const p = document.querySelector('.arv-detalhe[data-for="${target.id}"]'); if (!p || p.hidden) return true; const r = p.getBoundingClientRect(); return r.height > innerHeight || (r.top >= -1 && r.bottom <= innerHeight + 1); })()`, 5000).catch(() => {});
  await settleScroll(page);
  if (!(await click(page, `.arv-detalhe[data-for="${target.id}"] .x`))) problems.push('sem o ✕ do painel da árvore');
  if ((await untilTrue(async () => { s = await state(); return !s.shown.length && !s.pressed.length && !s.chain; })) === null) {
    problems.push(late(`o ✕ não fechou o painel da árvore: ${JSON.stringify(s)}`));
  }
  // As etiquetas do painel seguem o select() do site atual: Nível,
  // modificador (title `rótulo: valor`, sem a unidade), tipo/custo, Rascunho;
  // sem XP. A lista da mesma Técnica segue o TecnicaItem.
  const badges = await page.eval(`(() => {
    const panels = [...document.querySelectorAll('.arv-detalhe')];
    const bad = [];
    let checked = 0;
    for (const p of panels) {
      const list = [...p.querySelectorAll('.badge')];
      const cls = list.map((b) => b.classList.contains('banda') ? 'nivel' : b.classList.contains('mod') ? 'mod' : b.classList.contains('pendente') ? 'rascunho' : /XP$/.test(b.textContent) ? 'xp' : 'tipo');
      const want = ['nivel', 'mod', 'tipo', 'rascunho'].filter((k) => cls.includes(k));
      if (cls.join() !== want.join()) bad.push(p.dataset.for + ': ' + cls.join());
      const mod = p.querySelector('.badge.mod');
      const item = document.getElementById(p.dataset.for)?.querySelector('.badge.mod');
      if (mod) {
        checked++;
        const t = mod.getAttribute('title');
        if (!t.endsWith(': ' + mod.textContent) || (item && !item.getAttribute('title').startsWith(t))) bad.push(p.dataset.for + ': title ' + t + ' | lista ' + item?.getAttribute('title'));
      }
    }
    return { bad: bad.slice(0, 3), checked, panels: panels.length };
  })()`);
  if (badges.bad.length) problems.push(`etiquetas do painel da árvore fora da ordem do site atual: ${badges.bad.join('; ')}`);
  // A prova não passa em branco: há painéis, e se a lista tem modificador o
  // painel também conferiu algum.
  const listHasMod = await page.eval("!!document.querySelector('.tec .badge.mod')");
  if (!badges.panels) problems.push('a árvore não tem painéis para conferir as etiquetas');
  if (listHasMod && !badges.checked) problems.push('a lista tem modificador e nenhum painel da árvore tem');
  return problems;
}

/**
 * `marcadores/` (tarefa 067): a lista sai de `centelha:marcadores`, com marcadores falsos gravados no navegador
 * (duas Técnicas, duas Artes e um id que o catálogo não tem), na ordem em que foram marcados; o ★ remove (a chave
 * regravada, a lista refeita, o foco na lista); o ☆ de uma página do livro aparece na lista; e as duas frases da
 * lista vazia. No fim, a chave volta ao que era.
 */
async function checkMarkersPage(contextId, ctx, page, url) {
  const problems = [];
  const KEY = 'centelha:marcadores';
  const saved = await page.eval(`localStorage.getItem(${JSON.stringify(KEY)})`);
  const set = async (list) => {
    await page.eval(`(() => { localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(JSON.stringify(list))}); return true; })()`);
    await reloadAndWait(page);
  };
  const LIST = `(() => {
    const out = document.getElementById('mk-out');
    return {
      groups: [...out.querySelectorAll('h2')].map((h) => h.textContent),
      items: [...out.querySelectorAll('.mk-list li')].map((li) => ({ text: li.querySelector('a').textContent, href: li.querySelector('a').getAttribute('href'), detail: li.querySelector('.muted').textContent, bm: li.querySelector('button').dataset.bm, label: li.querySelector('button').getAttribute('aria-label'), star: li.querySelector('button').textContent, pressed: li.querySelector('button').getAttribute('aria-pressed') })),
      text: out.textContent.trim(),
      focus: document.activeElement === out,
    };
  })()`;
  try {
    const { base, tec, art } = await page.eval(`(() => ({
      base: document.getElementById('mk-out').dataset.base,
      tec: JSON.parse(document.getElementById('marcadores-tecnicas').textContent).slice(0, 2),
      art: JSON.parse(document.getElementById('marcadores-artes').textContent).slice(0, 2),
    }))()`);
    // marcados nesta ordem: Arte, Técnica, id fora do catálogo, Técnica, Arte
    await set([`arte:${art[1][0]}`, `tecnica:${tec[1][0]}`, 'tecnica:nao-existe', `tecnica:${tec[0][0]}`, `arte:${art[0][0]}`]);
    let r = await page.eval(LIST);
    const want = [
      ...[tec[1], tec[0]].map((t) => ({ text: t[1], href: `${base}caminhos/${t[2]}/#${t[0]}`, detail: `N${t[3]}`, bm: `tecnica:${t[0]}` })),
      ...[art[1], art[0]].map((a) => ({ text: a[1], href: `${base}artes/catalogo/#${a[0]}`, detail: a[2], bm: `arte:${a[0]}` })),
    ];
    const got = r.items.map(({ text, href, detail, bm }) => ({ text, href, detail, bm }));
    if (JSON.stringify(r.groups) !== JSON.stringify(['Técnicas', 'Artes']) || JSON.stringify(got) !== JSON.stringify(want)) {
      problems.push(`marcadores, a lista: ${JSON.stringify({ groups: r.groups, got })}; esperava ${JSON.stringify(want)}`);
    }
    if (r.items.some((i) => i.star !== '★' || i.pressed !== 'true' || i.label !== `Remover ${i.text} dos marcadores`)) problems.push(`marcadores, o ★ de remover: ${JSON.stringify(r.items.map((i) => [i.star, i.pressed, i.label]))}`);
    // o destino de cada link existe no dist (a âncora na página dele)
    for (const w of [want[0], want[2]]) {
      const ok = await page.eval(`fetch(${JSON.stringify(w.href.split('#')[0])}).then((x) => x.text()).then((h) => h.includes('id="${w.href.split('#')[1]}"')).catch(() => false)`);
      if (!ok) problems.push(`marcadores, o link ${w.href} não chega a uma âncora com esse id`);
    }
    // o ★ da primeira Técnica remove
    if (!(await click(page, `#mk-out button[data-bm="tecnica:${tec[1][0]}"]`))) problems.push('marcadores, o ★ da primeira Técnica não recebeu o clique');
    else {
      r = await page.eval(LIST);
      const stored = JSON.parse(await page.eval(`localStorage.getItem(${JSON.stringify(KEY)})`));
      if (r.items.length !== 3 || r.items[0].bm !== `tecnica:${tec[0][0]}`) problems.push(`marcadores, depois do ★: ${JSON.stringify(r.items.map((i) => i.bm))}`);
      if (stored.includes(`tecnica:${tec[1][0]}`) || stored.length !== 4) problems.push(`marcadores, a chave depois do ★: ${JSON.stringify(stored)}`);
      if (!r.focus) problems.push('marcadores, depois do ★ o foco não foi para a lista');
    }
    // o ☆ de uma página do livro (o catálogo das Artes) aparece na lista
    const stored = JSON.parse(await page.eval(`localStorage.getItem(${JSON.stringify(KEY)})`));
    const { page: book } = await openWithIslands(contextId, ctx, new URL('../artes/catalogo/', url).href);
    const id = await book.eval(`(() => { const have = ${JSON.stringify(stored)}; const b = [...document.querySelectorAll('button[data-bm^="arte:"]')].find((x) => !have.includes(x.dataset.bm)); return b ? b.dataset.bm : null; })()`);
    if (!id) problems.push('marcadores, o catálogo das Artes sem ☆ livre');
    else if (!(await click(book, `button[data-bm="${id}"]`))) problems.push(`marcadores, o ☆ de ${id} no catálogo não recebeu o clique`);
    else {
      await reloadAndWait(page);
      r = await page.eval(LIST);
      if (!r.items.some((i) => i.bm === id)) problems.push(`marcadores, o ☆ de ${id} marcado no catálogo não aparece na lista: ${JSON.stringify(r.items.map((i) => i.bm))}`);
    }
    await book.close().catch(() => {});
    // a lista vazia e a lista sem nada do catálogo
    await set([]);
    r = await page.eval(LIST);
    if (r.text !== 'Nada marcado ainda. Clique no ☆ ao lado de uma Técnica ou Arte.') problems.push(`marcadores, a lista vazia: ${JSON.stringify(r.text)}`);
    await set(['tecnica:nao-existe', 'regra:x']);
    r = await page.eval(LIST);
    if (r.text !== 'Nenhum marcador disponível nos módulos ativos.') problems.push(`marcadores, só ids fora do catálogo: ${JSON.stringify(r.text)}`);
  } finally {
    await page.eval(`(() => { ${saved === null ? `localStorage.removeItem(${JSON.stringify(KEY)})` : `localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(saved)})`}; return true; })()`);
    await reloadAndWait(page);
  }
  return problems;
}

/**
 * `armorium/` (ADR 0014): o seletor de versão, só de CSS (o estilo e a
 * Relíquia trocam a imagem de cada peça); o visor, que abre no clique numa
 * peça com a imagem inteira e o nome dela; o zoom a mais no clique na imagem;
 * e o fechar no clique fora da imagem e no ✕ (pedido do autor de 16/12/2026).
 */
async function checkArmoriumPage(page) {
  const problems = [];
  const say = (m) => problems.push(`armorium, ${m}`);
  const SHOWN = "[...document.querySelector('.av-card').querySelectorAll('a.av-img')].filter((a) => getComputedStyle(a).display !== 'none').map((a) => a.dataset.e + ':' + a.dataset.r).join()";
  const VIS = "(() => { const d = document.getElementById('av-visor'), i = document.getElementById('av-visor-img'); return { open: d.open, src: i.getAttribute('src'), cap: document.getElementById('av-visor-cap').textContent, zoom: d.classList.contains('zoom-mais'), ov: document.body.style.overflow }; })()";
  const pick = (v) => click(page, `.av-sel label:has(> input[name="av-estilo"][value="${v}"])`);
  const outside = async () => {
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: 8, y: 450, button: 'left', clickCount: 1 });
  };
  try {
    if ((await page.eval(SHOWN)) !== 'comum:0') say(`de partida, a primeira peça mostra ${await page.eval(SHOWN)} (era comum:0)`);
    await pick('nordico');
    if ((await until(page, `${SHOWN} === 'nordico:0'`)) === null) say(`o estilo nórdico: a primeira peça mostra ${await page.eval(SHOWN)}`);
    await click(page, '.av-sel label.av-rel');
    if ((await until(page, `${SHOWN} === 'nordico:1'`)) === null) say(`a Relíquia nórdica: a primeira peça mostra ${await page.eval(SHOWN)}`);
    await click(page, '.av-sel label.av-rel');
    await pick('comum');
    if ((await until(page, `${SHOWN} === 'comum:0'`)) === null) say(`de volta à comum: a primeira peça mostra ${await page.eval(SHOWN)}`);

    const card = '.av-card a.av-img[data-e="comum"][data-r="0"]';
    const want = await page.eval(`(() => { const a = document.querySelector('${card}'); return { src: a.getAttribute('href'), cap: a.querySelector('img').alt }; })()`);
    const open = async () => {
      await click(page, card);
      return until(page, "document.getElementById('av-visor').open && document.getElementById('av-visor-img').complete && document.getElementById('av-visor-img').naturalWidth > 0", 5000);
    };
    if ((await open()) === null) { say(`o clique na peça não abriu o visor com a imagem (${JSON.stringify(await page.eval(VIS))})`); return problems; }
    let v = await page.eval(VIS);
    if (v.src !== want.src || v.cap !== want.cap || v.ov !== 'hidden' || v.zoom) say(`o visor aberto: ${JSON.stringify(v)} (esperado ${JSON.stringify(want)}, a página sem rolagem e sem zoom)`);
    const fit = await page.eval("(() => { const b = document.getElementById('av-visor-img').getBoundingClientRect(); return b.width > innerWidth * 0.3 || b.height > innerHeight * 0.6 ? (b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5) : 'pequena'; })()");
    if (fit !== true) say(`a imagem do visor não ocupa a tela ou sai dela (${fit})`);
    await click(page, '#av-visor-img');
    if ((await until(page, "document.getElementById('av-visor').classList.contains('zoom-mais')")) === null) say(`o clique na imagem não ampliou (${JSON.stringify(await page.eval(VIS))})`);
    await click(page, '#av-visor-img');
    if ((await until(page, "!document.getElementById('av-visor').classList.contains('zoom-mais')")) === null) say('o segundo clique na imagem não voltou do zoom');
    if (!(await page.eval(VIS)).open) say('o clique na imagem fechou o visor');
    await click(page, '#av-visor-img');
    await until(page, "document.getElementById('av-visor').classList.contains('zoom-mais')");
    await outside();
    if ((await until(page, "!document.getElementById('av-visor').open && document.body.style.overflow === ''")) === null) say(`o clique fora da imagem não fechou o visor (${JSON.stringify(await page.eval(VIS))})`);
    if ((await open()) === null) say('o visor não abriu de novo');
    else {
      v = await page.eval(VIS);
      if (v.zoom) say('o visor abriu de novo ainda com o zoom');
      await click(page, '#av-visor .lb-fechar');
      if ((await until(page, "!document.getElementById('av-visor').open && document.body.style.overflow === ''")) === null) say('o ✕ não fechou o visor');
    }
  } catch (e) {
    say(`a prova parou: ${e.message}`);
  }
  return problems;
}

/**
 * `recompensa/` (tarefa 067): a calculadora com dois casos conferidos contra o site atual (os textos da
 * referência de paridade, `tests/parity/reward.json`, que executa o `recompensa.ts` e o script da página): a
 * bolsa e o recibo inteiro; a estimativa do confronto e o "usar como desafio"; as linhas a mais e a menos; e, em
 * 375 px, a página sem rolagem de lado, com a tabela rolando dentro do quadro.
 */

async function checkRewardPage(page) {
  const problems = [];
  const ref = JSON.parse(readFileSync(new URL('../../tests/parity/reward.json', import.meta.url), 'utf8'));
  const texts = ref.cases.filter((c) => c.fn === 'textos');
  // um só pelo confronto, com sobra; e um pelos dois caminhos, meio degrau, viagem e "Outro ×"
  const cases = [texts.find((c) => c.args[0].dificuldade === null && /sobram/.test(c.out.bolsa)), texts.find((c) => c.args[0].desafio !== null && c.args[0].dificuldade !== null && c.args[0].desafio % 1 && c.args[0].outro > 0 && c.args[0].outro !== 1 && c.args[0].viagemDias > 0)];
  const READ = "(() => ({ bolsa: document.querySelector('[data-rc=\"bolsa\"]').textContent, itens: [...document.querySelectorAll('[data-rc=\"recibo\"] li')].map((l) => l.textContent) }))()";
  for (const c of cases) {
    if (!c) { problems.push('recompensa, a referência não tem o caso procurado'); continue; }
    const e = c.args[0];
    const path = e.desafio === null ? 'pericia' : e.dificuldade === null ? 'confronto' : 'ambos';
    const steps = [['caminho', path], ['trabalho', e.trabalho], ['tarefa', e.tarefa], ['desafio', e.desafio ?? ''], ['dificuldade', e.dificuldade ?? ''], ['semanas', e.semanas], ['viagemDias', e.viagemDias], ['risco', e.risco], ['tom', e.tom], ['outro', e.outro], ['pessoas', e.pessoas], ['grupo', e.grupo]];
    await page.eval(`(() => {
      for (const [k, v] of ${JSON.stringify(steps)}) {
        const f = document.querySelector('[data-rc="' + k + '"]');
        f.value = String(v);
        f.dispatchEvent(new Event('input', { bubbles: true }));
        f.dispatchEvent(new Event('change', { bubbles: true }));
      }
      return true;
    })()`);
    const got = await page.eval(READ);
    if (got.bolsa !== c.out.bolsa || JSON.stringify(got.itens) !== JSON.stringify(c.out.itens)) problems.push(`recompensa, ${JSON.stringify(e)}: ${JSON.stringify(got)}; o site atual dá ${JSON.stringify(c.out)}`);
  }
  // a estimativa: 4 criaturas de desafio 0 dão desafio 1, e o botão o põe no campo
  const est = ref.cases.find((c) => c.fn === 'estimar' && c.args[0].length === 1 && c.args[0][0].desafio === 0 && c.args[0][0].quantidade === 4);
  const r = await page.eval(`(() => {
    const q = document.querySelector('[data-rc-l="quantidade"]');
    q.value = '4';
    q.dispatchEvent(new Event('input', { bubbles: true }));
    const text = document.querySelector('[data-rc="estimativa"]').textContent;
    const usar = document.querySelector('[data-rc="usar"]');
    const shown = !usar.hidden;
    document.querySelector('[data-rc="caminho"]').value = 'confronto';
    document.querySelector('[data-rc="caminho"]').dispatchEvent(new Event('change', { bubbles: true }));
    usar.click();
    document.querySelector('[data-rc="mais"]').click();
    const two = document.querySelectorAll('.rc-linha').length;
    document.querySelector('[data-rc="menos"]').click();
    document.querySelector('[data-rc="menos"]').click();
    return { text, shown, desafio: document.querySelector('[data-rc="desafio"]').value, first: document.querySelector('[data-rc="recibo"] li')?.textContent, two, one: document.querySelectorAll('.rc-linha').length, hiddenDif: document.querySelector('[data-rc-so="pericia"]').hidden };
  })()`);
  if (!est || r.text !== est.out.texto || !r.shown || r.desafio !== String(est.out.estimado) || !r.first?.startsWith(`Confronto: desafio ${est.out.estimado}, `)) problems.push(`recompensa, a estimativa e o "usar": ${JSON.stringify(r)}; o site atual dá ${JSON.stringify(est?.out)}`);
  if (r.two !== 2 || r.one !== 1) problems.push(`recompensa, as linhas do confronto: ${r.two} depois do "+", ${r.one} depois de dois "−"`);
  if (!r.hiddenDif) problems.push('recompensa, no caminho Confronto o campo da Dificuldade aparece');
  // 375 px: a página não rola de lado; a tabela rola dentro do quadro, que recebe o foco
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  let last = null;
  try {
    const ok = await untilTrue(async () => {
      last = await page.eval("(() => { const w = document.querySelector('.rc-tabela'); return { doc: document.documentElement.scrollWidth, wide: w.scrollWidth > w.clientWidth + 1, tab: w.tabIndex, caption: !!w.querySelector('caption'), rows: w.querySelectorAll('tbody th[scope=row]').length }; })()");
      return last.doc <= PHONE.width && last.wide;
    }, 3000);
    if (ok === null) problems.push(`recompensa, em 375 px: ${JSON.stringify(last)}`);
    else if (last.tab !== 0 || !last.caption || last.rows < 1) problems.push(`recompensa, a tabela: ${JSON.stringify(last)}`);
  } finally {
    await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  }
  return problems;
}

/** O rolador: a linha do pool, e uma rolagem que confere a soma e o resumo. */
async function checkRoller(page) {
  const problems = [];
  if (!(await page.eval("!!document.querySelector('.rolador')"))) return problems;
  const pool0 = await page.eval("document.querySelector('[data-rd=\"pool\"]').textContent");
  if (pool0 !== 'Pool: 3d6') problems.push(`rolador, pool ao abrir: ${pool0}`);
  await page.eval(`(() => {
    const set = (k, v) => { const i = document.querySelector('[data-rd="' + k + '"]'); i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); };
    set('atr', '3'); set('hab', '4'); set('esp', '1'); set('bonus', '+1d6+2'); set('alvo', '5');
    return true;
  })()`);
  const pool1 = await page.eval("document.querySelector('[data-rd=\"pool\"]').textContent");
  if (pool1 !== 'Pool: 3d6 +2 · +1d6 descartando 1') problems.push(`rolador, pool depois dos campos: ${pool1}`);
  await page.eval("document.querySelector('[data-rd=\"roll\"]').click()");
  // O resultado aparece com o total escrito.
  if ((await until(page, "(() => { const o = document.querySelector('[data-rd=\"out\"]'); return !o.hidden && !!o.querySelector('.rd-total')?.textContent; })()")) === null) {
    problems.push(late('rolador, o resultado da rolagem não apareceu'));
    return problems;
  }
  const r = await page.eval(`(() => {
    const out = document.querySelector('[data-rd="out"]');
    const main = [...out.querySelectorAll('.die:not(.bonus)')];
    const kept = main.filter((d) => !d.classList.contains('dropped')).reduce((s, d) => s + +d.textContent, 0);
    const bonus = [...out.querySelectorAll('.die.bonus')].reduce((s, d) => s + +d.textContent, 0);
    return {
      hidden: out.hidden, main: main.length, dropped: out.querySelectorAll('.die.dropped').length,
      bonusDice: out.querySelectorAll('.die.bonus').length, sum: kept + 2 + bonus + 2,
      total: +out.querySelector('.rd-total').textContent, desc: out.querySelector('.muted').textContent,
      res: out.querySelector('.rd-res')?.textContent ?? null,
    };
  })()`);
  const want = { hidden: false, main: 4, dropped: 1, bonusDice: 1, desc: '(4d6 +2, −1 menor +1d6 +2)' };
  if (Object.entries(want).some(([k, v]) => r[k] !== v) || r.sum !== r.total || !/^(Sucesso! supera 5|Falha: não supera 5)/.test(r.res ?? '')) {
    problems.push(`rolador, rolagem: ${JSON.stringify(r)}`);
  }
  return problems;
}

/**
 * `grid/fita/`, o ensaio de papel da fita do tempo (tarefa G006): estático. Cada botão de Tick mostra um quadro
 * só, o dele, com a fila e as três variações visíveis e com altura; a fita por peça tem uma linha por peça e os
 * blocos dentro da largura dela; nenhuma ilustração.
 */
async function checkFitaPage(page) {
  const problems = [];
  const say = (m) => problems.push(`fita, ${m}`);
  const ticks = await page.eval("[...document.querySelectorAll('.fita-radio')].map((r) => r.id.slice(6))");
  if (ticks.length !== 4) say(`há ${ticks.length} botões de Tick, e o ensaio tem 4`);
  for (const t of ticks) {
    await page.eval(`document.querySelector('label[for="fita-t${t}"]').click()`);
    const s = await page.eval(`(() => {
      const shown = [...document.querySelectorAll('.fita-quadro')].filter((q) => q.getBoundingClientRect().height > 0);
      const q = shown[0];
      if (!q) return { shown: 0 };
      const vars = [...q.querySelectorAll('.fita-variacao')].map((v) => v.getBoundingClientRect().height);
      const rows = q.querySelectorAll('[data-variacao="a"] .fita-linha:not(.fita-cabeca)').length;
      const strip = q.querySelector('.fita-pecas').getBoundingClientRect();
      const out = [...q.querySelectorAll('.fita-bloco')].filter((b) => { const r = b.getBoundingClientRect(); return r.right > strip.right + 1 || r.width < 8; }).length;
      const queue = q.querySelectorAll('.fita-declara li').length;
      return { shown: shown.length, t: q.dataset.t, vars, rows, out, queue, imgs: document.querySelectorAll('main img').length };
    })()`);
    if (s.shown !== 1 || s.t !== t) { say(`com o Tick ${t}, ${s.shown} quadros à vista (o ${s.t})`); continue; }
    if (s.vars.length !== 3 || s.vars.some((h) => h < 80)) say(`no Tick ${t}, as variações têm alturas ${s.vars.join(', ')}`);
    if (s.rows !== 6) say(`no Tick ${t}, a fita por peça tem ${s.rows} linhas, e a cena tem 6 peças`);
    if (s.out) say(`no Tick ${t}, ${s.out} blocos saem da fita ou somem`);
    if (s.queue < 1) say(`no Tick ${t}, a fila não tem ninguém declarando`);
    if (s.imgs) say(`há ${s.imgs} imagens no ensaio, que não usa ilustração`);
  }
  return problems;
}

/**
 * `grid/`, o Grid local (tarefa G003): o desenho em WebGL2 da cena fixa.
 * - a página abre, a ilha liga o desenho, o mapa e as ilustrações sobem, e o quadro tem de 4 a 7 chamadas de
 *   desenho e menos de 50 chamadas WebGL (plano do Grid, §6.1);
 * - desenho sob demanda: parada, a cena não pinta nenhum quadro em 1,5 s; arrastar a câmera pinta, e ao soltar
 *   para de novo;
 * - a perda de contexto (`WEBGL_lose_context`): a cena volta sem recarregar;
 * - o teste de imagem (`?teste=cartao`, um cartão só, de frente): a ilustração no cartão tem a proporção da
 *   original e, reduzida a 48 px de largura, a mesma imagem (a diferença média por canal fica abaixo do limite):
 *   nem esticada nem cortada (regra 9).
 */
async function checkGridPage(contextId, ctx, page, url) {
  const problems = [];
  const say = (m) => problems.push(`grid, ${m}`);
  const STATE = "(window.centelhaGrid ? JSON.parse(window.centelhaGrid.estado()) : null)";
  const error = await page.eval("(() => { const e = document.getElementById('grid-erro'); return e && !e.hidden ? e.textContent : null; })()");
  if (error) { say(`o desenho não ligou: ${error}`); return problems; }
  if ((await until(page, `(() => { const s = ${STATE}; return !!s && s.mapa && s.artes; })()`, 30000)) === null) {
    say(`o mapa e as ilustrações não subiram em 30 s: ${JSON.stringify(await page.eval(STATE))}`);
    return problems;
  }
  const quiet = () => new Promise((ok) => setTimeout(ok, 1500));
  // Parada: a contagem de quadros não anda (o último quadro da subida já saiu).
  await quiet();
  let s = await page.eval(STATE);
  if (s.desenhos < 4 || s.desenhos > 7) say(`o quadro teve ${s.desenhos} chamadas de desenho (de 4 a 7)`);
  if (s.chamadas >= 50) say(`o quadro teve ${s.chamadas} chamadas WebGL (menos de 50)`);
  await quiet();
  const still = await page.eval(STATE);
  if (still.quadros !== s.quadros) say(`parada, a cena pintou ${still.quadros - s.quadros} quadros em 1,5 s (o desenho é sob demanda)`);
  // Arrastar a câmera pinta; soltar para.
  const box = await page.eval("(() => { const c = document.getElementById('grid-tela'); c.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = c.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()");
  await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: box.x, y: box.y, button: 'left', clickCount: 1 });
  for (let i = 1; i <= 8; i++) {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: box.x + i * 12, y: box.y + i * 3, button: 'left', buttons: 1 });
    await page.eval('new Promise((ok) => requestAnimationFrame(() => ok(true)))');
  }
  await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: box.x + 96, y: box.y + 24, button: 'left', clickCount: 1 });
  const dragged = await page.eval(STATE);
  if (dragged.quadros <= still.quadros) say('arrastar a câmera não pintou nenhum quadro');
  await quiet();
  const settled = await page.eval(STATE);
  await quiet();
  const after = await page.eval(STATE);
  if (after.quadros !== settled.quadros) say(`depois de soltar, a cena seguiu pintando (${after.quadros - settled.quadros} quadros em 1,5 s)`);
  await checkGridMove(page, say, STATE);
  await checkGridFita(page, say, STATE);
  await checkGridFullScreen(page, say, STATE);
  // A perda de contexto e a volta, sem recarregar.
  const lost = await page.eval("(() => { const gl = document.getElementById('grid-tela').getContext('webgl2'); const x = gl && gl.getExtension('WEBGL_lose_context'); if (!x) return false; x.loseContext(); setTimeout(() => x.restoreContext(), 50); return true; })()");
  if (!lost) say('sem WEBGL_lose_context para a prova da perda de contexto');
  else if ((await until(page, `(() => { const s = ${STATE}; return !!s && !s.perdido && s.restaurado_ms !== null; })()`, 10000)) === null) say(`a cena não voltou da perda de contexto em 10 s: ${JSON.stringify(await page.eval(STATE))}`);
  else {
    s = await page.eval(STATE);
    if (s.restaurado_ms > 5000) say(`a volta da perda de contexto levou ${s.restaurado_ms} ms`);
    if (s.desenhos < 4 || s.desenhos > 7) say(`depois da volta, o quadro teve ${s.desenhos} chamadas de desenho`);
  }
  await checkPhoneBoard({ page, stage: 'grid-palco', near: ['grid-tick'], far: 'grid-medir', notices: [], problem: say });
  problems.push(...(await checkGridCard(contextId, ctx, url)));
  problems.push(...(await checkGridBroken(contextId, ctx, url)));
  problems.push(...(await checkGridNoGl(contextId, ctx, url)));
  // O aviso de desempenho do driver quando o teste de imagem lê o canvas (drawImage): vem da prova, não da página.
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/GPU stall due to ReadPixels/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  return problems;
}

/**
 * A fita do tempo ligada ao motor (tarefa G016), abaixo do tabuleiro:
 * - uma linha por peça, as colunas são os Ticks da janela, só uma célula no Tab, e a coluna de agora marcada;
 * - cada célula tem a letra da fase e, no rótulo, o nome da fase e a Defesa, iguais ao estado do relógio;
 * - a Besta Média declarada no Tick 1: Preparo do 1 ao 9, Golpe no 10, Recuperação no 11 e 12, livre no 13;
 *   declarar de novo com a peça ocupada é recusado com o motivo, e a fita não muda;
 * - a Rajada de 3 da arma leve: três Golpes seguidos;
 * - o foco e o ponteiro numa célula mostram a Defesa dela; as setas andam pela tabela;
 * - o botão do tempo troca para o simplificado e recomeça no Tick 1, e a fita segue igual ao relógio;
 * - o Tick com a peça no Golpe: a ordem de ir é recusada, o registro diz por quê, a peça fica e a ordem também.
 *
 * Cada célula leva também o contrapé do Tick e, na ação em curso, o da declaração (G019): a tabela e o rótulo
 * conferem com o estado do relógio.
 */
async function checkGridFita(page, say0, STATE) {
  const say = (m) => say0(`a fita: ${m}`);
  const fita = async () => (await page.eval(STATE)).fita;
  const guardText = (g) => (g < 0 ? `Defesa \u2212${-g}` : `Defesa ${g}`);
  const PREPARO = ['Preparo', 'Preparo correndo, no Arranque', 'Preparo correndo, na Corrida'];
  const PHASE = { P: 'Preparo', G: 'Golpe', R: 'Recuperação', D: 'Dívida', Q: 'Recuperação da queda', A: 'Arranque', C: 'Corrida', S: 'Salto', F: 'fora da luta', '': 'livre' };
  // o rótulo da célula: a fase, a Defesa, o contrapé do Tick e o da ação em curso (o do Tick da declaração)
  const cellLabel = (t, name, cell) => `Tick ${t}, ${name}: ${cell[2]}, ${guardText(cell[1])}`
    + (cell[3] > 0 ? `, contrapé \u2212${cell[3]}d6` : '')
    + (cell[4] > 0 ? `, a ação leva o contrapé da declaração, \u2212${cell[4]}d6` : '');
  const dom = () => page.eval(`(() => { const g = document.getElementById('grid-fita-grade'); return { linhas: g.querySelectorAll('tbody tr').length, nomes: [...g.querySelectorAll('tbody th')].map((t) => t.textContent), ticks: [...g.querySelectorAll('thead th.fita-n')].map((t) => Number(t.textContent)), agora: [...g.querySelectorAll('thead th.fita-agora-n')].map((t) => Number(t.textContent)), tab: g.querySelectorAll('td[tabindex="0"]').length, celulas: [...g.querySelectorAll('td[data-p]')].map((c) => [Number(c.dataset.p), Number(c.dataset.t), c.textContent, c.getAttribute('aria-label')]) }; })()`);
  // A tabela e o estado do relógio: célula por célula, a letra, o nome da fase e a Defesa.
  const same = async (why) => {
    const [f, d, s] = [await fita(), await dom(), await page.eval(STATE)];
    if (d.linhas !== s.pecas) say(`${why}: ${d.linhas} linhas para ${s.pecas} peças`);
    if (JSON.stringify(d.ticks) !== JSON.stringify(f.colunas.map((c) => c.tick))) say(`${why}: os Ticks da tabela ${JSON.stringify(d.ticks)} não são os do relógio`);
    if (JSON.stringify(d.agora) !== JSON.stringify([f.tick])) say(`${why}: a coluna marcada é ${JSON.stringify(d.agora)}, e o Tick é ${f.tick}`);
    if (d.tab !== 1) say(`${why}: ${d.tab} células na ordem do Tab (é 1)`);
    let bad = 0;
    for (const [p, t, letter, label] of d.celulas) {
      const cell = f.colunas.find((c) => c.tick === t)?.celulas[p];
      const want = cell ? cellLabel(t, d.nomes[p], cell) : `Tick ${t}, ${d.nomes[p]}: fora da luta`;
      const shown = cell ? cell[0] + (cell[3] > 0 ? `\u2212${cell[3]}` : '') : '';
      // a letra e o nome, exatos: cada letra tem um nome só, menos o Preparo, que na Investida diz o passo
      const names = cell && cell[0] === 'P' ? PREPARO : [PHASE[cell?.[0]]];
      if (cell && !names.includes(cell[2])) { if (bad++ < 3) say(`${why}: a letra ${cell[0]} não é a de "${cell[2]}"`); }
      if (!cell || letter !== shown || label !== want) { if (bad++ < 3) say(`${why}: a célula (${p}, ${t}) é "${letter}" "${label}", e o relógio dá ${JSON.stringify(cell)}`); }
    }
    return f;
  };
  const row = (f, p) => f.colunas.map((c) => (c.celulas[p] ? c.celulas[p][0] : '-'));
  const weapons = await page.eval("JSON.parse(document.getElementById('grid-dados').textContent).armas");
  const declare = async (piece, name, flurry = 1, aim = 0) => {
    const i = weapons.findIndex((w) => w.nome === name);
    if (i < 0) { say(`a arma ${name} não está na lista`); return null; }
    await page.eval(`(() => { const q = (id) => document.getElementById(id); q('grid-fita-peca').value = '${piece}'; q('grid-fita-acao').value = '${i}'; q('grid-fita-rajada').value = '${flurry}'; q('grid-fita-mirar').value = '${aim}'; q('grid-fita-declarar').click(); return true; })()`);
    return fita();
  };
  const toggle = async () => { await page.eval("document.getElementById('grid-fita-modo').click()"); return fita(); };
  // Recomeça em P/G/R no Tick 1 (a prova de mover já andou o relógio).
  let f = await toggle();
  if (f.modo !== 'simplificada' || f.tick !== 1) say(`o botão do tempo deu ${f.modo} no Tick ${f.tick}`);
  if ((await page.eval("document.getElementById('grid-fita-modo').getAttribute('aria-pressed')")) !== 'true') say('o botão do tempo simplificado não ficou apertado');
  f = await toggle();
  if (f.modo !== 'P/G/R' || f.tick !== 1) say(`o segundo clique no botão do tempo deu ${f.modo} no Tick ${f.tick}`);
  if ((await page.eval("document.getElementById('grid-tick-n').textContent")) !== 'Tick 1') say('ao recomeçar, a barra não voltou ao Tick 1');
  await same('ao recomeçar');
  // A Besta Média no Tick 1.
  f = await declare(0, 'Besta Média');
  const want = [...'PPPPPPPPPGRR'].concat(['', '', '', '']);
  if (f && JSON.stringify(row(f, 0)) !== JSON.stringify(want)) say(`a Besta Média no Tick 1 deu ${JSON.stringify(row(f, 0))}`);
  if (f && !/declarou Besta Média no Tick 1: Preparo 9, Golpe 1, Recuperação 2\./.test(f.aviso)) say(`o aviso da declaração é "${f.aviso}"`);
  await same('com a Besta Média');
  // Ocupada: recusada com o motivo, nada muda.
  const g = await declare(0, 'Ação de teste');
  if (g && !/não declarou Ação de teste: só quem está livre declara, e a peça está em Preparo\./.test(g.aviso)) say(`a peça ocupada declarou ou o motivo sumiu: "${g.aviso}"`);
  if (g && JSON.stringify(g.colunas) !== JSON.stringify(f.colunas)) say('a declaração recusada mudou a fita');
  if (g && (await page.eval("document.getElementById('grid-fita-aviso').textContent")) !== g.aviso) say('o aviso da recusa não está na página');
  // A Rajada de 3 da arma leve (a primeira do catálogo com teto 3 e um Golpe).
  const light = weapons.find((w, k) => k > 0 && w.linha && w.linha[1] === 1 && w.teto >= 3);
  if (!light) say('nenhuma arma leve com Rajada de 3 na lista');
  else {
    const h = await declare(1, light.nome, 3);
    const [p, , r] = light.linha;
    const w1 = Array(p).fill('P').concat(['G', 'G', 'G'], Array(r + 2).fill('R'), ['']);
    if (h && JSON.stringify(row(h, 1).slice(0, w1.length)) !== JSON.stringify(w1)) say(`a Rajada de 3 de ${light.nome} deu ${JSON.stringify(row(h, 1))}`);
    // passar do teto é recusado
    const over = await declare(2, light.nome, 4);
    if (over && !/a Rajada passa do teto da arma/.test(over.aviso)) say(`a Rajada de 4 não foi recusada pelo teto: "${over.aviso}"`);
  }
  await same('com a Rajada');
  // O foco, as setas e o ponteiro mostram a Defesa da célula.
  const shown = () => page.eval("document.getElementById('grid-fita-defesa').textContent");
  // o foco sem rolagem suave: um `focus()` simples numa célula fora da janela começa uma rolagem que o `scrollIntoView` de
  // depois não cancela (ver `focusSteady`), e o ponteiro era medido com a página ainda andando (y negativo)
  await focusSteady(page, '#grid-fita-grade td[data-p="0"][data-t="5"]');
  const label = (p, t) => page.eval(`document.querySelector('#grid-fita-grade td[data-p="${p}"][data-t="${t}"]').getAttribute('aria-label')`);
  if ((await shown()) !== (await label(0, 5))) say(`o foco na célula (0, 5) mostrou "${await shown()}"`);
  for (const [key, code, p, t] of [['ArrowRight', 39, 0, 6], ['ArrowDown', 40, 1, 6], ['ArrowLeft', 37, 1, 5]]) {
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key, code: key, windowsVirtualKeyCode: code });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code: key, windowsVirtualKeyCode: code });
    const at = await page.eval("(() => { const a = document.activeElement; return a && a.dataset.p !== undefined ? [Number(a.dataset.p), Number(a.dataset.t), a.tabIndex] : null; })()");
    if (JSON.stringify(at) !== JSON.stringify([p, t, 0])) say(`${key} levou o foco a ${JSON.stringify(at)}, e não a (${p}, ${t})`);
    if ((await shown()) !== (await label(p, t))) say(`com ${key}, a Defesa mostrada é "${await shown()}"`);
  }
  // a célula no meio da tela, medida quando a página parou: o centro só vale depois de duas leituras iguais, e rola de novo se
  // ele estiver fora da janela (`stableCenter`)
  const box = await stableCenter(page, '#grid-fita-grade td[data-p="1"][data-t="8"]');
  if (!box) say('a célula (1, 8) da fita não tem caixa para o ponteiro');
  else {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: box.x, y: box.y });
    await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
    const over = await page.eval("(() => { const e = document.elementFromPoint(" + box.x + ", " + box.y + "); const c = e && e.closest('td[data-p]'); return c ? [Number(c.dataset.p), Number(c.dataset.t)] : null; })()");
    // vale a célula que está de fato sob o ponteiro (a página pode ter deslizado uma linha)
    if (!over) say(`o ponteiro em ${JSON.stringify(box)} não ficou sobre nenhuma célula`);
    else if ((await shown()) !== (await label(...over))) say(`o ponteiro na célula (${over}) mostrou "${await shown()}"`);
  }

  const contrast = await page.eval("(() => { const c = document.querySelector('#grid-fita-grade td.fita-golpe'); if (!c) return null; const s = getComputedStyle(c); return [s.color, s.backgroundColor]; })()");
  if (!contrast) say('nenhuma célula de Golpe na tabela');
  // O simplificado: a Recuperação da Rajada cobra −2, e não −6.
  f = await toggle();
  if (light) {
    const h = await declare(1, light.nome, 3);
    if (h && h.modo !== 'simplificada') say(`o botão do tempo deu ${h.modo}`);
    if (!h?.colunas.some((c) => c.celulas[1]?.[0] === 'R')) say('no tempo simplificado, a Rajada não mostra a Recuperação');
    await same('no tempo simplificado');
  }
  f = await toggle();
  // O Golpe recusa o movimento: a escolhida declara a ação de teste (Preparo 3, Golpe 1), o relógio anda até o
  // Golpe, e a ordem de ir não anda.
  const canvas = await page.eval("(() => { const c = document.getElementById('grid-tela'); c.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = c.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()");
  const frame = () => page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const point = async (expr) => {
    const at = JSON.parse(await page.eval(expr));
    if (!at || at[0] < 4 || at[1] < 4 || at[0] > canvas.w - 4 || at[1] > canvas.h - 4) return null;
    return { x: canvas.x + at[0], y: canvas.y + at[1] };
  };
  const hover = async (at) => { await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y }); await frame(); return page.eval(STATE); };
  const click = async (at) => {
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 });
    await frame();
  };
  let s = await page.eval(STATE);
  // a peça escolhida no tabuleiro (a prova de mover pode tê-la solto): o clique no cartão escolhe de novo, e a
  // lista da fita vai junto
  for (let k = 0; k < s.pecas_cm.length && s.selecionada === null; k++) {
    const at = await point(`centelhaGrid.peca(${k})`);
    if (!at || (await hover(at)).sob_o_ponteiro !== k) continue;
    await click(at);
    s = await page.eval(STATE);
  }
  const sel = s.selecionada;
  if (sel === null) { say('sem peça escolhida para a prova do Golpe'); return; }
  if ((await page.eval("document.getElementById('grid-fita-peca').value")) !== String(sel)) say('a peça escolhida no tabuleiro não virou a peça da lista da fita');
  await declare(sel, 'Ação de teste');
  const tick = async () => {
    await page.eval("document.getElementById('grid-tick').click()");
    if ((await until(page, `(() => { const s = ${STATE}; return !!s && !s.andando; })()`, 8000)) === null) say('o Tick não terminou em 8 s');
    return page.eval(STATE);
  };
  for (let k = 0; k < 3; k++) s = await tick();
  if (s.fita.tick !== 4 || s.tick !== 4 || row(s.fita, sel)[s.fita.colunas.findIndex((c) => c.tick === 4)] !== 'G') say(`depois de três Ticks a escolhida não está no Golpe do Tick 4: ${JSON.stringify(row(s.fita, sel))}`);
  if ((await page.eval("document.getElementById('grid-tick-n').textContent")) !== `Tick ${s.tick}`) say('a barra e o relógio não andaram juntos');
  const [sx, sy] = s.pecas_cm[sel];
  let ordered = false;
  for (const [dx, dy] of [[0, 300], [300, 0], [0, -300], [-300, 0], [200, 200], [-200, -200], [0, 150], [150, 0]]) {
    const pt = await point(`centelhaGrid.tela(${sx + dx}, ${sy + dy})`);
    if (!pt) continue;
    if ((await hover(pt)).rota?.resultado !== 'ok') continue;
    await click(pt);
    ordered = (await page.eval(STATE)).planos.some((p) => p.peca === sel);
    if (ordered) break;
  }
  if (!ordered) { say('nenhum ponto perto da escolhida deu ordem para a prova do Golpe'); return; }
  const before = await page.eval(STATE);
  const after = await tick();
  const log = await page.eval("document.getElementById('grid-registro').textContent");
  const name = (await dom()).nomes[sel];
  if (!log.includes(`${name} não andou: no Tick do Golpe não se anda.`)) say(`no Golpe, o registro diz "${log}"`);
  if (JSON.stringify(after.pecas_cm[sel]) !== JSON.stringify(before.pecas_cm[sel])) say('no Golpe, a peça andou');
  if (!after.planos.some((p) => p.peca === sel)) say('no Golpe, a ordem recusada sumiu');
  // Na Recuperação também não anda; livre, anda.
  const rec = await tick();
  if (!(await page.eval("document.getElementById('grid-registro').textContent")).includes(`${name} não andou: na Recuperação`)) say('na Recuperação, o registro não diz por que a peça não andou');
  if (JSON.stringify(rec.pecas_cm[sel]) !== JSON.stringify(before.pecas_cm[sel])) say('na Recuperação, a peça andou');
  await tick();
  const free = await tick();
  if (JSON.stringify(free.pecas_cm[sel]) === JSON.stringify(before.pecas_cm[sel])) say(`livre no Tick ${free.tick - 1}, a peça não andou a ordem guardada`);
  await same('depois dos Ticks');
  await checkGridFitaEvents(page, say, STATE, { fita, same, row, declare, toggle, tick, weapons, dom });
  await checkGridFitaEntry(page, say, STATE, { fita, same, declare, toggle, tick, dom });
}

/**
 * A entrada na luta pela Iniciativa na fita (tarefa G019), num relógio recomeçado no Tick 1, em P/G/R:
 * - os atributos da peça começam pelos da criatura do bestiário (a `chave` do bloco de dados);
 * - o exemplo do livro: 13, 12, 10, 9 e 5 entram nos Ticks 1, 2, 2, 2 e 3, com 0, 1, 1, 1 e 2 dados de contrapé,
 *   e antes da entrada a célula é F, fora da luta;
 * - antes da entrada, declarar é recusado com o texto do motor;
 * - a ordem de declaração do Tick 1 começa por quem está entrando;
 * - quem entra no Tick 3 com −2d6 e declara ali leva −2d6 para a ação, até o Golpe;
 * - o botão do tempo mantém a entrada; sem Iniciativa digitada, todas as peças voltam à luta.
 */
async function checkGridFitaEntry(page, say0, STATE, { fita, same, declare, toggle, tick, dom }) {
  const say = (m) => say0(`a entrada: ${m}`);
  const FIELDS = ['grid-fita-iniciativa', 'grid-fita-raciocinio', 'grid-fita-prontidao', 'grid-fita-destreza', 'grid-fita-d6'];
  const choose = (piece) => page.eval(`(() => { const s = document.getElementById('grid-fita-peca'); s.value = '${piece}'; s.dispatchEvent(new Event('change')); return ${JSON.stringify(FIELDS)}.map((id) => document.getElementById(id).value); })()`);
  const initiative = async (piece, value) => {
    await choose(piece);
    await page.eval(`(() => { const i = document.getElementById('grid-fita-iniciativa'); i.value = '${value}'; i.dispatchEvent(new Event('input')); return true; })()`);
  };
  const enter = async () => { await page.eval("document.getElementById('grid-fita-entrar').click()"); return fita(); };
  const at = (g, p, t) => g.colunas.find((c) => c.tick === t)?.celulas[p];
  let f = await toggle();
  f = await toggle();
  if (f.modo !== 'P/G/R' || f.tick !== 1) { say(`o relógio não recomeçou em P/G/R no Tick 1 (${f.modo}, ${f.tick})`); return; }
  // os atributos vêm da criatura do bestiário
  const names = (await dom()).nomes;
  const arts = await page.eval("JSON.parse(document.getElementById('grid-dados').textContent).artes");
  if (arts.filter((a) => Array.isArray(a.chave)).length < arts.length / 2) say('menos da metade das ilustrações tem a chave da criatura');
  const art = arts.find((a) => a.nome === names[0] && a.chave);
  const fields = await choose(0);
  if (art && JSON.stringify(fields.slice(1, 4).map(Number)) !== JSON.stringify(art.chave)) say(`os campos da peça 0 são ${JSON.stringify(fields)}, e a criatura dá ${JSON.stringify(art.chave)}`);
  if (fields[0] !== '') say(`a Iniciativa da peça 0 começa com "${fields[0]}" (é vazia)`);
  // o exemplo do livro
  const rolls = [13, 12, 10, 9, 5];
  for (const [p, i] of rolls.entries()) await initiative(p, i);
  f = await enter();
  if (!f.aviso.startsWith('O relógio recomeçou no Tick 1, com a entrada pelo Tick base 1: ') || !f.aviso.includes(`${names[4]} entra no Tick 3, com \u22122d6 de contrapé`)) say(`o aviso da entrada é "${f.aviso}"`);
  const ticks = [1, 2, 2, 2, 3];
  const dice = [0, 1, 1, 1, 2];
  for (let p = 0; p < 5; p++) {
    for (let t = 1; t < ticks[p]; t++) if (at(f, p, t)?.[0] !== 'F') say(`a peça ${p} no Tick ${t} é ${JSON.stringify(at(f, p, t))} (é F, fora da luta)`);
    const c = at(f, p, ticks[p]);
    if (c?.[0] !== '' || c?.[3] !== dice[p]) say(`a peça ${p} no Tick ${ticks[p]} da entrada é ${JSON.stringify(c)} (livre, com ${dice[p]} dados)`);
  }
  // quem entra no Tick 3 com −2d6: 2, 1 e 0 nos Ticks 3, 4 e 5
  const fall = [3, 4, 5].map((t) => at(f, 4, t)?.[3]);
  if (JSON.stringify(fall) !== '[2,1,0]') say(`o contrapé da peça 4 nos Ticks 3, 4 e 5 é ${JSON.stringify(fall)}`);
  if ((await page.eval("document.getElementById('grid-fita-grade').querySelectorAll('td.fita-entrada').length")) !== 5) say('a tabela não tem as 5 células de fora da luta');
  await same('com a entrada');
  // antes da entrada, o motor recusa
  const g = await declare(4, 'Ação de teste');
  if (!g?.aviso.endsWith('não declarou Ação de teste: a peça ainda não entrou na luta.')) say(`declarar antes da entrada: "${g?.aviso}"`);
  // a ordem do Tick 1: o bloco de entrada (só a peça 0) antes de quem já está na luta
  const order = await page.eval("document.getElementById('grid-fita-ordem').parentElement.textContent");
  if (!order.startsWith(`Ordem de declaração no Tick 1: ${names[0]}, `) || !order.endsWith('. A resolução é na ordem inversa e só decide o que se narra primeiro; o motor não recusa quem declara fora da ordem.')) say(`a ordem de declaração é "${order}"`);
  // no Tick 3, a peça 4 entra e declara com −2d6, que vale até o Golpe
  await tick();
  await tick();
  f = await fita();
  if (f.tick !== 3) { say(`depois de dois Ticks o relógio está no ${f.tick}`); return; }
  f = await declare(4, 'Ação de teste');
  if (!f?.aviso.includes('no Tick 3: Preparo 3, Golpe 1, Recuperação 2, com \u22122d6 de contrapé (o do Tick 3, o da declaração).')) say(`o aviso da declaração com contrapé é "${f?.aviso}"`);
  const blow = f && at(f, 4, 6);
  if (!blow || blow[0] !== 'G' || blow[3] !== 0 || blow[4] !== 2) say(`o Golpe da peça 4 no Tick 6 é ${JSON.stringify(blow)} (G, sem contrapé no Tick, −2d6 da declaração)`);
  await same('com a declaração no Tick 3');
  // o botão do tempo mantém a entrada
  f = await toggle();
  if (f.modo !== 'simplificada' || at(f, 4, 1)?.[0] !== 'F') say(`no tempo simplificado, a entrada sumiu: ${JSON.stringify(at(f, 4, 1))}`);
  await same('com a entrada no tempo simplificado');
  f = await toggle();
  // sem Iniciativa, todas na luta
  for (let p = 0; p < 5; p++) await initiative(p, '');
  f = await enter();
  if (!f.aviso.startsWith('Nenhuma Iniciativa digitada') || [0, 1, 2, 3, 4].some((p) => at(f, p, 1)?.[0] !== '')) say(`sem Iniciativa, o relógio não voltou com todas na luta: "${f.aviso}"`);
}

/**
 * Os eventos da mesa na fita (tarefa G017), num relógio recomeçado no Tick 1, em P/G/R:
 * - a Investida com arma a distância é recusada com o motivo, e a corpo a corpo entra;
 * - o espelho de 2 Ticks no Preparo empurra o Golpe; desistir no Tick 5 deixa a peça livre;
 * - a ação fora de hora (mover 2,5 m) na Recuperação vira 3 Ticks de Dívida depois dela, e a segunda é recusada;
 * - a queda com 3 Ticks de Recuperação; o sem alvo fora do Golpe é recusado;
 * - Delete e Escape com o foco na fita não mexem na peça escolhida nem nas ordens.
 */
async function checkGridFitaEvents(page, say, STATE, { fita, same, row, declare, toggle, tick, weapons, dom }) {
  await toggle();
  let f = await toggle();
  if (f.modo !== 'P/G/R' || f.tick !== 1) { say(`os eventos: o relógio não recomeçou em P/G/R no Tick 1 (${f.modo}, ${f.tick})`); return; }
  const EVENTS = ['mover', 'desvio', 'outra', 'espelho', 'limiar', 'desistir', 'sem alvo', 'queda'];
  const event = async (piece, kind, amount = 0) => {
    await page.eval(`(() => { const q = (id) => document.getElementById(id); q('grid-fita-peca').value = '${piece}'; q('grid-fita-evento').selectedIndex = ${EVENTS.indexOf(kind)}; q('grid-fita-quanto').value = '${amount}'; q('grid-fita-aplicar').click(); return true; })()`);
    return fita();
  };
  const at = (g, p, t) => g.colunas.find((c) => c.tick === t)?.celulas[p]?.[0];
  const from = (g, p, t0, n) => Array.from({ length: n }, (_, k) => at(g, p, t0 + k) ?? '-');
  // a Investida: a arma a distância é recusada, a corpo a corpo entra
  const ranged = weapons.find((w) => w.distancia && w.linha);
  const charge = (on) => page.eval(`document.getElementById('grid-fita-investida').checked = ${on}`);
  if (!ranged) say('os eventos: nenhuma arma a distância na lista');
  else {
    await charge(true);
    const r = await declare(3, ranged.nome);
    if (!r.aviso.includes('a Investida é só corpo a corpo')) say(`a Investida de ${ranged.nome} não foi recusada pelo motivo: "${r.aviso}"`);
    if (at(r, 3, 1) !== '') say('a Investida recusada mudou a fita');
    const ok = await declare(3, 'Ação de teste');
    if (at(ok, 3, 1) !== 'P') say(`a Investida corpo a corpo não entrou: "${ok.aviso}"`);
    await charge(false);
  }
  // o espelho no Preparo
  await declare(0, 'Ação de teste');
  await declare(2, 'Ação de teste');
  f = await event(2, 'espelho', 2);
  if (!f.aviso.includes('aceitou o espelho no Tick 1')) say(`o espelho: "${f.aviso}"`);
  if (JSON.stringify(from(f, 2, 1, 9)) !== JSON.stringify([...'PPPPPGRR', ''])) say(`o espelho de 2 no Preparo deu ${JSON.stringify(from(f, 2, 1, 9))}`);
  for (let k = 0; k < 4; k++) await tick();
  f = await fita();
  if (f.tick !== 5) { say(`os eventos: depois de 4 Ticks o relógio está no ${f.tick}`); return; }
  // desistir no Preparo empurrado: livre já no Tick 5
  f = await event(2, 'desistir');
  if (at(f, 2, 5) !== '') say(`a desistência no Tick 5 deixou ${at(f, 2, 5)}: "${f.aviso}"`);
  // a ação fora de hora na Recuperação vira Dívida
  f = await event(0, 'mover', 2.5);
  if (JSON.stringify(from(f, 0, 3, 8)) !== JSON.stringify([...'PGRRDDD', ''])) say(`mover 2,5 m na Recuperação deu ${JSON.stringify(from(f, 0, 3, 8))}: "${f.aviso}"`);
  const second = await event(0, 'outra', 1);
  if (!second.aviso.includes('recusou a ação fora de hora (outra): é uma ação fora de hora por ação')) say(`a segunda ação fora de hora: "${second.aviso}"`);
  if (JSON.stringify(second.colunas) !== JSON.stringify(f.colunas)) say('a ação fora de hora recusada mudou a fita');
  // o sem alvo fora do Golpe é recusado
  const nt = await event(0, 'sem alvo');
  if (!/recusou o sem alvo: .+\./.test(nt.aviso)) say(`o sem alvo na Recuperação: "${nt.aviso}"`);
  // a queda
  await declare(1, 'Ação de teste');
  f = await event(1, 'queda', 3);
  if (JSON.stringify(from(f, 1, 5, 4)) !== JSON.stringify(['Q', 'Q', 'Q', ''])) say(`a queda de 3 Ticks deu ${JSON.stringify(from(f, 1, 5, 4))}: "${f.aviso}"`);
  const q = f.colunas.find((c) => c.tick === 5)?.celulas[1];
  if (q && q[1] !== 0) say(`na Recuperação da queda a Defesa é ${q[1]} (é 0)`);
  const classes = await page.eval("(() => { const g = document.getElementById('grid-fita-grade'); return [g.querySelectorAll('td.fita-divida').length, g.querySelectorAll('td.fita-queda').length]; })()");
  if (classes[0] < 3 || classes[1] < 3) say(`a tabela tem ${classes[0]} células de Dívida e ${classes[1]} de queda`);
  await same('com os eventos');
  // a Corrida e o Salto (as duas últimas opções da lista de ações): Arranque, Corrida emendada e Salto
  const move = async (piece, value) => {
    await page.eval(`(() => { const q = (id) => document.getElementById(id); q('grid-fita-peca').value = '${piece}'; q('grid-fita-acao').value = '${value}'; q('grid-fita-declarar').click(); return true; })()`);
    return fita();
  };
  f = await move(4, 'corrida');
  if (JSON.stringify(from(f, 4, 5, 4)) !== JSON.stringify(['A', 'A', 'A', ''])) say(`a Corrida no Tick 5 deu ${JSON.stringify(from(f, 4, 5, 4))}: "${f.aviso}"`);
  f = await move(5, 'salto');
  if (JSON.stringify(from(f, 5, 5, 4)) !== JSON.stringify(['S', 'S', 'S', ''])) say(`o Salto no Tick 5 deu ${JSON.stringify(from(f, 5, 5, 4))}: "${f.aviso}"`);
  const stop = await event(5, 'desistir');
  if (!/recusou a desistência: .+\./.test(stop.aviso)) say(`desistir do Salto: "${stop.aviso}"`);
  await same('com a Corrida e o Salto');
  // Delete e Escape com o foco na fita: a peça escolhida e as ordens ficam
  const s0 = await page.eval(STATE);
  // sem rolagem suave, que seguiria pelas conferências de depois (ver `focusSteady`)
  await focusSteady(page, '#grid-fita-grade td[tabindex="0"]');
  for (const [key, code] of [['Delete', 46], ['Backspace', 8], ['Escape', 27]]) {
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key, code: key, windowsVirtualKeyCode: code });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code: key, windowsVirtualKeyCode: code });
  }
  const s1 = await page.eval(STATE);
  if (s1.selecionada !== s0.selecionada) say(`com o foco na fita, uma tecla soltou a peça escolhida (${s0.selecionada} virou ${s1.selecionada})`);
  if (JSON.stringify(s1.planos) !== JSON.stringify(s0.planos)) say('com o foco na fita, uma tecla mexeu nas ordens');
  // o sistema de tempo refaz a fita, e o segundo aperto o devolve
  const mode = () => page.eval("document.getElementById('grid-fita-modo').click()");
  await checkFitaStays({ page, box: 'grid-fita-grade', redraw: mode, back: mode, arrows: true, problem: say });
}

/**
 * Mover no Grid (tarefa G003, fatia 2): com a peça escolhida, o ponteiro num ponto do chão perto dela mostra o
 * caminho com a régua do motor, e o clique leva a peça exatamente ao ponto que o motor aceitou; perto de outra
 * peça, o motor recusa ("sem lugar"), a régua fica vermelha e o clique não vira ordem; sobre outra peça, o lado do
 * ataque é o que a conta inteira do CB1 dá (a mesma do `attack_side`, aqui em JS, só para conferir a ligação).
 * Depois de andar, a cena para de pintar.
 */
async function checkGridMove(page, say, STATE) {
  const canvas = await page.eval("(() => { const r = document.getElementById('grid-tela').getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()");
  const frame = () => page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const point = async (expr) => {
    const at = JSON.parse(await page.eval(expr));
    if (!at || at[0] < 4 || at[1] < 4 || at[0] > canvas.w - 4 || at[1] > canvas.h - 4) return null;
    return { x: canvas.x + at[0], y: canvas.y + at[1] };
  };
  const hover = async (at) => { await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y }); await frame(); return page.eval(STATE); };
  const click = async (at) => {
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 });
    await frame();
  };
  const ruler = () => page.eval("(() => { const e = document.getElementById('grid-regua'); return e && !e.hidden ? { nome: e.dataset.nome, ok: e.dataset.ok } : null; })()");
  let s = await page.eval(STATE);
  // A visão do motor (G007): ao abrir, todos os pares uma vez; cada lado vê as próprias peças; a névoa tem o que
  // se vê agora e o nunca visto (a névoa olha até 12 m de cada peça do jogador).
  {
    const n = s.pecas_cm.length;
    if (s.visao.vezes === 0 && s.visao.pares !== n * (n - 1) / 2) say(`ao abrir, a visão fez ${s.visao.pares} pares, e são ${n * (n - 1) / 2}`);
    for (let k = 0; k < n; k++) if (s.vistas[s.corpos[k][0]][k] !== 1) say(`o lado ${s.corpos[k][0]} não vê a própria peça ${k}`);
    if (!(s.visao.nevoa[2] > 0 && s.visao.nevoa[0] > 0)) say(`a névoa não tem o visível e o nunca visto: ${JSON.stringify(s.visao.nevoa)}`);
  }
  if (s.selecionada === null) {
    // A prova geral da página pode ter apertado Esc (que solta a peça): o clique no cartão escolhe de novo.
    for (let k = 0; k < s.pecas_cm.length && s.selecionada === null; k++) {
      const at = await point(`centelhaGrid.peca(${k})`);
      if (!at) continue;
      if ((await hover(at)).sob_o_ponteiro !== k) continue;
      await click(at);
      s = await page.eval(STATE);
      if (s.selecionada !== k) say(`o clique no cartão da peça ${k} não a escolheu (${s.selecionada})`);
    }
  }
  const sel = s.selecionada;
  if (sel === null) { say('não deu para escolher uma peça pelo clique no cartão'); return; }
  const [sx, sy] = s.pecas_cm[sel];
  // A sala de teste (G008): o mapa do motor, e não a cena de carga; o muro que tapa corta a área (CB7, a peça
  // que a explosão alcança atrás do muro fica fora); o Leque nasce na frente de quem lança (R70).
  if (s.cena !== 'sala' || s.pecas !== 16 || JSON.stringify(s.mapa_cm) !== '[2000,1500]' || JSON.stringify(s.muros) !== '[12,10]') {
    say(`a página não abriu na sala de teste: ${JSON.stringify({ cena: s.cena, pecas: s.pecas, mapa_cm: s.mapa_cm, muros: s.muros })}`);
  } else {
    await page.eval("document.getElementById('grid-area-explosao').click()");
    const at = await point('centelhaGrid.tela(620, 800)');
    const st = at ? await hover(at) : null;
    if (!st?.area || st.area.desenho !== 1 || Math.hypot(st.area.origem[0] - 620, st.area.origem[1] - 800) > 10) say(`a explosão em (620, 800) não ficou lá: ${JSON.stringify(st?.area)}`);
    else {
      // quem a explosão alcança sem muro (o círculo de 3 m encosta na base de 50 cm) e não entrou: o muro tapou
      const [ox, oy] = st.area.origem;
      const reach = st.pecas_cm.map((c, k) => (Math.hypot(c[0] - ox, c[1] - oy) < 300 + 50 ? k : -1)).filter((k) => k >= 0);
      const cut = reach.filter((k) => !st.area.pega.some(([i]) => i === k));
      if (!cut.includes(1)) say(`a explosão ao lado do muro pegou a peça 1, atrás dele (a área não olha muro): ${JSON.stringify(st.area)}`);
      if (!st.area.pega.some(([i]) => i === 0)) say(`a explosão ao lado da peça 0 não a pegou: ${JSON.stringify(st.area)}`);
      if (!/à vista/.test(st.area.texto)) say(`a régua da área não diz o milésimo à vista: ${st.area.texto}`);
    }
    await page.eval("document.getElementById('grid-area-explosao').click()");
    await page.eval("document.getElementById('grid-area-leque').click()");
    const ahead = await point(`centelhaGrid.tela(${sx + 300}, ${sy})`);
    const sf = ahead ? await hover(ahead) : null;
    if (!sf?.area?.origem) say(`o leque não foi desenhado: ${JSON.stringify(sf?.area)}`);
    else {
      const d = Math.hypot(sf.area.origem[0] - sx, sf.area.origem[1] - sy);
      if (d < 50 || d > 52) say(`o leque nasce a ${d.toFixed(1)} cm do centro de quem lança, e não na frente da base (50 cm): ${JSON.stringify(sf.area.origem)}`);
      if (!/da frente de quem lança/.test(sf.area.texto)) say(`a régua do leque não diz que ele começa na frente de quem lança: ${sf.area.texto}`);
    }
    await page.eval("document.getElementById('grid-area-leque').click()");
    if ((await page.eval(STATE)).area !== null) say('o segundo clique no botão da área não a desligou');
    // CB8: a peça 9 (do mestre, no canto noroeste) fica escondida de todo o jogador; ao lado dela, a régua de
    // quem é do jogador nunca diz que ela barra. O contador acusa se nenhum ponto ao lado dela foi exercido.
    if (s.corpos[sel][0] !== 0 || s.vistas[0][9] !== 0) say(`a peça 9 devia estar escondida do jogador (escolhida ${sel}, do lado ${s.corpos[sel][0]}; vistas ${JSON.stringify(s.vistas[0])})`);
    const names9 = await page.eval("JSON.parse(document.getElementById('grid-dados').textContent).artes.map((a) => a.nome)");
    const name9 = names9[9 % names9.length];
    let tried9 = 0;
    for (const [dx, dy] of [[-60, 0], [0, -60], [-60, -40], [60, -60], [-70, 30]]) {
      const at9 = await point(`centelhaGrid.tela(${s.pecas_cm[9][0] + dx}, ${s.pecas_cm[9][1] + dy})`);
      if (!at9) continue;
      const st9 = await hover(at9);
      if (st9.sob_o_ponteiro !== null || !st9.rota) continue;
      tried9++;
      const r9 = await ruler();
      if (r9 && r9.nome === `não cabe aí: ${name9}`) say(`ao lado da peça 9, escondida do jogador, a régua diz que ela barra: ${r9.nome}`);
      if (st9.rota.resultado === 'sem_lugar') say(`ao lado da peça 9, escondida, o motor da régua recusou o lugar: ${JSON.stringify(st9.rota)}`);
    }
    if (tried9 === 0) say('nenhum ponto ao lado da peça 9 deu caminho na régua (a prova da CB8 não rodou)');
    await checkGridHeight(s, sel, { point, hover, click, ruler, say, STATE, page });
    s = await page.eval(STATE);
  }
  const near = [[0, 300], [300, 0], [0, -300], [-300, 0], [200, 200], [-200, 200], [200, -200], [-200, -200], [0, 150], [150, 0], [0, -150], [-150, 0]];
  const tick = async () => {
    const before = await page.eval(STATE);
    await page.eval("document.getElementById('grid-tick').click()");
    if ((await until(page, `(() => { const s = ${STATE}; return !!s && !s.andando; })()`, 8000)) === null) say('as peças não terminaram de andar o Tick em 8 s');
    const after = await page.eval(STATE);
    if (after.tick !== before.tick + 1) say(`o botão Tick foi do Tick ${before.tick} ao ${after.tick}`);
    const text = await page.eval("document.getElementById('grid-tick-n').textContent");
    if (text !== `Tick ${after.tick}`) say(`o número do Tick na barra é "${text}", e o estado diz ${after.tick}`);
    return after;
  };
  let moved = null;
  // Uma ordem de ir que cabe no passo: o clique só guarda a ordem; o Tick a manda ao motor, e a peça para no
  // ponto que o motor aceitou.
  for (const [dx, dy] of near) {
    const at = await point(`centelhaGrid.tela(${sx + dx}, ${sy + dy})`);
    if (!at) continue;
    const st = await hover(at);
    if (st.rota?.resultado !== 'ok') continue;
    const r = await ruler();
    if (!r || r.nome !== st.rota.regua || r.ok !== '1') say(`a régua não mostra o caminho aceito: ${JSON.stringify(r)} contra ${JSON.stringify(st.rota)}`);
    if (st.desenhos > 7 || st.chamadas >= 50) say(`com o caminho, o quadro teve ${st.desenhos} desenhos e ${st.chamadas} chamadas WebGL`);
    await click(at);
    const kept = await page.eval(STATE);
    if (kept.ordens !== s.ordens + 1) say(`o clique deu ${kept.ordens - s.ordens} ordens, e não 1`);
    const plan = kept.planos.find((p) => p.peca === sel);
    if (!plan || plan.tipo !== 'ir' || JSON.stringify(plan.pontos.at(-1)) !== JSON.stringify(st.rota.ate)) say(`a ordem guardada não é a do caminho aceito: ${JSON.stringify(plan)} contra ${JSON.stringify(st.rota.ate)}`);
    if (kept.andando || JSON.stringify(kept.pecas_cm) !== JSON.stringify(st.pecas_cm)) say('o clique no chão moveu a peça antes do Tick');
    const done = await tick();
    // só a peça que andou refaz os pares dela: n - 1 (CONTRACTS, `sight`), e a névoa é refeita uma vez
    const nn = done.pecas_cm.length;
    if (done.visao.vezes !== st.visao.vezes + 1) say(`depois do Tick a visão rodou ${done.visao.vezes - st.visao.vezes} vezes`);
    if (done.visao.pares > nn - 1) say(`depois do Tick de uma peça, a visão refez ${done.visao.pares} pares (o máximo é ${nn - 1})`);
    if (JSON.stringify(done.pecas_cm[sel]) !== JSON.stringify(st.rota.ate)) say(`a peça parou em ${JSON.stringify(done.pecas_cm[sel])}, e o motor aceitou ${JSON.stringify(st.rota.ate)}`);
    if (done.planos.some((p) => p.peca === sel)) say(`a ordem não acabou com a peça no ponto: ${JSON.stringify(done.planos)}`);
    moved = done;
    break;
  }
  if (!moved) { say(`nenhum ponto perto da peça escolhida deu um caminho aceito pelo motor: ${JSON.stringify(await page.eval(STATE))}`); return; }
  await new Promise((ok) => setTimeout(ok, 600));
  const a = await page.eval(STATE);
  await new Promise((ok) => setTimeout(ok, 1500));
  const b = await page.eval(STATE);
  if (b.quadros !== a.quadros) say(`depois de andar, a cena seguiu pintando (${b.quadros - a.quadros} quadros em 1,5 s)`);
  // Sem lugar: ao lado de outra peça, a menos que a soma das bases. Só as de pé que o lado de quem anda vê (do
  // mesmo lado, ou vista por alguma peça do lado, pelo `sees` do motor, em `vistas`): caída não barra (CB5), e a
  // régua não revela quem o jogador não vê (CB8).
  s = b;
  const names = await page.eval("JSON.parse(document.getElementById('grid-dados').textContent).artes.map((a) => a.nome)");
  const nameOf = (k) => names[k % names.length];
  const seen = (k) => s.vistas[s.corpos[sel][0]][k] === 1;
  const blocks = (k) => s.corpos[k][1] === 1 && seen(k);
  for (let k = 0; k < s.pecas_cm.length; k++) {
    if (k === sel || blocks(k)) continue;
    // peça caída ou escondida: a régua nunca diz que ela barra
    for (const [dx, dy] of [[0, 40], [40, 0], [0, -40], [-40, 0]]) {
      const at = await point(`centelhaGrid.tela(${s.pecas_cm[k][0] + dx}, ${s.pecas_cm[k][1] + dy})`);
      if (!at) continue;
      const st = await hover(at);
      if (st.sob_o_ponteiro !== null) continue;
      const r = await ruler();
      const why = s.corpos[k][1] === 0 ? 'caída' : 'que o jogador não vê';
      if (r && r.nome === `não cabe aí: ${nameOf(k)}` && names.filter((n) => n === nameOf(k)).length === 1) say(`a régua diz que a peça ${k}, ${why}, barra: ${r.nome}`);
    }
  }
  let refused = false;
  for (let k = 0; k < s.pecas_cm.length && !refused; k++) {
    if (k === sel || !blocks(k)) continue;
    for (const [dx, dy] of [[0, 40], [40, 0], [0, -40], [-40, 0]]) {
      const at = await point(`centelhaGrid.tela(${s.pecas_cm[k][0] + dx}, ${s.pecas_cm[k][1] + dy})`);
      if (!at) continue;
      const st = await hover(at);
      if (st.rota?.resultado !== 'sem_lugar') continue;
      const r = await ruler();
      if (!r || r.ok !== '0' || !/^não cabe aí/.test(r.nome)) say(`sem lugar, a régua devia ficar vermelha com "não cabe aí": ${JSON.stringify(r)}`);
      await click(at);
      const after = await page.eval(STATE);
      if (after.ordens !== s.ordens || after.andando || JSON.stringify(after.pecas_cm) !== JSON.stringify(s.pecas_cm)) say(`o clique num lugar recusado virou ordem: ${JSON.stringify({ ordens: after.ordens, andando: after.andando })}`);
      refused = true;
      break;
    }
  }
  if (!refused) say('nenhum ponto ao lado de outra peça deu "sem lugar" do motor');
  // O lado do ataque sobre outra peça.
  let sides = 0;
  for (let k = 0; k < s.pecas_cm.length && sides < 3; k++) {
    if (k === sel) continue;
    const at = await point(`centelhaGrid.peca(${k})`);
    if (!at) continue;
    const st = await hover(at);
    if (st.sob_o_ponteiro !== k) continue;
    const [tx, ty] = st.pecas_cm[k];
    const [fx, fy] = st.pecas_dir[k];
    const [ax, ay] = st.pecas_cm[sel];
    const d = fx * (ax - tx) + fy * (ay - ty);
    const c = Math.abs(fx * (ay - ty) - fy * (ax - tx));
    const want = d >= c ? 'ataque pela frente' : -d > c ? 'ataque pelas costas' : 'ataque pelo flanco';
    if (st.lado !== want) say(`sobre a peça ${k}, o lado do ataque é "${st.lado}", e a conta do CB1 dá "${want}"`);
    const r = await ruler();
    const shown = `${st.terreno_alto ? `${want} · terreno alto` : want}${gridAimText(st.alvo)}`;
    if (!r || r.nome !== shown) say(`sobre a peça ${k}, a régua mostra ${JSON.stringify(r)}, e não "${shown}"`);
    sides++;
  }
  if (sides === 0) say('não deu para pôr o ponteiro sobre outra peça');
  // Ir de encontro (CB5, caso 2): a ordem guardada pelo clique em outra peça, e o Tick para quem vai no alcance
  // dele, sem entrar nele (o motor decide; a tela só não pode passar do alcance).
  s = await page.eval(STATE);
  const reach = s.corpos[sel][3];
  for (let k = 0; k < s.pecas_cm.length; k++) {
    if (k === sel) continue;
    const gap = Math.hypot(s.pecas_cm[k][0] - s.pecas_cm[sel][0], s.pecas_cm[k][1] - s.pecas_cm[sel][1]) - 100;
    if (gap <= reach + 20 || gap > 600) continue;
    const at = await point(`centelhaGrid.peca(${k})`);
    if (!at || (await hover(at)).sob_o_ponteiro !== k) continue;
    await page.eval("document.getElementById('grid-ordem-encontro').click()");
    await click(at);
    await page.eval("document.getElementById('grid-ordem-ir').click()");
    const kept = await page.eval(STATE);
    if (kept.selecionada !== sel) say(`no modo de encontro, o clique em outra peça trocou a escolha (${kept.selecionada})`);
    const plan = kept.planos.find((p) => p.peca === sel);
    if (!plan || plan.tipo !== 'encontro' || plan.alvo !== k) say(`o clique em outra peça no modo de encontro não guardou a ordem: ${JSON.stringify(kept.planos)}`);
    const done = await tick();
    const after = Math.hypot(done.pecas_cm[k][0] - done.pecas_cm[sel][0], done.pecas_cm[k][1] - done.pecas_cm[sel][1]) - 100;
    if (after < reach - 2) say(`quem foi de encontro parou a ${after.toFixed(0)} cm de borda a borda, dentro do alcance de ${reach} cm`);
    if (after >= gap) say(`quem foi de encontro não se aproximou (${gap.toFixed(0)} para ${after.toFixed(0)} cm)`);
    break;
  }
  // As áreas (CB7): a faixa de cada peça pega é a do milésimo do motor, e a régua mostra a lista.
  s = await page.eval(STATE);
  await page.eval("document.getElementById('grid-area-explosao').click()");
  let areas = 0;
  for (let k = 0; k < s.pecas_cm.length && areas < 2; k++) {
    const at = await point(`centelhaGrid.tela(${s.pecas_cm[k][0] + 120}, ${s.pecas_cm[k][1]})`);
    if (!at) continue;
    const st = await hover(at);
    if (!st.area || st.sob_o_ponteiro !== null || st.area.desenho !== 1) continue;
    // o ponteiro atrás de um muro alto acerta o muro, e o chão apontado fica longe: outra peça
    if (Math.hypot(st.area.origem[0] - s.pecas_cm[k][0] - 120, st.area.origem[1] - s.pecas_cm[k][1]) > 20) continue;
    const want = (m) => (m === 0 ? 0 : m <= 100 ? 1 : m <= 500 ? 2 : 3);
    for (const [i, m, band] of st.area.pega) {
      if (band !== want(m)) say(`a peça ${i} está na faixa ${band} com ${m}‰ dentro (a do CB7 é ${want(m)})`);
    }
    // um muro que tapa entre o centro e a peça a deixa fora (CB7): vale a próxima peça
    if (!st.area.pega.some(([i]) => i === k)) continue;
    const r = await ruler();
    if (!r || r.nome !== st.area.texto) say(`com a área, a régua mostra ${JSON.stringify(r)}, e não ${JSON.stringify(st.area.texto)}`);
    // a borda da explosão cortando a base: a peça entra com parte dela, e a faixa segue o milésimo
    const edge = await point(`centelhaGrid.tela(${s.pecas_cm[k][0] + 330}, ${s.pecas_cm[k][1]})`);
    const se = edge ? await hover(edge) : null;
    if (se?.area?.desenho === 1 && se.sob_o_ponteiro === null && Math.hypot(se.area.origem[0] - s.pecas_cm[k][0] - 330, se.area.origem[1] - s.pecas_cm[k][1]) <= 20) {
      const hit = se.area.pega.find(([i]) => i === k);
      if (!hit || !(hit[1] > 0 && hit[1] < 500)) say(`com a borda da explosão na base da peça ${k}, ela devia entrar com parte: ${JSON.stringify(hit)}`);
      else if (hit[2] !== want(hit[1])) say(`a peça ${k} está na faixa ${hit[2]} com ${hit[1]}‰ dentro (a do CB7 é ${want(hit[1])})`);
    }
    areas++;
  }
  if (areas === 0) say('nenhuma explosão a 1,2 m de uma peça a pegou');
  await checkGridJump({ point, hover, click, ruler, say, STATE, page, tick, nameOf });
  await page.eval("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  await page.eval("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))");
  if ((await page.eval(STATE)).area !== null) say('o Esc não desligou a área');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: canvas.x + 2, y: canvas.y + 2 });
  return;
}

/**
 * A altura na sala (tarefa G009): o pé de cada peça pelo chão do motor; a visão do topo da peça (a mureta esconde
 * a caída e não a de pé; o palco esconde a caída rente embaixo dele e não a de pé); a régua com o custo de subir
 * (k = 1,5 no quadrúpede, 2 no bípede) e a recusa da descida de 3 m com o texto montado dos números do motor. No
 * fim, a peça escolhida antes volta a ser a escolhida, sem ordem nova.
 */
async function checkGridHeight(s, sel, { point, hover, click, ruler, say, STATE, page }) {
  // o chão: o palco a 1 m, a plataforma a 3 m
  if (Number(s.pes_cm[12]) !== 100) say(`a peça 12, no palco, está com o pé a ${s.pes_cm[12]} cm, e não a 100`);
  if (Number(s.pes_cm[10]) !== 300) say(`a peça 10, na plataforma, está com o pé a ${s.pes_cm[10]} cm, e não a 300`);
  // o corpo: a caída com a menor medida da ficha (50 cm), o quadrúpede com o apoio dele
  if (s.corpos[5][1] !== 0 || s.corpos[5][4] !== 50 || s.corpos[13][4] !== 50) say(`as peças caídas não têm a altura de caída (50 cm): ${JSON.stringify([s.corpos[5], s.corpos[13]])}`);
  if (s.corpos[8][5] !== 1) say(`a peça 8 devia ser quadrúpede: ${JSON.stringify(s.corpos[8])}`);
  // a visão com altura, peça a peça
  const sees = (i, j) => s.veem[i][j] === '1';
  if (!sees(4, 11)) say('a mureta escondeu da peça 4 a peça 11, de pé atrás dela (a visão não olha a altura)');
  if (sees(4, 5)) say('a peça 4 vê a peça 5, caída atrás da mureta (a mureta devia escondê-la)');
  if (!sees(12, 3)) say('do palco, a peça 12 não vê a peça 3, de pé ao pé dele');
  if (sees(12, 13)) say('do palco, a peça 12 vê a peça 13, caída rente embaixo da beira (o palco devia escondê-la)');
  const pick = async (k) => {
    const at = await point(`centelhaGrid.peca(${k})`);
    if (!at || (await hover(at)).sob_o_ponteiro !== k) return false;
    await click(at);
    return (await page.eval(STATE)).selecionada === k;
  };
  // a régua com a subida: o caminho até o palco sobe 1 m
  const climb = async (k, goals, k2, text) => {
    if (!(await pick(k))) { say(`não deu para escolher a peça ${k} pelo cartão`); return; }
    for (const [gx, gy] of goals) {
      const at = await point(`centelhaGrid.tela(${gx}, ${gy})`);
      if (!at) continue;
      const st = await hover(at);
      if (st.sob_o_ponteiro !== null || !st.rota) continue;
      const r = await ruler();
      if (!['ok', 'passa'].includes(st.rota.resultado)) { say(`a peça ${k} não acha caminho até o palco em (${gx}, ${gy}): ${JSON.stringify(st.rota)}`); return; }
      const want = k2 * 100 * 1000;
      if (!(st.rota.subida > want - 3000 && st.rota.subida <= want)) say(`a subida de 1 m da peça ${k} custa ${st.rota.subida} milésimos de cm, e com k = ${k2} são ${want}`);
      if (!r || !r.nome.includes(`subida +${text} m`)) say(`a régua da peça ${k} não mostra "subida +${text} m": ${JSON.stringify(r)}`);
      return;
    }
    say(`nenhum ponto do palco deu caminho na régua da peça ${k}`);
  };
  await climb(8, [[1700, 1425], [1700, 1300], [1750, 1460]], 1.5, '1,5');
  await climb(6, [[1800, 1100], [1700, 1100], [1850, 1150]], 2, '2,0');
  // a descida da plataforma (3 m): o motor recusa, e a régua diz por quê; o clique não vira ordem
  if (!(await pick(10))) say('não deu para escolher a peça 10, na plataforma, pelo cartão');
  else {
    const before = await page.eval(STATE);
    let tried = 0;
    for (const [gx, gy] of [[1880, 520], [1900, 560], [1860, 600]]) {
      const at = await point(`centelhaGrid.tela(${gx}, ${gy})`);
      if (!at) continue;
      const st = await hover(at);
      if (st.sob_o_ponteiro !== null || !st.rota) continue;
      tried++;
      const r = await ruler();
      const want = 'descida de 3,0 m: acima do que se desce andando (saltar para baixo)';
      if (st.rota.resultado !== 'subida_recusada' || !r || r.nome !== want || r.ok !== '0') say(`descer da plataforma para (${gx}, ${gy}) devia ser recusado com "${want}": ${JSON.stringify({ rota: st.rota, regua: r })}`);
      await click(at);
      const after = await page.eval(STATE);
      if (after.ordens !== before.ordens) say('o clique na descida recusada virou ordem');
      break;
    }
    if (tried === 0) say('nenhum ponto abaixo da plataforma deu régua (a prova da descida não rodou)');
  }
  await checkGridElevation({ point, hover, say, STATE, page, pick, ruler });
  await checkGridTarget({ point, hover, say, page, pick, ruler });
  await checkGridDoors({ point, click, say, STATE, page, pick });
  if (!(await pick(sel))) say(`não deu para voltar a escolher a peça ${sel}`);
}

/**
 * As portas e as janelas (tarefas G015 e G021, mapa v4): a janela 2, a porta 9 (aberta, todos abrem) e a porta
 * secreta 10 (só o Mestre). Sem peça escolhida, age o Mestre: o clique na porta abre e fecha pelo motor, as listas
 * são refeitas uma vez por clique e cada mudança entra no registro; a janela não abre; o clique no muro comum é
 * recusado com a frase do motor. Com a peça 0 (do jogador) escolhida, a porta secreta escondida dá a mesma recusa
 * do muro 0, letra por letra, e a porta 9, longe dela, a recusa do alcance de toque. "Ver como jogador" usa o mapa dos jogadores: a secreta não abre nem aparece (nem no
 * registro), a recusa é a do muro, e o Revelar fica desligado. Revelar arma o próximo clique: na porta 9, a
 * recusa "esta não é secreta"; na 10, a revelação (fica por último: não se desfaz).
 */
async function checkGridDoors({ point, click, say, STATE, page, pick }) {
  const doorsOf = (s) => JSON.stringify(s.portas);
  const revealOff = () => page.eval("document.getElementById('grid-revelar').hasAttribute('disabled')");
  const revealPressed = () => page.eval("document.getElementById('grid-revelar').getAttribute('aria-pressed')");
  const log = () => page.eval("document.getElementById('grid-registro').textContent");
  const at = async (i) => point(`centelhaGrid.muro(${i})`);
  // sem peça escolhida: quem age é o Mestre
  let s = await page.eval(STATE);
  if (s.selecionada !== null) {
    const was = await point(`centelhaGrid.peca(${s.selecionada})`);
    if (was) await click(was);
    s = await page.eval(STATE);
    if (s.selecionada !== null) { say(`não deu para soltar a peça ${s.selecionada} antes da prova das portas`); return; }
  }
  const start = '[[2,"janela",false,false,false,false],[9,"porta",true,false,false,true],[10,"porta",false,true,false,true]]';
  if (doorsOf(s) !== start || s.ver_jogador !== false) { say(`as aberturas da sala ao abrir: ${doorsOf(s)}, ver_jogador ${s.ver_jogador}`); return; }
  if (await revealOff()) say('o Revelar começou desligado, com a porta secreta escondida');
  // a porta 9: fecha e abre, uma mudança das listas por clique, com um muro a mais no que barra quando fechada
  const door = await at(9);
  if (!door) { say('a porta 9 não está na tela'); return; }
  await click(door);
  const shut = await page.eval(STATE);
  if (shut.portas[1][2] !== false || shut.portas_mudancas !== s.portas_mudancas + 1 || shut.barram !== s.barram + 1) say(`o clique na porta 9 não a fechou uma vez: ${JSON.stringify({ porta: shut.portas[1], mudancas: [s.portas_mudancas, shut.portas_mudancas], barram: [s.barram, shut.barram] })}`);
  if (!(await log()).endsWith('O Mestre fechou a porta.')) say(`o registro não diz que o Mestre fechou a porta 9: ${JSON.stringify(await log())}`);
  const closed = await at(9);
  if (closed) await click(closed);
  const reopened = await page.eval(STATE);
  if (reopened.portas[1][2] !== true || reopened.portas_mudancas !== s.portas_mudancas + 2 || reopened.barram !== s.barram) say(`o segundo clique na porta 9 não a abriu: ${JSON.stringify({ porta: reopened.portas[1], mudancas: reopened.portas_mudancas, barram: reopened.barram })}`);
  if (!(await log()).endsWith('O Mestre fechou a porta. O Mestre abriu a porta.')) say(`o registro não tem as duas mudanças da porta 9: ${JSON.stringify(await log())}`);
  // a janela não abre
  const win = await at(2);
  if (win) await click(win);
  if ((await page.eval(STATE)).portas_mudancas !== reopened.portas_mudancas) say('o clique na janela mudou as listas');
  // o muro comum: a recusa do motor, e nada muda
  const plain = async () => { const w = await at(0); if (w) await click(w); return log(); };
  const wallMaster = await plain();
  if (!wallMaster.endsWith('O Mestre: aqui não há porta nem janela.') || (await page.eval(STATE)).portas_mudancas !== reopened.portas_mudancas) say(`o clique do Mestre no muro 0 não deu a recusa do motor: ${JSON.stringify(wallMaster)}`);
  // a peça 0, do jogador: a porta secreta escondida dá a mesma recusa do muro
  if (!(await pick(0))) say('não deu para escolher a peça 0 para a prova da porta secreta');
  else {
    const wallText = await plain();
    const secretAt = await at(10);
    if (secretAt) await click(secretAt);
    const secretText = await log();
    const after = await page.eval(STATE);
    if (!wallText.endsWith(': aqui não há porta nem janela.') || secretText !== wallText || after.portas_mudancas !== reopened.portas_mudancas || doorsOf(after) !== start) say(`a peça do jogador na porta secreta devia ter a recusa do muro, idêntica: ${JSON.stringify({ muro: wallText, secreta: secretText, portas: after.portas })}`);
    // a porta 9 fica a uns 3 m da peça 0: fora do alcance de toque, a recusa diz isso, e nada muda
    const far = await at(9);
    if (far) await click(far);
    const farState = await page.eval(STATE);
    if (!(await log()).endsWith(': a peça não alcança a porta.') || farState.portas_mudancas !== reopened.portas_mudancas || doorsOf(farState) !== start) say(`a peça 0 longe da porta 9 devia ser recusada pelo alcance: ${JSON.stringify({ registro: await log(), portas: farState.portas })}`);
    const me = await point('centelhaGrid.peca(0)');
    if (me) await click(me);
    if ((await page.eval(STATE)).selecionada !== null) say('não deu para soltar a peça 0');
  }
  // ver como jogador: a secreta some para o jogador, não abre, e o Revelar desliga
  await page.eval("document.getElementById('grid-ver-jogador').click()");
  const player = await page.eval(STATE);
  const pressed = await page.eval("document.getElementById('grid-ver-jogador').getAttribute('aria-pressed')");
  if (player.ver_jogador !== true || pressed !== 'true' || !(await revealOff())) say(`"Ver como jogador" não ligou o mapa dos jogadores: ${JSON.stringify({ ver: player.ver_jogador, aria: pressed, revelar_desligado: await revealOff() })}`);
  // como jogador, o estado só tem o que vem da versão dos jogadores: a janela e a porta 9, nenhuma secreta, e os
  // 10 muros dela (o muro 0 inteiro no lugar da secreta), 8 que tapam
  const playerDoors = '[[2,"janela",false,false,false,false],[9,"porta",true,false,false,true]]';
  if (doorsOf(player) !== playerDoors || player.portas.some((d) => d[3] === true) || JSON.stringify(player.muros) !== '[10,8]') say(`como jogador, o estado mostra o que não é dos jogadores: ${JSON.stringify({ portas: player.portas, muros: player.muros })}`);
  if ((await log()).includes('secreta')) say(`como jogador, o registro fala da porta secreta: ${JSON.stringify(await log())}`);
  // o canário da revisão (G022): com o ponteiro na secreta e no muro 0, o cursor, o title e o aria do canvas e a
  // página fora do canvas (sem a posição dos rótulos) são os mesmos
  {
    const look = async (i) => {
      const where = await at(i);
      if (!where) return null;
      await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: where.x, y: where.y });
      await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
      return page.eval(`(() => {
        const c = document.getElementById('grid-tela');
        const m = document.querySelector('main').cloneNode(true);
        m.querySelector('#grid-tela').remove();
        m.querySelectorAll('[style]').forEach((e) => e.removeAttribute('style'));
        m.querySelectorAll('#grid-qualidade, #grid-passo').forEach((e) => e.remove());
        return JSON.stringify({ cursor: getComputedStyle(c).cursor, title: c.getAttribute('title'), aria: c.getAttribute('aria-label'), dom: m.outerHTML });
      })()`);
    };
    const onSecret = await look(10);
    const onWall = await look(0);
    if (!onSecret || onSecret !== onWall) say('como jogador, o ponteiro na porta secreta muda a página de um jeito que o muro comum não muda');
  }
  const secret = await at(10);
  if (secret) await click(secret);
  const playerSecret = await log();
  if ((await page.eval(STATE)).portas_mudancas !== player.portas_mudancas) say('como jogador, o clique na porta secreta mudou as listas');
  const playerWall = await plain();
  if (!playerSecret.endsWith('O jogador: aqui não há porta nem janela.') || playerSecret !== playerWall) say(`como jogador, a porta secreta devia dar a recusa do muro, idêntica: ${JSON.stringify({ secreta: playerSecret, muro: playerWall })}`);
  await page.eval("document.getElementById('grid-ver-jogador').click()");
  const master = await page.eval(STATE);
  if (master.ver_jogador !== false || (await revealOff()) || doorsOf(master) !== start || JSON.stringify(master.muros) !== '[12,10]') say(`desligado "Ver como jogador", a tela não voltou ao Mestre: ${JSON.stringify({ ver: master.ver_jogador, portas: master.portas, muros: master.muros })}`);
  // revelar arma o próximo clique: na porta 9, a recusa do motor, e desarma
  await page.eval("document.getElementById('grid-revelar').click()");
  if ((await revealPressed()) !== 'true') say('o Revelar não ficou armado');
  const nine = await at(9);
  if (nine) await click(nine);
  const notSecret = await page.eval(STATE);
  if (!(await log()).endsWith('O Mestre: esta não é secreta.') || (await revealPressed()) !== 'false' || notSecret.portas_mudancas !== master.portas_mudancas || doorsOf(notSecret) !== start) say(`revelar a porta 9 devia ser recusado, e o Revelar desarmar: ${JSON.stringify({ registro: await log(), armado: await revealPressed(), portas: notSecret.portas })}`);
  // na porta 10, a revelação
  await page.eval("document.getElementById('grid-revelar').click()");
  const ten = await at(10);
  if (ten) await click(ten);
  const shown = await page.eval(STATE);
  if (shown.portas[2][4] !== true || shown.portas[2][2] !== false || !(await revealOff()) || shown.portas_mudancas !== master.portas_mudancas + 1) say(`o Revelar não revelou a porta secreta: ${JSON.stringify({ portas: shown.portas, revelar_desligado: await revealOff() })}`);
  if (!(await log()).endsWith('O Mestre revelou a porta secreta aos jogadores.')) say(`o registro não diz que o Mestre revelou a porta: ${JSON.stringify(await log())}`);
  // o pacote de depuração levou 579 ms no CI (o de release, menos de 200): o limite pega o refazer por quadro
  if (shown.portas_ms > 1500) say(`refazer as listas pelas portas levou ${shown.portas_ms} ms`);
  // revelada, os jogadores veem a porta 10, comum (sem a marca de secreta), e os 12 muros
  await page.eval("document.getElementById('grid-ver-jogador').click()");
  const after = await page.eval(STATE);
  const revealedDoors = '[[2,"janela",false,false,false,false],[9,"porta",true,false,false,true],[10,"porta",false,false,false,false]]';
  if (doorsOf(after) !== revealedDoors || JSON.stringify(after.muros) !== '[12,10]') say(`revelada, a porta secreta não apareceu comum aos jogadores: ${JSON.stringify({ portas: after.portas, muros: after.muros })}`);
  await page.eval("document.getElementById('grid-ver-jogador').click()");
  if ((await page.eval(STATE)).ver_jogador !== false) say('a tela não voltou ao Mestre depois da revelação');
}

/**
 * O terreno alto e as faixas de voo (tarefa G011): a régua marca "terreno alto" do palco sobre a peça de pé ao pé
 * dele, e não de baixo para cima; a peça 15, No ar a 1,10 m, tem terreno alto sobre quem está de pé no chão (o
 * desnível que conta é o da altura do alvo, 1 m). As duas que voam têm a etiqueta da faixa: a 14 no topo do Rente (a
 * borda é da faixa de baixo), a 15 No ar; as outras, nenhuma.
 */
async function checkGridElevation({ point, hover, say, STATE, page, pick, ruler }) {
  const s = await page.eval(STATE);
  if (JSON.stringify(s.faixas.slice(14)) !== '["rente","no_ar"]' || s.faixas.slice(0, 14).some((f) => f !== 'chao')) say(`as faixas de voo: ${JSON.stringify(s.faixas)}`);
  const tags = await page.eval("[...document.querySelectorAll('.grid-faixa')].map((e) => [Number(e.dataset.peca), e.hidden ? null : e.dataset.nome])");
  for (const [k, text] of tags) {
    const want = k === 14 ? 'Rente' : k === 15 ? 'No ar' : null;
    // a etiqueta fora da tela fica escondida: só a que devia aparecer e não aparece, ou a que aparece errada
    if (text !== want && !(text === null && want !== null && !(await point(`centelhaGrid.peca(${k})`)))) say(`a etiqueta da faixa da peça ${k} é ${JSON.stringify(text)}, e não ${JSON.stringify(want)}`);
  }
  if (tags.length !== s.pecas) say(`há ${tags.length} etiquetas de faixa para ${s.pecas} peças`);
  const aim = async (a, t, want, why) => {
    if (!(await pick(a))) { say(`não deu para escolher a peça ${a}`); return; }
    const at = await point(`centelhaGrid.peca(${t})`);
    const st = at ? await hover(at) : null;
    if (!st || st.sob_o_ponteiro !== t) { say(`não deu para apontar a peça ${t} com a ${a} escolhida`); return; }
    const r = await ruler();
    const marked = !!r && r.nome.includes(' · terreno alto');
    if (st.terreno_alto !== want || marked !== want) say(`${why}: ${JSON.stringify({ terreno_alto: st.terreno_alto, regua: r })}`);
  };
  await aim(12, 3, true, 'do palco sobre a peça 3, de pé ao pé dele, a régua devia marcar terreno alto');
  await aim(3, 12, false, 'de baixo, a peça 3 não está em terreno alto contra a 12, no palco');
  await aim(15, 7, true, 'a peça 15, No ar a 1,10 m, está em terreno alto contra a 7, de pé no chão (o desnível é pela altura do alvo)');
}

/** O texto do alvo na régua (G013), montado do estado: " · alcança · cobertura parcial (limítrofe)". */
function gridAimText(alvo) {
  if (!alvo) return '';
  const cover = { nenhuma: 'sem cobertura', parcial: 'cobertura parcial', pesada: 'cobertura pesada', total: 'cobertura total' }[alvo.cobertura];
  return ` · ${alvo.alcanca ? 'alcança' : 'não alcança'} · ${cover}${alvo.limitrofe ? ' (limítrofe)' : ''}`;
}

/**
 * O alvo (tarefa G013, R79 e R80): com uma peça escolhida e o ponteiro sobre outra, a régua diz se o corpo a corpo
 * alcança (em 3D, pelo `reaches` do motor) e a cobertura do alvo (pelo `cover_with_bystanders`, com as outras peças
 * no caminho). A 6 alcança a 3, que está a 40 cm dela, sem cobertura; a 3 não alcança a 7, e a 6, de pé no meio,
 * dá cobertura parcial (o trecho de muro entre elas não tapa); da 6, o muro dá à 1 cobertura pesada, limítrofe. A
 * cobertura roda por consulta: o ponteiro parado sobre o mesmo alvo não pede outra.
 */
async function checkGridTarget({ point, hover, say, page, pick, ruler }) {
  const aim = async (a, t, want, why) => {
    if (!(await pick(a))) { say(`não deu para escolher a peça ${a}`); return; }
    const at = await point(`centelhaGrid.peca(${t})`);
    const st = at ? await hover(at) : null;
    if (!st || st.sob_o_ponteiro !== t) { say(`não deu para apontar a peça ${t} com a ${a} escolhida`); return; }
    const r = await ruler();
    const got = st.alvo && { alcanca: st.alvo.alcanca, cobertura: st.alvo.cobertura, limitrofe: st.alvo.limitrofe };
    if (JSON.stringify(got) !== JSON.stringify(want) || !r || !r.nome.endsWith(gridAimText(st.alvo))) say(`${why}: ${JSON.stringify({ alvo: st.alvo, regua: r })}`);
    if (want.cobertura === 'parcial' && !(st.alvo?.milesimos >= 300)) say(`${why}: a parcial com ${st.alvo?.milesimos} milésimos`);
    if (!(Number(st.alvo_ms) >= 0)) say(`${why}: a consulta sem tempo medido (${st.alvo_ms})`);
    // o ponteiro mexe sobre o mesmo alvo: nenhuma consulta nova
    const again = await hover({ x: at.x + 1, y: at.y + 1 });
    if (again.sob_o_ponteiro === t && again.alvo_consultas !== st.alvo_consultas) say(`${why}: o ponteiro parado no mesmo alvo pediu outra cobertura (${st.alvo_consultas} -> ${again.alvo_consultas})`);
  };
  await aim(6, 3, { alcanca: true, cobertura: 'nenhuma', limitrofe: false }, 'a peça 6 contra a 3, a 40 cm, devia alcançar sem cobertura');
  await aim(3, 7, { alcanca: false, cobertura: 'parcial', limitrofe: false }, 'a peça 3 contra a 7, com a 6 de pé no caminho, devia dar cobertura parcial');
  await aim(6, 1, { alcanca: false, cobertura: 'pesada', limitrofe: true }, 'a peça 6 contra a 1, atrás do muro, devia dar cobertura pesada limítrofe');
}

/**
 * Saltar para baixo (tarefa G011, R73 A4): com o botão ligado, a descida de 3 m da plataforma vira salto; a régua
 * mostra a altura da queda (sem dano) e termina no pouso do motor; o Tick para a peça no pouso, no chão, com a ordem
 * acabada e a queda no registro; no Tick seguinte ela fica lá. No fim, o botão volta a ficar desligado.
 */
async function checkGridJump({ point, hover, click, ruler, say, STATE, page, tick, nameOf }) {
  const pressed = () => page.eval("document.getElementById('grid-saltar').getAttribute('aria-pressed')");
  // a área ligada antes não deixa caminho: o Esc a desliga
  if ((await page.eval(STATE)).area !== null) await page.eval("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))");
  const at10 = await point('centelhaGrid.peca(10)');
  if (!at10 || (await hover(at10)).sob_o_ponteiro !== 10) { say('não deu para pôr o ponteiro na peça 10, na plataforma'); return; }
  await click(at10);
  if ((await page.eval(STATE)).selecionada !== 10) { say('não deu para escolher a peça 10 pelo cartão'); return; }
  await page.eval("document.getElementById('grid-saltar').click()");
  const on = await page.eval(STATE);
  if (on.saltar !== true || (await pressed()) !== 'true') say(`o botão "Saltar para baixo" não ligou: ${JSON.stringify({ saltar: on.saltar, aria: await pressed() })}`);
  let st = null;
  let at = null;
  for (const [gx, gy] of [[1880, 520], [1900, 560], [1860, 600]]) {
    at = await point(`centelhaGrid.tela(${gx}, ${gy})`);
    if (!at) continue;
    const got = await hover(at);
    if (got.sob_o_ponteiro !== null || got.rota?.resultado !== 'salto') continue;
    st = got;
    break;
  }
  try {
    if (!st) { say(`com o salto ligado, nenhum ponto abaixo da plataforma virou salto: ${JSON.stringify((await page.eval(STATE)).rota)}`); return; }
    const r = await ruler();
    // a queda pelo motor de regras (Quedas, R77): a peça 10 é Média, 3 m são 1 Tick no ar, sem Recuperação (a ação
    // continua), pedem D5 para chegar de pé, com 2 de dano fixo, e 11 chegam sem dano
    const want = /^salta para baixo: queda de 3,0 m · 1 Tick no ar · D5 de pé · 2 de dano · sem dano com 11 · anda \d+,\d m até o pouso$/;
    if (st.rota.salto?.queda !== 300 || !r || !want.test(r.nome) || r.nome !== st.rota.regua || r.ok !== '1') say(`a régua do salto devia mostrar a queda de 3,0 m com o dano: ${JSON.stringify({ rota: st.rota, regua: r })}`);
    const f = st.rota.salto ?? {};
    if (f.dificuldade !== 5 || f.dados !== 0 || f.fixo !== 2 || f.sem_dano !== 11) say(`a queda do salto devia ser D5, 2 fixos e sem dano com 11: ${JSON.stringify(st.rota.salto)}`);
    if (f.ar !== 1 || f.recuperacao !== 0 || f.interrompe !== false || JSON.stringify(f.despenca) !== '[0,2,true]') say(`a queda do salto devia ter 1 Tick no ar, sem Recuperação, sem interromper, e Despencar com 2 e Caído: ${JSON.stringify(st.rota.salto)}`);
    // o interruptor de teste "Não pode agir" (G014): a mesma régua vira o Despencar, e volta
    const plummet = () => page.eval("document.getElementById('grid-nao-age').getAttribute('aria-pressed')");
    await page.eval("document.getElementById('grid-nao-age').click()");
    const down = await hover({ x: at.x + 1, y: at.y });
    const rd = await ruler();
    const wantDown = /^salta para baixo: queda de 3,0 m · 1 Tick no ar · 2 de dano · Caído · anda \d+,\d m até o pouso$/;
    if (down.nao_age !== true || (await plummet()) !== 'true' || !rd || !wantDown.test(rd.nome) || rd.nome !== down.rota?.regua) say(`com "Não pode agir", a régua do salto devia mostrar o Despencar: ${JSON.stringify({ nao_age: down.nao_age, aria: await plummet(), regua: rd, rota: down.rota?.regua })}`);
    await page.eval("document.getElementById('grid-nao-age').click()");
    const back = await hover(at);
    if (back.nao_age !== false || (await plummet()) !== 'false' || !want.test(back.rota?.regua ?? '')) say(`desligado "Não pode agir", a régua do salto não voltou ao Aterrissar: ${JSON.stringify({ nao_age: back.nao_age, rota: back.rota?.regua })}`);
    const land = st.rota.salto?.pouso;
    if (JSON.stringify(st.rota.ate) !== JSON.stringify(land)) say(`o caminho do salto não termina no pouso: ${JSON.stringify(st.rota)}`);
    await click(at);
    const kept = await page.eval(STATE);
    const plan = kept.planos.find((p) => p.peca === 10);
    if (kept.ordens !== st.ordens + 1 || !plan || plan.tipo !== 'salto') say(`o clique no salto não guardou a ordem de saltar: ${JSON.stringify(kept.planos)}`);
    const done = await tick();
    if (JSON.stringify(done.pecas_cm[10]) !== JSON.stringify(land)) say(`a peça 10 parou em ${JSON.stringify(done.pecas_cm[10])}, e o pouso do motor é ${JSON.stringify(land)}`);
    if (Number(done.pes_cm[10]) !== 0) say(`depois do salto, a peça 10 está com o pé a ${done.pes_cm[10]} cm, e não no chão`);
    if (done.planos.some((p) => p.peca === 10)) say(`a ordem do salto não acabou no pouso: ${JSON.stringify(done.planos)}`);
    if (JSON.stringify(done.quedas) !== '[[10,300]]') say(`as quedas do Tick: ${JSON.stringify(done.quedas)}, e não [[10,300]]`);
    const log = await page.eval("document.getElementById('grid-registro').textContent");
    if (log !== `${nameOf(10)} saltou para baixo: queda de 3,0 m.`) say(`o registro do Tick diz "${log}"`);
    const again = await tick();
    if (JSON.stringify(again.pecas_cm[10]) !== JSON.stringify(land)) say(`no Tick seguinte, a peça 10 saiu do pouso para ${JSON.stringify(again.pecas_cm[10])}`);
    if (again.quedas.length !== 0 || (await page.eval("document.getElementById('grid-registro').textContent")) !== '') say('o Tick seguinte, sem salto, ficou com a queda no registro');
  } finally {
    await page.eval("document.getElementById('grid-saltar').click()");
    if ((await page.eval(STATE)).saltar !== false || (await pressed()) !== 'false') say('o botão "Saltar para baixo" não desligou');
  }
}

/** O mapa quebrado (`?cena=quebrada`, tarefa G008): a página mostra o erro do `Map` em português, sem pânico. */
async function checkGridBroken(contextId, ctx, url) {
  const problems = [];
  const say = (m) => problems.push(`grid, o mapa quebrado: ${m}`);
  const { page } = await openWithIslands(contextId, ctx, `${url}?cena=quebrada`);
  try {
    const ERR = "(() => { const e = document.getElementById('grid-erro'); return e && !e.hidden ? e.textContent : null; })()";
    await until(page, ERR, 15000);
    const text = await page.eval(ERR);
    if (text !== 'O mapa não abriu: tipo errado') say(`a mensagem é ${JSON.stringify(text)}, e não "O mapa não abriu: tipo errado"`);
    if (await page.eval('!!window.centelhaGrid')) say('com o mapa quebrado, o desenho ligou assim mesmo');
  } finally {
    await page.close();
    ctx.opened.splice(ctx.opened.indexOf(page), 1);
  }
  return problems;
}

/**
 * Sem WebGL2 (`?webgl=0`, a página faz de conta que o navegador não o abriu; tarefa G017): o aviso diz que a fita
 * segue funcionando, a tabela tem uma linha por peça, declarar põe o Preparo e o botão Tick anda o relógio.
 */
async function checkGridNoGl(contextId, ctx, url) {
  const problems = [];
  const say = (m) => problems.push(`grid, sem WebGL2: ${m}`);
  const { page } = await openWithIslands(contextId, ctx, `${url}?webgl=0`);
  try {
    const ERR = "(() => { const e = document.getElementById('grid-erro'); return e && !e.hidden ? e.textContent : null; })()";
    await until(page, ERR, 15000);
    const text = await page.eval(ERR);
    if (!text || !text.includes('não abriu o WebGL2') || !text.includes('A fita do tempo, abaixo, funciona sem ele')) say(`o aviso é ${JSON.stringify(text)}`);
    if (await page.eval('!!window.centelhaGrid')) say('o desenho ligou assim mesmo');
    const DOM = "(() => { const g = document.getElementById('grid-fita-grade'); return { linhas: g.querySelectorAll('tbody tr').length, pecas: document.getElementById('grid-fita-peca').options.length, c: g.querySelector('td[data-p=\"0\"][data-t=\"1\"]')?.textContent ?? null, tick: document.getElementById('grid-tick-n').textContent, aviso: document.getElementById('grid-fita-aviso').textContent }; })()";
    let d = await page.eval(DOM);
    if (d.linhas < 1 || d.linhas !== d.pecas) say(`a tabela tem ${d.linhas} linhas para ${d.pecas} peças`);
    const i = await page.eval("JSON.parse(document.getElementById('grid-dados').textContent).armas.findIndex((w) => w.nome === 'Ação de teste')");
    await page.eval(`(() => { const q = (id) => document.getElementById(id); q('grid-fita-peca').value = '0'; q('grid-fita-acao').value = '${i}'; q('grid-fita-declarar').click(); return true; })()`);
    d = await page.eval(DOM);
    if (d.c !== 'P') say(`declarar não pôs o Preparo no Tick 1 ("${d.c}", aviso "${d.aviso}")`);
    await page.eval("document.getElementById('grid-tick').click()");
    d = await page.eval(DOM);
    if (d.tick !== 'Tick 2') say(`o botão Tick deu "${d.tick}"`);
  } finally {
    await page.close();
    ctx.opened.splice(ctx.opened.indexOf(page), 1);
  }
  return problems;
}

/** O teste de imagem do Grid: um cartão só, de frente (`?teste=cartao`). */
async function checkGridCard(contextId, ctx, url) {
  const problems = [];
  const say = (m) => problems.push(`grid, o teste de imagem: ${m}`);
  const { page } = await openWithIslands(contextId, ctx, `${url}?teste=cartao`);
  try {
    if ((await until(page, "(() => { const s = window.centelhaGrid && JSON.parse(window.centelhaGrid.estado()); return !!s && s.artes && !!s.cartao; })()", 30000)) === null) {
      say('a ilustração do cartão não subiu em 30 s');
      return problems;
    }
    const r = await page.eval(`(async () => {
      const s = JSON.parse(window.centelhaGrid.estado());
      const r = s.cartao;
      const cv = document.getElementById('grid-tela');
      const k = cv.width / cv.clientWidth;
      const a = JSON.parse(document.getElementById('grid-dados').textContent).artes[0];
      const img = new Image();
      img.src = a.src;
      await img.decode();
      const W = 48, H = Math.max(1, Math.round(48 * r.h / r.w));
      // cada ponto dos 48 é a média de 8 por 8: a redução do próprio navegador muda com a placa e pula pontos do desenho fino
      const N = 8;
      const read = (draw) => {
        const c = new OffscreenCanvas(W * N, H * N).getContext('2d');
        c.scale(N, N);
        draw(c);
        const d = c.getImageData(0, 0, W * N, H * N).data;
        const o = new Float64Array(W * H * 4);
        for (let y = 0; y < H * N; y++) for (let x = 0; x < W * N; x++) for (let j = 0; j < 3; j++) o[(Math.floor(y / N) * W + Math.floor(x / N)) * 4 + j] += d[(y * W * N + x) * 4 + j] / (N * N);
        return o;
      };
      const got = read((c) => c.drawImage(cv, r.x * k, r.y * k, r.w * k, r.h * k, 0, 0, W, H));
      const want = read((c) => { c.fillStyle = 'rgb(222, 207, 171)'; c.fillRect(0, 0, W, H); c.drawImage(img, 0, 0, W, H); });
      let sum = 0;
      for (let i = 0; i < got.length; i += 4) for (let j = 0; j < 3; j++) sum += Math.abs(got[i + j] - want[i + j]);
      return { aspect: r.w / r.h, want: a.w / a.h, diff: sum / (W * H * 3), rect: r };
    })()`);
    if (Math.abs(r.aspect / r.want - 1) > 0.02) say(`a ilustração no cartão tem proporção ${r.aspect.toFixed(3)}, e a original ${r.want.toFixed(3)} (esticada)`);
    if (!(r.diff < GRID_CARD_DIFF)) say(`a ilustração no cartão difere da original: diferença média de ${r.diff.toFixed(1)} por canal (limite ${GRID_CARD_DIFF}; cortada ou esticada)`);
  } finally {
    await page.close();
    ctx.opened.splice(ctx.opened.indexOf(page), 1);
  }
  return problems;
}

/**
 * Cada página baixa um WebAssembly só: `ficha/`, `bestiario/`, `bestiario/editor/`, `recompensa/` e `grid/` o seu, o resto
 * o comum. A página `entrar/` baixa também o da conta (`centelha_conta_bg.wasm`, tarefa 081, ADR 0009), e só ela: a
 * barra das outras páginas só o carrega no clique em "Sair".
 */
async function checkWasm(page) {
  const got = await page.eval("performance.getEntriesByType('resource').map((r) => r.name.split('?')[0]).filter((n) => n.endsWith('.wasm') && n.includes('/pkg/')).map((n) => n.split('/').pop())");
  const [sheet, bestiary, editor, reward, grid] = await page.eval("[!!document.getElementById('ficha-regras'), !!document.querySelector('.besta-list'), !!document.getElementById('editor-regras'), !!document.querySelector('.recompensa'), !!document.getElementById('grid-tela')]");
  const entrar = await page.eval("!!document.getElementById('entrar-form')");
  const want = sheet ? 'centelha_ficha_bg.wasm' : bestiary ? 'centelha_bestiario_bg.wasm' : editor ? 'centelha_bestiario_editor_bg.wasm' : reward ? 'centelha_recompensa_bg.wasm' : grid ? 'centelha_grid_bg.wasm' : 'centelha_web_bg.wasm';
  const wanted = (entrar ? [want, 'centelha_conta_bg.wasm'] : [want]).sort();
  if (JSON.stringify([...got].sort()) !== JSON.stringify(wanted)) return [`WebAssembly baixado: ${JSON.stringify(got)}; esperado só ${wanted.join(' e ')}`];
  return [];
}

function firstDiff(a, b) {
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  const from = Math.max(0, i - 40);
  return `    antes:  ${JSON.stringify(a.slice(from, i + 80))}\n    depois: ${JSON.stringify(b.slice(from, i + 80))}`;
}

// O foco da ilha sem rolagem suave (tarefas 057 e 057b). Ao criar a peça
// livre do Arsenal, a ilha dá foco ao nome; o `focus()` simples deixava a
// rolagem para o navegador, e com o `scroll-behavior: smooth` a página andava
// por alguns quadros, e o clique seguinte perdia o alvo (a P2 da ficha caiu
// assim no Arsenal; tarefas 064 e 065). Três rodadas: na tela larga
// com a peça nascendo abaixo da janela, e no celular nascendo abaixo e acima
// (um espaço de duas janelas posto antes do Arsenal, com a página no topo, ou
// depois do "Adicionar item", com a página dentro dele). Em cada uma:
// - no primeiro quadro depois do foco, o nome tem o foco, está inteiro na
//   janela e não está coberto: o `elementFromPoint` no centro dele devolve
//   ele mesmo (no celular, a `.topbar` e o `.fdeck` em cima e a `.fx-bar`
//   embaixo cobririam um campo encostado na borda);
// - do quadro seguinte em diante, nenhum evento de rolagem e a página parada
//   (600 ms). O evento do salto instantâneo chega até esse quadro; a rolagem
//   suave segue por muitos quadros.
async function checkSheetArsenalFocus(page) {
  const problems = [];
  const runs = [['na tela larga, nascendo abaixo', DESKTOP, 'abaixo'], ['no celular, nascendo abaixo', PHONE, 'abaixo'], ['no celular, nascendo acima', PHONE, 'acima']];
  try {
    for (const [label, metrics, where] of runs) {
      await page.send('Emulation.setDeviceMetricsOverride', metrics);
      await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
      if (metrics === PHONE && (await until(page, "document.body.classList.contains('ficha-abas')")) === null) { problems.push(`ficha, o foco do nome da peça livre ${label}: a ficha não entrou no modo de abas`); continue; }
      problems.push(...(await arsenalFocusRun(page, label, where)));
    }
  } finally {
    await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  }
  return problems;
}

async function arsenalFocusRun(page, label, where) {
  const say = (m) => `ficha, o foco do nome da peça livre ${label}: ${m}`;
  // No celular (até 900 px), a ficha anda por abas: a do Arsenal primeiro.
  const tab = await page.eval("(() => { if (!document.body.classList.contains('ficha-abas')) return ''; const t = document.getElementById('eq-arsenal')?.closest('.ftab'); return t && !t.classList.contains('on') ? t.dataset.ftab : ''; })()");
  if (tab) {
    await click(page, `button[data-ftab="${tab}"]`);
    if ((await until(page, "!!document.getElementById('eq-arsenal')?.closest('.ftab.on')")) === null) return [say(`a aba ${tab}, a do Arsenal, não abriu`)];
  }
  await click(page, '[data-ars-add]');
  if ((await until(page, "!!document.querySelector('dialog.eq-catalogo[open]')")) === null) return [say('o catálogo não abriu')];
  // o catálogo abre sem rolar a página (\`open_no_scroll\`), devolvendo a
  // rolagem por até três quadros: a prova só rola depois deles, senão a
  // devolução a desfaz
  await page.eval('new Promise((ok) => { let n = 0; const f = () => (++n > 5 ? ok(true) : requestAnimationFrame(f)); requestAnimationFrame(f); })');
  const ready = await page.eval(`(() => {
    const list = document.getElementById('eq-arsenal');
    const add = document.getElementById('eq-arsenal-add');
    if (!list || !add) return false;
    const gap = document.createElement('div');
    gap.id = 'p2-foco-espaco';
    gap.style.height = (2 * innerHeight) + 'px';
    if (${JSON.stringify(where)} === 'abaixo') {
      list.before(gap);
      scrollTo({ top: 0, behavior: 'instant' });
    } else {
      // depois do que vier por último, a lista ou o botão (a ordem muda no
      // celular): a peça nova nasce acima do espaço
      (list.compareDocumentPosition(add) & Node.DOCUMENT_POSITION_FOLLOWING ? add : list).after(gap);
      // a peça nova empurra o espaço para baixo (no celular, sem a âncora
      // da rolagem, mais de 1000 px com o painel aberto): a janela fica bem
      // no fundo dele
      gap.style.height = (4 * innerHeight) + 'px';
      scrollTo({ top: scrollY + gap.getBoundingClientRect().top + 2 * innerHeight, behavior: 'instant' });
    }
    const w = window.__p2foco = { scrolls: 0 };
    addEventListener('scroll', () => { w.scrolls++; }, { passive: true });
    w.done = new Promise((ok) => {
      const on = (e) => {
        if (!e.target.classList?.contains('eq-nome-in')) return;
        removeEventListener('focusin', on, true);
        const r0 = e.target.getBoundingClientRect();
        const born = ${JSON.stringify(where)} === 'abaixo' ? r0.top > innerHeight : r0.bottom < 0;
        const g0 = document.getElementById('p2-foco-espaco')?.getBoundingClientRect();
        const at0 = [Math.round(r0.top), Math.round(innerHeight), Math.round(scrollY), g0 ? Math.round(g0.top) : null];
        requestAnimationFrame(() => {
          const i = document.activeElement;
          const r = i.getBoundingClientRect();
          const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          const cover = !hit || i.contains(hit) ? '' : (hit.closest('.topbar, .fdeck, .fx-bar')?.className || hit.className || hit.tagName);
          const first = { focused: !!i.classList.contains('eq-nome-in'), inView: r.top >= 0 && r.bottom <= innerHeight, cover, top: Math.round(r.top) };
          // o evento do próprio salto chega até o quadro seguinte: a conta
          // começa nele
          requestAnimationFrame(() => {
            const at = w.scrolls;
            const y = scrollY;
            setTimeout(() => ok({ born, at0, ...first, later: w.scrolls - at, moved: Math.round(scrollY - y) }), 600);
          });
        });
      };
      addEventListener('focusin', on, true);
    });
    return true;
  })()`);
  if (!ready) return [say('sem o Arsenal ou o botão de adicionar')];
  await click(page, 'dialog.eq-catalogo .ui-dlg-op[data-v="c"]');
  const r = await page.eval("Promise.race([window.__p2foco.done, new Promise((ok) => setTimeout(() => ok(null), 5000))])");
  await page.eval("(() => { document.getElementById('p2-foco-espaco')?.remove(); return true; })()");
  if (!r) return [say('o nome não ganhou o foco em 5 s')];
  const problems = [];
  if (!r.born) problems.push(say(`o nome nasceu à vista, e a prova não prova nada (${JSON.stringify(r)})`));
  if (!r.focused || !r.inView || r.cover || r.later || r.moved) problems.push(say(`no primeiro quadro, foco ${r.focused}, inteiro na janela ${r.inView} (topo em ${r.top} px), coberto por "${r.cover}"; depois dele, ${r.later} eventos de rolagem e a página andou ${r.moved} px (deve ficar parada e à vista)`));
  return problems;
}

/**
 * `HYDRATION_ALONE` em lista: separada por vírgula, com os nomes aparados e
 * sem os vazios (tarefa 069).
 */
function parseAlone(value) {
  return (value ?? '').split(',').map((s) => s.trim()).filter(Boolean);
}

/**
 * A fila desta parte da prova. `entries` são todas as entradas (já com
 * `PAGES`, a ficha em partes e o bestiário em entradas); `alone`, as páginas
 * de `HYDRATION_ALONE`; `known`, todas as páginas de `dist`. Com
 * `HYDRATION_SHARD=i/n` e `alone`, as páginas de `alone` ficam com as
 * `aloneParts` últimas partes, uma entrada por parte em rodízio, e as outras
 * se dividem entre as demais; sem `alone`, as entradas de posição i, i+n...
 * Sem partes (n = 1), as entradas de `alone` vão para o fim (`solo`).
 *
 * Duas conferências (tarefa 069), para a prova não passar verde sem provar
 * nada: um nome de `alone` que não é página de `dist` (a entrada voltaria
 * calada para a parte comum), e uma parte sem nenhuma página quando a lista
 * não foi filtrada por `PAGES` (com `PAGES`, como no Repetir, parte vazia
 * continua valendo).
 */
function splitQueue({ entries, alone, aloneParts, shard, filtered, known }) {
  const errors = [];
  for (const name of alone) {
    if (known.includes(name)) continue;
    const core = name.replace(/^\/+|\/+$/g, '').toLowerCase();
    const head = core.split('/')[0];
    const near = known.filter((p) => {
      const q = p.replace(/\/+$/, '').toLowerCase();
      return q !== '' && (q.includes(core) || core.includes(q) || q.split('/')[0] === head);
    }).slice(0, 6);
    errors.push(`HYDRATION_ALONE tem "${name}", que não é página do dist (${near.length ? `parecidas: ${near.join(', ')}` : 'nenhuma parecida'})`);
  }
  const isAlone = (e) => alone.includes(e.rel);
  const inAloneParts = alone.length && shard[1] > 1 && shard[0] > shard[1] - aloneParts;
  const sharded = alone.length && shard[1] > 1
    ? (inAloneParts
      ? entries.filter(isAlone).filter((_, i) => i % aloneParts === shard[0] - (shard[1] - aloneParts) - 1)
      : entries.filter((e) => !isAlone(e)).filter((_, i) => i % (shard[1] - aloneParts) === shard[0] - 1))
    : entries.filter((_, i) => i % shard[1] === shard[0] - 1);
  const solo = alone.length && shard[1] === 1 ? sharded.filter(isAlone) : [];
  const shared = solo.length ? sharded.filter((e) => !isAlone(e)) : sharded;
  const pages = [...shared, ...solo];
  if (!filtered && pages.length === 0) {
    const why = inAloneParts
      ? `as páginas de HYDRATION_ALONE têm ${entries.filter(isAlone).length} entradas para ${aloneParts} partes (HYDRATION_ALONE_PARTS)`
      : `são ${entries.filter((e) => !alone.length || !isAlone(e)).length} entradas para ${alone.length ? shard[1] - aloneParts : shard[1]} partes`;
    errors.push(`a parte ${shard[0]} de ${shard[1]} ficou sem nenhuma página: ${why}`);
  }
  return { pages, shared, solo, errors };
}

/**
 * Os casos da divisão (tarefa 069), numa lista de páginas de mentira: as
 * linhas "ok" e "FALHA" de cada caso.
 */
function splitSelfTest() {
  const known = ['', 'regras/a/', 'regras/b/', 'ficha/', 'bestiario/', 'bestiario/editor/', 'bestiario/guia/'];
  const entries = [
    { rel: '', part: null }, { rel: 'regras/a/', part: null }, { rel: 'regras/b/', part: null },
    { rel: 'ficha/', part: 0 }, { rel: 'ficha/', part: 1 },
    { rel: 'bestiario/', part: null }, { rel: 'bestiario/', part: null, viewer: 'visor' }, { rel: 'bestiario/', part: null, viewer: 'cartão' },
    { rel: 'bestiario/editor/', part: null }, { rel: 'bestiario/guia/', part: null },
  ];
  const right = parseAlone('bestiario/,bestiario/editor/');
  const run = (alone, aloneParts, shard, filtered = false) => splitQueue({ entries, alone, aloneParts, shard, filtered, known });
  const lines = [];
  const check = (name, ok, detail = '') => lines.push(`${ok ? 'ok   ' : 'FALHA'} ${name}${ok || !detail ? '' : `: ${detail}`}`);

  // A lista certa: 7 partes, as 4 últimas com uma entrada sozinha cada; juntas,
  // todas as entradas, cada uma uma vez.
  const parts = Array.from({ length: 7 }, (_, i) => run(right, 4, [i + 1, 7]));
  const seen = parts.flatMap((r) => r.pages);
  check('lista certa: nenhum erro em 7 partes', parts.every((r) => r.errors.length === 0), parts.flatMap((r) => r.errors).join('; '));
  check('lista certa: as partes juntas são todas as entradas, uma vez cada', seen.length === entries.length && entries.every((e) => seen.filter((s) => s === e).length === 1), `${seen.length} de ${entries.length}`);
  check('lista certa: as 4 partes sozinhas têm uma entrada cada, só do bestiário e do editor', parts.slice(3).every((r) => r.pages.length === 1 && right.includes(r.pages[0].rel)));
  // O espaço depois da vírgula é aparado.
  check('espaço depois da vírgula: aparado', JSON.stringify(parseAlone(' bestiario/, bestiario/editor/ ,')) === JSON.stringify(right));
  // Um nome que não é página falha, com o nome e as parecidas.
  const typo = run(['bestiario/', 'bestiario/editr/'], 4, [1, 7]).errors;
  check('nome que não casa: falha, com o nome e as parecidas', typo.length === 1 && typo[0].includes('"bestiario/editr/"') && typo[0].includes('bestiario/editor/'), typo.join('; ') || 'passou calado');
  // Uma parte sozinha vazia: 4 entradas sozinhas para 5 partes.
  const emptyAlone = run(right, 5, [7, 7]).errors;
  check('parte sozinha vazia: falha', emptyAlone.length === 1 && emptyAlone[0].includes('sem nenhuma página'), emptyAlone.join('; ') || 'passou calado');
  // Uma parte comum vazia: 10 entradas para 12 partes.
  const emptyShared = run([], 1, [12, 12]).errors;
  check('parte comum vazia: falha', emptyShared.length === 1 && emptyShared[0].includes('sem nenhuma página'), emptyShared.join('; ') || 'passou calado');
  // Com `PAGES`, parte vazia continua valendo (o comportamento de antes).
  const filtered = [run(right, 5, [7, 7], true), run([], 1, [12, 12], true)];
  check('com PAGES, parte vazia continua passando', filtered.every((r) => r.errors.length === 0 && r.pages.length === 0), filtered.flatMap((r) => r.errors).join('; '));
  // Sem partes (modo economia): as outras antes, as sozinhas no fim.
  const eco = run(right, 1, [1, 1]);
  check('sem partes: as sozinhas no fim, nenhum erro', eco.errors.length === 0 && eco.pages.length === entries.length && eco.solo.length === 4 && eco.pages.slice(-4).every((e) => right.includes(e.rel)), eco.errors.join('; '));
  return lines;
}
