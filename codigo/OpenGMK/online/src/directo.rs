//! Dos juegos unidos directo por internet, sin un servidor en medio.
//!
//! Cada uno está detrás de su router, que solo deja entrar lo que responde a algo que salió. Por eso los dos
//! tienen que llamarse a la vez, cada uno a la dirección pública del otro: de ahí los dos códigos. Para saber
//! la suya, cada juego se la pregunta a un servidor público (STUN), que no ve nada de la partida.
//!
//! Sobre esos envíos sueltos (UDP) va un canal que ordena y repite lo perdido, y que por dentro lleva la misma
//! conexión de siempre: el cliente y el servidor del juego se hablan como si estuvieran en el mismo PC. Va
//! cifrada por ellos (`canal`); la marca de cada envío solo descarta lo que no viene del compañero.
//!
//! Muchas veces basta el código del anfitrión: dentro de la misma casa, si su router abre el puerto cuando se le pide
//! (`router`) o si no mira quién llama. El invitado le dice el suyo en el primer envío (`SALUDO`).
//!
//! No sirve si el router o el proveedor usan un puerto distinto para cada destino (`Estado::Dificil`).

use crate::{
    codigo::{self, Directo as Codigo},
    protocolo::al_azar,
    router::{Puerto, RENOVAR},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Condvar, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const STUN: [&str; 3] = ["stun.l.google.com:19302", "stun.cloudflare.com:3478", "stun.nextcloud.com:3478"];
const GALLETA: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
/// Sin respuesta en este tiempo, no hay internet.
const SIN_RESPUESTA: Duration = Duration::from_secs(8);
/// Cada cuánto se vuelve a preguntar mientras se espera: el router olvida un puerto sin uso en unos 30 s.
const REPASO: Duration = Duration::from_secs(8);
/// Sin oír al otro en este tiempo, se le vuelve a llamar por todos los caminos.
const PERDIDO: Duration = Duration::from_secs(3);

/// Lo que se espera al router antes de dar un código que quizá pida el del otro.
const ROUTER: Duration = Duration::from_secs(3);

/// Cabe en un solo envío en cualquier red.
const TROZO: usize = 1150;
const MAX_ESPERANDO: usize = 512;
/// Los trozos así de pequeños (teclas, avisos) van dos veces: si se pierde uno, no hay que esperar a repetirlo.
const PEQUENO: usize = 300;
const VENTANA_MIN: f64 = 48.0;
const VENTANA_MAX: f64 = 400.0;
/// Hasta dónde baja si los envíos hacen cola, y cuánta cola se admite, en milisegundos.
const VENTANA_COLA: f64 = 12.0;
const COLA: f64 = 80.0;

const LLAMADA: u8 = 0;
const DATOS: u8 = 1;
const ACUSE: u8 = 2;
/// El primer contacto con un solo código: el invitado dice el suyo, y el anfitrión sin compañero se anuncia en su casa.
const SALUDO: u8 = 3;
const DEL_ANFITRION: u8 = 0x80;
const CABEZA: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Estado {
    /// Averiguando la dirección pública: todavía no hay código.
    Buscando,
    SinInternet,
    /// Hay código; falta el del otro o que conteste.
    Esperando,
    /// Como `Esperando`, pero esta conexión cambia de puerto con cada destino: es probable que no se pueda.
    Dificil,
    Unido,
}

/// Una red mala a propósito, para probar.
#[derive(Clone, Copy)]
pub struct Prueba {
    pub ida: Duration,
    pub perdidas_por_mil: u16,
    /// Lo que cabe por segundo en cada sentido; lo demás hace cola. 0: sin límite.
    pub kbps: u16,
}

#[derive(Clone, Copy, Default)]
pub struct Opciones {
    /// Solo dentro de este PC y sin preguntar la dirección: para las pruebas.
    pub local: bool,
    pub prueba: Option<Prueba>,
}

struct Trozo {
    numero: u32,
    datos: Vec<u8>,
    enviado: Option<Instant>,
    /// La primera vez.
    primero: Option<Instant>,
    veces: u32,
    /// Cuántos enviados después ya llegaron.
    saltos: u32,
    llego: bool,
    /// Ya salió su segunda copia.
    copia: bool,
}

/// Una conexión del cliente con el servidor. Cada una nueva, tras un corte, sustituye a la anterior.
#[derive(Default)]
struct Conexion {
    /// 0: ninguna todavía. Las numera el invitado.
    numero: u32,
    local: Option<Sender<Vec<u8>>>,
    salida: VecDeque<Trozo>,
    siguiente: u32,
    esperado: u32,
    adelantados: BTreeMap<u32, Vec<u8>>,
    media: f64,
    variacion: f64,
    /// La que se le enseña al jugador.
    vista: f64,
    ventana: f64,
    umbral: f64,
    bajada: Option<Instant>,
    /// El último acuse con algo nuevo.
    avance: Option<Instant>,
    /// La ida y vuelta sin cola. Sube muy despacio, por si cambia el camino.
    minima: f64,
}

struct Interior {
    publica: Option<SocketAddrV4>,
    respuestas: Vec<(SocketAddr, SocketAddrV4)>,
    preguntas: Vec<[u8; 12]>,
    /// Por dónde deja entrar el router, cuando ya se le preguntó.
    router: Option<Option<SocketAddrV4>>,
    otro: Option<Codigo>,
    marca: [u8; 8],
    /// Por dónde contesta el otro, y cuándo se le oyó por última vez.
    par: Option<SocketAddr>,
    oido: Option<Instant>,
    llamado: Option<Instant>,
    conexion: Conexion,
}

struct Comun {
    anfitrion: bool,
    azar: u8,
    /// Puerto del servidor del juego (anfitrión).
    servidor: u16,
    socket: UdpSocket,
    op: Opciones,
    retrasados: Option<Sender<(Instant, SocketAddr, Vec<u8>)>>,
    inicio: Instant,
    interior: Mutex<Interior>,
    sitio: Condvar,
    unido: Arc<AtomicBool>,
    parar: AtomicBool,
}

pub struct Directo {
    comun: Arc<Comun>,
    /// Adónde se conecta el cliente del invitado.
    puerta: Option<SocketAddr>,
}

impl Directo {
    /// El lado de quien crea la partida: `servidor` es el puerto del suyo, en este PC.
    pub fn crear(servidor: u16, op: Opciones) -> io::Result<Self> {
        Self::abrir(true, servidor, None, op)
    }

    /// El lado de quien se une, con el código del anfitrión.
    pub fn unirse(anfitrion: Codigo, op: Opciones) -> io::Result<Self> {
        Self::abrir(false, 0, Some(anfitrion), op)
    }

    fn abrir(anfitrion: bool, servidor: u16, otro: Option<Codigo>, op: Opciones) -> io::Result<Self> {
        let ip = if op.local { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
        // en puertos conocidos, para encontrarse también dentro de una misma casa
        let socket = (codigo::PUERTO..codigo::PUERTO + codigo::PUERTOS)
            .find_map(|p| UdpSocket::bind((ip, p)).ok())
            .map_or_else(|| UdpSocket::bind((ip, 0)), Ok)?;
        socket.set_read_timeout(Some(Duration::from_millis(200)))?;
        socket.set_broadcast(!op.local)?;
        let publica = match socket.local_addr()? {
            SocketAddr::V4(d) if op.local => Some(d),
            _ => None,
        };
        let retrasados = match op.prueba {
            Some(p) => Some(retrasar(socket.try_clone()?, p)),
            None => None,
        };
        // el del invitado depende del código del anfitrión: si reabre el juego y su router le da el mismo puerto,
        // su código es el mismo y el anfitrión no tiene que volver a escribirlo
        let azar = match &otro {
            Some(o) => Sha256::digest(o.numero().to_le_bytes())[0],
            None => al_azar::<1>()[0],
        };
        // por lo mismo, sus conexiones siempre van a más
        let numero = if anfitrion { 0 } else { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32) };
        let comun = Arc::new(Comun {
            anfitrion,
            azar: azar & 127,
            servidor,
            socket,
            op,
            retrasados,
            inicio: Instant::now(),
            interior: Mutex::new(Interior {
                publica,
                respuestas: Vec::new(),
                preguntas: Vec::new(),
                router: if anfitrion && !op.local { None } else { Some(None) },
                otro: None,
                marca: [0; 8],
                par: None,
                oido: None,
                llamado: None,
                conexion: Conexion { numero, ..Default::default() },
            }),
            sitio: Condvar::new(),
            unido: Arc::default(),
            parar: AtomicBool::new(false),
        });
        if let Some(otro) = otro {
            comun.interior().otro = Some(otro);
            comun.marcar(&mut comun.interior());
        }
        let puerta = if anfitrion { None } else { Some(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?) };
        let direccion = puerta.as_ref().map(TcpListener::local_addr).transpose()?;
        let yo = Self { comun: comun.clone(), puerta: direccion };
        if let Some(puerta) = puerta {
            let c = comun.clone();
            thread::spawn(move || atender(&c, puerta));
        }
        if !op.local {
            let c = comun.clone();
            thread::spawn(move || preguntar(&c));
            if anfitrion {
                let c = comun.clone();
                thread::spawn(move || abrir_router(&c));
            }
        }
        let c = comun.clone();
        thread::spawn(move || recibir(&c));
        thread::spawn(move || {
            while !comun.parar.load(Ordering::Relaxed) {
                comun.repasar();
                thread::sleep(Duration::from_millis(10));
            }
        });
        Ok(yo)
    }

    /// El código que hay que darle al otro, cuando ya se sabe.
    pub fn codigo(&self) -> Option<String> {
        self.comun.codigo(&self.comun.interior()).map(|c| c.texto())
    }

    /// El anfitrión recibe el código de su compañero. Falso si no es de un invitado. Con otro distinto, se
    /// empieza de nuevo con ese.
    pub fn companero(&self, codigo: &str) -> bool {
        let Some(otro) = Codigo::leer(codigo).filter(|c| c.anfitrion != self.comun.anfitrion) else { return false };
        let mut i = self.comun.interior();
        if i.publica.is_none() {
            return false;
        }
        if i.otro != Some(otro) {
            self.comun.empezar(&mut i, otro);
        }
        true
    }

    /// Si ya tiene los dos códigos.
    pub fn completo(&self) -> bool {
        let i = self.comun.interior();
        i.publica.is_some() && i.otro.is_some()
    }

    pub fn estado(&self) -> Estado {
        let i = self.comun.interior();
        if self.comun.unido.load(Ordering::Relaxed) {
            return Estado::Unido;
        }
        let distintas = i.respuestas.iter().any(|a| i.respuestas.iter().any(|b| a.0 != b.0 && a.1 != b.1));
        match i.publica {
            None if self.comun.inicio.elapsed() > SIN_RESPUESTA => Estado::SinInternet,
            None => Estado::Buscando,
            Some(_) if distintas => Estado::Dificil,
            Some(_) => Estado::Esperando,
        }
    }

    /// Verdadero desde que los dos se oyen.
    pub fn unido(&self) -> Arc<AtomicBool> {
        self.comun.unido.clone()
    }

    /// Ida y vuelta entre los dos, en milisegundos; 0 si todavía no se sabe.
    pub fn vuelta(&self) -> f64 {
        self.comun.interior().conexion.vista
    }

    pub fn puerta(&self) -> Option<SocketAddr> {
        self.puerta
    }
}

impl Drop for Directo {
    fn drop(&mut self) {
        self.comun.parar.store(true, Ordering::Relaxed);
        self.comun.interior().conexion = Conexion::default();
        self.comun.sitio.notify_all();
        if let Some(p) = self.puerta {
            let _ = TcpStream::connect_timeout(&p, Duration::from_millis(200)); // la despierta
        }
    }
}

fn retrasar(s: UdpSocket, p: Prueba) -> Sender<(Instant, SocketAddr, Vec<u8>)> {
    let (tx, rx) = mpsc::channel::<(Instant, SocketAddr, Vec<u8>)>();
    thread::spawn(move || {
        let mut libre = Instant::now();
        for (salio, a, datos) in rx {
            if p.kbps > 0 {
                libre = libre.max(salio) + Duration::from_micros(datos.len() as u64 * 8000 / u64::from(p.kbps));
            }
            thread::sleep((libre.max(salio) + p.ida).saturating_duration_since(Instant::now()));
            let _ = s.send_to(&datos, a);
        }
    });
    tx
}

/// El cliente del juego se conecta aquí, cada vez que lo necesite.
fn atender(c: &Arc<Comun>, puerta: TcpListener) {
    for s in puerta.incoming() {
        if c.parar.load(Ordering::Relaxed) {
            return;
        }
        let Ok(s) = s else {
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        let mut i = c.interior();
        let numero = i.conexion.numero + 1;
        c.enchufar(&mut i, numero, s);
    }
}

/// Le pide al router que deje entrar al compañero, y al acabar lo cierra.
fn abrir_router(c: &Comun) {
    let puerto = c.socket.local_addr().ok().and_then(|d| Puerto::abrir(d.port()));
    c.interior().router = Some(puerto.as_ref().map(|p| p.fuera));
    let Some(puerto) = puerto else { return };
    let mut renovado = Instant::now();
    while !c.parar.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(200));
        if renovado.elapsed() > RENOVAR {
            renovado = Instant::now();
            puerto.renovar();
        }
    }
    puerto.cerrar();
}

/// Pregunta la dirección pública hasta que el otro conteste.
fn preguntar(c: &Comun) {
    // cada nombre se busca aparte: el primero que se encuentre ya sirve, sin esperar a los lentos
    let (tx, rx) = mpsc::channel();
    let buscar = |s: &'static str| {
        let tx = tx.clone();
        thread::spawn(move || {
            let _ = tx.send(s.to_socket_addrs().ok().and_then(|mut d| d.find(SocketAddr::is_ipv4)).ok_or(s));
        });
    };
    STUN.into_iter().for_each(buscar);
    let mut servidores: Vec<SocketAddr> = Vec::new();
    let mut perdidos: Vec<&'static str> = Vec::new();
    while !c.parar.load(Ordering::Relaxed) {
        perdidos.drain(..).for_each(buscar);
        let sabida = {
            let mut i = c.interior();
            let oye = i.oido.is_some_and(|t| t.elapsed() < PERDIDO);
            for s in servidores.iter().filter(|_| !oye) {
                let id: [u8; 12] = al_azar();
                if i.preguntas.len() >= 32 {
                    i.preguntas.remove(0);
                }
                i.preguntas.push(id);
                c.mandar(*s, &[&[0, 1, 0, 0][..], &GALLETA, &id].concat());
            }
            i.publica.is_some() && i.respuestas.len() > 1
        };
        let hasta = Instant::now() + if sabida { REPASO } else { Duration::from_millis(700) };
        while Instant::now() < hasta && !c.parar.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Ok(s)) => {
                    servidores.push(s);
                    break;
                },
                Ok(Err(s)) => perdidos.push(s),
                Err(_) => {},
            }
        }
    }
}

/// La dirección que dice una respuesta de STUN, y a qué pregunta contesta.
fn leer_stun(b: &[u8]) -> Option<([u8; 12], SocketAddrV4)> {
    if b.len() < 20 || b[..2] != [1, 1] || b[4..8] != GALLETA {
        return None;
    }
    let mut resto = &b[20..];
    while resto.len() >= 4 {
        let (tipo, largo) = (u16::from_be_bytes([resto[0], resto[1]]), u16::from_be_bytes([resto[2], resto[3]]) as usize);
        let v = resto.get(4..4 + largo)?;
        if tipo == 0x20 && largo == 8 && v[1] == 1 {
            let puerto = u16::from_be_bytes([v[2] ^ GALLETA[0], v[3] ^ GALLETA[1]]);
            let ip = Ipv4Addr::new(v[4] ^ GALLETA[0], v[5] ^ GALLETA[1], v[6] ^ GALLETA[2], v[7] ^ GALLETA[3]);
            return Some((b[8..20].try_into().ok()?, SocketAddrV4::new(ip, puerto)));
        }
        resto = resto.get(4 + (largo + 3) / 4 * 4..)?;
    }
    None
}

fn recibir(c: &Arc<Comun>) {
    let mut b = [0; 2048];
    while !c.parar.load(Ordering::Relaxed) {
        match c.socket.recv_from(&mut b) {
            Ok((n, de)) => c.llega(de, &b[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {},
            // Windows avisa así de que un envío anterior no llegó a nadie, y de los demasiado grandes
            Err(_) => thread::sleep(Duration::from_millis(1)),
        }
    }
}

impl Comun {
    fn interior(&self) -> MutexGuard<'_, Interior> {
        self.interior.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn codigo(&self, i: &Interior) -> Option<Codigo> {
        Some(Codigo { direccion: i.publica?, anfitrion: self.anfitrion, azar: self.azar })
    }

    /// La marca de los envíos de estos dos: solo la conoce quien tiene los dos códigos.
    fn marcar(&self, i: &mut Interior) {
        let (Some(mio), Some(otro)) = (self.codigo(i), i.otro) else { return };
        let (a, b) = if self.anfitrion { (mio, otro) } else { (otro, mio) };
        let mut h = Sha256::new();
        h.update(b"reloaded-directo-1");
        h.update(a.numero().to_le_bytes());
        h.update(b.numero().to_le_bytes());
        i.marca.copy_from_slice(&h.finalize()[..8]);
    }

    /// La del primer contacto: basta con el código del anfitrión.
    fn marca_de_saludo(&self, i: &Interior) -> Option<[u8; 8]> {
        let anfitrion = if self.anfitrion { self.codigo(i) } else { i.otro }?;
        let mut h = Sha256::new();
        h.update(b"reloaded-directo-saludo");
        h.update(anfitrion.numero().to_le_bytes());
        h.finalize()[..8].try_into().ok()
    }

    /// Con un compañero nuevo se empieza de cero.
    fn empezar(&self, i: &mut Interior, otro: Codigo) {
        self.unido.store(false, Ordering::Relaxed);
        (i.otro, i.par, i.oido, i.llamado) = (Some(otro), None, None, None);
        i.conexion = Conexion::default();
        self.marcar(i);
        self.sitio.notify_all();
    }

    fn saludo(&self, i: &Interior) -> Option<Vec<u8>> {
        let mut m = vec![b'R', SALUDO | if self.anfitrion { DEL_ANFITRION } else { 0 }];
        m.extend_from_slice(&self.marca_de_saludo(i)?);
        if !self.anfitrion {
            m.extend_from_slice(&self.codigo(i)?.numero().to_le_bytes());
        }
        Some(m)
    }

    fn saludado(&self, i: &mut Interior, de: SocketAddr, cuerpo: &[u8]) {
        if i.oido.is_some_and(|t| t.elapsed() < PERDIDO) {
            return;
        }
        if self.anfitrion {
            let numero = cuerpo.try_into().ok().map(u64::from_le_bytes);
            let Some(otro) = numero.and_then(Codigo::de_numero).filter(|o| !o.anfitrion) else { return };
            if i.otro == Some(otro) && i.par.is_some() {
                return;
            }
            if i.otro != Some(otro) {
                self.empezar(i, otro);
            }
        } else if i.par.is_some() {
            return;
        }
        // todavía no se le ha oído de verdad: solo es por dónde llamarle
        i.par = Some(de);
        self.llamar(i);
    }

    /// A toda la casa, y a los otros juegos de este equipo.
    fn a_la_casa(&self, m: &[u8]) {
        for ip in [Ipv4Addr::LOCALHOST, Ipv4Addr::BROADCAST] {
            (codigo::PUERTO..codigo::PUERTO + codigo::PUERTOS).for_each(|p| self.mandar((ip, p).into(), m));
        }
    }

    fn mandar(&self, a: SocketAddr, datos: &[u8]) {
        match (&self.retrasados, self.op.prueba) {
            (Some(tx), Some(p)) => {
                if u16::from_le_bytes(al_azar()) % 1000 >= p.perdidas_por_mil {
                    let _ = tx.send((Instant::now(), a, datos.to_vec()));
                }
            },
            _ => drop(self.socket.send_to(datos, a)),
        }
    }

    fn sobre(&self, i: &Interior, clase: u8) -> Vec<u8> {
        let mut m = vec![b'R', clase | if self.anfitrion { DEL_ANFITRION } else { 0 }];
        m.extend_from_slice(&i.marca);
        m
    }

    fn llega(self: &Arc<Self>, de: SocketAddr, m: &[u8]) {
        let mut i = self.interior();
        if let Some((id, d)) = leer_stun(m) {
            if i.preguntas.contains(&id) {
                i.respuestas.retain(|r| r.0 != de);
                i.respuestas.push((de, d));
            }
            return;
        }
        let saludo = m.len() >= CABEZA && m[0] == b'R' && m[1] & !DEL_ANFITRION == SALUDO;
        if saludo {
            if (m[1] & DEL_ANFITRION != 0) != self.anfitrion && self.marca_de_saludo(&i).is_some_and(|s| m[2..CABEZA] == s) {
                self.saludado(&mut i, de, &m[CABEZA..]);
            }
            return;
        }
        let ajeno = m.len() < CABEZA || m[0] != b'R' || i.publica.is_none() || i.otro.is_none() || m[2..CABEZA] != i.marca;
        if ajeno || (m[1] & DEL_ANFITRION != 0) == self.anfitrion {
            return;
        }
        // se queda con el primer camino por el que conteste, mientras funcione
        if i.par != Some(de) && i.par.is_some() && i.oido.is_some_and(|t| t.elapsed() < PERDIDO) {
            return;
        }
        let nuevo = i.par.replace(de) != Some(de);
        i.oido = Some(Instant::now());
        let cuerpo = &m[CABEZA..];
        match m[1] & !DEL_ANFITRION {
            LLAMADA => {
                if cuerpo.first() == Some(&1) && !self.unido.swap(true, Ordering::Relaxed) {
                    self.despachar(&mut i);
                }
                if nuevo {
                    self.llamar(&mut i);
                }
            },
            DATOS if cuerpo.len() >= 8 => {
                let numero = u32::from_le_bytes(cuerpo[..4].try_into().unwrap());
                let trozo = u32::from_le_bytes(cuerpo[4..8].try_into().unwrap());
                if self.anfitrion && numero > i.conexion.numero {
                    let servidor = SocketAddr::from((Ipv4Addr::LOCALHOST, self.servidor));
                    let Ok(s) = TcpStream::connect_timeout(&servidor, Duration::from_millis(500)) else { return };
                    self.enchufar(&mut i, numero, s);
                }
                if numero == i.conexion.numero {
                    i.conexion.entra(trozo, &cuerpo[8..]);
                    let mut a = self.sobre(&i, ACUSE);
                    a.extend_from_slice(&i.conexion.acuse());
                    self.mandar(de, &a);
                }
            },
            ACUSE if cuerpo.len() == 16 && cuerpo[..4] == i.conexion.numero.to_le_bytes() => {
                let hasta = u32::from_le_bytes(cuerpo[4..8].try_into().unwrap());
                i.conexion.confirmar(hasta, u64::from_le_bytes(cuerpo[8..].try_into().unwrap()));
                self.despachar(&mut i);
                self.sitio.notify_all();
            },
            _ => {},
        }
    }

    fn enchufar(self: &Arc<Self>, i: &mut Interior, numero: u32, s: TcpStream) {
        let _ = s.set_nodelay(true);
        let (Ok(lee), Ok(mut escribe)) = (s.try_clone(), s.try_clone()) else { return };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        i.conexion = Conexion { numero, local: Some(tx), ventana: VENTANA_MIN, umbral: VENTANA_MAX, ..Default::default() };
        self.sitio.notify_all();
        thread::spawn(move || {
            for datos in rx {
                // un trozo vacío es que el otro lado ya no escribirá más
                let bien = if datos.is_empty() { escribe.shutdown(Shutdown::Write) } else { escribe.write_all(&datos) };
                if bien.is_err() {
                    break;
                }
            }
            let _ = escribe.shutdown(Shutdown::Both);
        });
        let c = self.clone();
        thread::spawn(move || c.leer_local(numero, lee));
    }

    /// Lo que escribe el juego (o su servidor), en trozos hacia el otro lado.
    fn leer_local(&self, numero: u32, mut s: TcpStream) {
        let mut b = vec![0; TROZO * 16];
        loop {
            let n = s.read(&mut b).unwrap_or(0);
            let mut i = self.interior();
            while i.conexion.numero == numero && i.conexion.salida.len() >= MAX_ESPERANDO {
                i = self.sitio.wait_timeout(i, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
            }
            if i.conexion.numero != numero || self.parar.load(Ordering::Relaxed) {
                let _ = s.shutdown(Shutdown::Both);
                return;
            }
            if n == 0 {
                i.conexion.poner(Vec::new());
            }
            b[..n].chunks(TROZO).for_each(|t| i.conexion.poner(t.to_vec()));
            self.despachar(&mut i);
            if n == 0 {
                return;
            }
        }
    }

    /// Envía lo que quepa, y repite lo que se dio por perdido (`enviado` vacío).
    fn despachar(&self, i: &mut Interior) {
        let Some(par) = i.par.filter(|_| self.unido.load(Ordering::Relaxed)) else { return };
        let cabeza = [&self.sobre(i, DATOS)[..], &i.conexion.numero.to_le_bytes()].concat();
        let c = &mut i.conexion;
        let en_camino = c.salida.iter().filter(|t| t.enviado.is_some() && !t.llego).count();
        let caben = (c.ventana as usize).saturating_sub(en_camino);
        for t in c.salida.iter_mut().filter(|t| t.enviado.is_none() && !t.llego).take(caben) {
            (t.enviado, t.saltos, t.veces) = (Some(Instant::now()), 0, t.veces + 1);
            t.primero = t.primero.or(t.enviado);
            self.mandar(par, &[&cabeza[..], &t.numero.to_le_bytes(), &t.datos].concat());
        }
    }

    fn llamar(&self, i: &mut Interior) {
        let Some(otro) = i.otro else { return };
        let oye = i.oido.is_some_and(|t| t.elapsed() < PERDIDO);
        i.llamado = Some(Instant::now());
        let mut m = self.sobre(i, LLAMADA);
        m.push(u8::from(oye));
        // mientras el anfitrión no conteste puede que no tenga el código de quien se une: se le dice
        let saludo = if oye || self.anfitrion { None } else { self.saludo(i) };
        if let Some(p) = i.par {
            saludo.iter().for_each(|s| self.mandar(p, s));
            self.mandar(p, &m);
        }
        if oye {
            return;
        }
        saludo.iter().for_each(|s| self.mandar(otro.direccion.into(), s));
        self.mandar(otro.direccion.into(), &m);
        // con la misma dirección pública están en la misma casa, y muchos routers no dejan salir para volver
        if !self.op.local && i.publica.is_some_and(|p| p.ip() == otro.direccion.ip()) {
            saludo.iter().for_each(|s| self.a_la_casa(s));
            self.a_la_casa(&m);
        }
    }

    /// El código sale cuando se sabe la dirección y qué dijo el router. Una vez dado, no cambia.
    fn fijar(&self, i: &mut Interior) {
        let Some(&(_, vista)) = i.respuestas.first().filter(|_| i.publica.is_none()) else { return };
        if i.router.is_none() && self.inicio.elapsed() < ROUTER {
            return;
        }
        // si el router está detrás de otro, su puerto no sirve desde fuera
        let abierta = i.router.flatten().filter(|r| r.ip() == vista.ip());
        i.publica = Some(abierta.unwrap_or(vista));
        self.marcar(i);
    }

    fn repasar(&self) {
        let mut i = self.interior();
        self.fijar(&mut i);
        let solo = self.anfitrion && !self.op.local && i.otro.is_none();
        if solo && i.llamado.map_or(true, |t| t.elapsed() >= Duration::from_secs(1)) {
            if let Some(m) = self.saludo(&i) {
                i.llamado = Some(Instant::now());
                self.a_la_casa(&m);
            }
        }
        if i.publica.is_none() || i.otro.is_none() {
            return;
        }
        let oye = i.oido.is_some_and(|t| t.elapsed() < PERDIDO);
        let cada = Duration::from_millis(if oye && self.unido.load(Ordering::Relaxed) { 500 } else { 250 });
        if i.llamado.map_or(true, |t| t.elapsed() >= cada) {
            self.llamar(&mut i);
        }
        i.conexion.vencidos();
        self.copiar(&mut i);
        self.despachar(&mut i);
    }

    /// La segunda copia sale un poco después: las pérdidas suelen llevarse varios envíos seguidos.
    fn copiar(&self, i: &mut Interior) {
        let Some(par) = i.par.filter(|_| self.unido.load(Ordering::Relaxed)) else { return };
        let cabeza = [&self.sobre(i, DATOS)[..], &i.conexion.numero.to_le_bytes()].concat();
        let tarda = |e: Instant| e.elapsed() >= Duration::from_millis(8);
        for t in i.conexion.salida.iter_mut().filter(|t| !t.llego && !t.copia && t.datos.len() <= PEQUENO) {
            if t.enviado.is_some_and(tarda) {
                t.copia = true;
                self.mandar(par, &[&cabeza[..], &t.numero.to_le_bytes(), &t.datos].concat());
            }
        }
    }
}

impl Conexion {
    fn poner(&mut self, datos: Vec<u8>) {
        self.salida.push_back(Trozo { numero: self.siguiente, datos, enviado: None, primero: None, veces: 0, saltos: 0, llego: false, copia: false });
        self.siguiente = self.siguiente.wrapping_add(1);
    }

    fn entra(&mut self, numero: u32, datos: &[u8]) {
        if numero < self.esperado || numero - self.esperado > MAX_ESPERANDO as u32 * 2 {
            return;
        }
        self.adelantados.entry(numero).or_insert_with(|| datos.to_vec());
        while let Some(d) = self.adelantados.remove(&self.esperado) {
            self.esperado += 1;
            if let Some(l) = &self.local {
                let _ = l.send(d);
            }
        }
    }

    /// Conexión, primer trozo que falta y cuáles de los 64 siguientes ya están.
    fn acuse(&self) -> [u8; 16] {
        let mapa = self.adelantados.range(self.esperado..).map(|(n, _)| n - self.esperado - 1).filter(|n| *n < 64);
        let mapa = mapa.fold(0u64, |m, n| m | 1 << n);
        let mut a = [0; 16];
        a[..4].copy_from_slice(&self.numero.to_le_bytes());
        a[4..8].copy_from_slice(&self.esperado.to_le_bytes());
        a[8..].copy_from_slice(&mapa.to_le_bytes());
        a
    }

    fn confirmar(&mut self, hasta: u32, mapa: u64) {
        let ahora = Instant::now();
        let (mut nuevos, mut ultimo, mut cola) = (0, None, 0.0);
        for t in self.salida.iter_mut().filter(|t| !t.llego) {
            let llego = t.numero < hasta || (t.numero > hasta && t.numero - hasta <= 64 && mapa >> (t.numero - hasta - 1) & 1 != 0);
            if !llego {
                continue;
            }
            t.llego = true;
            nuevos += 1;
            let hace = |e: Option<Instant>| e.map_or(0.0, |e| ahora.duration_since(e).as_secs_f64() * 1000.0);
            // de los repetidos solo se sabe a cuál de los envíos contesta si es demasiado pronto para el último: no hacía
            // falta repetir. Sin contar esos, una conexión que se llena parecería siempre rápida y se repetiría todo
            let del_primero = t.veces == 1 || self.minima == 0.0 || (t.enviado.is_some() && hace(t.enviado) < self.minima * 0.9);
            ultimo = ultimo.max(if del_primero { t.primero } else { t.enviado });
            if del_primero {
                let ms = hace(t.primero);
                self.minima = if self.minima == 0.0 { ms } else { ms.min(self.minima * 1.0005) };
                cola = ms - self.minima;
                if self.media == 0.0 {
                    (self.media, self.variacion) = (ms, ms / 2.0);
                } else {
                    self.variacion = self.variacion * 0.75 + (self.media - ms).abs() * 0.25;
                    self.media = self.media * 0.875 + ms * 0.125;
                }
                // baja más rápido de lo que sube: los primeros envíos despiertan al wifi del celular y tardan más
                self.vista = match self.vista {
                    v if v == 0.0 => ms,
                    v => v + (ms - v) * if ms < v { 0.3 } else { 0.125 },
                };
            }
        }
        while self.salida.front().is_some_and(|t| t.llego) {
            self.salida.pop_front();
        }
        if nuevos == 0 {
            return;
        }
        self.avance = Some(ahora);
        let n = f64::from(nuevos);
        if cola > COLA {
            // cabe menos de lo que se envía: esperar aquí es mejor que en el router, donde retrasa también las teclas
            let baja = (self.ventana - n).max(VENTANA_COLA).min(self.ventana);
            (self.ventana, self.umbral) = (baja, baja);
        } else {
            self.ventana = (self.ventana + if self.ventana < self.umbral { n } else { n / self.ventana }).min(VENTANA_MAX);
        }
        let mut perdido = false;
        for t in self.salida.iter_mut().filter(|t| !t.llego && t.enviado.is_some() && t.enviado < ultimo) {
            t.saltos += 1;
            if t.saltos >= 2 {
                t.enviado = None;
                perdido = true;
            }
        }
        if perdido {
            self.frenar(0.7);
        }
    }

    /// Lo que lleva demasiado sin confirmarse se vuelve a enviar.
    fn vencidos(&mut self) {
        let plazo = if self.media == 0.0 { 300.0 } else { self.media + (self.variacion * 4.0).clamp(20.0, self.media / 2.0 + 20.0) };
        // mientras sigan llegando acuses la conexión solo va lenta: repetir la llenaría más. Lo perdido se ve en `saltos`
        if self.avance.is_some_and(|a| a.elapsed().as_secs_f64() * 1000.0 < (self.media / 4.0).max(30.0)) {
            return;
        }
        let mut perdido = false;
        for t in self.salida.iter_mut().filter(|t| !t.llego) {
            let espera = (plazo * f64::from(1 << t.veces.saturating_sub(1).min(4))).min(2000.0);
            if t.enviado.is_some_and(|e| e.elapsed().as_secs_f64() * 1000.0 > espera) {
                t.enviado = None;
                perdido = true;
            }
        }
        if perdido {
            self.frenar(0.5);
        }
    }

    /// Una pérdida puede ser que no cabe tanto: envía menos, una vez por cada ida y vuelta.
    fn frenar(&mut self, cuanto: f64) {
        let vuelta = Duration::from_secs_f64(self.media.max(50.0) / 1000.0);
        if self.bajada.map_or(true, |b| b.elapsed() > vuelta) {
            self.bajada = Some(Instant::now());
            self.umbral = (self.ventana * cuanto).max(VENTANA_MIN.min(self.ventana));
            self.ventana = self.umbral;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respuesta_de_stun() {
        let id = [7; 12];
        let mut b = [&[1, 1, 0, 20][..], &GALLETA, &id].concat();
        b.extend_from_slice(&[0x80, 0x22, 0, 3, b'a', b'b', b'c', 0]); // otro dato, con relleno
        b.extend_from_slice(&[0, 0x20, 0, 8, 0, 1, 0x12 ^ 0x21, 0x34 ^ 0x12, 9 ^ 0x21, 8 ^ 0x12, 7 ^ 0xA4, 6 ^ 0x42]);
        assert_eq!(leer_stun(&b), Some((id, SocketAddrV4::new([9, 8, 7, 6].into(), 0x1234))));
        for n in 0..b.len() {
            assert_eq!(leer_stun(&b[..n]), None);
        }
    }

    /// Un servidor que devuelve lo que recibe, para ver que nada se pierde, se repite ni se desordena.
    fn eco() -> u16 {
        let p = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = p.local_addr().unwrap().port();
        thread::spawn(move || {
            for mut s in p.incoming().flatten() {
                thread::spawn(move || {
                    let _ = io::copy(&mut s.try_clone().unwrap(), &mut s);
                    let _ = s.shutdown(Shutdown::Write);
                });
            }
        });
        puerto
    }

    /// Con el código del anfitrión basta si a su equipo se puede llegar.
    #[test]
    fn con_un_solo_codigo() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let op = Opciones { local: true, prueba: None };
        let a = Directo::crear(eco(), op).unwrap();
        let otra = Directo::crear(eco(), op).unwrap();
        for _ in 0..2 {
            // la segunda vez, el compañero cerró el juego y vuelve
            let b = Directo::unirse(Codigo::leer(&a.codigo().unwrap()).unwrap(), op).unwrap();
            let antes = Instant::now();
            while a.estado() != Estado::Unido || b.estado() != Estado::Unido {
                assert!(antes.elapsed() < Duration::from_secs(10), "no se encontraron");
                thread::sleep(Duration::from_millis(5));
            }
            ida_y_vuelta(&b, 5000);
            assert!(!otra.completo(), "entró en la partida de otro");
            drop(b);
            thread::sleep(PERDIDO + Duration::from_millis(1200));
        }
    }

    /// De una en una: comparten los puertos.
    static TURNO: Mutex<()> = Mutex::new(());

    fn par(op: Opciones) -> (Directo, Directo) {
        let a = Directo::crear(eco(), op).unwrap();
        let b = Directo::unirse(Codigo::leer(&a.codigo().unwrap()).unwrap(), op).unwrap();
        assert!(!a.companero(&a.codigo().unwrap()) && !a.companero("0000-0000-0000"));
        assert_eq!(a.estado(), Estado::Esperando);
        assert!(a.companero(&b.codigo().unwrap()));
        let antes = Instant::now();
        while a.estado() != Estado::Unido || b.estado() != Estado::Unido {
            assert!(antes.elapsed() < Duration::from_secs(10), "no se encontraron");
            thread::sleep(Duration::from_millis(5));
        }
        (a, b)
    }

    fn ida_y_vuelta(b: &Directo, bytes: usize) {
        let datos: Vec<u8> = (0..bytes).map(|i| (i * 31 + i / 253) as u8).collect();
        let mut s = TcpStream::connect(b.puerta().unwrap()).unwrap();
        let (mut s2, d2) = (s.try_clone().unwrap(), datos.clone());
        thread::spawn(move || {
            s2.write_all(&d2).unwrap();
            s2.shutdown(Shutdown::Write).unwrap();
        });
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut r = Vec::new();
        s.read_to_end(&mut r).unwrap();
        assert!(r == datos, "llegaron {} de {bytes}", r.len());
    }

    #[test]
    fn todo_llega_en_orden() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let (_a, b) = par(Opciones { local: true, prueba: None });
        ida_y_vuelta(&b, 3_000_000);
        ida_y_vuelta(&b, 1); // una conexión nueva sustituye a la anterior
    }

    /// Mensajes de `bytes` 30 veces por segundo: cuánto tardan en ir y volver, en milisegundos y en orden.
    fn tardan(prueba: Prueba, bytes: usize) -> Vec<u64> {
        const N: usize = 300;
        let (_a, b) = par(Opciones { local: true, prueba: Some(prueba) });
        let mut s = TcpStream::connect(b.puerta().unwrap()).unwrap();
        let mut s2 = s.try_clone().unwrap();
        let inicio = Instant::now();
        thread::spawn(move || {
            for n in 0..N as u64 {
                thread::sleep((inicio + Duration::from_millis(n * 33)).saturating_duration_since(Instant::now()));
                let _ = s2.write_all(&[&(inicio.elapsed().as_millis() as u64).to_le_bytes()[..], &vec![7; bytes - 8]].concat());
            }
        });
        let mut b = vec![0; bytes];
        let mut ms: Vec<u64> = (0..N)
            .map(|_| {
                s.read_exact(&mut b).unwrap();
                inicio.elapsed().as_millis() as u64 - u64::from_le_bytes(b[..8].try_into().unwrap())
            })
            .collect();
        ms.sort();
        println!("{bytes} bytes, ida y vuelta: mitad {} ms, 9 de cada 10 {} ms, 98 de cada 100 {} ms, peor {} ms", ms[N / 2], ms[N * 9 / 10], ms[N * 98 / 100], ms[N - 1]);
        ms
    }

    /// Como las teclas, las imágenes normales de un combate y las que cambian mucho.
    #[test]
    fn a_tiempo_con_una_red_mala() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let prueba = Prueba { ida: Duration::from_millis(40), perdidas_por_mil: 20, kbps: 0 };
        let ms: Vec<_> = [40, 2000, 10_000].into_iter().map(|bytes| tardan(prueba, bytes)[270]).collect();
        assert!(ms[0] < 200 && ms[2] < 400);
    }

    /// Una subida floja: hace cola, pero no se ahoga repitiendo lo que solo va lento.
    #[test]
    fn a_tiempo_con_poco_ancho() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let prueba = Prueba { ida: Duration::from_millis(40), perdidas_por_mil: 5, kbps: 600 };
        let (_a, b) = par(Opciones { local: true, prueba: Some(prueba) });
        let antes = Instant::now();
        ida_y_vuelta(&b, 150_000); // solo por el cable son 2 segundos en cada sentido, a la vez
        println!("150 KB en {} ms", antes.elapsed().as_millis());
        assert!(antes.elapsed() < Duration::from_secs(5));
        let ms = tardan(prueba, 1500);
        assert!(ms[270] < 400);
    }

    #[test]
    fn tambien_con_una_red_mala() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let prueba = Some(Prueba { ida: Duration::from_millis(20), perdidas_por_mil: 50, kbps: 0 });
        let (_a, b) = par(Opciones { local: true, prueba });
        ida_y_vuelta(&b, 400_000);
        ida_y_vuelta(&b, 5000);
    }

    #[test]
    fn el_invitado_reabre_su_juego() {
        let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        thread::sleep(Duration::from_millis(500)); // que la prueba anterior suelte sus puertos
        let op = Opciones { local: true, prueba: None };
        let (a, b) = par(op);
        ida_y_vuelta(&b, 5000);
        let codigo = b.codigo();
        drop(b);
        thread::sleep(Duration::from_millis(1100));
        let b = Directo::unirse(Codigo::leer(&a.codigo().unwrap()).unwrap(), op).unwrap();
        // el mismo código: el anfitrión no hace nada
        assert_eq!(b.codigo(), codigo);
        ida_y_vuelta(&b, 5000);
    }
}
