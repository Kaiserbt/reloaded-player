use rp_online::{
    canal,
    cliente::{Ajustes, Cliente, Evento, Identidad},
    protocolo::*,
    servidor::{de_hex, Opciones, Servidor},
    simulador::{Red, Simulador},
};
use std::{
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

static N: AtomicU32 = AtomicU32::new(0);
const PLAZO: Duration = Duration::from_secs(15);

fn carpeta() -> PathBuf {
    let n = N.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("rp-online-{}-{n}", std::process::id()))
}

fn servidor() -> Servidor {
    Servidor::abrir("127.0.0.1:0", Opciones::en(carpeta())).unwrap()
}

fn con(d: SocketAddr, nombre: &str, identidad: &Identidad) -> Cliente {
    Cliente::conectar(Ajustes {
        direccion: d.to_string(),
        servidor: None,
        nombre: nombre.into(),
        version_mod: "10.65".into(),
        identidad: identidad.clone(),
        cuando: None,
    })
}

fn hasta<T>(c: &Cliente, mut f: impl FnMut(Evento) -> Option<T>) -> T {
    let fin = Instant::now() + PLAZO;
    let mut vistos = Vec::new();
    while Instant::now() < fin {
        if let Some(e) = c.esperar(Duration::from_millis(100)) {
            vistos.push(format!("{e:?}"));
            if let Some(r) = f(e) {
                return r;
            }
        }
    }
    panic!("no llegó lo esperado; llegó {vistos:?}");
}

fn conectado(c: &Cliente) -> (u32, bool, bool) {
    hasta(c, |e| match e {
        Evento::Conectado { id, admin, reanudada } => Some((id, admin, reanudada)),
        _ => None,
    })
}

fn rechazo(c: &Cliente) -> String {
    hasta(c, |e| if let Evento::Rechazado(m) = e { Some(m) } else { None })
}

fn sala_de(c: &Cliente, n: usize) -> InfoSala {
    hasta(c, |e| match e {
        Evento::Sala(Some(s)) if s.jugadores.len() == n => Some(s),
        _ => None,
    })
}

fn datos(c: &Cliente) -> Vec<u8> {
    hasta(c, |e| if let Evento::Datos { datos, .. } = e { Some(datos) } else { None })
}

fn aviso(c: &Cliente) -> String {
    hasta(c, |e| if let Evento::Aviso(m) = e { Some(m) } else { None })
}

#[test]
fn sala_llena_y_sin_anfitrion() {
    let s = servidor();
    let c: Vec<Cliente> = (0..=MAX_JUGADORES).map(|i| con(s.direccion, &format!("jug{i}"), &Identidad::nueva())).collect();
    for c in &c {
        conectado(c);
    }
    c[0].crear_sala("prueba");
    let sala = sala_de(&c[0], 1).id;
    for i in 1..MAX_JUGADORES {
        c[i].entrar(sala);
        sala_de(&c[i], i + 1);
    }
    c[MAX_JUGADORES].entrar(sala);
    assert!(aviso(&c[MAX_JUGADORES]).contains("llena"));
    c[0].enviar(b"hola".to_vec());
    for i in 1..MAX_JUGADORES {
        assert_eq!(datos(&c[i]), b"hola");
    }
    // sin el anfitrión no hay sala
    c[0].salir();
    assert!(aviso(&c[1]).contains("anfitrión"));
    assert_eq!(s.orden("salas"), "No hay salas.");
}

#[test]
fn buscar_pareja() {
    let s = servidor();
    let c: Vec<Cliente> = (0..3).map(|i| con(s.direccion, &format!("jug{i}"), &Identidad::nueva())).collect();
    for c in &c {
        conectado(c);
        c.entrar(0);
        c.entrar(0); // pedirlo dos veces no la cambia
    }
    // los tres a la vez: dos juntos y el tercero en otra sala, sin que nadie se quede fuera
    let fin = Instant::now() + PLAZO;
    while s.orden("salas").matches("/2]").count() < 2 || !s.orden("salas").contains("[2/2]") {
        assert!(Instant::now() < fin, "{}", s.orden("salas"));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn nada_se_pierde_ni_se_repite_con_cortes() {
    let s = servidor();
    let red = Red { retraso: Duration::from_millis(20), perdidas_por_mil: 20, repetir: Duration::from_millis(100) };
    let sim = Simulador::abrir(s.direccion, red).unwrap();
    let (a, b) = (con(sim.direccion, "ana", &Identidad::nueva()), con(sim.direccion, "beto", &Identidad::nueva()));
    a.crear_sala("");
    b.entrar(sala_de(&a, 1).id);
    sala_de(&b, 2);
    let (mut de_a, mut de_b, mut vueltas) = (0u32, 0u32, 0);
    for i in 0..600u32 {
        a.enviar(i.to_le_bytes().to_vec());
        b.enviar(i.to_le_bytes().to_vec());
        if i % 200 == 100 {
            sim.cortar();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    for (c, n) in [(&a, &mut de_b), (&b, &mut de_a)] {
        while *n < 600 {
            hasta(c, |e| match e {
                Evento::Datos { datos, .. } => {
                    assert_eq!(datos, n.to_le_bytes(), "fuera de orden");
                    *n += 1;
                    Some(())
                },
                Evento::Conectado { reanudada, .. } => {
                    vueltas += reanudada as u32;
                    None
                },
                _ => None,
            });
        }
    }
    assert!(vueltas >= 2, "no hubo reconexiones que probar");
}

#[test]
fn quien_no_vuelve_pierde_el_sitio() {
    let s = Servidor::abrir("127.0.0.1:0", Opciones { datos: Some(carpeta()), gracia: Duration::from_millis(300) }).unwrap();
    let (a, b) = (con(s.direccion, "ana", &Identidad::nueva()), con(s.direccion, "beto", &Identidad::nueva()));
    a.crear_sala("x");
    b.entrar(sala_de(&a, 1).id);
    sala_de(&a, 2);
    drop(b);
    assert_eq!(sala_de(&a, 1).jugadores[0].nombre, "ana");
}

#[test]
fn administrar() {
    let dir = carpeta();
    let s = Servidor::abrir("127.0.0.1:0", Opciones::en(&dir)).unwrap();
    let (jefe, malo) = (Identidad::nueva(), Identidad::nueva());
    let a = con(s.direccion, "Alex", &jefe);
    assert!(!conectado(&a).1);
    let b = con(s.direccion, "malo", &malo);
    conectado(&b);
    let respuesta = |c: &Cliente| hasta(c, |e| if let Evento::Respuesta(m) = e { Some(m) } else { None });

    // nadie es administrador por entrar, y un jugador no puede dar órdenes
    b.orden("expulsar Alex");
    assert_eq!(respuesta(&b), "No eres administrador.");
    assert!(s.orden("admin alex si").contains("ahora es"));
    a.orden("admin malo si");
    assert!(respuesta(&a).contains("Solo la ventana"));

    a.orden("bloquear malo trampas");
    assert!(rechazo(&b).contains("trampas"));
    assert!(rechazo(&con(s.direccion, "malo", &malo)).contains("bloqueada"));
    assert_eq!(respuesta(&a), "malo bloqueado.");
    a.orden("registro cerrado");
    assert_eq!(respuesta(&a), "Registro cerrado.");
    a.orden("salas");
    assert_eq!(respuesta(&a), "No hay salas.");
    assert!(rechazo(&con(s.direccion, "nuevo", &Identidad::nueva())).contains("cuentas nuevas"));

    // todo sigue igual al volver a abrir el servidor
    drop((a, s));
    let s = Servidor::abrir("127.0.0.1:0", Opciones::en(&dir)).unwrap();
    assert_eq!(s.orden("cuentas"), "Alex [admin]\nmalo [bloqueada]");
    assert!(conectado(&con(s.direccion, "Alex", &jefe)).1);
    assert!(rechazo(&con(s.direccion, "nuevo", &Identidad::nueva())).contains("cuentas nuevas"));
    s.orden("desbloquear malo");
    conectado(&con(s.direccion, "malo", &malo));
}

#[test]
fn un_admin_no_toca_a_otro() {
    let s = servidor();
    let (a, b) = (con(s.direccion, "ana", &Identidad::nueva()), con(s.direccion, "beto", &Identidad::nueva()));
    conectado(&a);
    conectado(&b);
    s.orden("admin ana si");
    s.orden("admin beto si");
    a.orden("bloquear beto");
    assert!(hasta(&a, |e| if let Evento::Respuesta(m) = e { Some(m) } else { None }).contains("Solo la ventana"));
    assert!(s.orden("expulsar beto").contains("expulsado"));
    rechazo(&b);
}

#[test]
fn nombres_versiones_y_cuenta_repetida() {
    let s = servidor();
    let ana = Identidad::nueva();
    let a = con(s.direccion, "ana", &ana);
    conectado(&a);
    assert!(rechazo(&con(s.direccion, "ANA", &Identidad::nueva())).contains("en uso"));
    assert!(rechazo(&con(s.direccion, "a\tb", &Identidad::nueva())).contains("nombre"));
    // la misma cuenta en otro juego: gana el último y el primero no vuelve a intentarlo
    let otro = con(s.direccion, "ana", &ana);
    conectado(&otro);
    assert!(rechazo(&a).contains("otro sitio"));
    s.orden("version 99.0");
    assert!(rechazo(&con(s.direccion, "ana", &ana)).contains("misma versión"));
}

#[test]
fn no_se_entra_con_la_clave_de_otro() {
    let s = servidor();
    let mut t = canal::llamar(TcpStream::connect(s.direccion).unwrap(), None).unwrap();
    let hola = DelJuego::Hola {
        protocolo: PROTOCOLO,
        version_mod: String::new(),
        nombre: "falso".into(),
        clave: al_azar(),
        sesion: 0,
        recibido: 0,
    };
    t.escritor.enviar(&empaquetar(&hola).unwrap()).unwrap();
    assert!(matches!(abrir(&t.lector.recibir().unwrap()).unwrap(), DelServidor::Reto(_)));
    t.escritor.enviar(&empaquetar(&DelJuego::Firma(vec![7; 64])).unwrap()).unwrap();
    assert!(matches!(abrir(&t.lector.recibir().unwrap()).unwrap(), DelServidor::Rechazo { definitivo: true, .. }));
    assert_eq!(s.orden("cuentas"), "No hay cuentas.");
}

#[test]
fn basura_no_tumba_el_servidor() {
    let s = servidor();
    for _ in 0..20 {
        let mut t = TcpStream::connect(s.direccion).unwrap();
        let _ = std::io::Write::write_all(&mut t, &al_azar::<64>());
    }
    conectado(&con(s.direccion, "ana", &Identidad::nueva()));
}

/// La partida que abre el propio juego: sin carpeta, y quien vuelve con su cuenta recupera el sitio.
#[test]
fn partida_del_juego() {
    let s = Servidor::abrir("127.0.0.1:0", Opciones::sin_guardar()).unwrap();
    assert!(s.orden("version 10.65").contains("10.65"));
    let (a, b) = (con(s.direccion, "Jugador1", &Identidad::nueva()), Identidad::nueva());
    conectado(&a);
    a.entrar(0);
    sala_de(&a, 1);
    let uno = con(s.direccion, "J2", &b);
    conectado(&uno);
    uno.entrar(0);
    sala_de(&a, 2);
    drop(uno);
    let dos = con(s.direccion, "J3", &b);
    conectado(&dos);
    dos.entrar(0);
    sala_de(&dos, 2);
    dos.despedirse();
    sala_de(&a, 1);
    let otro = Cliente::conectar(Ajustes {
        direccion: s.direccion.to_string(),
        servidor: None,
        nombre: "J4".into(),
        version_mod: "10.60".into(),
        identidad: Identidad::nueva(),
        cuando: None,
    });
    assert!(rechazo(&otro).contains("misma versión"));
}

/// Como por internet: la sala no se ve, no se entra sin su código y el tercero no cabe.
#[test]
fn sala_con_codigo() {
    let s = servidor();
    let a = con(s.direccion, "ana", &Identidad::nueva());
    conectado(&a);
    a.crear_privada();
    let codigo = sala_de(&a, 1).codigo;
    assert_eq!(codigo.len(), 9);
    let b = con(s.direccion, "beto", &Identidad::nueva());
    conectado(&b);
    b.pedir_salas();
    assert!(hasta(&b, |e| if let Evento::Salas(l) = e { Some(l.is_empty()) } else { None }));
    b.entrar(0);
    assert_eq!(sala_de(&b, 1).codigo, "");
    b.entrar_con(&codigo.to_lowercase().replace('-', ""));
    assert_eq!(sala_de(&b, 2).codigo, codigo);
    let c = con(s.direccion, "carla", &Identidad::nueva());
    conectado(&c);
    c.entrar_con(&codigo);
    assert!(rechazo(&c).contains("llena"));
    let otra = Cliente::conectar(Ajustes {
        direccion: s.direccion.to_string(),
        servidor: None,
        nombre: "eva".into(),
        version_mod: "10.60".into(),
        identidad: Identidad::nueva(),
        cuando: None,
    });
    conectado(&otra);
    otra.entrar_con(&codigo);
    assert!(rechazo(&otra).contains("misma versión"));
    let d = con(s.direccion, "dani", &Identidad::nueva());
    conectado(&d);
    let antes = Instant::now();
    d.entrar_con(if codigo == "0000-0000" { "1111-1111" } else { "0000-0000" });
    assert!(rechazo(&d).contains("código") && antes.elapsed() > Duration::from_millis(900));
}

/// El servidor conserva su clave al volver a abrirse, y el juego no acepta a otro en su lugar.
#[test]
fn solo_el_servidor_de_verdad() {
    let datos = carpeta();
    let abrir = || Servidor::abrir("127.0.0.1:0", Opciones::en(&datos)).unwrap();
    let clave = abrir().clave();
    let bueno = abrir();
    assert_eq!(bueno.clave(), clave);
    let falso = servidor();
    let entrar = |d: SocketAddr| {
        Cliente::conectar(Ajustes {
            direccion: d.to_string(),
            servidor: de_hex(&clave),
            nombre: "ana".into(),
            version_mod: String::new(),
            identidad: Identidad::nueva(),
            cuando: None,
        })
    };
    conectado(&entrar(bueno.direccion));
    let m = hasta(&entrar(falso.direccion), |e| if let Evento::Cortado(m) = e { Some(m) } else { None });
    assert!(m.contains("no es el servidor"), "{m}");
    assert_eq!(falso.orden("cuentas"), "No hay cuentas.");
}

#[test]
fn directo_entre_dos_juegos() {
    use rp_online::{codigo, directo::*};
    let prueba = Some(Prueba { ida: Duration::from_millis(15), perdidas_por_mil: 30, kbps: 0 });
    let op = rp_online::directo::Opciones { local: true, prueba };
    let s = Servidor::abrir("127.0.0.1:0", rp_online::servidor::Opciones::sin_guardar()).unwrap();
    let a = Directo::crear(s.direccion.port(), op).unwrap();
    let b = Directo::unirse(codigo::Directo::leer(&a.codigo().unwrap()).unwrap(), op).unwrap();
    let uno = con(s.direccion, "uno", &Identidad::nueva());
    let dos = Cliente::conectar(Ajustes {
        direccion: b.puerta().unwrap().to_string(),
        servidor: None,
        nombre: "dos".into(),
        version_mod: "10.65".into(),
        identidad: Identidad::nueva(),
        cuando: Some(b.unido()),
    });
    // sin el segundo código, nada: ni un aviso
    assert_eq!(dos.esperar(Duration::from_millis(400)), None);
    assert!(a.companero(&b.codigo().unwrap()));
    conectado(&uno);
    conectado(&dos);
    uno.entrar(0);
    std::thread::sleep(Duration::from_millis(100));
    dos.entrar(0);
    std::thread::sleep(Duration::from_millis(300));
    let mandar = |desde: u32| (desde..desde + 300).for_each(|n| assert!(dos.enviar(n.to_le_bytes().to_vec())));
    mandar(0);
    dos.cortar();
    mandar(300);
    let (mut llegados, antes) = (Vec::new(), std::time::Instant::now());
    while llegados.len() < 600 && antes.elapsed() < Duration::from_secs(20) {
        if let Some(Evento::Datos { datos, .. }) = uno.esperar(Duration::from_millis(100)) {
            llegados.push(u32::from_le_bytes(datos.try_into().unwrap()));
        }
    }
    assert_eq!(llegados, (0..600).collect::<Vec<_>>());
}
