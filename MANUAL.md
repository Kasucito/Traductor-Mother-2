# Manual

## Uso
1. **Abrir…**: elige a la vez la ROM japonesa, el parche `.bps` o `.ips` y, si la tienes, la sesión `.json`. También puedes arrastrarlos a la ventana.
2. Edita y guarda con **Ctrl+S**. **Ctrl+Intro** guarda y pasa a la siguiente. **Alt+Arriba/Abajo** cambia de línea.
3. **Exportar .gba** para probar en el emulador; **Exportar .bps** o **Exportar .ips** para el parche final.

Es mejor compartir el `.bps`: avisa si alguien lo aplica a otra ROM. Un `.ips` se aplica a cualquiera sin decir nada, así que indica siempre que es para *Mother 1+2 (Japan)*.

Cada cambio se copia en `traductor_datos\autoguardado.json`, junto al programa. «Continuar donde lo dejé» lo recupera.

## Textos que no caben
Si una línea de diálogo, combate, ayuda o menú pasa del hueco original, al guardar se traslada a la zona libre de la ROM (unos 1 460 KB) y el hueco queda con un salto. Al acortarla vuelve a su sitio. Los nombres de objetos y enemigos, los comandos de combate y algunos rótulos sueltos no se pueden trasladar: ahí el límite sigue.
Que quepa en la ROM no significa que quepa en la ventana: mira también los píxeles.

## Ventana de estado
En «Menús y nombres» › «Ventana de estado». Pulsa una etiqueta en la imagen para editarla o arrástrala para moverla. Las que comparten borde derecho lo conservan al cambiar de largo. Los números los coloca el juego y no se pueden mover; si una etiqueta pisa su sitio, sale en rojo.

## Páginas y textos insertados
Hay una caja de edición por cada página de la vista previa. Si una línea incluye otra con `[LLAMA ...]`, sus páginas también tienen caja, en azul, y se guardan a la vez. Fíjate en cuántos guiones la usan: el cambio se verá en todos.

## Líneas repetidas
El juego guarda muchas frases varias veces. En la lista, `×9` significa que hay 9 iguales. «Guardar en las 9» las cambia todas a la vez; «Guardar línea», solo la abierta. «Agrupar las que son iguales» enseña una de cada.

## Acciones de combate
En «Combate» hay tres listas: acciones del grupo, de enemigos y de los dos bandos. Si varios pueden hacer la acción, «Ver con» cambia el nombre de la vista previa; no cambia el texto. Al abrir se ve el nombre más largo posible.

## Ventanas
La vista previa copia las del juego: 144 px y 3 renglones en los diálogos, 176 px y 2 renglones en combate. Si un texto sale en las dos, «Ventana» cambia de una a otra y el límite es el de la estrecha. Con más renglones de los que caben, el texto sube solo.

## Etiquetas
| Etiqueta | Significado |
|---|---|
| `[LF]` | Salto de línea |
| `[END]` | Espera el botón y sigue en otra línea |
| `[WAIT]` | Espera el botón sin saltar de línea |
| `[ESPERA]` | Espera el botón sin mostrar la flecha |
| `[END0]` | Fin del texto; si lo borras, se repone al guardar |
| `[PAUSA n]` | Pausa de n fotogramas |
| `[Ness]` `[Paula]` `[Jeff]` `[Poo]` `[KING]` `[COMIDA]` `[COSA]` | Nombres elegidos al empezar |
| `[ATACANTE]` `[OBJETIVO]` `[NÚMERO]` `[PSI]` | Datos del combate |
| `[ÍTEM]` `[ÍTEM n]` | Objeto del momento, u objeto número n |
| `[PERSONA]` `[PERSONA n]` | Personaje del momento, o personaje número n |
| `[LLAMA C6F555]` | Inserta el texto de esa dirección y vuelve |
| `[X n]` | Coloca el texto en la columna n (píxeles) |
| `[SONIDO n]` `[MÚSICA n]` | Efecto o música |
| `[VOZ n]` | Cambia el sonido de las letras al escribirse |
| `[D8 FF 01 00 05 00]` | Cualquier otra orden del juego; déjala igual |

Las direcciones se recalculan solas al guardar. El formato antiguo (`[1B][FF][14][00]`) también se acepta.
