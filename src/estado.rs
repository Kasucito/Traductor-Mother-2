//! Ventana de estado (la de «Nivel», «Ataque»…), dibujada píxel a píxel como en el juego.
//!
//! Las etiquetas están todas en un solo texto con `[X n]` y `[LF]`. Los números los pone el
//! juego en sitios fijos, borrando antes una franja: una etiqueta que la pise queda cortada.
//! Posiciones tomadas de `status.c` del parche inglés y comprobadas con una captura de mGBA.

use crate::text::{char_to_byte, encode, CharMap};
use crate::vista::{glyph_rows, glyph_width};

pub const W: usize = 240;
pub const H: usize = 114;
const ROW_H: i32 = 12;
const TOP: i32 = 9;
/// La ventana empieza en la segunda columna de 8 píxeles.
const LEFT: i32 = 8;
/// Último píxel útil antes del marco.
const RIGHT: i32 = 232;
const TINY: usize = 0xB8C534;

/// Números de los textos en la tabla de menús del juego.
pub const LABELS: usize = 17;
pub const HINT: usize = 19;
/// Dolencias, de «Inconsciente» a «Nostalgia».
pub const AILMENTS: std::ops::RangeInclusive<usize> = 128..=137;

pub fn is_status(k: usize) -> bool {
    k == LABELS || k == HINT || AILMENTS.contains(&k)
}

/// Una etiqueta: `[X n]texto`, en la fila `row`.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub row: usize,
    pub x: Option<i32>,
    pub text: String,
}

/// Separa el texto en etiquetas. `None` si lleva algo que esta ventana no sabe representar.
pub fn parse(s: &str) -> Option<Vec<Seg>> {
    let s = s.replace(['\n', '\r'], "");
    let s = s.strip_suffix("[END0]").unwrap_or(&s);
    let mut v = Vec::new();
    for (row, line) in s.split("[LF]").enumerate() {
        let mut parts = line.split("[X ");
        let first = parts.next().unwrap_or_default();
        if !first.is_empty() {
            v.push(Seg { row, x: None, text: first.into() });
        }
        for p in parts {
            let (n, text) = p.split_once(']')?;
            v.push(Seg { row, x: Some(n.trim().parse::<u8>().ok()? as i32), text: text.into() });
        }
    }
    v.iter().all(|s| !s.text.contains(['[', ']'])).then_some(v)
}

pub fn build(v: &[Seg]) -> String {
    let mut out = String::new();
    let mut row = 0;
    for s in v {
        while row < s.row {
            out.push_str("[LF]\n");
            row += 1;
        }
        if let Some(x) = s.x {
            out.push_str(&format!("[X {}]", x.clamp(0, 255)));
        }
        out.push_str(&s.text);
    }
    out + "[END0]"
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// Etiqueta n del texto principal.
    Label(usize),
    Hint,
    Ailment,
    Number,
}

pub struct Item {
    pub part: Part,
    pub bytes: Vec<u8>,
    pub x: i32,
    pub row: usize,
    pub width: i32,
    /// Por qué queda mal, si queda mal.
    pub bad: Option<&'static str>,
}

/// Números: (fila, borde derecho, primera columna que se borra, columnas, normal, máximo).
const NUMBERS: &[(usize, i32, i32, i32, &str, &str)] = &[
    (0, 0x38, 0x05, 3, "1", "99"),
    (3, 0x93, 0x10, 3, "30", "999"),
    (3, 0x78, 0x0C, 3, "30", "999"),
    (4, 0x93, 0x10, 3, "10", "999"),
    (4, 0x78, 0x0C, 3, "10", "999"),
    (5, 0x93, 0x0C, 7, "0", "9999999"),
    (6, 0x3D, 0x02, 6, "4", "999999"),
    (0, 0xE1, 0x19, 4, "2", "255"),
    (1, 0xE1, 0x19, 4, "2", "255"),
    (2, 0xE1, 0x19, 4, "2", "255"),
    (3, 0xE1, 0x19, 4, "2", "255"),
    (4, 0xE1, 0x19, 4, "2", "255"),
    (5, 0xE1, 0x19, 4, "2", "255"),
    (6, 0xE1, 0x19, 4, "2", "255"),
];

pub fn text_width(rom: &[u8], b: &[u8]) -> i32 {
    b.iter().map(|&c| glyph_width(rom, 0, c)).sum()
}

/// Hasta el último píxel dibujado, sin el hueco que deja la última letra.
fn ink_width(rom: &[u8], b: &[u8]) -> i32 {
    let mut x = 0;
    let mut end = 0;
    for &c in b {
        let bits = glyph_rows(rom, 0, c).into_iter().fold(0, |a, r| a | r);
        if bits != 0 {
            end = x + 16 - bits.leading_zeros() as i32;
        }
        x += glyph_width(rom, 0, c);
    }
    end
}

/// Coloca todo lo que se ve en la ventana.
pub fn scene(rom: &[u8], labels: &[Seg], hint: &str, ailment: Option<&str>, big: bool, cm: &CharMap) -> Vec<Item> {
    let enc = |s: &str| encode(&s.replace("[END0]", "").replace('\n', ""), 0, cm).bytes;
    let mut v: Vec<Item> = Vec::new();
    let mut end = (usize::MAX, 0); // Fila y columna donde acabó la etiqueta anterior.
    for (i, s) in labels.iter().enumerate() {
        let bytes = enc(&s.text);
        let x = s.x.map_or(if end.0 == s.row { end.1 } else { LEFT }, |x| LEFT + x);
        end = (s.row, x + text_width(rom, &bytes));
        v.push(Item { part: Part::Label(i), width: ink_width(rom, &bytes), bytes, x, row: s.row, bad: None });
    }
    let b = enc(hint);
    v.push(Item { part: Part::Hint, width: ink_width(rom, &b), bytes: b, x: 0x2C, row: 7, bad: None });
    if let Some(a) = ailment {
        let b = enc(a);
        v.push(Item { part: Part::Ailment, width: ink_width(rom, &b), bytes: b, x: 16, row: 1, bad: None });
    }
    for i in 0..v.len() {
        let (a, z, row) = (v[i].x, v[i].x + v[i].width, v[i].row);
        if v[i].width == 0 {
            continue;
        }
        let label = matches!(v[i].part, Part::Label(_));
        let hits = |p: i32, q: i32| a < q && z > p;
        let bad = if z > RIGHT || row > 7 {
            Some("se sale de la ventana")
        } else if label && NUMBERS.iter().any(|n| n.0 == row && hits(n.2 * 8, (n.2 + n.3) * 8)) {
            Some("pisa el sitio de un número: el juego borrará esa parte")
        } else if label && row == 7 {
            Some("pisa el aviso de abajo")
        } else if v.iter().enumerate().any(|(j, o)| j != i && o.row == row && o.width > 0 && hits(o.x, o.x + o.width)) {
            Some("se monta con otra etiqueta")
        } else {
            None
        };
        v[i].bad = bad;
    }
    for &(row, right, _, _, one, max) in NUMBERS {
        let s = if big { max } else { one };
        v.push(Item {
            part: Part::Number,
            bytes: s.chars().filter_map(char_to_byte).collect(),
            x: right - 6 * s.len() as i32,
            row,
            width: 6 * s.len() as i32,
            bad: None,
        });
    }
    v
}

pub const EMPTY: u8 = 0;
pub const TEXT: u8 = 1;
pub const BAD: u8 = 2;
pub const SELECTED: u8 = 3;
pub const GREY: u8 = 4;
pub const WHITE: u8 = 5;

/// Imagen de 240 × 114, un byte por píxel.
pub fn render(rom: &[u8], items: &[Item], selected: Option<Part>) -> Vec<u8> {
    let mut im = vec![EMPTY; W * H];
    let mut dot = |x: i32, y: i32, c: u8| {
        if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
            im[y as usize * W + x as usize] = c;
        }
    };
    // Marco, con el hueco del nombre.
    for (n, c) in [(0, GREY), (1, WHITE), (2, GREY)] {
        for x in 3..=236 {
            if !(14..42).contains(&x) {
                dot(x, 2 + n, c);
            }
            dot(x, 111 - n, c);
        }
        for y in 4..=109 {
            dot(1 + n, y, c);
            dot(238 - n, y, c);
        }
    }
    for (x, y, c) in [(3, 3, EMPTY), (2, 4, GREY), (3, 4, WHITE)] {
        for (x, y) in [(x, y), (239 - x, y), (x, 113 - y), (239 - x, 113 - y)] {
            dot(x, y, c);
        }
    }
    // «Ness», en la fuente pequeña.
    let mut x = 16;
    for b in "Ness".chars().filter_map(char_to_byte) {
        let o = TINY + (b - 0x50) as usize * 8;
        for (y, r) in rom.get(o..o + 8).unwrap_or_default().iter().enumerate() {
            (0..8).filter(|k| r >> k & 1 == 1).for_each(|k| dot(x + k, 1 + y as i32, TEXT));
        }
        x += 6;
    }
    for it in items {
        let c = if it.bad.is_some() { BAD } else if selected == Some(it.part) { SELECTED } else { TEXT };
        let mut x = it.x;
        for &b in &it.bytes {
            for (y, r) in glyph_rows(rom, 0, b).into_iter().enumerate() {
                (0..16).filter(|k| r >> k & 1 == 1).for_each(|k| dot(x + k, TOP + it.row as i32 * ROW_H + y as i32, c));
            }
            x += glyph_width(rom, 0, b);
        }
    }
    im
}

/// Recuadro de un elemento, para señalarlo con el ratón.
pub fn bounds(it: &Item) -> (i32, i32, i32, i32) {
    (it.x - 1, TOP + it.row as i32 * ROW_H, it.width + 2, ROW_H)
}

/// ¿Está alineada por la derecha con otra? Entonces, al cambiar el texto, se mueve el inicio.
pub fn right_aligned(rom: &[u8], v: &[Seg], i: usize, cm: &CharMap) -> bool {
    let edge = |s: &Seg| s.x.map(|x| x + ink_width(rom, &encode(&s.text, 0, cm).bytes));
    let e = edge(&v[i]);
    e.is_some() && v[i].text.trim().chars().count() > 1 && v.iter().enumerate().any(|(j, s)| j != i && edge(s) == e)
}

/// Cambia el texto de una etiqueta. Las que comparten borde derecho con otra lo conservan.
pub fn set_text(rom: &[u8], v: &mut [Seg], i: usize, mut t: String, cm: &CharMap) {
    t.retain(|c| c != '[' && c != ']');
    let w = |s: &str| ink_width(rom, &encode(s, 0, cm).bytes);
    if let (true, Some(x)) = (right_aligned(rom, v, i, cm), v[i].x) {
        v[i].x = Some((x + w(&v[i].text) - w(&t)).clamp(0, 255));
    }
    v[i].text = t;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let s = "[X 10]Nivel:[X 159]Ataque:[LF]\n[X 155]Defensa:[LF]\n[LF]\n[X 21]Puntos de Vida:[X 113]/[END0]";
        let v = parse(s).unwrap();
        assert_eq!(v.len(), 5);
        assert_eq!((v[4].row, v[4].x), (3, Some(113)));
        assert_eq!(build(&v), s);
        assert!(parse("[Ness][END0]").is_none());
    }
}
