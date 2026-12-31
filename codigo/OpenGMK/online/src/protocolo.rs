//! Mensajes entre el juego y el servidor, en bincode. Los cifra y los envía `canal`.

use bincode::Options;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io;

pub const PROTOCOLO: u16 = 2;
/// Lo más grande que puede ser un mensaje entero y lo que envía un jugador dentro de él.
pub const MAX_MENSAJE: usize = 64 * 1024;
pub const MAX_DATOS: usize = 60 * 1024;
/// Por ahora la historia se juega de dos en dos. El servidor admite más con solo cambiar esto.
pub const MAX_JUGADORES: usize = 2;
/// Mensajes enviados que el otro lado todavía no confirmó; si se pasa, la sesión se da por perdida.
pub const MAX_PENDIENTES: usize = 4096;

pub type Clave = [u8; 32];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DelJuego {
    /// `sesion` y `recibido` sirven para seguir donde estaba tras un corte (0 = empezar de cero).
    Hola { protocolo: u16, version_mod: String, nombre: String, clave: Clave, sesion: u64, recibido: u64 },
    /// Demuestra que la cuenta es suya sin enviar ningún secreto.
    Firma(Vec<u8>),
    Ping { marca: u64, recibido: u64 },
    PedirSalas,
    Crear(String),
    /// Con 0, la primera sala con sitio; si no hay, crea una.
    Entrar(u32),
    /// Una sala que no sale en las listas: solo entra quien tenga su código.
    CrearPrivada,
    EntrarCon(String),
    Salir,
    Datos { seq: u64, datos: Vec<u8> },
    /// Orden de administrador, igual que en la ventana del servidor.
    Orden(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DelServidor {
    Reto(Clave),
    Bienvenida { id: u32, admin: bool, sesion: u64, reanudada: bool, recibido: u64 },
    /// El servidor cierra la conexión. Si es `definitivo`, no hay que volver a intentarlo.
    Rechazo { motivo: String, definitivo: bool },
    Pong { marca: u64, recibido: u64 },
    Salas(Vec<InfoSala>),
    /// La sala en la que está el jugador, cada vez que cambia. `None` = en ninguna.
    Sala(Option<InfoSala>),
    Datos { seq: u64, de: u32, datos: Vec<u8> },
    Aviso(String),
    Respuesta(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfoSala {
    pub id: u32,
    pub nombre: String,
    pub anfitrion: u32,
    pub jugadores: Vec<InfoJugador>,
    /// Vacío si no es privada. Solo lo reciben los de dentro.
    pub codigo: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfoJugador {
    pub id: u32,
    pub nombre: String,
    pub conectado: bool,
}

fn opciones() -> impl Options {
    bincode::DefaultOptions::new().with_limit(MAX_MENSAJE as u64)
}

pub fn empaquetar<T: Serialize>(mensaje: &T) -> io::Result<Vec<u8>> {
    opciones().serialize(mensaje).map_err(io::Error::other)
}

pub fn abrir<T: DeserializeOwned>(cuerpo: &[u8]) -> io::Result<T> {
    opciones().deserialize(cuerpo).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Lo que firma el juego para entrar: el reto y la huella de la conexión.
pub fn texto_a_firmar(reto: &Clave, clave: &Clave, huella: &Clave) -> Vec<u8> {
    [b"reloaded-online-2".as_slice(), reto, clave, huella].concat()
}

pub fn al_azar<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::getrandom(&mut b).expect("el sistema no da números al azar");
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let m = DelJuego::Datos { seq: 7, datos: vec![1, 2, 3] };
        assert_eq!(abrir::<DelJuego>(&empaquetar(&m).unwrap()).unwrap(), m);
    }

    #[test]
    fn cabe_el_mayor_y_no_mas() {
        assert!(empaquetar(&DelServidor::Datos { seq: u64::MAX, de: u32::MAX, datos: vec![0; MAX_DATOS] }).is_ok());
        assert!(empaquetar(&DelJuego::Datos { seq: 1, datos: vec![0; MAX_MENSAJE] }).is_err());
    }

    #[test]
    fn basura_no_rompe() {
        assert!(abrir::<DelJuego>(&[255u8; 40]).is_err());
        assert!(abrir::<DelJuego>(&[200, 200, 200]).is_err());
        assert!(abrir::<DelJuego>(&[]).is_err());
        // un texto que dice medir muchísimo no reserva esa memoria
        assert!(abrir::<DelJuego>(&[4u8, 253, 255, 255, 255, 255]).is_err());
    }
}
