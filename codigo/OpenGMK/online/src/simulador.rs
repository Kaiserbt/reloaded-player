//! Una conexión mala a propósito, para probar: se pone entre el juego y el servidor.

use crate::protocolo::al_azar;
use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Red {
    /// Retraso de ida; la vuelta tarda lo mismo.
    pub retraso: Duration,
    /// De cada mil envíos, cuántos se pierden. En una conexión TCP un envío perdido se repite:
    /// se nota como un parón de todo lo que viene detrás, que es lo que se imita aquí.
    pub perdidas_por_mil: u16,
    pub repetir: Duration,
}

pub struct Simulador {
    pub direccion: SocketAddr,
    abiertas: Arc<Mutex<Vec<TcpStream>>>,
}

impl Simulador {
    pub fn abrir(servidor: SocketAddr, red: Red) -> io::Result<Self> {
        let puerta = TcpListener::bind("127.0.0.1:0")?;
        let direccion = puerta.local_addr()?;
        let abiertas = Arc::new(Mutex::new(Vec::new()));
        let lista = abiertas.clone();
        thread::spawn(move || {
            for a in puerta.incoming().flatten() {
                let Ok(b) = TcpStream::connect(servidor) else { continue };
                let _ = (a.set_nodelay(true), b.set_nodelay(true));
                if let (Ok(a2), Ok(b2), Ok(a3), Ok(b3)) = (a.try_clone(), b.try_clone(), a.try_clone(), b.try_clone()) {
                    lista.lock().unwrap().extend([a3, b3]);
                    pasar(a, b, red);
                    pasar(b2, a2, red);
                }
            }
        });
        Ok(Self { direccion, abiertas })
    }

    /// Corta de golpe todas las conexiones, como si se cayera el wifi un momento.
    pub fn cortar(&self) {
        for s in self.abiertas.lock().unwrap().drain(..) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn pasar(mut de: TcpStream, mut a: TcpStream, red: Red) {
    let (tx, rx) = mpsc::channel::<(Instant, Vec<u8>)>();
    thread::spawn(move || {
        for (cuando, datos) in rx {
            thread::sleep(cuando.saturating_duration_since(Instant::now()));
            if a.write_all(&datos).is_err() {
                break;
            }
        }
        let _ = a.shutdown(Shutdown::Both);
    });
    thread::spawn(move || {
        let mut b = [0; 16 * 1024];
        while let Ok(n @ 1..) = de.read(&mut b) {
            let perdido = u16::from_le_bytes(al_azar()) % 1000 < red.perdidas_por_mil;
            let extra = if perdido { red.repetir } else { Duration::ZERO };
            if tx.send((Instant::now() + red.retraso + extra, b[..n].to_vec())).is_err() {
                break;
            }
        }
    });
}
