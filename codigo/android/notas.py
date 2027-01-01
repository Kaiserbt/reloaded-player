# notas.py: lo que enseña la app en «Hay una versión nueva», del primer bloque de app/novedades.txt (allí se explica el formato).
import os, re, sys
MESES = 'enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre'.split()

def notas(texto):
    fecha, juntos, temas = None, False, []
    for l in (l.strip().lstrip('\ufeff') for l in texto.splitlines()):
        if not l or l.startswith('#'): continue
        if l.startswith('=='):
            if fecha is not None: break
            c = [x.strip() for x in l[2:].split('|')]; juntos = c[3:4] == ['juntos']
            d = re.fullmatch(r'(\d{4})-(\d\d)-(\d\d)', c[2]); fecha = f'{int(d[3])} de {MESES[int(d[2]) - 1]} de {d[1]}' if d else ''
        elif l.startswith('['): temas.append((l.strip('[]'), []))
        else: temas[-1][1].append(l)
    s = [x for x in (fecha, juntos and 'Obligatoria para jugar juntos: los dos necesitan esta versión.') if x]
    s += [t + '\n' + '\n'.join(ls) for t, ls in temas if t != 'Launcher']
    return '\n\n'.join(s)

if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf-8')
    print(notas(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'app', 'novedades.txt'), encoding='utf-8').read()))
