//! Reloaded Player: multiplayer. The connection lives in a thread of its own (see the `rp-online`
//! crate), so the dialogs and pauses of the game don't cut it. The game's scripts use it with the
//! old `mplay_*` functions of GameMaker, which nobody used here and mean something else now. The game
//! connects with `--online` or, from its own menu, with the code of a match. They keep those names because the quick save states of the players
//! know each function by its position in the list: a new name would break all of them.
//!
//! What the other players send is only given to the scripts as text: it is never run as code.

use crate::{
    game::Game,
    gml::{self, Value},
};
use rp_online::{
    cliente::{Ajustes, Cliente, Evento, Identidad},
    codigo,
    directo::{self, Directo},
    protocolo::{al_azar, Clave, InfoJugador, InfoSala, MAX_DATOS, MAX_JUGADORES},
    servidor::{de_hex, Opciones, Servidor},
};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

/// How long the guest of a match waits for the host to come back before the match is over for them.
const HOST_GONE: Duration = Duration::from_secs(12);
/// The same through the server on the internet, which keeps the place for a minute.
const SERVER_GONE: Duration = Duration::from_secs(60);
/// How long the first connection to that server can take.
const SERVER_SILENT: Duration = Duration::from_secs(12);

/// How long the guest calls with only the code of the host.
const DIRECT_ALONE: Duration = Duration::from_secs(10);
/// With both codes, how long before saying that the other player can't be reached.
const DIRECT_SILENT: Duration = Duration::from_secs(25);

/// Messages waiting for the scripts to read them. Past this, the oldest ones are dropped.
const MAX_WAITING: usize = 4096;

/// What the game needs to connect on its own: the file of the account and the version of the mod.
#[derive(Default)]
pub struct Setup {
    pub account: Option<PathBuf>,
    pub version: String,
}

impl Setup {
    /// The server for the matches through the internet: `servidor.txt`, next to the account, with its address
    /// and its key separated by a space. Without the file there are only matches in the same network.
    fn server(&self) -> Option<(String, Clave)> {
        let text = std::fs::read_to_string(self.account.as_ref()?.with_file_name("servidor.txt")).ok()?;
        let mut words = text.trim_start_matches('\u{feff}').split_whitespace();
        Some((words.next()?.to_string(), de_hex(words.next()?)?))
    }
}

/// What to do in the server on the internet as soon as it answers.
enum Goal {
    Create,
    Join(String),
}

/// What the game shows, for the other player to see it: each picture is sent as what changed since the
/// last one, compressed and in parts that fit in a message.
#[derive(Default)]
struct Pictures {
    sending: bool,
    /// Last picture, sent or received: RGBA and size.
    last: Vec<u8>,
    size: (u32, u32),
    /// Pictures sent that the other player hasn't received yet. With too many, some are skipped.
    waiting: u32,
    /// Through the internet: much smaller, with colours that are only close to the real ones.
    small: bool,
    when: Option<Instant>,
    /// Parts received of the next picture.
    parts: Vec<u8>,
    new: bool,
}

const PICTURE: u8 = b'V';
const PICTURE_SEEN: u8 = b'W';
const PICTURES_WAITING: u32 = 3;
/// Up to this many when they take long to arrive, so that distance alone doesn't make it less smooth.
const PICTURES_WAITING_MAX: u32 = 12;
/// How a picture is packed: what changed over the last one, all of it, or its changed points in 16 bits.
const CHANGES: u8 = 0;
const WHOLE: u8 = 1;
const SMALL: u8 = 2;
/// A colour this close to the one that the other player already has is not sent again. It has to be more
/// than what is lost with 16 bits, or everything would be sent all the time.
const CLOSE: u8 = 16;
const PICTURE_MAX: usize = 1920 * 1080 * 4;

impl Pictures {
    /// The messages of a new picture. None if nothing changed.
    fn pack(&mut self, mut rgba: Vec<u8>, size: (u32, u32)) -> Option<Vec<Vec<u8>>> {
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        if self.small {
            return self.pack_small(&rgba, size)
        }
        let whole = self.size != size || self.last.len() != rgba.len();
        if !whole && self.last == rgba {
            return None
        }
        let changes: Vec<u8> =
            if whole { rgba.clone() } else { rgba.iter().zip(&self.last).map(|(a, b)| a ^ b).collect() };
        (self.last, self.size) = (rgba, size);
        Self::messages(if whole { WHOLE } else { CHANGES }, size, &changes, flate2::Compression::fast())
    }

    /// First a bit for each point that changes, then their colours.
    fn pack_small(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<Vec<Vec<u8>>> {
        if self.size != size || self.last.len() != rgba.len() {
            (self.last, self.size) = ([0, 0, 0, 255].repeat(rgba.len() / 4), size);
        }
        let points = rgba.len() / 4;
        let mut data = vec![0; (points + 7) / 8];
        for (i, (new, old)) in rgba.chunks_exact(4).zip(self.last.chunks_exact_mut(4)).enumerate() {
            if new.iter().zip(&*old).any(|(a, b)| a.abs_diff(*b) > CLOSE) {
                data[i / 8] |= 1 << (i % 8);
                let colour = u16::from(new[0] >> 3) << 11 | u16::from(new[1] >> 2) << 5 | u16::from(new[2] >> 3);
                data.extend_from_slice(&colour.to_le_bytes());
                old.copy_from_slice(&colour_of(colour));
            }
        }
        if data.len() == (points + 7) / 8 {
            return None
        }
        Self::messages(SMALL, size, &data, flate2::Compression::default())
    }

    fn messages(kind: u8, size: (u32, u32), content: &[u8], level: flate2::Compression) -> Option<Vec<Vec<u8>>> {
        let mut data = vec![kind];
        data.extend_from_slice(&(size.0 as u16).to_le_bytes());
        data.extend_from_slice(&(size.1 as u16).to_le_bytes());
        let mut z = flate2::write::DeflateEncoder::new(data, level);
        z.write_all(content).ok()?;
        let data = z.finish().ok()?;
        let count = data.chunks(MAX_DATOS - 2).count();
        Some(
            data.chunks(MAX_DATOS - 2)
                .enumerate()
                .map(|(i, part)| [&[PICTURE, u8::from(i + 1 == count)], part].concat())
                .collect(),
        )
    }

    /// Takes a message with a part of a picture. True when it completes one.
    fn unpack(&mut self, message: &[u8]) -> bool {
        let (Some(&last), Some(part)) = (message.get(1), message.get(2..)) else { return false };
        self.parts.extend_from_slice(part);
        if last == 0 {
            if self.parts.len() > PICTURE_MAX {
                self.parts.clear();
            }
            return false
        }
        let data = std::mem::take(&mut self.parts);
        if data.len() < 5 {
            return false
        }
        let size = (u32::from(u16::from_le_bytes([data[1], data[2]])), u32::from(u16::from_le_bytes([data[3], data[4]])));
        let length = size.0 as usize * size.1 as usize * 4;
        if length == 0 || length > PICTURE_MAX || (data[0] == CHANGES && (size != self.size || self.last.len() != length)) {
            return false
        }
        let mut changes = Vec::with_capacity(length);
        let z = flate2::read::DeflateDecoder::new(&data[5..]);
        if z.take(length as u64 + 1).read_to_end(&mut changes).is_err() {
            return false
        }
        if data[0] == SMALL {
            let (marks, colours) = changes.split_at(changes.len().min((length / 4 + 7) / 8));
            let count = (0..length / 4).filter(|i| marks.get(i / 8).map_or(false, |m| m >> (i % 8) & 1 != 0)).count();
            if marks.len() != (length / 4 + 7) / 8 || colours.len() != count * 2 {
                return false
            }
            if size != self.size || self.last.len() != length {
                (self.last, self.size) = ([0, 0, 0, 255].repeat(length / 4), size);
            }
            let mut colours = colours.chunks_exact(2).map(|c| colour_of(u16::from_le_bytes([c[0], c[1]])));
            for (i, point) in self.last.chunks_exact_mut(4).enumerate() {
                if marks[i / 8] >> (i % 8) & 1 != 0 {
                    point.copy_from_slice(&colours.next().unwrap_or_default());
                }
            }
        } else if changes.len() != length {
            return false
        } else if data[0] == CHANGES {
            self.last.iter_mut().zip(&changes).for_each(|(a, b)| *a ^= b);
        } else {
            (self.last, self.size) = (changes, size);
        }
        self.new = true;
        true
    }
}

/// The colour of 16 bits, back in RGBA.
fn colour_of(c: u16) -> [u8; 4] {
    let (r, g, b) = ((c >> 11) as u8, (c >> 5 & 63) as u8, (c & 31) as u8);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2, 255]
}

pub struct Online {
    client: Cliente,
    connected: bool,
    rejected: bool,
    /// Since when the connection is down, if it ever was up.
    lost: Option<Instant>,
    admin: bool,
    id: u32,
    room: Option<InfoSala>,
    rooms: Vec<InfoSala>,
    received: VecDeque<(u32, Vec<u8>)>,
    answer: String,
    pictures: Pictures,
    /// Code of the match, if it was made or joined with one.
    code: Option<String>,
    /// Only for a match through the server on the internet, and since when it is trying.
    goal: Option<Goal>,
    since: Instant,
    /// The match this game opened for the others. After `client`: the last one to close.
    server: Option<Servidor>,
    /// The way to the other player through the internet without a server there (see `directo` in `rp-online`).
    direct: Option<Directo>,
    /// What was already said about it, and since when it has both codes.
    warned: bool,
    asked: bool,
    calling: Option<Instant>,
}

impl Online {
    pub fn connect(address: String, name: String, mod_version: String, account: &Path) -> std::io::Result<Self> {
        Ok(Self::with(address, None, name, mod_version, Identidad::de_archivo(account)?))
    }

    /// Makes or joins a match through the server on the internet.
    fn remote(server: (String, Clave), goal: Goal, mod_version: String, account: &Path) -> std::io::Result<Self> {
        let me = Self::with(server.0, Some(server.1), random_name(), mod_version, Identidad::de_archivo(account)?);
        // until the server gives one, an empty code
        let code = if let Goal::Join(code) = &goal { code.clone() } else { String::new() };
        Ok(Self { code: Some(code), goal: Some(goal), ..me })
    }

    /// Opens a match in this computer, for its network, and joins it.
    fn host(mod_version: String) -> std::io::Result<Self> {
        let mut last = None;
        let everywhere = Ipv4Addr::UNSPECIFIED;
        // the tests without a window don't open anything to the network, except with OCULTA=red (to play with a real phone)
        #[cfg(feature = "fotos")]
        let everywhere = if std::env::var("OCULTA").is_ok_and(|v| v != "red") { Ipv4Addr::LOCALHOST } else { everywhere };
        for port in codigo::PUERTO..codigo::PUERTO + codigo::PUERTOS {
            match Servidor::abrir((everywhere, port), Opciones::sin_guardar()) {
                Ok(server) => {
                    server.orden(&format!("version {mod_version}"));
                    let ip = match gml::network::get_local_ip() {
                        _ if everywhere.is_loopback() => everywhere,
                        Ok(std::net::IpAddr::V4(ip)) => ip,
                        _ => Ipv4Addr::LOCALHOST,
                    };
                    // an account just for this match: the guest can be another game of this computer
                    let me = Self::with(format!("127.0.0.1:{port}"), None, "Anfitrion".into(), mod_version, Identidad::nueva());
                    return Ok(Self { code: codigo::de_direccion(SocketAddrV4::new(ip, port)), server: Some(server), ..me });
                },
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap())
    }

    fn join(address: SocketAddrV4, mod_version: String, account: &Path) -> std::io::Result<Self> {
        let me = Self::with(address.to_string(), None, random_name(), mod_version, Identidad::de_archivo(account)?);
        Ok(Self { code: codigo::de_direccion(address), ..me })
    }

    /// Opens a match in this computer for someone on the internet: each player gives a code to the other.
    fn host_direct(mod_version: String) -> std::io::Result<Self> {
        let server = Servidor::abrir((Ipv4Addr::LOCALHOST, 0), Opciones::sin_guardar())?;
        server.orden(&format!("version {mod_version}"));
        let port = server.direccion.port();
        let direct = Directo::crear(port, direct_options())?;
        let me = Self::with(format!("127.0.0.1:{port}"), None, "Anfitrion".into(), mod_version, Identidad::nueva());
        // the code comes when the public address is known
        Ok(Self { code: Some(String::new()), server: Some(server), direct: Some(direct), ..me })
    }

    fn join_direct(host: codigo::Directo, mod_version: String, account: &Path) -> std::io::Result<Self> {
        let direct = Directo::unirse(host, direct_options())?;
        let address = direct.puerta().map_or(String::new(), |p| p.to_string());
        let identidad = Identidad::de_archivo(account)?;
        let me = Self::with_when(address, None, random_name(), mod_version, identidad, Some(direct.unido()));
        Ok(Self { code: Some(String::new()), direct: Some(direct), ..me })
    }

    /// Takes the code as soon as there is one and looks at how the call to the other player is going.
    fn direct_step(&mut self) -> Option<String> {
        let direct = self.direct.as_ref().filter(|_| !self.rejected)?;
        if self.code.as_ref().map_or(false, |c| c.is_empty()) {
            self.code = Some(direct.codigo().unwrap_or_default());
        }
        let state = direct.estado();
        self.calling = if direct.completo() && state != directo::Estado::Unido { self.calling.or(Some(Instant::now())) } else { None };
        match state {
            directo::Estado::SinInternet => {
                self.rejected = true;
                Some("No hay conexión a internet".into())
            },
            directo::Estado::Dificil if !self.warned => {
                self.warned = true;
                Some("Tu internet puede no permitir la conexión directa".into())
            },
            // one code was not enough: the router of the host doesn't let the call in
            _ if self.server.is_none() && !self.asked && self.calling.map_or(false, |t| t.elapsed() > DIRECT_ALONE) => {
                self.asked = true;
                Some("Pásale tu código al anfitrión para que lo escriba".into())
            },
            // the guest can't know whether the host has written the code yet
            _ if self.server.is_some() && !self.warned && self.calling.map_or(false, |t| t.elapsed() > DIRECT_SILENT) => {
                self.warned = true;
                Some("Tu compañero no contesta. Revisen los códigos".into())
            },
            _ => None,
        }
    }

    fn with(address: String, server: Option<Clave>, name: String, mod_version: String, identidad: Identidad) -> Self {
        Self::with_when(address, server, name, mod_version, identidad, None)
    }

    fn with_when(
        address: String,
        server: Option<Clave>,
        name: String,
        mod_version: String,
        identidad: Identidad,
        cuando: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self {
            client: Cliente::conectar(Ajustes {
                direccion: address,
                servidor: server,
                nombre: name,
                version_mod: mod_version,
                identidad,
                cuando,
            }),
            connected: false,
            rejected: false,
            lost: None,
            admin: false,
            id: 0,
            room: None,
            rooms: Vec::new(),
            received: VecDeque::new(),
            answer: String::new(),
            pictures: Pictures::default(),
            code: None,
            goal: None,
            since: Instant::now(),
            server: None,
            direct: None,
            warned: false,
            asked: false,
            calling: None,
        }
    }

    /// Reads what has arrived. Returns a message for the player, if there is something to say.
    fn step(&mut self) -> Option<String> {
        let mut message = self.direct_step();
        while let Some(event) = self.client.evento() {
            match event {
                // the match is over: only what the server had to say about it is left
                Evento::Aviso(text) => message = Some(text),
                _ if self.rejected => {},
                Evento::Conectado { id, admin, reanudada } => {
                    (self.connected, self.id, self.admin, self.lost) = (true, id, admin, None);
                    if !reanudada {
                        self.room = None;
                        self.received.clear();
                        match &self.goal {
                            Some(Goal::Create) => self.client.crear_privada(),
                            Some(Goal::Join(code)) => self.client.entrar_con(code),
                            None => {},
                        }
                    }
                    message = Some(match (reanudada, self.direct.is_some() && self.server.is_some()) {
                        (true, _) => "Conexión recuperada".into(),
                        (_, true) => "Partida creada. Pásale tu código a tu compañero".into(),
                        _ => "Conectado al multijugador".into(),
                    });
                },
                Evento::Cortado(_) => {
                    if self.connected {
                        self.lost = Some(Instant::now());
                    }
                    self.connected = false;
                    message = Some("Se perdió la conexión. Reconectando...".into());
                },
                Evento::Rechazado(reason) => {
                    (self.connected, self.rejected, self.room) = (false, true, None);
                    message = Some(reason);
                },
                Evento::Sala(room) => {
                    if self.code.is_some() && self.room.is_some() && room.is_none() {
                        (self.connected, self.rejected) = (false, true);
                        message = Some("El anfitrión se fue. La partida se cerró".into());
                    }
                    if let Some(text) = self.news(room.as_ref()) {
                        message = Some(text);
                    }
                    if let (Some(Goal::Create), Some(room)) = (&self.goal, &room) {
                        self.code = Some(room.codigo.clone());
                    }
                    self.room = room;
                },
                Evento::Salas(rooms) => self.rooms = rooms,
                Evento::Datos { datos, .. } if datos.first() == Some(&PICTURE) => {
                    if self.pictures.unpack(&datos) {
                        self.client.enviar(vec![PICTURE_SEEN]);
                    }
                },
                Evento::Datos { datos, .. } if datos[..] == [PICTURE_SEEN] => {
                    self.pictures.waiting = self.pictures.waiting.saturating_sub(1);
                },
                Evento::Datos { de, datos } => {
                    // of the positions of a player only the last one counts: they pile up during a battle
                    if datos.starts_with(b"P;") {
                        self.received.retain(|(from, old)| *from != de || !old.starts_with(b"P;"));
                    }
                    if self.received.len() >= MAX_WAITING {
                        self.received.pop_front();
                    }
                    self.received.push_back((de, datos));
                },
                Evento::Respuesta(text) => self.answer = text,
            }
        }
        // with a code, the server is the game of the host: it doesn't come back once it has closed
        let (limit, reason) = match self.goal {
            None => (HOST_GONE, "El anfitrión se fue. La partida se cerró"),
            Some(_) => (SERVER_GONE, "No volvió la conexión. La partida se cerró"),
        };
        if self.code.is_some() && !self.rejected && self.lost.map_or(false, |t| t.elapsed() > limit) {
            (self.rejected, self.room) = (true, None);
            message = Some(reason.into());
        }
        let never = self.goal.is_some() && !self.connected && !self.rejected && self.lost.is_none();
        if never && self.since.elapsed() > SERVER_SILENT {
            self.rejected = true;
            message = Some("El servidor no responde".into());
        }
        message
    }

    /// What changed for the other players between the room as it was and as it is now.
    fn news(&self, now: Option<&InfoSala>) -> Option<String> {
        let (old, now) = (self.room.as_ref(), now?);
        let name = |p: &InfoJugador| if self.code.is_some() { "Tu compañero".to_string() } else { p.nombre.clone() };
        let before = |id| old.and_then(|r| r.jugadores.iter().find(|p| p.id == id));
        let gone = old.into_iter().flat_map(|r| &r.jugadores).find(|p| now.jugadores.iter().all(|n| n.id != p.id));
        if let Some(p) = gone {
            return Some(format!("{} salió de la partida", name(p)));
        }
        now.jugadores.iter().filter(|p| p.id != self.id).find_map(|p| match (before(p.id), p.conectado) {
            (None, _) => Some(format!("{} entró en la partida", name(p))),
            (Some(b), false) if b.conectado => Some(format!("{} se desconectó. Esperando a que vuelva", name(p))),
            (Some(b), true) if !b.conectado => Some(format!("{} volvió", name(p))),
            _ => None,
        })
    }

    /// How long a message takes to reach the other player and be answered, in milliseconds.
    fn delay(&self) -> f64 {
        // without a server in between there is only one way to go, and the host is at no distance of its own server
        self.direct.as_ref().map_or_else(|| 2.0 * self.client.latencia().1, Directo::vuelta)
    }

    /// Whether this player made the match.
    fn made(&self) -> bool {
        self.server.is_some() || matches!(self.goal, Some(Goal::Create))
    }

    fn player(&self, slot: i32) -> Option<&InfoJugador> {
        self.room.as_ref()?.jugadores.get(usize::try_from(slot).ok()?)
    }
}

/// The tests can stay inside this computer, with a connection as bad as they want: `DIRECTO=local,delay,lost per 1000`.
fn direct_options() -> directo::Opciones {
    #[cfg(feature = "fotos")]
    if let Ok(text) = std::env::var("DIRECTO") {
        let n: Vec<u16> = text.split(',').skip(1).filter_map(|n| n.parse().ok()).collect();
        let prueba = (n.len() == 2).then(|| directo::Prueba { ida: Duration::from_millis(n[0].into()), perdidas_por_mil: n[1] });
        return directo::Opciones { local: text.starts_with("local"), prueba };
    }
    directo::Opciones::default()
}

fn random_name() -> String {
    format!("J{:08x}", u32::from_le_bytes(al_azar()))
}

impl Game {
    /// Called every time the game looks at the keyboard, also in the middle of dialogs.
    pub fn online_step(&mut self) {
        if let Some(message) = self.online.as_mut().and_then(Online::step) {
            // the letters of these messages have no accents
            let plain = |c| match c {
                'á' => 'a',
                'é' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' | 'ü' => 'u',
                'ñ' => 'n',
                '«' | '»' => '"',
                c => c,
            };
            self.show_toast(message.chars().map(plain).collect::<String>());
        }
    }

    /// The game is closing: leaves the match and waits the moment that the others need to know it.
    pub fn online_close(&mut self) {
        if let Some(Online { client, server, direct: _direct, .. }) = self.online.take() {
            client.despedirse();
            std::thread::sleep(Duration::from_millis(if server.is_some() { 600 } else { 300 }));
        }
    }

    fn online_text(&self, text: &str) -> Value {
        Value::from(self.encoding.encode(text).0.into_owned())
    }

    /// mplay_init_tcpip(code): joins the match of that code; with "" it opens one here and with "*" in the server
    /// on the internet. With "+" it opens one here for someone on the internet, and "+code" gives it the code of the
    /// other player. False if it can't.
    pub fn rp_net_abrir(&mut self, args: &[Value]) -> gml::Result<Value> {
        let code = args.first().map_or(String::new(), |v| self.decode_value(v));
        if let Some(other) = code.strip_prefix('+').filter(|c| !c.is_empty()) {
            let direct = self.online.as_mut().filter(|o| o.server.is_some() && o.direct.is_some());
            return Ok(direct
                .map_or(false, |o| {
                    (o.warned, o.calling) = (false, None);
                    o.direct.as_ref().map_or(false, |d| d.companero(other))
                })
                .into());
        }
        self.rp_net_cerrar(&[])?;
        let version = self.online_setup.version.clone();
        let result = match (&self.online_setup.account, code.as_str()) {
            (None, _) => Err("aquí no se puede jugar en línea".to_string()),
            (_, "") => Online::host(version).map_err(|e| e.to_string()),
            (_, "+") => Online::host_direct(version).map_err(|e| e.to_string()),
            (Some(account), "*") => match self.online_setup.server() {
                Some(server) => Online::remote(server, Goal::Create, version, account).map_err(|e| e.to_string()),
                None => Err("falta el servidor para jugar por internet".into()),
            },
            (Some(account), code) if codigo::Directo::leer(code).map_or(false, |c| c.anfitrion) => {
                let host = codigo::Directo::leer(code).unwrap();
                Online::join_direct(host, version, account).map_err(|e| e.to_string())
            },
            (Some(account), code) => match codigo::a_direccion(code) {
                Some(address) => Online::join(address, version, account).map_err(|e| e.to_string()),
                None => match (codigo::limpio(code), self.online_setup.server()) {
                    (Some(code), Some(server)) => {
                        Online::remote(server, Goal::Join(code), version, account).map_err(|e| e.to_string())
                    },
                    _ => return Ok(gml::FALSE.into()),
                },
            },
        };
        match result {
            Ok(online) => self.online = Some(online),
            Err(e) => self.show_toast(format!("Multijugador: {e}")),
        }
        Ok(self.online.is_some().into())
    }

    /// mplay_end(): leaves the match; if it was opened here, it ends for everyone.
    pub fn rp_net_cerrar(&mut self, _args: &[Value]) -> gml::Result<Value> {
        if let Some(Online { client, server, direct, .. }) = self.online.take() {
            client.despedirse();
            // the server has to live long enough to tell the others
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                drop(server);
                if direct.is_some() {
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
        }
        Ok(gml::TRUE.into())
    }

    /// mplay_data_mode(on): starts or stops showing this game to the other player.
    pub fn rp_net_transmitir(&mut self, args: &[Value]) -> gml::Result<Value> {
        let sending = args.first().map_or(false, |v| v.round() != 0);
        if let Some(o) = &mut self.online {
            o.pictures = Pictures { sending, small: o.goal.is_some() || o.direct.is_some(), ..Default::default() };
        }
        Ok(self.online.is_some().into())
    }

    /// mplay_data_read(): draws what the other game shows over the frame. False if nothing has arrived.
    pub fn rp_net_mostrar(&mut self, _args: &[Value]) -> gml::Result<Value> {
        let Some(p) = self.online.as_mut().map(|o| &mut o.pictures) else { return Ok(gml::FALSE.into()) };
        if p.sending || p.last.is_empty() {
            return Ok(gml::FALSE.into())
        }
        let new = std::mem::take(&mut p.new);
        self.renderer.show_picture(new.then(|| (&p.last[..], p.size.0, p.size.1)));
        Ok(gml::TRUE.into())
    }

    /// Called after each frame is drawn.
    pub fn online_capture(&mut self) {
        let Some(o) = self.online.as_mut().filter(|o| o.pictures.sending && o.room.is_some()) else { return };
        let recent = o.pictures.when.map_or(false, |t| t.elapsed() < Duration::from_millis(20));
        // what fits in the round trips of both players (the other one is about as far as this one)
        let far = (o.delay() / 33.0) as u32;
        if recent || o.pictures.waiting >= (PICTURES_WAITING + far).min(PICTURES_WAITING_MAX) {
            return
        }
        #[cfg(feature = "fotos")]
        let start = Instant::now();
        let (rgba, w, h) = self.renderer.frame_pixels();
        #[cfg(feature = "fotos")]
        if let Some(mut f) = std::env::var_os("VOLCAR").and_then(|p| std::fs::OpenOptions::new().append(true).create(true).open(p).ok()) {
            if f.metadata().map_or(false, |m| m.len() < 900_000_000) {
                let _ = f.write_all(&[&w.to_le_bytes()[..], &h.to_le_bytes()[..], &rgba[..]].concat());
            }
        }
        if let Some(messages) = o.pictures.pack(rgba, (w, h)) {
            #[cfg(feature = "fotos")]
            eprintln!(
                "[imagen] {} us, {} bytes, {} ms desde la anterior",
                start.elapsed().as_micros(),
                messages.iter().map(Vec::len).sum::<usize>(),
                o.pictures.when.map_or(0, |t| t.elapsed().as_millis())
            );
            o.pictures.when = Some(Instant::now());
            o.pictures.waiting += 1;
            messages.into_iter().for_each(|m| drop(o.client.enviar(m)));
        }
    }

    /// mplay_session_name(): code of the match, or "" if there is none.
    pub fn rp_net_codigo(&self, _args: &[Value]) -> gml::Result<Value> {
        Ok(self.online_text(self.online.as_ref().and_then(|o| o.code.as_deref()).unwrap_or("")))
    }

    /// mplay_connect_status(): 0 = off, 1 = connecting, 2 = connected, 3 = the server said no.
    pub fn rp_net_estado(&self, _args: &[Value]) -> gml::Result<Value> {
        Ok(self.online.as_ref().map_or(0, |o| if o.rejected { 3 } else { 1 + i32::from(o.connected) }).into())
    }

    /// mplay_session_status(what): "id", "admin", "creador", "internet" (if there is a server for it), "sala", "jugadores", "anfitrion", "esperando", "maximo",
    /// "directo" (0 = it isn't, 1 = looking for the code, 2 = the code of the other player is missing, 3 = calling, 4 = joined),
    /// "latencia" (round trip to the server in milliseconds).
    pub fn rp_net_dato(&self, args: &[Value]) -> gml::Result<Value> {
        let what = args.first().map_or(String::new(), |v| self.decode_value(v));
        if what == "internet" {
            return Ok(self.online_setup.server().is_some().into());
        }
        let Some(o) = &self.online else { return Ok((-1).into()) };
        if what == "latencia" {
            return Ok(o.client.latencia().1.max(o.direct.as_ref().map_or(0.0, Directo::vuelta)).into());
        }
        let room = |f: &dyn Fn(&InfoSala) -> i32| o.room.as_ref().map_or(-1, f);
        Ok(match what.as_str() {
            "directo" => match &o.direct {
                None => 0,
                Some(d) if d.estado() == directo::Estado::Unido => 4,
                Some(d) if d.completo() => 3,
                Some(d) => 1 + i32::from(d.codigo().is_some()),
            },
            "id" => o.id as i32,
            "admin" => o.admin.into(),
            "creador" => o.made().into(),
            "sala" => room(&|r| r.id as i32),
            "jugadores" => room(&|r| r.jugadores.len() as i32),
            "anfitrion" => room(&|r| r.anfitrion as i32),
            "esperando" => o.received.len() as i32,
            "maximo" => MAX_JUGADORES as i32,
            _ => -1,
        }
        .into())
    }

    /// mplay_player_name(slot): "id|connected|name" of a player of the room, or "".
    pub fn rp_net_jugador(&self, args: &[Value]) -> gml::Result<Value> {
        let slot = args.first().map_or(-1, |v| v.round());
        let player = self.online.as_ref().and_then(|o| o.player(slot));
        Ok(self.online_text(&player.map_or(String::new(), |p| format!("{}|{}|{}", p.id, u8::from(p.conectado), p.nombre))))
    }

    /// mplay_session_find(): asks for the rooms and returns the last list, one "id|players|name" per line.
    pub fn rp_net_salas(&mut self, _args: &[Value]) -> gml::Result<Value> {
        let Some(o) = &self.online else { return Ok(self.online_text("")) };
        o.client.pedir_salas();
        let list: Vec<_> = o.rooms.iter().map(|r| format!("{}|{}|{}", r.id, r.jugadores.len(), r.nombre)).collect();
        Ok(self.online_text(&list.join("\n")))
    }

    /// mplay_session_create(name), mplay_session_join(room), mplay_session_end()
    pub fn rp_net_crear(&mut self, args: &[Value]) -> gml::Result<Value> {
        let name = args.first().map_or(String::new(), |v| self.decode_value(v));
        self.with_client(|c| c.crear_sala(&name))
    }

    pub fn rp_net_entrar(&mut self, args: &[Value]) -> gml::Result<Value> {
        // through the internet the player is only in the room of its code
        if self.online.as_ref().map_or(false, |o| o.goal.is_some()) {
            return Ok(gml::TRUE.into());
        }
        let room = args.first().map_or(0, |v| v.round());
        self.with_client(|c| c.entrar(room.max(0) as u32))
    }

    pub fn rp_net_salir(&mut self, _args: &[Value]) -> gml::Result<Value> {
        self.with_client(Cliente::salir)
    }

    /// mplay_message_send_guaranteed(text): sends a string to the rest of the room, in order and without losing any.
    pub fn rp_net_enviar(&mut self, args: &[Value]) -> gml::Result<Value> {
        let bytes = match args.first() {
            Some(Value::Str(s)) => s.as_ref().to_vec(),
            _ => return Ok(gml::FALSE.into()),
        };
        Ok(self.online.as_ref().map_or(false, |o| o.room.is_some() && o.client.enviar(bytes)).into())
    }

    /// mplay_message_receive(): next message as "id|text", or "" if there is none.
    pub fn rp_net_recibir(&mut self, _args: &[Value]) -> gml::Result<Value> {
        let next = self.online.as_mut().and_then(|o| o.received.pop_front());
        Ok(next.map_or(Vec::new(), |(from, data)| [format!("{from}|").as_bytes(), &data].concat()).into())
    }

    /// mplay_data_write(text): administrator order. With "" it returns the last answer instead.
    pub fn rp_net_orden(&mut self, args: &[Value]) -> gml::Result<Value> {
        let order = args.first().map_or(String::new(), |v| self.decode_value(v));
        if order.is_empty() {
            let answer = self.online.as_mut().map_or(String::new(), |o| std::mem::take(&mut o.answer));
            return Ok(self.online_text(&answer));
        }
        self.with_client(|c| c.orden(&order))
    }

    fn decode_value(&self, value: &Value) -> String {
        match value {
            Value::Str(s) => self.decode_str(s.as_ref()).into_owned(),
            v => v.to_string(),
        }
    }

    fn with_client(&self, f: impl FnOnce(&Cliente)) -> gml::Result<Value> {
        let ready = self.online.as_ref().filter(|o| o.connected);
        if let Some(o) = ready {
            f(&o.client);
        }
        Ok(ready.is_some().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_arrive_the_same() {
        let (mut a, mut b) = (Pictures::default(), Pictures::default());
        // noise, so that it needs several messages
        let mut seed = 7u32;
        let mut picture: Vec<u8> = (0..320 * 180 * 4)
            .map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                if i % 4 == 3 { 255 } else { (seed >> 24) as u8 }
            })
            .collect();
        for step in 0..3usize {
            picture[step * 40] ^= 90;
            let messages = a.pack(picture.clone(), (320, 180)).unwrap();
            assert!(messages.iter().all(|m| m.len() <= MAX_DATOS));
            assert_eq!(messages.len() > 1, step == 0);
            let done: Vec<_> = messages.iter().map(|m| b.unpack(m)).collect();
            assert!(done.iter().rev().skip(1).all(|d| !d) && *done.last().unwrap());
            assert!(b.last == picture && b.size == (320, 180));
        }
        assert!(a.pack(picture.clone(), (320, 180)).is_none());
        // what doesn't make sense is ignored
        assert!(!b.unpack(&[PICTURE]) && !b.unpack(&[PICTURE, 1, 0, 9, 9, 9, 9, 1, 2]) && !b.unpack(&[PICTURE, 1]));
        assert!(b.last == picture);
    }

    #[test]
    fn small_pictures_arrive_close_enough() {
        let (mut a, mut b) = (Pictures { small: true, ..Default::default() }, Pictures::default());
        let mut picture: Vec<u8> = (0..321 * 181).flat_map(|i| [i as u8, (i / 7) as u8, (i / 321) as u8, 255]).collect();
        for step in 0..4usize {
            picture.iter_mut().skip(step * 4000).take(900).filter(|v| **v < 200).for_each(|v| *v += 40);
            picture.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            let messages = a.pack(picture.clone(), (321, 181)).unwrap();
            let done: Vec<_> = messages.iter().map(|m| b.unpack(m)).collect();
            assert!(*done.last().unwrap() && b.last == a.last && b.size == (321, 181));
            assert!(b.last.iter().zip(&picture).all(|(x, y)| x.abs_diff(*y) <= CLOSE));
        }
        // without changes there is nothing to send: what is lost with 16 bits doesn't count as one
        assert!(a.pack(picture, (321, 181)).is_none());
        // marks without their colours
        let bad = Pictures::messages(SMALL, (8, 1), &[255], flate2::Compression::fast()).unwrap();
        assert!(!b.unpack(&bad[0]) && b.size == (321, 181));
    }
}
