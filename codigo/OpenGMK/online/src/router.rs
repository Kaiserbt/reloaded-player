//! Pedirle al router que deje pasar un puerto (UPnP), para que baste el código de quien creó la partida.
//!
//! Lo entienden muchos routers de casa, y es lo mismo que usan las consolas. El puerto se cierra al terminar la
//! partida y, si el juego se cortó, caduca solo en dos horas en los routers que saben hacerlo.

use crate::protocolo::al_azar;
use std::{
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket},
    time::{Duration, Instant},
};

const GRUPO: (Ipv4Addr, u16) = (Ipv4Addr::new(239, 255, 255, 250), 1900);
const BUSCAR: Duration = Duration::from_millis(1500);
const PACIENCIA: Duration = Duration::from_secs(2);
const DURA: u32 = 7200;
/// Cada cuánto hay que pedirlo otra vez.
pub const RENOVAR: Duration = Duration::from_secs(3000);

/// Un puerto abierto en el router. Se cierra con `cerrar`.
pub struct Puerto {
    router: SocketAddrV4,
    ruta: String,
    servicio: String,
    mio: Ipv4Addr,
    interno: u16,
    /// Por dónde se llega desde fuera, según el router.
    pub fuera: SocketAddrV4,
}

impl Puerto {
    /// Abre un puerto que lleve al de este equipo. Tarda un par de segundos si el router no contesta.
    pub fn abrir(interno: u16) -> Option<Self> {
        buscar(GRUPO.into(), BUSCAR).into_iter().find_map(|(router, ruta)| Self::abrir_en(router, &ruta, interno))
    }

    fn abrir_en(router: SocketAddrV4, ruta: &str, interno: u16) -> Option<Self> {
        let (mio, descripcion) = pedir(router, &format!("GET {ruta} HTTP/1.0\r\nHost: {router}\r\n\r\n")).ok()?;
        servicios(&descripcion).into_iter().find_map(|(servicio, control)| {
            let ruta = ruta_en(router, &control)?;
            let mut p = Self { router, ruta, servicio, mio, interno, fuera: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0) };
            let ip = etiqueta(&p.orden("GetExternalIPAddress", "").ok()?, "NewExternalIPAddress")?.trim().parse().ok()?;
            // el mismo número suele estar libre; si no, otro cualquiera
            let otros = (0..3).map(|_| 20000 + u16::from_le_bytes(al_azar()) % 40000);
            let puerto = std::iter::once(interno).chain(otros).find(|n| p.poner(*n))?;
            p.fuera = SocketAddrV4::new(ip, puerto);
            Some(p)
        })
    }

    fn poner(&self, fuera: u16) -> bool {
        // algunos solo saben abrirlo sin plazo
        [DURA, 0].into_iter().any(|dura| {
            let datos = format!(
                "<NewRemoteHost></NewRemoteHost><NewExternalPort>{fuera}</NewExternalPort><NewProtocol>UDP</NewProtocol>\
                 <NewInternalPort>{}</NewInternalPort><NewInternalClient>{}</NewInternalClient><NewEnabled>1</NewEnabled>\
                 <NewPortMappingDescription>Reloaded Player</NewPortMappingDescription><NewLeaseDuration>{dura}</NewLeaseDuration>",
                self.interno, self.mio
            );
            self.orden("AddPortMapping", &datos).is_ok()
        })
    }

    pub fn renovar(&self) {
        self.poner(self.fuera.port());
    }

    pub fn cerrar(&self) {
        let datos = format!(
            "<NewRemoteHost></NewRemoteHost><NewExternalPort>{}</NewExternalPort><NewProtocol>UDP</NewProtocol>",
            self.fuera.port()
        );
        let _ = self.orden("DeletePortMapping", &datos);
    }

    fn orden(&self, cual: &str, datos: &str) -> io::Result<String> {
        let s = &self.servicio;
        let cuerpo = format!(
            "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{cual} xmlns:u=\"{s}\">{datos}</u:{cual}></s:Body></s:Envelope>"
        );
        let pedido = format!(
            "POST {} HTTP/1.0\r\nHost: {}\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nSOAPAction: \"{s}#{cual}\"\r\nContent-Length: {}\r\n\r\n{cuerpo}",
            self.ruta, self.router, cuerpo.len()
        );
        pedir(self.router, &pedido).map(|r| r.1)
    }
}

/// Los routers que contestan: dónde está su descripción. Solo vale la del propio equipo que contesta, y de una red de casa.
fn buscar(grupo: SocketAddr, cuanto: Duration) -> Vec<(SocketAddrV4, String)> {
    let mut lista = Vec::new();
    let Ok(s) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return lista };
    let _ = s.set_read_timeout(Some(Duration::from_millis(100)));
    let (inicio, mut otra) = (Instant::now(), Duration::ZERO);
    let mut b = [0; 2048];
    while inicio.elapsed() < cuanto {
        if inicio.elapsed() >= otra {
            otra += Duration::from_millis(600);
            for v in 1..=2 {
                let m = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\n\
                     ST: urn:schemas-upnp-org:device:InternetGatewayDevice:{v}\r\n\r\n"
                );
                let _ = s.send_to(m.as_bytes(), grupo);
            }
        }
        let Ok((n, SocketAddr::V4(de))) = s.recv_from(&mut b) else { continue };
        let texto = String::from_utf8_lossy(&b[..n]).into_owned();
        let sitio = texto.lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case("location"));
        if let Some((router, ruta)) = sitio.and_then(|(_, u)| partir(u.trim())) {
            if router.ip() == de.ip() && (de.ip().is_private() || de.ip().is_loopback()) {
                lista.push((router, ruta));
                break;
            }
        }
    }
    lista
}

/// http://1.2.3.4:80/ruta
fn partir(url: &str) -> Option<(SocketAddrV4, String)> {
    let resto = url.strip_prefix("http://")?;
    let (donde, ruta) = resto.split_once('/').unwrap_or((resto, ""));
    let d = donde.parse().ok().or_else(|| Some(SocketAddrV4::new(donde.parse().ok()?, 80)))?;
    limpia(ruta).then(|| (d, format!("/{ruta}")))
}

fn limpia(ruta: &str) -> bool {
    ruta.bytes().all(|c| c.is_ascii_graphic())
}

/// La dirección de control, que puede venir entera o solo la ruta. Nunca la de otro equipo.
fn ruta_en(router: SocketAddrV4, control: &str) -> Option<String> {
    if control.starts_with("http://") {
        return partir(control).filter(|(r, _)| *r == router).map(|r| r.1);
    }
    limpia(control).then(|| format!("/{}", control.trim_start_matches('/')))
}

/// Los servicios que abren puertos: tipo y dirección de control.
fn servicios(xml: &str) -> Vec<(String, String)> {
    xml.split("<service>")
        .skip(1)
        .filter_map(|s| {
            let s = s.split("</service>").next()?;
            let tipo = etiqueta(s, "serviceType")?.trim().to_string();
            let sirve = ["urn:schemas-upnp-org:service:WANIPConnection:", "urn:schemas-upnp-org:service:WANPPPConnection:"];
            let bien = sirve.iter().any(|t| tipo.strip_prefix(t).is_some_and(|v| v.len() == 1));
            bien.then_some((tipo, etiqueta(s, "controlURL")?.trim().to_string()))
        })
        .collect()
}

fn etiqueta<'a>(xml: &'a str, nombre: &str) -> Option<&'a str> {
    let (_, resto) = xml.split_once(&format!("<{nombre}>"))?;
    Some(resto.split_once(&format!("</{nombre}>"))?.0)
}

/// Lo que contesta, sin la cabeza, y qué dirección tiene este equipo para él.
fn pedir(router: SocketAddrV4, pedido: &str) -> io::Result<(Ipv4Addr, String)> {
    let mal = |t: &str| io::Error::new(io::ErrorKind::InvalidData, t.to_string());
    let mut s = TcpStream::connect_timeout(&router.into(), PACIENCIA)?;
    s.set_read_timeout(Some(PACIENCIA))?;
    s.set_write_timeout(Some(PACIENCIA))?;
    let IpAddr::V4(mio) = s.local_addr()?.ip() else { return Err(mal("dirección")) };
    s.write_all(pedido.as_bytes())?;
    let mut b = Vec::new();
    // si no cierra, vale lo que haya llegado
    let _ = s.take(1 << 18).read_to_end(&mut b);
    let texto = String::from_utf8_lossy(&b).into_owned();
    let (cabeza, cuerpo) = texto.split_once("\r\n\r\n").ok_or_else(|| mal("respuesta"))?;
    if cabeza.split(' ').nth(1) != Some("200") {
        return Err(mal(cabeza.lines().next().unwrap_or("")));
    }
    Ok((mio, cuerpo.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, sync::mpsc, thread};

    /// Un router de mentira en este equipo: el primer puerto está ocupado y solo sabe abrir sin plazo.
    #[test]
    fn abre_y_cierra() {
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let (grupo, web) = (udp.local_addr().unwrap(), tcp.local_addr().unwrap());
        thread::spawn(move || {
            let mut b = [0; 1024];
            let (_, de) = udp.recv_from(&mut b).unwrap();
            udp.send_to(format!("HTTP/1.1 200 OK\r\nLocation: http://{web}/d.xml\r\n\r\n").as_bytes(), de).unwrap();
        });
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for mut s in tcp.incoming().flatten() {
                s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
                let mut b = Vec::new();
                let _ = s.read_to_end(&mut b);
                let p = String::from_utf8(b).unwrap();
                let servicio = "urn:schemas-upnp-org:service:WANIPConnection:1";
                let (estado, cuerpo) = if p.starts_with("GET /d.xml ") {
                    ("200 OK", format!("<service><serviceType>urn:x:Otro:1</serviceType><controlURL>/no</controlURL></service>\
                        <service><serviceType>{servicio}</serviceType><controlURL>/c</controlURL></service>"))
                } else if p.contains("#GetExternalIPAddress") {
                    ("200 OK", "<NewExternalIPAddress>9.8.7.6</NewExternalIPAddress>".into())
                } else if p.contains("<NewExternalPort>27965<") || !p.contains("Delete") && !p.contains("<NewLeaseDuration>0<") {
                    ("500 Error", "<errorCode>718</errorCode>".into())
                } else {
                    tx.send(p).unwrap();
                    ("200 OK", String::new())
                };
                let _ = s.write_all(format!("HTTP/1.1 {estado}\r\n\r\n{cuerpo}").as_bytes());
            }
        });
        let (router, ruta) = buscar(grupo, BUSCAR).remove(0);
        let p = Puerto::abrir_en(router, &ruta, 27965).unwrap();
        assert_eq!(*p.fuera.ip(), Ipv4Addr::new(9, 8, 7, 6));
        assert_ne!(p.fuera.port(), 27965);
        let alta = rx.recv().unwrap();
        assert!(alta.contains("<NewInternalPort>27965<") && alta.contains("<NewInternalClient>127.0.0.1<"));
        p.cerrar();
        assert!(rx.recv().unwrap().contains(&format!("<NewExternalPort>{}<", p.fuera.port())));
    }

    #[test]
    fn no_se_va_a_otro_equipo() {
        let r = "192.168.1.1:80".parse().unwrap();
        assert_eq!(ruta_en(r, "http://192.168.1.1/x"), Some("/x".into()));
        assert_eq!(ruta_en(r, "http://8.8.8.8/x"), None);
        assert_eq!(ruta_en(r, "/x\r\nHost: y"), None);
        assert_eq!(partir("http://192.168.1.1:5000"), Some(("192.168.1.1:5000".parse().unwrap(), "/".into())));
        assert_eq!(partir("https://192.168.1.1/"), None);
    }
}
