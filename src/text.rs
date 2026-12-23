//! Motor de texto de MOTHER 2 (GBA): letras, códigos de control y etiquetas del editor.
//!
//! Un texto es una secuencia de letras (1 byte) y códigos `[XX FF argumentos]`. La longitud de
//! cada código sale de `tablas::CODE_LEN`; leerlo así evita confundir un argumento con una letra.

use crate::tablas::{CODE_LEN, CODE_REF, LETRAS_JP};
use std::collections::BTreeMap;

pub type CharMap = BTreeMap<u8, char>;

/// Botones de inserción rápida: letras y etiquetas.
pub const QUICK_CHARS: &[&str] = &[
    "á", "é", "í", "ó", "ú", "ü", "ñ", "Á", "É", "Í", "Ó", "Ú", "Ü", "Ñ", "¿", "¡", "«", "»", "º", "♪",
];
pub const QUICK_TAGS: &[(&str, &str)] = &[
    ("[LF]", "Salto de línea"),
    ("[END]", "Espera el botón y sigue en otra línea"),
    ("[WAIT]", "Espera el botón sin saltar de línea"),
    ("[PAUSA 15]", "Pausa de 15 fotogramas (60 = 1 segundo)"),
    ("[Ness]", "Nombre elegido para Ness"),
    ("[Paula]", "Nombre elegido para Paula"),
    ("[Jeff]", "Nombre elegido para Jeff"),
    ("[Poo]", "Nombre elegido para Poo"),
];

/// Letras de la fuente del parche (comprobadas dibujando la fuente de la ROM en 0xB86CB4).
const LETRAS: &[(u8, char)] = &[
    (0x50, ' '), (0x51, '!'), (0x52, '"'), (0x53, '·'), (0x54, '$'), (0x55, '%'), (0x57, '\''),
    (0x58, '('), (0x59, ')'), (0x5A, '×'), (0x5B, '+'), (0x5C, ','), (0x5D, '-'), (0x5E, '.'),
    (0x5F, '/'), (0x6A, ':'), (0x6B, ';'), (0x6C, '«'), (0x6D, '='), (0x6E, '»'), (0x6F, '?'),
    (0x70, '*'), (0x8B, 'α'), (0x8C, 'β'), (0x8D, 'γ'), (0x8E, 'Σ'), (0x8F, 'Ω'), (0xAC, '♪'),
    (0xAE, '~'), (0xBE, 'Á'), (0xBF, 'É'), (0xC0, 'Í'), (0xC1, 'Ó'), (0xC2, 'Ú'), (0xC3, 'Ü'),
    (0xC4, 'º'), (0xC5, 'Ñ'), (0xC6, '¿'), (0xC7, '¡'), (0xC8, 'á'), (0xC9, 'é'), (0xCA, 'í'),
    (0xCB, 'ó'), (0xCC, 'ú'), (0xCD, 'ü'), (0xCE, 'ñ'),
];

pub fn byte_to_char(b: u8) -> Option<char> {
    match b {
        0x60..=0x69 => Some((b - 0x60 + b'0') as char),
        0x71..=0x8A => Some((b - 0x71 + b'A') as char),
        0x91..=0xAA => Some((b - 0x91 + b'a') as char),
        _ => LETRAS.iter().find(|(k, _)| *k == b).map(|(_, c)| *c),
    }
}

pub fn char_to_byte(ch: char) -> Option<u8> {
    match ch {
        '0'..='9' => Some(ch as u8 - b'0' + 0x60),
        'A'..='Z' => Some(ch as u8 - b'A' + 0x71),
        'a'..='z' => Some(ch as u8 - b'a' + 0x91),
        '“' => Some(0x6C),
        '”' => Some(0x6E),
        '’' | '‘' => Some(0x57),
        '⁎' => Some(0x5A),
        '\u{A0}' => Some(0x50),
        _ => LETRAS.iter().find(|(_, c)| *c == ch).map(|(k, _)| *k),
    }
}

// ---------------------------------------------------------------- Lectura de códigos

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Letra de 1 byte.
    Char,
    /// Código `[XX FF ...]` conocido.
    Code(u8),
    /// Byte 0xFF suelto o código que el juego no tiene: el texto está dañado ahí.
    Bad,
}

#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub len: usize,
    pub kind: Kind,
}

/// Lee la letra o el código que empieza en `i`.
pub fn token(d: &[u8], i: usize) -> Tok {
    let b = d[i];
    if b == 0xFF && d.get(i + 1) != Some(&0xFF) {
        return Tok { len: 1, kind: Kind::Bad }; // [FF FF] sí es un código del juego.
    }
    if d.get(i + 1) != Some(&0xFF) {
        return Tok { len: 1, kind: Kind::Char };
    }
    let len = match CODE_LEN[b as usize] {
        // Letra seguida de un FF que no forma código: la letra es buena, el FF sobra.
        0 => return Tok { len: 1, kind: if b >= 0x50 { Kind::Char } else { Kind::Bad } },
        255 => 3 + 4 * *d.get(i + 2).unwrap_or(&0) as usize,
        n => n as usize + (b == 0x5E && d.get(i + 2) == Some(&0x02)) as usize,
    };
    if i + len > d.len() {
        return Tok { len: 1, kind: Kind::Bad };
    }
    Tok { len, kind: Kind::Code(b) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ref {
    /// Posición de los 4 bytes de la dirección.
    pub loc: usize,
    pub dest: usize,
    pub abs: bool,
}

pub fn code_ref(code: u8) -> Option<(usize, bool)> {
    CODE_REF.iter().find(|r| r.0 == code).map(|r| (r.1 as usize, r.2))
}

/// Direcciones que lleva el código de `i`. `base` es la posición en la ROM de `d[0]`.
pub fn token_refs(d: &[u8], i: usize, t: Tok, base: usize) -> Vec<Ref> {
    let Kind::Code(c) = t.kind else { return Vec::new() };
    let Some((first, abs)) = code_ref(c) else { return Vec::new() };
    let mut out = Vec::new();
    let mut p = i + first;
    while p + 4 <= i + t.len {
        let raw = u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]);
        let dest = if abs {
            (raw & 0x01FF_FFFF) as usize
        } else {
            (base + p).wrapping_add(raw as i32 as isize as usize)
        };
        out.push(Ref { loc: base + p, dest, abs });
        p += 4;
    }
    out
}

pub fn write_ref(d: &mut [u8], base: usize, r: Ref, dest: usize) {
    let v = if r.abs {
        dest as u32 | 0x0800_0000
    } else {
        (dest as i64 - r.loc as i64) as i32 as u32
    };
    d[r.loc - base..r.loc - base + 4].copy_from_slice(&v.to_le_bytes());
}

// ---------------------------------------------------------------- Etiquetas

/// Códigos sin argumentos con nombre propio.
const NOMBRES: &[(u8, &str)] = &[
    (0x00, "END0"), (0x01, "LF"), (0x02, "END"), (0x22, "WAIT"), (0x1D, "ESPERA"),
    (0x0C, "LÍDER"), (0x0D, "Ness"), (0x0E, "Paula"), (0x0F, "Jeff"), (0x10, "Poo"),
    (0x11, "COMIDA"), (0x12, "COSA"), (0x15, "KING"), (0x2D, "PSI"), (0x2E, "JUGADOR"),
    (0x63, "DINERO"), (0x9F, "ATACANTE"), (0xAC, "NÚMERO"), (0xAD, "OBJETIVO"),
    (0x7B, "SATURN"), (0x7C, "NORMAL"),
];
/// Códigos con un número de 16 bits.
const NUM16: &[(u8, &str)] = &[(0x1B, "PAUSA"), (0xD4, "SONIDO"), (0x61, "VOZ"), (0xC4, "MÚSICA")];
/// Códigos con un número de 8 bits.
const NUM8: &[(u8, &str)] = &[(0x5F, "X"), (0x60, "+X")];

pub fn decode(d: &[u8], base: usize, cm: &CharMap) -> String {
    let mut s = String::with_capacity(d.len() + 16);
    let mut i = 0;
    while i < d.len() {
        let t = token(d, i);
        match t.kind {
            Kind::Char | Kind::Bad => match cm.get(&d[i]).copied().or_else(|| byte_to_char(d[i])) {
                Some(c) if t.kind == Kind::Char => s.push(c),
                _ => s.push_str(&format!("[{:02X}]", d[i])),
            },
            Kind::Code(c) => {
                // [90 FF id][1A FF 02 00]: nombre de un objeto; ...[1A FF 01 00]: de un personaje.
                if c == 0x90 && d.get(i + 3..i + 7).is_some_and(|x| x[0] == 0x1A && x[1] == 0xFF && matches!(x[2], 1 | 2) && x[3] == 0) {
                    let n = if d[i + 5] == 2 { "ÍTEM" } else { "PERSONA" };
                    // El juego guarda el número más uno; 0 es «el que toque en ese momento».
                    match d[i + 2] {
                        0 => s.push_str(&format!("[{n}]")),
                        k => s.push_str(&format!("[{n} {}]", k - 1)),
                    }
                    i += 7;
                    continue;
                }
                s.push_str(&code_tag(d, i, t, base, c));
            }
        }
        i += t.len;
    }
    s
}

fn code_tag(d: &[u8], i: usize, t: Tok, base: usize, c: u8) -> String {
    if let Some((_, n)) = NOMBRES.iter().find(|x| x.0 == c) {
        return format!("[{n}]");
    }
    if let Some((_, n)) = NUM16.iter().find(|x| x.0 == c) {
        return format!("[{} {}]", n, u16::from_le_bytes([d[i + 2], d[i + 3]]));
    }
    if let Some((_, n)) = NUM8.iter().find(|x| x.0 == c) {
        return format!("[{} {}]", n, d[i + 2]);
    }
    let refs = token_refs(d, i, t, base);
    if let (0x80 | 0x86, Some(r)) = (c, refs.first()) {
        return format!("[{} {:06X}]", if c == 0x86 { "LLAMA" } else { "SALTO" }, r.dest);
    }
    let mut s = format!("[{c:02X} FF");
    let mut p = i + 2;
    while p < i + t.len {
        if let Some(r) = refs.iter().find(|r| r.loc == base + p) {
            s.push_str(&format!(" @{:06X}", r.dest));
            p += 4;
        } else {
            s.push_str(&format!(" {:02X}", d[p]));
            p += 1;
        }
    }
    s.push(']');
    s
}

pub struct Encoded {
    pub bytes: Vec<u8>,
    /// Letras o etiquetas que no existen, tal como se escribieron.
    pub unknown: Vec<String>,
}

fn sin_tildes(s: &str) -> String {
    s.to_uppercase()
        .chars()
        .map(|c| match c { 'Á' => 'A', 'É' => 'E', 'Í' => 'I', 'Ó' => 'O', 'Ú' => 'U', c => c })
        .collect()
}

/// Convierte el texto del editor en bytes. `base` es la posición donde quedará escrito:
/// las direcciones relativas se calculan aquí, así que nunca se descolocan al cambiar el texto.
pub fn encode(text: &str, base: usize, cm: &CharMap) -> Encoded {
    let mut e = Encoded { bytes: Vec::with_capacity(text.len()), unknown: Vec::new() };
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch == '[' {
            if let Some(end) = rest.find(']') {
                let tag = &rest[1..end];
                if !encode_tag(tag, base, &mut e.bytes) {
                    e.unknown.push(format!("[{tag}]"));
                }
                rest = &rest[end + 1..];
                continue;
            }
        }
        rest = &rest[ch.len_utf8()..];
        if ch == '\n' || ch == '\r' {
            continue; // Solo ordenan la vista del editor.
        }
        match cm.iter().find(|(_, c)| **c == ch).map(|(b, _)| *b).or_else(|| char_to_byte(ch)) {
            Some(b) => e.bytes.push(b),
            None => e.unknown.push(ch.to_string()),
        }
    }
    e
}

fn encode_tag(tag: &str, base: usize, out: &mut Vec<u8>) -> bool {
    let t = sin_tildes(tag.trim());
    if let Some((c, _)) = NOMBRES.iter().find(|x| sin_tildes(x.1) == t) {
        out.extend([*c, 0xFF]);
        return true;
    }
    if t == "ITEM" || t == "PERSONA" {
        out.extend([0x90, 0xFF, 0, 0x1A, 0xFF, if t == "ITEM" { 2 } else { 1 }, 0]);
        return true;
    }
    let mut w = t.split_whitespace();
    let (Some(a), b) = (w.next(), w.next()) else { return false };
    if let (Some(b), None) = (b, w.next()) {
        if let Some((c, _)) = NUM16.iter().find(|x| sin_tildes(x.1) == a) {
            let Ok(n) = b.parse::<u16>() else { return false };
            out.extend([*c, 0xFF]);
            out.extend(n.to_le_bytes());
            return true;
        }
        if let Some((c, _)) = NUM8.iter().find(|x| x.1 == a) {
            let Ok(n) = b.parse::<u8>() else { return false };
            out.extend([*c, 0xFF, n]);
            return true;
        }
        if a == "ITEM" || a == "PERSONA" {
            let Some(n) = b.parse::<u8>().ok().and_then(|n| n.checked_add(1)) else { return false };
            out.extend([0x90, 0xFF, n, 0x1A, 0xFF, if a == "ITEM" { 2 } else { 1 }, 0]);
            return true;
        }
        if a == "LLAMA" || a == "SALTO" {
            let Some(dest) = parse_offset(b) else { return false };
            out.extend([if a == "LLAMA" { 0x86 } else { 0x80 }, 0xFF]);
            let rel = (dest as i64 - (base + out.len()) as i64) as i32;
            out.extend(rel.to_le_bytes());
            return true;
        }
    }
    // Bytes en hexadecimal: [5A] o [86 FF @C6F554] o [D8 FF 01 00 05 00].
    let mut tmp = Vec::new();
    let code = t.split_whitespace().next().and_then(|x| u8::from_str_radix(x, 16).ok());
    for part in t.split_whitespace() {
        if let Some(addr) = part.strip_prefix('@') {
            let (Some(dest), Some((_, abs))) = (parse_offset(addr), code.and_then(code_ref)) else {
                return false;
            };
            let v = if abs {
                dest as u32 | 0x0800_0000
            } else {
                (dest as i64 - (base + out.len() + tmp.len()) as i64) as i32 as u32
            };
            tmp.extend(v.to_le_bytes());
        } else {
            match u8::from_str_radix(part, 16) {
                Ok(v) if part.len() == 2 => tmp.push(v),
                _ => return false,
            }
        }
    }
    out.extend(tmp);
    true
}

/// Acepta 0C670B2, 0x0C670B2 y direcciones de la GBA (0x08C670B2).
pub fn parse_offset(s: &str) -> Option<usize> {
    let s = s.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    let v = usize::from_str_radix(s, 16).ok()?;
    Some(if (0x0800_0000..0x0A00_0000).contains(&v) { v & 0x01FF_FFFF } else { v })
}

/// Revisa que los bytes formen letras y códigos completos. Devuelve el primer fallo.
pub fn check_bytes(b: &[u8]) -> Result<(), String> {
    let mut i = 0;
    while i < b.len() {
        let t = token(b, i);
        if t.kind == Kind::Bad {
            return Err(match b[i] {
                0xFF => "hay un [FF] suelto; un código de control ha quedado incompleto".into(),
                x => format!("el código [{x:02X} FF] no existe o le faltan bytes"),
            });
        }
        i += t.len;
    }
    Ok(())
}

/// Texto sin etiquetas para listas y búsquedas: una sola línea.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(ch) = rest.chars().next() {
        if ch == '[' {
            if let Some(end) = rest.find(']') {
                let tag = &rest[1..end];
                match tag {
                    "LF" | "END" | "WAIT" => out.push(' '),
                    "Ness" | "Paula" | "Jeff" | "Poo" => out.push_str(tag),
                    _ if tag.starts_with("X ") => out.push(' '),
                    _ if tag.starts_with("ÍTEM") => out.push_str("(objeto)"),
                    _ if tag.starts_with("PERSONA") => out.push_str("(nombre)"),
                    "ATACANTE" | "OBJETIVO" | "LÍDER" | "KING" | "COMIDA" | "COSA" | "PSI" | "NÚMERO"
                    | "DINERO" | "JUGADOR" => {
                        out.push('(');
                        out.push_str(&tag.to_lowercase());
                        out.push(')');
                    }
                    _ => {}
                }
                rest = &rest[end + 1..];
                continue;
            }
        }
        if ch != '*' {
            out.push(ch);
        }
        rest = &rest[ch.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Guion japonés de un texto, desde `off` hasta su fin.
pub fn decode_japanese(rom: &[u8], off: usize) -> String {
    let mut s = String::new();
    let mut i = off;
    while i < rom.len() && i < off + 1500 {
        let t = token(rom, i);
        match t.kind {
            Kind::Char => {
                // ◆ abre cada frase, como la viñeta del parche.
                if rom[i] == 0xFD && !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s.push_str(LETRAS_JP[rom[i] as usize]);
            }
            Kind::Bad => {}
            Kind::Code(c) => match c {
                0x00 | 0x80 => break,
                0x01 | 0x02 => s.push('\n'),
                0x0D..=0x10 | 0x0C | 0x11 | 0x12 | 0x15 | 0x2D | 0x9F | 0xAC | 0xAD => {
                    s.push_str(&code_tag(rom, i, t, 0, c))
                }
                _ => {}
            },
        }
        i += t.len;
    }
    s.trim().to_string()
}

// ---------------------------------------------------------------- Pantalla de nombres (ASCII)

const ASCII_ES: &[(u8, char)] = &[
    (0x8E, 'Á'), (0x8F, 'É'), (0x90, 'Í'), (0x91, 'Ó'), (0x92, 'Ú'), (0x93, 'Ü'), (0x95, 'Ñ'),
    (0x96, '¿'), (0x97, '¡'), (0x98, 'á'), (0x99, 'é'), (0x9A, 'í'), (0x9B, 'ó'), (0x9C, 'ú'),
    (0x9D, 'ü'), (0x9E, 'ñ'),
];

/// La pantalla de nombres usa la misma fuente con 0x30 menos en cada letra.
pub fn decode_ascii(b: &[u8]) -> String {
    b.iter()
        .take_while(|&&x| x != 0)
        .map(|&x| match ASCII_ES.iter().find(|e| e.0 == x) {
            Some(e) => e.1.to_string(),
            None if (0x20..0x7F).contains(&x) => (x as char).to_string(),
            None => format!("[{x:02X}]"),
        })
        .collect()
}

pub fn encode_ascii(text: &str) -> Encoded {
    let mut e = Encoded { bytes: Vec::new(), unknown: Vec::new() };
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch == '[' && rest.get(3..4) == Some("]") {
            if let Ok(v) = u8::from_str_radix(&rest[1..3], 16) {
                e.bytes.push(v);
                rest = &rest[4..];
                continue;
            }
        }
        rest = &rest[ch.len_utf8()..];
        match ASCII_ES.iter().find(|x| x.1 == ch) {
            Some(x) => e.bytes.push(x.0),
            None if (' '..='~').contains(&ch) => e.bytes.push(ch as u8),
            None if ch == '\n' || ch == '\r' => {}
            None => e.unknown.push(ch.to_string()),
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let cm = CharMap::new();
        for t in [
            "*¡Adiós![LF]  ¿Ñoño? Ü ü Ó[END]*[Ness], coge [ÍTEM 0], [ÍTEM] y [PERSONA 2].[ESPERA][END0]",
            "[LLAMA C6F555]hola[SALTO C10000]",
            "[81 FF @C6F555][PAUSA 20][X 40][SONIDO 27][D8 FF 01 00 05 00]",
            "[1C FF 28 00 @C74B75]x[A2 FF @C632D1]",
        ] {
            let b = encode(t, 0xC20000, &cm);
            assert!(b.unknown.is_empty(), "{t}: {:?}", b.unknown);
            assert!(check_bytes(&b.bytes).is_ok());
            assert_eq!(decode(&b.bytes, 0xC20000, &cm), t);
        }
    }

    #[test]
    fn etiquetas_antiguas() {
        // Formato de las versiones anteriores: un byte por etiqueta.
        let cm = CharMap::new();
        let b = encode("*[0D][FF][1B][FF][14][00]V[FF][01][02][03][04]", 0, &cm);
        assert_eq!(b.bytes, [0x70, 0x0D, 0xFF, 0x1B, 0xFF, 0x14, 0, 0x86, 0xFF, 1, 2, 3, 4]);
        assert!(!encode("[HOLA]", 0, &cm).unknown.is_empty());
        assert!(!encode("€", 0, &cm).unknown.is_empty());
    }

    #[test]
    fn detecta_codigo_roto() {
        assert!(check_bytes(&[0x70, 0xFF, 0x71]).is_err());
        assert!(check_bytes(&[0x1B, 0xFF, 0x01]).is_err());
        assert!(check_bytes(&[0x50, 0xFF]).is_err());
    }
}
