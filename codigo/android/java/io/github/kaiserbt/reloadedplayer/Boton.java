package io.github.kaiserbt.reloadedplayer;

/** Un control de la pantalla. Las medidas van en centésimas del alto; x e y, desde el centro. */
final class Boton {
    /** En vez de una tecla: abrir el teclado del celular, y mostrar u ocultar los botones extra. */
    static final int TECLADO = -1, MAS = -2;

    /** Lo que se puede poner en un botón nuevo: nombre, qué hace y teclas. Son las de siempre del juego y del mod. */
    static final Object[][] CATALOGO = {
        {"Z", "Aceptar, ataque 1", 'Z'}, {"X", "Cancelar, ataque 2", 'X'}, {"C", "Ataque 3", 'C'}, {"V", "Ataque 4", 'V'},
        {"Enter", "Menú principal", 0x0D}, {"Esp", "Menú de Pokémon", 0x20}, {"Shift", "Shift", 0x10}, {"Ctrl", "Tiempo y stats en combate", 0x11},
        {"Esc", "Salir", 0x1B}, {"Rápido", "Avance rápido (mantener)", 0x09},
        {"Guardar", "Guarda un estado rápido (Ctrl + S)", 0x11, 'S'}, {"Cargar", "Vuelve al estado rápido (Ctrl + L)", 0x11, 'L'},
        {"Mapa", "Muestra u oculta el mapa (Ctrl + M)", 0x11, 'M'},
        {"F3", "Menú del mod", 0x72}, {"M", "En combate: mega, Z, Dinamax, Tera", 'M'}, {"K", "Megaevoluciona a quien te sigue", 'K'},
        {"G", "Cura tu equipo", 'G'}, {"Cámara", "Cámara normal o alejada (Shift + Z)", 0x10, 'Z'}, {"Inicio", "Equipos guardados", 0x24},
        {"S", "Estela en el cuaderno, o la colonia", 'S'}, {"J", "Ir a una célula Z", 'J'}, {"U", "Debilitar enemigos", 'U'},
        {"F", "Atravesar paredes, o buscar en la mochila", 'F'},
        {"T", "Hablar", 'T'}, {"Y", "Hablar personal", 'Y'}, {"R", "Exclamación", 'R'}, {"E", "Configurar exclamación", 'E'},
        {"O", "Mochila", 'O'}, {"P", "Ficha del entrenador", 'P'}, {"Q", "Cuaderno de guías", 'Q'}, {"L", "Áreas", 'L'}, {"W", "Tecla W", 'W'},
        {"0", "Comandos", '0'}, {"Re", "Página arriba", 0x21}, {"Av", "Página abajo", 0x22},
        {"F1", "Tecla F1", 0x70}, {"F2", "Reiniciar", 0x71}, {"F4", "Pantalla completa", 0x73}, {"F5", "Guardar la partida", 0x74},
        {"F6", "Cargar la partida", 0x75}, {"F7", "Escalado", 0x76}, {"F8", "Tecla F8", 0x77}, {"F9", "Captura de pantalla", 0x78},
        {"F10", "Sonido", 0x79}, {"F11", "Opciones", 0x7A}, {"F12", "Pokédex", 0x7B},
        {"Abc", "Teclado del celular", TECLADO}, {"Más", "Muestra u oculta los botones extra", MAS},
    };

    final String nombre;
    final int[] teclas;
    float x, y, r;
    /** Solo se ve con «Más» abierto. */
    boolean extra;
    /** Se queda pulsado hasta que se vuelve a tocar. */
    boolean fijo;
    /** Si ahora está pulsado. */
    boolean baja;

    Boton(String nombre, int... teclas) {
        this.nombre = nombre;
        this.teclas = teclas;
    }

    /** El del catálogo que está en ese puesto. */
    static Boton de(int i) {
        Object[] c = CATALOGO[i];
        int[] teclas = new int[c.length - 2];
        for (int n = 0; n < teclas.length; n++) {
            teclas[n] = c[n + 2] instanceof Character ? (Character) c[n + 2] : (Integer) c[n + 2];
        }
        return new Boton((String) c[0], teclas);
    }

    static Boton de(String nombre) {
        for (int i = 0; i < CATALOGO.length; i++) {
            if (CATALOGO[i][0].equals(nombre)) {
                return de(i);
            }
        }
        return null;
    }
}
