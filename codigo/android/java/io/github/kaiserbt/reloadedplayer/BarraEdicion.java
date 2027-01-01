package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.app.AlertDialog;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Los botones para cambiar los controles. Sirve igual sobre el juego que desde el inicio. */
final class BarraEdicion extends LinearLayout {
    private final Activity actividad;
    private final Controles controles;
    private final Runnable alCerrar;
    private final TextView aviso;
    private final TextView menos, mas, quitar, fijo, extra, tipo, color, forma;

    BarraEdicion(Activity a, Controles c, Runnable alCerrar) {
        super(a);
        actividad = a;
        controles = c;
        this.alCerrar = alCerrar;
        setOrientation(VERTICAL);
        setGravity(Gravity.CENTER);
        setBackgroundResource(R.drawable.boton_suave);
        int p = Vistas.dp(a, 8);
        setPadding(p, p, p, p);
        setClickable(true); // lo que se toque aquí no llega a los controles
        aviso = Vistas.texto(a, "", 14);
        addView(aviso);
        LinearLayout uno = fila(), tres = fila(), dos = fila();
        color = boton(tres, "", () -> controles.cambiar(false));
        forma = boton(tres, "", () -> controles.cambiar(true));
        menos = boton(uno, "Más chico", () -> controles.tamano(-1));
        mas = boton(uno, "Más grande", () -> controles.tamano(1));
        fijo = boton(uno, "", () -> controles.elegido().fijo = !controles.elegido().fijo);
        extra = boton(uno, "", () -> controles.elegido().extra = !controles.elegido().extra);
        quitar = boton(uno, "Quitar", controles::quitar);
        tipo = boton(dos, "", () -> {
            controles.disposicion().stick = !controles.disposicion().stick;
            controles.disposicion().propia = true;
        });
        boton(dos, "Agregar botón", this::agregar);
        boton(dos, "De fábrica", () -> new AlertDialog.Builder(actividad).setMessage("¿Volver a los controles de fábrica?")
            .setPositiveButton("Sí", (x, y) -> controles.deFabrica()).setNegativeButton("No", null).show());
        boton(dos, "Listo", this::listo);
        controles.editar(this::mostrar);
        post(this::mostrar);
    }

    FrameLayout.LayoutParams sitio() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
    }

    private LinearLayout fila() {
        LinearLayout f = new LinearLayout(getContext());
        f.setGravity(Gravity.CENTER);
        addView(f);
        return f;
    }

    private TextView boton(LinearLayout fila, String nombre, Runnable que) {
        TextView b = Vistas.boton(actividad, nombre, 13, false, () -> {
            que.run();
            mostrar();
        });
        int p = Vistas.dp(actividad, 3);
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, Vistas.dp(actividad, 40));
        l.setMargins(p, p, p, p);
        fila.addView(b, l);
        return b;
    }

    private void mostrar() {
        if (controles.disposicion() == null) {
            return;
        }
        Boton b = controles.elegido();
        boolean cruz = controles.elegidaCruceta();
        aviso.setText(b != null ? "«" + b.nombre + "»: arrástralo, o júntale o sepárale dos dedos"
            : cruz ? "Movimiento: arrástralo, o cambia su tamaño" : "Toca un control para moverlo o cambiarlo");
        menos.setVisibility(b != null || cruz ? VISIBLE : GONE);
        mas.setVisibility(menos.getVisibility());
        int suyo = b != null && b.teclas[0] >= 0 ? VISIBLE : GONE;
        fijo.setVisibility(suyo);
        extra.setVisibility(suyo);
        color.setVisibility(b != null ? VISIBLE : GONE);
        forma.setVisibility(color.getVisibility());
        // sin «Más» no se podría volver a ver lo que guarda
        quitar.setVisibility(b != null && b.teclas[0] != Boton.MAS ? VISIBLE : GONE);
        if (b != null) {
            fijo.setText(b.fijo ? "Se queda pulsado" : "Normal");
            extra.setText(b.extra ? "Dentro de «Más»" : "Siempre visible");
            color.setText("Color: " + Boton.COLORES[b.color % Boton.COLORES.length]);
            forma.setText("Forma: " + Boton.FORMAS[b.forma % Boton.FORMAS.length]);
        }
        tipo.setText(controles.disposicion().stick ? "Cambiar a cruceta" : "Cambiar a stick");
        controles.invalidate();
    }

    private void agregar() {
        new AlertDialog.Builder(actividad).setTitle("¿Qué botón agregas?")
            .setItems(Boton.GRUPOS, (x, g) -> agregar(g)).setNegativeButton("Cancelar", null).show();
    }

    private void agregar(int grupo) {
        java.util.List<String> nombres = new java.util.ArrayList<>();
        java.util.List<Integer> puestos = new java.util.ArrayList<>();
        for (int i = 0; i < Boton.CATALOGO.length; i++) {
            if (Boton.enGrupo(i, grupo)) {
                puestos.add(i);
            }
        }
        if (grupo == 2) {
            puestos.sort((i, j) -> ((String) Boton.CATALOGO[i][0]).compareTo((String) Boton.CATALOGO[j][0]));
        }
        for (int i : puestos) {
            nombres.add(Boton.CATALOGO[i][0] + "  ·  " + Boton.CATALOGO[i][1]);
        }
        new AlertDialog.Builder(actividad).setTitle(Boton.GRUPOS[grupo])
            .setItems(nombres.toArray(new String[0]), (x, i) -> controles.agregar(puestos.get(i)))
            .setNegativeButton("Atrás", (x, y) -> agregar()).show();
    }

    void listo() {
        if (controles.disposicion() != null) {
            if (controles.disposicion().propia) {
                controles.disposicion().guardar(actividad);
            } else {
                Disposicion.olvidar(actividad);
            }
        }
        controles.editar((Controles.Eleccion) null);
        ((ViewGroup) getParent()).removeView(this);
        alCerrar.run();
    }
}
