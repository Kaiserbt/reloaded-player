#!/bin/bash
# Compila la app entera con el mismo mod que lleva el launcher: publicar.sh <exe del mod> <datos del mod> <versión del mod> <carpeta>
# Deja en <carpeta> los dos archivos que se suben juntos: ReloadedPlayer-Android.apk y android.json. No sube nada.
# El número y las notas salen de version.txt. Lo llama compila.ps1 -Publicacion.
set -eo pipefail
export PATH="/usr/bin:/mingw64/bin:$PATH"
aqui="$(cd "$(dirname "$0")" && pwd -W)"
exe="$(cygpath -m "$1")" datos="$(cygpath -m "$2")" mod=$3 destino="$(cygpath -m "$4")"
raiz="$(cd "$aqui/../../.." && pwd -W)"            # Trabajo
. "$raiz/android/entorno.sh"
dato() { sed -n "s/^$1=//p" "$aqui/version.txt" | tr -d '\r'; }
export CODIGO="$(dato codigo)" VERSION="$(dato version)" NOTAS="$(dato notas)" MOD="$mod" PYTHONIOENCODING=utf-8
export FIRMA="${FIRMA:-$(cygpath -m "$USERPROFILE")/.reloaded-player/firma-android}"
[ -n "$CODIGO" ] && [ -n "$VERSION" ] || { echo "ERROR: falta codigo o version en version.txt"; exit 1; }
[ -f "$FIRMA/firma.keystore" ] || { echo "ERROR: no está la clave de la app: con otra no se actualizaría"; exit 1; }

# un código que no sube no llega a nadie
if p="$(curl -sfL --max-time 20 https://github.com/Kaiserbt/reloaded-player/releases/latest/download/android.json)"; then
  p="$(printf %s "$p" | python -c 'import json,sys; print(json.load(sys.stdin)["codigo"])')"
  [ "$CODIGO" -gt "$p" ] || { echo "ERROR: la app publicada ya es la $p: sube «codigo» en android/version.txt"; exit 1; }
  echo "app publicada: $p; esta: $CODIGO ($VERSION)"
else echo "AVISO: no se pudo mirar qué app hay publicada; esta es la $CODIGO ($VERSION)"; fi

(cd "$aqui/parche" && cargo +stable build --release --locked)
(cd "$aqui/../OpenGMK" && CARGO_PROFILE_RELEASE_STRIP=none cargo +stable rustc -p gm8emulator --lib --crate-type cdylib --release --target aarch64-linux-android)
mkdir -p "$CARGO_TARGET_DIR/apk" "$destino"
so="$CARGO_TARGET_DIR/apk/arm64.so"
"$B/llvm-strip.exe" -o "$so" "$CARGO_TARGET_DIR/aarch64-linux-android/release/libgm8emulator.so"
if grep -qa "FOTOS_LIBRE\|GUION" "$so"; then echo "ERROR: el motor es el de pruebas (fotos)"; exit 1; fi
bash "$aqui/arma.sh" "$exe" "$datos" "$raiz/android/copias.txt" "$destino/ReloadedPlayer-Android.apk" "arm64-v8a=$so"
rm -f "$destino/ReloadedPlayer-Android.apk.idsig"  # lo deja apksigner; no se publica

python - "$destino" "$exe" <<'P'
import hashlib, json, os, sys, zipfile
d, exe = sys.argv[1:]
sha = lambda b: hashlib.sha256(b).hexdigest()
b = open(d + '/ReloadedPlayer-Android.apk', 'rb').read(); a = json.load(open(d + '/android.json', encoding='utf-8'))
with zipfile.ZipFile(d + '/ReloadedPlayer-Android.apk') as z: m = json.loads(z.read('assets/mod.json'))
assert (a['sha256'], a['tamano']) == (sha(b), len(b)), 'android.json no corresponde a la app'
assert m['exe'] == sha(open(exe, 'rb').read()), 'la app no lleva el mismo mod que el launcher'
assert a['mod'] == m['mod'] == os.environ['MOD'] and a['codigo'] == int(os.environ['CODIGO'])
print('revisado: app', a['version'], 'con el mod', a['mod'], a['sha256'])
P
