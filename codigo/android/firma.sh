#!/bin/bash
# Crea la clave con la que se firma la app: firma.sh <carpeta nueva>. Necesita entorno.sh.
# Deja firma.keystore, contrasena.txt (al azar) y linaje.bin (la prueba, firmada con la clave de depuración, de que esta la
# sustituye). Sin los dos primeros no se puede volver a actualizar la app: hay que guardar una copia fuera del PC.
set -e
f=$1
[ ! -e "$f" ] || { echo "ya existe $f: no se toca"; exit 1; }
mkdir -p "$f"
python -c "import secrets, sys; open(sys.argv[1], 'w').write(secrets.token_urlsafe(24))" "$f/contrasena.txt"
"$JAVA_HOME/bin/keytool" -genkeypair -keystore "$f/firma.keystore" -storetype PKCS12 -storepass:file "$f/contrasena.txt" -alias reloaded \
  -dname "CN=Reloaded Player" -keyalg RSA -keysize 4096 -validity 18250
# la anterior ya no puede firmar versiones nuevas (rollback) ni entrar en los datos
"$JAVA_HOME/bin/java" -jar "$ANDROID_HOME/build-tools/37.0.0/lib/apksigner.jar" rotate --out "$f/linaje.bin" \
  --old-signer --ks "$ANDROID_USER_HOME/debug.keystore" --ks-pass pass:android --set-rollback false --set-shared-uid false --set-permission false --set-auth false \
  --new-signer --ks "$f/firma.keystore" --ks-pass "file:$f/contrasena.txt"
echo "clave creada en $f"
