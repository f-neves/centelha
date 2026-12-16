//! Os sete programas (GLSL ES 3.00). O bloco `Cena` (std140, só `mat4` e `vec4`) chega por um buffer de
//! uniformes, atualizado com um `bufferSubData` por quadro. Texturas em unidades fixas: 0 o mapa, 1 a matriz das
//! ilustrações, 2 a névoa.

/// O começo de todo shader: a versão, a precisão e o bloco da cena.
const HEAD: &str = "#version 300 es
precision highp float;
precision mediump sampler2DArray;
layout(std140) uniform Cena {
  mat4 u_vp;
  vec4 u_right;
  vec4 u_map;
  vec4 u_card;
};
uniform sampler2D u_fog;
float fogv(vec2 xz) {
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

pub(crate) const FLOOR_FS: &str = "
uniform sampler2D u_mapt;
in vec3 v_w;
out vec4 o;
void main() {
  vec3 base = vec3(0.36, 0.34, 0.28);
  vec3 c = u_map.z > 0.5 ? texture(u_mapt, v_w.xz * u_map.xy).rgb : base;
  c *= 1.0 + v_w.y * 0.05;
  o = vec4(c * fogv(v_w.xz), 1.0);
}
";

pub(crate) const WALL_VS: &str = "
layout(location = 0) in vec4 a_pos;
out vec3 v_w;
out float v_light;
void main() {
  v_w = a_pos.xyz;
  v_light = a_pos.w;
  gl_Position = u_vp * vec4(a_pos.xyz, 1.0);
}
";

pub(crate) const WALL_FS: &str = "
in vec3 v_w;
in float v_light;
out vec4 o;
void main() {
  vec3 stone = vec3(0.58, 0.55, 0.50);
  o = vec4(stone * v_light * fogv(v_w.xz), 1.0);
}
";

/// O cartão em pé, que gira só no eixo vertical. `u_grow` abre o quadrilátero para o contorno.
pub(crate) const CARD_VS: &str = "
layout(location = 0) in vec2 a_c;
layout(location = 1) in vec3 i_pos;
layout(location = 2) in vec2 i_size;
layout(location = 3) in vec3 i_lsr;
uniform float u_grow;
out vec2 v_l;
out vec2 v_size;
flat out vec3 v_lsr;
out float v_fog;
void main() {
  vec2 size = i_size + vec2(2.0 * u_grow);
  vec3 r = vec3(u_right.x, 0.0, u_right.z);
  vec3 p = i_pos + r * (a_c.x * size.x) + vec3(0.0, a_c.y * size.y - u_grow, 0.0);
  v_l = vec2((a_c.x + 0.5) * size.x - u_grow, a_c.y * size.y - u_grow);
  v_size = i_size;
  v_lsr = i_lsr;
  v_fog = max(fogv(i_pos.xz), 0.3);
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
out vec4 o;
void main() {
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

/// As áreas: a malha do chão de novo; cada ponto vê se está dentro de uma das formas.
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

/// O anel com a sombra: um quadrilátero deitado por peça, inclinado como a rampa.
pub(crate) const RING_VS: &str = "
layout(location = 0) in vec2 a_c;
layout(location = 1) in vec3 i_pos;
layout(location = 2) in vec3 i_rfs;
layout(location = 3) in vec2 i_slope;
out vec2 v_uv;
flat out float v_face;
flat out float v_state;
void main() {
  vec2 off = a_c * i_rfs.x * 1.3;
  v_uv = a_c * 1.3;
  v_face = i_rfs.y;
  v_state = i_rfs.z;
  vec3 p = i_pos + vec3(off.x, dot(off, i_slope) + 0.03, off.y);
  gl_Position = u_vp * vec4(p, 1.0);
}
";

/// A sombra em mancha no meio e o anel com a frente, os dois flancos e as costas (90° cada, CB1).
pub(crate) const RING_FS: &str = "
in vec2 v_uv;
flat in float v_face;
flat in float v_state;
out vec4 o;
void main() {
  float r = length(v_uv);
  if (r > 1.3) discard;
  float shadow = 0.38 * (1.0 - smoothstep(0.25, 1.15, r));
  float band = smoothstep(0.84, 0.88, r) * (1.0 - smoothstep(0.98, 1.02, r));
  float a = atan(v_uv.y, v_uv.x) - v_face;
  a = abs(mod(a + 3.14159265, 6.2831853) - 3.14159265);
  vec3 col = a <= 0.785398 ? vec3(0.96, 0.80, 0.30) : (a >= 2.356194 ? vec3(0.86, 0.26, 0.20) : vec3(0.55, 0.72, 0.96));
  float seam = 1.0 - smoothstep(0.0, 0.035, min(abs(a - 0.785398), abs(a - 2.356194)));
  col *= 1.0 - 0.6 * seam;
  float ring = band * (v_state > 1.5 ? 1.0 : (v_state > 0.5 ? 0.9 : 0.62));
  float alpha = ring + shadow * (1.0 - ring);
  if (alpha <= 0.003) discard;
  o = vec4(col * ring / max(alpha, 0.001), alpha);
}
";

/// O caminho fantasma: a faixa tracejada pela distância percorrida.
pub(crate) const LINE_VS: &str = "
layout(location = 0) in vec4 a_pos;
out float v_d;
void main() {
  v_d = a_pos.w;
  gl_Position = u_vp * vec4(a_pos.xyz, 1.0);
}
";

pub(crate) const LINE_FS: &str = "
in float v_d;
out vec4 o;
void main() {
  if (fract(v_d * 2.5) > 0.62) discard;
  o = vec4(0.55, 0.95, 1.0, 0.95);
}
";
