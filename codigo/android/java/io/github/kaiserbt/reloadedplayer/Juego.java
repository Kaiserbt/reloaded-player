package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.app.AlertDialog;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.util.Log;
import android.view.KeyEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.WindowManager;
import android.widget.FrameLayout;
import java.io.File;
import java.util.Arrays;
import java.util.List;

/** El juego: el motor dibuja en la pantalla y encima van los controles. */
public class Juego extends Activity implements SurfaceHolder.Callback {
    private boolean corriendo;
    private FrameLayout caja;
    private Controles controles;
    /** Puesta mientras se cambian los controles. */
    private BarraEdicion barra;

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        SurfaceView pantalla = new SurfaceView(this);
        pantalla.getHolder().addCallback(this);
        caja = new FrameLayout(this);
        caja.addView(pantalla);
        controles = new Controles(this);
        caja.addView(controles);
        setContentView(caja);
        despertarWifi();
        // al cerrarse el juego se cierra también este proceso, así que no puede haber otro corriendo
        corriendo = true;
        Musica.preparar(getCacheDir());
        new Thread(null, this::correr, "motor", 64 << 20).start();
    }

    private void correr() {
        File datos = new File(getFilesDir(), "datos");
        new File(datos, "estados").mkdirs();
        new File(datos, "online").mkdirs();
        List<String> lista = new Ajustes(this).opciones();
        lista.add(0, new File(Inicio.carpeta(this), Inicio.JUEGO).getPath());
        lista.addAll(Arrays.asList("--state-dir", new File(datos, "estados").getPath(),
            "--online-account", new File(datos, "online/cuenta.bin").getPath()));
        String[] opciones = lista.toArray(new String[0]);
        int codigo = Motor.correr(new File(getCacheDir(), "registro.txt").getPath(), opciones);
        corriendo = false;
        runOnUiThread(() -> {
            if (codigo == 0 || isFinishing()) {
                salir();
                return;
            }
            new AlertDialog.Builder(this).setMessage("El juego se cerró por un error (" + codigo + ").")
                .setPositiveButton("Aceptar", (d, b) -> salir()).setCancelable(false).show();
        });
    }

    /**
     * El celular duerme el wifi entre un envío y otro, y eso suma ping: mientras el juego esté a la vista, no. El otro
     * permiso es para oír la llamada de un PC de la misma casa.
     */
    @SuppressWarnings("deprecation")
    private void despertarWifi() {
        WifiManager wifi = getApplicationContext().getSystemService(WifiManager.class);
        if (wifi == null) {
            return;
        }
        try {
            int modo = Build.VERSION.SDK_INT >= 29 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF;
            wifi.createWifiLock(modo, "ReloadedPlayer:juego").acquire();
            wifi.createMulticastLock("ReloadedPlayer:casa").acquire();
        } catch (RuntimeException e) {
            Log.w("ReloadedPlayer", "wifi", e);
        }
    }

    private void salir() {
        finishAndRemoveTask();
        getWindow().getDecorView().postDelayed(() -> Process.killProcess(Process.myPid()), 300);
    }

    @Override
    public void surfaceCreated(SurfaceHolder s) {}

    @Override
    public void surfaceChanged(SurfaceHolder s, int formato, int ancho, int alto) {
        Motor.superficie(s.getSurface(), ancho, alto);
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder s) {
        Motor.superficie(null, 0, 0);
    }

    @Override
    protected void onResume() {
        super.onResume();
        Motor.pausa(false);
        Musica.pausar(false);
        controles.vigilar(true);
    }

    @Override
    protected void onPause() {
        controles.vigilar(false);
        controles.soltar();
        Motor.pausa(true);
        Musica.pausar(true);
        super.onPause();
    }

    /** El celular quitó esta pantalla: el motor no puede seguir en otra, así que la próxima vez empieza de cero. */
    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (corriendo) {
            Process.killProcess(Process.myPid());
        }
    }

    @Override
    public void onWindowFocusChanged(boolean foco) {
        super.onWindowFocusChanged(foco);
        if (foco) {
            Vistas.completa(this);
        }
    }

    @Override
    public void onBackPressed() {
        if (!corriendo) {
            return;
        }
        if (barra != null) {
            barra.listo();
            return;
        }
        controles.soltar();
        new AlertDialog.Builder(this).setTitle("Reloaded Player")
            .setItems(new String[] {"Seguir jugando", "Cambiar los controles", "Cerrar el juego"}, (d, i) -> {
                if (i == 1) {
                    barra = new BarraEdicion(this, controles, () -> barra = null);
                    caja.addView(barra, barra.sitio());
                } else if (i == 2) {
                    new AlertDialog.Builder(this).setMessage("¿Cerrar el juego? Lo que no hayas guardado se pierde.")
                        .setPositiveButton("Cerrar", (x, b) -> Motor.cerrar()).setNegativeButton("Seguir jugando", null).show();
                }
            }).show();
    }

    /** Teclado o mando conectados al celular. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        int tecla = tecla(e.getKeyCode());
        if (tecla == 0) {
            return super.dispatchKeyEvent(e);
        }
        if (e.getRepeatCount() == 0) {
            int letra = e.getUnicodeChar();
            boolean baja = e.getAction() == KeyEvent.ACTION_DOWN;
            if (baja && letra > ' ' && !Character.isLetterOrDigit(letra)) {
                Motor.texto(String.valueOf((char) letra));
            } else {
                // los teclados envían los números como teclas: la letra va con ellas
                Motor.teclaLetra(tecla, baja, Math.max(letra, 0));
            }
        }
        return true;
    }

    private static int tecla(int k) {
        if (k >= KeyEvent.KEYCODE_A && k <= KeyEvent.KEYCODE_Z) return 'A' + k - KeyEvent.KEYCODE_A;
        if (k >= KeyEvent.KEYCODE_0 && k <= KeyEvent.KEYCODE_9) return '0' + k - KeyEvent.KEYCODE_0;
        if (k >= KeyEvent.KEYCODE_F1 && k <= KeyEvent.KEYCODE_F12) return 0x70 + k - KeyEvent.KEYCODE_F1;
        switch (k) {
            case KeyEvent.KEYCODE_DPAD_LEFT: return 0x25;
            case KeyEvent.KEYCODE_DPAD_UP: return 0x26;
            case KeyEvent.KEYCODE_DPAD_RIGHT: return 0x27;
            case KeyEvent.KEYCODE_DPAD_DOWN: return 0x28;
            case KeyEvent.KEYCODE_ENTER: return 0x0D;
            case KeyEvent.KEYCODE_SPACE: return 0x20;
            case KeyEvent.KEYCODE_DEL: return 0x08;
            case KeyEvent.KEYCODE_FORWARD_DEL: return 0x2E;
            case KeyEvent.KEYCODE_TAB: return 0x09;
            case KeyEvent.KEYCODE_ESCAPE: return 0x1B;
            case KeyEvent.KEYCODE_SHIFT_LEFT: case KeyEvent.KEYCODE_SHIFT_RIGHT: return 0x10;
            case KeyEvent.KEYCODE_CTRL_LEFT: case KeyEvent.KEYCODE_CTRL_RIGHT: return 0x11;
            case KeyEvent.KEYCODE_ALT_LEFT: return 0x12;
            case KeyEvent.KEYCODE_PAGE_UP: return 0x21;
            case KeyEvent.KEYCODE_PAGE_DOWN: return 0x22;
            // el mismo reparto que con un mando en PC (gamepad.rs)
            case KeyEvent.KEYCODE_BUTTON_A: return 'Z';
            case KeyEvent.KEYCODE_BUTTON_B: return 'X';
            case KeyEvent.KEYCODE_BUTTON_X: return 'V';
            case KeyEvent.KEYCODE_BUTTON_Y: return 'C';
            case KeyEvent.KEYCODE_BUTTON_L1: return 'O';
            case KeyEvent.KEYCODE_BUTTON_R1: return 'W';
            case KeyEvent.KEYCODE_BUTTON_L2: return 0x21;
            case KeyEvent.KEYCODE_BUTTON_R2: return 0x22;
            case KeyEvent.KEYCODE_BUTTON_SELECT: return 0x20;
            case KeyEvent.KEYCODE_BUTTON_START: return 0x0D;
            case KeyEvent.KEYCODE_BUTTON_THUMBL: return 'G';
            case KeyEvent.KEYCODE_BUTTON_THUMBR: return 0x72;
            default: return 0;
        }
    }
}
