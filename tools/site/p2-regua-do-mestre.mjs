// A régua do Mestre no tabuleiro: o lado do ataque, o alcance e a cobertura de quem está sob o ponteiro, e as três áreas. Os
// textos são os da demonstração, e dizem de que alcance falam (o teste nativo `the_gauge_says_on_the_table_what_it_says_in_the_demo` compara os dois, par a
// par). Aqui: a tela diz o que o motor lê, e nenhum clique com a ferramenta ligada manda nada.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const q = JSON.stringify;
const TOOLS = ['mesa-area-explosao', 'mesa-area-leque', 'mesa-area-linha'];
/** O raio da base das peças do combate de teste, em cm. Na demonstração são 50. */
const BASE = 25;

/** `kit`: os `masterGestures`. O combate está no passo 4: as peças 1, 2 e 3, todas de frente para a direita, fora da luta. */
export async function checkGauge({ page, kit, problem }) {
  const { ev, frame, hover, point, press, seek, settle, state, tap } = kit;
  const send = async (id, to) => {
    await ev(page, `centelhaMesa.mandar(${q(q({ v: 1, tipo: 'reposicionar', peca: id, destino: to }))})`);
    await settle(page);
    const at = (await state(page)).pecas.find((p) => p.id === id)?.pos;
    if (q(at) !== q(to)) problem(`a peça ${id} não foi para ${to}: está em ${at}`);
  };
  const ruler = () => ev(page, "(() => { const r = document.getElementById('mesa-regua'); return r.hidden ? null : r.dataset.nome; })()");
  const pressed = () => ev(page, `${q(TOOLS)}.map((id) => document.getElementById(id).getAttribute('aria-pressed') === 'true')`);
  const box = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.x, r.y, r.width, r.height].join(); })()");
  const photo = async (name) => {
    if (!process.env.FOTOS) return;
    await ev(page, 'new Promise((ok) => setTimeout(ok, 400))');
    writeFileSync(join(process.env.FOTOS, `regua-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };
  const over = async (id) => {
    const at = await seek(page, `peca(${id})`, (s) => s.sob === id);
    if (!at) problem(`a peça ${id} não ficou sob o ponteiro`);
    return at;
  };
  const floor = async ([x, y]) => {
    const at = await seek(page, `tela(${x}, ${y})`, (s) => s.sob === null && s.muro === null);
    if (!at) problem(`o chão em (${x}, ${y}) não ficou sob o ponteiro`);
    return at;
  };

  await send(1, [200, 300]);
  await send(3, [350, 300]);
  await send(2, [350, 450]);
  const quiet = (s) => q([s.intencoes, s.pedidos, s.registro, s.hash, s.seq, s.tick, s.ordens, s.passagens]);

  // o golpe: quem ataca, o alvo e o que a régua diz
  const strikes = [
    ['costas', 1, 3, 'ataque pelas costas · alcança com o alcance da peça (1,00 m) · sem cobertura'],
    ['flanco', 2, 3, 'ataque pelo flanco · alcança com o alcance da peça (1,00 m) · sem cobertura'],
    ['frente', 3, 1, 'ataque pela frente · alcança com o alcance da peça (1,00 m) · sem cobertura'],
  ];
  const strike = async ([name, from, to, want]) => {
    if (!(await kit.choose(page, from))) return;
    const was = quiet(await state(page));
    if (!(await over(to))) return;
    const s = await state(page);
    if (s.golpe?.texto !== want || (await ruler()) !== want) problem(`${name}, da peça ${from} na ${to}: a tela diz ${q(s.golpe)} e a régua ${q(await ruler())}, e o esperado é ${q(want)}`);
    if (quiet(s) !== was) problem(`${name}: apontar a peça mudou o combate`);
    await photo(name);
  };
  for (const s of strikes) await strike(s);
  // a peça 3 no caminho cobre em parte; o muro tapa tudo
  await send(2, [450, 300]);
  await strike(['cobertura', 2, 1, 'ataque pela frente · não alcança com o alcance da peça (1,00 m) · cobertura parcial']);
  // com o arco no formulário, a régua fala da Efetiva dele; sem arma, volta ao alcance da peça
  // (o formulário é de quem está na luta)
  await ev(page, `centelhaMesa.mandar(${q(q({ v: 1, tipo: 'iniciativa', rolagens: [{ peca: 2, iniciativa: 12, d6: 6 }] }))})`);
  await settle(page);
  const arm = async (name) => {
    if (!(await kit.choose(page, 2))) return;
    const found = await ev(page, `(() => { const s = document.getElementById('mesa-acao-qual'), o = ${name ? `[...s.options].find((o) => o.textContent.startsWith(${q(name)}))` : 's.options[0]'}; if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    if (!found) problem(`o formulário da peça 2 não tem ${name}`);
    if (await ev(page, "!!document.getElementById('mesa-acao-declarar').closest('[hidden]')")) problem('o formulário da peça 2 está fechado: ela não entrou na luta');
  };
  await arm('Arco Curto');
  await strike(['arco', 2, 1, 'ataque pela frente · Arco Curto: dentro da Efetiva (30,00 m) · cobertura parcial']);
  await arm('');
  await send(2, [700, 300]);
  await strike(['muro', 2, 1, 'ataque pela frente · não alcança com o alcance da peça (1,00 m) · cobertura total']);
  await send(2, [350, 450]);

  // as áreas, lançadas pela peça 1
  if (!(await kit.choose(page, 1))) return;
  const place = await box();
  const before = quiet(await state(page));
  // a peça de jogador leva o nome dele
  const whole = (n) => `${{ 1: 'Ana', 2: 'Beto' }[n] ?? `Peça ${n}`} inteiro (100% à vista)`;
  const areas = [
    [0, 'explosao', [300, 520], [1, 2, 3], `explosão de 3 m: ${[1, 2, 3].map(whole).join(' · ')}`],
    [1, 'leque', [460, 300], [3], `leque de 6 m: ${whole(3)} (da frente de quem lança)`],
    [2, 'linha', [460, 300], [3], `linha de 10 m: ${whole(3)} (da frente de quem lança)`],
  ];
  for (const [i, kind, aim, caught, text] of areas) {
    await press(page, TOOLS[i]);
    if (q(await pressed()) !== q(TOOLS.map((_, k) => k === i))) problem(`${kind}: os botões ligados são ${q(await pressed())}`);
    const at = await floor(aim);
    if (!at) continue;
    const s = await state(page);
    const ids = s.area?.pega.map(([k]) => s.pecas[k].id);
    if (s.armado !== kind || s.area?.tipo !== kind || s.area.desenho !== 1 || q(ids) !== q(caught)) problem(`${kind}: a área é ${q(s.area)}, e devia pegar ${q(caught)}`);
    if (s.area?.texto !== text || (await ruler()) !== text) problem(`${kind}: a régua diz ${q(await ruler())}, e o esperado é ${q(text)}`);
    const [x, y] = s.area?.origem ?? [0, 0];
    const from = kind === 'explosao' ? Math.hypot(x - aim[0], y - aim[1]) : Math.abs(Math.hypot(x - 200, y - 300) - BASE);
    if (from > (kind === 'explosao' ? 12 : 1.5)) problem(`${kind}: a área nasce em ${q([x, y])}`);
    if (s.previa || s.rota) problem(`${kind}: com a ferramenta, a régua ainda fala de um gesto: ${q([s.previa, s.rota])}`);
    await photo(kind);
    // o clique no chão e na porta, e o botão da direita, não mandam nada; o da direita só desliga a ferramenta
    await tap(page, at);
    const door = await seek(page, 'muro(1)', (now) => now.sob === null);
    if (door) await tap(page, door);
    if ((await state(page)).armado !== kind) problem(`${kind}: o clique desligou a ferramenta`);
    if (quiet(await state(page)) !== before) problem(`${kind}: com a ferramenta ligada, o clique mudou o combate`);
  }
  // a mesa muda com o ponteiro parado: a área também
  const still = await floor([460, 300]);
  if (still) {
    await send(3, [350, 700]);
    await frame(page);
    const s = await state(page);
    if (q(s.area?.pega) !== '[]' || s.area.texto !== 'linha de 10 m: não pega ninguém (da frente de quem lança)') problem(`a peça 3 saiu da linha, e a área ainda é ${q(s.area)}`);
  }
  // com a ferramenta ligada, o clique na peça a escolhe: é ela que lança
  const other = await over(2);
  if (other) {
    await tap(page, other);
    const s = await state(page);
    if (s.escolhida !== 2 || s.armado !== 'linha') problem(`o clique na peça 2 com a Linha ligada: escolhida ${s.escolhida}, armado ${s.armado}`);
  }
  // Esc desliga só a ferramenta, e o segundo clique no botão também
  await kit.escape(page);
  let s = await state(page);
  if (s.area !== null || s.armado !== null || s.escolhida !== 2 || (await pressed()).includes(true)) problem(`depois do Esc: ${q([s.area, s.armado, s.escolhida, await pressed()])}`);
  await press(page, TOOLS[0]);
  await press(page, TOOLS[0]);
  await frame(page);
  s = await state(page);
  if (s.area !== null || s.armado !== null) problem(`o segundo clique não desligou a Explosão: ${q([s.area, s.armado])}`);
  const focus = await ev(page, 'document.activeElement?.id ?? null');
  if (['mesa-tick', 'mesa-desfazer', 'mesa-refazer', 'mesa-tirar'].includes(focus)) problem(`o foco foi sozinho para ${focus}`);
  if ((await box()) !== place) problem(`as ferramentas tiraram o tabuleiro do lugar: ${place} e ${await box()}`);
  // sem a ferramenta, a régua volta a falar do caminho
  const free = await point(page, 'tela(200, 600)');
  if (free && !(await hover(page, free)).previa) problem('sem a ferramenta, a régua não voltou a dizer o caminho');
}
