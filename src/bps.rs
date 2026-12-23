//! Lector, aplicador y generador de parches BPS1 con verificación CRC32.

fn read_vlq(data: &[u8], pos: &mut usize) -> Result<u64, String> {
    let mut result: u64 = 0;
    let mut shift: u64 = 1;
    loop {
        if *pos >= data.len() {
            return Err("Parche BPS truncado al leer VLQ.".into());
        }
        let x = data[*pos] as u64;
        *pos += 1;
        result = result.saturating_add((x & 0x7F).saturating_mul(shift));
        if (x & 0x80) != 0 {
            break;
        }
        shift = shift.saturating_mul(128);
        result = result.saturating_add(shift);
    }
    Ok(result)
}

fn write_vlq(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let x = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(0x80 | x);
            break;
        }
        out.push(x);
        value -= 1;
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    crc32fast::hash(bytes)
}

pub fn apply_bps(source: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    if patch.len() < 16 || &patch[0..4] != b"BPS1" {
        return Err("El archivo no es un parche BPS1 válido.".into());
    }
    let patch_body_len = patch.len() - 4;
    let stored_patch_crc = u32::from_le_bytes(patch[patch_body_len..].try_into().unwrap());
    let calc_patch_crc = crc32(&patch[..patch_body_len]);
    if stored_patch_crc != calc_patch_crc {
        return Err(format!(
            "CRC32 del parche inválido (esperado {:08X}, obtenido {:08X}).",
            stored_patch_crc, calc_patch_crc
        ));
    }

    let mut pos = 4usize;
    let source_size = read_vlq(patch, &mut pos)? as usize;
    let target_size = read_vlq(patch, &mut pos)? as usize;
    let meta_size = read_vlq(patch, &mut pos)? as usize;
    pos = pos
        .checked_add(meta_size)
        .ok_or("Tamaño de metadatos BPS inválido.")?;

    if source.len() != source_size {
        return Err(format!(
            "Tamaño de ROM distinto al esperado por el BPS ({} != {}).",
            source.len(),
            source_size
        ));
    }

    let data_end = patch.len() - 12;
    let expected_src_crc = u32::from_le_bytes(patch[data_end..data_end + 4].try_into().unwrap());
    let expected_tgt_crc = u32::from_le_bytes(patch[data_end + 4..data_end + 8].try_into().unwrap());
    let src_crc = crc32(source);
    if src_crc != expected_src_crc {
        return Err(format!(
            "La ROM japonesa no coincide con el parche (CRC {:08X} != {:08X}).",
            src_crc, expected_src_crc
        ));
    }

    let mut target = vec![0u8; target_size];
    let mut out_off: usize = 0;
    let mut src_rel: isize = 0;
    let mut tgt_rel: isize = 0;

    while pos < data_end {
        let cmd = read_vlq(patch, &mut pos)?;
        let action = cmd & 3;
        let len = (cmd >> 2) as usize + 1;
        match action {
            0 => {
                // SourceRead
                if out_off + len > target_size || out_off + len > source_size {
                    return Err("SourceRead fuera de rango.".into());
                }
                target[out_off..out_off + len].copy_from_slice(&source[out_off..out_off + len]);
                out_off += len;
            }
            1 => {
                // TargetRead
                if pos + len > data_end || out_off + len > target_size {
                    return Err("TargetRead fuera de rango.".into());
                }
                target[out_off..out_off + len].copy_from_slice(&patch[pos..pos + len]);
                pos += len;
                out_off += len;
            }
            2 => {
                // SourceCopy
                let delta = read_vlq(patch, &mut pos)?;
                let sign: isize = if (delta & 1) != 0 { -1 } else { 1 };
                src_rel += sign * ((delta >> 1) as isize);
                for _ in 0..len {
                    if src_rel < 0 || (src_rel as usize) >= source_size || out_off >= target_size {
                        return Err("SourceCopy fuera de rango.".into());
                    }
                    target[out_off] = source[src_rel as usize];
                    out_off += 1;
                    src_rel += 1;
                }
            }
            _ => {
                // TargetCopy
                let delta = read_vlq(patch, &mut pos)?;
                let sign: isize = if (delta & 1) != 0 { -1 } else { 1 };
                tgt_rel += sign * ((delta >> 1) as isize);
                for _ in 0..len {
                    if tgt_rel < 0 || (tgt_rel as usize) >= target_size || out_off >= target_size {
                        return Err("TargetCopy fuera de rango.".into());
                    }
                    target[out_off] = target[tgt_rel as usize];
                    out_off += 1;
                    tgt_rel += 1;
                }
            }
        }
    }

    let tgt_crc = crc32(&target);
    if tgt_crc != expected_tgt_crc {
        return Err(format!(
            "CRC32 de destino no coincide ({:08X} != {:08X}).",
            tgt_crc, expected_tgt_crc
        ));
    }
    Ok(target)
}

/// Construye un parche BPS1 compacto usando SourceRead + TargetRead.
pub fn build_bps(source: &[u8], target: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(target.len() / 8 + 64);
    out.extend_from_slice(b"BPS1");
    write_vlq(&mut out, source.len() as u64);
    write_vlq(&mut out, target.len() as u64);
    write_vlq(&mut out, 0); // metadata length

    let mut i = 0usize;
    let n = target.len();
    let src_len = source.len();

    while i < n {
        // Racha igual al origen -> SourceRead
        let eq_start = i;
        while i < n && i < src_len && source[i] == target[i] {
            i += 1;
        }
        if i > eq_start {
            let len = i - eq_start;
            write_vlq(&mut out, (((len - 1) as u64) << 2) | 0);
        }
        if i >= n {
            break;
        }
        // Racha diferente -> TargetRead (agrupando pequeños huecos iguales <= 4 bytes)
        let diff_start = i;
        while i < n {
            if i < src_len && source[i] == target[i] {
                let mut same = 0usize;
                while i + same < n && i + same < src_len && source[i + same] == target[i + same] {
                    same += 1;
                    if same > 4 {
                        break;
                    }
                }
                if same > 4 {
                    break;
                }
                i += same;
            } else {
                i += 1;
            }
        }
        let len = i - diff_start;
        if len > 0 {
            write_vlq(&mut out, (((len - 1) as u64) << 2) | 1);
            out.extend_from_slice(&target[diff_start..i]);
        }
    }

    let src_crc = crc32(source);
    let tgt_crc = crc32(target);
    out.extend_from_slice(&src_crc.to_le_bytes());
    out.extend_from_slice(&tgt_crc.to_le_bytes());
    let patch_crc = crc32(&out);
    out.extend_from_slice(&patch_crc.to_le_bytes());
    out
}

pub fn rom_crc32(bytes: &[u8]) -> u32 {
    crc32(bytes)
}
