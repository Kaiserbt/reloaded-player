// Reloaded Player: aplica paquetes de mods (.rpmod) a los scripts del juego al cargarlo.
// Formato: "RPMOD1\n", u32 n, y n órdenes: N=script nuevo o reemplazado, P=delante, A=detrás, R=cambiar texto (u32 veces).
use gm8exe::asset::{PascalString, Script};
use std::collections::HashMap;

fn rd_u32(b: &[u8], p: &mut usize) -> Result<u32, String> {
    let v = b.get(*p..*p + 4).ok_or("paquete cortado")?;
    *p += 4;
    Ok(u32::from_le_bytes(v.try_into().unwrap()))
}
fn rd_str<'a>(b: &'a [u8], p: &mut usize) -> Result<&'a [u8], String> {
    let n = rd_u32(b, p)? as usize;
    let v = b.get(*p..*p + n).ok_or("paquete cortado")?;
    *p += n;
    Ok(v)
}
fn find_all(h: &[u8], n: &[u8]) -> Vec<usize> {
    let mut r = Vec::new();
    if n.is_empty() || h.len() < n.len() {
        return r;
    }
    let mut i = 0;
    while i + n.len() <= h.len() {
        if &h[i..i + n.len()] == n {
            r.push(i);
            i += n.len();
        } else {
            i += 1;
        }
    }
    r
}

/// Aplica un paquete entero o nada: si una orden no encaja, los scripts quedan como estaban.
pub fn apply(scripts: &mut Vec<Option<Box<Script>>>, data: &[u8]) -> Result<usize, String> {
    if !data.starts_with(b"RPMOD1\n") {
        return Err("no es un paquete RPMOD1".into());
    }
    let mut p = 7;
    let count = rd_u32(data, &mut p)?;
    let mut index: HashMap<Vec<u8>, usize> = HashMap::new();
    for (i, s) in scripts.iter().enumerate() {
        if let Some(s) = s {
            index.insert(s.name.0.to_vec(), i);
        }
    }
    // cambios pendientes: nombre -> texto
    let mut work: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
    let mut order: Vec<Vec<u8>> = Vec::new();
    for _ in 0..count {
        let op = *data.get(p).ok_or("paquete cortado")?;
        p += 1;
        let name = rd_str(data, &mut p)?.to_vec();
        let cur = match work.get(&name) {
            Some(t) => Some(t.clone()),
            None => index.get(&name).and_then(|&i| scripts[i].as_ref()).map(|s| s.source.0.to_vec()),
        };
        let new = match op {
            b'N' => rd_str(data, &mut p)?.to_vec(),
            b'P' | b'A' => {
                let t = rd_str(data, &mut p)?;
                let c = cur.ok_or_else(|| format!("falta el script {}", String::from_utf8_lossy(&name)))?;
                if op == b'P' { [t, &c].concat() } else { [&c, t].concat() }
            },
            b'R' => {
                let a = rd_str(data, &mut p)?;
                let r = rd_str(data, &mut p)?;
                let k = rd_u32(data, &mut p)? as usize;
                let c = cur.ok_or_else(|| format!("falta el script {}", String::from_utf8_lossy(&name)))?;
                let pos = find_all(&c, a);
                if pos.len() != k {
                    return Err(format!(
                        "el script {} no encaja (esperaba {} y hay {})",
                        String::from_utf8_lossy(&name),
                        k,
                        pos.len()
                    ));
                }
                let mut o = Vec::with_capacity(c.len() + k * r.len());
                let mut last = 0;
                for q in pos {
                    o.extend_from_slice(&c[last..q]);
                    o.extend_from_slice(r);
                    last = q + a.len();
                }
                o.extend_from_slice(&c[last..]);
                o
            },
            _ => return Err(format!("orden desconocida {}", op)),
        };
        if !work.contains_key(&name) {
            order.push(name.clone());
        }
        work.insert(name, new);
    }
    let n = order.len();
    for name in order {
        let src = work.remove(&name).unwrap();
        match index.get(&name) {
            Some(&i) => {
                if let Some(s) = scripts[i].as_mut() {
                    s.source = PascalString(src.into_boxed_slice());
                }
            },
            None => {
                scripts.push(Some(Box::new(Script {
                    name: PascalString(name.into_boxed_slice()),
                    source: PascalString(src.into_boxed_slice()),
                })))
            },
        }
    }
    Ok(n)
}
