# Traductor de MOTHER 2

Editor para traducir los textos de MOTHER 2 dentro de *Mother 1+2* (Game Boy Advance). Lee la ROM japonesa con un parche de traducción, enseña cada diálogo como se ve en el juego y exporta un parche nuevo, en `.bps` o `.ips`.

![Ventana del programa](docs/captura.png)

## Qué hace
- Saca más de 5 700 líneas: diálogos, combate, objetos, PSI, menús y nombres.
- Dibuja los cuadros con la fuente de la ROM, con el tamaño del diálogo o del combate, y avisa si un texto se sale.
- Traslada a una zona libre de la ROM los diálogos, mensajes y menús que no caben en su sitio, y recalcula las direcciones.
- Revisa el parche y repara direcciones y códigos descolocados.
- Enseña al lado el texto japonés equivalente, cuando lo encuentra.
- Cambia a la vez todas las líneas repetidas.
- Abre y exporta parches `.bps` e `.ips`, y exporta `.gba` para probar.

## Qué necesitas
- Windows 10 u 11 de 64 bits.
- Tu propia copia de la ROM *Mother 1+2 (Japan)*, sin modificar (CRC32 `0A44569C`).
- Un parche `.bps` o `.ips` basado en [Mother2GbaTranslation](https://github.com/jeffman/Mother2GbaTranslation). Con la ROM japonesa sola no funciona.

**Este repositorio no incluye la ROM ni ningún parche, y no se dan enlaces a ellos.**

## Descargar
En [Releases](../../releases), baja el `.zip`, descomprímelo en una carpeta y abre `mother12-traductor-bps.exe`. Windows puede avisar de que no conoce el programa, porque no lleva firma digital.

Cómo se usa: [MANUAL.md](MANUAL.md).

## Compilar
Instala [Rust](https://rustup.rs/) con las opciones por defecto y haz doble clic en `compilar.bat`. El programa queda en esa misma carpeta: `mother12-traductor-bps.exe`.

También vale `cargo build --release`; entonces queda en `target\release`.

### Pruebas
Sin ROM solo se comprueba el código. Para probar también la lectura y la escritura, en PowerShell:

```
$env:M12_JP="ruta\Mother 1+2 (Japan).gba"; $env:M12_BPS="ruta\parche.bps"; cargo test
```

### Archivos
| Archivo | Contenido |
|---|---|
| `src/rom.rs` | Lectura por punteros, división en líneas y revisión de direcciones |
| `src/text.rs` | Letras, códigos y etiquetas |
| `src/tablas.rs` | Longitud de los códigos y posición de los punteros |
| `src/vista.rs` | Vista previa con la fuente de la ROM |
| `src/estado.rs` | Ventana de estado |
| `src/proyecto.rs` | ROM, ediciones, sesión y exportación |
| `src/bps.rs`, `src/ips.rs` | Parches BPS e IPS |
| `src/main.rs`, `src/ui_theme.rs`, `src/sprites.rs`, `src/arranque.rs` | Interfaz |

## Límites conocidos
- No lee los créditos, los carteles de la introducción ni el texto del Salón Lumine, que usan otro formato.
- Los nombres de objetos y enemigos no se pueden trasladar: tienen que caber en su hueco.
- Solo trata MOTHER 2; los textos de MOTHER 1 no se tocan.

## Créditos y licencia
- Los datos del motor de texto vienen de [jeffman/Mother2GbaTranslation](https://github.com/jeffman/Mother2GbaTranslation) (MIT, ver `LICENCIA_tablas.txt`).
- El código es libre con licencia [MIT](LICENSE). Las bibliotecas que usa están en `LICENCIAS_TERCEROS.txt`.

Proyecto hecho por aficionados, sin relación con Nintendo, HAL Laboratory ni APE. MOTHER y EarthBound son marcas de sus dueños.
