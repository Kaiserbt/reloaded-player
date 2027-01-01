# Modos de juego

Guía de los modos de juego para el mod v10.72 y el launcher 1.27.0. Las reglas de cada modo se escribieron con el código del mod v10.53 y no se han vuelto a comprobar. Lo marcado con *(sin confirmar)* no está comprobado en el código.

## Cómo se activan

- **Desde el juego:** en la PC de tu cuarto, **Modos de juego**; o con **F3 > Ajustes de juego > Modos de juego**. *(sin confirmar)* Los cambios se aplican al confirmar en **Revisar y confirmar**.
- El launcher ya no tiene pestaña **Reglas** (desde la v1.26.2): los modos se eligen dentro del juego.

## En multijugador

- Los modos y la dificultad los pone quien creó la partida. El otro recibe un aviso con los que hay y no puede cambiarlos.
- Los del otro quedan guardados y vuelven al cerrarse la conexión.
- En los combates de dos no se aplican los dobles ni VGC. Entre ustedes tampoco valen el Modo Inverso ni la dificultad.
- En un Nuzlocke, las caídas en el combate juntos cuentan en la partida de su dueño. Las del combate entre ustedes no cuentan.

## Nuzlocke

- Una captura por ruta. Cuando la usas, allí ya no puedes lanzar Poké Balls.
- El Pokémon que se debilita va a la PC y no se puede sacar.
- Si te quedas sin ningún Pokémon que puedas usar, uno de tu equipo sigue contigo para que puedas continuar. *(sin confirmar)*
- Los encuentros únicos no gastan la ruta.

Tiene tres opciones:

| Opción | Qué hace |
| --- | --- |
| Sin familias repetidas | No puedes capturar a un Pokémon de la familia de uno que ya tienes. La ruta sigue libre hasta que salga otro. |
| Shiny siempre libres | Un shiny se puede capturar aunque la ruta esté usada, y no la gasta. |
| Solo el primer encuentro | Solo vale el primer salvaje de cada ruta. La ruta se marca al empezar el encuentro, antes de saber el resultado, así que huir o vencerlo también la gasta. Empieza a contar cuando tienes Poké Balls. |

## Modo aleatorio

Cambia los Pokémon por otros de fuerza parecida y con la etapa evolutiva según el nivel. Puedes elegir qué partes cambian:

- **Salvajes:** los de la hierba, el agua y las cuevas.
- **Entrenadores:** los equipos de rivales, líderes y demás entrenadores.
- **Iniciales:** los que te dejan elegir al empezar.
- **Regalos e intercambios:** Pokémon y huevos regalados, fósiles e intercambios con personajes. En un intercambio, el personaje pide la especie que corresponde a tu semilla (o una evolución suya).

La **semilla** va de 1 a 9999. El mismo número da siempre el mismo reparto, así que puedes compartirlo. Los legendarios no cambian ni salen al azar.

Si combinas los iniciales aleatorios con Monotipo, los iniciales son del tipo elegido.

## Monotipo

Solo usas Pokémon de un tipo (hay 18 para elegir). Vale el tipo que el Pokémon tiene ahora o el de su forma a nivel 100. Los demás van a la PC y no puedes sacarlos.

Si lo activas con la partida ya empezada, necesitas tener al menos un Pokémon de ese tipo en el equipo o en la PC.

## Modo Inverso

La tabla de tipos se da la vuelta: lo poco eficaz pasa a ser muy eficaz, para ti y para los rivales.

## Tope de nivel

Tu equipo deja de subir al llegar al tope, y cada medalla lo sube.

- **Sin medallas:** de 5 a 100 (por defecto, 15).
- **Por medalla:** de 1 a 20 (por defecto, 5).
- El tope nunca pasa de 100. Los Pokémon de regalo tampoco lo superan.

## Sin grindeo

Todo el equipo que no esté debilitado gana la experiencia entera. Si un Pokémon va por debajo del nivel del rival vencido, sube al menos un nivel. El tope de nivel se sigue respetando.

## Pokémon shiny

Cambia la frecuencia de los salvajes shiny. En Normal es de 1 entre 800, o 1 entre 400 con el amuleto. *(según el texto del menú; sin confirmar en el código)*

| Ajuste | Probabilidad |
| --- | --- |
| Normal | La del juego |
| Doble | El doble |
| x5 | Cinco veces más |
| x10 | Diez veces más |
| Siempre | Todos los salvajes son shiny |

## Clima

Es el tiempo que hace al aire libre, también en combate. Hay 9 opciones:

| Opción | Qué hace |
| --- | --- |
| Normal | El clima del juego. |
| Sin clima | Quita el clima. |
| Lluvia | Llueve. |
| Sol | Hace sol. |
| Nieve | Nieva. |
| Granizo | Cae granizo. |
| Arena | Tormenta de arena. |
| Niebla | Hay niebla. |
| Cambiante | Varía según la zona y el día; a veces no hay clima. |

Algunos climas y lugares especiales del juego conservan el suyo.

## Combates VGC

| Opción | Qué hace |
| --- | --- |
| No | Combates como en el juego original. |
| Dobles | Los combates contra entrenadores pasan a ser 2 contra 2. Hacen falta al menos 2 Pokémon por bando. |
| Completo | Dobles, todos a nivel 50, y eliges 4 de tus 6 (o todos los disponibles si tienes menos de 4). El rival lleva como máximo 4. Los que no eliges aparecen como "No elegido" y no ganan experiencia. |

Con Completo, antes del combate ves el equipo rival. Los dos primeros de tu lista salen a pelear. Algunos combates especiales y los combates en línea no se convierten.

## Dificultad de la aventura

**Normal** (el juego original), **Más difícil** o **Muy difícil**. En las dos últimas, desde el juego puedes activar o desactivar: niveles cercanos al tuyo, equipos completos, objetos e IVs perfectos, salida inteligente, Mega, Tera y Dinamax, ataques competitivos, esquivar y moverse, y apuntar y contraatacar.

## Registro del reto

Se abre desde la PC de tu cuarto o con **F3 > Ajustes de juego > Registro del reto**. *(sin confirmar)* Muestra:

- cuántos Pokémon tienes disponibles y cuántos bloqueados;
- las rutas ya usadas;
- las medallas y, si están activos, el tope de nivel y el Monotipo;
- el detalle de cada Pokémon bloqueado: dónde se capturó, dónde está y si cayó en combate o fue una captura que no valía.

## Presets

El menú del juego (**Presets recomendados**) tiene una lista de **14** (según `NetRgPresets` en el código; las reglas de cada uno no se han comprobado una a una):

| Preset del juego | Reglas |
| --- | --- |
| Aventura clásica | Ninguna. |
| Todo al azar | Modo aleatorio. |
| Con tope de nivel | Tope de nivel. |
| Nuzlocke clásico | Nuzlocke. |
| Randomlocke | Nuzlocke, aleatorio y tope. |
| Rivales duros | Rivales más difíciles. |
| Nuzlocke hardcore | Nuzlocke (sin familias repetidas, solo el primer encuentro), tope, rivales muy difíciles. |
| Randomlocke extremo | Nuzlocke, aleatorio, tope, rivales muy difíciles. |
| Monotipo sorpresa | Un tipo al azar. |
| Mundo al revés | Aleatorio y Modo Inverso. |
| Torneo VGC | VGC Completo, sin grindeo, rivales más difíciles. |
| Aventura exprés | Sin grindeo y shiny x10. |
| Nuzlocke moderno | Nuzlocke (sin familias repetidas, shiny libres) y tope. |
| Monolocke | Nuzlocke, tope y un tipo al azar. |

Después de elegir un preset puedes retocarlo antes de confirmar.

## Regalos

- La lista de regalos activos se descarga al abrir el launcher o la app con internet.
- Los entrega el repartidor del Centro Pokémon. **F3 > Salvajes y eventos > Regalos por código** solo dice cuántos te quedan.
- Cada uno se recibe una vez por partida. Se muestran hasta 8 a la vez.
- Pueden dar objetos o Pokémon. No entregan la Master Ball ni objetos clave, y un legendario solo si ya lo capturaste.
- Si tu equipo está lleno, el Pokémon va a la PC.

## Sin confirmar

- En qué pantallas del juego (por ejemplo, DexNav o Pokédex) se ve el reparto aleatorio de especies por zona y si se indica de día o de noche.
- Qué climas especiales y qué lugares conservan su clima aunque elijas otro.
- La lista exacta de combates especiales que no se convierten a VGC.
- Todo lo anterior sale de la lectura del código; no se ha probado en el juego para escribir esta guía.
