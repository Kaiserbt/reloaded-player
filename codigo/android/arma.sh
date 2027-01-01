#!/bin/bash
# Arma la app: arma.sh <exe del mod> <datos del mod> <copias.txt> <salida.apk> <abi=lib.so>...
# <datos del mod>: carpeta con «data», de donde salen los archivos propios del mod (los de contenido.zip en PC).
# <copias.txt>: los exe sobre los que se puede poner el mod, uno por línea («nombre|ruta»); el primero, el original.
# La app no lleva el juego: solo un parche por cada uno. Necesita entorno.sh y rp-parche (cargo build --release en parche/).
# Deja también android.json, que se publica junto a la app para que se actualice sola.
# FIRMA=<carpeta de firma.sh> usa la clave propia; sin ella, la de depuración. PRUEBA_URL=http://… busca ahí las versiones.
set -e
exe=$1 datos=$2 copias=$3 salida=$4; shift 4
aqui="$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd)"
bt="$ANDROID_HOME/build-tools/37.0.0" plataforma="$ANDROID_HOME/platforms/android-37.0/android.jar"
# sin NOTAS, las novedades salen de app/novedades.txt
export NOTAS="${NOTAS:-$(python "$aqui/notas.py")}"
export CODIGO="${CODIGO:-1}" VERSION="${VERSION:-0.1}" MOD="${MOD:-10.66}"
t="$(mktemp -d "$(dirname "$salida")/armado.XXXXXX")"; mkdir -p "$t/assets/parches" "$t/clases" "$t/dex"
python - "$exe" "$datos" "$copias" "$t/assets" "${CARGO_TARGET_DIR:-$aqui/parche/target}/release/rp-parche.exe" "$aqui/original.json" <<'P'
import hashlib, json, os, subprocess, sys, zipfile
sys.path.insert(0, os.path.dirname(sys.argv[6])); sys.dont_write_bytecode = True
import mapas
exe, datos, copias, destino, parche, original = sys.argv[1:]
sha = lambda p: hashlib.sha256(open(p, 'rb').read()).hexdigest()
quiere, bases = sha(exe), {}
for linea in open(copias, encoding='utf-8-sig').read().splitlines():
    if not linea.strip() or linea.startswith('#'): continue
    nombre, ruta = linea.split('|', 1); ruta = os.path.join(os.path.dirname(copias), ruta); h = sha(ruta)
    bases[h] = nombre
    if h != quiere: subprocess.run([parche, ruta, exe, f'{destino}/parches/{h}.bin'], check=True)
bases[quiere] = os.environ['MOD']
# el resto de data es del juego: lo pone el jugador
fuera = ('data/minimapas/', 'data/text/', 'data/partidas/'); lista = []
for raiz, _, archivos in os.walk(os.path.join(datos, 'data')):
    for a in archivos:
        ruta = os.path.join(raiz, a); nombre = os.path.relpath(ruta, datos).replace('\\', '/')
        if not nombre.startswith(fuera): lista.append((nombre, ruta))
lista += mapas.arma(os.path.join(datos, 'data/minimapas'), os.path.dirname(destino) + '/mapas')
suma = hashlib.sha256(quiere.encode())
with zipfile.ZipFile(destino + '/mod.zip', 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for nombre, ruta in sorted(lista):
        b = open(ruta, 'rb').read(); suma.update(nombre.encode() + hashlib.sha256(b).digest())
        i = zipfile.ZipInfo(nombre); i.compress_type = zipfile.ZIP_DEFLATED; z.writestr(i, b)
json.dump({'id': suma.hexdigest()[:16], 'mod': os.environ['MOD'], 'exe': quiere, 'textos': sha(datos + '/data/text/es/txt_dialog.dll'), 'bases': bases,
           'archivos': json.load(open(original))},
          open(destino + '/mod.json', 'w', encoding='utf-8'), ensure_ascii=False)
open(destino + '/actualizar.txt', 'w').write(os.environ.get('PRUEBA_URL') or 'https://github.com/Kaiserbt/reloaded-player/releases/latest/download')
print(len(lista), 'archivos del mod y', len(bases) - 1, 'parches')
P
cp -r "$aqui/res" "$t/res"; cp "$aqui/../app/novedades.txt" "$t/assets/novedades.txt"
python "$aqui/arte.py" "$exe" "${GMK:-${exe%.exe}.gmk}" "$t/res"
cp "$aqui/AndroidManifest.xml" "$t/AndroidManifest.xml"
[ -z "$PRUEBA_URL" ] || sed -i 's/<application /<application android:usesCleartextTraffic="true" /' "$t/AndroidManifest.xml"
"$bt/aapt2.exe" compile --dir "$t/res" -o "$t/res.zip"
"$bt/aapt2.exe" link -o "$t/base.apk" -I "$plataforma" --manifest "$t/AndroidManifest.xml" -A "$t/assets" -0 zip -0 bin --java "$t/r" \
  --min-sdk-version 28 --target-sdk-version 35 --version-code "$CODIGO" --version-name "$VERSION" "$t/res.zip"
"$JAVA_HOME/bin/javac" -nowarn -source 11 -target 11 -classpath "$plataforma" -encoding UTF-8 -d "$t/clases" "$t"/r/io/github/kaiserbt/reloadedplayer/R.java "$aqui"/java/io/github/kaiserbt/reloadedplayer/*.java 2> "$t/javac.txt" || { cat "$t/javac.txt"; exit 1; }
"$JAVA_HOME/bin/jar" cf "$t/clases.jar" -C "$t/clases" .
"$JAVA_HOME/bin/java" -cp "$bt/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 28 --lib "$plataforma" --output "$t/dex" "$t/clases.jar"
python - "$t" "$@" <<'P'
import sys, zipfile
t = sys.argv[1]
with zipfile.ZipFile(t + '/base.apk', 'a', zipfile.ZIP_DEFLATED) as z:
    z.write(t + '/dex/classes.dex', 'classes.dex')
    for par in sys.argv[2:]:
        abi, so = par.split('=', 1); z.write(so, f'lib/{abi}/libgm8emulator.so')
P
"$bt/zipalign.exe" -f 4 "$t/base.apk" "$t/alineada.apk"
clave="$ANDROID_USER_HOME/debug.keystore"
if [ ! -f "$clave" ]; then mkdir -p "$ANDROID_USER_HOME"; "$JAVA_HOME/bin/keytool" -genkeypair -keystore "$clave" -storepass android -keypass android -alias androiddebugkey -dname "CN=Android Debug,O=Android,C=US" -keyalg RSA -validity 10000; fi
if [ -n "$FIRMA" ]; then
  # la clave de depuración queda solo como la anterior: así se instala encima de las 0.1 y 0.2
  propia=(--next-signer --ks "$FIRMA/firma.keystore" --ks-pass "file:$FIRMA/contrasena.txt" --lineage "$FIRMA/linaje.bin" --rotation-min-sdk-version 28)
fi
"$JAVA_HOME/bin/java" -jar "$bt/lib/apksigner.jar" sign --out "$salida" --ks "$clave" --ks-pass pass:android "${propia[@]}" "$t/alineada.apk"
python - "$salida" <<'P'
import hashlib, json, os, sys
b = open(sys.argv[1], 'rb').read()
json.dump({'codigo': int(os.environ['CODIGO']), 'version': os.environ['VERSION'], 'mod': os.environ['MOD'], 'archivo': 'ReloadedPlayer-Android.apk',
           'tamano': len(b), 'sha256': hashlib.sha256(b).hexdigest(), 'notas': os.environ.get('NOTAS', '')},
          open(os.path.join(os.path.dirname(sys.argv[1]), 'android.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
P
rm -rf "$t"; ls -la "$salida"
