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
        {"A", "Tecla A", 'A'}, {"B", "Tecla B", 'B'}, {"D", "Tecla D", 'D'}, {"H", "Tecla H", 'H'}, {"I", "Tecla I", 'I'},
        {"N", "Tecla N", 'N'},
        {"1", "Número 1", '1'}, {"2", "Número 2", '2'}, {"3", "Número 3", '3'}, {"4", "Número 4", '4'}, {"5", "Número 5", '5'},
        {"6", "Número 6", '6'}, {"7", "Número 7", '7'}, {"8", "Número 8", '8'}, {"9", "Número 9", '9'},
        {"↑", "Flecha arriba", 0x26}, {"↓", "Flecha abajo", 0x28}, {"←", "Flecha izquierda", 0x25}, {"→", "Flecha derecha", 0x27},
        {"Borrar", "Borrar (retroceso)", 0x08}, {"Alt", "Alt", 0x12}, {"Supr", "Suprimir", 0x2E}, {"Ins", "Insertar", 0x2D},
        {"Fin", "Fin", 0x23},
    };

    /** Los grupos en que se ofrecen al agregar uno. */
    static final String[] GRUPOS = {"Aceptar, menús y movimiento", "Juego y mod", "Todas las letras", "Números y otras teclas", "Teclas F"};

    static boolean enGrupo(int i, int grupo) {
        String n = (String) CATALOGO[i][0];
        boolean letra = n.length() == 1 && Character.isLetter(n.charAt(0));
        boolean numero = n.length() == 1 && Character.isDigit(n.charAt(0));
        boolean efe = n.length() > 1 && n.charAt(0) == 'F' && Character.isDigit(n.charAt(1));
        switch (grupo) {
            case 0:
                return java.util.Arrays.asList("Z", "X", "C", "V", "Enter", "Esp", "Shift", "Ctrl", "Esc", "Rápido", "Abc", "Más",
                    "↑", "↓", "←", "→").contains(n);
            case 1:
                return java.util.Arrays.asList("Guardar", "Cargar", "Mapa", "F3", "M", "K", "G", "Cámara", "Inicio", "S", "J", "U",
                    "F", "T", "Y", "R", "E", "O", "P", "Q", "L", "W", "0", "Re", "Av").contains(n);
            case 2:
                return letra;
            case 3:
                return numero || java.util.Arrays.asList("Borrar", "Alt", "Supr", "Ins", "Fin", "Re", "Av").contains(n);
            default:
                return efe;
        }
    }

    /** Los colores que se pueden elegir; el primero es el que le toca por ser el botón que es. */
    static final String[] COLORES = {"automático", "verde", "rojo", "azul", "amarillo", "morado", "celeste", "gris", "rosa"};
    private static final int[] TONOS = {0, 0x2E9E4F, 0xD93A3A, 0x2478D4, 0xD99A14, 0x7B4FD0, 0x0F9DB0, 0x4B5866, 0xCF3F86};
    static final String[] FORMAS = {"automática", "redondo", "alargado", "cuadrado"};
    static final int REDONDO = 1, ALARGADO = 2, CUADRADO = 3;

    /** El color (sin transparencia) con que se pinta; con «colores» apagado, los automáticos van todos iguales. */
    int tono(boolean colores) {
        if (color > 0 && color < TONOS.length) {
            return TONOS[color];
        }
        if (!colores) {
            return 0x22202E;
        }
        switch (nombre) {
            case "Z": return TONOS[1];
            case "X": return TONOS[2];
            case "C": return TONOS[3];
            case "V": return TONOS[4];
            case "Enter": case "Esp": case "Shift": case "Más": case "Abc": return TONOS[5];
            case "Mapa": return TONOS[6];
            default: return TONOS[7];
        }
    }

    int forma() {
        return forma > 0 && forma < FORMAS.length ? forma : nombre.length() > 1 ? ALARGADO : REDONDO;
    }

    /** La mitad de su ancho, en radios. */
    float ancho() {
        return forma() == ALARGADO ? 1.2f : 1;
    }

    /** Lo que se lee debajo de la tecla, para saber qué hace. */
    String leyenda() {
        switch (nombre) {
            case "Z": return "aceptar";
            case "X": return "atrás";
            case "Enter": return "menú";
            case "Esp": return "equipo";
            default: return null;
        }
    }

    final String nombre;
    final int[] teclas;
    float x, y, r;
    /** Solo se ve con «Más» abierto. */
    boolean extra;
    /** Se queda pulsado hasta que se vuelve a tocar. */
    boolean fijo;
    /** Si ahora está pulsado. */
    boolean baja;
    /** Puestos en COLORES y FORMAS. */
    int color, forma;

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
