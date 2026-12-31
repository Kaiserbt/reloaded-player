package io.github.kaiserbt.reloadedplayer;

import android.view.Surface;

/** El motor del juego (OpenGMK/gm8emulator/src/android_main.rs). */
final class Motor {
    static {
        System.loadLibrary("gm8emulator");
    }

    /** Corre el juego hasta que se cierra. Las opciones son las mismas que en PC, con el juego primero. */
    static native int correr(String registro, String[] opciones);

    /** Crea `salida` aplicando el parche a `base`. Devuelve null, o qué falló. */
    static native String parchar(String base, String parche, String salida);

    /** null al quitarla: no vuelve hasta que el motor deja de dibujar en ella. */
    static native void superficie(Surface superficie, int ancho, int alto);

    static native void pausa(boolean pausa);

    static native void cerrar();

    /** Los mismos códigos de tecla que en Windows. */
    static native void tecla(int codigo, boolean baja);

    /** Como tecla, con la letra que escribe (0 si ninguna). */
    static native void teclaLetra(int codigo, boolean baja, int letra);

    static native void texto(String texto);

    /** Lo que se está escribiendo en el juego, o null si ahora no pide texto. */
    static native String escribiendo();

    /** Si ahora se camina o se pelea: ahí el juego admite dos flechas a la vez. */
    static native boolean camina();

    /** Lo que el juego acaba de copiar, una sola vez, o null. */
    static native String copiado();

    /** 0 mueve, 1 pulsa y 2 suelta. */
    static native void toque(int que, float x, float y);
}
