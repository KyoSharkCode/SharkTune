#!/usr/bin/env python3
"""Genera el icono de SharkTune (assets/icons/sharktune.svg, .png y .ico, y web/icono.png).

Sigue el sistema de iconos de la familia (cuadro redondeado azul abisal, dibujo de trazo en
Bioluz sobre una rejilla de 24 × 24) y se distingue por el borde Carmesí y por el dibujo:
una corchea cuyo banderín es una aleta de tiburón.

Uso: python3 tools/icono/generar_icono.py   (necesita Pillow)
"""

import math
import pathlib

from PIL import Image, ImageDraw

RAIZ = pathlib.Path(__file__).resolve().parents[2]
DESTINO = RAIZ / "assets" / "icons"
WEB = RAIZ / "web"

ABISAL, BIOLUZ = "#0A1030", "#6FE3F0"
CARMESI = "#E0445E"  # Carmesí aclarado, como se usa sobre abisal
ESCALA = 7.3  # rejilla de 24 × 24 dentro del cuadro de 256 px
ORIGEN = (40, 40)
GROSOR = 2.1

# Plica y banderín-aleta, en la rejilla de 24 × 24 (curvas de Bézier cúbicas).
PLICA = ((13.0, 17.0), (13.0, 3.5))
ALETA_CURVAS = [
    ((13, 3.5), (17, 3.8), (20.2, 7.2), (21, 13)),  # borde de ataque, hasta la punta
    ((21, 13), (19.6, 9.2), (16.4, 8.6), (13, 10)),  # borde de salida, cóncavo
]
# Cabeza de la nota: elipse inclinada.
CABEZA = {"centro": (9.6, 17.6), "rx": 3.4, "ry": 2.5, "giro": -0.35}


def bezier(p0, p1, p2, p3, pasos):
    puntos = []
    for i in range(pasos + 1):
        t = i / pasos
        u = 1 - t
        puntos.append(tuple(u**3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t**3 * d
                            for a, b, c, d in zip(p0, p1, p2, p3)))
    return puntos


def trazo():
    puntos = []
    (x0, y0), (x1, y1) = PLICA
    puntos += [(x0 + (x1 - x0) * i / 300, y0 + (y1 - y0) * i / 300) for i in range(301)]
    for curva in ALETA_CURVAS:
        puntos += bezier(*curva, pasos=400)
    cx, cy = CABEZA["centro"]
    giro = CABEZA["giro"]
    for i in range(601):
        a = 2 * math.pi * i / 600
        x, y = CABEZA["rx"] * math.cos(a), CABEZA["ry"] * math.sin(a)
        puntos.append((cx + x * math.cos(giro) - y * math.sin(giro), cy + x * math.sin(giro) + y * math.cos(giro)))
    return puntos


def dibujar(tam):
    """El icono a `tam` píxeles, dibujado a 4× y reducido."""
    k = 4
    lado = tam * k
    f = lado / 256
    imagen = Image.new("RGBA", (lado, lado), (0, 0, 0, 0))
    lienzo = ImageDraw.Draw(imagen)
    lienzo.rounded_rectangle([8 * f, 8 * f, 248 * f, 248 * f], radius=56 * f, fill=ABISAL,
                             outline=CARMESI, width=max(1, round(10 * f)))
    # A tamaños pequeños el trazo engorda un poco para que se lea.
    grosor = GROSOR * (1.35 if tam <= 24 else 1.0)
    radio = grosor * ESCALA * f / 2
    for x, y in trazo():
        px, py = (ORIGEN[0] + x * ESCALA) * f, (ORIGEN[1] + y * ESCALA) * f
        lienzo.ellipse([px - radio, py - radio, px + radio, py + radio], fill=BIOLUZ)
    return imagen.resize((tam, tam), Image.LANCZOS)


def svg():
    (x0, y0), (x1, y1) = PLICA
    aleta = "M{} {}C{} {} {} {} {} {}C{} {} {} {} {} {}".format(
        *ALETA_CURVAS[0][0], *ALETA_CURVAS[0][1], *ALETA_CURVAS[0][2], *ALETA_CURVAS[0][3],
        *ALETA_CURVAS[1][1], *ALETA_CURVAS[1][2], *ALETA_CURVAS[1][3])
    cx, cy = CABEZA["centro"]
    grados = math.degrees(CABEZA["giro"])
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <rect x="8" y="8" width="240" height="240" rx="56" fill="{ABISAL}" stroke="{CARMESI}" stroke-width="10"/>
  <g transform="translate({ORIGEN[0]} {ORIGEN[1]}) scale({ESCALA})" fill="none" stroke="{BIOLUZ}"
     stroke-width="{GROSOR}" stroke-linecap="round" stroke-linejoin="round">
    <path d="M{x0} {y0}L{x1} {y1}"/>
    <path d="{aleta}"/>
    <ellipse cx="{cx}" cy="{cy}" rx="{CABEZA['rx']}" ry="{CABEZA['ry']}" transform="rotate({grados:.1f} {cx} {cy})"/>
  </g>
</svg>
"""


def main():
    DESTINO.mkdir(parents=True, exist_ok=True)
    WEB.mkdir(parents=True, exist_ok=True)
    (DESTINO / "sharktune.svg").write_text(svg(), encoding="utf-8")
    dibujar(256).save(DESTINO / "sharktune.png")
    dibujar(256).save(WEB / "icono.png")
    tamanos = [16, 24, 32, 48, 64, 128, 256]
    capas = [dibujar(t) for t in tamanos]
    capas[-1].save(DESTINO / "sharktune.ico", format="ICO", sizes=[(t, t) for t in tamanos],
                   append_images=capas[:-1])


if __name__ == "__main__":
    main()
