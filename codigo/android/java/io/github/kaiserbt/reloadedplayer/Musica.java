package io.github.kaiserbt.reloadedplayer;

import android.media.AudioAttributes;
import android.media.MediaPlayer;
import android.util.Log;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;

/** La música MIDI del juego, con el sintetizador de Android. La maneja el motor (game/audio/midi.rs), desde su propio hilo. */
final class Musica {
    private static MediaPlayer suena;
    private static File carpeta;
    private static boolean pausa;

    private Musica() {}

    static synchronized void preparar(File cache) {
        carpeta = cache;
    }

    static synchronized void tocar(byte[] cancion, boolean repetir, float volumen) {
        parar();
        MediaPlayer m = new MediaPlayer();
        try {
            // Android reconoce una canción MIDI por su archivo
            File f = new File(carpeta, "musica.mid");
            Files.write(f.toPath(), cancion);
            m.setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_GAME)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build());
            m.setDataSource(f.getPath());
            m.setLooping(repetir);
            m.setVolume(volumen, volumen);
            m.prepare();
            suena = m;
            if (!pausa) m.start();
        } catch (IOException | RuntimeException e) {
            // sin esa canción se puede jugar igual
            Log.w("ReloadedPlayer", "música", e);
            m.release();
            suena = null;
        }
    }

    static synchronized void volumen(float volumen) {
        if (suena != null) suena.setVolume(volumen, volumen);
    }

    static synchronized void parar() {
        if (suena != null) suena.release();
        suena = null;
    }

    /** Con el juego en segundo plano no suena nada. */
    static synchronized void pausar(boolean si) {
        pausa = si;
        if (suena == null) return;
        try {
            if (si) suena.pause();
            else suena.start();
        } catch (IllegalStateException e) {
            Log.w("ReloadedPlayer", "música", e);
        }
    }
}
