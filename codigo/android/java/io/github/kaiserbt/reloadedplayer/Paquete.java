package io.github.kaiserbt.reloadedplayer;

import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.FilterInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * El juego en el celular: la copia que pone el jugador, una vez, y encima el mod que trae la app.
 * La app no lleva el juego: assets/parches tiene lo que cambia en cada exe conocido (assets/mod.json) y assets/mod.zip los
 * archivos propios del mod.
 */
final class Paquete {
    static final String TEXTOS = "data/text/es/txt_dialog.dll";
    /** Lo que nunca se copia de un juego de PC: es de otras herramientas y aquí no se usa. */
    private static final String[] FUERA = {"data/minimapas/", "data/mod_dev/", "data/mod_online/", "data/capturas/"};
    private static final long MAYOR = 40 << 20;

    interface Avance {
        /** De 0 a 100, o -1 si no se sabe. */
        void va(int porciento, String texto);
    }

    private final Context c;
    private final File base;
    private final File marca;
    final File juego;

    Paquete(Context c) {
        this.c = c;
        base = new File(c.getFilesDir(), "base.exe");
        marca = new File(c.getFilesDir(), "mod.txt");
        juego = new File(c.getFilesDir(), "juego");
    }

    private File exe() {
        return new File(juego, Inicio.JUEGO);
    }

    /** ¿Ya puso el jugador su copia? */
    boolean hayJuego() {
        return new File(juego, TEXTOS).isFile() && (base.isFile() || exe().isFile());
    }

    private String asset(String nombre) throws IOException {
        try (InputStream e = c.getAssets().open(nombre)) {
            return new String(leer(e), StandardCharsets.UTF_8);
        }
    }

    private JSONObject mod() throws IOException {
        try {
            return new JSONObject(asset("mod.json"));
        } catch (JSONException e) {
            throw new IOException(e);
        }
    }

    String version() {
        try {
            return mod().optString("mod");
        } catch (IOException e) {
            return "";
        }
    }

    /** Deja el juego con el mod de esta app. No hace nada si ya lo está. */
    void ponerMod() throws IOException {
        // Android puede abrir la pantalla de inicio dos veces seguidas: la segunda espera y lo encuentra hecho
        synchronized (Paquete.class) {
            ponerModYa();
        }
    }

    private void ponerModYa() throws IOException {
        JSONObject mod = mod();
        String id = mod.optString("id"), quiere = mod.optString("exe");
        if (marca.isFile() && exe().isFile() && id.equals(new String(Files.readAllBytes(marca.toPath()), StandardCharsets.UTF_8))) {
            return;
        }
        if (!base.isFile()) {
            // de la 0.1 o la 0.2, que traían el juego dentro
            File nueva = new File(c.getFilesDir(), "base.nueva");
            Files.copy(exe().toPath(), nueva.toPath(), StandardCopyOption.REPLACE_EXISTING);
            mover(nueva, base);
        }
        String tiene = sha(base);
        File hecho = new File(c.getFilesDir(), "exe.nuevo");
        if (tiene.equals(quiere)) {
            Files.copy(base.toPath(), hecho.toPath(), StandardCopyOption.REPLACE_EXISTING);
        } else {
            File parche = new File(c.getCacheDir(), "mod.parche");
            try (InputStream e = c.getAssets().open("parches/" + tiene + ".bin"); OutputStream s = new FileOutputStream(parche)) {
                copiar(e, s, null);
            } catch (java.io.FileNotFoundException e) {
                throw new IOException("esta versión no conoce tu copia del juego. Vuelve a elegir el ZIP original.");
            }
            String error = Motor.parchar(base.getPath(), parche.getPath(), hecho.getPath());
            parche.delete();
            if (error != null) {
                throw new IOException(error);
            }
        }
        if (!sha(hecho).equals(quiere)) {
            throw new IOException("el mod no quedó bien. Prueba otra vez.");
        }
        marca.delete();
        try (ZipInputStream zip = new ZipInputStream(c.getAssets().open("mod.zip"))) {
            for (ZipEntry e; (e = zip.getNextEntry()) != null; ) {
                File destino = dentro(juego, e.getName()), nuevo = new File(destino.getPath() + ".nuevo");
                destino.getParentFile().mkdirs();
                try (OutputStream s = new FileOutputStream(nuevo)) {
                    copiar(zip, s, null);
                }
                mover(nuevo, destino);
            }
        }
        for (String d : new String[] {"partidas", "capturas", "mod_online", "mod_dev"}) {
            new File(juego, "data/" + d).mkdirs();
        }
        mover(hecho, exe());
        Files.write(marca.toPath(), id.getBytes(StandardCharsets.UTF_8));
        new File(c.getFilesDir(), "version.txt").delete(); // la marca de la 0.1 y la 0.2
    }

    // ---------- la copia del jugador ----------

    /** Lo que se va sacando a una carpeta aparte: el juego de ahora no se toca hasta comprobarlo todo. */
    private final class Entrada {
        final File nuevo = new File(c.getFilesDir(), "juego.nuevo");
        final File exeNuevo = new File(c.getFilesDir(), "base.nueva");
        final JSONObject bases;
        boolean conocido;
        boolean otroExe;
        final AtomicInteger archivos = new AtomicInteger();

        Entrada() throws IOException {
            borrar(nuevo);
            exeNuevo.delete();
            bases = mod().optJSONObject("bases");
        }

        /** Dónde va un archivo de la copia ("juego/data/x" es "data/x"), o null si no hace falta. */
        String sitio(String ruta) {
            String r = ruta.replace('\\', '/'), baja = r.toLowerCase(Locale.ROOT);
            int i = baja.startsWith("data/") ? 0 : baja.indexOf("/data/") + 1;
            if (i == 0 && !baja.startsWith("data/")) {
                return baja.endsWith(".exe") ? "" : null;
            }
            String s = "data/" + r.substring(i + 5);
            for (String f : FUERA) {
                if (s.toLowerCase(Locale.ROOT).startsWith(f)) return null;
            }
            return s;
        }

        void pon(String sitio, InputStream de) throws IOException {
            byte[] trozo = new byte[1 << 16];
            if (sitio.isEmpty()) {
                if (conocido) return;
                MessageDigest h = sha256();
                long n = 0;
                try (OutputStream s = new FileOutputStream(exeNuevo)) {
                    for (int k; (k = de.read(trozo)) > 0 && n <= MAYOR; n += k) {
                        s.write(trozo, 0, k);
                        h.update(trozo, 0, k);
                    }
                }
                conocido = bases.has(hex(h));
                otroExe |= !conocido;
                return;
            }
            File destino = dentro(nuevo, sitio);
            destino.getParentFile().mkdirs();
            try (OutputStream s = new FileOutputStream(destino)) {
                for (int k; (k = de.read(trozo)) > 0; ) s.write(trozo, 0, k);
            }
            archivos.incrementAndGet();
        }

        void termina() throws IOException {
            File textos = new File(nuevo, TEXTOS);
            if (!textos.isFile()) {
                throw new IOException("ahí no está el juego: tiene que tener dentro la carpeta «data».");
            }
            if (!sha(textos).equals(mod().optString("textos"))) {
                throw new IOException("ese juego no es la versión 1.9.3.2, la única que sirve.");
            }
            // una copia o una descarga a medias se notaría jugando, cuando falte un dibujo o un sonido
            JSONObject archivos = mod().optJSONObject("archivos");
            for (Iterator<String> i = archivos.keys(); i.hasNext(); ) {
                String d = i.next();
                if (cuenta(new File(nuevo, d)) < archivos.optInt(d)) {
                    throw new IOException("a esa copia le faltan archivos en «" + d + "». Prueba otra vez, mejor con el ZIP original.");
                }
            }
            if (!conocido && !base.isFile()) {
                throw new IOException(otroExe
                    ? "no reconozco el .exe del juego. Usa el «Proyecto Reloaded The Last Beta 1.9.3.2.zip» que NO dice x64."
                    : "falta el .exe del juego junto a la carpeta «data».");
            }
            unir(nuevo, juego);
            if (conocido) mover(exeNuevo, base);
            marca.delete();
        }

        void limpia() {
            borrar(nuevo);
            exeNuevo.delete();
        }

        /** Pone lo nuevo en su sitio. Las partidas que ya hay en el celular no se pisan. */
        private void unir(File de, File a) throws IOException {
            File[] lista = de.listFiles();
            a.mkdirs();
            for (File f : lista == null ? new File[0] : lista) {
                File d = new File(a, f.getName());
                if (f.isDirectory()) {
                    if (!d.exists() && !f.getName().equalsIgnoreCase("partidas")) {
                        mover(f, d);
                    } else {
                        unir(f, d);
                    }
                } else if (!(a.getName().equalsIgnoreCase("partidas") && d.exists())) {
                    mover(f, d);
                }
            }
        }
    }

    void ponerZip(Uri de, Avance avance) throws IOException {
        Entrada entrada = new Entrada();
        try (ParcelFileDescriptor pfd = c.getContentResolver().openFileDescriptor(de, "r")) {
            long total = pfd.getStatSize();
            long[] van = {0};
            InputStream cuenta = new FilterInputStream(new FileInputStream(pfd.getFileDescriptor())) {
                @Override
                public int read(byte[] b, int o, int n) throws IOException {
                    int k = super.read(b, o, n);
                    if (k > 0) van[0] += k;
                    return k;
                }
            };
            int antes = -2;
            // los nombres con tilde de un ZIP hecho en Windows no son UTF-8 y con el de fábrica fallaría
            try (ZipInputStream zip = new ZipInputStream(new BufferedInputStream(cuenta, 1 << 16), StandardCharsets.ISO_8859_1)) {
                for (ZipEntry e; (e = zip.getNextEntry()) != null; ) {
                    String sitio = e.isDirectory() ? null : entrada.sitio(e.getName());
                    if (sitio != null) entrada.pon(sitio, zip);
                    int p = total > 0 ? (int) Math.min(99, van[0] * 100 / total) : -1;
                    if (p != antes) avance.va(antes = p, "Copiando tu juego…");
                }
            }
            avance.va(99, "Comprobando…");
            entrada.termina();
        } catch (IllegalArgumentException e) {
            throw new IOException("ese ZIP no se puede leer.");
        } finally {
            entrada.limpia();
        }
    }

    void ponerCarpeta(Uri arbol, Avance avance) throws IOException {
        Entrada entrada = new Entrada();
        ArrayDeque<String[]> quedan = new ArrayDeque<>();
        quedan.add(new String[] {DocumentsContract.getTreeDocumentId(arbol), ""});
        // cada archivo pasa por otro programa del celular y son 35000: de uno en uno tarda varios minutos
        ExecutorService manos = Executors.newFixedThreadPool(8);
        Semaphore turno = new Semaphore(64);
        AtomicReference<IOException> fallo = new AtomicReference<>();
        try {
            // primero se mira todo y después se copia: con el celular cargado, una carpeta puede salir vacía sin estarlo
            ArrayList<String[]> hay = new ArrayList<>();
            for (String[] d; (d = quedan.poll()) != null; ) {
                List<String[]> lista = listar(arbol, d[0]);
                for (int i = 0; lista.isEmpty() && i < 3; i++) {
                    SystemClock.sleep(300);
                    lista = listar(arbol, d[0]);
                }
                for (String[] f : lista) {
                    String ruta = d[1] + f[1];
                    if (f[2] == null) {
                        // fuera de «data» solo se mira un nivel: si no, se recorrería el celular entero
                        if (entrada.sitio(ruta + "/x") != null || (d[1].isEmpty() && entrada.sitio(ruta + "/data/x") != null)) {
                            quedan.add(new String[] {f[0], ruta + "/"});
                        }
                    } else if (entrada.sitio(ruta) != null && !(entrada.sitio(ruta).isEmpty() && Long.parseLong(f[2]) > MAYOR)) {
                        hay.add(new String[] {f[0], entrada.sitio(ruta)});
                    }
                }
                avance.va(-1, "Mirando la carpeta: " + hay.size() + " archivos…");
            }
            for (String[] f : hay) {
                Uri cual = DocumentsContract.buildDocumentUriUsingTree(arbol, f[0]);
                if (f[1].isEmpty()) {
                    copiarUno(entrada, f[1], cual);
                    continue;
                }
                if (fallo.get() != null) throw fallo.get();
                turno.acquireUninterruptibly();
                manos.execute(() -> {
                    try {
                        copiarUno(entrada, f[1], cual);
                        int n = entrada.archivos.get();
                        if (n % 100 == 0) avance.va(n * 100 / hay.size(), "Copiando tu juego…");
                    } catch (IOException | RuntimeException e) {
                        fallo.compareAndSet(null, e instanceof IOException ? (IOException) e : new IOException(e));
                    } finally {
                        turno.release();
                    }
                });
            }
            turno.acquireUninterruptibly(64);
            if (fallo.get() != null) throw fallo.get();
            avance.va(-1, "Comprobando…");
            entrada.termina();
        } finally {
            manos.shutdownNow();
            try {
                manos.awaitTermination(30, TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            entrada.limpia();
        }
    }

    /** Lo que hay en una carpeta: identificador, nombre y tamaño (null si es otra carpeta). */
    private List<String[]> listar(Uri arbol, String carpeta) throws IOException {
        String[] pide = {DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE};
        List<String[]> lista = new ArrayList<>();
        try (Cursor q = c.getContentResolver().query(DocumentsContract.buildChildDocumentsUriUsingTree(arbol, carpeta), pide, null, null, null)) {
            if (q == null) throw new IOException("el celular no dejó leer la carpeta. Prueba otra vez.");
            while (q.moveToNext()) {
                boolean es = DocumentsContract.Document.MIME_TYPE_DIR.equals(q.getString(2));
                lista.add(new String[] {q.getString(0), q.getString(1), es ? null : String.valueOf(q.getLong(3))});
            }
        }
        return lista;
    }

    private void copiarUno(Entrada entrada, String sitio, Uri cual) throws IOException {
        try (InputStream e = c.getContentResolver().openInputStream(cual)) {
            if (e == null) throw new IOException("no se pudo leer " + sitio);
            entrada.pon(sitio, e);
        }
    }

    // ---------- archivos ----------

    static File dentro(File carpeta, String nombre) throws IOException {
        File f = new File(carpeta, nombre);
        if (!f.getCanonicalPath().startsWith(carpeta.getCanonicalPath() + File.separator)) {
            throw new IOException("nombre no válido: " + nombre);
        }
        return f;
    }

    static void mover(File de, File a) throws IOException {
        Files.move(de.toPath(), a.toPath(), StandardCopyOption.REPLACE_EXISTING);
    }

    private static int cuenta(File carpeta) {
        File[] lista = carpeta.listFiles();
        int n = 0;
        for (File f : lista == null ? new File[0] : lista) n += f.isDirectory() ? cuenta(f) : 1;
        return n;
    }

    private static void borrar(File f) {
        File[] lista = f.listFiles();
        for (File x : lista == null ? new File[0] : lista) borrar(x);
        f.delete();
    }

    static byte[] leer(InputStream e) throws IOException {
        java.io.ByteArrayOutputStream s = new java.io.ByteArrayOutputStream();
        copiar(e, s, null);
        return s.toByteArray();
    }

    static void copiar(InputStream e, OutputStream s, MessageDigest h) throws IOException {
        byte[] trozo = new byte[1 << 16];
        for (int n; (n = e.read(trozo)) > 0; ) {
            s.write(trozo, 0, n);
            if (h != null) h.update(trozo, 0, n);
        }
    }

    static MessageDigest sha256() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    static String hex(MessageDigest h) {
        StringBuilder s = new StringBuilder();
        for (byte b : h.digest()) s.append(String.format(Locale.ROOT, "%02x", b));
        return s.toString();
    }

    static String sha(File f) throws IOException {
        MessageDigest h = sha256();
        try (InputStream e = new FileInputStream(f); OutputStream nada = new java.io.ByteArrayOutputStream(0) {
            @Override
            public void write(byte[] b, int o, int n) {}
        }) {
            copiar(e, nada, h);
        }
        return hex(h);
    }
}
