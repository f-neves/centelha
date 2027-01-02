//! Os sete programas (GLSL ES 3.00). O bloco `Cena` (std140, só `mat4` e `vec4`) chega por um buffer de
//! uniformes, atualizado com um `bufferSubData` por quadro. Texturas em unidades fixas: 0 o mapa, 1 a matriz das
//! ilustrações, 2 a névoa (no vermelho) com o terreno difícil (no verde).

/// O começo de todo shader: a versão, a precisão e o bloco da cena.
const HEAD: &str = "#version 300 es
precision highp float;
precision mediump sampler2DArray;
layout(std140) uniform Cena {
  mat4 u_vp;
  vec4 u_right;
  vec4 u_map;
  vec4 u_card;
  vec4 u_soil[4];
  vec4 u_eye;
};
uniform sampler2D u_fog;
// no combate do jogador (u_map.w), só o chão escurece: as paredes e as portas ficam à vista
float fogv(vec2 xz) {
  if (u_map.w > 0.5) return 1.0;
  float n = texture(u_fog, xz * u_map.xy).r;
  float seen = smoothstep(0.20, 0.35, n);
  float now = smoothstep(0.65, 0.85, n);
  return mix(0.14, mix(0.45, 1.0, now), seen);
}
";

/// O código inteiro de um shader: o começo comum e o corpo.
pub(crate) fn source(body: &str) -> String {
    let mut s = String::with_capacity(HEAD.len() + body.len());
    s.push_str(HEAD);
    s.push_str(body);
    s
}

pub(crate) const FLOOR_VS: &str = "
layout(location = 0) in vec3 a_pos;
out vec3 v_w;
void main() {
  v_w = a_pos;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}
";

/// O chão. `u_soil` traz as tintas do lugar ([`crate::place::Soil::packed`]); com o primeiro `w` em 0, não há lugar. A cor sai
/// da posição, da altura e do terreno difícil, que a tela já desenha.
pub(crate) const FLOOR_FS: &str = "
uniform sampler2D u_mapt;
in vec3 v_w;
out vec4 o;
float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
// 1 na junta entre pedras do tamanho s, em fiadas desencontradas; px é o lado do pixel, em metros
float joint(vec2 p, vec2 s, float px) {
  float row = floor(p.y / s.y);
  vec2 q = vec2(fract(p.x / s.x + 0.5 * mod(row, 2.0)), fract(p.y / s.y));
  vec2 d = min(q, 1.0 - q) * s;
  return 1.0 - smoothstep(0.015, 0.02 + px, min(d.x, d.y));
}
void main() {
  vec3 base = vec3(0.36, 0.34, 0.28);
  vec3 c = u_map.z > 0.5 ? texture(u_mapt, v_w.xz * u_map.xy).rgb : base;
  // O terreno difícil: um tom de barro com listras finas, para o caminho em outra cor se ler por cima.
  float hard = smoothstep(0.45, 0.55, texture(u_fog, v_w.xz * u_map.xy).g);
  float px = max(length(dFdx(v_w.xz)), length(dFdy(v_w.xz)));
  bool place = u_soil[0].w > 0.5 && u_map.z < 0.5;
  float grain = 1.0;
  if (place) {
    c = mix(u_soil[0].rgb, u_soil[2].rgb, smoothstep(1.02, 1.08, v_w.y));
    // de longe o grão e as juntas somem antes de tremer
    float n = 0.6 * noise(v_w.xz * 1.3) + 0.4 * noise(v_w.xz * 6.0) * (1.0 - smoothstep(0.05, 0.15, px)) + 0.2 * smoothstep(0.05, 0.15, px);
    grain = 1.0 + u_soil[1].w * (2.0 * n - 1.0);
    if (u_soil[0].w > 1.5) {
      vec2 size = u_soil[0].w > 2.5 ? vec2(1.5, 0.75) : vec2(0.5, 0.3);
      grain *= 1.0 - u_soil[2].w * joint(v_w.xz, size, px) * (1.0 - hard) * (1.0 - smoothstep(0.1, 0.25, px / size.y));
    }
  }
  c *= 1.0 + v_w.y * 0.10;
  float stripe = step(0.5, fract((v_w.x + v_w.z) * 3.0));
  vec3 rough = c * vec3(0.78, 0.62, 0.42);
  if (place) rough = mix(u_soil[3].rgb, u_soil[1].rgb, smoothstep(-0.8, -0.6, v_w.y)) * (1.0 + v_w.y * 0.10);
  c = mix(c, rough, hard * (0.55 + 0.25 * stripe)) * grain;
  c *= fogv(v_w.xz);
  // o chão que o grupo nunca viu: uma cor só, sem mapa, sem altura e sem barro
  if (u_map.w > 0.5) c = mix(vec3(0.15, 0.145, 0.14), c, smoothstep(0.35, 0.65, texture(u_fog, v_w.xz * u_map.xy).r));
  o = vec4(c, 1.0);
}
";

pub(crate) const WALL_VS: &str = "
layout(location = 0) in vec4 a_pos;
out vec3 v_w;
out float v_light;
flat out int v_look;
void main() {
  v_w = a_pos.xyz;
  float k = floor(a_pos.w * 0.5);
  v_look = int(k);
  v_light = a_pos.w - 2.0 * k;
  gl_Position = u_vp * vec4(a_pos.xyz, 1.0);
}
";

pub(crate) const WALL_FS: &str = "
in vec3 v_w;
in float v_light;
flat in int v_look;
out vec4 o;
void main() {
  // pedra; porta fechada e aberta (madeira, a aberta mais clara); janela (vidro); porta secreta, marcada no modo Mestre
  vec3 c = vec3(0.58, 0.55, 0.50);
  if (v_look == 1) c = vec3(0.52, 0.34, 0.18);
  else if (v_look == 2) c = vec3(0.70, 0.50, 0.28);
  else if (v_look == 3) c = vec3(0.45, 0.66, 0.78);
  else if (v_look == 4) c = mix(vec3(0.58, 0.55, 0.50), vec3(0.75, 0.20, 0.55), 0.5 + 0.5 * step(0.5, fract(v_w.y * 2.5)));
  // os objetos: madeira, escombros (com falhas), e o que o jogador só lembra, um pixel sim, um não
  else if (v_look == 6) c = vec3(0.60, 0.42, 0.24);
  else if (v_look == 7) c = mix(vec3(0.30, 0.22, 0.15), vec3(0.50, 0.37, 0.24), step(0.5, fract((v_w.x * 1.3 + v_w.z) * 5.0)));
  else if (v_look == 8) {
    if (mod(floor(gl_FragCoord.x) + floor(gl_FragCoord.y), 2.0) < 1.0) discard;
    c = vec3(0.55, 0.53, 0.50);
  }
  // a casca do tronco, com os sulcos, e o corte claro em cima
  else if (v_look == 9) c = v_light > 0.99 ? vec3(0.60, 0.47, 0.31) : mix(vec3(0.46, 0.35, 0.24), vec3(0.33, 0.24, 0.16), step(0.6, fract((v_w.x * 1.7 + v_w.z) * 4.0)));
  // a parte do muro que subiu para alguém estar nela: um pixel em cada quatro
  else if (v_look == 10) {
    if (mod(floor(gl_FragCoord.x), 2.0) + mod(floor(gl_FragCoord.y), 2.0) > 0.5) discard;
    c = vec3(0.80, 0.78, 0.72);
  }
  // a moldura da porta que recebe o clique: a cor do contorno da peça, sem luz nem névoa
  o = vec4(v_look == 5 ? vec3(0.96, 0.96, 0.92) : c * v_light * fogv(v_w.xz), 1.0);
}
";

/// O cartão em pé, que gira só no eixo vertical; o de quem está na parede ou no teto sai dali (`i_out`) e gira em volta do corpo,
/// pela conta de [`crate::perch::Perch`]. `u_grow` abre o quadrilátero para o contorno.
pub(crate) const CARD_VS: &str = "
layout(location = 0) in vec2 a_c;
layout(location = 1) in vec3 i_pos;
layout(location = 2) in vec2 i_size;
layout(location = 3) in vec3 i_lsr;
layout(location = 4) in vec4 i_out;
uniform float u_grow;
out vec2 v_l;
out vec2 v_size;
flat out vec3 v_lsr;
out float v_fog;
flat out float v_hid;
flat out float v_out;
void main() {
  vec2 size = i_size + vec2(2.0 * u_grow);
  vec3 r = vec3(u_right.x, 0.0, u_right.z);
  vec3 base = i_pos;
  vec3 up = vec3(0.0, 1.0, 0.0);
  if (dot(i_out.xyz, i_out.xyz) > 0.5) {
    up = i_out.xyz;
    vec3 side = cross(up, u_eye.xyz - i_pos);
    float len = length(side);
    if (len > 0.01) r = side / len;
    base.y = max(base.y, i_out.w + 0.5 * i_size.x * abs(r.y));
  }
  vec3 p = base + r * (a_c.x * size.x) + up * (a_c.y * size.y - u_grow);
  v_l = vec2((a_c.x + 0.5) * size.x - u_grow, a_c.y * size.y - u_grow);
  v_size = i_size;
  // o estado da desmaiada vem somado de 8, e o da escondida, de 4
  v_out = step(7.5, i_lsr.y);
  float st = i_lsr.y - 8.0 * v_out;
  v_hid = step(3.5, st);
  v_lsr = vec3(i_lsr.x, st - 4.0 * v_hid, i_lsr.z);
  v_fog = max(fogv(i_pos.xz + i_out.xz * 0.25), 0.3);
  gl_Position = u_vp * vec4(p, 1.0);
}
";

/// O cartão: a moldura e, dentro dela, a ilustração inteira (a camada guarda a imagem esticada num quadrado; o
/// tamanho do cartão desfaz o esticamento). Opaco: sem ordenar nada.
pub(crate) const CARD_FS: &str = "
uniform sampler2DArray u_art;
in vec2 v_l;
in vec2 v_size;
flat in vec3 v_lsr;
in float v_fog;
flat in float v_hid;
flat in float v_out;
out vec4 o;
void main() {
  // a escondida se desenha um pixel sim, um não: deixa ver o que está atrás, sem ordenar nada
  if (v_hid > 0.5 && mod(floor(gl_FragCoord.x) + floor(gl_FragCoord.y), 2.0) > 0.5) discard;
  float f = u_card.x;
  vec2 q = (v_l - f) / (v_size - 2.0 * f);
  vec3 parch = vec3(0.87, 0.81, 0.67);
  vec3 frame = v_lsr.y > 1.5 ? vec3(0.93, 0.74, 0.28) : (v_lsr.y > 0.5 ? vec3(0.78, 0.68, 0.46) : vec3(0.29, 0.21, 0.13));
  vec3 c = frame;
  if (q.x >= 0.0 && q.x <= 1.0 && q.y >= 0.0 && q.y <= 1.0) {
    if (v_lsr.z > 0.5) {
      vec4 t = texture(u_art, vec3(q.x, 1.0 - q.y, v_lsr.x));
      c = t.rgb + parch * (1.0 - t.a);
    } else {
      c = parch * 0.82;
    }
    // a desmaiada, em cinza: a moldura segue dizendo quem está escolhida
    if (v_out > 0.5) c = vec3(dot(c, vec3(0.30, 0.59, 0.11)) * 0.75);
  }
  o = vec4(c * v_fog, 1.0);
}
";

/// O contorno: o quadrilátero aberto, sem o miolo (o cartão fica por cima, inteiro).
pub(crate) const OUTLINE_FS: &str = "
in vec2 v_l;
in vec2 v_size;
flat in vec3 v_lsr;
in float v_fog;
out vec4 o;
void main() {
  if (v_l.x >= 0.0 && v_l.x <= v_size.x && v_l.y >= 0.0 && v_l.y <= v_size.y) discard;
  o = vec4(v_lsr.y > 1.5 ? vec3(1.0, 0.84, 0.30) : vec3(0.96, 0.96, 0.92), 1.0);
}
";

/// As áreas: a malha do chão de novo; cada ponto vê se está dentro de uma das formas (círculo, leque ou faixa).
/// É só o desenho: quem a área pega, e com que faixa, sai do `fraction_seen` do motor, com o `Sight` dos muros que
/// tapam (o desenho não corta a forma no muro).
pub(crate) const AREA_FS: &str = "
uniform vec4 u_a[4];
uniform vec4 u_b[4];
uniform int u_n;
in vec3 v_w;
out vec4 o;
void main() {
  vec4 acc = vec4(0.0);
  for (int i = 0; i < 4; i++) {
    if (i >= u_n) break;
    vec4 a = u_a[i];
    vec4 b = u_b[i];
    vec2 v = v_w.xz - a.yz;
    float d = length(v);
    bool inside;
    float edge;
    vec3 col;
    if (a.x < 0.5) {
      inside = d <= a.w;
      edge = smoothstep(a.w - 0.10, a.w, d);
      col = vec3(0.98, 0.47, 0.16);
    } else if (a.x > 1.5) {
      float t = dot(v, b.xy);
      float s = abs(v.x * b.y - v.y * b.x);
      inside = t >= 0.0 && t <= a.w && s <= b.z;
      edge = max(smoothstep(b.z - 0.08, b.z, s), smoothstep(a.w - 0.08, a.w, t));
      col = vec3(0.30, 0.80, 0.98);
    } else {
      float c = d > 0.0 ? dot(v / d, b.xy) : 1.0;
      inside = d <= a.w && c >= b.z;
      edge = max(smoothstep(a.w - 0.10, a.w, d), 1.0 - smoothstep(b.z, b.z + 0.012, c));
      col = vec3(0.62, 0.40, 0.98);
    }
    if (inside) {
      float alpha = mix(0.26, 0.75, edge);
      acc = vec4(col * alpha + acc.rgb * (1.0 - alpha), alpha + acc.a * (1.0 - alpha));
    }
  }
  if (acc.a <= 0.0) discard;
  o = vec4(acc.rgb / acc.a, acc.a);
}
";

/// O anel com a sombra: um quadrilátero deitado por peça, inclinado como a rampa. `i_fs` é a frente (x, z) com
/// comprimento 1 e o estado; o raio do anel vem de `u_card.y`. Na parede e no teto
/// (`i_out` de comprimento 1) ele fica no plano do apoio. O estado 128 é só a sombra de quem está lá, no chão, e o 129, o fio até
/// ela, da altura que vem em `i_out.y`.
pub(crate) const RING_VS: &str = "
layout(location = 0) in vec2 a_c;
layout(location = 1) in vec3 i_pos;
layout(location = 2) in vec3 i_fs;
layout(location = 3) in vec2 i_slope;
layout(location = 4) in vec4 i_out;
out vec2 v_uv;
flat out vec2 v_face;
flat out float v_state;
flat out float v_shade;
void main() {
  vec2 off = a_c * u_card.y * 1.3;
  v_uv = a_c * 1.3;
  v_face = i_fs.xy;
  v_state = i_fs.z;
  vec3 p = i_pos + vec3(off.x, dot(off, i_slope) + 0.03, off.y);
  // no teto não há o que escurecer, e a mancha cairia por cima da figura
  v_shade = i_out.y < -0.5 ? 0.0 : 0.38;
  if (i_fs.z > 128.5) {
    v_uv = vec2(a_c.x, (a_c.y * 0.5 + 0.5) * i_out.y);
    p = i_pos + vec3(u_right.x, 0.0, u_right.z) * (a_c.x * 0.02) + vec3(0.0, v_uv.y, 0.0);
    // por trás de quem está de pé embaixo
    p.xz -= normalize(u_eye.xz - i_pos.xz) * 0.06;
  } else if (i_out.y < -0.5) {
    p = i_pos + vec3(off.x, -0.03, off.y);
  } else if (dot(i_out.xz, i_out.xz) > 0.5) {
    p = i_pos + vec3(-i_out.z, 0.0, i_out.x) * off.x + vec3(0.0, off.y, 0.0) + i_out.xyz * 0.03;
  }
  gl_Position = u_vp * vec4(p, 1.0);
}
";

/// A sombra em mancha no meio e o anel com a frente, os dois flancos e as costas (90° cada, CB1). O setor sai da
/// mesma conta do `attack_side` do motor, sem ângulo: com `d` o produto escalar da frente com o ponto e `c` o
/// módulo do vetorial, frente com `d >= c`, costas com `-d > c` (no empate, o lado melhor para quem defende, CB2);
/// `mesh::ring_sector` repete a conta e o teste a confere contra o motor. O estado traz também o setor marcado (o
/// lado do ataque contra a peça sob o ponteiro): `estado + 4 · (1 + setor)`; a escondida soma 64.
pub(crate) const RING_FS: &str = "
in vec2 v_uv;
flat in vec2 v_face;
flat in float v_state;
flat in float v_shade;
out vec4 o;
void main() {
  // o fio de quem está na parede ou no teto, tracejado de 25 em 25 cm
  if (v_state > 128.5) {
    if (fract(v_uv.y * 4.0) > 0.6) discard;
    o = vec4(0.98, 0.93, 0.70, 0.85);
    return;
  }
  float r = length(v_uv);
  if (r > 1.3) discard;
  // e a sombra dele, com a borda tracejada
  if (v_state > 127.5) {
    float rim = smoothstep(0.90, 0.94, r) * (1.0 - smoothstep(0.98, 1.02, r)) * step(0.4, fract(atan(v_uv.y, v_uv.x) * 1.9098593));
    float dark = 0.5 * (1.0 - smoothstep(0.5, 1.0, r));
    float a = max(rim * 0.85, dark);
    if (a <= 0.003) discard;
    o = vec4(vec3(0.98, 0.93, 0.70) * rim, a);
    return;
  }
  float shadow = v_shade * (1.0 - smoothstep(0.25, 1.15, r));
  float hid = step(63.5, v_state);
  float all = v_state - 64.0 * hid;
  float bandv = floor(all / 16.0 + 0.001);
  float rest = all - 16.0 * bandv;
  float mark = floor(rest / 4.0 + 0.01) - 1.0;
  float st = rest - 4.0 * floor(rest / 4.0 + 0.01);
  float d = dot(v_face, v_uv);
  float c = abs(v_face.x * v_uv.y - v_face.y * v_uv.x);
  float side = d >= c ? 0.0 : (-d > c ? 2.0 : 1.0);
  vec3 col = side < 0.5 ? vec3(0.96, 0.80, 0.30) : (side > 1.5 ? vec3(0.86, 0.26, 0.20) : vec3(0.55, 0.72, 0.96));
  float seam = 1.0 - smoothstep(0.0, 0.035, abs(abs(d) - c) / max(r, 0.001));
  col *= 1.0 - 0.6 * seam;
  bool marked = mark > -0.5 && abs(side - mark) < 0.5;
  float inner = marked ? 0.70 : 0.84;
  float band = smoothstep(inner, inner + 0.04, r) * (1.0 - smoothstep(0.98, 1.02, r));
  if (marked) col = mix(col, vec3(1.0), 0.35);
  float ring = band * (marked || st > 1.5 ? 1.0 : (st > 0.5 ? 0.9 : 0.62));
  if (hid > 0.5) {
    // por fora do anel, esmaecido, o tracejado lilás: doze traços na volta
    float outer = smoothstep(1.05, 1.09, r) * (1.0 - smoothstep(1.24, 1.28, r));
    float dash = step(0.4, fract(atan(v_uv.y, v_uv.x) * 1.9098593));
    col = mix(col, mix(vec3(0.06, 0.05, 0.08), vec3(0.85, 0.72, 1.0), dash), step(1.03, r));
    ring = max(ring * 0.45, outer);
  }
  // a faixa da área (do motor): o miolo pintado, mais forte quanto maior a faixa
  float fill = bandv > 0.5 ? (1.0 - smoothstep(0.80, 0.84, r)) * (bandv > 2.5 ? 0.62 : (bandv > 1.5 ? 0.42 : 0.22)) : 0.0;
  vec3 fcol = bandv > 2.5 ? vec3(0.95, 0.25, 0.15) : (bandv > 1.5 ? vec3(0.98, 0.60, 0.18) : vec3(0.98, 0.90, 0.45));
  vec3 base = col * ring + fcol * fill * (1.0 - ring);
  float a2 = ring + fill * (1.0 - ring);
  float alpha = a2 + shadow * (1.0 - a2);
  if (alpha <= 0.003) discard;
  o = vec4(base / max(alpha, 0.001), alpha);
}
";

/// O caminho fantasma: a faixa tracejada pela distância percorrida, com a cor do tipo do trecho.
pub(crate) const LINE_VS: &str = "
layout(location = 0) in vec4 a_pos;
layout(location = 1) in float a_kind;
out float v_d;
flat out float v_kind;
void main() {
  v_d = a_pos.w;
  v_kind = a_kind;
  gl_Position = u_vp * vec4(a_pos.xyz, 1.0);
}
";

/// Normal em ciano, terreno difícil em laranja, além do passo em cinza com o traço mais curto, recusado em
/// vermelho. As ordens guardadas em creme.
pub(crate) const LINE_FS: &str = "
in float v_d;
flat in float v_kind;
out vec4 o;
void main() {
  float on = v_kind > 1.5 && v_kind < 2.5 ? 0.35 : (v_kind > 4.5 ? 0.3 : 0.62);
  if (fract(v_d * 2.5) > on) discard;
  vec3 col = v_kind < 0.5 ? vec3(0.55, 0.95, 1.0)
    : (v_kind < 1.5 ? vec3(1.0, 0.62, 0.20) : (v_kind < 2.5 ? vec3(0.78, 0.76, 0.72)
    : (v_kind < 3.5 ? vec3(1.0, 0.30, 0.25) : (v_kind < 4.5 ? vec3(0.98, 0.93, 0.70) : vec3(0.70, 0.66, 0.55)))));
  o = vec4(col, v_kind > 4.5 ? 0.7 : 0.95);
}
";
