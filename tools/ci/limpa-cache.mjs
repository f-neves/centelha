// Limpa o cache do Actions depois de um push no main (tarefa 067): de cada prefixo fica só a entrada mais nova
// do main, e sai também o que o main não usa há mais de dois dias (um prefixo velho, como o `v0-rust-verificar`
// depois da troca para `v1`). Os caches dos PRs não se mexem: o GitHub os apaga sozinho depois de sete dias sem uso.
//
// O prefixo é a chave sem os pedaços finais que mudam a cada commit (hashes hexadecimais e o sha):
//   v1-rust-verificar-Linux-x64-c2156ac8-efe66bce -> v1-rust-verificar-Linux-x64
//   tamanho-main-<sha>                             -> tamanho-main
//
//   GH_TOKEN=... GITHUB_REPOSITORY=dono/repo node tools/ci/limpa-cache.mjs [--simular]
//   node tools/ci/limpa-cache.mjs --autoteste
const DAY = 24 * 60 * 60 * 1000;
const MAX_IDLE = 2 * DAY;

/** O prefixo de uma chave: sem os pedaços finais só de hexadecimal (de 7 a 64 letras). */
export function prefixOf(key) {
  const parts = key.split('-');
  while (parts.length > 1 && /^[0-9a-f]{7,64}$/.test(parts[parts.length - 1])) parts.pop();
  return parts.join('-');
}

/** Quais entradas apagar: no main, todas menos a mais nova de cada prefixo, e as sem uso há mais de `MAX_IDLE`. */
export function plan(caches, now = Date.now()) {
  const main = caches.filter((c) => c.ref === 'refs/heads/main');
  const groups = new Map();
  for (const c of main) {
    const p = prefixOf(c.key);
    if (!groups.has(p)) groups.set(p, []);
    groups.get(p).push(c);
  }
  const drop = [];
  for (const list of groups.values()) {
    list.sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));
    list.forEach((c, i) => {
      if (i > 0) drop.push({ ...c, motivo: 'há uma mais nova do mesmo prefixo' });
      else if (now - Date.parse(c.last_accessed_at) > MAX_IDLE) drop.push({ ...c, motivo: 'sem uso há mais de dois dias' });
    });
  }
  return drop;
}

const gb = (n) => (n / 1024 ** 3).toFixed(2) + ' GB';

if (process.argv.includes('--autoteste')) {
  const now = Date.parse('2026-12-08T00:00:00Z');
  const c = (key, ref, created, used = created) => ({ id: key, key, ref, created_at: created, last_accessed_at: used, size_in_bytes: 1 });
  const caches = [
    c('v1-rust-verificar-Linux-x64-c2156ac8-efe66bce', 'refs/heads/main', '2026-12-07T23:00:00Z'),
    c('v1-rust-verificar-Linux-x64-c2156ac8-230528f1', 'refs/heads/main', '2026-12-07T16:00:00Z'),
    c('v0-rust-verificar-Linux-x64-c2156ac8-0d441402', 'refs/heads/main', '2026-12-04T20:00:00Z'),
    c('tamanho-main-0123456789abcdef0123456789abcdef01234567', 'refs/heads/main', '2026-12-07T22:00:00Z'),
    c('tamanho-main-fedcba9876543210fedcba9876543210fedcba98', 'refs/heads/main', '2026-12-07T21:00:00Z'),
    c('ferramentas-Linux-b64ae3c4ce68ebc916d0b3abb430b1063423839a0495136cfb1648497a314c87', 'refs/pull/9/merge', '2026-12-01T00:00:00Z'),
  ];
  const keys = plan(caches, now).map((d) => d.key).sort();
  const want = ['tamanho-main-fedcba9876543210fedcba9876543210fedcba98', 'v0-rust-verificar-Linux-x64-c2156ac8-0d441402', 'v1-rust-verificar-Linux-x64-c2156ac8-230528f1'].sort();
  const problems = [];
  if (JSON.stringify(keys) !== JSON.stringify(want)) problems.push(`apagaria ${JSON.stringify(keys)} em vez de ${JSON.stringify(want)}`);
  if (prefixOf('v0-rust-site-Linux-x64-89ce86bf-efe66bce') !== 'v0-rust-site-Linux-x64') problems.push('prefixo do rust-cache');
  if (prefixOf('capturas-main-0123456789abcdef0123456789abcdef01234567') !== 'capturas-main') problems.push('prefixo do capturas-main');
  if (problems.length) { for (const p of problems) console.error(`FALHA ${p}`); process.exit(1); }
  console.log('ok: limpa-cache, autoteste');
} else {
  const simulate = process.argv.includes('--simular');
  const repo = process.env.GITHUB_REPOSITORY;
  const token = process.env.GH_TOKEN;
  if (!repo || !token) throw new Error('faltam GITHUB_REPOSITORY e GH_TOKEN');
  const api = (path, init = {}) => fetch(`https://api.github.com/repos/${repo}${path}`, { ...init, headers: { authorization: `Bearer ${token}`, accept: 'application/vnd.github+json', 'x-github-api-version': '2022-11-28' } });
  const all = [];
  for (let page = 1; ; page++) {
    const r = await api(`/actions/caches?per_page=100&page=${page}`);
    if (!r.ok) throw new Error(`lista dos caches: HTTP ${r.status}`);
    const { actions_caches: list } = await r.json();
    all.push(...list);
    if (list.length < 100) break;
  }
  const total = all.reduce((n, c) => n + c.size_in_bytes, 0);
  const drop = plan(all);
  const freed = drop.reduce((n, c) => n + c.size_in_bytes, 0);
  console.log(`antes: ${all.length} caches, ${gb(total)}`);
  for (const d of drop) console.log(`${simulate ? 'apagaria' : 'apaga'} ${d.key} (${gb(d.size_in_bytes)}, ${d.motivo})`);
  let failed = 0;
  if (!simulate) {
    for (const d of drop) {
      const r = await api(`/actions/caches/${d.id}`, { method: 'DELETE' });
      // 404: outro run do main já apagou
      if (!r.ok && r.status !== 404) { failed++; console.log(`não apagou ${d.key}: HTTP ${r.status}`); }
    }
  }
  console.log(`${simulate ? 'depois (simulado)' : 'depois'}: ${all.length - drop.length} caches, ${gb(total - freed)}`);
  for (const c of all.filter((x) => !drop.includes(x) && !drop.some((d) => d.id === x.id))) console.log(`fica ${c.key} (${c.ref}, ${gb(c.size_in_bytes)})`);
  if (failed) process.exit(1);
}
