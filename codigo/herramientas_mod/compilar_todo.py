"""Compila el launcher para Windows 10/11 y Windows 7 (64 y 32 bits) sin dejar rutas personales en los exe.

  python compilar_todo.py emulador   compila los 3 gm8emulator.exe
  python compilar_todo.py launcher   compila los 3 launchers (llevan dentro el emulador)
  python compilar_todo.py            las dos cosas
  Con w10-64, w7-64 o w7-32 además, solo ese Windows.

Con COMPILAR_EN=<carpeta> se compila en <carpeta>/motor y <carpeta>/launcher (se reutilizan) en vez de en target.

Los exe quedan en app/target/**/release/reloaded-player.exe. Necesita:
  rustup target add i686-pc-windows-msvc --toolchain 1.77 ; rustup component add rust-src --toolchain stable
"""
import os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOME = str(Path.home())
CARGO = os.environ.get("CARGO_HOME", HOME + r"\.cargo")
RUSTUP = os.environ.get("RUSTUP_HOME", HOME + r"\.rustup")
EN = os.environ.get("COMPILAR_EN")
MOTOR = Path(EN) / "motor" if EN else ROOT / "OpenGMK/target"
LAUNCHER = Path(EN) / "launcher" if EN else ROOT / "app/target"


def env(arch, **extra):
    # la última que coincide es la que vale: de lo general a lo concreto
    remap = [(HOME, "~"), (CARGO, "cargo"), (RUSTUP, "rustup"), (str(ROOT), "reloaded")]
    flags = [f"--remap-path-prefix={a}={b}" for a, b in remap]
    # sin depender de VCRUNTIME140.dll, que no está en todos los equipos
    flags += ["-C", "target-feature=+crt-static", "-C", "link-arg=/PDBALTPATH:%_PDB%"]
    if arch == "i686":
        flags += ["-C", "link-arg=/LARGEADDRESSAWARE"]
    e = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), CL="/d1trimfile:" + HOME + "\\", **extra)
    e.pop("RUSTFLAGS", None)
    return e


def run(name, args, cwd, e):
    log = LAUNCHER / f"compilar_{name}.log"
    log.parent.mkdir(parents=True, exist_ok=True)
    with open(log, "w") as f:
        code = subprocess.call(["cargo", "build", "--release", *args], cwd=cwd, env=e, stdout=f, stderr=f)
    print(name, "listo" if code == 0 else f"FALLO (ver {log})", flush=True)
    return code


def clean_exe(name, exe):
    """El exe no lleva la carpeta del usuario. Una biblioteca de C++ compilada antes sin CL la conserva: cargo clean -p."""
    data = exe.read_bytes().lower()
    if any(HOME.lower().encode(e) in data for e in ("utf-8", "utf-16le")):
        print(name, f"FALLO: {exe} lleva dentro {HOME}", flush=True)
        return 1
    return 0


def emulator(win7, arch):
    target = MOTOR / ("win7" if win7 else "win10")
    return target, target / f"{arch}-pc-windows-msvc/release/gm8emulator.exe"


BUILDS = [("w10-64", False, "x86_64"), ("w7-64", True, "x86_64"), ("w7-32", True, "i686")]


def build_emulator(b):
    name, win7, arch = b
    # cada una en su carpeta: así se compilan a la vez
    target = emulator(win7, arch)[0]
    if win7 and arch == "i686":
        target = target.with_name("win7-32")
    code = run("emulador_" + name, ["-p", "gm8emulator", "--target", f"{arch}-pc-windows-msvc"], ROOT / "OpenGMK", env(arch, CARGO_TARGET_DIR=str(target)))
    return code or clean_exe("emulador_" + name, emulator_exe(win7, arch))


def emulator_exe(win7, arch):
    target, exe = emulator(win7, arch)
    return Path(str(exe).replace(str(target), str(target.with_name("win7-32")))) if win7 and arch == "i686" else exe


def build_launcher(b):
    name, win7, arch = b
    target = LAUNCHER / ("win7-32" if name == "w7-32" else "win7" if win7 else "win10")
    e = env(arch, CARGO_TARGET_DIR=str(target), EMULADOR_EXE=str(emulator_exe(win7, arch)))
    args = ["--locked", "--target", f"{arch}-{'win7' if win7 else 'pc'}-windows-msvc"]
    if win7:
        e["RUSTC_BOOTSTRAP"] = "1"
        args += ["-Z", "build-std=std,panic_abort,panic_unwind"]
    exe = target / f"{arch}-{'win7' if win7 else 'pc'}-windows-msvc/release/reloaded-player.exe"
    return run("launcher_" + name, args, ROOT / "app", e) or clean_exe("launcher_" + name, exe)


if __name__ == "__main__":
    builds = [b for b in BUILDS if b[0] in sys.argv[1:]] or BUILDS
    what = [a for a in sys.argv[1:] if a in ("emulador", "launcher")] or ["emulador", "launcher"]
    for step, build in (("emulador", build_emulator), ("launcher", build_launcher)):
        if step in what:
            with ThreadPoolExecutor(3) as pool:
                if any(pool.map(build, builds)):
                    sys.exit(1)
