use std::{env, fs, io, path::Path, process::ExitCode};

mod audio;
mod battery;
mod gui;
mod identity;
mod monitor;
mod native_audio;
mod preferences;
mod service;

const VENDOR: &str = "040b";
const PRODUCT: &str = "0897";

fn read(path: impl AsRef<Path>) -> io::Result<String> {
    fs::read_to_string(path).map(|value| value.trim().to_owned())
}

fn is_headset(path: &Path) -> bool {
    read(path.join("idVendor")).ok().as_deref() == Some(VENDOR)
        && read(path.join("idProduct")).ok().as_deref() == Some(PRODUCT)
}

fn diagnose() -> io::Result<String> {
    let mut lines = Vec::new();
    let mut count = 0;
    for entry in fs::read_dir("/sys/bus/usb/devices")? {
        let entry = entry?;
        if is_headset(&entry.path()) {
            count += 1;
            lines.push(format!(
                "Dongle: {} ({VENDOR}:{PRODUCT})",
                entry.file_name().to_string_lossy()
            ));
            lines.push(format!(
                "Produto: {}",
                read(entry.path().join("product")).unwrap_or_else(|_| "não informado".into())
            ));
        }
    }
    if count == 0 {
        lines.push(format!("Dongle {VENDOR}:{PRODUCT} não encontrado."));
        return Ok(lines.join("\n"));
    }
    let mut cards = 0;
    for entry in fs::read_dir("/sys/class/sound")? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.strip_prefix("card").is_some_and(|index| {
            !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit())
        }) {
            continue;
        }
        let device = fs::canonicalize(entry.path().join("device"))?;
        if device.ancestors().any(is_headset) {
            cards += 1;
            let id = read(entry.path().join("id"))?;
            lines.push(format!("Placa ALSA: {name}, identificador: {id}"));
            lines.push(format!(
                "Para inspecionar os controles: amixer -c {id} contents"
            ));
        }
    }
    if cards == 0 {
        lines.push(format!(
            "Nenhuma placa ALSA associada ao dongle foi encontrada."
        ));
    }
    lines.push(format!(
        "Diagnóstico concluído. Nenhuma configuração foi alterada."
    ));
    Ok(lines.join("\n"))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => match gui::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Não foi possível abrir a janela: {error}");
                ExitCode::FAILURE
            }
        },
        [arg] if arg == "daemon" => match monitor::daemon() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        [arg] if arg == "install-service" || arg == "remove-service" => {
            let result = if arg == "install-service" {
                service::install()
            } else {
                service::remove()
            };
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        [arg] if arg == "battery-status" => {
            println!("{:?}", battery::inspect());
            ExitCode::SUCCESS
        }
        [arg] if arg == "audio-status" => match audio::inspect() {
            Ok(s) => {
                println!(
                    "Saída: {}\nVolume: {:.0}%\nMudo: {}\nSoftware: {}",
                    s.name, s.volume, s.muted, s.software
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        [arg] if arg == "--help" || arg == "-h" => {
            println!(
                "Headset Desk — Controlador não oficial para Havit Fuxi H3\nUso: headset-desk [diagnose | audio-status | battery-status | daemon | install-service | remove-service]\nSem argumentos: abre a janela gráfica.\nCom diagnose: detecta o dongle 040b:0897 e sua placa ALSA sem alterar o áudio."
            );
            ExitCode::SUCCESS
        }
        [arg] if arg == "diagnose" => match diagnose() {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Falha ao inspecionar os dispositivos Linux: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("Argumentos inválidos. Use --help.");
            ExitCode::from(2)
        }
    }
}
