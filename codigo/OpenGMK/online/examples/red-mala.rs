//! Para probar el juego como si el servidor estuviera lejos: se pone delante de un servidor ya abierto.
//! Uso: red-mala PUERTO_DEL_SERVIDOR IDA_MS PERDIDAS_POR_MIL. Escribe su dirección y espera a que se cierre.

use rp_online::simulador::{Red, Simulador};
use std::time::Duration;

fn main() {
    let a: Vec<u16> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let [puerto, ida, perdidas_por_mil] = a[..] else {
        return eprintln!("Uso: red-mala PUERTO_DEL_SERVIDOR IDA_MS PERDIDAS_POR_MIL");
    };
    let red = Red { retraso: Duration::from_millis(ida.into()), perdidas_por_mil, repetir: Duration::from_millis(250) };
    match Simulador::abrir(([127, 0, 0, 1], puerto).into(), red) {
        Ok(s) => {
            println!("{}", s.direccion);
            let _ = std::io::stdin().read_line(&mut String::new());
        },
        Err(e) => eprintln!("{e}"),
    }
}
