package io.github.kaiserbt.reloadedplayer;

import android.content.Context;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Qué controles hay, dónde y de qué tamaño. En un archivo: lo leen el inicio y el juego, que son procesos distintos. */
final class Disposicion {
    final List<Boton> botones = new ArrayList<>();
    /** La cruceta o el stick. */
    float x, y, r;
    boolean stick;
    /** La cambió el jugador. */
    boolean propia;

    private static File archivo(Context c) {
        return new File(c.getFilesDir(), "controles.json");
    }

    /** La de fábrica, para una pantalla de esa anchura (en centésimas del alto). */
    static Disposicion fabrica(float ancho) {
        Disposicion d = new Disposicion();
        float w = ancho / 2;
        d.stick = true;
        d.r = 19;
        d.x = 24 - w;
        d.y = 25;
        d.poner("Z", w - 13, 26, 8.5f, false);
        d.poner("X", w - 31, 36, 8.5f, false);
        d.poner("C", w - 13, 6, 6.5f, false);
        d.poner("V", w - 31, 16, 6.5f, false);
        d.poner("Enter", w - 7, -43, 5, false);
        d.poner("Esp", w - 19, -43, 5, false);
        d.poner("Shift", w - 7, -31, 5, false);
        d.poner("Mapa", w - 20, -31, 5, false);
        d.poner("Abc", 7 - w, -43, 5, false);
        d.poner("Más", 19 - w, -43, 5, false);
        String[] extras = {"Esc", "O", "W", "G", "M", "Re", "Av", "Rápido", "Ctrl", "Guardar", "Cargar", "K",
            "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"};
        int fila = (extras.length + 1) / 2;
        float paso = Math.min(12, (ancho - 60) / fila);
        for (int i = 0; i < extras.length; i++) {
            d.poner(extras[i], (i % fila - (fila - 1) / 2f) * paso, -43 + 12 * (i / fila), Math.min(5, paso * 0.46f), true);
        }
        return d;
    }

    private void poner(String nombre, float x, float y, float r, boolean extra) {
        Boton b = Boton.de(nombre);
        b.x = x;
        b.y = y;
        b.r = r;
        b.extra = extra;
        botones.add(b);
    }

    static Disposicion leer(Context c, float ancho) {
        try {
            JSONObject j = new JSONObject(new String(Files.readAllBytes(archivo(c).toPath()), StandardCharsets.UTF_8));
            Disposicion d = new Disposicion();
            d.propia = true;
            d.stick = j.getBoolean("stick");
            d.x = (float) j.getDouble("x");
            d.y = (float) j.getDouble("y");
            d.r = (float) j.getDouble("r");
            JSONArray lista = j.getJSONArray("botones");
            for (int i = 0; i < lista.length(); i++) {
                JSONObject o = lista.getJSONObject(i);
                Boton b = Boton.de(o.getString("nombre"));
                if (b != null) {
                    b.x = (float) o.getDouble("x");
                    b.y = (float) o.getDouble("y");
                    b.r = (float) o.getDouble("r");
                    b.extra = o.optBoolean("extra");
                    b.fijo = o.optBoolean("fijo");
                    b.color = o.optInt("color");
                    b.forma = o.optInt("forma");
                    d.botones.add(b);
                }
            }
            return d;
        } catch (IOException | JSONException e) {
            return fabrica(ancho);
        }
    }

    /** Vuelve a la de fábrica. */
    static void olvidar(Context c) {
        archivo(c).delete();
    }

    void guardar(Context c) {
        try {
            JSONArray lista = new JSONArray();
            for (Boton b : botones) {
                lista.put(new JSONObject().put("nombre", b.nombre).put("x", b.x).put("y", b.y).put("r", b.r)
                    .put("extra", b.extra).put("fijo", b.fijo).put("color", b.color).put("forma", b.forma));
            }
            JSONObject j = new JSONObject().put("stick", stick).put("x", x).put("y", y).put("r", r).put("botones", lista);
            File nuevo = new File(c.getFilesDir(), "controles.nuevo");
            Files.write(nuevo.toPath(), j.toString().getBytes(StandardCharsets.UTF_8));
            if (!nuevo.renameTo(archivo(c))) {
                throw new IOException("no se pudo cambiar el archivo");
            }
        } catch (IOException | JSONException e) {
            android.widget.Toast.makeText(c, "No se pudieron guardar los controles", android.widget.Toast.LENGTH_LONG).show();
        }
    }
}
