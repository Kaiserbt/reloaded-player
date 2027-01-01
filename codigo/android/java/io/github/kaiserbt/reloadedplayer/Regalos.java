package io.github.kaiserbt.reloadedplayer;

import android.content.Context;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.time.DateTimeException;
import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.HashSet;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * Los regalos publicados en el repositorio, lo mismo que hace el launcher en PC (app/src/reglas.rs). El mod los lee de
 * data/regalos.txt. Sin conexión se quedan los últimos que llegaron.
 */
final class Regalos {
    private static final String REPO = "https://raw.githubusercontent.com/Kaiserbt/reloaded-player/main";
    private static final int MAYOR = 64 << 10;
    private static final Pattern LINEA = Pattern.compile("[A-Za-z0-9_-]{1,24}\\|(objeto|pokemon|competitivo)\\|[0-9]{1,9}(\\|.*)?");

    private static final Charset CP1252 = Charset.forName("windows-1252");

    private Regalos() {}

    private static File guardado(Context c) {
        return new File(c.getFilesDir(), "regalos.txt");
    }

    /** Los que tienen fecha van aparte: INICIO|FIN|regalo, con las fechas AAAA-MM-DD o vacías. */
    private static File conFecha(Context c) {
        return new File(c.getFilesDir(), "regalos_fechas.txt");
    }

    /** La última fecha que dio el servidor. */
    private static File hora(Context c) {
        return new File(c.getFilesDir(), "regalos_hora.txt");
    }

    /** Los baja sin hacer esperar a nadie. */
    static void bajar(Context contexto, File juego) {
        Context c = contexto.getApplicationContext();
        new Thread(() -> {
            try {
                // primero los de fecha: así la hora del servidor ya está puesta
                String fechas = pide(c, "regalos_fechas.txt");
                if (fechas != null) escribir(conFecha(c), limpiaFechas(fechas).getBytes(CP1252));
                String todo = pide(c, "regalos.txt");
                if (todo != null) escribir(guardado(c), limpia(todo));
                poner(c, juego);
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("ReloadedPlayer", "regalos", e);
            }
        }).start();
    }

    /** Deja en la carpeta del juego los que valen hoy, de los últimos que llegaron. */
    static synchronized void poner(Context c, File juego) {
        File data = new File(juego, "data");
        if (!data.isDirectory() || !guardado(c).isFile() && !conFecha(c).isFile()) return;
        try {
            // la del celular, pero nunca anterior a la última que dio el servidor
            LocalDate hoy = LocalDate.now(), visto = fecha(lee(hora(c)).trim());
            if (visto != null && visto.isAfter(hoy)) hoy = visto;
            escribir(new File(data, "regalos.txt"), activos(lee(guardado(c)), lee(conFecha(c)), hoy).getBytes(CP1252));
        } catch (IOException e) {
            android.util.Log.w("ReloadedPlayer", "regalos", e);
        }
    }

    private static String pide(Context c, String archivo) throws IOException {
        // una app de prueba los busca donde busca las versiones
        String donde = Actualizador.direccion(c);
        if (donde.startsWith("https://github.com/")) donde = REPO;
        HttpURLConnection h = (HttpURLConnection) new URL(donde + "/" + archivo).openConnection();
        h.setRequestProperty("User-Agent", "ReloadedPlayer");
        h.setConnectTimeout(10_000);
        h.setReadTimeout(15_000);
        try {
            int dice = h.getResponseCode();
            if (dice == 200 && h.getDate() > 0) {
                escribir(hora(c), Instant.ofEpochMilli(h.getDate()).atZone(ZoneId.systemDefault()).toLocalDate().toString().getBytes(CP1252));
            }
            if (dice == 404) return ""; // ya no hay ninguno
            if (dice != 200) return null;
            byte[] b = new byte[MAYOR];
            int van = 0;
            try (InputStream e = h.getInputStream()) {
                for (int n; van < MAYOR && (n = e.read(b, van, MAYOR - van)) > 0; ) van += n;
            }
            return new String(b, 0, van, StandardCharsets.UTF_8);
        } finally {
            h.disconnect();
        }
    }

    /** Solo las líneas con forma de regalo. El juego lee cp1252. */
    static byte[] limpia(String todo) {
        StringBuilder s = new StringBuilder();
        for (String l : todo.split("\n")) {
            l = l.replace("\uFEFF", "").trim();
            if (LINEA.matcher(l).matches()) s.append(l).append("\r\n");
        }
        return s.toString().getBytes(CP1252);
    }

    /** Las líneas INICIO|FIN|regalo que estén bien escritas; una fecha mal escrita anula la línea. */
    static String limpiaFechas(String todo) {
        StringBuilder s = new StringBuilder();
        for (String l : todo.split("\n")) {
            l = l.replace("\uFEFF", "").trim();
            String[] p = l.split("\\|", 3);
            if (p.length == 3 && (p[0].trim().isEmpty() || fecha(p[0].trim()) != null) && (p[1].trim().isEmpty() || fecha(p[1].trim()) != null)
                && LINEA.matcher(p[2]).matches()) s.append(l).append("\r\n");
        }
        return s.toString();
    }

    /** Los de siempre y, de los que tienen fecha, los que valen ese día. El mod recibe el último día en el campo 9. */
    static String activos(String siempre, String fechas, LocalDate dia) {
        StringBuilder s = new StringBuilder(siempre);
        Set<String> usados = new HashSet<>();
        for (String l : siempre.split("\r?\n")) usados.add(l.split("\\|", 2)[0]);
        for (String l : fechas.split("\r?\n")) {
            String[] p = l.split("\\|", 3);
            if (p.length < 3) continue;
            LocalDate desde = fecha(p[0].trim()), hasta = fecha(p[1].trim());
            if (desde != null && dia.isBefore(desde) || hasta != null && dia.isAfter(hasta) || !usados.add(p[2].split("\\|", 2)[0])) continue;
            String[] campos = java.util.Arrays.copyOf(p[2].split("\\|", -1), 9);
            campos[8] = hasta == null ? "" : hasta.format(DateTimeFormatter.ofPattern("dd/MM/uuuu"));
            for (int i = 0; i < 9; i++) s.append(i == 0 ? "" : "|").append(campos[i] == null ? "" : campos[i]);
            s.append("\r\n");
        }
        return s.toString();
    }

    /** AAAA-MM-DD, con todas sus cifras; null si no lo es. */
    private static LocalDate fecha(String t) {
        try {
            return t.length() == 10 ? LocalDate.parse(t) : null;
        } catch (DateTimeException e) {
            return null;
        }
    }

    private static String lee(File f) throws IOException {
        return f.isFile() ? new String(java.nio.file.Files.readAllBytes(f.toPath()), CP1252) : "";
    }

    private static synchronized void escribir(File f, byte[] b) throws IOException {
        File t = new File(f.getPath() + ".nuevo");
        try (OutputStream s = new FileOutputStream(t)) {
            s.write(b);
        }
        Paquete.mover(t, f);
    }
}
