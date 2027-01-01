//! El mismo formato y el mismo código que usa el launcher de PC para sus parches: `aplicar` va dentro de la app y
//! `crear` se usa al armarla (`main.rs`). Aquí solo está lo que ese archivo pide al launcher.

#[allow(dead_code)]
#[path = "../../../app/src/diferencias.rs"]
mod diferencias;
pub use diferencias::{aplicar, crear};

mod actualizar {
    use sha2::{Digest, Sha256};

    pub fn sha256(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Lo mismo que hay en `app/src/parches.rs`.
mod parches {
    fn u32_at(b: &[u8], p: usize) -> Option<usize> {
        Some(u32::from_le_bytes(b.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize)
    }

    fn skip(b: &[u8], p: usize) -> Option<usize> {
        p.checked_add(4)?.checked_add(u32_at(b, p)?)
    }

    pub fn region_cifrada(b: &[u8]) -> Option<(usize, usize, usize)> {
        let mut p = u32_at(b, 0x144AC0)?;
        if u32_at(b, p)? != 1234321 || u32_at(b, p.checked_add(4)?)? != 800 {
            return None
        }
        p += 16;
        for _ in 0..3 {
            p = skip(b, p)?;
        }
        let (before, after) = (u32_at(b, p)?.checked_mul(4)?, u32_at(b, p + 4)?.checked_mul(4)?);
        let table = p.checked_add(8 + before)?;
        p = table.checked_add(256)?.checked_add(after)?;
        let n = u32_at(b, p)?;
        b.get(p + 4..(p + 4).checked_add(n)?).filter(|e| !e.is_empty())?;
        Some((table, p + 4, n))
    }

    pub fn decrypt(swap: &[u8; 256], enc: &[u8]) -> Vec<u8> {
        let mut reverse = [0u8; 256];
        for (i, &v) in swap.iter().enumerate() {
            reverse[v as usize] = i as u8;
        }
        let mut d = enc.to_vec();
        for i in 1..d.len() {
            d[i] = reverse[enc[i] as usize].wrapping_sub(enc[i - 1]).wrapping_sub(i as u8);
        }
        for i in (0..d.len()).rev() {
            d.swap(i, i.saturating_sub(swap[i & 255] as usize));
        }
        d
    }

    pub fn encrypt(swap: &[u8; 256], mut d: Vec<u8>) -> Vec<u8> {
        for i in 0..d.len() {
            d.swap(i, i.saturating_sub(swap[i & 255] as usize));
        }
        for i in 1..d.len() {
            d[i] = swap[d[i].wrapping_add(d[i - 1]).wrapping_add(i as u8) as usize];
        }
        d
    }
}
