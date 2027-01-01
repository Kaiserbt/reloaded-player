# Guía del launcher de Reloaded Player

El launcher es el programa que abre el juego. Se encarga de instalar el mod, guardar tus partidas, hacer copias de seguridad, guardar estados rápidos y mantenerse actualizado.

Esta guía explica lo que ves como jugador. Las demás pestañas del programa (Mods, Datos, Pruebas y Exportar) son solo para el autor y no salen en el modo jugador.

Si buscas las teclas, mira [ATAJOS.md](ATAJOS.md). Si buscas lo que trae el mod, mira [GUIA_MOD.md](GUIA_MOD.md).

## Pestañas del modo jugador

El launcher tiene tres pestañas:

1. **Biblioteca**: tus juegos. Aquí importas el juego y lo abres.
2. **Partidas**: tus partidas, copias de seguridad y estados rápidos.
3. **Opciones**: cómo se ve el juego, los controles del mando, las copias y las actualizaciones.

Si juegas en el celular, mira [App de Android](#app-de-android).

## Biblioteca

### Importar un juego

Pulsa **➕ Importar juego…** y elige el `.exe` del juego original *Pokémon Reloaded 1.9.3.2*, el que está dentro de su carpeta. El launcher instala el mod, los Pokémon nuevos, las megapiedras y la tienda. Solo añade archivos que faltan: no reemplaza los del juego ni tus partidas.

Si el juego que eliges no es la versión 1.9.3.2, el launcher no lo instala.

### Cada juego de la lista

Cada juego sale con su nombre, su carpeta y la versión del mod que tiene. Tiene cuatro botones:

- **▶ Jugar**: abre el juego. Solo se activa si no hay otro juego abierto ni instalándose.
- **Partidas**: abre la pestaña Partidas de ese juego.
- **Renombrar**: cambia el nombre que sale en la lista. No cambia nada del juego.
- **Quitar**: lo quita de la biblioteca. **No borra** nada del juego ni de tus partidas. Te pide confirmar.

### Versión del juego

Arriba de la lista hay un desplegable **Versión del juego**:

- **Renovada** (por defecto): menús nuevos, letra nueva, mapa en vivo y opciones de imagen.
- **Legacy (clásico)**: la letra, los menús y los combates originales del juego. Se usa el mismo juego y las mismas partidas.

El cambio se nota la próxima vez que abras el juego.

### Reglas y modos de juego

La pestaña **Reglas** ya no existe: los modos de juego se eligen dentro del juego, con **F3 > Modos y dificultad**. Si en la carpeta `data` del juego quedaba un archivo `reglas_nueva.txt`, al pulsar **Jugar** el launcher lo mueve a `ReloadedPlayer_datos\copias_contenido` para que no se aplique a partidas nuevas.

## Partidas

Aquí ves y administras tus partidas del juego que tengas seleccionado en la Biblioteca.

- **🔄 Actualizar**: vuelve a leer la lista de partidas.
- **Partidas del juego**: la lista de tus partidas, con su número de slot, su nombre, su lugar y la fecha de la última vez que se guardaron.
- **💾 Hacer copia de seguridad ahora**: copia tus partidas en este momento.
- **📂 Abrir carpeta de copias**: abre la carpeta donde están las copias.

### Copias de seguridad

Las copias se hacen solas antes de cada vez que juegas (si lo dejas activado en Opciones). Puedes ver la lista y elegir una copia:

- Al elegir una copia, ves qué partidas tiene.
- **Restaurar** pone de nuevo una partida de esa copia. Antes de restaurar se guarda una copia de la partida actual, para que no se pierda.
- **Restaurar todas las partidas de esta copia** reemplaza todas tus partidas por las de la copia.

Restaurar necesita que el juego esté cerrado. Las copias manuales y las de "antes de restaurar" no se borran solas.

### Estados rápidos

Un estado rápido guarda el momento exacto en que estás, incluso en medio de un combate. Es distinto de guardar la partida: **sigue guardando también dentro del juego**. Durante el multijugador no se pueden usar.

- **Ctrl+S** guarda el estado principal y **Ctrl+L** vuelve a él.
- **Ctrl+1** a **Ctrl+5** guardan estados numerados y **Alt+1** a **Alt+5** los cargan.
- Los estados siguen sirviendo al actualizar el mod: vuelves al mismo sitio, con las novedades del mod nuevo. Los anteriores a la v10.59 se adaptan a la mochila ampliada; si no se puede hacer con seguridad, se avisa y no carga el estado.
- Si el estado es de un combate hecho con otra versión del mod, el juego te pide pulsar las teclas otra vez para cargarlo.
- Los estados que guardaste con un launcher anterior a la v1.19.4 salen en la lista con su versión. Para usar uno con **Ctrl+L**, pulsa **Usar con Ctrl+L**. El estado que había antes pasa a ser el anterior y no se pierde.

## Opciones

### Ayudas visuales

- **Marcas ! en los NPC (solo para partidas nuevas)**: azul si es parte de una misión y amarillo si te da un objeto. Las partidas ya empezadas conservan lo que tenían.

### Pantalla

Solo se ven con la versión Renovada:

- **Menús nuevos (equipo, mochila y buscadores)**: usa las ventanas nuevas del launcher para el equipo, la mochila y los buscadores.
- **Mostrar el mapa en vivo arriba a la derecha**: muestra el mapa en vivo, que se oculta al pasar por debajo. **Ctrl+M** lo muestra u oculta durante el juego. Con clic derecho en el mapa puedes teletransportarte. El mapa muestra personas, entrenadores, objetos, objetos ocultos, marcas y células.
- **Letra del juego**: elige la letra. El cambio se ve al volver a abrir el juego.
- **Imagen nítida (experimental)**: dibuja el juego al tamaño de la ventana en vez de estirarlo, para que el texto se vea más definido. Los dibujos del juego no cambian.
- **Movimiento suave a 60 fps (experimental)**: suaviza el movimiento dibujando una imagen intermedia entre cada dos. Si algo se ve raro, apágalo.

En Windows 7 el mapa en vivo y el movimiento suave empiezan apagados, por ser equipos más antiguos.

### Mando (compatible con Xbox)

Puedes asignar un botón del mando a cada tecla del juego. El botón **Restablecer** devuelve los valores originales. El **avance rápido** (mantener Tab) también se puede poner en un botón.

### Durante el juego

Un recordatorio de las teclas del launcher. Están en [ATAJOS.md](ATAJOS.md).

### Copias de seguridad

- **Copiar las partidas antes de cada sesión de juego**: hace una copia antes de cada vez que juegas. Viene activado.
- **Copias automáticas que se guardan por juego**: cuántas copias automáticas se guardan. Puedes poner **0** para guardarlas todas.

### Actualizaciones

- **Buscar actualizaciones**: busca una versión nueva del launcher o del mod. El launcher también lo busca solo al abrirse.
- Las actualizaciones no se descargan sin que pulses **Actualizar**. La lista de códigos de regalo se descarga sola al abrir el launcher. Los archivos que se cambian se guardan antes en una copia, y tus partidas y opciones no se tocan.
- Si no hay internet, el launcher funciona igual.

## Cómo se actualiza

Al abrir el launcher busca en la página de descargas si hay algo nuevo y te lo ofrece:

- **Launcher nuevo**: se descarga y reemplaza al anterior.
- **Contenido nuevo** (mod, Pokémon, megapiedras, tienda): se descarga aparte y se instala en tu juego.

Desde la v1.26.4, el launcher descarga solo las partes que cambiaron de cada actualización. Comprueba el resultado y, si algo no encaja, descarga la versión completa.

La primera vez que lo abres después de actualizar, una ventana muestra las novedades, con su fecha y por temas. Ahí también puedes abrir las de versiones anteriores. Para volver a leerlas, usa **Ver novedades** en **Opciones**.

El mod nuevo reemplaza al anterior. El mod anterior se guarda en `ReloadedPlayer_datos\copias_contenido`.

Si tu juego tiene un mod de la v10.58 a la v10.65, el launcher solo cambia las partes del mod que son distintas, al abrirse o al pulsar **Jugar**, con el juego cerrado. Comprueba el resultado antes de usarlo. Si algo falla, pone el mod completo que lleva dentro y te avisa; si tampoco puede, tu mod queda como estaba.

## Multijugador

Para jugar con otra persona, abre el juego con **Jugar** y elige **Multijugador** en la pantalla de inicio. Los dos necesitan la misma versión. Los pasos están en la [guía del mod](GUIA_MOD.md#multijugador).

El launcher guarda tu cuenta del multijugador en `ReloadedPlayer_datos\online`. No la compartas.

## App de Android

La app lleva el mismo mod que el launcher. Necesita Android 9 o posterior y un celular de 64 bits.

- **Elegir el juego**: la primera vez pide tu copia, el ZIP `Proyecto Reloaded The Last Beta 1.9.3.2.zip` que **no** dice x64. También vale la carpeta de tu juego del PC, aunque tarda más. Ocupa unos 300 MB.
- **Controles**: mando en la pantalla, en cruceta o stick. Puedes mover los botones, cambiar su tamaño, agregar y quitar, y elegir su color y su forma. Hay botones para todas las letras, los números, las flechas y las teclas F. El botón **Mapa** oculta o muestra el mapa, y en **Ajustes** se elige si es pequeño. En multijugador, tu compañero es el cuadro celeste del mapa; si está en otra zona, sale un segundo mapa con esa zona. El teclado del celular se abre solo cuando hay que escribir.
- **Partidas**: **Guardar en un ZIP** y **Traer de un ZIP** sirven para pasarlas entre el celular y el PC, porque llevan la carpeta `data/partidas`. Al traerlas se guarda antes una copia de las que había. Los estados rápidos no van en el ZIP.
- **Mapa en vivo**: mantén el dedo en el mapa para ir a ese sitio. Se quita en **Ajustes**.
- **Música**: suena la música MIDI del juego.
- **Regalos y novedades**: descarga los regalos al abrirse. Las novedades salen una vez al actualizar y se releen en **Ajustes > Ver novedades**.
- **Actualizaciones**: la app busca versiones nuevas al abrirse. Tus partidas no se tocan.

## Carpetas del launcher

El launcher crea a su lado la carpeta `ReloadedPlayer_datos`, con tus opciones, las copias de seguridad y los estados rápidos. **No la borres.**

Dentro de la carpeta del juego, tus partidas están en `data\partidas`. Para pasarlas a otro equipo, copia esa carpeta completa.

## Problemas frecuentes

- **"No hay carpeta data junto al exe"**: elige el `.exe` que está dentro de la carpeta del juego, no uno suelto.
- **"No parece la versión 1.9.3.2"**: tu juego es de otra versión y el mod no le sirve.
- **No se abre o sale en negro**: actualiza los controladores de la tarjeta gráfica.
- **Algo se ve raro**: prueba con la versión Legacy y cuéntalo en [Issues](../../issues), con una captura y tu versión de Windows.
