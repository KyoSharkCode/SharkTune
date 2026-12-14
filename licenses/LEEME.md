# Licencias de los componentes de SharkTune

SharkTune es software libre y gratuito bajo la licencia GPL 3.0 (`GPL-3.0.txt`; el archivo
`LICENSE` del repositorio). Su código está en <https://github.com/KyoSharkCode/SharkTune>.
© 2026 KyoSumiVT.

**Marca:** el nombre «SharkTune», el logotipo y el icono (`assets/icons/`) no están
cubiertos por la GPL. Una versión modificada que se reparta debe llevar otro nombre y otro
icono. Ver `MARCA.md` en el repositorio.

## Bibliotecas dentro de `SharkTune.exe`

SharkTune está hecho con bibliotecas de otros autores: egui y eframe (la ventana), cpal (el
sonido en directo), Symphonia (leer pistas), LAME a través de mp3lame-encoder (crear MP3),
RustFFT (analizar la tonalidad) y hound (WAV), entre otras. Tienen licencias MIT, Apache
2.0, MPL 2.0, LGPL (LAME) y otras compatibles con la GPL 3.0. La lista completa, con el
texto de cada licencia, se genera al compilar cada versión: `crates-rust.html`.

El código fuente de LAME está incluido en la biblioteca `mp3lame-sys`, disponible en
<https://crates.io/crates/mp3lame-sys>.
