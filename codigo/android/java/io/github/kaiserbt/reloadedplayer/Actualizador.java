package io.github.kaiserbt.reloadedplayer;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.net.ConnectivityManager;
import android.os.Build;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.function.IntConsumer;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * La app nueva, desde la última versión publicada en GitHub: `android.json` dice cuál es, y el .apk se comprueba con su
 * SHA-256. Android solo la pone encima si está firmada con la misma clave, y no toca las partidas.
 */
final class Actualizador {
    private static final String INFO = "android.json";
    private static final long MAYOR = 200 << 20;

    static final class Nueva {
        long codigo;
        String version, mod, archivo, sha256, notas;
        long tamano;

        String megas() {
            return String.format(java.util.Locale.ROOT, "%.0f MB", Math.max(1, tamano / 1e6));
        }
    }

    /** Lo que contesta Android al instalar. */
    public static final class Recibo extends BroadcastReceiver {
        @Override
        @SuppressWarnings("deprecation")
        public void onReceive(Context c, Intent i) {
            int estado = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            if (estado == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent pregunta = i.getParcelableExtra(Intent.EXTRA_INTENT);
                if (pregunta != null) c.startActivity(pregunta.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } else if (estado != PackageInstaller.STATUS_SUCCESS) {
                String detalle = i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
                Inicio.noSeInstalo(estado == PackageInstaller.STATUS_FAILURE_ABORTED, detalle);
            }
        }
    }

    private Actualizador() {}

    /** Dónde se busca. Una app de prueba puede llevar otra dirección en assets/actualizar.txt (ver arma.sh). */
    private static String direccion(Context c) throws IOException {
        try (InputStream e = c.getAssets().open("actualizar.txt")) {
            return new String(Paquete.leer(e), StandardCharsets.UTF_8).trim();
        }
    }

    private static HttpURLConnection pide(Context c, String archivo) throws IOException {
        HttpURLConnection h = (HttpURLConnection) new URL(direccion(c) + "/" + archivo).openConnection();
        h.setRequestProperty("User-Agent", "ReloadedPlayer");
        h.setConnectTimeout(10_000);
        h.setReadTimeout(30_000);
        return h;
    }

    static long codigo(Context c) {
        try {
            PackageInfo p = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
            return p.getLongVersionCode();
        } catch (PackageManager.NameNotFoundException e) {
            throw new IllegalStateException(e);
        }
    }

    /** Lo publicado, si es más nuevo que esta app; si no, null. */
    static Nueva buscar(Context c) throws IOException {
        HttpURLConnection h = pide(c, INFO);
        try {
            // la última versión publicada puede no traer app de Android
            if (h.getResponseCode() == 404) return null;
            if (h.getResponseCode() != 200) throw new IOException("la página de descargas contestó " + h.getResponseCode() + ".");
            byte[] datos;
            try (InputStream e = h.getInputStream()) {
                datos = Paquete.leer(e);
            }
            JSONObject j = new JSONObject(new String(datos, StandardCharsets.UTF_8));
            Nueva n = new Nueva();
            n.codigo = j.getLong("codigo");
            n.version = j.getString("version");
            n.mod = j.optString("mod");
            n.archivo = j.getString("archivo");
            n.tamano = j.getLong("tamano");
            n.sha256 = j.getString("sha256");
            n.notas = j.optString("notas");
            if (!n.archivo.matches("[A-Za-z0-9._-]+\\.apk") || n.tamano <= 0 || n.tamano > MAYOR || n.sha256.length() != 64) {
                throw new IOException("lo publicado no es válido.");
            }
            return n.codigo > codigo(c) ? n : null;
        } catch (JSONException e) {
            throw new IOException("lo publicado no es válido.");
        } finally {
            h.disconnect();
        }
    }

    /** ¿Se puede descargar sin gastar datos del celular? */
    static boolean gratis(Context c) {
        ConnectivityManager red = c.getSystemService(ConnectivityManager.class);
        return red != null && !red.isActiveNetworkMetered();
    }

    static File descargar(Context c, Nueva n, IntConsumer avance) throws IOException {
        File f = new File(c.getCacheDir(), "nueva.apk");
        if (f.length() == n.tamano && Paquete.sha(f).equals(n.sha256)) return f; // ya estaba
        HttpURLConnection h = pide(c, n.archivo);
        MessageDigest suma = Paquete.sha256();
        long van = 0;
        try {
            if (h.getResponseCode() != 200) throw new IOException("la página de descargas contestó " + h.getResponseCode() + ".");
            try (InputStream e = h.getInputStream(); OutputStream s = new FileOutputStream(f)) {
                byte[] trozo = new byte[1 << 16];
                for (int k; (k = e.read(trozo)) > 0 && van <= n.tamano; ) {
                    s.write(trozo, 0, k);
                    suma.update(trozo, 0, k);
                    van += k;
                    avance.accept((int) (van * 100 / n.tamano));
                }
            }
        } finally {
            h.disconnect();
        }
        if (van != n.tamano || !Paquete.hex(suma).equals(n.sha256)) {
            f.delete();
            throw new IOException("la descarga llegó dañada y se descartó.");
        }
        return f;
    }

    /** Se la da a Android. Si sale bien, cierra esta app; si no, contesta a Recibo. */
    static void instalar(Context c, File apk) throws IOException {
        PackageInstaller quien = c.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(c.getPackageName());
        p.setSize(apk.length());
        // desde la segunda vez, Android 12 o posterior puede no preguntar
        if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = quien.createSession(p);
        try (PackageInstaller.Session s = quien.openSession(id)) {
            try (InputStream e = new FileInputStream(apk); OutputStream a = s.openWrite("app", 0, apk.length())) {
                Paquete.copiar(e, a, null);
                s.fsync(a);
            }
            int como = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            s.commit(PendingIntent.getBroadcast(c, id, new Intent(c, Recibo.class), como).getIntentSender());
        }
    }
}
