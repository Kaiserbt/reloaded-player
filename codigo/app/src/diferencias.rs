//! Parche general entre dos versiones de cualquier archivo (el exe del mod o el launcher). Formato en ../../PARCHES.md.
//!
//! Guarda solo lo que cambia. Los datos cifrados de un exe de GameMaker 8 cambian enteros aunque se toque un script,
//! así que se comparan descifrados, también cuando ese exe va dentro de otro archivo (el launcher lleva el del mod).
//! Un parche solo se aplica sobre su base exacta y solo vale si el resultado es exactamente el esperado.

use crate::actualizar::sha256;
use crate::parches::{decrypt, encrypt, region_cifrada};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

const MAGIC: &[u8] = b"RPPARCHE1\n";
/// Bytes iguales con los que se busca una coincidencia.
const KEY: usize = 16;
/// Cada cuántos bytes se anota la base.
const STEP: usize = 8;
/// Coincidencias más cortas no compensan.
const SHORTEST: usize = 24;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Huella {
    sha256: String,
    tamano: u64,
}

impl Huella {
    fn de(data: &[u8]) -> Self {
        Self { sha256: sha256(data), tamano: data.len() as u64 }
    }
}

/// Dónde están los datos cifrados de un exe de GameMaker 8 dentro del archivo, y su tabla de 256 bytes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
struct Region {
    tabla: usize,
    inicio: usize,
    largo: usize,
}

impl Region {
    fn buscar(data: &[u8]) -> Option<Self> {
        let starts = (0..data.len().saturating_sub(1)).filter(|&i| data[i] == b'M' && data[i + 1] == b'Z');
        starts.into_iter().find_map(|i| {
            let (tabla, inicio, largo) = region_cifrada(&data[i..])?;
            Some(Self { tabla: i + tabla, inicio: i + inicio, largo })
        })
    }

    /// Cambia los datos de la región por lo que da `f`, que no cambia su largo.
    fn cambiar(&self, data: &mut [u8], f: impl Fn(&[u8; 256], &[u8]) -> Vec<u8>) -> Option<()> {
        let tabla: [u8; 256] = data.get(self.tabla..self.tabla.checked_add(256)?)?.try_into().ok()?;
        let zona = data.get_mut(self.inicio..self.inicio.checked_add(self.largo)?)?;
        let nuevo = f(&tabla, zona);
        zona.copy_from_slice(&nuevo);
        Some(())
    }
}

#[derive(Serialize, Deserialize)]
struct Cabecera {
    base: Huella,
    destino: Huella,
    #[serde(default)]
    region_base: Option<Region>,
    #[serde(default)]
    region_destino: Option<Region>,
    /// Largo comprimido de cada parte: pasos, diferencias y datos nuevos.
    partes: [usize; 3],
}

fn abierto(data: &[u8]) -> (Vec<u8>, Option<Region>) {
    let mut out = data.to_vec();
    let region = Region::buscar(data).filter(|r| r.cambiar(&mut out, |t, d| decrypt(t, d)).is_some());
    (out, region)
}

// ---------- crear ----------

fn key(b: &[u8]) -> u64 {
    let word = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    (word(0).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ word(8).rotate_left(29)).wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

/// Cuánto conviene alargar una coincidencia, admitiendo algunos bytes distintos.
fn stretch(same: impl Iterator<Item = bool>) -> usize {
    let (mut score, mut best, mut len) = (0i64, 0i64, 0);
    for (i, same) in same.enumerate() {
        score += if same { 1 } else { -1 };
        if score > best {
            (best, len) = (score, i + 1);
        } else if score < best - 32 {
            break
        }
    }
    len
}

/// Pasos (datos nuevos que copiar, posición en la base, bytes que sumar a la base), diferencias y datos nuevos.
fn comparar(old: &[u8], new: &[u8]) -> [Vec<u8>; 3] {
    let size = (old.len() / STEP * 2).next_power_of_two().max(1024);
    let slot = |b: &[u8]| (key(b) >> (64 - size.trailing_zeros())) as usize;
    let mut table = vec![u32::MAX; size];
    for p in (0..(old.len() + 1).saturating_sub(KEY)).step_by(STEP) {
        let s = slot(&old[p..p + KEY]);
        if table[s] == u32::MAX {
            table[s] = p as u32;
        }
    }
    let [mut steps, mut diff, mut extra] = [const { Vec::new() }; 3];
    let mut step = |copy: &[u8], from: usize, add: &[u8]| {
        for n in [copy.len(), from, add.len()] {
            steps.extend((n as u32).to_le_bytes());
        }
        extra.extend_from_slice(copy);
        diff.extend(add.iter().zip(&old[from..]).map(|(n, o)| n.wrapping_sub(*o)));
    };
    let (mut i, mut last, mut shift) = (0usize, 0usize, 0i64);
    while i + KEY <= new.len() {
        let wanted = &new[i..i + KEY];
        let fits = |p: usize| old.get(p..p + KEY) == Some(wanted);
        let along = usize::try_from(i as i64 + shift).ok().filter(|&p| fits(p));
        let Some(p) = along.or_else(|| Some(table[slot(wanted)] as usize).filter(|&p| p != u32::MAX as usize && fits(p))) else {
            i += 1;
            continue
        };
        let ahead = stretch(new[i..].iter().zip(&old[p..]).map(|(a, b)| a == b));
        let back = stretch(new[last..i].iter().rev().zip(old[..p].iter().rev()).map(|(a, b)| a == b));
        if along.is_none() && ahead + back < SHORTEST {
            i += 1;
            continue
        }
        step(&new[last..i - back], p - back, &new[i - back..i + ahead]);
        shift = p as i64 - i as i64;
        i += ahead;
        last = i;
    }
    step(&new[last..], 0, &[]);
    [steps, diff, extra]
}

fn zip(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    // en memoria no falla
    z.write_all(data).and_then(|()| z.finish()).expect("comprimir en memoria")
}

/// Lo que ocupa comprimido.
pub fn comprimido(data: &[u8]) -> usize {
    zip(data).len()
}

/// El parche que lleva de `base` a `destino`. Se comprueba aplicándolo.
pub fn crear(base: &[u8], destino: &[u8]) -> Result<Vec<u8>, String> {
    if base.len().max(destino.len()) >= u32::MAX as usize {
        return Err("archivo demasiado grande para un parche".into())
    }
    let ((old, region_base), (new, region_destino)) = (abierto(base), abierto(destino));
    let mut parts = Vec::new();
    for part in comparar(&old, &new) {
        parts.push(zip(&part));
    }
    let partes = [parts[0].len(), parts[1].len(), parts[2].len()];
    let head = Cabecera { base: Huella::de(base), destino: Huella::de(destino), region_base, region_destino, partes };
    let head = serde_json::to_vec(&head).map_err(|e| e.to_string())?;
    let out = [MAGIC, &(head.len() as u32).to_le_bytes(), &head, &parts.concat()].concat();
    if aplicar(base, &out)? != destino {
        return Err("el parche creado no da el archivo nuevo".into())
    }
    Ok(out)
}

// ---------- aplicar ----------

/// El archivo que resulta de aplicar el parche, en memoria. Comprueba la base antes y el resultado después.
pub fn aplicar(base: &[u8], parche: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "el parche está dañado".to_string();
    let rest = parche.strip_prefix(MAGIC).ok_or_else(bad)?;
    let (n, rest) = rest.split_first_chunk::<4>().ok_or_else(bad)?;
    let (head, rest) = rest.split_at_checked(u32::from_le_bytes(*n) as usize).ok_or_else(bad)?;
    let head: Cabecera = serde_json::from_slice(head).map_err(|_| bad())?;
    if head.base.tamano != base.len() as u64 || head.base.sha256 != sha256(base) {
        return Err("el archivo no es el que espera el parche".into())
    }
    let size = usize::try_from(head.destino.tamano).ok().filter(|&n| n < 1 << 30).ok_or_else(bad)?;
    let [a, b, c] = head.partes;
    let (steps, rest) = rest.split_at_checked(a).ok_or_else(bad)?;
    let (diff, extra) = rest.split_at_checked(b).ok_or_else(bad)?;
    if extra.len() != c {
        return Err(bad())
    }
    let (mut steps, mut diff, mut extra) = (ZlibDecoder::new(steps), ZlibDecoder::new(diff), ZlibDecoder::new(extra));

    let mut old = base.to_vec();
    if let Some(r) = head.region_base {
        r.cambiar(&mut old, |t, d| decrypt(t, d)).ok_or_else(bad)?;
    }
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(size).map_err(|_| "no hay memoria suficiente para aplicar el parche")?;
    let mut raw = [0; 12];
    while out.len() < size {
        steps.read_exact(&mut raw).map_err(|_| bad())?;
        let [copy, from, add] = [0, 4, 8].map(|i| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap()) as usize);
        let start = out.len();
        let mid = start.checked_add(copy).ok_or_else(bad)?;
        let end = mid.checked_add(add).filter(|&e| e <= size && e > start).ok_or_else(bad)?;
        let source = from.checked_add(add).and_then(|to| old.get(from..to)).ok_or_else(bad)?;
        out.resize(end, 0);
        extra.read_exact(&mut out[start..mid]).map_err(|_| bad())?;
        diff.read_exact(&mut out[mid..]).map_err(|_| bad())?;
        for (o, s) in out[mid..].iter_mut().zip(source) {
            *o = o.wrapping_add(*s);
        }
    }
    drop(old);
    if let Some(r) = head.region_destino {
        r.cambiar(&mut out, |t, d| encrypt(t, d.to_vec())).ok_or_else(bad)?;
    }
    if head.destino.sha256 != sha256(&out) {
        return Err("el resultado no es el esperado".into())
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Bytes que no se repiten ni se comprimen.
    fn noise(seed: u64, n: usize) -> Vec<u8> {
        let mut x = seed | 1;
        let next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 32) as u8
        };
        std::iter::repeat_with(next).take(n).collect()
    }

    fn exe(version: &str) -> Vec<u8> {
        let name = format!("../Pokemon Reloaded 1.9.3.2/Proyecto Reloaded 1.9.3.2 (mod v{version} Pokemon).exe");
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
    }

    #[test]
    fn ida_y_vuelta_con_cambios_de_todo_tipo() {
        let a = noise(7, 300_000);
        let mut changed = a.clone();
        for i in (1000..200_000).step_by(997) {
            changed[i] ^= 0x55;
        }
        let moved = [&a[150_000..], &noise(9, 777), &a[..150_000]].concat();
        let cut = [&a[..70_001], &a[90_003..]].concat();
        for (name, b, most) in [("iguales", a.clone(), 2000), ("bytes sueltos", changed, 4000), ("movido e insertado", moved, 3000), ("cortado", cut, 2000), ("vacío", vec![], 1000), ("corto", b"hola".to_vec(), 1000)] {
            let p = crear(&a, &b).unwrap();
            assert!(p.len() < most, "{name}: {}", p.len());
            assert!(aplicar(&a, &p).unwrap() == b, "{name}");
        }
        // sin nada en común también vale: lleva el archivo entero
        assert!(aplicar(b"", &crear(b"", &a).unwrap()).unwrap() == a);
    }

    #[test]
    fn el_mod_se_compara_descifrado_tambien_dentro_de_otro_archivo() {
        let (a, b) = (exe("10.59"), exe("10.60"));
        let p = crear(&a, &b).unwrap();
        assert!(p.len() < 200_000, "{}", p.len());
        assert!(aplicar(&a, &p).unwrap() == b);
        let wrap = |exe: &[u8], n| [&noise(3, 5000), &noise(n, 50)[..], exe, &noise(5, 9000)].concat();
        let (a, b) = (wrap(&a, 11), wrap(&b, 12));
        let p = crear(&a, &b).unwrap();
        assert!(p.len() < 200_000, "{}", p.len());
        assert!(aplicar(&a, &p).unwrap() == b);
    }

    #[test]
    fn rechaza_otra_base_y_un_parche_danado() {
        let (a, b) = (noise(1, 50_000), noise(2, 50_000));
        let b = [&a[..30_000], &b[..500], &a[30_000..]].concat();
        let p = crear(&a, &b).unwrap();
        let mut other = a.clone();
        other[10] ^= 1;
        assert!(aplicar(&other, &p).unwrap_err().contains("no es el que espera"));
        for i in 0..p.len() {
            let mut bad = p.clone();
            bad[i] ^= 0x20;
            // puede cambiar algo sin efecto (la compresión), pero nunca dar otro archivo
            assert!(aplicar(&a, &bad).is_err() || aplicar(&a, &bad).unwrap() == b, "byte {i}");
        }
        for n in [0, 5, 13, 200, p.len() - 1] {
            assert!(aplicar(&a, &p[..n]).is_err(), "cortado en {n}");
        }
    }

    /// Medida con dos archivos de verdad: PARCHE_BASE y PARCHE_DESTINO, y PARCHE_SALIDA para guardar el parche (cargo test --release -- --ignored medir).
    #[test]
    #[ignore]
    fn medir_archivos_reales() {
        let read = |k| std::fs::read(std::env::var_os(k).unwrap()).unwrap();
        let (a, b) = (read("PARCHE_BASE"), read("PARCHE_DESTINO"));
        let t = std::time::Instant::now();
        let p = crear(&a, &b).unwrap();
        let made = t.elapsed();
        let t = std::time::Instant::now();
        assert!(aplicar(&a, &p).unwrap() == b);
        if let Some(path) = std::env::var_os("PARCHE_SALIDA") {
            std::fs::write(path, &p).unwrap();
        }
        println!("{} -> {}: parche {} bytes, crear {made:?}, aplicar {:?}", a.len(), b.len(), p.len(), t.elapsed());
    }
}
