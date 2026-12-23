//! ROM, parche y ediciones cargadas: todo lo que no es interfaz.

use crate::{bps, ips};
use crate::estado::{self, Part};
use crate::rom::{self, EntryMode, Problem, Scan, TextEntry};
use crate::text::{self, CharMap, Encoded};
use crate::vista::{self, Drafts, Layout, Samples, Src};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedEdit {
    pub offset: usize,
    pub max_len: usize,
    pub mode: String,
    pub bytes: Vec<u8>,
}

/// Sesión en JSON. Los campos nuevos son opcionales: abre también las sesiones antiguas.
#[derive(Serialize, Deserialize, Default)]
pub struct Session {
    pub edits: Vec<SavedEdit>,
    #[serde(default)]
    pub custom_map: Vec<(u8, char)>,
    #[serde(default)]
    pub group_sprite_ids: Vec<(String, (usize, usize))>,
    #[serde(default)]
    pub group_names: Vec<(String, String)>,
    /// CRC32 de la ROM con el parche base sobre la que se hicieron las ediciones.
    #[serde(default)]
    pub base_crc: Option<u32>,
}

/// Datos de cada línea para la lista y la búsqueda.
pub struct Row {
    pub plain: String,
    pub low: String,
    pub overflow: usize,
    /// Texto con etiquetas, para encontrar líneas idénticas.
    pub raw: String,
    /// Cuántas líneas tienen exactamente este texto.
    pub same: usize,
}

#[derive(Default)]
pub struct Project {
    pub orig: Option<Vec<u8>>,
    pub base: Option<Vec<u8>>,
    pub work: Option<Vec<u8>>,
    pub base_crc: Option<u32>,
    pub scan: Scan,
    pub rows: Vec<Row>,
    pub problems: Vec<Problem>,
    pub edits: BTreeMap<usize, SavedEdit>,
    pub custom_map: CharMap,
    /// Cambia cada vez que cambian los datos; sirve para saber si una caché es vieja.
    pub version: u64,
    item_names: HashMap<usize, usize>,
    enemy_names: HashMap<usize, usize>,
    /// Principio de la zona libre de la ROM.
    free: usize,
    /// Bytes de la zona libre en uso y cuántas líneas hay en ella.
    pub free_used: usize,
    pub free_lines: usize,
}

/// La parte de la ventana de estado que pertenece a esta línea (o `Number` si no es suya).
fn status_part(e: &TextEntry, p: Part) -> Part {
    let own = match p {
        Part::Label(_) => e.status == Some(estado::LABELS),
        Part::Hint => e.status == Some(estado::HINT),
        Part::Ailment => e.status.is_some_and(|k| estado::AILMENTS.contains(&k)),
        Part::Number => false,
    };
    if own { p } else { Part::Number }
}

/// Modo con el que se guardan en la sesión los textos trasladados a la zona libre.
const MOVED: &str = "moved";

fn check(made: Result<Vec<u8>, String>, want: &[u8]) -> Result<(), String> {
    match made {
        Ok(r) if r == want => Ok(()),
        _ => Err("El parche generado no reproduce la ROM; no se ha guardado.".into()),
    }
}

impl Project {
    pub fn load_rom(&mut self, bytes: Vec<u8>) -> Result<String, String> {
        if bps::rom_crc32(&bytes) == rom::JP_CRC {
            self.orig = Some(bytes);
            if self.base.is_some() {
                self.rescan()?; // Añade los textos japoneses.
            }
            return Ok("ROM japonesa correcta.".into());
        }
        if rom::has_patch(&bytes) {
            self.set_base(bytes)?;
            return Ok("ROM ya traducida abierta. Para exportar un parche abre también la japonesa.".into());
        }
        Err(format!(
            "No es Mother 1+2 (Japan) ni una versión traducida (CRC {:08X}, se esperaba {:08X}).",
            bps::rom_crc32(&bytes),
            rom::JP_CRC
        ))
    }

    pub fn load_patch(&mut self, patch: &[u8]) -> Result<String, String> {
        let orig = self.orig.as_ref().ok_or("Abre primero la ROM japonesa.")?;
        // El formato se mira por dentro: la extensión puede estar mal puesta.
        if ips::is_ips(patch) {
            let patched = ips::apply_ips(orig, patch)?;
            if !rom::has_patch(&patched) {
                return Err("Este .ips no deja los textos de MOTHER 2 donde se esperaban (0xC10000). Puede ser de otra traducción o de una ROM que no es la japonesa.".into());
            }
            self.set_base(patched)?;
        } else {
            self.set_base(bps::apply_bps(orig, patch)?)?;
        }
        Ok(format!("Parche aplicado: {} líneas.", self.scan.entries.len()))
    }

    fn set_base(&mut self, rom: Vec<u8>) -> Result<(), String> {
        if !rom::has_patch(&rom) {
            return Err("El parche no contiene los textos de MOTHER 2 donde se esperaban (0xC10000).".into());
        }
        let old: Vec<SavedEdit> = std::mem::take(&mut self.edits).into_values().collect();
        let old_crc = self.base_crc;
        self.base_crc = Some(bps::rom_crc32(&rom));
        self.work = Some(rom.clone());
        self.base = Some(rom);
        self.rescan()?;
        self.replay(&old, old_crc);
        Ok(())
    }

    /// La división en líneas sale siempre del parche base, para que no cambie mientras se edita.
    fn rescan(&mut self) -> Result<(), String> {
        let base = self.base.as_deref().ok_or("Falta el parche.")?;
        self.scan = rom::scan_all(base, self.orig.as_deref(), &self.custom_map)?;
        self.free = rom::free_start(base, &self.scan.entries);
        let names = |cat: rom::Category, pre: &str| -> HashMap<usize, usize> {
            self.scan.entries.iter().enumerate().filter(|(_, e)| e.cat == cat)
                .filter_map(|(i, e)| Some((e.label.strip_prefix(pre)?.parse().ok()?, i))).collect()
        };
        let (items, enemies) = (names(rom::Category::ItemNames, "Objeto n.º "), names(rom::Category::EnemyNames, "Enemigo n.º "));
        (self.item_names, self.enemy_names) = (items, enemies);
        self.refresh();
        Ok(())
    }

    /// Vuelve a aplicar ediciones guardadas. Devuelve cuántas no encajan en esta base.
    pub fn replay(&mut self, edits: &[SavedEdit], crc: Option<u32>) -> usize {
        let Some(work) = self.work.as_mut() else {
            self.edits.extend(edits.iter().map(|e| (e.offset, e.clone())));
            return 0;
        };
        let same_base = crc.is_none() || crc == self.base_crc;
        let mut skipped = 0;
        let mut texts = Vec::new();
        for ed in edits {
            let fits = self.scan.get(ed.offset).is_some_and(|e| e.max_len == ed.max_len);
            if !same_base && !fits {
                skipped += 1;
                continue;
            }
            if ed.mode == MOVED {
                match self.scan.get(ed.offset).filter(|_| fits) {
                    Some(e) => texts.push((e.clone(), ed.bytes.clone())),
                    None => skipped += 1,
                }
                continue;
            }
            let mut e = TextEntry::manual(ed.offset, ed.max_len);
            e.mode = EntryMode::from_key(&ed.mode);
            // Las sesiones guardan la línea completa; las antiguas, a veces solo el texto.
            if ed.bytes.len() == ed.max_len && e.mode == EntryMode::Fixed {
                if e.end() <= work.len() {
                    work[ed.offset..ed.offset + ed.max_len].copy_from_slice(&ed.bytes);
                }
            } else {
                rom::write_entry(work, &e, &ed.bytes);
            }
        }
        if self.put(texts).is_err() {
            skipped += 1;
        }
        self.changed();
        skipped
    }

    /// Escribe líneas: en su sitio si caben y, si no, en la zona libre.
    fn put(&mut self, new: Vec<(TextEntry, Vec<u8>)>) -> Result<(), String> {
        let Some(work) = self.work.as_ref() else { return Ok(()) };
        let mut rom = work.clone();
        let mut far: BTreeMap<usize, (TextEntry, Vec<u8>)> = self.scan.entries.iter()
            .filter(|e| rom::is_moved(work, e))
            .map(|e| (e.offset, (e.clone(), rom::read_entry(work, e))))
            .collect();
        let before = far.len();
        // Todo menú apunta a su sitio, salvo los que `write_moved` lleve a la zona libre.
        for e in self.scan.entries.iter().filter(|e| !e.table.is_empty()) {
            e.point_table(&mut rom, e.offset);
        }
        for (e, b) in new {
            far.remove(&e.offset);
            if b.len() <= e.max_len {
                rom::write_entry(&mut rom, &e, &b);
            } else if e.can_move() {
                far.insert(e.offset, (e, b));
            } else {
                return Err(format!("Sobran {} bytes ({} de {}) y esta línea no se puede trasladar.", b.len() - e.max_len, b.len(), e.max_len));
            }
        }
        if before > 0 || !far.is_empty() {
            rom::write_moved(&mut rom, self.free, &far.into_values().collect::<Vec<_>>())?;
        }
        self.work = Some(rom);
        Ok(())
    }

    /// Bytes libres para textos trasladados.
    pub fn free_left(&self) -> usize {
        rom::free_total(self.free).saturating_sub(self.free_used)
    }

    /// Las ediciones son siempre la diferencia real entre la ROM de trabajo y la base.
    fn changed(&mut self) {
        let (Some(base), Some(work)) = (self.base.as_deref(), self.work.as_deref()) else { return };
        self.edits.clear();
        let mut rest: Vec<(usize, usize)> = Vec::new(); // Diferencias (inicio, fin).
        for (c, (a, b)) in base.chunks(4096).zip(work.chunks(4096)).enumerate() {
            if a != b {
                for (k, (x, y)) in a.iter().zip(b).enumerate() {
                    if x != y {
                        let p = c * 4096 + k;
                        match rest.last_mut() {
                            Some(l) if p - l.1 < 4 => l.1 = p + 1,
                            _ => rest.push((p, p + 1)),
                        }
                    }
                }
            }
        }
        if !rest.is_empty() {
            let mut spans: Vec<(usize, usize)> = Vec::new();
            for e in &self.scan.entries {
                spans.extend(e.table.iter().map(|t| (t.0, t.0 + 4))); // Se rehace al aplicar el texto.
                let far = rom::is_moved(work, e);
                if far || rom::is_moved(base, e) {
                    // La posición en la zona libre puede variar; lo que cuenta es el texto.
                    spans.push((e.offset, e.end()));
                    let bytes = rom::read_entry(work, e);
                    if bytes != rom::read_entry(base, e) || far != rom::is_moved(base, e) {
                        let (mode, bytes) = if far { (MOVED, bytes) } else { ("fixed", work[e.offset..e.end()].to_vec()) };
                        self.edits.insert(e.offset, SavedEdit { offset: e.offset, max_len: e.max_len, mode: mode.into(), bytes });
                    }
                } else if base[e.offset..e.end()] != work[e.offset..e.end()] {
                    spans.push((e.offset, e.end()));
                    let bytes = match e.mode {
                        EntryMode::Fixed => work[e.offset..e.end()].to_vec(),
                        _ => rom::read_entry(work, e),
                    };
                    self.edits.insert(e.offset, SavedEdit { offset: e.offset, max_len: e.max_len, mode: e.mode.key().into(), bytes });
                }
            }
            // Cambios fuera de las líneas (direcciones reparadas, códigos).
            spans.push((self.free, rom::FREE_END)); // Ya guardada como textos.
            spans.sort_unstable();
            for (a, z) in rest {
                let mut p = a;
                while p < z {
                    match spans.iter().find(|s| s.0 <= p && p < s.1) {
                        Some(s) => p = s.1,
                        None => {
                            let q = spans.iter().map(|s| s.0).filter(|&s| s > p).min().unwrap_or(z).min(z);
                            self.edits.insert(p, SavedEdit { offset: p, max_len: q - p, mode: "fixed".into(), bytes: work[p..q].to_vec() });
                            p = q;
                        }
                    }
                }
            }
        }
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.version += 1;
        let Some(work) = self.work.as_deref() else { return };
        self.problems = rom::check(work, &self.custom_map);
        let far: Vec<usize> = self.scan.entries.iter().filter(|e| rom::is_moved(work, e)).map(|e| rom::read_entry(work, e).len() + rom::MOVE_COST).collect();
        (self.free_lines, self.free_used) = (far.len(), far.iter().sum());
        self.rows = self.scan.entries.iter().map(|e| {
            let raw = self.decode(e, &rom::read_entry(work, e));
            let mut plain = text::plain(&raw);
            if let Some(n) = e.who.only() {
                plain = plain.replace("(atacante)", n);
            }
            let overflow = match e.status {
                Some(_) => self.status_scene(e, None, false).iter().filter(|i| i.bad.is_some() && i.part == status_part(e, i.part)).count(),
                None => e.width_limit().map_or(0, |w| self.layout(e, &rom::read_entry(work, e)).overflows(w)),
            };
            Row { low: format!("{} {}", e.label.to_lowercase(), plain.to_lowercase()), plain, overflow, raw, same: 1 }
        }).collect();
        let mut count: HashMap<String, usize> = HashMap::new();
        for r in &self.rows {
            *count.entry(r.raw.clone()).or_default() += 1;
        }
        for r in &mut self.rows {
            r.same = count[&r.raw];
        }
    }

    pub fn decode(&self, e: &TextEntry, b: &[u8]) -> String {
        if e.mode == EntryMode::AsciiFixedZero {
            text::decode_ascii(b)
        } else {
            text::decode(b, e.offset, &self.custom_map)
        }
    }
    pub fn encode(&self, e: &TextEntry, s: &str) -> Encoded {
        if e.mode == EntryMode::AsciiFixedZero {
            text::encode_ascii(s)
        } else {
            text::encode(s, e.offset, &self.custom_map)
        }
    }
    pub fn current(&self, e: &TextEntry) -> Vec<u8> {
        self.work.as_deref().map(|r| rom::read_entry(r, e)).unwrap_or_default()
    }
    pub fn original(&self, e: &TextEntry) -> Vec<u8> {
        self.base.as_deref().map(|r| rom::read_entry(r, e)).unwrap_or_default()
    }

    pub fn item_name(&self, n: usize) -> Option<String> {
        let e = &self.scan.entries[*self.item_names.get(&n)?];
        Some(text::plain(&self.decode(e, &self.current(e))))
    }

    pub fn layout(&self, e: &TextEntry, b: &[u8]) -> Layout {
        self.layout_with(e, b, &Drafts::new())
    }

    /// Líneas de otros guiones que aparecen dentro de esta, con el byte de la llamada, y la
    /// página donde empieza cada trozo: (línea, byte dentro de ella, byte de la llamada, página).
    pub fn inserted(&self, l: &Layout) -> Vec<(usize, usize, usize, usize)> {
        let mut out: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut last: Option<&TextEntry> = None;
        for m in &l.marks {
            let (off, n) = match m.src {
                Src::Own(_) => continue,
                Src::Slot(a, n) => (a, n),
                Src::Rom(a) => {
                    if !last.is_some_and(|e| (e.offset..e.end()).contains(&a)) {
                        last = self.scan.containing(a);
                    }
                    let Some(e) = last.filter(|e| (e.offset..e.end()).contains(&a)) else { continue };
                    (e.offset, a - e.offset)
                }
            };
            out.push((off, n, m.own, m.page));
        }
        out
    }

    pub fn layout_with(&self, e: &TextEntry, b: &[u8], drafts: &Drafts) -> Layout {
        let Some(work) = self.work.as_deref() else { return Layout::default() };
        let item = |n: usize| self.item_name(n);
        let widest = |v: Vec<String>| v.into_iter().max_by_key(|s| vista::text_width(work, s));
        let thing = widest(e.who.items.iter().filter_map(|&n| self.item_name(n)).collect()).or_else(|| self.item_name(1)).unwrap_or_default();
        let s = Samples { item: &item, by: self.actor_name(e, e.who.by), to: self.actor_name(e, e.who.to), thing, rows: rom::window_size(e.who.win).1, drafts };
        vista::layout(work, b, e.offset, e.mode == EntryMode::AsciiFixedZero, &s)
    }

    /// Nombre de ejemplo: el más ancho de los que pueden salir.
    pub fn actor_name(&self, e: &TextEntry, mask: u8) -> String {
        let Some(work) = self.work.as_deref() else { return String::new() };
        let all: Vec<String> = if mask & rom::ENEMY > 0 {
            e.who.foes.iter().filter_map(|f| self.enemy_name(*f)).filter(|n| !n.is_empty()).collect()
        } else {
            rom::PARTY_NAMES.iter().filter(|n| mask & n.0 > 0).map(|n| n.1.to_string()).collect()
        };
        all.into_iter().max_by_key(|s| vista::text_width(work, s)).unwrap_or_else(|| "Cuervo Rencoroso".into())
    }

    fn enemy_name(&self, n: usize) -> Option<String> {
        let e = &self.scan.entries[*self.enemy_names.get(&n)?];
        let s = text::plain(&self.decode(e, &self.current(e)));
        // El juego pone aquí el nombre que el jugador le da al perro.
        Some(if s == "my pet" { "King".into() } else { s })
    }

    pub fn status_entry(&self, k: usize) -> Option<&TextEntry> {
        self.scan.entries.iter().find(|e| e.status == Some(k))
    }

    /// Ventana de estado completa. `draft` es el texto de `e` tal como está en el editor.
    pub fn status_scene(&self, e: &TextEntry, draft: Option<&str>, big: bool) -> Vec<estado::Item> {
        let Some(work) = self.work.as_deref() else { return Vec::new() };
        let get = |k: usize| -> String {
            match draft {
                Some(d) if e.status == Some(k) => d.to_string(),
                _ => self.status_entry(k).map(|x| self.decode(x, &rom::read_entry(work, x))).unwrap_or_default(),
            }
        };
        let labels = estado::parse(&get(estado::LABELS)).unwrap_or_default();
        let ail = e.status.filter(|k| estado::AILMENTS.contains(k)).map(get);
        estado::scene(work, &labels, &get(estado::HINT), ail.as_deref(), big, &self.custom_map)
    }

    /// Comprueba y escribe una línea.
    pub fn save_line(&mut self, e: &TextEntry, s: &str) -> Result<(), String> {
        let mut enc = self.encode(e, s);
        if !enc.unknown.is_empty() {
            return Err(format!("No existe en la fuente o no es una etiqueta: {}", enc.unknown.join(" ")));
        }
        if e.mode != EntryMode::AsciiFixedZero {
            text::check_bytes(&enc.bytes).map_err(|m| format!("No se ha guardado: {m}."))?;
            if !rom::cut_after_end(&mut enc.bytes) {
                return Err("Hay texto después de [END0]: el juego no lo mostraría. Muévelo antes de la etiqueta.".into());
            }
            // Sin el [END0] del final, el juego seguiría con el texto siguiente.
            rom::keep_ending(&self.original(e), &mut enc.bytes);
        }
        let same = self.current(e) == enc.bytes;
        if self.work.is_none() {
            return Err("Abre la ROM y el parche.".into());
        }
        if !same {
            self.put(vec![(e.clone(), enc.bytes)])?;
            self.changed();
        }
        Ok(())
    }

    /// Las demás líneas con el mismo texto guardado que `e`.
    pub fn twins(&self, e: &TextEntry) -> Vec<TextEntry> {
        let Some(&i) = self.scan.by_offset.get(&e.offset) else { return Vec::new() };
        let raw = &self.rows[i].raw;
        self.scan.entries.iter().zip(&self.rows).filter(|(x, r)| x.offset != e.offset && r.raw == *raw).map(|(x, _)| x.clone()).collect()
    }

    /// Guarda `e` y escribe lo mismo en `others`. Devuelve cuántas no tenían sitio.
    pub fn save_same(&mut self, e: &TextEntry, others: &[TextEntry], s: &str) -> Result<usize, String> {
        self.save_line(e, s)?;
        let mut texts = Vec::new();
        let mut skipped = 0;
        for x in others {
            // Cada una se codifica en su sitio: las direcciones relativas cambian.
            let mut b = self.encode(x, s).bytes;
            rom::cut_after_end(&mut b);
            rom::keep_ending(&self.original(x), &mut b);
            if b.len() <= x.max_len || x.can_move() {
                texts.push((x.clone(), b));
            } else {
                skipped += 1;
            }
        }
        self.put(texts)?;
        self.changed();
        Ok(skipped)
    }

    pub fn revert(&mut self, e: &TextEntry) {
        let Some(base) = self.base.as_deref() else { return };
        let (far, text) = (rom::is_moved(base, e), rom::read_entry(base, e));
        let raw = base[e.offset..e.end()].to_vec();
        let _ = self.put(vec![(e.clone(), text)]);
        if let (false, Some(w)) = (far, self.work.as_mut()) {
            w[e.offset..e.end()].copy_from_slice(&raw); // Con su relleno exacto.
        }
        self.changed();
    }

    /// Aplica la reparación elegida a un problema de integridad.
    pub fn fix(&mut self, p: &Problem, option: usize) {
        self.apply_fix(p, option);
        self.changed();
    }

    /// Aplica la primera opción a todos. Un arreglo puede resolver otros, así que se vuelve a
    /// revisar tras cada pasada, sin recalcular el resto hasta el final.
    pub fn fix_all(&mut self) {
        for _ in 0..8 {
            // Primero los bytes sueltos: al quitarlos cambian los destinos posibles.
            let broken = self.problems.iter().any(|p| matches!(p, Problem::Broken { spare: true, .. }));
            let now: Vec<Problem> = self.problems.iter().filter(|p| matches!(p, Problem::Broken { .. }) == broken).cloned().collect();
            let before = self.problems.len();
            for p in &now {
                self.apply_fix(p, 0);
            }
            self.problems = self.work.as_deref().map(|w| rom::check(w, &self.custom_map)).unwrap_or_default();
            if self.problems.is_empty() || (self.problems.len() >= before && !broken) {
                break;
            }
        }
        self.changed();
    }

    fn apply_fix(&mut self, p: &Problem, option: usize) {
        let Some(work) = self.work.as_mut() else { return };
        match p {
            Problem::Jump { refs, options, .. } => {
                if let Some(&d) = options.get(option) {
                    for r in refs {
                        text::write_ref(work, 0, *r, d);
                    }
                }
            }
            Problem::Broken { at, spare: true, .. } => work[*at] = 0x50,
            Problem::Broken { .. } => {}
        }
    }

    pub fn build_bps(&self) -> Result<Vec<u8>, String> {
        let (orig, work) = self.both()?;
        let patch = bps::build_bps(orig, work);
        check(bps::apply_bps(orig, &patch), work)?;
        Ok(patch)
    }

    pub fn build_ips(&self) -> Result<Vec<u8>, String> {
        let (orig, work) = self.both()?;
        let patch = ips::build_ips(orig, work)?;
        check(ips::apply_ips(orig, &patch), work)?;
        Ok(patch)
    }

    fn both(&self) -> Result<(&[u8], &[u8]), String> {
        let work = self.work.as_ref().ok_or("Abre primero el parche.")?;
        Ok((self.orig.as_ref().ok_or("Para exportar un parche abre también la ROM japonesa.")?, work))
    }

    pub fn set_char(&mut self, b: u8, c: Option<char>) {
        match c {
            Some(c) => self.custom_map.insert(b, c),
            None => self.custom_map.remove(&b),
        };
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pruebas con la ROM real: M12_JP=rom.gba M12_BPS=parche.bps cargo test
    fn open() -> Option<Project> {
        let mut p = Project::default();
        p.load_rom(std::fs::read(std::env::var("M12_JP").ok()?).unwrap()).unwrap();
        p.load_patch(&std::fs::read(std::env::var("M12_BPS").ok()?).unwrap()).unwrap();
        Some(p)
    }

    #[test]
    fn guardar_sin_cambios_no_toca_la_rom() {
        let Some(mut p) = open() else { return };
        for e in p.scan.entries.clone() {
            let b = p.current(&e);
            let s = p.decode(&e, &b);
            let enc = p.encode(&e, &s);
            assert_eq!(enc.bytes, b, "{:X} {s}", e.offset);
        }
        let e = p.scan.entries[10].clone();
        let s = p.decode(&e, &p.current(&e));
        p.save_line(&e, &s).unwrap();
        assert!(p.edits.is_empty());
        assert_eq!(p.base, p.work);
    }

    #[test]
    fn acortar_todas_las_lineas_no_rompe_nada() {
        let Some(mut p) = open() else { return };
        if !p.problems.is_empty() {
            // Un parche dañado se repara, se exporta y se vuelve a abrir antes de seguir.
            p.fix_all();
            let patch = p.build_bps().unwrap();
            p = Project::default();
            p.load_rom(open().unwrap().orig.unwrap()).unwrap();
            p.load_patch(&patch).unwrap();
        }
        let before = p.problems.len();
        for e in p.scan.entries.clone() {
            // Las trasladadas las cubre el test de traslado: `write_entry` no rehace la zona libre.
            if e.mode != EntryMode::Fixed || e.max_len < 12 || rom::is_moved(p.work.as_ref().unwrap(), &e) {
                continue;
            }
            // Quita la primera letra repetidamente: cambia la longitud de todas las líneas.
            let s = p.decode(&e, &p.current(&e));
            let short: String = s.replacen(|c: char| c.is_ascii_lowercase(), "", 1);
            let enc = p.encode(&e, &short);
            if enc.unknown.is_empty() && text::check_bytes(&enc.bytes).is_ok() {
                rom::write_entry(p.work.as_mut().unwrap(), &e, &enc.bytes);
                // Con menos de 6 bytes libres el hueco se rellena con espacios.
                let mut now = p.current(&e);
                while now.len() > enc.bytes.len() && now.last() == Some(&0x50) {
                    now.pop();
                }
                assert_eq!(now, enc.bytes, "{:X} {short}", e.offset);
            }
        }
        p.changed();
        assert!(p.problems.len() <= before);
        assert!(p.edits.len() > 4000, "{}", p.edits.len());
        // Sesión: guardar, volver a abrir y obtener la misma ROM.
        let edits: Vec<_> = p.edits.values().cloned().collect();
        let mut q = Project::default();
        q.base = p.base.clone();
        q.orig = p.orig.clone();
        let base = q.base.take().unwrap();
        q.set_base(base).unwrap();
        assert_eq!(q.replay(&edits, p.base_crc), 0);
        assert!(q.work == p.work);
        assert_eq!(q.edits, p.edits);
        // El .bps reproduce la ROM y, al reabrirlo como base, salen las mismas líneas.
        let patch = p.build_bps().unwrap();
        let mut r = Project::default();
        r.load_rom(p.orig.clone().unwrap()).unwrap();
        r.load_patch(&patch).unwrap();
        let slots = |p: &Project| p.scan.entries.iter().map(|e| (e.offset, e.max_len)).collect::<Vec<_>>();
        let (a, b) = (slots(&p), slots(&r));
        let lost = a.iter().filter(|x| !b.contains(x)).count();
        assert_eq!(lost, 0, "{:X?}", a.iter().filter(|x| !b.contains(x)).take(8).collect::<Vec<_>>());
    }

    #[test]
    fn rechaza_lo_que_romperia_el_juego() {
        let Some(mut p) = open() else { return };
        let e = p.scan.entries.iter().find(|e| e.mode == EntryMode::Fixed && p.decode(e, &p.current(e)).ends_with("[END0]")).unwrap().clone();
        let s = p.decode(&e, &p.current(&e));
        assert!(p.save_line(&e, "*[1B][FF][00]").is_err());
        assert!(p.save_line(&e, "*€[END0]").is_err());
        let m = p.scan.entries.iter().find(|e| e.cat == rom::Category::EnemyNames).unwrap().clone();
        assert!(p.save_line(&m, &format!("{}[END0]", "a".repeat(600))).is_err());
        assert!(p.edits.is_empty());
        assert!(p.save_line(&e, &format!("{s}hola")).is_err());
        p.save_line(&e, &format!("{s}  ")).unwrap();
        assert!(p.edits.is_empty());
        // El fin de texto se repone solo.
        p.save_line(&e, &s.replace("[END0]", "")).unwrap();
        assert!(p.edits.is_empty());
    }

    #[test]
    fn reparar_deja_la_rom_limpia() {
        let Some(mut p) = open() else { return };
        p.fix_all();
        assert!(p.problems.is_empty(), "{:?}", p.problems);
    }

    /// Lo que el juego lee desde `a`: sigue los saltos y se detiene en el fin.
    fn read_out(rom: &[u8], a: usize) -> Vec<String> {
        let (mut i, mut v) = (a, Vec::new());
        let mut steps = 0;
        while v.len() < 6000 && steps < 20_000 {
            steps += 1;
            let t = text::token(rom, i);
            if t.kind == text::Kind::Code(0x80) {
                i = text::token_refs(rom, i, t, 0)[0].dest;
                continue;
            }
            let c = t.kind;
            v.push(if c == text::Kind::Code(0x86) || matches!(c, text::Kind::Code(x) if text::code_ref(x).is_some()) {
                format!("{c:?}")
            } else {
                text::decode(&rom[i..i + t.len], i, &CharMap::new())
            });
            if c == text::Kind::Code(0) {
                break;
            }
            i += t.len;
        }
        v
    }

    #[test]
    fn los_textos_largos_se_trasladan_y_se_leen_igual() {
        let Some(mut p) = open() else { return };
        if !p.problems.is_empty() {
            p.fix_all();
            let patch = p.build_bps().unwrap();
            p.load_patch(&patch).unwrap();
            p.edits.clear();
        }
        let all: Vec<_> = p.scan.entries.iter().filter(|e| e.can_move()).cloned().collect();
        let base = p.base.clone().unwrap();
        let mut texts = Vec::new();
        for e in &all {
            // «aaaa…» delante de cada línea.
            let b = p.encode(e, &format!("{}{}", "a".repeat(40), p.decode(e, &p.current(e)))).bytes;
            texts.push((e.clone(), b));
        }
        assert!(all.len() > 4000);
        p.put(texts).unwrap();
        p.changed();
        assert!(p.problems.is_empty(), "{:?}", &p.problems[..3.min(p.problems.len())]);
        let far = all.iter().filter(|e| p.current(e).len() > e.max_len).count();
        assert!(far > 4000 && p.free_lines == far);
        let w = p.work.clone().unwrap();
        // Cada línea se lee con su añadido y continúa por donde seguía.
        for e in &all {
            let new = read_out(&w, e.offset);
            assert_eq!(new[..40].concat(), "a".repeat(40), "{:X}", e.offset);
            let strip = |v: Vec<String>| v.concat().replace(&"a".repeat(40), "").replace(' ', "");
            let (x, y) = (strip(new[40..].to_vec()), strip(read_out(&base, e.offset)));
            let k = x.chars().zip(y.chars()).take_while(|c| c.0 == c.1).count();
            let near = |s: &str| s.chars().skip(k.saturating_sub(20)).take(60).collect::<String>();
            // Algunos guiones dan vueltas: ahí basta con que coincida el tramo leído.
            let loops = new.len() == 6000 && k > 3000 && k >= x.trim_end_matches('a').chars().count();
            assert!(x == y || loops, "{:X}: {} / {}", e.offset, near(&x), near(&y));
        }
        // Los menús se buscan por su tabla.
        let menus: Vec<_> = all.iter().filter(|e| !e.table.is_empty()).collect();
        assert!(menus.len() > 200);
        for e in menus {
            for &(loc, b) in &e.table {
                let a = (b as i64 + i32::from_le_bytes(w[loc..loc + 4].try_into().unwrap()) as i64) as usize;
                assert_eq!(read_out(&w, a).concat(), read_out(&w, e.offset).concat());
            }
        }
        // Reabrir el parche da las mismas líneas, con los mismos huecos y textos.
        let patch = p.build_bps().unwrap();
        let mut r = Project::default();
        r.load_rom(p.orig.clone().unwrap()).unwrap();
        r.load_patch(&patch).unwrap();
        assert!(r.edits.is_empty() && r.problems.is_empty());
        for e in &p.scan.entries {
            let f = r.scan.get(e.offset).unwrap_or_else(|| panic!("falta {:X}", e.offset));
            assert_eq!((f.max_len, r.current(f)), (e.max_len, p.current(e)), "{:X}", e.offset);
            assert_eq!(f.jp.is_some(), e.jp.is_some(), "{:X}", e.offset);
        }
        assert_eq!(r.scan.entries.len(), p.scan.entries.len());
        // Sobre ese parche: acortar una la devuelve a su sitio; revertir la restaura.
        let e = r.scan.get(all[7].offset).unwrap().clone();
        let s = r.decode(&e, &r.current(&e));
        r.save_line(&e, &s.replace(&"a".repeat(40), "")).unwrap();
        assert_eq!((r.free_lines, r.edits.len(), r.problems.len()), (far - 1, 1, 0));
        r.revert(&e);
        assert!(r.edits.is_empty());
        assert!(r.work == r.base);
        // Sesión.
        let edits: Vec<_> = p.edits.values().cloned().collect();
        let mut q = Project::default();
        q.load_rom(p.orig.clone().unwrap()).unwrap();
        q.set_base(base.clone()).unwrap();
        assert_eq!(q.replay(&edits, q.base_crc), 0);
        assert!(q.work == p.work);
        // Y deshacerlo todo deja la ROM como estaba.
        q.put(all.iter().map(|e| (e.clone(), rom::read_entry(&base, e))).collect()).unwrap();
        q.changed();
        assert_eq!(q.free_lines, all.iter().filter(|e| rom::is_moved(&base, e)).count());
        for e in all.iter().filter(|e| !e.table.is_empty()) {
            let r = e.table[0].0..e.table[0].0 + 4;
            assert_eq!(q.work.as_ref().unwrap()[r.clone()], base[r]);
        }
    }

    #[test]
    fn ventana_de_estado() {
        let Some(mut p) = open() else { return };
        let e = p.status_entry(estado::LABELS).unwrap().clone();
        assert_eq!(p.scan.entries.iter().filter(|e| e.status.is_some()).count(), 12);
        let s = p.decode(&e, &p.current(&e));
        let v = estado::parse(&s).unwrap();
        assert_eq!(estado::build(&v).replace('\n', ""), s);
        let sc = p.status_scene(&e, None, false);
        assert!(sc.iter().all(|i| i.bad.is_none()), "{:?}", sc.iter().find(|i| i.bad.is_some()).map(|i| (i.part, i.bad)));
        let w = p.work.as_deref().unwrap();
        if let Ok(f) = std::env::var("M12_ESTADO") {
            std::fs::write(f, estado::render(w, &sc, None)).unwrap();
        }
        assert!(estado::right_aligned(w, &v, 1, &p.custom_map)); // «Ataque:»
        // Una etiqueta larga pisa el número y se avisa.
        let mut u = v.clone();
        u[0].text = "Nivel actual:".into();
        let sc = p.status_scene(&e, Some(&estado::build(&u)), false);
        assert!(sc[0].bad.is_some());
        // Escribir en una alineada a la derecha conserva el borde.
        let edge = |v: &[estado::Seg]| p.status_scene(&e, Some(&estado::build(v)), false).iter().find(|i| i.part == Part::Label(1)).map(|i| i.x + i.width);
        let start = edge(&v);
        u = v.clone();
        for t in ["Ataque", "Ataqu", "Ataqu ", "Ataqu to", "Ataqu tot:"] {
            estado::set_text(w, &mut u, 1, t.into(), &p.custom_map);
            assert_eq!(edge(&u), start, "{t}");
        }
        // Mover una etiqueta se puede guardar.
        u = v.clone();
        u[0].x = Some(12);
        p.save_line(&e, &estado::build(&u)).unwrap();
        assert_eq!(p.decode(&e, &p.current(&e)), s.replacen("[X 10]", "[X 12]", 1));
    }

    #[test]
    fn paula_reza_y_las_iguales_se_guardan_juntas() {
        let Some(mut p) = open() else { return };
        let all: Vec<_> = p.scan.entries.iter().filter(|e| e.label.starts_with("Rezo de Paula") && e.line == 1).cloned().collect();
        assert_eq!(all.len(), 9);
        for e in &all {
            assert_eq!((e.who.by, e.cat), (rom::PAULA, rom::Category::Prayers));
            assert_eq!(p.layout(e, &p.current(e)).overflows(144), 0);
        }
        let e = all[3].clone();
        let others = p.twins(&e);
        assert_eq!(others.len(), 8);
        let s = p.decode(&e, &p.current(&e)).replace("reza desde", "reza de verdad desde");
        assert_eq!(p.save_same(&e, &others, &s).unwrap(), 0);
        for x in &all {
            assert_eq!(p.decode(x, &p.current(x)), s);
        }
        assert_eq!((p.edits.len(), p.twins(&e).len()), (9, 8));
    }

    #[test]
    fn cada_accion_es_de_quien_la_usa() {
        let Some(p) = open() else { return };
        let find = |n: usize| {
            let k = format!("Acción n.º {n}");
            p.scan.entries.iter().find(|e| e.label == k || e.label.starts_with(&format!("{k} ·"))).unwrap()
        };
        use rom::*;
        for (n, by, cat) in [
            (4, PARTY | ENEMY, Category::BothActions),
            (5, PARTY, Category::PartyActions),
            (6, JEFF, Category::PartyActions),
            (10, PARTY & !JEFF | ENEMY, Category::BothActions),
            (164, JEFF, Category::PartyActions),
            (251, NESS, Category::PartyActions),
            (283, PARTY, Category::PartyActions),
            (313, ENEMY, Category::EnemyActions),
            (110, ENEMY, Category::EnemyActions),
        ] {
            assert_eq!((find(n).who.by, find(n).cat), (by, cat), "{n}");
        }
        assert_eq!(p.actor_name(find(313), ENEMY), "Robot Torpe");
        assert_eq!(p.actor_name(find(164), JEFF), "Jeff");
        assert!(p.scan.entries.iter().filter(|e| e.cat == Category::PartyActions).all(|e| e.who.by & ENEMY == 0));
        assert!(p.scan.entries.iter().filter(|e| e.cat == Category::EnemyActions).all(|e| e.who.by == ENEMY));
    }

    #[test]
    fn las_notas_de_los_traductores_no_salen() {
        let Some(p) = open() else { return };
        assert!(p.rows.iter().all(|r| !r.raw.contains("CONSIDER:") && !r.raw.contains("new linebreaks")));
        assert!(p.scan.entries.len() > 5700);
    }

    #[test]
    fn el_ips_da_la_misma_rom_que_el_bps() {
        let Some(p) = open() else { return };
        let patch = p.build_ips().unwrap();
        let mut q = Project::default();
        assert!(q.load_patch(&patch).is_err()); // Sin la ROM.
        q.load_rom(p.orig.clone().unwrap()).unwrap();
        q.load_patch(&patch).unwrap();
        assert!(q.work == p.work && q.base_crc == p.base_crc);
        assert_eq!(q.scan.entries.len(), p.scan.entries.len());
        // Un .ips que no es de esta traducción se rechaza sin tocar lo abierto.
        assert!(q.load_patch(b"PATCHEOF").is_err());
        assert!(q.work == p.work);
        println!("IPS {} BPS {}", patch.len(), p.build_bps().unwrap().len());
        if let Ok(f) = std::env::var("M12_SALIDA") {
            std::fs::write(f, patch).unwrap();
        }
    }
}
