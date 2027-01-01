package io.github.kaiserbt.reloadedplayer;

import android.app.Activity;
import android.content.Context;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.View;
import android.widget.TextView;

/** Piezas de las pantallas de la app. */
final class Vistas {
    private Vistas() {}

    static int dp(Context c, float n) {
        return Math.round(n * c.getResources().getDisplayMetrics().density);
    }

    static TextView texto(Context c, String t, float alto) {
        TextView v = new TextView(c);
        v.setText(t);
        v.setTextSize(alto);
        v.setTextColor(0xFFFFFFFF);
        v.setGravity(Gravity.CENTER);
        return v;
    }

    static TextView boton(Context c, String t, float alto, boolean principal, Runnable que) {
        TextView v = texto(c, t, alto);
        v.setTypeface(Typeface.create("sans-serif-medium", principal ? Typeface.BOLD : Typeface.NORMAL));
        v.setBackgroundResource(principal ? R.drawable.boton : R.drawable.boton_suave);
        v.setPadding(dp(c, 14), 0, dp(c, 14), 0);
        v.setOnClickListener(x -> que.run());
        return v;
    }

    /** Sin las barras del celular. */
    static void completa(Activity a) {
        a.getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }
}
