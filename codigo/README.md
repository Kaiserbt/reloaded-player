# Código de Reloaded Player

- `app`: el launcher (Rust), con la actualización automática en `src/actualizar.rs`.
- `OpenGMK`: el motor, una versión modificada de [OpenGMK](https://github.com/OpenGMK/OpenGMK).
- `OpenGMK/online`: la conexión del multijugador.
- `android`: la app para Android. Cómo se compila: `ANDROID.md`.
- `herramientas_mod/compilar_todo.py`: compila los tres exe.

Licencia GPL-2.0 (`OpenGMK/LICENCE.md`).

## Lo que falta aquí a propósito

El juego y sus archivos no están en el repositorio. Para compilar el launcher, pon en esta carpeta:

- `Pokemon Reloaded 1.9.3.2/`: la carpeta del juego con el mod instalado. Basta con importar tu juego original en el launcher publicado, copiarla aquí y poner a `Pokemon Reloaded Mod.exe` el nombre que dice `MOD_EXE` en `app/build.rs`. El launcher lleva dentro el exe del mod, `data/minimapas`, los Fakemon, los objetos nuevos, `data/mod_guia.txt` y `data/tienda_pb.txt`, y usa `data/text/es/txt_dialog.dll` para reconocer la versión. La lista exacta está en `app/build.rs`.

Opcionales, sacados del juego y de su versión Online. Sin ellos se compila igual:

- `app/res/icon.res`: el icono del exe.
- `app/res/pokedex.txt`: los textos de "Exportar datos", del modo autor.
- `app/res/mods/dinamax_tera.rpmod`: los mods de la pestaña Mods, del modo autor.

## Compilar

Hacen falta Windows, [Rust](https://rustup.rs), las herramientas de C++ de Visual Studio y Python 3.

```powershell
rustup target add i686-pc-windows-msvc --toolchain 1.77
rustup component add rust-src --toolchain stable
python herramientas_mod/compilar_todo.py
```

Los exe quedan en `app/target`, en `win10`, `win7` y `win7-32`.
