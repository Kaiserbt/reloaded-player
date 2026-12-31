//! El código de una partida en la red de casa: 8 letras y números que llevan dentro la dirección
//! del PC que la creó. No es una contraseña: solo dice adónde conectarse.
//!
//! El de una partida por internet se ve igual, pero es al azar y solo lo conoce el servidor. Los dos
//! se distinguen porque el de internet nunca cumple el control del otro.
//!
//! Para unirse directo por internet (`directo`) cada jugador da el suyo, de 12: su dirección pública, de
//! quién es y unos números al azar.

use crate::protocolo::al_azar;
use std::net::{Ipv4Addr, SocketAddrV4};

/// Puertos que se prueban al crear una partida: puede haber otro juego usando el primero.
pub const PUERTO: u16 = 27965;
pub const PUERTOS: u16 = 16;

/// Sin I, L, O ni U: se confunden al copiarlas a mano.
const LETRAS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Descubre una letra mal copiada en 15 de cada 16 casos.
fn control(v: u64) -> u64 {
    control_de(v, 9)
}

fn control_de(v: u64, cuartetos: u32) -> u64 {
    (0..cuartetos).fold(5, |c, i| (c * 3 + (v >> (i * 4) & 15)) ^ (c >> 2)) & 15
}

pub fn de_direccion(d: SocketAddrV4) -> Option<String> {
    let puerto = d.port().checked_sub(PUERTO).filter(|p| *p < PUERTOS)?;
    let v = u64::from(u32::from(*d.ip())) << 4 | u64::from(puerto);
    Some(texto(v << 4 | control(v)))
}

/// El código de un jugador para unirse directo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Directo {
    pub direccion: SocketAddrV4,
    pub anfitrion: bool,
    /// De 0 a 127.
    pub azar: u8,
}

impl Directo {
    pub fn numero(&self) -> u64 {
        let v = u64::from(u32::from(*self.direccion.ip())) << 16 | u64::from(self.direccion.port());
        let v = v << 8 | u64::from(self.azar & 127) << 1 | u64::from(self.anfitrion);
        v << 4 | control_de(v, 14)
    }

    pub fn texto(&self) -> String {
        let t = letras(self.numero(), 12);
        format!("{}-{}-{}", &t[..4], &t[4..8], &t[8..])
    }

    pub fn leer(codigo: &str) -> Option<Self> {
        valor(codigo, 12).and_then(Self::de_numero)
    }

    pub fn de_numero(v: u64) -> Option<Self> {
        let (v, c) = (v >> 4, v & 15);
        let direccion = SocketAddrV4::new(Ipv4Addr::from((v >> 24) as u32), (v >> 8) as u16);
        (c == control_de(v, 14) && direccion.port() != 0)
            .then_some(Self { direccion, anfitrion: v & 1 != 0, azar: (v >> 1 & 127) as u8 })
    }
}

fn letras(v: u64, cuantas: u32) -> String {
    (0..cuantas).rev().map(|i| LETRAS[(v >> (i * 5) & 31) as usize] as char).collect()
}

fn texto(v: u64) -> String {
    let t = letras(v, 8);
    format!("{}-{}", &t[..4], &t[4..])
}

/// Un código al azar para una partida por internet.
pub fn de_sala() -> String {
    loop {
        let v = u64::from_le_bytes(al_azar()) >> 24;
        if v & 15 != control(v >> 4) {
            return texto(v);
        }
    }
}

/// El código bien escrito, si puede ser uno.
pub fn limpio(codigo: &str) -> Option<String> {
    valor(codigo, 8).map(texto)
}

fn valor(codigo: &str, letras: u32) -> Option<u64> {
    let (mut v, mut n) = (0u64, 0);
    for c in codigo.bytes().filter(|c| !matches!(c, b'-' | b' ')) {
        let c = match c.to_ascii_uppercase() {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            c => c,
        };
        v = v << 5 | LETRAS.iter().position(|l| *l == c)? as u64;
        n += 1;
        if n > letras {
            return None;
        }
    }
    (n == letras).then_some(v)
}

pub fn a_direccion(codigo: &str) -> Option<SocketAddrV4> {
    let v = valor(codigo, 8)?;
    let (resto, c) = (v >> 4, v & 15);
    (c == control(resto))
        .then(|| SocketAddrV4::new(Ipv4Addr::from((resto >> 4) as u32), PUERTO + (resto & 15) as u16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        for ip in [[192, 168, 1, 37], [10, 0, 0, 2], [127, 0, 0, 1], [255, 255, 255, 255], [0, 0, 0, 0]] {
            for p in 0..PUERTOS {
                let d = SocketAddrV4::new(ip.into(), PUERTO + p);
                let c = de_direccion(d).unwrap();
                assert_eq!((c.len(), a_direccion(&c), a_direccion(&c.to_lowercase().replace('-', ""))), (9, Some(d), Some(d)));
            }
        }
        assert_eq!(de_direccion(SocketAddrV4::new([10, 0, 0, 2].into(), 80)), None);
    }

    #[test]
    fn los_de_internet_no_se_confunden() {
        for _ in 0..2000 {
            let c = de_sala();
            assert_eq!((c.len(), a_direccion(&c)), (9, None));
            assert_eq!(limpio(&c.to_lowercase().replace('-', "")), Some(c));
        }
        assert_eq!(limpio("0000-000"), None);
    }

    #[test]
    fn los_directos() {
        for (ip, puerto) in [([200, 1, 2, 3], 1), ([255, 255, 255, 255], 65535), ([0, 0, 0, 1], 40000)] {
            for (anfitrion, azar) in [(true, 127), (false, 0), (true, 5)] {
                let d = Directo { direccion: SocketAddrV4::new(ip.into(), puerto), anfitrion, azar };
                let c = d.texto();
                assert_eq!((c.len(), Directo::leer(&c), Directo::leer(&c.to_lowercase().replace('-', " "))), (14, Some(d), Some(d)));
                assert_eq!((a_direccion(&c), limpio(&c), Directo::leer(&c[..9])), (None, None, None));
            }
        }
    }

    #[test]
    fn mal_copiado() {
        for c in ["", "ABC", "????-????", "0000-00000", "ÑÑÑÑ-ÑÑÑÑ"] {
            assert_eq!(a_direccion(c), None, "{c}");
        }
        let bueno = de_direccion(SocketAddrV4::new([192, 168, 1, 37].into(), PUERTO)).unwrap();
        let (mut malos, mut pasan) = (0, 0);
        for i in (0..9).filter(|i| *i != 4) {
            for l in LETRAS.iter().filter(|l| **l != bueno.as_bytes()[i]) {
                let mut b = bueno.clone().into_bytes();
                b[i] = *l;
                malos += 1;
                pasan += usize::from(a_direccion(std::str::from_utf8(&b).unwrap()).is_some());
            }
        }
        assert!(pasan * 8 < malos, "{pasan} de {malos}");
    }
}
