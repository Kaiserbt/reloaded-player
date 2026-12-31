//! Mide la conexión como la usaría un combate: dos jugadores se mandan sus teclas 30 veces por
//! segundo y ninguno avanza hasta tener las del otro.
//! Uso: medidor-online SEGUNDOS IDA_MS PERDIDAS_POR_MIL MARGEN_IMAGENES CORTE_CADA_SEGUNDOS(0 = nunca)

use rp_online::{
    cliente::{Ajustes, Cliente, Evento, Identidad},
    servidor::{Opciones, Servidor},
    simulador::{Red, Simulador},
};
use std::{
    thread,
    time::{Duration, Instant},
};

const IMAGEN: Duration = Duration::from_nanos(33_333_333);

struct Resultado {
    imagenes: u64,
    parones: Vec<f64>,
    vueltas: Vec<f64>,
    cortes: u32,
    errores: u32,
}

fn jugar(c: Cliente, total: u64, margen: u64) -> Resultado {
    let mut r = Resultado { imagenes: 0, parones: Vec::new(), vueltas: Vec::new(), cortes: 0, errores: 0 };
    let mut del_otro = 0; // imágenes del otro que ya llegaron
    let mut toca = Instant::now();
    for i in 0..total {
        c.enviar(i.to_le_bytes().to_vec());
        let desde = Instant::now().max(toca);
        while del_otro + margen < i + 1 {
            match c.esperar(Duration::from_secs(30)) {
                Some(Evento::Datos { datos, .. }) => {
                    r.errores += (datos != u64::to_le_bytes(del_otro)) as u32;
                    del_otro += 1;
                },
                Some(Evento::Cortado(_)) => r.cortes += 1,
                Some(Evento::Conectado { reanudada: false, .. } | Evento::Rechazado(_)) | None => {
                    r.errores += 1;
                    return r;
                },
                _ => (),
            }
        }
        let paron = Instant::now().saturating_duration_since(desde).as_secs_f64() * 1000.0;
        if paron > 1.0 {
            r.parones.push(paron);
        }
        if i % 15 == 0 {
            r.vueltas.push(c.latencia().0);
        }
        r.imagenes += 1;
        toca = toca.max(Instant::now() - IMAGEN) + IMAGEN;
        thread::sleep(toca.saturating_duration_since(Instant::now()));
    }
    thread::sleep(Duration::from_secs(1));
    r
}

fn parte(v: &[f64], p: f64) -> f64 {
    v.get(((v.len() as f64 - 1.0) * p) as usize).copied().unwrap_or(0.0)
}

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let [segundos, ida, perdidas, margen, corte] = a[..] else {
        return eprintln!("Uso: medidor-online SEGUNDOS IDA_MS PERDIDAS_POR_MIL MARGEN_IMAGENES CORTE_CADA_SEGUNDOS");
    };
    let datos = std::env::temp_dir().join(format!("rp-medidor-{}", std::process::id()));
    let servidor = Servidor::abrir("127.0.0.1:0", Opciones::en(&datos)).unwrap();
    let red = Red { retraso: Duration::from_millis(ida), perdidas_por_mil: perdidas as u16, repetir: Duration::from_millis(250) };
    let simulador = Simulador::abrir(servidor.direccion, red).unwrap();
    let entrar = |nombre: &str| {
        Cliente::conectar(Ajustes {
            direccion: simulador.direccion.to_string(),
            servidor: None,
            nombre: nombre.into(),
            version_mod: "medidor".into(),
            identidad: Identidad::nueva(),
            cuando: None,
        })
    };
    let (uno, dos) = (entrar("uno"), entrar("dos"));
    uno.crear_sala("medida");
    let sala = loop {
        if let Some(Evento::Sala(Some(s))) = uno.esperar(Duration::from_secs(10)) {
            break s.id;
        }
    };
    dos.entrar(sala);
    for c in [&uno, &dos] {
        while !matches!(c.esperar(Duration::from_secs(10)), Some(Evento::Sala(Some(s))) if s.jugadores.len() == 2) {}
    }
    let total = segundos * 30;
    let empezar = Instant::now();
    let a = thread::spawn(move || jugar(uno, total, margen));
    let b = thread::spawn(move || jugar(dos, total, margen));
    let mut proximo = corte;
    while !a.is_finished() || !b.is_finished() {
        thread::sleep(Duration::from_millis(200));
        if corte > 0 && empezar.elapsed().as_secs() >= proximo {
            simulador.cortar();
            proximo += corte;
        }
    }
    println!("ida {ida} ms, pérdidas {perdidas}/1000, margen {margen}, corte cada {corte} s");
    for (n, r) in [("uno", a.join().unwrap()), ("dos", b.join().unwrap())] {
        let (mut p, mut v) = (r.parones, r.vueltas);
        p.sort_by(f64::total_cmp);
        v.sort_by(f64::total_cmp);
        println!(
            "  {n}: {}/{total} imágenes en {:.0} s | ida y vuelta media {:.1}, 99 % {:.1} ms | esperas {} ({:.1} %), media {:.0}, peor {:.0} ms | cortes {} | errores {}",
            r.imagenes,
            empezar.elapsed().as_secs_f64(),
            parte(&v, 0.5),
            parte(&v, 0.99),
            p.len(),
            p.len() as f64 * 100.0 / total as f64,
            parte(&p, 0.5),
            parte(&p, 1.0),
            r.cortes,
            r.errores
        );
    }
    drop(servidor);
    let _ = std::fs::remove_dir_all(datos);
}
