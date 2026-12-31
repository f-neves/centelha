// A caixa que passa o dano do combate para a ficha, com o combate encerrado (ADR 0021, item 8).

const q = JSON.stringify;
const sheet = (n) => `00000000-0000-4000-9000-${String(n).padStart(12, '0')}`;
/** As duas peças da partida `cenario-vida`, cada uma de uma ficha. A 1 tem 4 agravado; a 3, 20 não letal e 15 letal. */
export const CARRY_OWN = [[1, 'Ana'], [3, 'Korg']].map(([peca, nome]) => ({ peca, nome, origem: 'ficha', ficha: sheet(peca), criatura: null, numeros: {} }));

const ANA = 'Ana: a ficha tem 2 letal; passar 4 agravado?';
const KORG = 'Korg: a ficha tem 0; passar 20 não letal e 15 letal?';

/** Do combate aberto: encerra, falha cada coisa por sua vez, passa os dois, reabre e encerra de novo. */
export async function checkCarry({ page, kit, mock, wait, problem }) {
  const { ev, until, press, state } = kit;
  const box = () => ev(page, "JSON.stringify((() => { const d = document.getElementById('mesa-passar-caixa'); return { aberta: d.open, linhas: [...d.querySelectorAll('li')].map((l) => l.textContent), marcadas: [...d.querySelectorAll('input')].map((i) => i.checked), fala: document.getElementById('mesa-passar-fala').textContent, foco: document.activeElement?.id }; })())").then(JSON.parse);
  const says = (text) => until(page, `document.getElementById('mesa-passar-fala').textContent === ${q(text)}`, 8000);
  const is = (what, got, want) => { if (q(got) !== q(want)) problem(`${what}: ${q(got)}, e não ${q(want)}`); };
  const button = () => ev(page, "!document.getElementById('mesa-passar').hidden");
  const mark = (name) => ev(page, `[...document.querySelectorAll('#mesa-passar-lista label')].find((l) => l.textContent.startsWith(${q(name)})).click()`);
  const closed = (on) => until(page, `document.getElementById('mesa-encerrado').hidden === ${!on}`, 10000);
  const end = async () => { await press(page, 'mesa-encerrar'); await press(page, 'mesa-encerrar-sim'); if (!(await closed(true))) problem('o combate não encerrou'); };
  const last = async () => (await state(page)).registro.at(-1);

  // a leitura das peças já voltou: os nomes são os da ficha
  await until(page, "document.getElementById('mesa-livres').textContent.includes('Ana') || document.body.textContent.includes('Korg')", 5000);
  mock.harms.set(sheet(1), { nao_letal: 0, letal: 2, agravado: 0 });
  if (await button()) problem('com o combate aberto, o botão de passar está à vista');

  // sem a tabela no banco, o combate encerra e a caixa diz o que houve
  mock.failHarmRead('tabela');
  await end();
  const gone = 'Não deu para ler o dano das fichas: o servidor ainda não guarda o dano nas fichas. Feche e abra esta lista para tentar de novo.';
  if (!(await says(gone))) problem(`sem a tabela: ${q(await box())}`);
  is('sem a tabela, a caixa', await box(), { aberta: true, linhas: [], marcadas: [], fala: gone, foco: 'mesa-passar-titulo' });
  await press(page, 'mesa-passar-sim');
  is('sem a tabela, as gravações', mock.harmCalls, []);
  await press(page, 'mesa-passar-nao');
  if ((await box()).aberta || !(await button())) problem('a caixa não fechou, ou o botão não ficou');

  // depois de encerrado, pelo botão: a lista, sem nada marcado
  await press(page, 'mesa-passar');
  if (!(await says(''))) problem(`a segunda leitura: ${q(await box())}`);
  is('a lista', await box(), { aberta: true, linhas: [ANA, KORG], marcadas: [false, false], fala: '', foco: 'mesa-passar-titulo' });
  await press(page, 'mesa-passar-sim');
  is('sem marcar', [(await box()).fala, mock.harmCalls.length], ['Marque pelo menos um personagem.', 0]);

  // o banco recusa a ficha da Ana, e a do Korg passa
  mock.failHarm(sheet(1), 'recusa');
  await mark('Ana');
  await mark('Korg');
  await press(page, 'mesa-passar-sim');
  const half = 'Passou para a ficha: Korg. Não passou: Ana (a ficha foi apagada, ou saiu desta mesa).';
  if (!(await says(half))) problem(`a recusa de uma: ${q(await box())}`);
  is('a lista com a que não passou', (({ linhas, marcadas }) => [linhas, marcadas])(await box()), [[ANA], [true]]);
  is('o registro', await last(), half);
  is('as gravações', [...mock.harmCalls].sort((a, b) => a.id.localeCompare(b.id)), [{ id: sheet(1), marks: { nao_letal: 0, letal: 0, agravado: 4 } }, { id: sheet(3), marks: { nao_letal: 20, letal: 15, agravado: 0 } }]);

  // a rede cai as duas vezes, e depois volta: só a da Ana sai de novo
  mock.failHarm(sheet(1), 'network');
  await press(page, 'mesa-passar-sim');
  if (!(await says('Não passou: Ana (sem conexão com a mesa).'))) problem(`a rede que cai: ${q(await box())}`);
  mock.failHarm(sheet(1), null);
  await press(page, 'mesa-passar-sim');
  if (!(await says('Passou para a ficha: Ana.'))) problem(`a rede que volta: ${q(await box())}`);
  is('a lista vazia', (await box()).linhas, []);
  is('os pedidos', mock.harmCalls.map((c) => c.id === sheet(1)).filter(Boolean).length, 4);
  is('o que as fichas têm', [mock.harms.get(sheet(1)), mock.harms.get(sheet(3))], [{ nao_letal: 0, letal: 0, agravado: 4 }, { nao_letal: 20, letal: 15, agravado: 0 }]);

  // aberta de novo, não há nada; reabrir some com o botão, e encerrar sem diferença não abre a caixa
  await press(page, 'mesa-passar-nao');
  await press(page, 'mesa-passar');
  if (!(await says('Nenhuma ficha tem dano diferente do deste combate.'))) problem(`sem diferença: ${q(await box())}`);
  await press(page, 'mesa-passar-nao');
  await press(page, 'mesa-encerrar');
  if (!(await closed(false)) || (await button())) problem('reaberto, o botão de passar ficou');
  const reads = mock.harmReads;
  await end();
  if (!(await wait(() => mock.harmReads === reads + 1))) problem('ao encerrar de novo, a lista não se leu');
  await new Promise((ok) => setTimeout(ok, 300));
  if ((await box()).aberta) problem('sem nada a passar, a caixa abriu sozinha');
  if (mock.calls.length || mock.problems.length) problem(`fora do contrato: ${q([mock.calls, mock.problems])}`);
  return `${mock.harmCalls.length} gravações`;
}
