package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;
import java.io.File;
import java.io.IOException;
import java.util.List;
import java.util.Map;

/** Pantalla de inicio: pide la copia del juego la primera vez, le pone el mod, busca versiones nuevas y lo abre. */
public class Inicio extends Activity {
    static final String JUEGO = "Pokemon Reloaded.exe";
    private static final int ZIP = 1, CARPETA = 2, EXPORTAR = 3, IMPORTAR = 4;
    /** La que está a la vista, o null. */
    private static Inicio abierta;
    private static File descargada;

    private Paquete paquete;
    private boolean ocupado;
    private boolean listo;
    private boolean buscando;
    private Actualizador.Nueva nueva;
    private TextView actualizar;
    private TextView texto;
    private ProgressBar barra;
    private TextView jugar;
    private ImageView fondo;
    private Ajustes ajustes;

    static File carpeta(Activity a) {
        return new File(a.getFilesDir(), "juego");
    }

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado);
        ajustes = new Ajustes(this);
        paquete = new Paquete(this);
        FrameLayout todo = new FrameLayout(this);
        fondo = new ImageView(this);
        fondo.setScaleType(ImageView.ScaleType.CENTER_CROP);
        todo.addView(fondo);
        View sombra = new View(this);
        sombra.setBackground(new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[] {0xE61B0F38, 0xA01B0F38, 0x301B0F38}));
        todo.addView(sombra);

        LinearLayout caja = new LinearLayout(this);
        caja.setOrientation(LinearLayout.VERTICAL);
        caja.setGravity(Gravity.CENTER);
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.logo);
        logo.setAdjustViewBounds(true);
        int ancho = Vistas.dp(this, 320);
        caja.addView(logo, new LinearLayout.LayoutParams(Vistas.dp(this, 280), ViewGroup.LayoutParams.WRAP_CONTENT));
        texto = Vistas.texto(this, "", 14);
        texto.setPadding(0, Vistas.dp(this, 8), 0, Vistas.dp(this, 8));
        caja.addView(texto);
        barra = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        caja.addView(barra, new LinearLayout.LayoutParams(ancho, ViewGroup.LayoutParams.WRAP_CONTENT));
        jugar = Vistas.boton(this, "Jugar", 22, true, this::jugar);
        caja.addView(jugar, new LinearLayout.LayoutParams(ancho, Vistas.dp(this, 56)));
        LinearLayout fila = new LinearLayout(this);
        boton(fila, "Controles", () -> startActivity(new Intent(this, Editor.class)));
        boton(fila, "Portada", this::portada);
        boton(fila, "Ajustes", this::ajustes);
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(ancho, Vistas.dp(this, 44));
        l.topMargin = Vistas.dp(this, 10);
        caja.addView(fila, l);
        LinearLayout otra = new LinearLayout(this);
        boton(otra, "Partidas", this::partidas);
        actualizar = boton(otra, "Actualizar", this::actualizar);
        l = new LinearLayout.LayoutParams(l);
        l.topMargin = Vistas.dp(this, 8);
        caja.addView(otra, l);
        FrameLayout.LayoutParams sitio = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER_VERTICAL | Gravity.START);
        sitio.leftMargin = Vistas.dp(this, 56);
        todo.addView(caja, sitio);

        TextView version = Vistas.texto(this, nombreVersion(), 12);
        version.setAlpha(0.8f);
        FrameLayout.LayoutParams abajo = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM | Gravity.END);
        abajo.setMargins(0, 0, Vistas.dp(this, 20), Vistas.dp(this, 12));
        todo.addView(version, abajo);
        setContentView(todo);
        preparar();
        Regalos.bajar(this, carpeta(this));
        if (ajustes.es("actualizar")) buscar(false);
        Novedades.alActualizar(this, ajustes.datos);
    }

    private TextView boton(LinearLayout fila, String nombre, Runnable que) {
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1);
        l.leftMargin = fila.getChildCount() == 0 ? 0 : Vistas.dp(this, 8);
        TextView b = Vistas.boton(this, nombre, 14, false, que);
        b.setPadding(0, 0, 0, 0);
        fila.addView(b, l);
        return b;
    }

    private String nombreVersion() {
        try {
            return "Versión " + getPackageManager().getPackageInfo(getPackageName(), 0).versionName + " de prueba · mod " + paquete.version();
        } catch (PackageManager.NameNotFoundException e) {
            return "";
        }
    }

    private void pintarPortada() {
        ajustes.pintarPortada(this, fondo);
    }

    private void portada() {
        new AlertDialog.Builder(this).setTitle("Portada")
            .setSingleChoiceItems(Ajustes.PORTADAS, ajustes.portada(), (d, i) -> {
                ajustes.datos.edit().putInt("portada", i).commit();
                pintarPortada();
            }).setPositiveButton("Listo", null).show();
    }

    private void ajustes() {
        LinearLayout caja = new LinearLayout(this);
        caja.setOrientation(LinearLayout.VERTICAL);
        int p = Vistas.dp(this, 24);
        caja.setPadding(p, p / 2, p, 0);
        for (Object[] i : Ajustes.INTERRUPTORES) {
            Switch s = new Switch(this);
            s.setText((String) i[1]);
            s.setTextSize(16);
            s.setMinHeight(Vistas.dp(this, 44));
            s.setChecked(ajustes.es((String) i[0]));
            s.setOnCheckedChangeListener((v, si) -> ajustes.datos.edit().putBoolean((String) i[0], si).commit());
            caja.addView(s);
        }
        TextView letra = Vistas.boton(this, "Letra del juego: " + Ajustes.LETRAS[ajustes.letra()], 16, false, () -> {});
        letra.setOnClickListener(v -> new AlertDialog.Builder(this).setTitle("Letra del juego")
            .setSingleChoiceItems(Ajustes.LETRAS, ajustes.letra(), (d, i) -> {
                ajustes.datos.edit().putInt("letra", i).commit();
                letra.setText("Letra del juego: " + Ajustes.LETRAS[i]);
                d.dismiss();
            }).show());
        caja.addView(letra, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Vistas.dp(this, 44)));
        TextView cuanto = Vistas.texto(this, "", 16);
        cuanto.setPadding(0, p / 2, 0, 0);
        SeekBar ver = new SeekBar(this);
        ver.setMax(80);
        ver.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar s, int v, boolean suyo) {
                cuanto.setText("Visibilidad de los botones: " + (v + 20) + " %");
                ajustes.datos.edit().putInt("opacidad", v + 20).apply();
            }

            @Override
            public void onStartTrackingTouch(SeekBar s) {}

            @Override
            public void onStopTrackingTouch(SeekBar s) {}
        });
        ver.setProgress(ajustes.opacidad() - 20);
        caja.addView(cuanto);
        caja.addView(ver);
        caja.addView(Vistas.boton(this, "Ver novedades", 16, false, () -> Novedades.ver(this, () -> {})),
            new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Vistas.dp(this, 44)));
        ScrollView rueda = new ScrollView(this);
        rueda.addView(caja);
        new AlertDialog.Builder(this).setTitle("Ajustes").setView(rueda).setPositiveButton("Listo", null).show();
    }

    @Override
    public void onWindowFocusChanged(boolean foco) {
        super.onWindowFocusChanged(foco);
        if (foco) Vistas.completa(this);
    }

    @Override
    protected void onResume() {
        super.onResume();
        abierta = this;
        if (descargada != null) ofrecer();
    }

    @Override
    protected void onPause() {
        abierta = null;
        super.onPause();
    }

    private interface Tarea {
        /** Devuelve el aviso para el jugador, o null. */
        String hazla() throws IOException;
    }

    /** Hace algo largo con la barra a la vista y los botones quietos. */
    private void trabajar(String que, Tarea tarea) {
        if (ocupado) return;
        ocupado = true;
        jugar.setEnabled(false);
        texto.setText(que);
        barra.setIndeterminate(true);
        barra.setVisibility(View.VISIBLE);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        new Thread(() -> {
            String aviso;
            try {
                aviso = tarea.hazla();
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("ReloadedPlayer", que, e);
                aviso = "No se pudo: " + e.getMessage();
            }
            String dice = aviso;
            boolean hay = paquete.hayJuego();
            runOnUiThread(() -> {
                ocupado = false;
                listo = hay;
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                barra.setVisibility(View.INVISIBLE);
                jugar.setEnabled(true);
                jugar.setText(hay ? "Jugar" : "Elegir el juego");
                texto.setText(hay ? "Listo para jugar" : "Falta tu copia del juego");
                pintarPortada();
                if (dice != null) avisar(dice);
                if (abierta == this && descargada != null) ofrecer();
            });
        }).start();
    }

    private void avance(int porciento, String que) {
        runOnUiThread(() -> {
            barra.setIndeterminate(porciento < 0);
            barra.setMax(100);
            barra.setProgress(Math.max(porciento, 0));
            texto.setText(porciento < 0 ? que : que + " " + porciento + " %");
        });
    }

    private void avisar(String que) {
        if (!isFinishing()) new AlertDialog.Builder(this).setMessage(que).setPositiveButton("Aceptar", null).show();
    }

    private void preparar() {
        trabajar("Preparando el juego…", () -> {
            if (paquete.hayJuego()) paquete.ponerMod();
            return null;
        });
    }

    private void jugar() {
        if (listo) {
            // si la última vez no se pudo poner el mod, se intenta otra vez
            trabajar("Abriendo…", () -> {
                paquete.ponerMod();
                Regalos.poner(this, carpeta(this));
                runOnUiThread(() -> startActivity(new Intent(this, Juego.class)));
                return null;
            });
            return;
        }
        elegir();
    }

    private void elegir() {
        new AlertDialog.Builder(this).setTitle("Tu copia del juego")
            .setMessage("La app no trae el juego. Pásale a este celular «Proyecto Reloaded The Last Beta 1.9.3.2.zip» (el que no dice x64)"
                + " y elígelo aquí. Solo se hace una vez y ocupa unos 300 MB.\n\nTambién vale la carpeta de tu juego del PC, pero tarda más que un ZIP.")
            .setPositiveButton("Elegir el ZIP", (d, b) -> pedir(ZIP))
            .setNeutralButton("Elegir la carpeta", (d, b) -> pedir(CARPETA)).show();
    }

    private void pedir(int que) {
        Intent i;
        if (que == CARPETA) {
            i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        } else {
            i = new Intent(que == EXPORTAR ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType(que == EXPORTAR ? "application/zip" : "*/*");
            if (que == EXPORTAR) i.putExtra(Intent.EXTRA_TITLE, Partidas.nombre());
        }
        try {
            startActivityForResult(i, que);
        } catch (ActivityNotFoundException e) {
            avisar("Este celular no tiene con qué elegir archivos.");
        }
    }

    @Override
    protected void onActivityResult(int que, int como, Intent datos) {
        super.onActivityResult(que, como, datos);
        Uri donde = datos == null ? null : datos.getData();
        if (como != RESULT_OK || donde == null) return;
        if (que == ZIP || que == CARPETA) {
            trabajar("Copiando tu juego…", () -> {
                if (que == ZIP) {
                    paquete.ponerZip(donde, this::avance);
                } else {
                    paquete.ponerCarpeta(donde, this::avance);
                }
                avance(-1, "Poniendo el mod…");
                paquete.ponerMod();
                return null;
            });
        } else if (que == EXPORTAR) {
            trabajar("Guardando tus partidas…", () -> {
                int n = Partidas.exportar(this, paquete.juego, donde);
                return "Partidas guardadas (" + n + " archivos). Ese ZIP también sirve en el PC: lleva la carpeta «data/partidas» del juego.";
            });
        } else if (que == IMPORTAR) {
            trabajar("Leyendo las partidas…", () -> {
                Map<String, byte[]> nuevas = Partidas.leer(this, donde);
                runOnUiThread(() -> confirmar(nuevas));
                return null;
            });
        }
    }

    private void confirmar(Map<String, byte[]> nuevas) {
        new AlertDialog.Builder(this).setTitle("Traer partidas")
            .setMessage(Partidas.hay(paquete.juego)
                ? "Las del ZIP van a reemplazar a las que tengan el mismo número en este celular. Antes se guarda una copia de las de ahora."
                : "Se van a poner las partidas del ZIP.")
            .setNegativeButton("Cancelar", null)
            .setPositiveButton("Traer", (d, b) -> trabajar("Poniendo las partidas…", () -> {
                Partidas.poner(this, paquete.juego, nuevas);
                return "Partidas puestas.";
            })).show();
    }

    private void partidas() {
        if (ocupado) return;
        if (!listo) {
            avisar("Primero elige tu copia del juego.");
            return;
        }
        if (jugando()) {
            avisar("Cierra antes el juego, que está abierto.");
            return;
        }
        String[] que = {"Guardar en un ZIP", "Traer de un ZIP", "Poner otra vez el juego"};
        new AlertDialog.Builder(this).setTitle("Partidas y juego").setItems(que, (d, i) -> {
            if (i == 2) {
                elegir();
            } else {
                pedir(i == 0 ? EXPORTAR : IMPORTAR);
            }
        }).show();
    }

    /** El juego corre en su propio proceso, que se cierra con él. */
    private boolean jugando() {
        List<ActivityManager.RunningAppProcessInfo> l = getSystemService(ActivityManager.class).getRunningAppProcesses();
        return l != null && l.stream().anyMatch(p -> p.processName.endsWith(":juego"));
    }

    // ---------- versiones nuevas ----------

    private void actualizar() {
        if (nueva != null) {
            preguntar();
        } else {
            buscar(true);
        }
    }

    private void buscar(boolean pedido) {
        if (buscando) return;
        buscando = true;
        actualizar.setText("Buscando…");
        new Thread(() -> {
            Actualizador.Nueva n = null;
            String error = null;
            try {
                n = Actualizador.buscar(this);
            } catch (IOException e) {
                error = "No se pudo buscar: " + e.getMessage();
            }
            Actualizador.Nueva hay = n;
            String dice = error;
            runOnUiThread(() -> {
                buscando = false;
                nueva = hay;
                actualizar.setText(hay == null ? "Actualizar" : "Hay versión " + hay.version);
                if (hay == null) {
                    if (pedido) avisar(dice == null ? "Ya tienes la última versión." : dice);
                } else if (pedido) {
                    preguntar();
                } else if (ajustes.datos.getLong("omitida", 0) != hay.codigo) {
                    // sola, si ya tiene permiso y no gasta datos; si no, pregunta
                    if (getPackageManager().canRequestPackageInstalls() && Actualizador.gratis(this)) {
                        bajar();
                    } else {
                        preguntar();
                    }
                }
            });
        }).start();
    }

    private void preguntar() {
        if (isFinishing()) return;
        String que = "Versión " + nueva.version + (nueva.mod.isEmpty() ? "" : " con el mod " + nueva.mod) + ". Son " + nueva.megas()
            + " y tus partidas no se tocan." + (nueva.notas.isEmpty() ? "" : "\n\n" + nueva.notas);
        new AlertDialog.Builder(this).setTitle("Hay una versión nueva").setMessage(que)
            .setPositiveButton("Actualizar", (d, b) -> {
                ajustes.datos.edit().remove("omitida").commit();
                bajar();
            })
            .setNegativeButton("Ahora no", (d, b) -> ajustes.datos.edit().putLong("omitida", nueva.codigo).commit()).show();
    }

    private void bajar() {
        if (buscando) return;
        buscando = true;
        Actualizador.Nueva n = nueva;
        new Thread(() -> {
            String error = null;
            try {
                int[] antes = {-1};
                descargada = Actualizador.descargar(this, n, p -> {
                    if (p != antes[0]) runOnUiThread(() -> actualizar.setText("Bajando " + p + " %"));
                    antes[0] = p;
                });
            } catch (IOException e) {
                error = "No se pudo descargar: " + e.getMessage();
            }
            String dice = error;
            runOnUiThread(() -> {
                buscando = false;
                actualizar.setText("Hay versión " + n.version);
                if (dice != null) avisar(dice);
                else if (abierta == this) ofrecer();
            });
        }).start();
    }

    /** Ya está descargada: se instala si no se está jugando ni copiando nada. */
    private void ofrecer() {
        if (ocupado || jugando()) return;
        if (!getPackageManager().canRequestPackageInstalls()) {
            File f = descargada;
            descargada = null;
            new AlertDialog.Builder(this).setTitle("Falta un permiso")
                .setMessage("Para instalar la versión nueva, activa «Permitir de esta fuente» en la pantalla que se abre y vuelve aquí. Solo se hace una vez.")
                .setNegativeButton("Ahora no", null)
                .setPositiveButton("Abrir", (d, b) -> {
                    descargada = f;
                    startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName())));
                }).show();
            return;
        }
        File f = descargada;
        descargada = null;
        trabajar("Instalando la versión nueva. La app se cierra sola: vuelve a abrirla.", () -> {
            Actualizador.instalar(this, f);
            return null;
        });
    }

    static void noSeInstalo(boolean cancelada, String detalle) {
        Inicio i = abierta;
        if (i == null) return;
        if (cancelada) {
            if (i.nueva != null) i.ajustes.datos.edit().putLong("omitida", i.nueva.codigo).commit();
        } else {
            i.avisar("Android no instaló la versión nueva" + (detalle == null ? "." : ": " + detalle));
        }
    }
}
