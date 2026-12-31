# Reloaded Player en Android

El mismo motor que en PC (`OpenGMK/gm8emulator`) dentro de una app pequeña (`android/`). Rama `feat/android`.

## Cómo está hecho

- `android/java/…/Inicio.java`: pantalla de inicio. Pide la copia del juego la primera vez y busca versiones nuevas.
  Desde ella se cambian los controles (`Editor.java`), la portada y los ajustes (`Ajustes.java`).
- `Juego.java`: la pantalla del juego, en su propio proceso. Mientras está abierta no deja dormir el wifi. El botón «atrás» deja cambiar los controles o cerrar.
- `Controles.java`: stick o cruceta (8 direcciones al caminar o pelear y 4 en los menús: `Motor.camina`, que mira si el juego lee las flechas con `keyboard_check_direct`), botones y teclado del celular; tocar en otro sitio es usar el ratón. El teclado se abre solo cuando el juego lee texto (`Motor.escribiendo`), con una tira arriba que enseña lo escrito y los botones «Pegar» y «Aceptar». Lo que el juego copia va al portapapeles (`Motor.copiado`).
- `BarraEdicion.java`: mover, cambiar el tamaño, agregar y quitar botones, dejarlos pulsados o dentro de «Más». Se guarda en `controles.json` (`Disposicion.java`); los botones que se pueden agregar están en `Boton.java`.
- `arte.py`: saca del mod el logo y el icono al armar la app. No van en el repositorio. Necesita Pillow. Las portadas son fondos de combate de la copia del jugador.
- `Paquete.java`: la app no lleva el juego. El jugador elige una vez el ZIP original (el de 32 bits, 208 MB) o la carpeta de su juego; se guarda su exe (`base.exe`) y encima se pone el mod con un parche (`assets/parches`, el mismo formato que en PC; `parche/` reutiliza `app/src/diferencias.rs`). Con cada versión se vuelve a partir de `base.exe`, así que basta el parche desde el original. Nunca pisa un archivo de `data/partidas`. Una copia a la que le falten archivos no se acepta (`original.json`: cuántos trae cada carpeta del original).
- `Partidas.java`: guarda las partidas en un ZIP (`data/partidas/…`, sirve en el PC) y las trae de vuelta; antes de reemplazar deja una copia en `files/copias`. No incluye los estados rápidos ni la cuenta del multijugador.
- `Actualizador.java`: al abrir lee `android.json` de la última versión publicada en GitHub. Con wifi y el permiso dado, descarga e instala sola; si no, pregunta. Comprueba el SHA-256, y Android exige la misma firma. Dos actualizaciones en menos de medio minuto: Android pregunta.
- `OpenGMK/gm8emulator/src/android_main.rs`: lo que la app llama del motor. Los mensajes van a `logcat` (`ReloadedPlayer`) y a `cache/registro.txt`.
- `render/opengl/egl.rs` (pantalla), `gles.rs` (lo que falta en los gráficos de un celular) y `game/audio/aaudio.rs` (sonido).
- `gml/file.rs`: fuera de Windows busca los archivos sin mirar mayúsculas, como espera el juego.
- `vendor/ramen`: la biblioteca de ventanas, con la parte de Android.

La ventana, el sonido y la parte de Android de `vendor/ramen` vienen de
[Klisee/pokemon-reloaded-android](https://github.com/Klisee/pokemon-reloaded-android) (GPL 2.0). Quien reparta la app tiene que
publicar también su código.

## Compilar

Hacen falta Java 17, el SDK (build-tools 37.0.0, platforms/android-37.0) y el NDK 27.2.12479018. En este PC están en
`Trabajo\android`, y `entorno.sh` los prepara.

```bash
source ../../android/entorno.sh
(cd android/parche && cargo +stable build --release)
cd OpenGMK && cargo +stable rustc -p gm8emulator --lib --crate-type cdylib --release --target aarch64-linux-android && cd ..
export FIRMA=<carpeta de la clave> CODIGO=<sube siempre> VERSION=<x.y> MOD=<versión del mod> NOTAS="…"
bash android/arma.sh <exe del mod> <carpeta con los datos del mod> ../../android/copias.txt <salida.apk> arm64-v8a=<libgm8emulator.so>
```

`copias.txt` dice sobre qué exe se puede poner el mod: el original, los mod publicados desde la 10.58 y los de las app 0.1 y 0.2.
Celular simulado: `Trabajo\android\avd.sh crear` y `avd.sh abrir`. Con `PRUEBA_URL=http://10.0.2.2:<puerto>` la app busca versiones ahí.

### Firma

`firma.sh` creó la clave en una carpeta privada, fuera del repositorio. Si se pierden `firma.keystore` o `contrasena.txt`, no se
puede volver a actualizar la app: hace falta una copia fuera del PC. Nunca van en el repositorio. `linaje.bin` permite instalarla
encima de las 0.1 y 0.2, firmadas con la clave de depuración.

### Publicar

Solo con «publica». Se suben juntos, en la última versión del repositorio, el `.apk` con el nombre `ReloadedPlayer-Android.apk` y su
`android.json`. La app mira solo la última versión: si una no los lleva, no se entera de nada, así que hay que incluirlos siempre
(los mismos, si no cambiaron). `compila.ps1` todavía no lo hace. El código de `android/` y de `OpenGMK` tiene que estar publicado (GPL 2.0).

## Comprobado en el celular simulado (Android, x86_64)

Poner el juego desde el ZIP original y desde una carpeta, guardar y traer partidas, actualizarse sola de la 0.3 a la 0.5, cargar y guardar, moverse, mover y agregar botones, escribir con el teclado del celular, salir y volver, cerrar con «atrás», unirse a una partida del PC
con el código, verse en el mapa, reconectarse y pelear juntos. El anfitrión de pruebas (`OCULTA=1`) solo escucha en `127.0.0.1`:
`adb reverse tcp:27965 tcp:27965` lo acerca al simulado.

## Falta

- Música MIDI (en Android queda muda; el resto del sonido funciona).
- El mapa en vivo no va incluido.
- En un celular real (30-12-2026) la versión 0.1 abrió y se conectó con un PC. Falta comprobar el sonido. Con la 0.3 (31-12-2026) iban bien el inicio, los controles y el juego; no podía unirse a los combates ni usar las flechas en los menús (arreglado en la 0.4; la 0.5 suma las diagonales).
- La 0.5 se probó en un celular real con Android 16 el 31-12-2026, contra el PC por wifi: diagonales, flechas en los menús, teclado para el código, unir la historia, combate juntos con experiencia, intercambio y combate entre jugadores. Velocidad en combate: unos 81 cuadros por segundo, el peor intervalo de 25 ms. De ahí salen los arreglos de la 0.6 (`42_ocupado.py` y `typing_starts`/`waiting` en `android_main.rs`), probados en el PC y en el celular simulado, todavía no en uno real.
- Conexión directa por internet desde el celular, sin probar.
- Códigos de regalo (`data/regalos.txt`, que en PC descarga el launcher).
- Google pide desde el 30-9-2026 que las app de fuera de su tienda sean de un desarrollador registrado en Brasil, Indonesia, Singapur y Tailandia, y en 2027 en todo el mundo. Sin registro se instalan con más pasos. Hay cuentas gratuitas de distribución limitada: https://developer.android.com/developer-verification/guides
