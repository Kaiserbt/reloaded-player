package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.os.Bundle;
import android.widget.FrameLayout;
import android.widget.ImageView;

/** Cambiar los controles sin abrir el juego. */
public class Editor extends Activity {
    private BarraEdicion barra;

    @Override
    protected void onCreate(Bundle estado) {
        super.onCreate(estado);
        FrameLayout caja = new FrameLayout(this);
        ImageView fondo = new ImageView(this);
        new Ajustes(this).pintarPortada(this, fondo);
        fondo.setScaleType(ImageView.ScaleType.CENTER_CROP);
        caja.addView(fondo);
        Controles c = new Controles(this);
        caja.addView(c);
        barra = new BarraEdicion(this, c, this::finish);
        caja.addView(barra, barra.sitio());
        setContentView(caja);
    }

    @Override
    public void onWindowFocusChanged(boolean foco) {
        super.onWindowFocusChanged(foco);
        if (foco) Vistas.completa(this);
    }

    @Override
    public void onBackPressed() {
        barra.listo();
    }
}
