package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.widget.ImageView;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

/** Las opciones de la app. Las escribe el inicio antes de abrir el juego, que solo las lee. */
final class Ajustes {
    static final String[] PORTADAS = {"Pradera", "Isla", "Playa", "Muelle", "Hielo", "Piscina"};
    /** Los de data/battleback/realistic, en el mismo orden. */
    static final int[] FONDOS = {1, 1005, 1011, 1006, 1016, 1015};
    static final String[] LETRAS = {"Segoe", "Verdana", "Trebuchet", "Arial", "Tahoma", "Píxel", "La original del juego"};
    private static final String[] LETRAS_MOTOR = {"segoe", "verdana", "trebuchet", "arial", "tahoma", "pixel", null};

    /** Clave, texto y valor de fábrica. */
    static final Object[][] INTERRUPTORES = {
        {"nitida", "Imagen nítida", true},
        {"suave", "Movimiento más fluido (gasta más batería)", false},
        {"menus", "Menús con diseño nuevo", true},
        {"mapa", "Mapa arriba a la derecha (mantén el dedo en él para ir ahí)", true},
        {"mapaChico", "Mapa pequeño", true},
        {"colores", "Botones de colores", true},
        {"vibra", "Vibrar al tocar los botones", true},
        {"teclado", "Abrir el teclado solo cuando haya que escribir", true},
        {"actualizar", "Buscar versiones nuevas al abrir la app", true},
    };

    final SharedPreferences datos;

    Ajustes(Context c) {
        datos = c.getSharedPreferences("ajustes", Context.MODE_PRIVATE);
    }

    boolean es(String clave) {
        for (Object[] i : INTERRUPTORES) {
            if (i[0].equals(clave)) {
                return datos.getBoolean(clave, (Boolean) i[2]);
            }
        }
        throw new IllegalArgumentException(clave);
    }

    /** Lo visibles que son los botones, de 20 a 100. */
    int opacidad() {
        return datos.getInt("opacidad", 70);
    }

    int portada() {
        return Math.min(datos.getInt("portada", 0), FONDOS.length - 1);
    }

    /** Son fondos de combate del juego: sin él, queda lisa. */
    void pintarPortada(Activity a, ImageView donde) {
        File f = new File(a.getFilesDir(), "juego/data/battleback/realistic/" + FONDOS[portada()] + ".gif");
        donde.setBackgroundColor(0xFF4A2C82);
        new Thread(() -> {
            Bitmap b = BitmapFactory.decodeFile(f.getPath());
            a.runOnUiThread(() -> donde.setImageBitmap(b));
        }).start();
    }

    int letra() {
        return Math.min(datos.getInt("letra", 0), LETRAS.length - 1);
    }

    List<String> opciones() {
        List<String> o = new ArrayList<>(java.util.Arrays.asList("--fullscreen"));
        if (!es("mapa")) o.add("--no-livemap");
        if (es("mapaChico")) java.util.Collections.addAll(o, "--livemap-size", "0.18");
        if (es("nitida")) o.add("--sharp");
        if (es("suave")) o.add("--smooth");
        if (es("menus")) o.add("--modern-menus");
        String l = LETRAS_MOTOR[letra()];
        if (l == null) {
            o.add("--original-font");
        } else {
            o.add("--letters");
            o.add(l);
        }
        return o;
    }
}
