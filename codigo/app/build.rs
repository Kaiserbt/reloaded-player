use std::path::Path;

// Pone el icono del juego (res/icon.res, sacado de su .exe) al Reloaded Player.exe
// y junta en un solo paquete los archivos del mod que la app instala (ver src/modpack.rs).

/// Carpeta de donde se toman los archivos del mod al compilar.
const SOURCE: &str = "../Pokemon Reloaded 1.9.3.2";
const MOD_EXE: &str = "Proyecto Reloaded 1.9.3.2 (mod v10.63 Pokemon).exe";
/// Carpeta del exe del mod (el resto del paquete sale de SOURCE).
const MOD_DIR: &str = "../../mod";
/// Nombre con el que se instala: siempre el mismo (MOD_FILE en src/modpack.rs).
const MOD_FILE: &str = "Pokemon Reloaded Mod.exe";
const MAPS: usize = 717;
/// Fakemon que van en el paquete. El shiny de cada uno es su número + 1000.
const FAKEMON: [u32; 8] = [5001, 5006, 5020, 5072, 5073, 5094, 5192, 5477];

/// Archivos de los Fakemon, los objetos nuevos y la tienda de PB. Nunca partidas.
fn fakemon_files(src: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for dir in ["pkmnbattle", "pkmn", "pkmn_shiny", "audio/grito", "fakemon", "objetos_nuevos"] {
        println!("cargo:rerun-if-changed={}", src.join("data").join(dir).display());
        let mut found: Vec<String> = std::fs::read_dir(src.join("data").join(dir))
            .unwrap_or_else(|e| panic!("falta data/{dir}: {e}"))
            .map(|f| f.unwrap())
            .filter(|f| f.file_type().unwrap().is_file())
            .map(|f| f.file_name().into_string().unwrap())
            .filter(|n| {
                // "P5001_2.gmspr", "5001.gif", "6001_mini.gif", "822_icono.png": el número del principio
                let digits: String = n.trim_start_matches('P').chars().take_while(|c| c.is_ascii_digit()).collect();
                let num: u32 = digits.parse().unwrap_or(0);
                if dir == "objetos_nuevos" { (822..=827).contains(&num) } else { FAKEMON.contains(&num) || (num > 1000 && FAKEMON.contains(&(num - 1000))) }
            })
            .map(|n| format!("data/{dir}/{n}"))
            .collect();
        found.sort();
        names.extend(found);
    }
    // las listas al final: si están, los archivos que nombran también
    names.push("data/objetos_nuevos.txt".into());
    names.push("data/tienda_pb.txt".into());
    names
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=res/icon.res");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icon = root.join("res").join("icon.res"); // no va en el repositorio: es del juego
    if icon.is_file() {
        println!("cargo:rustc-link-arg-bins={}", icon.display());
    }

    // sacados del juego y del Online: tampoco van en el repositorio, y sin ellos solo falta su pestaña del modo autor
    for (from, to) in [("pokedex.txt", "pokedex.txt"), ("mods/dinamax_tera.rpmod", "dinamax_tera.rpmod")] {
        let from = root.join("res").join(from);
        println!("cargo:rerun-if-changed={}", from.display());
        let bytes = std::fs::read(&from).unwrap_or_else(|_| {
            println!("cargo:warning=falta {}: se compila sin él", from.display());
            Vec::new()
        });
        std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join(to), bytes).unwrap();
    }

    // emulador que va dentro: la versión de Windows 7 indica el suyo en EMULADOR_EXE
    println!("cargo:rerun-if-env-changed=EMULADOR_EXE");
    let emu = std::env::var("EMULADOR_EXE").unwrap_or_else(|_| "../../target/release/x86_64-pc-windows-msvc/release/gm8emulator.exe".into());
    let emu = root.join(emu);
    println!("cargo:rerun-if-changed={}", emu.display());
    let out_dir = std::env::var("OUT_DIR").unwrap();
    std::fs::copy(&emu, Path::new(&out_dir).join("emulador.bin")).unwrap_or_else(|e| panic!("falta {}: {e}", emu.display()));

    let src = root.join(SOURCE);
    // los minimapas van primero y en orden: con ellos se reconstruye livemap_mapas
    let mut names: Vec<String> = (0..MAPS).map(|i| format!("data/minimapas/{i}.png")).collect();
    names.push("data/mod_guia.txt".into());
    names.extend(fakemon_files(&src));
    names.push(MOD_FILE.into()); // el exe al final: si está, la instalación terminó
    let mut index = Vec::new();
    let mut data = Vec::new();
    index.extend((names.len() as u32).to_le_bytes());
    for name in &names {
        let path = if name == MOD_FILE { root.join(MOD_DIR).join(MOD_EXE) } else { src.join(name) };
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("falta {}: {e}", path.display()));
        index.extend((name.len() as u32).to_le_bytes());
        index.extend(name.as_bytes());
        index.extend((bytes.len() as u32).to_le_bytes());
        data.extend(bytes);
    }
    index.extend(data);
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("paquete.bin"), index).unwrap();

    // textos del juego con los que se reconoce la versión 1.9.3.2
    let text = src.join("data/text/es/txt_dialog.dll");
    println!("cargo:rerun-if-changed={}", text.display());
    std::fs::copy(&text, Path::new(&out).join("version.bin")).unwrap();
}
