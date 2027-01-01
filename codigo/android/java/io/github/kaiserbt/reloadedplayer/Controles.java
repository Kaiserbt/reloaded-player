package io.github.kaiserbt.reloadedplayer;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.Build;
import android.text.InputType;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Toast;
import java.util.HashMap;
import java.util.Map;

/** Stick o cruceta y botones sobre el juego. Tocar en otro sitio es usar el ratón. Al editar, se mueven en vez de pulsarse. */
final class Controles extends View {
    /** El juego mira dónde está el ratón antes de atender el clic, y un toque corto tiene que durar algo. */
    private static final int ESPERA_CLIC = 45, CLIC_MINIMO = 70;
    /** En los menús el clic espera a que se levante el dedo, por si iba a deslizar; quieto este tiempo, ya es un clic. */
    private static final int QUIETO = 250;
    /** Lo que dura cada flecha al deslizar y lo que se espera hasta la siguiente. */
    private static final int PASO = 50;
    /** En centésimas del alto: desde cuándo es deslizar y cuánto hay que mover el dedo por cada fila. */
    private static final float DESLIZA = 2.5f, FILA = 4;
    /** Cada cuánto se mira si el juego pide texto. */
    private static final int MIRAR = 150;
    static final float MENOR = 3, MAYOR = 32;

    /** Avisa a la barra de edición de que se tocó otro control. */
    interface Eleccion {
        void cambio();
    }

    private final Ajustes ajustes;
    private Disposicion d;
    /** Qué botón tiene cada dedo. */
    private final Map<Integer, Boton> dedos = new HashMap<>();
    private final Paint pintura = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path flecha = new Path();
    private final RectF hueco = new RectF();
    /** Un centésimo del alto, en píxeles. */
    private float u = 1;
    private int dedoCruceta = -1, dedoRaton = -1;
    /** Las flechas pulsadas, un bit cada una (flechas). */
    private int direccion;
    private float dedoX, dedoY;
    /** Dónde está la palanca del stick, de -1 a 1. */
    private float px, py;
    private boolean extras;
    private long clic;
    /** El toque que aún puede ser clic o deslizar: dónde empezó, y cuántas filas faltan por mover. */
    private boolean porVer, deslizando;
    private float toqueX, toqueY;
    private int filas;
    private long libre;
    private final Runnable sostener = () -> {
        if (porVer) {
            porVer = false;
            pulsarRaton(toqueX, toqueY);
        }
    };
    private final Runnable mover = this::moverFila;
    /** Lo que se escribe en el juego, o null; y si ya se abrió el teclado para eso. */
    private String escrito;
    private boolean abierto;

    private Eleccion alElegir;
    /** El botón elegido al editar, o si es la cruceta. */
    private Boton elegido;
    private boolean elegidaCruceta;
    private float dx, dy, separacion;

    Controles(Context c) {
        super(c);
        ajustes = new Ajustes(c);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    protected void onSizeChanged(int w, int h, int ow, int oh) {
        u = h / 100f;
        // la de fábrica se rehace con cada tamaño: al abrir, la pantalla todavía no está completa
        if (d == null || !d.propia) {
            d = Disposicion.leer(getContext(), w / u);
        }
    }

    private void dentro(Boton b) {
        b.x = limite(b.x, getWidth() / u / 2 - b.r * 0.6f);
        b.y = limite(b.y, 50 - b.r * 0.6f);
    }

    private static float limite(float v, float tope) {
        return Math.max(-tope, Math.min(tope, v));
    }

    // En otra pantalla, o mientras se abre, nada queda fuera; el sitio guardado no cambia.

    private float enX(float x, float r) {
        return getWidth() / 2f + limite(x, getWidth() / u / 2 - r * 0.6f) * u;
    }

    private float enY(float y, float r) {
        return getHeight() / 2f + limite(y, 50 - r * 0.6f) * u;
    }

    private boolean seVe(Boton b) {
        return alElegir != null || escrito == null && (extras || !b.extra);
    }

    // Dibujo

    @Override
    protected void onDraw(Canvas c) {
        if (d == null) {
            return;
        }
        float cx = enX(d.x, d.r), cy = enY(d.y, d.r), cr = d.r * u;
        pieza(c, cx, cy, cr, cr, cr, 0x1A1826, 0.55f, false, elegidaCruceta);
        if (d.stick) {
            float kx = cx + px * cr * 0.6f, ky = cy + py * cr * 0.6f, kr = cr * 0.42f;
            pieza(c, kx, ky, kr, kr, kr, direccion != 0 ? 0x9D3BEA : 0x6B6880, 0.95f, direccion != 0, false);
        }
        for (int i = 0; i < 4; i++) {
            c.save();
            c.rotate(90 * i, cx, cy);
            float punta = d.stick ? 0.95f : 0.85f, base = d.stick ? 0.8f : 0.5f, alto = d.stick ? 0.1f : 0.24f;
            flecha.rewind();
            flecha.moveTo(cx - cr * punta, cy);
            flecha.lineTo(cx - cr * base, cy - cr * alto);
            flecha.lineTo(cx - cr * base, cy + cr * alto);
            flecha.close();
            pintura.setStyle(Paint.Style.FILL);
            pintura.setColor(tono(0xFFFFFFFF, (direccion >> i & 1) != 0 ? 1.4f : 0.8f));
            c.drawPath(flecha, pintura);
            c.restore();
        }
        for (Boton b : d.botones) {
            if (seVe(b)) {
                boolean on = b.baja || b.teclas[0] == Boton.MAS && extras && alElegir == null;
                float x = enX(b.x, b.r), y = enY(b.y, b.r), r = b.r * u, medio = r * b.ancho();
                float alto = b.forma() == Boton.ALARGADO ? r * 0.85f : r;
                float esquina = b.forma() == Boton.CUADRADO ? r * 0.35f : alto;
                pieza(c, x, y, medio, alto, esquina, b.tono(ajustes.es("colores")), 0.8f, on, b == elegido);
                pintura.setColor(tono(0xFFFFFFFF, b.extra && alElegir != null ? 0.8f : 1.3f));
                String leyenda = b.r >= 5 ? b.leyenda() : null;
                float letra = b.nombre.length() == 1 ? b.r * u : Math.min(b.r * 0.72f, 2.8f * b.r * b.ancho() / b.nombre.length()) * u;
                texto(c, b.nombre, x, leyenda == null ? y : y - r * 0.14f, letra);
                if (leyenda != null) {
                    pintura.setColor(tono(0xFFFFFFFF, 1));
                    texto(c, leyenda, x, y + alto * 0.55f, r * 0.3f);
                }
            }
        }
        if (escrito != null && tecladoVisible()) {
            tira(c);
        }
    }

    private int tono(int color, float cuanto) {
        int a = Math.min(255, Math.round(255 * cuanto * ajustes.opacidad() / 100f));
        return Color.argb(a, Color.red(color), Color.green(color), Color.blue(color));
    }

    private void texto(Canvas c, String t, float x, float y, float alto) {
        pintura.setTextAlign(Paint.Align.CENTER);
        pintura.setStyle(Paint.Style.FILL);
        pintura.setTextSize(alto);
        c.drawText(t, x, y - (pintura.ascent() + pintura.descent()) / 2, pintura);
    }

    /** Un botón con sombra, relieve y borde; pulsado se aclara y se hunde. */
    private void pieza(Canvas c, float x, float y, float medio, float alto, float esquina, int color, float cuanto,
            boolean pulsado, boolean elegido) {
        pintura.setStyle(Paint.Style.FILL);
        if (!pulsado) {
            pintura.setColor(tono(0xFF000000, 0.35f));
            caja(c, x, y + alto * 0.1f, medio, alto, esquina);
        } else {
            medio *= 0.94f;
            alto *= 0.94f;
        }
        int claro = tono(mezcla(color, 0xFFFFFF, pulsado ? 0.55f : 0.28f), pulsado ? 1.35f : cuanto);
        int oscuro = tono(mezcla(color, 0x000000, pulsado ? 0 : 0.35f), pulsado ? 1.35f : cuanto);
        pintura.setColor(0xFFFFFFFF);
        pintura.setShader(new LinearGradient(x, y - alto, x, y + alto, claro, oscuro, Shader.TileMode.CLAMP));
        caja(c, x, y, medio, alto, esquina);
        pintura.setShader(null);
        pintura.setStyle(Paint.Style.STROKE);
        pintura.setStrokeWidth(elegido ? u : Math.max(2, u / 3));
        pintura.setColor(elegido ? 0xFFFFD54A : tono(mezcla(color, 0xFFFFFF, 0.7f), 0.9f));
        caja(c, x, y, medio, alto, esquina);
        pintura.setStyle(Paint.Style.FILL);
    }

    private void caja(Canvas c, float x, float y, float medio, float alto, float esquina) {
        hueco.set(x - medio, y - alto, x + medio, y + alto);
        c.drawRoundRect(hueco, esquina, esquina, pintura);
    }

    private static int mezcla(int a, int b, float cuanto) {
        int r = Math.round(Color.red(a) + (Color.red(b) - Color.red(a)) * cuanto);
        int g = Math.round(Color.green(a) + (Color.green(b) - Color.green(a)) * cuanto);
        int z = Math.round(Color.blue(a) + (Color.blue(b) - Color.blue(a)) * cuanto);
        return Color.rgb(r, g, z);
    }

    /** Con el teclado abierto, a la derecha salen los botones del celular. */
    private float finTira() {
        return getWidth() - 14 * u;
    }

    /** Lo escrito, arriba, porque el teclado tapa medio juego. */
    private void tira(Canvas c) {
        float w = finTira();
        pintura.setStyle(Paint.Style.FILL);
        pintura.setColor(0xF0181428);
        c.drawRect(0, 0, getWidth(), 16 * u, pintura);
        for (int i = 0; i < 2; i++) {
            pintura.setColor(i == 0 ? 0xFF3A2F5C : 0xFF8A2BE2);
            c.drawRoundRect(w - (54 - 27 * i) * u, 2.5f * u, w - (30 - 27 * i) * u, 13.5f * u, 2 * u, 2 * u, pintura);
        }
        pintura.setColor(Color.WHITE);
        texto(c, "Pegar", w - 42 * u, 8 * u, 5 * u);
        texto(c, "Aceptar", w - 15 * u, 8 * u, 5 * u);
        texto(c, escrito.isEmpty() ? "Escribe aquí" : escrito, (w - 54 * u) / 2, 8 * u, 7 * u);
    }

    // Tocar

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (d == null) {
            return true;
        }
        if (alElegir != null) {
            editar(e);
            invalidate();
            return true;
        }
        int i = e.getActionIndex(), dedo = e.getPointerId(i);
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                baja(dedo, e.getX(i), e.getY(i));
                break;
            case MotionEvent.ACTION_MOVE:
                for (int n = 0; n < e.getPointerCount(); n++) {
                    if (e.getPointerId(n) == dedoCruceta) {
                        apuntar(e.getX(n), e.getY(n));
                    } else if (e.getPointerId(n) == dedoRaton) {
                        arrastra(e.getX(n), e.getY(n));
                    }
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                sube(dedo, e.getX(i), e.getY(i));
                break;
            case MotionEvent.ACTION_CANCEL:
                porVer = false; // el gesto era del sistema: no es un clic
                for (int n = 0; n < e.getPointerCount(); n++) {
                    sube(e.getPointerId(n), e.getX(n), e.getY(n));
                }
                break;
            default:
        }
        invalidate();
        return true;
    }

    private Boton boton(float x, float y) {
        Boton mejor = null;
        double cerca = 1.15;
        for (Boton b : d.botones) {
            double lejos = Math.hypot((x - enX(b.x, b.r)) / b.ancho(), y - enY(b.y, b.r)) / (b.r * u);
            if (seVe(b) && lejos <= cerca) {
                mejor = b;
                cerca = lejos;
            }
        }
        return mejor;
    }

    private boolean enCruceta(float x, float y) {
        return Math.hypot(x - enX(d.x, d.r), y - enY(d.y, d.r)) <= d.r * u * 1.2f;
    }

    private void vibrar() {
        if (ajustes.es("vibra")) {
            performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY);
        }
    }

    private void baja(int dedo, float x, float y) {
        if (escrito != null && tecladoVisible() && y < 16 * u) {
            if (x > finTira() - 28.5f * u) {
                pulsar(0x0D);
            } else if (x > finTira() - 55.5f * u) {
                pegar();
            }
            return;
        }
        Boton b = boton(x, y);
        if (b != null) {
            vibrar();
            if (b.teclas[0] == Boton.TECLADO) {
                abrirTeclado();
            } else if (b.teclas[0] == Boton.MAS) {
                extras = !extras;
            } else if (b.fijo) {
                teclas(b, !b.baja);
            } else {
                dedos.put(dedo, b);
                teclas(b, true);
            }
        } else if (dedoCruceta < 0 && enCruceta(x, y)) {
            dedoCruceta = dedo;
            vibrar();
            apuntar(x, y);
        } else if (dedoRaton < 0) {
            dedoRaton = dedo;
            deslizando = false;
            porVer = !Motor.camina();
            if (porVer) {
                toqueX = x;
                toqueY = y;
                Motor.toque(0, x, y);
                postDelayed(sostener, QUIETO);
            } else {
                pulsarRaton(x, y);
            }
        }
    }

    private void pulsarRaton(float x, float y) {
        clic = System.currentTimeMillis() + ESPERA_CLIC;
        Motor.toque(0, x, y);
        postDelayed(() -> Motor.toque(1, x, y), ESPERA_CLIC);
    }

    /** En un menú, mover el dedo arriba o abajo pasa filas con las flechas, sin tocar la opción donde empezó. */
    private void arrastra(float x, float y) {
        if (deslizando) {
            int n = (int) ((toqueY - y) / (FILA * u));
            if (n != 0) {
                toqueY -= n * FILA * u;
                filas += n;
                removeCallbacks(mover);
                post(mover);
            }
            return;
        }
        if (porVer) {
            float h = Math.abs(x - toqueX), v = Math.abs(y - toqueY);
            if (Math.max(h, v) < DESLIZA * u) {
                return;
            }
            porVer = false;
            removeCallbacks(sostener);
            if (v > h) {
                deslizando = true;
                return;
            }
            pulsarRaton(toqueX, toqueY);
        }
        Motor.toque(0, x, y);
    }

    private void moverFila() {
        if (filas == 0 || System.currentTimeMillis() < libre) {
            if (filas != 0) {
                postDelayed(mover, PASO);
            }
            return;
        }
        int tecla = filas > 0 ? 0x28 : 0x26;
        filas -= Integer.signum(filas);
        libre = System.currentTimeMillis() + 2 * PASO;
        Motor.tecla(tecla, true);
        postDelayed(() -> Motor.tecla(tecla, false), PASO);
        postDelayed(mover, 2 * PASO);
    }

    private void sube(int dedo, float x, float y) {
        Boton b = dedos.remove(dedo);
        if (b != null) {
            if (!dedos.containsValue(b)) {
                teclas(b, false);
            }
        } else if (dedo == dedoCruceta) {
            dedoCruceta = -1;
            px = py = 0;
            girar(0);
        } else if (dedo == dedoRaton) {
            dedoRaton = -1;
            removeCallbacks(sostener);
            if (deslizando) {
                deslizando = false;
                return;
            }
            if (porVer) {
                porVer = false;
                pulsarRaton(toqueX, toqueY);
            }
            postDelayed(() -> Motor.toque(2, x, y), Math.max(0, clic + CLIC_MINIMO - System.currentTimeMillis()));
        }
    }

    /** Las combinaciones se pulsan en orden y se sueltan al revés. */
    private void teclas(Boton b, boolean baja) {
        if (b.baja == baja) {
            return;
        }
        b.baja = baja;
        for (int i = 0; i < b.teclas.length; i++) {
            Motor.tecla(b.teclas[baja ? i : b.teclas.length - 1 - i], baja);
        }
    }

    private void apuntar(float x, float y) {
        dedoX = x;
        dedoY = y;
        float h = (x - enX(d.x, d.r)) / (d.r * u), v = (y - enY(d.y, d.r)) / (d.r * u), n = (float) Math.hypot(h, v);
        px = h / Math.max(1, n);
        py = v / Math.max(1, n);
        if (n < (d.stick ? 0.28f : 0.2f)) {
            girar(0);
            return;
        }
        // al caminar o pelear, 8 direcciones; en los menús 4, para que un dedo torcido no elija ni vuelva atrás
        boolean ocho = Motor.camina();
        double paso = ocho ? 45 : 90, angulo = Math.toDegrees(Math.atan2(v, h));
        int nueva = 0;
        double cerca = 360;
        for (int i = 0; i < 360 / paso; i++) {
            double lejos = Math.abs(Math.IEEEremainder(angulo - i * paso, 360));
            int flechas = flechas((int) (i * paso));
            // sigue la que llevaba un poco más, para que no salte de una a otra
            if (flechas == direccion) {
                lejos -= 12;
            }
            if (lejos < cerca) {
                cerca = lejos;
                nueva = flechas;
            }
        }
        girar(nueva);
    }

    /** Las flechas de ese ángulo (0 es la derecha, 90 abajo): el bit 0 es la izquierda, y siguen arriba, derecha y abajo. */
    private static int flechas(int angulo) {
        int r = 0;
        if (angulo > 90 && angulo < 270) {
            r |= 1;
        }
        if (angulo > 180) {
            r |= 2;
        }
        if (angulo < 90 || angulo > 270) {
            r |= 4;
        }
        if (angulo > 0 && angulo < 180) {
            r |= 8;
        }
        return r;
    }

    private void girar(int nueva) {
        for (int si = 0; si < 2; si++) {
            for (int i = 0; i < 4; i++) {
                if (((nueva ^ direccion) >> i & 1) != 0 && (nueva >> i & 1) == si) {
                    Motor.tecla(0x25 + i, si == 1);
                }
            }
        }
        direccion = nueva;
    }

    /** Suelta todo, también lo que se queda pulsado. */
    void soltar() {
        dedos.clear();
        dedoCruceta = dedoRaton = -1;
        porVer = deslizando = false;
        filas = 0;
        removeCallbacks(sostener);
        px = py = 0;
        girar(0);
        if (d != null) {
            for (Boton b : d.botones) {
                teclas(b, false);
            }
        }
        invalidate();
    }

    // Editar

    void editar(Eleccion alElegir) {
        if (alElegir != null && this.alElegir == null && dedos.size() + direccion > 0) {
            soltar();
        }
        this.alElegir = alElegir;
        elegido = null;
        elegidaCruceta = false;
        invalidate();
    }

    Disposicion disposicion() {
        return d;
    }

    Boton elegido() {
        return elegido;
    }

    boolean elegidaCruceta() {
        return elegidaCruceta;
    }

    private void editar(MotionEvent e) {
        float x = e.getX(), y = e.getY();
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                elegido = boton(x, y);
                elegidaCruceta = elegido == null && enCruceta(x, y);
                dx = elegido != null ? elegido.x - x / u : d.x - x / u;
                dy = elegido != null ? elegido.y - y / u : d.y - y / u;
                d.propia |= elegido != null || elegidaCruceta;
                alElegir.cambio();
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                separacion = separacion(e);
                d.propia = true;
                break;
            case MotionEvent.ACTION_MOVE:
                if (e.getPointerCount() > 1) {
                    // dos dedos: tamaño
                    float s = separacion(e);
                    tamano((s - separacion) / u / 2);
                    separacion = s;
                } else if (separacion == 0 && elegido != null) {
                    elegido.x = x / u + dx;
                    elegido.y = y / u + dy;
                    dentro(elegido);
                } else if (separacion == 0 && elegidaCruceta) {
                    d.x = limite(x / u + dx, getWidth() / u / 2 - d.r * 0.6f);
                    d.y = limite(y / u + dy, 50 - d.r * 0.6f);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                separacion = 0;
                break;
            default:
        }
    }

    private static float separacion(MotionEvent e) {
        return (float) Math.max(1, Math.hypot(e.getX(0) - e.getX(1), e.getY(0) - e.getY(1)));
    }

    void tamano(float mas) {
        if (elegido != null) {
            elegido.r = Math.max(MENOR, Math.min(MAYOR, elegido.r + mas));
        } else if (elegidaCruceta) {
            d.r = Math.max(MENOR * 3, Math.min(MAYOR, d.r + mas));
        }
        invalidate();
    }

    void agregar(int i) {
        d.propia = true;
        Boton b = Boton.de(i);
        // cada nuevo al lado del anterior, para que no queden uno encima de otro
        b.x = (d.botones.size() % 5 - 2) * 16;
        b.y = 28;
        b.r = 7;
        d.botones.add(b);
        elegido = b;
        elegidaCruceta = false;
        alElegir.cambio();
        invalidate();
    }

    /** Pasa el elegido al color o a la forma siguiente. */
    void cambiar(boolean forma) {
        d.propia = true;
        if (forma) {
            elegido.forma = (elegido.forma + 1) % Boton.FORMAS.length;
        } else {
            elegido.color = (elegido.color + 1) % Boton.COLORES.length;
        }
        invalidate();
    }

    void quitar() {
        d.botones.remove(elegido);
        elegido = null;
        alElegir.cambio();
        invalidate();
    }

    void deFabrica() {
        d = Disposicion.fabrica(getWidth() / u);
        elegido = null;
        elegidaCruceta = false;
        alElegir.cambio();
        invalidate();
    }

    // Escribir: el teclado del celular se abre solo cuando el juego pide texto.

    private final Runnable mirar = new Runnable() {
        @Override
        public void run() {
            String copia = Motor.copiado();
            if (copia != null && !copia.isEmpty()) {
                portapapeles().setPrimaryClip(ClipData.newPlainText("código", copia));
                Toast.makeText(getContext(), "Copiado: " + copia, Toast.LENGTH_SHORT).show();
            }
            if (dedoCruceta >= 0) {
                // puede haberse abierto un menú con el dedo puesto
                apuntar(dedoX, dedoY);
            }
            String ahora = Motor.escribiendo();
            if (ahora == null ? escrito != null : !ahora.equals(escrito)) {
                escrito = ahora;
                invalidate();
            }
            if (ahora != null && !abierto && ajustes.es("teclado") && hasWindowFocus()) {
                abierto = true;
                abrirTeclado();
            } else if (ahora == null && abierto) {
                abierto = false;
                metodo().hideSoftInputFromWindow(getWindowToken(), 0);
            }
            postDelayed(this, MIRAR);
        }
    };

    /** Solo con el juego en marcha. */
    void vigilar(boolean si) {
        removeCallbacks(mirar);
        if (si) {
            post(mirar);
        }
    }

    private InputMethodManager metodo() {
        return getContext().getSystemService(InputMethodManager.class);
    }

    private ClipboardManager portapapeles() {
        return getContext().getSystemService(ClipboardManager.class);
    }

    private void abrirTeclado() {
        requestFocus();
        metodo().showSoftInput(this, 0);
    }

    private boolean tecladoVisible() {
        if (Build.VERSION.SDK_INT < 30) {
            return abierto;
        }
        WindowInsets w = getRootWindowInsets();
        return w != null && w.isVisible(WindowInsets.Type.ime());
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets w) {
        invalidate(); // el teclado se abrió o se cerró
        return super.onApplyWindowInsets(w);
    }

    private void pegar() {
        ClipData c = portapapeles().getPrimaryClip();
        CharSequence t = c == null || c.getItemCount() == 0 ? null : c.getItemAt(0).coerceToText(getContext());
        if (t != null) {
            Motor.texto(t.subSequence(0, Math.min(t.length(), 40)).toString().trim());
        }
    }

    // Teclado del celular: lo que se escribe va directo al juego.

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
        info.imeOptions = EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN;
        return new BaseInputConnection(this, false) {
            @Override
            public boolean commitText(CharSequence texto, int cursor) {
                Motor.texto(texto.toString());
                return true;
            }

            @Override
            public boolean deleteSurroundingText(int antes, int despues) {
                for (int i = 0; i < antes; i++) {
                    pulsar(0x08);
                }
                return true;
            }

            @Override
            public boolean sendKeyEvent(KeyEvent e) {
                if (e.getAction() != KeyEvent.ACTION_UP) {
                    return ((Juego) getContext()).dispatchKeyEvent(e);
                }
                postDelayed(() -> ((Juego) getContext()).dispatchKeyEvent(e), DURA);
                return true;
            }

            @Override
            public boolean performEditorAction(int accion) {
                pulsar(0x0D);
                return true;
            }
        };
    }

    /** Lo que dura una tecla del teclado del celular (ms): si se suelta en el mismo cuadro, el juego no la ve. */
    private static final int DURA = 100;

    private void pulsar(int tecla) {
        Motor.tecla(tecla, true);
        postDelayed(() -> Motor.tecla(tecla, false), DURA);
    }
}
