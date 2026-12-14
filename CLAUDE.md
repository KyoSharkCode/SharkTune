# SharkTune

App de KyoSumiVT para Windows: cantar sobre una pista con autotune ajustado a su
tonalidad, oírse afinada en directo por auriculares, mezclar y exportar a MP3/WAV.
Gratuita y libre (GPL 3.0). En acceso anticipado (prototipo 0.1.0).

Las reglas comunes de la familia están en las skills **sharktools-familia** y
**sharktools-diseno**: mandan sobre este archivo. Si algo de aquí las contradice, se
corrige aquí.

Kyo no programa: idea, diseña y prueba en su PC con Windows. Claude escribe el código.
Aún **no está decidido** si SharkTune entra en el catálogo de SharkTools: no la añadas a
`catalogo.json` sin preguntarle.

## Stack
- Rust (edición 2021), interfaz con egui/eframe. Un único `SharkTune.exe`.
- Sonido en directo con cpal (WASAPI en modo compartido). Se eligió Rust + cpal y no
  C++/Qt porque es la pila de las apps nuevas de la familia y cpal da acceso directo a
  WASAPI con búferes de ~10 ms, sin capas extra.
- Leer pistas: Symphonia (MP3, WAV, FLAC, OGG, AAC/M4A). MP3: LAME (mp3lame-encoder,
  LGPL). WAV: hound. FFT: rustfft.
- Pruebas: `cargo test`. El núcleo se prueba sin ventana ni tarjeta de sonido, con señales
  sintéticas. En Linux hace falta `libasound2-dev`.

## Arquitectura (src/)
- El núcleo no dibuja:
  - `pitch.rs`: detector de tono YIN a media frecuencia de muestreo.
  - `tuner.rs`: corrector en tiempo real (TD-PSOLA). Retraso fijo = 2 × periodo más grave
    + un salto de análisis (~21 ms a 48 kHz con `RANGE_NORMAL`, más con `RANGE_LOW`,
    «voz grave»). `speed` 0 = natural (suaviza la corrección ~300 ms), 1 = robótico.
    Histéresis de 0,75 semitonos para no saltar entre dos notas.
  - `key.rs`: tonalidad por cromagrama + perfiles de Krumhansl-Kessler (24 tonalidades).
  - `scale.rs`: tonalidades, máscaras de notas (bit n = clase n, Do = 0), nota más cercana.
  - `audio.rs`: lectura a estéreo `f32` y cambio de frecuencia (sinc con ventana Blackman).
  - `mix.rs`: aplica el corrector a la toma (compensando su retraso), mezcla, baja el
    volumen si pasa de 0,98 y guarda WAV 16 bits o MP3 320 kbps.
  - `settings.rs` (`ajustes.txt`, clave=valor), `i18n.rs`.
- `engine.rs`: hilos de audio. Entrada → anillo → salida; la salida corrige el micro
  (`live`), mezcla la pista y la toma (`replay`, leída `latency` muestras por delante para
  que salga en su sitio). La ventana solo habla con el audio por atómicos (`Shared`), un
  canal de `Command` y el anillo de la grabación. La grabación es el micro **sin
  corregir**: la corrección se aplica al reproducir y al exportar, así se puede cambiar
  después. La toma mide lo mismo que la pista; se coloca con `measured_delay()` (retrasos
  de entrada y salida que da la tarjeta + el colchón del anillo) + `sync_ms` de Ajustes.
- La ventana:
  - `main.rs`: abre la ventana; acepta una pista como argumento («Abrir con»).
  - `app.rs`: pantalla única (tonalidad y teclado, forma de onda con transporte, autotune
    y tu nota, mezcla y exportar) y el diálogo de Ajustes con «Acerca de».
  - `theme.rs` y `widgets.rs`: tema «Marea Profunda», copiados de SharkTools, con fuentes
    de respaldo para japonés, coreano y chino. `widgets.rs` añade deslizador, botones de
    transporte y medidor.

## Datos
- Ajustes en `%APPDATA%\KyoSumiVT\SharkTune\ajustes.txt`. Nada más se guarda solo.
- Sin internet: no hay buscador de versiones todavía (pendiente para salir del prototipo).

## Reparto
- `installer/SharkTune.iss` (Inno Setup, por usuario, carpeta «SharkApps» del menú Inicio,
  «Abrir con SharkTune» para .mp3 y .wav). `AppId` {03AC1B9B-C538-403B-9B14-0D68B79C6184}:
  no cambia nunca. El archivo lleva BOM UTF-8 por los textos en japonés y coreano.
- `.github/workflows/build.yml`: pruebas en Linux y Windows; sube el ejecutable y el
  instalador como artefactos; con una etiqueta `vX.Y.Z` igual a la de `Cargo.toml`, publica
  la versión con las novedades de `docs/novedades/X.Y.Z.md`.
- Icono: `tools/icono/generar_icono.py` (corchea con banderín de aleta, borde Carmesí).

## Reglas
- Textos de la interfaz en los seis idiomas de la familia, en la tabla de `i18n.rs`:
  `t(T::Clave)` o `tf(T::Clave, &[…])`. Comentarios del código, en inglés.
- Nada de Ko-fi en la app ni en el README (solo en la web de descarga).
- No se nombran programas de terceros en textos públicos (se acreditan las bibliotecas en
  «Acerca de» y `licenses/`).
- Si la app muestra horas, en formato de 12 horas (preferencia de Kyo).
- Los tests no usan internet ni tarjeta de sonido.

## Pendiente
- Web de descarga (`web/`, Marea Nocturna) y `pages.yml`.
- Buscar y aplicar actualizaciones desde GitHub (regla de la familia).
- Instancia única, más de una toma, deshacer, guardar el proyecto.

## Comandos
- cargo test
- cargo clippy --all-targets
- cargo run --release -- pista.mp3
