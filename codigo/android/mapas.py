"""Los minimapas del mapa en vivo, en pequeño: en PC pesan 62 MB y en la app se ven a una cuarta parte de la pantalla.

Mismo formato que en PC (LMPK, en app/src/modpack.rs), con JPEG en vez de PNG.
"""
import io, os, struct
from PIL import Image

ANCHO, ALTO, CALIDAD = 180, 144, 82  # lo que ocupa en la pantalla del juego (640 x 360)


def arma(origen, destino):
    """Escribe el paquete en `destino` y devuelve [(nombre dentro del juego, ruta)]."""
    numeros = sorted(int(a[:-4]) for a in os.listdir(origen) if a.endswith('.png') and a[:-4].isdigit())
    if not numeros:
        raise SystemExit(f'ERROR: no hay minimapas en {origen}')
    dibujos = []
    for n in numeros:
        with Image.open(f'{origen}/{n}.png') as i:
            i = i.convert('RGB')
        i.thumbnail((ANCHO, ALTO), Image.LANCZOS)
        b = io.BytesIO()
        i.save(b, 'JPEG', quality=CALIDAD, optimize=True)
        dibujos.append(b.getvalue())
    os.makedirs(destino, exist_ok=True)
    ruta = f'{destino}/mapas_1.dat'
    with open(ruta, 'wb') as s:
        s.write(b'LMPK' + struct.pack('<I', len(numeros)))
        lugar = 8 + 12 * len(numeros)
        for n, d in zip(numeros, dibujos):
            s.write(struct.pack('<III', n, lugar, len(d)))
            lugar += len(d)
        s.write(b''.join(dibujos))
    print(f'{len(numeros)} mapas, {lugar / 1e6:.1f} MB')
    return [('livemap_mapas/mapas_1.dat', ruta)]
