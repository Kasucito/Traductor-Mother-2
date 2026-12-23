//! Parches IPS. No llevan sumas de comprobación ni dicen para qué ROM son.

const MAGIC: &[u8] = b"PATCH";
/// Marca de fin. Un tramo que empezara justo en esa dirección se confundiría con ella.
const EOF: usize = 0x45_4F46;
const MAX: usize = 0x100_0000;
/// Cabecera de un tramo: separar dos cambios más cercanos que esto ocupa más que unirlos.
const HEAD: usize = 5;
/// Con menos bytes iguales seguidos no compensa un tramo repetido.
const RUN: usize = 16;

pub fn is_ips(p: &[u8]) -> bool {
    p.starts_with(MAGIC)
}

pub fn apply_ips(source: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    if !is_ips(patch) {
        return Err("El archivo no es un parche IPS válido.".into());
    }
    let mut p = MAGIC.len();
    let mut take = |n: usize| -> Result<&[u8], String> {
        let s = patch.get(p..p + n).ok_or("El parche IPS está cortado.")?;
        p += n;
        Ok(s)
    };
    let num = |b: &[u8]| b.iter().fold(0usize, |a, &x| a << 8 | x as usize);
    let mut out = source.to_vec();
    loop {
        let at = num(take(3)?);
        if at == EOF {
            break;
        }
        let len = num(take(2)?);
        let (len, fill) = if len == 0 { (num(take(2)?), Some(take(1)?[0])) } else { (len, None) };
        if out.len() < at + len {
            out.resize(at + len, 0);
        }
        match fill {
            Some(b) => out[at..at + len].fill(b),
            None => out[at..at + len].copy_from_slice(take(len)?),
        }
    }
    // Ampliación habitual del formato: tres bytes más con el tamaño final.
    if let Ok(b) = take(3) {
        out.truncate(num(b));
    }
    Ok(out)
}

pub fn build_ips(source: &[u8], target: &[u8]) -> Result<Vec<u8>, String> {
    if target.len() > MAX || target.len() < source.len() {
        return Err("Un .ips no puede guardar una ROM de este tamaño.".into());
    }
    let same = |i: usize| source.get(i) == Some(&target[i]);
    let mut out = MAGIC.to_vec();
    let mut i = 0;
    while i < target.len() {
        if same(i) {
            i += 1;
            continue;
        }
        // Cambio completo, con los huecos pequeños incluidos.
        let start = i;
        let mut end = i + 1;
        let mut k = end;
        while k < target.len() && k - end <= HEAD {
            k += 1;
            if !same(k - 1) {
                end = k;
            }
        }
        write_change(&mut out, target, start, end);
        i = end;
    }
    out.extend(b"EOF");
    Ok(out)
}

fn write_change(out: &mut Vec<u8>, target: &[u8], start: usize, end: usize) {
    let run = |a: usize| target[a..end].iter().take(0xFFFF).take_while(|b| **b == target[a]).count();
    let mut a = start;
    while a < end {
        // El byte anterior ya tiene su valor final: repetirlo no cambia nada.
        let mut z = a + 1;
        if a == EOF {
            a -= 1;
        }
        let head = |out: &mut Vec<u8>| out.extend(&(a as u32).to_be_bytes()[1..]);
        let n = run(a);
        if n >= RUN {
            head(out);
            out.extend([0, 0]);
            out.extend((n as u16).to_be_bytes());
            out.push(target[a]);
            a += n;
            continue;
        }
        while z < end && z - a < 0xFFFF && run(z) < RUN {
            z += 1;
        }
        head(out);
        out.extend(((z - a) as u16).to_be_bytes());
        out.extend(&target[a..z]);
        a = z;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(src: &[u8], dst: &[u8]) -> Vec<u8> {
        let p = build_ips(src, dst).unwrap();
        assert!(apply_ips(src, &p).unwrap() == dst);
        p
    }

    #[test]
    fn ida_y_vuelta() {
        let src: Vec<u8> = (0..0x50_0000usize).map(|i| (i * 7 + i / 300) as u8).collect();
        assert_eq!(check(&src, &src), b"PATCHEOF");
        let mut dst = src.clone();
        dst[0] ^= 1;
        dst[10..14].fill(9);
        dst[1000..200_000].fill(0xFF); // Más de un tramo repetido.
        for i in 300_000..450_000 {
            dst[i] ^= 0x55; // Más de un tramo normal.
        }
        *dst.last_mut().unwrap() ^= 1;
        assert!(check(&src, &dst).len() < 152_000);
        dst.extend([1, 2, 3]);
        check(&src, &dst);
    }

    #[test]
    fn la_direccion_que_parece_el_fin() {
        let src = vec![0u8; EOF + 0x3_0000];
        // Cambio que empieza ahí, tramo largo que se corta ahí y repetido que acaba ahí.
        for (a, z, fill) in [(EOF, EOF + 1, false), (EOF - 0xFFFF, EOF + 9, false), (EOF - 40, EOF, true), (EOF, EOF + 40, true)] {
            let mut dst = src.clone();
            for i in a..z {
                dst[i] = if fill { 7 } else { (i % 251) as u8 + 1 };
            }
            if fill {
                dst[z..z + 5].copy_from_slice(&[1, 2, 3, 4, 5]);
            }
            check(&src, &dst);
        }
    }

    #[test]
    fn parches_rotos() {
        assert!(apply_ips(&[0; 9], b"BPS1xxxx").is_err());
        assert!(apply_ips(&[0; 9], b"PATCH\0\0\x01\0\x05ab").is_err());
        assert!(apply_ips(&[0; 9], b"PATCH").is_err());
        assert_eq!(apply_ips(&[1, 2, 3], b"PATCHEOF\0\0\x02").unwrap(), [1, 2]);
    }
}
