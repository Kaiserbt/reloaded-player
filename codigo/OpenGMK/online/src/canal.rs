//! La conexión cifrada: nadie en medio puede leer ni cambiar lo que pasa por ella.
//!
//! Cada conexión estrena claves (X25519), así que perder una cuenta no descubre lo ya enviado. El servidor
//! firma el saludo con su clave fija; quien conoce esa clave de antes sabe que no habla con otro. En una
//! partida de la red de casa no se conoce, y solo protege de quien escucha, no de quien suplanta.
//!
//! Cada mensaje: u32 con el tamaño y el mensaje cifrado (ChaCha20-Poly1305), con un contador como número único.

use crate::protocolo::{al_azar, Clave, MAX_MENSAJE};
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit, Nonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    net::TcpStream,
};

const SALUDO: &[u8; 8] = b"RPLAYER2";
const SELLO: usize = 16;

pub struct Lector {
    s: TcpStream,
    clave: ChaCha20Poly1305,
    cuenta: u64,
}

pub struct Escritor {
    s: TcpStream,
    clave: ChaCha20Poly1305,
    cuenta: u64,
}

pub struct Canal {
    pub lector: Lector,
    pub escritor: Escritor,
    /// Distinto en cada conexión e igual en los dos lados. El juego lo firma con su cuenta: esa firma no
    /// le sirve a nadie en otra conexión.
    pub huella: Clave,
}

fn malo(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m)
}

fn numero(cuenta: &mut u64) -> Nonce {
    let mut n = [0; 12];
    n[4..].copy_from_slice(&cuenta.to_le_bytes());
    *cuenta += 1;
    n.into()
}

impl Escritor {
    pub fn enviar(&mut self, cuerpo: &[u8]) -> io::Result<()> {
        let c = self.clave.encrypt(&numero(&mut self.cuenta), cuerpo).map_err(|_| malo("no se pudo cifrar"))?;
        let mut todo = Vec::with_capacity(c.len() + 4);
        todo.extend_from_slice(&(c.len() as u32).to_le_bytes());
        todo.extend_from_slice(&c);
        self.s.write_all(&todo)
    }
}

impl Lector {
    pub fn recibir(&mut self) -> io::Result<Vec<u8>> {
        let mut tam = [0; 4];
        self.s.read_exact(&mut tam)?;
        let tam = u32::from_le_bytes(tam) as usize;
        if tam > MAX_MENSAJE + SELLO {
            return Err(malo("mensaje demasiado grande"));
        }
        let mut c = vec![0; tam];
        self.s.read_exact(&mut c)?;
        self.clave.decrypt(&numero(&mut self.cuenta), &c[..]).map_err(|_| malo("mensaje alterado"))
    }
}

/// Las dos claves (del juego al servidor y al revés) y la huella.
fn claves(compartido: &MontgomeryPoint, saludos: &[&[u8]]) -> io::Result<[Clave; 3]> {
    if compartido.0 == [0; 32] {
        return Err(malo("saludo no válido"));
    }
    let una = |uso: &[u8]| {
        let mut h = Sha256::new();
        h.update(b"reloaded-online-2");
        h.update(uso);
        // la huella se firma y se envía: no puede llevar dentro el secreto
        if uso != b"huella" {
            h.update(compartido.0);
        }
        saludos.iter().for_each(|s| h.update(s));
        h.finalize().into()
    };
    Ok([una(b"subida"), una(b"bajada"), una(b"huella")])
}

fn armar(s: TcpStream, leer: Clave, escribir: Clave, huella: Clave) -> io::Result<Canal> {
    let s2 = s.try_clone()?;
    Ok(Canal {
        lector: Lector { s, clave: ChaCha20Poly1305::new(&leer.into()), cuenta: 0 },
        escritor: Escritor { s: s2, clave: ChaCha20Poly1305::new(&escribir.into()), cuenta: 0 },
        huella,
    })
}

fn a_firmar(juego: &[u8], servidor: &[u8]) -> Vec<u8> {
    [SALUDO, juego, servidor].concat()
}

/// El lado del juego. Con `servidor`, solo acepta al que tenga esa clave.
pub fn llamar(mut s: TcpStream, servidor: Option<&Clave>) -> io::Result<Canal> {
    let secreto: Clave = al_azar();
    let mio = MontgomeryPoint::mul_base_clamped(secreto).0;
    s.write_all(&[&SALUDO[..], &mio].concat())?;
    let mut r = [0; 128];
    s.read_exact(&mut r)?;
    let (suyo, resto) = r.split_at(32);
    let (fija, firma) = resto.split_at(32);
    let suyo: Clave = suyo.try_into().unwrap();
    let fija: Clave = fija.try_into().unwrap();
    if servidor.is_some_and(|c| *c != fija) {
        return Err(malo("no es el servidor que se esperaba"));
    }
    let bien = VerifyingKey::from_bytes(&fija).is_ok_and(|k| {
        Signature::from_slice(firma).is_ok_and(|f| k.verify_strict(&a_firmar(&mio, &suyo), &f).is_ok())
    });
    if !bien {
        return Err(malo("el servidor no se pudo comprobar"));
    }
    let [subida, bajada, huella] = claves(&MontgomeryPoint(suyo).mul_clamped(secreto), &[&mio, &suyo, &fija])?;
    armar(s, bajada, subida, huella)
}

/// El lado del servidor.
pub fn contestar(mut s: TcpStream, fija: &SigningKey) -> io::Result<Canal> {
    let mut r = [0; 40];
    s.read_exact(&mut r)?;
    if r[..8] != SALUDO[..] {
        return Err(malo("no habla como Reloaded Player"));
    }
    let suyo: Clave = r[8..].try_into().unwrap();
    let secreto: Clave = al_azar();
    let mio = MontgomeryPoint::mul_base_clamped(secreto).0;
    let publica = fija.verifying_key().to_bytes();
    let firma = fija.sign(&a_firmar(&suyo, &mio)).to_bytes();
    s.write_all(&[&mio[..], &publica, &firma].concat())?;
    let [subida, bajada, huella] = claves(&MontgomeryPoint(suyo).mul_clamped(secreto), &[&suyo, &mio, &publica])?;
    armar(s, subida, bajada, huella)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    fn par(fija: &SigningKey, espera: Option<Clave>) -> (io::Result<Canal>, io::Result<Canal>) {
        let p = TcpListener::bind("127.0.0.1:0").unwrap();
        let d = p.local_addr().unwrap();
        let h = thread::spawn(move || llamar(TcpStream::connect(d).unwrap(), espera.as_ref()));
        let s = contestar(p.accept().unwrap().0, fija);
        (h.join().unwrap(), s)
    }

    #[test]
    fn se_entienden_y_solo_con_el_servidor_esperado() {
        let fija = SigningKey::from_bytes(&al_azar());
        let (a, b) = par(&fija, Some(fija.verifying_key().to_bytes()));
        let (mut a, mut b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.huella, b.huella);
        for i in 0..3u8 {
            a.escritor.enviar(&[i; 100]).unwrap();
            assert_eq!(b.lector.recibir().unwrap(), [i; 100]);
            b.escritor.enviar(&vec![i; MAX_MENSAJE]).unwrap();
            assert_eq!(a.lector.recibir().unwrap(), vec![i; MAX_MENSAJE]);
        }
        assert!(par(&fija, Some([7; 32])).0.is_err());
    }

    #[test]
    fn no_viaja_en_claro_y_se_nota_si_se_cambia() {
        let fija = SigningKey::from_bytes(&al_azar());
        let (a, b) = par(&fija, None);
        let (mut a, mut b) = (a.unwrap(), b.unwrap());
        let texto = b"un mensaje que nadie debe leer";
        a.escritor.enviar(texto).unwrap();
        let mut c = vec![0; 4 + texto.len() + SELLO];
        b.lector.s.read_exact(&mut c).unwrap();
        assert!(!c.windows(7).any(|v| texto.windows(7).any(|t| t == v)));
        // cambiado, repetido o fuera de orden: no vale
        let mut cambiado = c[4..].to_vec();
        cambiado[3] ^= 1;
        assert!(b.lector.clave.decrypt(&numero(&mut 0), &cambiado[..]).is_err());
        assert!(b.lector.clave.decrypt(&numero(&mut 1), &c[4..]).is_err());
        assert_eq!(b.lector.clave.decrypt(&numero(&mut 0), &c[4..]).unwrap(), texto);
    }
}
