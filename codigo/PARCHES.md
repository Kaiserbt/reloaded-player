# Parches de actualización del exe del mod

Estándar para pasar un `Pokemon Reloaded Mod.exe` anterior al de la versión que lleva el launcher.

## Qué es un parche

Un JSON en `app\parches\parche_<base>_a_<destino>.json`, empotrado en el launcher (`include_str!` en `app\src\parches.rs`):

```json
{
 "base":    {"version": "10.59", "sha256": "…", "tamano": 22868158},
 "destino": {"version": "10.60", "sha256": "…", "tamano": 22868441},
 "scripts": [{"indice": 4831, "nuevo": "<bloque zlib en base64>"}]
}
```

- El exe de GameMaker 8 lleva los assets cifrados. El parche descifra, cambia los bloques zlib de los scripts indicados (índices en orden ascendente) y vuelve a cifrar.
- Solo cambia scripts del exe del mod. Nunca toca `data\`, partidas ni configuración.
- Bases válidas hoy: 10.58, 10.59, 10.60, 10.61, 10.62, 10.63, 10.64, 10.65, 10.72, 10.76, 10.77 y 10.78. Destino: 10.79.
- Huella final del exe 10.79: SHA-256 `91e607f7e6c59759ad2f6b0793e4868dab9d0e58b3cd93210481b7e4637d94a9` (22996985 bytes).

## Qué hace el launcher

Al jugar (y también al actualizar solo al abrir o al importar) con un exe del mod que sea una base conocida:

1. Si el juego está abierto, no hace nada.
2. Comprueba SHA-256 y tamaño de la base, aplica en memoria y comprueba SHA-256 y tamaño finales.
3. Copia la base en `ReloadedPlayer_datos\copias_contenido\<fecha>\`.
4. Escribe `Pokemon Reloaded Mod.exe.parche.tmp` junto al exe, lo relee y lo renombra sobre el exe.
5. Si algo falla: borra el temporal, pone el exe completo que lleva el launcher (solo si es exactamente el de destino) y avisa. No necesita internet. Si tampoco se puede escribir, avisa y el exe queda como estaba; Jugar abre el exe anterior.

Un archivo que no coincide con ninguna base no se parchea ni se reemplaza solo. La biblioteca avisa y ofrece "Poner la 10.79 completa": pide confirmación y antes copia el exe en `copias_contenido`.

Si una versión solo cambia el exe del mod, el número de contenido (`CONTENT_VERSION` y `content.version` de `actualizacion.json`) no sube: el launcher nuevo trae el exe y lo aplica él mismo.

## Generar un parche

Desde `herramientas_mod` (solo lee los exe; no sobrescribe un parche que ya exista):

```
python generar_parche.py <base.exe> 10.78 <nuevo.exe> 10.79
```

Se niega si cambia la cabecera, la cola, el número de scripts o cualquier cosa fuera de los scripts.

## Reglas para versiones futuras

1. Generar un parche **directo** desde cada base admitida hacia la versión nueva (no se encadenan).
2. Sustituir los parches antiguos en `app\parches\` y en la lista `PARCHES` de `app\src\parches.rs`.
3. En `app\src\modpack.rs`: añadir a `PUBLISHED` el exe que deja de ser el actual (versión, tamaño, SHA-256) y subir `MOD_VERSION`. En `app\build.rs`: `MOD_EXE`.
4. `cargo test` comprueba que cada parche parte de un exe de `PUBLISHED` y llega al exe empotrado. Actualizar en las pruebas las versiones y la huella esperada.
5. **Cambios fuera de scripts** (cabecera, cola, sprites, salas, sonidos u otros assets, o distinto número de scripts) exigen el exe completo: no se publica parche.

## Descarga por parches (desde la primera versión posterior a la 1.26.3)

Además del parche de scripts de arriba, el launcher sabe descargar **solo lo que cambió** de cualquier actualización: launcher, exe del mod (scripts, sprites, salas, sonidos…), Fakemon, objetos y textos. Código: `app\src\diferencias.rs` (formato), `actualizar.rs` (descarga) y `publicar.rs` (preparación).

### Qué se publica

`actualizacion.json` lleva un campo más, `patches`, que los launchers hasta la 1.26.3 no miran:

- `launcher`: por cada Windows, un `parche_launcher_<windows>_de_<versión>.bin` desde cada una de las 3 versiones anteriores.
- Dónde se buscan: primero en la rama `parches` del repositorio (`raw.githubusercontent.com`) y, si ahí no está o no es el publicado, en la última versión. Los launchers hasta la 1.26.8 solo miran la última versión.
- `content`: `parches_contenido.zip`, con la lista completa del contenido (`manifiesto.json`), `parches.json` y solo lo que cambió: los archivos nuevos o pequeños (hasta 64 KB comprimidos) enteros y los grandes como parche.

`contenido.zip` y los tres launchers completos se siguen publicando siempre: son para instalar desde cero, para los launchers antiguos y para cuando un parche no encaja.

### Qué hace el launcher

1. Descarga solo los parches y crea los archivos nuevos en su carpeta temporal, sin tocar el juego ni el launcher.
2. Cada parche exige su base exacta (SHA-256 y tamaño), y el resultado tiene que ser exactamente el publicado.
3. Instala como siempre: copia de lo que reemplaza, todo o nada, y nunca en `data\partidas`.
4. Si algo falta o no encaja, descarga completo ese bloque (contenido o launcher) y lo dice en la ventana.

### Formato de un parche

`RPPARCHE1\n`, largo de la cabecera (4 bytes), cabecera JSON (`base`, `destino`, `region_base`, `region_destino`, `partes`) y tres bloques zlib: pasos, diferencias y datos nuevos. `region_*` dice dónde están los datos cifrados del exe del mod, también dentro del launcher: se comparan descifrados, porque cifrados cambian enteros con tocar un script.

### Al preparar una versión

«Preparar actualización» crea los parches solo. Usa las carpetas de `ReloadedPlayer_datos\publicar\` de las 3 versiones anteriores: no hay que borrarlas, y **la última carpeta preparada de cada versión tiene que ser la que se publicó**. Si no lo es, no se rompe nada, pero los jugadores descargan completo. Hay que subir a GitHub todos los archivos de la carpeta.

### Límites

- La primera versión que lleve este sistema se descarga completa: la 1.26.3 no sabe usar parches.
- Quien tenga una versión más vieja que las 3 anteriores, un launcher distinto del publicado o un archivo que falta también descarga completo.
- A un exe del mod modificado por el jugador no se le ofrece contenido nuevo, igual que en la 1.26.3.
