//! El servidor: cuentas, salas, administración y reparto de mensajes.

use crate::{
    canal::{self, Escritor, Lector},
    codigo,
    protocolo::*,
};
use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs,
    io::{self, Write},
    net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ESPERA_ENTRADA: Duration = Duration::from_secs(10);
/// El juego manda un ping cada medio segundo: tanto silencio es que ya no está.
const SILENCIO: Duration = Duration::from_secs(10);
const MAX_CONEXIONES: usize = 128;
/// Desde una misma dirección, para que uno solo no ocupe todos los sitios.
const MAX_POR_DIRECCION: usize = 8;
/// Lo que tarda en saberse que un código no existe: adivinar uno llevaría miles de años.
const CASTIGO: Duration = Duration::from_secs(1);
const MAX_MENSAJES_POR_SEGUNDO: u32 = 600;

type Paquete = Arc<[u8]>;

pub struct Opciones {
    /// Carpeta de las cuentas, la configuración y el registro. `None`: no guarda nada.
    pub datos: Option<PathBuf>,
    /// Cuánto se guarda el sitio de alguien que se cortó.
    pub gracia: Duration,
}

impl Opciones {
    pub fn en(datos: impl Into<PathBuf>) -> Self {
        Self { datos: Some(datos.into()), gracia: Duration::from_secs(60) }
    }

    /// Para una partida abierta desde el juego: dura lo que el juego.
    pub fn sin_guardar() -> Self {
        Self { datos: None, gracia: Duration::from_secs(60) }
    }
}

#[derive(Clone)]
struct Cuenta {
    clave: Clave,
    nombre: String,
    admin: bool,
    /// Motivo del bloqueo, si lo está.
    bloqueo: Option<String>,
}

struct Sesion {
    version: String,
    token: u64,
    /// Distingue esta conexión de otra anterior de la misma cuenta.
    conexion: u64,
    /// `None` mientras está cortado.
    salida: Option<Sender<Paquete>>,
    corte: Option<Instant>,
    recibido: u64,
    enviado: u64,
    pendientes: VecDeque<(u64, Paquete)>,
    sala: Option<u32>,
}

struct Sala {
    nombre: String,
    jugadores: Vec<u32>, // el primero es el anfitrión
    /// Vacío si no es privada.
    codigo: String,
}

struct Estado {
    datos: Option<PathBuf>,
    gracia: Duration,
    cuentas: Vec<Cuenta>,
    registro_abierto: bool,
    /// Versión del mod que se exige; vacía = cualquiera.
    version_mod: String,
    sesiones: HashMap<u32, Sesion>,
    salas: BTreeMap<u32, Sala>,
    ultima_sala: u32,
    ultima_conexion: u64,
}

fn paquete(m: &DelServidor) -> Paquete {
    empaquetar(m).unwrap_or_default().into()
}

fn nombre_valido(n: &str) -> bool {
    (2..=16).contains(&n.chars().count()) && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Sin saltos de línea ni tabuladores (van a archivos de texto) y sin pasarse de largo.
fn limpiar(t: &str, max: usize) -> String {
    t.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn de_hex(t: &str) -> Option<Clave> {
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    let mut r = [0; 32];
    for (i, b) in r.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(r)
}

/// Escribe en un archivo aparte y lo cambia de golpe: un apagón no deja la lista a medias.
fn guardar(ruta: &Path, texto: &str) -> io::Result<()> {
    let nuevo = ruta.with_extension("nuevo");
    let mut f = fs::File::create(&nuevo)?;
    f.write_all(texto.as_bytes())?;
    f.sync_all()?;
    fs::rename(nuevo, ruta)
}

fn leer_si_existe(ruta: &Path) -> io::Result<String> {
    match fs::read_to_string(ruta) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

impl Estado {
    fn cargar(op: Opciones) -> io::Result<Self> {
        if let Some(d) = &op.datos {
            fs::create_dir_all(d)?;
        }
        let archivo = |n: &str| op.datos.as_ref().map_or(Ok(String::new()), |d| leer_si_existe(&d.join(n)));
        let mut cuentas = Vec::new();
        for (i, linea) in archivo("cuentas.txt")?.lines().enumerate() {
            let p: Vec<&str> = linea.split('\t').collect();
            // una línea que no se entiende para el arranque: seguir borraría esa cuenta al guardar
            let (Some(clave), 4) = (de_hex(p[0]), p.len()) else {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("cuentas.txt: línea {} dañada", i + 1)));
            };
            cuentas.push(Cuenta {
                clave,
                nombre: p[1].into(),
                admin: p[2] == "admin",
                bloqueo: p[3].strip_prefix("bloqueada:").map(Into::into),
            });
        }
        let config = archivo("config.txt")?;
        let valor = |k: &str| config.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
        Ok(Self {
            registro_abierto: valor("registro") != "cerrado",
            version_mod: valor("version_mod").into(),
            datos: op.datos,
            gracia: op.gracia,
            cuentas,
            sesiones: HashMap::new(),
            salas: BTreeMap::new(),
            ultima_sala: 0,
            ultima_conexion: 0,
        })
    }

    fn guardar_cuentas(&self) -> io::Result<()> {
        let texto: String = self
            .cuentas
            .iter()
            .map(|c| {
                let estado = c.bloqueo.as_ref().map_or("activa".into(), |m| format!("bloqueada:{m}"));
                format!("{}\t{}\t{}\t{}\n", hex(&c.clave), c.nombre, if c.admin { "admin" } else { "jugador" }, estado)
            })
            .collect();
        self.datos.as_ref().map_or(Ok(()), |d| guardar(&d.join("cuentas.txt"), &texto))
    }

    fn guardar_config(&self) -> io::Result<()> {
        let registro = if self.registro_abierto { "abierto" } else { "cerrado" };
        let texto = format!("registro={registro}\nversion_mod={}\n", self.version_mod);
        self.datos.as_ref().map_or(Ok(()), |d| guardar(&d.join("config.txt"), &texto))
    }

    fn anotar(&self, texto: &str) {
        let Some(datos) = &self.datos else { return };
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (h, m, s) = (t / 3600 % 24, t / 60 % 60, t % 60);
        println!("[{h:02}:{m:02}:{s:02} UTC] {texto}");
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(datos.join("registro.log")) {
            let _ = writeln!(f, "{t}\t{texto}");
        }
    }

    fn nombre(&self, id: u32) -> &str {
        &self.cuentas[id as usize].nombre
    }

    fn buscar(&self, nombre: &str) -> Result<u32, String> {
        let n = nombre.to_lowercase();
        self.cuentas
            .iter()
            .position(|c| c.nombre.to_lowercase() == n)
            .map(|i| i as u32)
            .ok_or_else(|| format!("No existe ninguna cuenta «{nombre}»."))
    }

    fn enviar(&self, id: u32, m: &DelServidor) {
        if let Some(tx) = self.sesiones.get(&id).and_then(|s| s.salida.as_ref()) {
            let _ = tx.send(paquete(m));
        }
    }

    fn info(&self, id: u32) -> Option<InfoSala> {
        let s = self.salas.get(&id)?;
        Some(InfoSala {
            id,
            nombre: s.nombre.clone(),
            anfitrion: s.jugadores[0],
            codigo: s.codigo.clone(),
            jugadores: s
                .jugadores
                .iter()
                .map(|&j| InfoJugador {
                    id: j,
                    nombre: self.nombre(j).into(),
                    conectado: self.sesiones.get(&j).is_some_and(|s| s.salida.is_some()),
                })
                .collect(),
        })
    }

    fn contar_sala(&self, sala: u32) {
        if let Some(i) = self.info(sala) {
            let ids: Vec<u32> = i.jugadores.iter().map(|j| j.id).collect();
            let m = DelServidor::Sala(Some(i));
            ids.iter().for_each(|&j| self.enviar(j, &m));
        }
    }

    /// Si se va el anfitrión la sala se cierra: la historia es la suya.
    fn sacar_de_sala(&mut self, id: u32) {
        let Some(n) = self.sesiones.get_mut(&id).and_then(|s| s.sala.take()) else { return };
        self.enviar(id, &DelServidor::Sala(None));
        let Some(sala) = self.salas.get_mut(&n) else { return };
        if sala.jugadores[0] == id {
            self.cerrar_sala(n, "El anfitrión salió y la sala se cerró.");
        } else {
            sala.jugadores.retain(|&j| j != id);
            self.contar_sala(n);
        }
    }

    fn cerrar_sala(&mut self, n: u32, motivo: &str) -> bool {
        let Some(sala) = self.salas.remove(&n) else { return false };
        for j in sala.jugadores {
            if let Some(s) = self.sesiones.get_mut(&j) {
                if s.sala.take().is_some() {
                    self.enviar(j, &DelServidor::Sala(None));
                    self.enviar(j, &DelServidor::Aviso(motivo.into()));
                }
            }
        }
        true
    }

    fn crear_sala(&mut self, id: u32, nombre: &str, codigo: String) {
        self.sacar_de_sala(id);
        let nombre = Some(limpiar(nombre, 32)).filter(|n| !n.is_empty());
        let nombre = nombre.unwrap_or_else(|| format!("Sala de {}", self.nombre(id)));
        self.ultima_sala += 1;
        let n = self.ultima_sala;
        self.anotar(&format!("{} creó la sala {n} «{nombre}»", self.nombre(id)));
        self.salas.insert(n, Sala { nombre, jugadores: vec![id], codigo });
        self.sesiones.get_mut(&id).unwrap().sala = Some(n);
        self.contar_sala(n);
    }

    fn crear_privada(&mut self, id: u32) {
        let codigo = loop {
            let c = codigo::de_sala();
            if self.salas.values().all(|s| s.codigo != c) {
                break c;
            }
        };
        self.crear_sala(id, "", codigo);
    }

    /// Falso si no hay ninguna sala con ese código.
    fn entrar_con(&mut self, id: u32, codigo: &str) -> bool {
        let codigo = codigo::limpio(codigo);
        let n = self.salas.iter().find(|(_, s)| codigo.is_some() && !s.codigo.is_empty() && codigo::limpio(&s.codigo) == codigo);
        let Some((&n, _)) = n else { return false };
        let anfitrion = self.salas[&n].jugadores[0];
        if self.sesiones[&anfitrion].version != self.sesiones[&id].version {
            self.echar(id, "Los dos juegos tienen que ser de la misma versión.", true);
        } else if self.sesiones[&id].sala != Some(n) && self.salas[&n].jugadores.len() >= MAX_JUGADORES {
            self.echar(id, "Esa partida ya está llena.", true);
        } else {
            self.entrar_sala(id, n);
        }
        true
    }

    fn entrar_sala(&mut self, id: u32, n: u32) {
        let n = match n {
            0 if self.sesiones[&id].sala.is_some() => return,
            0 => match self.salas.iter().find(|(_, s)| s.codigo.is_empty() && s.jugadores.len() < MAX_JUGADORES) {
                Some((&n, _)) => n,
                None => return self.crear_sala(id, "", String::new()),
            },
            n => n,
        };
        if self.sesiones[&id].sala == Some(n) {
            return self.contar_sala(n);
        }
        let motivo = match self.salas.get(&n) {
            None => "Esa sala ya no existe.",
            Some(s) if s.jugadores.len() >= MAX_JUGADORES => "La sala está llena.",
            Some(_) => "",
        };
        if !motivo.is_empty() {
            return self.enviar(id, &DelServidor::Aviso(motivo.into()));
        }
        self.sacar_de_sala(id);
        self.salas.get_mut(&n).unwrap().jugadores.push(id);
        self.sesiones.get_mut(&id).unwrap().sala = Some(n);
        self.anotar(&format!("{} entró en la sala {n}", self.nombre(id)));
        self.contar_sala(n);
    }

    fn repartir(&mut self, de: u32, datos: Vec<u8>) {
        let Some(sala) = self.sesiones[&de].sala.and_then(|n| self.salas.get(&n)) else { return };
        let mut perdidas = Vec::new();
        for &j in sala.jugadores.iter().filter(|&&j| j != de) {
            let s = self.sesiones.get_mut(&j).unwrap();
            if s.pendientes.len() >= MAX_PENDIENTES {
                perdidas.push(j);
                continue;
            }
            s.enviado += 1;
            let p = paquete(&DelServidor::Datos { seq: s.enviado, de, datos: datos.clone() });
            s.pendientes.push_back((s.enviado, p.clone()));
            if let Some(tx) = &s.salida {
                let _ = tx.send(p);
            }
        }
        for j in perdidas {
            self.echar(j, "La conexión se atrasó demasiado.", false);
        }
    }

    /// Cierra la sesión de una cuenta y la saca de su sala.
    fn echar(&mut self, id: u32, motivo: &str, definitivo: bool) -> bool {
        self.enviar(id, &DelServidor::Rechazo { motivo: motivo.into(), definitivo });
        if let Some(s) = self.sesiones.get_mut(&id) {
            s.salida = None; // el hilo que escribe termina de enviar y cierra
        }
        self.sacar_de_sala(id);
        self.sesiones.remove(&id).is_some()
    }

    fn quitar_vencidas(&mut self) {
        let gracia = self.gracia;
        let v: Vec<u32> =
            self.sesiones.iter().filter(|(_, s)| s.corte.is_some_and(|c| c.elapsed() > gracia)).map(|(&i, _)| i).collect();
        for id in v {
            self.anotar(&format!("{} no volvió a tiempo", self.nombre(id)));
            self.echar(id, "", false);
        }
    }

    /// Busca la cuenta de esa clave o la crea.
    fn cuenta(&mut self, clave: &Clave, nombre: &str) -> Result<u32, String> {
        if let Some(i) = self.cuentas.iter().position(|c| c.clave == *clave) {
            return match &self.cuentas[i].bloqueo {
                Some(m) if m.is_empty() => Err("Tu cuenta está bloqueada.".into()),
                Some(m) => Err(format!("Tu cuenta está bloqueada: {m}")),
                None => Ok(i as u32),
            };
        }
        if !self.registro_abierto {
            return Err("El servidor no acepta cuentas nuevas ahora mismo.".into());
        }
        if !nombre_valido(nombre) {
            return Err("El nombre debe tener de 2 a 16 letras o números, sin espacios.".into());
        }
        if self.buscar(nombre).is_ok() {
            return Err(format!("El nombre «{nombre}» ya está en uso."));
        }
        self.cuentas.push(Cuenta { clave: *clave, nombre: nombre.into(), admin: false, bloqueo: None });
        if let Err(e) = self.guardar_cuentas() {
            self.cuentas.pop();
            self.anotar(&format!("ERROR: no se pudo guardar la cuenta de {nombre}: {e}"));
            return Err("El servidor no pudo guardar tu cuenta.".into());
        }
        self.anotar(&format!("cuenta nueva: {nombre}"));
        Ok(self.cuentas.len() as u32 - 1)
    }

    /// Ejecuta una orden de administrador. `quien` es `None` en la ventana del servidor, la única que
    /// puede nombrar administradores.
    fn orden(&mut self, quien: Option<u32>, texto: &str) -> String {
        let texto = limpiar(texto, 300);
        let (orden, resto) = texto.split_once(' ').unwrap_or((&texto, ""));
        let resto = resto.trim();
        let (primero, motivo) = resto.split_once(' ').map_or((resto, ""), |(a, b)| (a, b.trim()));
        let r = match orden {
            "jugadores" => Ok(self.lista_jugadores()),
            "salas" => Ok(self.lista_salas()),
            "cuentas" => Ok(self.lista_cuentas()),
            "ayuda" | "" => Ok(AYUDA.into()),
            _ => {
                let r = self.orden_que_cambia(quien, orden, resto, primero, motivo);
                let autor = quien.map_or("servidor".into(), |q| self.nombre(q).to_string());
                self.anotar(&format!("[admin] {autor}: {texto} -> {}", r.as_ref().unwrap_or_else(|e| e)));
                r
            },
        };
        r.unwrap_or_else(|e| e)
    }

    fn orden_que_cambia(
        &mut self,
        quien: Option<u32>,
        orden: &str,
        resto: &str,
        primero: &str,
        motivo: &str,
    ) -> Result<String, String> {
        let fallo = |e: io::Error| format!("No se pudo guardar: {e}");
        // un administrador no puede actuar contra otro: eso solo lo hace la ventana del servidor
        let objetivo = |yo: &Self| {
            let id = yo.buscar(primero)?;
            match quien.is_some() && yo.cuentas[id as usize].admin {
                true => Err("Solo la ventana del servidor puede hacer eso a un administrador.".to_string()),
                false => Ok(id),
            }
        };
        match orden {
            "expulsar" => {
                let id = objetivo(self)?;
                let m = if motivo.is_empty() { "Te expulsó un administrador.".into() } else { format!("Te expulsaron: {motivo}") };
                match self.echar(id, &m, true) {
                    true => Ok(format!("{} expulsado.", self.nombre(id))),
                    false => Err(format!("{} no está conectado.", self.nombre(id))),
                }
            },
            "bloquear" => {
                let id = objetivo(self)?;
                self.cuentas[id as usize].bloqueo = Some(motivo.into());
                self.guardar_cuentas().map_err(fallo)?;
                self.echar(id, &format!("Tu cuenta fue bloqueada. {motivo}"), true);
                Ok(format!("{} bloqueado.", self.nombre(id)))
            },
            "desbloquear" => {
                let id = objetivo(self)?;
                self.cuentas[id as usize].bloqueo = None;
                self.guardar_cuentas().map_err(fallo)?;
                Ok(format!("{} desbloqueado.", self.nombre(id)))
            },
            "cerrar-sala" => match primero.parse().is_ok_and(|n| self.cerrar_sala(n, "Un administrador cerró la sala.")) {
                true => Ok("Sala cerrada.".into()),
                false => Err("Esa sala no existe.".into()),
            },
            "avisar" if !resto.is_empty() => {
                self.sesiones.keys().for_each(|&j| self.enviar(j, &DelServidor::Aviso(resto.into())));
                Ok("Aviso enviado.".into())
            },
            "registro" if ["abierto", "cerrado"].contains(&primero) => {
                self.registro_abierto = primero == "abierto";
                self.guardar_config().map_err(fallo)?;
                Ok(format!("Registro {primero}."))
            },
            "version" if !primero.is_empty() => {
                self.version_mod = if primero == "cualquiera" { String::new() } else { primero.into() };
                self.guardar_config().map_err(fallo)?;
                Ok(format!("Versión del mod exigida: {primero}."))
            },
            "admin" if ["si", "no"].contains(&motivo) => {
                if quien.is_some() {
                    return Err("Solo la ventana del servidor puede nombrar administradores.".into());
                }
                let id = self.buscar(primero)?;
                self.cuentas[id as usize].admin = motivo == "si";
                self.guardar_cuentas().map_err(fallo)?;
                Ok(format!("{} {} administrador.", self.nombre(id), if motivo == "si" { "ahora es" } else { "ya no es" }))
            },
            _ => Err("No entiendo la orden. Escribe «ayuda».".into()),
        }
    }

    fn lista_jugadores(&self) -> String {
        let mut ids: Vec<_> = self.sesiones.iter().collect();
        ids.sort_by_key(|(&i, _)| i);
        let l: Vec<String> = ids
            .iter()
            .map(|(&i, s)| {
                let sala = s.sala.map_or("sin sala".into(), |n| format!("sala {n}"));
                format!("{} ({sala}{})", self.nombre(i), if s.salida.is_none() { ", reconectando" } else { "" })
            })
            .collect();
        if l.is_empty() { "No hay nadie conectado.".into() } else { l.join("\n") }
    }

    fn lista_salas(&self) -> String {
        let l: Vec<String> = self
            .salas
            .iter()
            .map(|(n, s)| {
                let j: Vec<&str> = s.jugadores.iter().map(|&j| self.nombre(j)).collect();
                format!("{n}: {} [{}/{MAX_JUGADORES}] {}", s.nombre, j.len(), j.join(", "))
            })
            .collect();
        if l.is_empty() { "No hay salas.".into() } else { l.join("\n") }
    }

    fn lista_cuentas(&self) -> String {
        let l: Vec<String> = self
            .cuentas
            .iter()
            .map(|c| format!("{}{}{}", c.nombre, if c.admin { " [admin]" } else { "" }, if c.bloqueo.is_some() { " [bloqueada]" } else { "" }))
            .collect();
        if l.is_empty() { "No hay cuentas.".into() } else { l.join("\n") }
    }
}

const AYUDA: &str = "jugadores | salas | cuentas
expulsar NOMBRE [motivo]
bloquear NOMBRE [motivo] | desbloquear NOMBRE
cerrar-sala NÚMERO
avisar TEXTO
registro abierto|cerrado
version NÚMERO|cualquiera
admin NOMBRE si|no (solo en la ventana del servidor)";

struct Comun {
    estado: Mutex<Estado>,
    /// Cuántas conexiones hay desde cada dirección.
    conexiones: Mutex<HashMap<IpAddr, usize>>,
    clave: SigningKey,
    parar: AtomicBool,
}

impl Comun {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn conexiones(&self) -> MutexGuard<'_, HashMap<IpAddr, usize>> {
        self.conexiones.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hace sitio a una conexión nueva, si cabe.
    fn admitir(&self, ip: IpAddr) -> bool {
        let mut l = self.conexiones();
        let caben = l.values().sum::<usize>() < MAX_CONEXIONES
            && (ip.is_loopback() || l.get(&ip).map_or(true, |n| *n < MAX_POR_DIRECCION));
        if caben {
            *l.entry(ip).or_default() += 1;
        }
        caben
    }

    fn soltar(&self, ip: IpAddr) {
        let mut l = self.conexiones();
        if let Some(n) = l.get_mut(&ip) {
            *n -= 1;
            if *n == 0 {
                l.remove(&ip);
            }
        }
    }
}

pub struct Servidor {
    comun: Arc<Comun>,
    pub direccion: SocketAddr,
}

impl Servidor {
    pub fn abrir(donde: impl ToSocketAddrs, op: Opciones) -> io::Result<Self> {
        let clave = clave_fija(op.datos.as_deref())?;
        let comun = Arc::new(Comun {
            estado: Mutex::new(Estado::cargar(op)?),
            conexiones: Mutex::default(),
            clave,
            parar: AtomicBool::new(false),
        });
        let puerta = TcpListener::bind(donde)?;
        let direccion = puerta.local_addr()?;
        let c = comun.clone();
        thread::spawn(move || {
            for s in puerta.incoming() {
                if c.parar.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(s) = s else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let Ok(ip) = s.peer_addr().map(|d| d.ip()) else { continue };
                if !c.admitir(ip) {
                    continue; // se cierra sola
                }
                let c = c.clone();
                thread::spawn(move || {
                    let _ = atender(&c, s);
                    c.soltar(ip);
                });
            }
        });
        let c = comun.clone();
        thread::spawn(move || {
            while !c.parar.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(200));
                c.estado().quitar_vencidas();
            }
        });
        Ok(Self { comun, direccion })
    }

    /// La clave con la que los juegos reconocen a este servidor. No es secreta.
    pub fn clave(&self) -> String {
        hex(self.comun.clave.verifying_key().as_bytes())
    }

    /// Una orden escrita en la ventana del servidor.
    pub fn orden(&self, texto: &str) -> String {
        self.comun.estado().orden(None, texto)
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.comun.parar.store(true, Ordering::Relaxed);
        let mut e = self.comun.estado();
        let ids: Vec<u32> = e.sesiones.keys().copied().collect();
        for id in ids {
            e.echar(id, "El servidor se apagó.", false);
        }
        let puerto = self.direccion.port();
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], puerto).into(), Duration::from_millis(200)); // despierta a la puerta
    }
}

/// La clave fija del servidor: la de su carpeta (la crea si no está) o una para esta vez.
fn clave_fija(datos: Option<&Path>) -> io::Result<SigningKey> {
    let Some(d) = datos else { return Ok(SigningKey::from_bytes(&al_azar())) };
    let ruta = d.join("servidor.bin");
    match fs::read(&ruta) {
        Ok(b) => match <Clave>::try_from(b) {
            Ok(b) => Ok(SigningKey::from_bytes(&b)),
            Err(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "servidor.bin está dañado")),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let k = SigningKey::from_bytes(&al_azar());
            fs::create_dir_all(d)?;
            let mut f = fs::File::create_new(&ruta)?;
            f.write_all(&k.to_bytes())?;
            f.sync_all()?;
            Ok(k)
        },
        Err(e) => Err(e),
    }
}

fn escribir(s: &mut Escritor, m: &DelServidor) -> io::Result<()> {
    s.enviar(&empaquetar(m)?)
}

fn leer(s: &mut Lector) -> io::Result<DelJuego> {
    abrir(&s.recibir()?)
}

fn atender(c: &Comun, s: TcpStream) -> io::Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(ESPERA_ENTRADA))?;
    s.set_write_timeout(Some(SILENCIO))?;
    let canal = canal::contestar(s.try_clone()?, &c.clave)?;
    let (mut lector, mut salida, huella) = (canal.lector, canal.escritor, canal.huella);
    let rechazar = |salida: &mut Escritor, motivo: String| {
        let _ = escribir(salida, &DelServidor::Rechazo { motivo, definitivo: true });
        let _ = s.shutdown(Shutdown::Write);
        // espera a que el otro lo lea: cerrar con algo sin leer lo borraría
        let _ = io::copy(&mut io::Read::take(&s, 4096), &mut io::sink());
        Ok(())
    };
    let DelJuego::Hola { protocolo, version_mod, nombre, clave, sesion, recibido } = leer(&mut lector)? else {
        return Ok(());
    };
    if protocolo != PROTOCOLO {
        return rechazar(&mut salida, "Tu Reloaded Player y el servidor son de versiones distintas.".into());
    }
    let exigida = c.estado().version_mod.clone();
    if !exigida.is_empty() && exigida != version_mod {
        return rechazar(&mut salida, "Los dos juegos tienen que ser de la misma versión.".into());
    }
    let reto: Clave = al_azar();
    escribir(&mut salida, &DelServidor::Reto(reto))?;
    let DelJuego::Firma(firma) = leer(&mut lector)? else { return Ok(()) };
    let valida = VerifyingKey::from_bytes(&clave).is_ok_and(|k| {
        Signature::from_slice(&firma).is_ok_and(|f| k.verify_strict(&texto_a_firmar(&reto, &clave, &huella), &f).is_ok())
    });
    if !valida {
        return rechazar(&mut salida, "No se pudo comprobar tu cuenta.".into());
    }

    let (tx, rx) = mpsc::channel::<Paquete>();
    let (id, conexion) = {
        let mut e = c.estado();
        let id = match e.cuenta(&clave, &nombre) {
            Ok(id) => id,
            Err(m) => {
                e.anotar(&format!("rechazado {}: {m}", limpiar(&nombre, 16)));
                drop(e);
                return rechazar(&mut salida, m);
            },
        };
        e.ultima_conexion += 1;
        let conexion = e.ultima_conexion;
        let reanudada = e.sesiones.get(&id).is_some_and(|x| {
            // solo si todavía están todos los mensajes que le faltan
            sesion != 0 && x.token == sesion && recibido <= x.enviado
                && x.pendientes.front().map_or(recibido == x.enviado, |p| p.0 <= recibido + 1)
        });
        if !reanudada {
            e.echar(id, "Tu cuenta se abrió en otro sitio.", true);
            let token = u64::from_le_bytes(al_azar()).max(1);
            e.sesiones.insert(id, Sesion {
                version: version_mod,
                token,
                conexion,
                salida: None,
                corte: None,
                recibido: 0,
                enviado: 0,
                pendientes: VecDeque::new(),
                sala: None,
            });
        }
        let admin = e.cuentas[id as usize].admin;
        let x = e.sesiones.get_mut(&id).unwrap();
        x.conexion = conexion;
        x.corte = None;
        let hola = DelServidor::Bienvenida { id, admin, sesion: x.token, reanudada, recibido: x.recibido };
        let _ = tx.send(paquete(&hola));
        x.pendientes.retain(|p| p.0 > recibido || !reanudada);
        for (_, p) in &x.pendientes {
            let _ = tx.send(p.clone());
        }
        x.salida = Some(tx);
        let sala = x.sala;
        match sala {
            Some(n) => e.contar_sala(n),
            None => e.enviar(id, &DelServidor::Sala(None)),
        }
        e.anotar(&format!("{} {}", e.nombre(id), if reanudada { "volvió" } else { "se conectó" }));
        (id, conexion)
    };

    let cierre = s.try_clone()?;
    let escritor = thread::spawn(move || {
        for p in rx {
            if salida.enviar(&p).is_err() {
                break;
            }
        }
        let _ = cierre.shutdown(Shutdown::Both);
    });
    s.set_read_timeout(Some(SILENCIO))?;
    let motivo = escuchar(c, &mut lector, id, conexion);
    {
        let mut e = c.estado();
        if let Some(x) = e.sesiones.get_mut(&id).filter(|x| x.conexion == conexion) {
            x.salida = None;
            x.corte = Some(Instant::now());
            let sala = x.sala;
            e.anotar(&format!("{} se cortó: {}", e.nombre(id), motivo));
            if let Some(n) = sala {
                e.contar_sala(n);
            }
        }
    }
    // primero lo que quede por enviar: puede ser el motivo del cierre
    let _ = escritor.join();
    let _ = s.shutdown(Shutdown::Both);
    Ok(())
}

/// Lee lo que manda el juego hasta que se corta; devuelve por qué.
fn escuchar(c: &Comun, s: &mut Lector, id: u32, conexion: u64) -> String {
    let (mut desde, mut cuantos) = (Instant::now(), 0);
    loop {
        let m = match leer(s) {
            Ok(m) => m,
            Err(e) => {
                return match e.kind() {
                    io::ErrorKind::UnexpectedEof => "cerró la conexión".into(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "dejó de responder".into(),
                    _ => e.to_string(),
                }
            },
        };
        if desde.elapsed() >= Duration::from_secs(1) {
            (desde, cuantos) = (Instant::now(), 0);
        }
        cuantos += 1;
        // tras un corte llega de golpe todo lo atrasado: eso no cuenta como abuso
        if cuantos > MAX_MENSAJES_POR_SEGUNDO + MAX_PENDIENTES as u32 {
            return "demasiados mensajes".into();
        }
        let mut e = c.estado();
        let Some(x) = e.sesiones.get_mut(&id).filter(|x| x.conexion == conexion) else {
            return "sesión cerrada".into();
        };
        match m {
            DelJuego::Ping { marca, recibido } => {
                while x.pendientes.front().is_some_and(|p| p.0 <= recibido) {
                    x.pendientes.pop_front();
                }
                let recibido = x.recibido;
                e.enviar(id, &DelServidor::Pong { marca, recibido });
            },
            DelJuego::Datos { seq, datos } => {
                if seq <= x.recibido {
                    continue; // repetido tras una reconexión
                }
                if seq != x.recibido + 1 || datos.len() > MAX_DATOS {
                    return "mensaje fuera de orden".into();
                }
                x.recibido = seq;
                e.repartir(id, datos);
            },
            DelJuego::PedirSalas => {
                let l = e.salas.iter().filter(|(_, s)| s.codigo.is_empty()).filter_map(|(&n, _)| e.info(n)).collect();
                e.enviar(id, &DelServidor::Salas(l));
            },
            DelJuego::Crear(n) => e.crear_sala(id, &n, String::new()),
            DelJuego::CrearPrivada => e.crear_privada(id),
            DelJuego::EntrarCon(codigo) => {
                if !e.entrar_con(id, &codigo) {
                    drop(e);
                    thread::sleep(CASTIGO);
                    let mut e = c.estado();
                    if e.sesiones.get(&id).is_some_and(|x| x.conexion == conexion) {
                        e.echar(id, "No hay ninguna partida con ese código.", true);
                    }
                }
            },
            DelJuego::Entrar(n) => e.entrar_sala(id, n),
            DelJuego::Salir => e.sacar_de_sala(id),
            DelJuego::Orden(t) => {
                let r = match e.cuentas[id as usize].admin {
                    true => e.orden(Some(id), &t),
                    false => "No eres administrador.".into(),
                };
                e.enviar(id, &DelServidor::Respuesta(r));
            },
            DelJuego::Hola { .. } | DelJuego::Firma(_) => return "mensaje inesperado".into(),
        }
    }
}
