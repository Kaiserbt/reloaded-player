package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/** Las novedades de cada versión, las mismas del launcher: salen de app/novedades.txt, que explica su formato. */
final class Novedades {
    static final class Version {
        String titulo, fecha;
        boolean juntos;
        /** Los temas empiezan por «[» y las líneas por «- ». */
        final List<String> lineas = new ArrayList<>();
    }

    private static final String[] MESES = {"enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
        "septiembre", "octubre", "noviembre", "diciembre"};

    private Novedades() {}

    static List<Version> leer(String texto) {
        List<Version> todas = new ArrayList<>();
        boolean fuera = false;
        for (String cruda : texto.replace("\uFEFF", "").split("\n")) {
            String l = cruda.trim();
            if (l.isEmpty() || l.startsWith("#")) continue;
            if (l.startsWith("==")) {
                String[] c = l.substring(2).split("\\|");
                Version v = new Version();
                // el número del launcher no dice nada en el celular
                v.titulo = "Mod " + (c.length > 1 ? c[1].trim() : "");
                v.fecha = c.length > 2 ? fecha(c[2].trim()) : "";
                v.juntos = c.length > 3 && c[3].trim().equals("juntos");
                todas.add(v);
                fuera = false;
            } else if (!todas.isEmpty()) {
                // lo del launcher es solo del PC
                if (l.startsWith("[")) fuera = l.equals("[Launcher]");
                if (!fuera) todas.get(todas.size() - 1).lineas.add(l);
            }
        }
        todas.removeIf(v -> v.lineas.isEmpty());
        return todas;
    }

    private static String fecha(String f) {
        if (!f.matches("\\d{4}-(0[1-9]|1[0-2])-\\d\\d")) return "Sin publicar";
        return Integer.parseInt(f.substring(8)) + " de " + MESES[Integer.parseInt(f.substring(5, 7)) - 1] + " de " + f.substring(0, 4);
    }

    /** Una sola vez después de actualizar; recién instalada no hay nada que contar. */
    static void alActualizar(Activity a, SharedPreferences datos) {
        try {
            PackageInfo p = a.getPackageManager().getPackageInfo(a.getPackageName(), 0);
            long esta = p.getLongVersionCode();
            if (datos.getLong("novedades", 0) == esta) return;
            Runnable vista = () -> datos.edit().putLong("novedades", esta).apply();
            if (p.firstInstallTime == p.lastUpdateTime) {
                vista.run();
            } else {
                ver(a, vista);
            }
        } catch (PackageManager.NameNotFoundException e) {
            android.util.Log.w("ReloadedPlayer", "novedades", e);
        }
    }

    static void ver(Activity a, Runnable alCerrar) {
        List<Version> todas;
        try (InputStream e = a.getAssets().open("novedades.txt")) {
            ByteArrayOutputStream s = new ByteArrayOutputStream();
            byte[] b = new byte[8192];
            for (int n; (n = e.read(b)) > 0; ) s.write(b, 0, n);
            todas = leer(new String(s.toByteArray(), StandardCharsets.UTF_8));
        } catch (IOException e) {
            android.util.Log.w("ReloadedPlayer", "novedades", e);
            return;
        }
        LinearLayout caja = new LinearLayout(a);
        caja.setOrientation(LinearLayout.VERTICAL);
        int p = Vistas.dp(a, 24);
        caja.setPadding(p, p / 2, p, 0);
        for (Version v : todas) {
            LinearLayout dentro = new LinearLayout(a);
            dentro.setOrientation(LinearLayout.VERTICAL);
            poner(a, dentro, v.fecha, 13, false).setAlpha(0.7f);
            if (v.juntos) poner(a, dentro, "Obligatoria para jugar juntos: los dos necesitan esta versión.", 14, false).setTextColor(0xFFFF9800);
            for (String l : v.lineas) {
                boolean tema = l.startsWith("[");
                poner(a, dentro, tema ? l.substring(1, l.length() - 1) : l.replaceFirst("^- ?", "•  "), 14, tema);
            }
            // la última, abierta; las demás se abren al tocarlas
            boolean abierta = v == todas.get(0);
            TextView t = poner(a, caja, (abierta ? "▾  " : "▸  ") + v.titulo, 16, true);
            t.setMinHeight(Vistas.dp(a, 44));
            dentro.setVisibility(abierta ? View.VISIBLE : View.GONE);
            t.setOnClickListener(x -> {
                boolean abrir = dentro.getVisibility() != View.VISIBLE;
                dentro.setVisibility(abrir ? View.VISIBLE : View.GONE);
                t.setText((abrir ? "▾  " : "▸  ") + v.titulo);
            });
            caja.addView(dentro);
        }
        ScrollView rueda = new ScrollView(a);
        rueda.addView(caja);
        new AlertDialog.Builder(a).setTitle("Novedades").setView(rueda).setPositiveButton("Entendido", null)
            .setOnDismissListener(d -> alCerrar.run()).show();
    }

    private static TextView poner(Activity a, LinearLayout donde, String que, int letra, boolean negrita) {
        TextView t = Vistas.texto(a, que, letra);
        t.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        t.setPadding(0, Vistas.dp(a, negrita ? 8 : 2), 0, 0);
        if (negrita) t.setTypeface(Typeface.DEFAULT_BOLD);
        donde.addView(t);
        return t;
    }
}
