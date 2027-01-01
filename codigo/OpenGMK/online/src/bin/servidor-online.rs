//! Ventana del servidor: lo que se escribe aquí son órdenes de administrador.

use rp_online::servidor::{Opciones, Servidor};
use std::{io::BufRead, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let (mut red, mut puerto, mut datos) = (false, 27965u16, PathBuf::from("servidor_datos"));
    let mut juegos: Vec<(String, PathBuf)> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--red" => red = true,
            "--puerto" => match args.next().and_then(|p| p.parse().ok()) {
                Some(p) => puerto = p,
                None => return uso(),
            },
            "--datos" => match args.next() {
                Some(d) => datos = d.into(),
                None => return uso(),
            },
            "--juego" => match (args.next(), args.next()) {
                (Some(d), Some(a)) if !d.is_empty() && !d.contains(char::is_whitespace) => juegos.push((d, a.into())),
                _ => return uso(),
            },
            _ => return uso(),
        }
    }
    let ip = if red { [0, 0, 0, 0] } else { [127, 0, 0, 1] };
    let servidor = match Servidor::abrir((std::net::Ipv4Addr::from(ip), puerto), Opciones::en(&datos)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("No se pudo abrir el servidor: {e}");
            return ExitCode::FAILURE;
        },
    };
    println!("Servidor de Reloaded Player en {} (datos en {})", servidor.direccion, datos.display());
    println!("{}", if red { "Abierto a tu red." } else { "Solo para este PC. Con --red se abre a tu red." });
    println!("Para que un juego lo use, su archivo servidor.txt lleva la dirección y esta clave (no es secreta):");
    println!("DIRECCIÓN:{} {}", servidor.direccion.port(), servidor.clave());
    for (direccion, archivo) in juegos {
        let linea = format!("{}:{} {}\n", direccion, servidor.direccion.port(), servidor.clave());
        match std::fs::write(&archivo, linea) {
            Ok(()) => println!("Escrito {} para entrar por {direccion}", archivo.display()),
            Err(e) => {
                eprintln!("No se pudo escribir {}: {e}", archivo.display());
                return ExitCode::FAILURE;
            },
        }
    }
    println!("Escribe «ayuda» para ver las órdenes o «apagar» para cerrar.");
    for linea in std::io::stdin().lock().lines() {
        match linea {
            Ok(l) if l.trim() == "apagar" => break,
            Ok(l) => println!("{}", servidor.orden(l.trim())),
            Err(e) => eprintln!("No se entendió la línea: {e}"),
        }
    }
    drop(servidor);
    std::thread::sleep(std::time::Duration::from_millis(300)); // que salgan los avisos de cierre
    ExitCode::SUCCESS
}

fn uso() -> ExitCode {
    eprintln!("Uso: servidor-online [--red] [--puerto N] [--datos CARPETA] [--juego DIRECCIÓN ARCHIVO]...");
    eprintln!("--juego escribe el servidor.txt con el que un juego entra por esa dirección.");
    ExitCode::FAILURE
}
