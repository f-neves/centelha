// A conta na casca do site (tarefa 081, ADR 0009): o link "Entrar" do menu vira "Sair · nome" quando há
// sessão, e uma página que exige login (`<meta name="centelha-exige-login">`) manda para `entrar/` quem não tem.
//
// Código mínimo e sem o cliente do Supabase: ao abrir a página só lê o que a sessão deixou no `localStorage`, na
// chave e no formato do `supabase-js` do site atual (R26); não renova, não pergunta ao servidor e não confere a
// assinatura (quem decide o que a pessoa pode é o servidor, R22). O servidor só é chamado no clique em "Sair"
// (renovar a sessão, se vence em menos de 90 s, e avisar), feito aqui em JavaScript (tarefa 090) com o mesmo
// pedido e o mesmo desfecho do `signOut` do `supabase-js` do site atual. O cliente do pacote da conta
// (`centelha_conta`) só é baixado na página `entrar/` e nas telas de dados.
// Escrito em JavaScript, e não numa ilha do pacote comum, porque no pacote comum custava uns 3.400 B a mais com
// gzip em todas as páginas (medido na tarefa 081). É um arquivo à parte (`assets/account.js`, com `defer`),
// baixado uma vez e guardado pelo navegador; sem o Supabase configurado na página (os `<meta>`), não faz nada.
//
// O nome vem da sessão guardada (`user_metadata.nome`, o que o cadastro gravou; sem ele, a parte do e-mail
// antes do `@`). O site atual lê a tabela `profiles` a cada página (`perfilNome` do `lib/auth.ts`, com o mesmo
// e-mail antes do `@` como reserva); o `nome` do perfil nasce por gatilho do `user_metadata.nome` do cadastro.
//
// Marcas para a prova de hidratação: o link leva `data-conta="barra"` (o gerador) e, com sessão, ganha
// `data-sessao` (este script); a página que exige login leva `<meta name="centelha-exige-login">`.
(function () {
  // ---- As preferências de leitura (tarefa 105): `aplicarConfig` de src/lib/config-site.ts, com `aplicarCores` e
  // `cssDasCores` de src/lib/cores-site.ts. Fica antes de tudo, fora da guarda do Supabase, porque a página
  // `configuracoes/` a usa também sem conta (`window.centelhaAplicarConfig`). A primeira pintura não passa por
  // aqui: é o script do `<head>` (`head.js`), que espelha o script do `<head>` do site atual.
  var COLORS = ['bg', 'bg-soft', 'ink', 'ink-soft', 'link', 'panel', 'panel-2', 'panel-border', 'rule', 'accent',
    'on-accent', 'accent-strong', 'on-accent-strong', 'accent-soft', 'accent-texto', 'gold', 'perigo', 'perigo-bg',
    'on-perigo', 'ok'];
  var ARROW = { classico: 'accent-strong', escuro: 'accent', legivel: 'accent-strong' };
  // `paraHex`: `#rrggbb` minúsculo, ou '' se não for uma cor sólida
  var toHex = function (value) {
    var v = String(value || '').trim();
    var m = /^#([0-9a-f]{3})$/i.exec(v);
    if (m) return ('#' + m[1].split('').map(function (ch) { return ch + ch; }).join('')).toLowerCase();
    if (/^#[0-9a-f]{6}$/i.test(v)) return v.toLowerCase();
    m = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/i.exec(v);
    if (m) {
      return '#' + [1, 2, 3].map(function (i) {
        var h = Math.round(Number(m[i])).toString(16);
        return h.length < 2 ? '0' + h : h;
      }).join('');
    }
    return '';
  };
  var colorsCss = function (cores) {
    if (!cores) return '';
    var blocks = [];
    ['classico', 'escuro', 'legivel'].forEach(function (tm) {
      var t = cores[tm];
      if (!t) return;
      var lines = [];
      Object.keys(t).forEach(function (k) {
        if (COLORS.indexOf(k) >= 0 && toHex(t[k])) lines.push('--' + k + ':' + toHex(t[k]));
      });
      if (!lines.length) return;
      var arrow = t[ARROW[tm]];
      if (arrow && toHex(arrow)) {
        lines.push("--select-arrow:url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 6'%3E%3Cpath d='M1 1l4 4 4-4' fill='none' stroke='" + encodeURIComponent(toHex(arrow)) + "' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E\")");
      }
      blocks.push("html[data-theme='" + tm + "']{" + lines.join(';') + '}');
    });
    return blocks.join('\n');
  };
  var applyConfig = function (cfg) {
    cfg = cfg || {};
    var de = document.documentElement;
    var st = de.style;
    var put = function (n, v) { if (v == null) st.removeProperty(n); else st.setProperty(n, v); };
    put('--cfg-larg-texto', cfg.largTexto ? cfg.largTexto + 'rem' : null);
    put('--cfg-larg-tabela', cfg.largTabela === 0 ? 'var(--cfg-larg-texto, 46rem)' : cfg.largTabela ? cfg.largTabela + 'rem' : null);
    put('--cfg-larg-ficha', cfg.largFicha === 0 ? '200rem' : cfg.largFicha ? cfg.largFicha + 'rem' : null);
    put('--fs-corpo', cfg.fonteCorpo ? (cfg.fonteCorpo / 16) + 'rem' : null);
    put('--cfg-entrelinha', cfg.entrelinha ? String(cfg.entrelinha) : null);
    put('--cfg-margem', cfg.margem == null ? null : cfg.margem + 'rem');
    put('--deco-strength', cfg.decoForca == null ? null : String(cfg.decoForca));
    de.dataset.fundo = cfg.fundo === 'ficha' ? 'ficha' : 'site';
    if (cfg.paleta && cfg.paleta !== 'ouro') de.dataset.paleta = cfg.paleta; else delete de.dataset.paleta;
    if (cfg.colunas === 2) de.dataset.colunas = '2'; else delete de.dataset.colunas;
    if (cfg.justificar === false) de.dataset.justif = '0'; else delete de.dataset.justif;
    if (cfg.alinha === 'centro') de.dataset.alinha = 'centro'; else delete de.dataset.alinha;
    if (cfg.barra && cfg.barra !== 'fina') de.dataset.barra = cfg.barra; else delete de.dataset.barra;
    var css = colorsCss(cfg.cores);
    var tag = document.getElementById('cfg-cores');
    if (!css) {
      if (tag) tag.remove();
    } else {
      if (!tag) {
        tag = document.createElement('style');
        tag.id = 'cfg-cores';
        document.head.appendChild(tag);
      }
      tag.textContent = css;
    }
    if (cfg.tema) {
      de.dataset.theme = cfg.tema;
      try { localStorage.setItem('tema', cfg.tema); } catch (e) { /* sem armazenamento */ }
    }
  };
  window.centelhaAplicarConfig = applyConfig;

  var meta = function (name) {
    var e = document.querySelector('meta[name="' + name + '"]');
    return e ? e.getAttribute('content') : null;
  };
  var link = document.getElementById('auth-link');
  var url = meta('centelha-supabase-url');
  if (!link || !url) return;
  var base = link.getAttribute('data-base') || '/';
  var key;
  try {
    // a chave do `supabase-js`: sb-<primeira parte do nome do servidor>-auth-token
    key = 'sb-' + new URL(url).hostname.split('.')[0] + '-auth-token';
  } catch (e) {
    return;
  }
  var store = function () { try { return localStorage; } catch (e) { return null; } };
  var session = function () {
    var s = store();
    var raw = s && s.getItem(key);
    if (!raw) return null;
    try {
      var v = JSON.parse(raw);
      if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
      var has = function (k) { return Object.prototype.hasOwnProperty.call(v, k); };
      return has('access_token') && has('refresh_token') && has('expires_at') ? v : null;
    } catch (e) {
      return null;
    }
  };
  var text = function (v) { return typeof v === 'string' && v.trim() ? v.trim() : ''; };
  var nameOf = function (v) {
    var user = v.user && typeof v.user === 'object' ? v.user : {};
    var md = user.user_metadata && typeof user.user_metadata === 'object' ? user.user_metadata : {};
    return text(md.nome) || text(user.email).split('@')[0];
  };
  // ---- Sair: o `signOut` do `supabase-js` (`scope=global`), na ordem do cliente do pacote da conta -----------
  // 1. a sessão que está guardada; se falta menos de 90 s para vencer, tenta renovar antes (`getSession`);
  // 2. avisa o servidor (`POST /auth/v1/logout?scope=global`, com o token de acesso); 401, 403, 404 e a sessão que o
  //    servidor já não tem (`session_not_found`) valem como saída; qualquer outra falha, inclusive a da rede, não
  //    segura ninguém aqui;
  // 3. apaga a sessão daqui (a chave, o `-code-verifier` e o `-user`), aconteça o que acontecer com o aviso.
  // Se a renovação falha por causa da rede e o token de acesso já venceu, a sessão fica guardada e o link diz isso.
  var API_VERSION = '2024-01-01';
  var UNREACHABLE = 'Não deu para falar com o servidor, e a sessão continua neste aparelho. Tente sair de novo.';
  var anon = (meta('centelha-supabase-anon') || '').trim();
  var apiUrl = url.trim().replace(/\/+$/, '');
  var headers = function (bearer) {
    return {
      'Content-Type': 'application/json;charset=UTF-8',
      'Authorization': 'Bearer ' + bearer,
      'apikey': anon,
      'X-Supabase-Api-Version': API_VERSION,
    };
  };
  var removeSession = function () {
    var s = store();
    if (!s) return;
    [key, key + '-code-verifier', key + '-user'].forEach(function (k) {
      try { s.removeItem(k); } catch (err) { /* sem armazenamento: nada a apagar */ }
    });
  };
  // `handleError` do `auth-js`: 500 a 504 e 520 a 530 se repetem; as outras recusas, não
  var retryable = function (res) {
    return (res.status >= 500 && res.status <= 504) || (res.status >= 520 && res.status <= 530);
  };
  var truthy = function (v) { return !!v && v !== '0'; };
  var refresh = function (current) {
    return fetch(apiUrl + '/auth/v1/token?grant_type=refresh_token', {
      method: 'POST',
      headers: headers(anon),
      body: JSON.stringify({ refresh_token: current.refresh_token }),
    }).then(function (res) {
      if (!res.ok) return { fail: { retryable: retryable(res) } };
      return res.text().then(function (body) {
        var d;
        try { d = JSON.parse(body); } catch (err) { return { fail: { retryable: true } }; }
        if (!d || typeof d !== 'object' || Array.isArray(d) || !d.access_token || !d.refresh_token || !d.expires_in) {
          return { fail: { retryable: false } };
        }
        return { access: d.access_token };
      });
    }, function () { return { fail: { retryable: true } }; });
  };
  // toda falha do aviso (recusa, 401, 404, rede, `session_not_found`) apaga a sessão e sai
  var logout = function (access) {
    var done = function () { removeSession(); return ''; };
    return fetch(apiUrl + '/auth/v1/logout?scope=global', { method: 'POST', headers: headers(access) }).then(done, done);
  };
  var signOut = function () {
    var current = session();
    if (!current || !anon || !/^(https:\/\/|http:\/\/(localhost|127\.0\.0\.1)(:[0-9]+)?([\/?#]|$))/.test(apiUrl)) {
      removeSession();
      return Promise.resolve('');
    }
    if (typeof current.access_token !== 'string') {
      removeSession();
      return Promise.resolve('');
    }
    var now = Date.now();
    var at = truthy(current.expires_at) ? Number(current.expires_at) * 1000 : null;
    if (at === null || at - now >= 90000) return logout(current.access_token);
    if (typeof current.refresh_token !== 'string') return Promise.resolve('');
    return refresh(current).then(function (r) {
      if (r.access) return logout(r.access);
      if (at > now) return logout(current.access_token);
      if (r.fail.retryable) return UNREACHABLE;
      removeSession();
      return '';
    });
  };

  // ---- As preferências da conta (`sincronizarDaConta`, tarefa 105) ----------------------------------------------
  // Com sessão, baixa uma vez por aba (`sessionStorage`) o `profiles.config` de quem entrou, grava no cache local
  // (`gravarCache`: sem os nulos; vazio apaga a chave) e aplica. O cache já pintou a página antes; isto só corrige
  // o que veio de outro aparelho. Diferenças de propósito:
  // - o site atual pergunta ao servidor quem é (`getUser`) e renova a sessão vencida em toda página; aqui o `id`
  //   vem da sessão guardada, e com o token vencido (ou a menos de 10 s de vencer) não pede nada: renovar aqui e
  //   no pacote da conta ao mesmo tempo gastaria o mesmo refresh token duas vezes, e o servidor pode derrubar a
  //   sessão por reuso. A próxima página com o token bom sincroniza;
  // - o site atual baixa em toda página; aqui, uma vez por aba (a tarefa pede "uma vez ao abrir o site");
  // - o `config` que não é objeto é ignorado (o site atual espalhava um texto em letras, regra 9).
  var syncConfig = function (current) {
    var user = current.user && typeof current.user === 'object' ? current.user : {};
    var at = Number(current.expires_at) * 1000;
    if (typeof fetch !== 'function' || !anon || typeof user.id !== 'string' || typeof current.access_token !== 'string') return;
    if (!(at - Date.now() > 10000)) return;
    if (!/^(https:\/\/|http:\/\/(localhost|127\.0\.0\.1)(:[0-9]+)?([\/?#]|$))/.test(apiUrl)) return;
    // `configuracoes/` lê a conta pela própria tela (tarefa 121): a resposta daqui, chegando depois de o leitor
    // mexer, repintaria o valor antigo e o gravaria no cache. O site atual lia nos dois lugares (Base.astro:362)
    if (document.getElementById('cfg-conta')) return;
    var tab;
    try { tab = sessionStorage; } catch (e) { tab = null; }
    try { if (tab && tab.getItem('rs:config-conta') === user.id) return; } catch (e) { /* segue */ }
    fetch(apiUrl + '/rest/v1/profiles?select=config&id=eq.' + encodeURIComponent(user.id), {
      headers: { 'apikey': anon, 'Authorization': 'Bearer ' + current.access_token, 'Accept': 'application/json' },
    }).then(function (res) {
      if (!res.ok) return;
      return res.json().then(function (rows) {
        try { if (tab) tab.setItem('rs:config-conta', user.id); } catch (e) { /* segue */ }
        var cfg = Array.isArray(rows) && rows.length === 1 && rows[0] ? rows[0].config : null;
        if (!cfg || typeof cfg !== 'object' || Array.isArray(cfg)) return;
        var clean = {};
        Object.keys(cfg).forEach(function (k) { if (cfg[k] != null) clean[k] = cfg[k]; });
        var st = store();
        // o tema trocado pelos botões da barra (tarefa 123, `rs:config-tema`) ainda não subiu: fica o deste aparelho
        try {
          var mine = st && st.getItem('rs:config-tema') ? JSON.parse(st.getItem('centelha:config') || 'null') : null;
          if (mine && typeof mine.tema === 'string') clean.tema = mine.tema;
        } catch (e) { /* cache torto: vale o da conta */ }
        try {
          if (st && Object.keys(clean).length) st.setItem('centelha:config', JSON.stringify(clean));
          else if (st) st.removeItem('centelha:config');
        } catch (e) { /* modo privado */ }
        applyConfig(clean);
      });
    }).catch(function () { /* sem rede: o cache fica */ });
  };

  var label = link.querySelector('.auth-label');
  var s = session();
  if (s) {
    syncConfig(s);
    var name = nameOf(s);
    if (label) label.textContent = name ? 'Sair · ' + name : 'Sair';
    link.setAttribute('href', '#');
    link.setAttribute('data-sessao', '');
    // "Minha Conta" (tarefa 106): só com sessão, sem pedir nada ao servidor
    var account = document.getElementById('conta-link');
    if (account) account.hidden = false;
    link.addEventListener('click', function (e) {
      e.preventDefault();
      var before = label ? label.textContent : '';
      if (label) label.textContent = 'Saindo…';
      var fail = function (message) {
        if (label) label.textContent = before;
        link.setAttribute('title', message || 'Não foi possível sair. Tente de novo.');
      };
      signOut().then(
        function (message) { if (message) fail(message); else location.assign(base); },
        function () { fail(''); }
      );
    });
    return;
  }
  // A página da mesa sem o `?id=` não manda para a entrada: ela mesma avisa "Mesa não informada", com ou sem
  // sessão, como o `abrirMesa` do atual, que confere o id antes do login (tarefa 130).
  var noTable = document.getElementById('mesa-carregando') && !new URLSearchParams(location.search).get('id');
  if (meta('centelha-exige-login') !== null && !noTable) {
    // `entrar/?proximo=<a página>`, o caminho com a consulta, como o `exigirLogin` do site atual
    location.replace(base + 'entrar/?proximo=' + encodeURIComponent(location.pathname + location.search));
  }
})();
