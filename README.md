# SharkTune

Canta sobre tus pistas con autotune ajustado a su tonalidad, sin saber de música. Gratuita
y de código abierto, para Windows (un único `SharkTune.exe`, sin navegador embebido).

**[Descargar SharkTune](https://kyosharkcode.github.io/SharkTune/)** ·
[Todas las versiones](https://github.com/KyoSharkCode/SharkTune/releases) ·
[Reportar un error o proponer una idea](https://github.com/KyoSharkCode/SharkTune/issues)

> **Acceso anticipado.** Es un prototipo: funciona, pero aún está cambiando.

## Qué hace

- **Abre tu pista.** MP3, WAV, FLAC u OGG. Úsala solo si tienes derecho a hacerlo (pistas
  de uso libre, instrumentales con licencia o tuyas).
- **Encuentra la tonalidad sola.** Escucha la pista y te dice en qué tonalidad está («La
  menor», «Mi♭ mayor»…). Si no te convence, te propone las otras posibles o la eliges tú.
- **Teclado de la tonalidad.** Un teclado de una octava ilumina las notas a las que se
  ajusta tu voz y marca la que estás cantando.
- **Graba tu voz** desde cualquier punto de la canción; se coloca a tiempo con la pista.
- **Autotune de natural a robótico.** Un solo control: a la izquierda corrige despacio y
  respeta tus adornos; a la derecha salta de nota en nota, como el efecto famoso.
- **Óyete con autotune mientras cantas**, por auriculares, con muy poco retraso.
- **Tu nota en directo:** qué nota cantas, a cuál va y si vas alta o baja.
- **Mezcla y exporta.** Volumen de la pista y de la voz, y la canción terminada en MP3
  (320 kbps) o WAV.
- **En seis idiomas:** español, inglés, japonés, alemán, coreano y chino. Por defecto, el
  de Windows; se cambia en Ajustes.

## Requisitos e instalación

- Windows 10 u 11 de 64 bits, un micrófono y **auriculares** (con altavoces, la pista se
  cuela en el micro).
- Descarga `SharkTune-X.Y.Z-Setup.exe` desde la [web](https://kyosharkcode.github.io/SharkTune/)
  y ábrelo. Se instala para ti, sin permisos de administrador, y deja su acceso en la
  carpeta «SharkApps» del menú Inicio.
- Windows puede avisar con SmartScreen porque la app aún no tiene firma digital: pulsa
  **Más información → Ejecutar de todas formas**.

## ¿Quién es KyoSumi?

Soy Kyo Sumi, una tiburoncita VTuber 🦈 que hace directos en Twitch y Kick como KyoSumiVT,
además de videos para YouTube y TikTok. En mis streams hay de todo: League of Legends,
Zenless Zone Zero, partidas multijugador con la comunidad y los lanzamientos del momento.

Fuera de cámara creo videojuegos y herramientas. Casi todas mis apps nacieron de algo que yo
misma necesitaba como creadora de contenido y que no encontraba como quería, así que me puse
a hacerlas. No soy desarrolladora: las ideo, las diseño y las pruebo, y están hechas con
inteligencia artificial, con la ayuda de Zoe (Claude, de Anthropic). Así nació SharkTools,
una familia de apps creadas con cariño para que crear sea más fácil, más rápido y más
divertido.

Cada app se puede descargar por separado o todas juntas en la suite SharkTools. El código es
abierto: puedes revisarlo y, si algo falla, contármelo en un *issue*. Si quieres saludarme,
me encuentras en directo como KyoSumiVT. ¡Bienvenid@ a la manada! 💙
## Privacidad

SharkTune no recoge datos ni se conecta a internet. El micrófono solo se usa mientras la
app está abierta, y lo que grabas se queda en tu equipo hasta que tú exportas la canción.
Sus ajustes se guardan en `%APPDATA%\KyoSumiVT\SharkTune`. Todos los detalles, en la
[política de privacidad](PRIVACIDAD.md).

¿Has encontrado un error o tienes una idea? Mira cómo contarlo en
[CONTRIBUTING.md](CONTRIBUTING.md).

## Desarrollo

```bash
cargo test
cargo run --release -- ruta/a/una/pista.mp3
```

En Linux hace falta `libasound2-dev` para compilar.

- `src/` — el núcleo no dibuja nada y se prueba sin tarjeta de sonido: `pitch` (detector
  de tono YIN), `tuner` (corrección con TD-PSOLA), `key` (tonalidad por cromagrama),
  `scale`, `audio` (lectura y cambio de frecuencia de muestreo), `mix` (mezcla y
  exportación), `settings` e `i18n`. El sonido en directo está en `engine.rs` y la
  ventana (egui) en `app.rs`, `widgets.rs` y `theme.rs`.
- Los textos de la interfaz están en una tabla con los seis idiomas (`i18n.rs`).
- La interfaz sigue el tema «Marea Profunda» de la familia (`theme.rs`).
- El icono se genera con `python3 tools/icono/generar_icono.py` (necesita Pillow).

### Publicar una versión

1. Sube la versión en `Cargo.toml` y escribe `docs/novedades/X.Y.Z.md`.
2. Crea la etiqueta `vX.Y.Z`. La integración continua compila, crea el instalador y
   publica la versión en GitHub Releases, con las licencias de los componentes en
   `licenses/` (`cargo about`).

## Licencia

SharkTune es software libre bajo la licencia GPL 3.0 (ver [LICENSE](LICENSE)). El nombre
«SharkTune», el logotipo y el icono **no** están cubiertos por la GPL: ver
[MARCA.md](MARCA.md). Las licencias de los componentes de terceros están en
[`licenses/`](licenses/LEEME.md).
