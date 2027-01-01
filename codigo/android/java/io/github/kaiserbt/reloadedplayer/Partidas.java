package io.github.kaiserbt.reloadedplayer;

import android.content.Context;
import android.net.Uri;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;

/**
 * Las partidas, a un ZIP y de vuelta. Las rutas son las del juego («data/partidas/…»), así que sirven también en el PC.
 * No lleva los estados rápidos, que solo valen en la versión donde se hicieron, ni la cuenta del multijugador, que es secreta.
 */
final class Partidas {
    private static final String CARPETA = "data/partidas/";
    private static final int MAYOR = 64 << 20;

    private Partidas() {}

    static String nombre() {
        return "Partidas Reloaded " + fecha() + ".zip";
    }

    private static String fecha() {
        return new SimpleDateFormat("yyyy-MM-dd HH.mm.ss", Locale.ROOT).format(new Date());
    }

    /** Devuelve cuántos archivos guardó. */
    static int exportar(Context c, File juego, Uri a) throws IOException {
        try (OutputStream s = c.getContentResolver().openOutputStream(a, "wt")) {
            if (s == null) throw new IOException("no se pudo abrir el archivo.");
            return guardar(juego, s);
        }
    }

    private static int guardar(File juego, OutputStream a) throws IOException {
        File[] lista = new File(juego, CARPETA).listFiles(File::isFile);
        int n = 0;
        try (ZipOutputStream zip = new ZipOutputStream(a)) {
            for (File f : lista == null ? new File[0] : lista) {
                ZipEntry e = new ZipEntry(CARPETA + f.getName());
                e.setTime(f.lastModified());
                zip.putNextEntry(e);
                try (InputStream de = new FileInputStream(f)) {
                    Paquete.copiar(de, zip, null);
                }
                zip.closeEntry();
                n++;
            }
        }
        return n;
    }

    static boolean hay(File juego) {
        String[] l = new File(juego, CARPETA).list((d, n) -> n.startsWith("reloaded"));
        return l != null && l.length > 0;
    }

    /** Los archivos de partida de un ZIP, por nombre. Se lee entero antes de tocar nada. */
    static Map<String, byte[]> leer(Context c, Uri de) throws IOException {
        Map<String, byte[]> hay = new TreeMap<>();
        long suma = 0;
        try (InputStream e = c.getContentResolver().openInputStream(de);
             ZipInputStream zip = new ZipInputStream(new BufferedInputStream(e), StandardCharsets.ISO_8859_1)) {
            byte[] trozo = new byte[1 << 16];
            for (ZipEntry x; (x = zip.getNextEntry()) != null; ) {
                String r = x.getName().replace('\\', '/');
                String n = r.substring(r.lastIndexOf('/') + 1);
                String en = r.substring(0, r.length() - n.length()).toLowerCase(Locale.ROOT);
                // la carpeta «partidas» de un juego, o los archivos sueltos
                boolean suya = n.matches("(reloaded|mod_|ciclo_)[A-Za-z0-9_]*\\.[a-z]+");
                if (!suya || !(en.isEmpty() || en.endsWith("partidas/"))) continue;
                ByteArrayOutputStream s = new ByteArrayOutputStream();
                for (int k; (k = zip.read(trozo)) > 0; ) {
                    s.write(trozo, 0, k);
                    if ((suma += k) > MAYOR) throw new IOException("ese ZIP es demasiado grande para ser de partidas.");
                }
                hay.put(n, s.toByteArray());
            }
        } catch (IllegalArgumentException e) {
            throw new IOException("ese ZIP no se puede leer.");
        }
        if (hay.keySet().stream().noneMatch(n -> n.startsWith("reloaded"))) {
            throw new IOException("ese ZIP no tiene partidas.");
        }
        return hay;
    }

    /** Guarda antes una copia de las que hay en `copias`, dentro de la app. */
    static void poner(Context c, File juego, Map<String, byte[]> nuevas) throws IOException {
        File carpeta = new File(juego, CARPETA);
        carpeta.mkdirs();
        if (hay(juego)) {
            File copias = new File(c.getFilesDir(), "copias");
            copias.mkdirs();
            try (OutputStream s = new FileOutputStream(new File(copias, fecha() + ".zip"))) {
                guardar(juego, s);
            }
        }
        for (Map.Entry<String, byte[]> e : nuevas.entrySet()) {
            File t = new File(carpeta, e.getKey() + ".nuevo");
            try (OutputStream s = new FileOutputStream(t)) {
                s.write(e.getValue());
            }
            Paquete.mover(t, new File(carpeta, e.getKey()));
        }
    }
}
