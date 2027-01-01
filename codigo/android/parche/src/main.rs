//! rp-parche <base> <destino> <parche>: crea el parche que lleva de un archivo al otro.

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [base, destino, salida] = &a[..] else {
        eprintln!("rp-parche <base> <destino> <parche>");
        std::process::exit(2)
    };
    let leer = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    let hacer = || std::fs::write(salida, rp_parche::crear(&leer(base)?, &leer(destino)?)?).map_err(|e| format!("{salida}: {e}"));
    if let Err(e) = hacer() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
