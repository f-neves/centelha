"""O mapa de teste da página grid/ (tarefa G003): 3000 x 2000 px, 100 px por metro.

Imagem gerada por este script, sem nada de terceiros: o chão de terra, o piso das salas, as duas plataformas,
as rampas e a grade de 1 m, nas posições da cena fixa de `crates/centelha-grid-view/src/scene.rs`. A mesma
semente dá a mesma imagem.

Uso: python tools/grid/mapa-teste.py crates/centelha-web/art/grid/mapa-teste.webp
"""

import random
import sys

from PIL import Image, ImageDraw, ImageFilter

W, H, PX = 3000, 2000, 100


def noise(seed, cells, size, lo, hi):
    """Ruído suave: uma grade pequena de valores ao acaso, ampliada com bicúbica."""
    rnd = random.Random(seed)
    small = Image.new("L", cells)
    small.putdata([rnd.randint(lo, hi) for _ in range(cells[0] * cells[1])])
    return small.resize(size, Image.BICUBIC)


def tint(base, light, rgb):
    """Uma camada de cor `rgb` modulada pela luz `light` (0 a 255)."""
    color = Image.new("RGB", base.size, rgb)
    return Image.composite(color, Image.new("RGB", base.size, (0, 0, 0)), light)


def rect(m):
    return [round(v * PX) for v in m]


def main(out):
    rnd = random.Random(1203)
    img = Image.new("RGB", (W, H), (96, 84, 62))
    # O térreo: terra com manchas de grama.
    light = noise(1, (40, 27), (W, H), 150, 235)
    img = tint(img, light, (112, 98, 70))
    grass = noise(2, (24, 16), (W, H), 0, 255).point(lambda v: 255 if v > 170 else 0)
    grass = grass.filter(ImageFilter.GaussianBlur(18))
    img = Image.composite(tint(img, light, (78, 96, 58)), img, grass)
    d = ImageDraw.Draw(img)

    # O piso das salas (as 18 salas de 3,2 m da cena).
    rooms = [(x, z) for x in (0.5, 5.3, 10.1) for z in (0.5, 5.3, 10.1, 14.9)]
    rooms += [(x, z) for x in (14.8, 19.6, 24.4) for z in (10.6, 15.4)]
    for x, z in rooms:
        x0, z0, x1, z1 = rect((x, z, x + 3.2, z + 3.2))
        d.rectangle([x0, z0, x1, z1], fill=(128, 118, 104))
        for gx in range(x0, x1, 50):
            for gz in range(z0, z1, 50):
                v = rnd.randint(-10, 10)
                d.rectangle([gx + 2, gz + 2, gx + 47, gz + 47], fill=(136 + v, 126 + v, 112 + v))

    # As plataformas (1,5 m e 3 m) e as rampas.
    for (x0, z0, x1, z1), base in (((18.0, 1.0, 29.0, 9.0), 150), ((24.0, 1.5, 28.5, 5.5), 172)):
        r = rect((x0, z0, x1, z1))
        d.rectangle(r, fill=(base, base - 8, base - 22))
        for gx in range(r[0], r[2], 100):
            for gz in range(r[1], r[3], 100):
                v = rnd.randint(-12, 12)
                d.rectangle([gx + 3, gz + 3, gx + 96, gz + 96], fill=(base + v, base - 8 + v, base - 22 + v))
    for x0, z0, x1, z1 in ((15.0, 5.0, 18.0, 7.5), (20.5, 2.5, 24.0, 4.5)):
        r = rect((x0, z0, x1, z1))
        d.rectangle(r, fill=(122, 92, 60))
        for gx in range(r[0], r[2], 25):
            d.line([gx, r[1], gx, r[3]], fill=(92, 68, 44), width=3)

    # Pedras soltas.
    for _ in range(260):
        x, z, s = rnd.randint(0, W), rnd.randint(0, H), rnd.randint(6, 22)
        v = rnd.randint(70, 120)
        d.ellipse([x - s, z - s * 0.7, x + s, z + s * 0.7], fill=(v, v - 6, v - 14))

    # A grade de 1 m, fraca.
    grid = Image.new("L", (W, H), 0)
    g = ImageDraw.Draw(grid)
    for x in range(0, W + 1, PX):
        g.line([x, 0, x, H], fill=70, width=2)
    for z in range(0, H + 1, PX):
        g.line([0, z, W, z], fill=70, width=2)
    img = Image.composite(Image.new("RGB", (W, H), (30, 26, 20)), img, grid)

    img.save(out, "WEBP", quality=72, method=6)


if __name__ == "__main__":
    main(sys.argv[1])
