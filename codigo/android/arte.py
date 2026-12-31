# Saca del juego el logo y el icono de la app: arte.py <exe> <gmk> <res de salida>
# No van en el repositorio, son del juego.
import io, os, struct, sys
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'herramientas_mod'))
from gmk import GMK
from PIL import Image, ImageDraw
exe, gmk, res = sys.argv[1:]
g = GMK(gmk)

def cuadro(nombre):
    i = next(i for i in range(g.res['sprites'][1]) if g.name('sprites', i) == nombre)
    d = g.raw('sprites', i); p = 8 + struct.unpack_from('<i', d, 4)[0] + 8 + 4 + 12
    _, w, h, l = struct.unpack_from('<4i', d, p)
    return Image.frombytes('RGBA', (w, h), d[p + 16:p + 16 + l], 'raw', 'BGRA')

def grande(im, n): return im.resize((im.width * n, im.height * n), Image.NEAREST)

def icono():
    b = open(exe, 'rb').read(); u = lambda o, f='<I': struct.unpack_from(f, b, o)[0]
    pe = u(0x3c); tabla = pe + 24 + u(pe + 20, '<H')
    zonas = [struct.unpack_from('<4I', b, tabla + 40 * i + 8) for i in range(u(pe + 6, '<H'))]
    sitio = lambda r: next(r - v + p for t, v, n, p in zonas if v <= r < v + max(t, n))
    raiz = sitio(u(pe + 24 + 96 + 16))
    def hijos(o): return [(u(o + 16 + 8 * i), raiz + (u(o + 20 + 8 * i) & 0x7fffffff)) for i in range(u(o + 12, '<H') + u(o + 14, '<H'))]
    hojas = [hijos(o)[0][1] for t, r in hijos(raiz) if t == 3 for _, o in hijos(r)]
    d = max((b[sitio(u(o)):sitio(u(o)) + u(o + 4)] for o in hojas), key=len)
    if d[:4] == b'\x89PNG': return Image.open(io.BytesIO(d)).convert('RGBA')
    _, w, h, planos, bits = struct.unpack_from('<3I2H', d)
    ico = struct.pack('<3H4B2H2I', 0, 1, 1, w % 256, h // 2 % 256, 0, 0, planos, bits, len(d), 22) + d
    return Image.open(io.BytesIO(ico)).convert('RGBA')

os.makedirs(res + '/drawable-nodpi', exist_ok=True)
a, b = grande(cuadro('spr_title'), 4), grande(cuadro('spr_title2'), 5)
logo = Image.new('RGBA', (a.width, a.height + b.height + 12)); logo.paste(a, (0, 0)); logo.paste(b, ((a.width - b.width) // 2, a.height + 12), b)
logo.save(res + '/drawable-nodpi/logo.png')
# la Poké Ball del icono, sola, para que cada celular le dé su forma
bola = icono().resize((768, 768), Image.NEAREST); mascara = Image.new('L', bola.size); ImageDraw.Draw(mascara).ellipse((116, 116, 652, 652), fill=255)
bola.putalpha(mascara); bola = bola.crop((112, 112, 656, 656)).resize((236, 236), Image.LANCZOS)
frente = Image.new('RGBA', (432, 432)); frente.paste(bola, (98, 98), bola); frente.save(res + '/drawable-nodpi/icono_frente.png')
