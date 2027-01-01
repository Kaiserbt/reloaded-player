//! La parte del juego: vive en un hilo propio, así que las pausas y diálogos del juego no la cortan.

use crate::{
    canal::{self, Escritor, Lector},
    protocolo::*,
};
use ed25519_dalek::{Signer, SigningKey};
use std::{
    collections::VecDeque,
    fs, io,
    net::{Shutdown, TcpStream, ToSocketAddrs},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const CADA_PING: Duration = Duration::from_millis(500);
const SILENCIO: Duration = Duration::from_secs(5);

/// La cuenta del jugador: un archivo secreto que nunca sale de su PC. Si lo pierde, pierde la cuenta.
#[derive(Clone)]
pub struct Identidad(SigningKey);

impl Identidad {
    pub fn nueva() -> Self {
        Self(SigningKey::from_bytes(&al_azar()))
    }

    /// Lee la identidad de ese archivo o la crea si no existe.
    pub fn de_archivo(ruta: &Path) -> io::Result<Self> {
        match fs::read(ruta) {
            Ok(b) => {
                let b: Clave = b.try_into().map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "archivo de cuenta dañado"))?;
                Ok(Self(SigningKey::from_bytes(&b)))
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let yo = Self::nueva();
                if let Some(d) = ruta.parent() {
                    fs::create_dir_all(d)?;
                }
                // create_new: dos juegos a la vez no se pisan la cuenta
                io::Write::write_all(&mut fs::File::create_new(ruta)?, &yo.0.to_bytes())?;
                Ok(yo)
            },
            Err(e) => Err(e),
        }
    }
}

pub struct Ajustes {
    pub direccion: String,
    /// Clave del servidor: con ella no se puede poner otro en su lugar.
    pub servidor: Option<Clave>,
    pub nombre: String,
    pub version_mod: String,
    pub identidad: Identidad,
    /// Si está, no empieza a conectar hasta que valga verdadero.
    pub cuando: Option<Arc<AtomicBool>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    /// Si no es `reanudada`, es una sesión nueva: sin sala y sin lo que quedara por enviar.
    Conectado { id: u32, admin: bool, reanudada: bool },
    /// Se cortó; el cliente ya está intentando volver.
    Cortado(String),
    /// El servidor no lo quiere: no se vuelve a intentar.
    Rechazado(String),
    Salas(Vec<InfoSala>),
    Sala(Option<InfoSala>),
    Datos { de: u32, datos: Vec<u8> },
    Aviso(String),
    Respuesta(String),
}

enum Tarea {
    Datos(Vec<u8>),
    Mensaje(DelJuego),
    Caida(u64, String),
    Cortar,
}

#[derive(Default)]
struct Comun {
    /// Ida y vuelta en microsegundos: la última y la media reciente.
    ultima: AtomicU32,
    media: AtomicU32,
    /// Último mensaje de datos recibido del servidor, y último nuestro que él confirmó.
    recibido: AtomicU64,
    confirmado: AtomicU64,
    fin: AtomicBool,
}

pub struct Cliente {
    tareas: Sender<Tarea>,
    eventos: Mutex<Receiver<Evento>>,
    comun: Arc<Comun>,
}

impl Cliente {
    pub fn conectar(ajustes: Ajustes) -> Self {
        let (tareas, rx) = mpsc::channel();
        let (tx, eventos) = mpsc::channel();
        let comun = Arc::new(Comun::default());
        let hilo = Hilo { ajustes, comun: comun.clone(), tareas: rx, avisar: tareas.clone(), eventos: tx };
        thread::spawn(move || hilo.correr());
        Self { tareas, eventos: Mutex::new(eventos), comun }
    }

    /// Envía datos a los demás de la sala, en orden y sin perder ninguno aunque haya un corte.
    pub fn enviar(&self, datos: Vec<u8>) -> bool {
        datos.len() <= MAX_DATOS && self.tareas.send(Tarea::Datos(datos)).is_ok()
    }

    pub fn crear_sala(&self, nombre: &str) {
        self.mensaje(DelJuego::Crear(nombre.into()));
    }

    pub fn entrar(&self, sala: u32) {
        self.mensaje(DelJuego::Entrar(sala));
    }

    pub fn crear_privada(&self) {
        self.mensaje(DelJuego::CrearPrivada);
    }

    pub fn entrar_con(&self, codigo: &str) {
        self.mensaje(DelJuego::EntrarCon(codigo.into()));
    }

    pub fn salir(&self) {
        self.mensaje(DelJuego::Salir);
    }

    pub fn pedir_salas(&self) {
        self.mensaje(DelJuego::PedirSalas);
    }

    pub fn orden(&self, texto: &str) {
        self.mensaje(DelJuego::Orden(texto.into()));
    }

    fn mensaje(&self, m: DelJuego) {
        let _ = self.tareas.send(Tarea::Mensaje(m));
    }

    /// Lo siguiente que haya pasado, sin esperar.
    pub fn evento(&self) -> Option<Evento> {
        self.eventos.lock().ok()?.try_recv().ok()
    }

    pub fn esperar(&self, cuanto: Duration) -> Option<Evento> {
        self.eventos.lock().ok()?.recv_timeout(cuanto).ok()
    }

    /// Ida y vuelta al servidor en milisegundos: la última y la media reciente.
    pub fn latencia(&self) -> (f64, f64) {
        let ms = |v: &AtomicU32| v.load(Ordering::Relaxed) as f64 / 1000.0;
        (ms(&self.comun.ultima), ms(&self.comun.media))
    }

    /// Deja la sala y cierra, sin que el juego espere a que se envíe.
    pub fn despedirse(self) {
        self.salir();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(self);
        });
    }

    /// Corta la conexión a propósito, para probar que vuelve.
    pub fn cortar(&self) {
        let _ = self.tareas.send(Tarea::Cortar);
    }
}

impl Drop for Cliente {
    fn drop(&mut self) {
        self.comun.fin.store(true, Ordering::Relaxed);
        self.cortar();
    }
}

struct Hilo {
    ajustes: Ajustes,
    comun: Arc<Comun>,
    tareas: Receiver<Tarea>,
    avisar: Sender<Tarea>,
    eventos: Sender<Evento>,
}

enum Fin {
    Reintentar(String),
    Definitivo(String),
}

impl From<io::Error> for Fin {
    fn from(e: io::Error) -> Self {
        Self::Reintentar(e.to_string())
    }
}

impl Hilo {
    fn correr(self) {
        let (mut sesion, mut conexion) = (0, 0);
        let mut siguiente = 1;
        let mut pendientes: VecDeque<(u64, Vec<u8>)> = VecDeque::new();
        let mut espera = Duration::from_millis(250);
        let mut avisado = false;
        let ya = |c: &Arc<AtomicBool>| c.load(Ordering::Relaxed) || self.comun.fin.load(Ordering::Relaxed);
        while !self.ajustes.cuando.as_ref().map_or(true, ya) {
            thread::sleep(Duration::from_millis(20));
        }
        while !self.comun.fin.load(Ordering::Relaxed) {
            conexion += 1;
            let antes = Instant::now();
            let fin = self.una_conexion(conexion, &mut sesion, &mut siguiente, &mut pendientes, &mut avisado);
            if self.comun.fin.load(Ordering::Relaxed) {
                break;
            }
            match fin {
                Fin::Definitivo(m) => {
                    let _ = self.eventos.send(Evento::Rechazado(m));
                    break;
                },
                Fin::Reintentar(m) => {
                    if !std::mem::replace(&mut avisado, true) {
                        let _ = self.eventos.send(Evento::Cortado(m));
                    }
                },
            }
            espera = if antes.elapsed() > Duration::from_secs(10) { Duration::from_millis(250) } else { espera };
            thread::sleep(espera);
            espera = (espera * 2).min(Duration::from_secs(4));
        }
    }

    fn una_conexion(
        &self,
        conexion: u64,
        sesion: &mut u64,
        siguiente: &mut u64,
        pendientes: &mut VecDeque<(u64, Vec<u8>)>,
        avisado: &mut bool,
    ) -> Fin {
        match self.intentar(conexion, sesion, siguiente, pendientes, avisado) {
            Ok(f) => f,
            Err(f) => f,
        }
    }

    fn intentar(
        &self,
        conexion: u64,
        sesion: &mut u64,
        siguiente: &mut u64,
        pendientes: &mut VecDeque<(u64, Vec<u8>)>,
        avisado: &mut bool,
    ) -> Result<Fin, Fin> {
        let donde: Vec<_> = self.ajustes.direccion.to_socket_addrs()?.collect();
        let mut s = Err(io::Error::new(io::ErrorKind::NotFound, "dirección sin resolver"));
        for d in donde {
            s = TcpStream::connect_timeout(&d, SILENCIO);
            if s.is_ok() {
                break;
            }
        }
        let s = s?;
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(SILENCIO))?;
        s.set_write_timeout(Some(SILENCIO))?;
        let clave = self.ajustes.identidad.0.verifying_key().to_bytes();
        let canal = canal::llamar(s.try_clone()?, self.ajustes.servidor.as_ref())?;
        let (mut lector, mut escritor) = (canal.lector, canal.escritor);
        escribir(&mut escritor, &DelJuego::Hola {
            protocolo: PROTOCOLO,
            version_mod: self.ajustes.version_mod.clone(),
            nombre: self.ajustes.nombre.clone(),
            clave,
            sesion: *sesion,
            recibido: self.comun.recibido.load(Ordering::Relaxed),
        })?;
        let rechazo = |motivo, definitivo| if definitivo { Fin::Definitivo(motivo) } else { Fin::Reintentar(motivo) };
        match leer(&mut lector)? {
            DelServidor::Reto(reto) => {
                let f = self.ajustes.identidad.0.sign(&texto_a_firmar(&reto, &clave, &canal.huella));
                escribir(&mut escritor, &DelJuego::Firma(f.to_bytes().to_vec()))?;
            },
            DelServidor::Rechazo { motivo, definitivo } => return Err(rechazo(motivo, definitivo)),
            _ => return Err(Fin::Reintentar("respuesta inesperada".into())),
        }
        match leer(&mut lector)? {
            DelServidor::Bienvenida { id, admin, sesion: nueva, reanudada, recibido } => {
                if reanudada {
                    self.comun.confirmado.store(recibido, Ordering::Relaxed);
                } else {
                    pendientes.clear();
                    *siguiente = 1;
                    self.comun.recibido.store(0, Ordering::Relaxed);
                    self.comun.confirmado.store(0, Ordering::Relaxed);
                }
                *sesion = nueva;
                *avisado = false;
                let _ = self.eventos.send(Evento::Conectado { id, admin, reanudada });
            },
            DelServidor::Rechazo { motivo, definitivo } => return Err(rechazo(motivo, definitivo)),
            _ => return Err(Fin::Reintentar("respuesta inesperada".into())),
        }

        let inicio = Instant::now();
        let (comun, eventos, avisar) = (self.comun.clone(), self.eventos.clone(), self.avisar.clone());
        let definitivo = Arc::new(Mutex::new(None));
        let d = definitivo.clone();
        let lector = thread::spawn(move || {
            let m = escuchar(lector, inicio, &comun, &eventos, &d);
            let _ = avisar.send(Tarea::Caida(conexion, m));
        });
        let motivo = self.escribir_hasta_caer(&mut escritor, conexion, inicio, siguiente, pendientes);
        let _ = s.shutdown(Shutdown::Both);
        let _ = lector.join();
        let d = definitivo.lock().ok().and_then(|mut d| d.take());
        Ok(d.map_or(Fin::Reintentar(motivo), Fin::Definitivo))
    }

    fn escribir_hasta_caer(
        &self,
        s: &mut Escritor,
        conexion: u64,
        inicio: Instant,
        siguiente: &mut u64,
        pendientes: &mut VecDeque<(u64, Vec<u8>)>,
    ) -> String {
        let quitar = |p: &mut VecDeque<(u64, Vec<u8>)>| {
            let c = self.comun.confirmado.load(Ordering::Relaxed);
            while p.front().is_some_and(|p| p.0 <= c) {
                p.pop_front();
            }
        };
        quitar(pendientes);
        for (seq, datos) in pendientes.iter() {
            if let Err(e) = escribir(s, &DelJuego::Datos { seq: *seq, datos: datos.clone() }) {
                return e.to_string();
            }
        }
        let mut ping = Instant::now();
        loop {
            if Instant::now() >= ping {
                ping = Instant::now() + CADA_PING;
                quitar(pendientes);
                let m = DelJuego::Ping {
                    marca: inicio.elapsed().as_micros() as u64,
                    recibido: self.comun.recibido.load(Ordering::Relaxed),
                };
                if let Err(e) = escribir(s, &m) {
                    return e.to_string();
                }
            }
            let r = match self.tareas.recv_timeout(ping.saturating_duration_since(Instant::now())) {
                Ok(Tarea::Datos(datos)) => {
                    let seq = *siguiente;
                    *siguiente += 1;
                    let r = escribir(s, &DelJuego::Datos { seq, datos: datos.clone() });
                    pendientes.push_back((seq, datos));
                    r
                },
                Ok(Tarea::Mensaje(m)) => escribir(s, &m),
                Ok(Tarea::Caida(c, m)) if c == conexion => return m,
                Ok(Tarea::Caida(..)) | Err(RecvTimeoutError::Timeout) => Ok(()),
                Ok(Tarea::Cortar) => return "corte de prueba".into(),
                Err(RecvTimeoutError::Disconnected) => return "cerrado".into(),
            };
            if let Err(e) = r {
                return e.to_string();
            }
        }
    }
}

fn escribir(s: &mut Escritor, m: &DelJuego) -> io::Result<()> {
    s.enviar(&empaquetar(m)?)
}

fn leer(s: &mut Lector) -> io::Result<DelServidor> {
    abrir(&s.recibir()?)
}

fn escuchar(
    mut s: Lector,
    inicio: Instant,
    comun: &Comun,
    eventos: &Sender<Evento>,
    definitivo: &Mutex<Option<String>>,
) -> String {
    let mut primera = true;
    loop {
        let e = match leer(&mut s) {
            Err(e) => return e.to_string(),
            Ok(DelServidor::Pong { marca, recibido }) => {
                let v = (inicio.elapsed().as_micros() as u64).saturating_sub(marca).min(u32::MAX as u64) as u32;
                let m = comun.media.load(Ordering::Relaxed);
                comun.ultima.store(v, Ordering::Relaxed);
                comun.media.store(if primera { v } else if v < m { m - (m - v) / 3 } else { m + (v - m) / 8 }, Ordering::Relaxed);
                primera = false;
                comun.confirmado.store(recibido, Ordering::Relaxed);
                continue;
            },
            Ok(DelServidor::Datos { seq, de, datos }) => {
                let r = comun.recibido.load(Ordering::Relaxed);
                if seq <= r {
                    continue;
                }
                if seq != r + 1 {
                    return "falta un mensaje".into();
                }
                comun.recibido.store(seq, Ordering::Relaxed);
                Evento::Datos { de, datos }
            },
            Ok(DelServidor::Rechazo { motivo, definitivo: d }) => {
                if d {
                    if let Ok(mut x) = definitivo.lock() {
                        *x = Some(motivo.clone());
                    }
                }
                return motivo;
            },
            Ok(DelServidor::Salas(l)) => Evento::Salas(l),
            Ok(DelServidor::Sala(x)) => Evento::Sala(x),
            Ok(DelServidor::Aviso(t)) => Evento::Aviso(t),
            Ok(DelServidor::Respuesta(t)) => Evento::Respuesta(t),
            Ok(DelServidor::Reto(_) | DelServidor::Bienvenida { .. }) => return "mensaje inesperado".into(),
        };
        let _ = eventos.send(e);
    }
}
