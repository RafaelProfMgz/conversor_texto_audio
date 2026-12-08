#[cfg(target_os = "linux")]
mod install;
#[cfg(target_os = "linux")]
mod package;
#[cfg(target_os = "linux")]
mod wizard;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::{env, ffi::OsStr, path::Path};

    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => wizard::run(),
        [command, manifest, files, output] if command == OsStr::new("pack") => {
            package::pack(Path::new(manifest), Path::new(files), Path::new(output))
        }
        _ => Err(anyhow::anyhow!(
            "Uso: rust-installer pack MANIFESTO PASTA_DOS_ARQUIVOS SAÍDA"
        )),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("Esta versão do instalador está disponível para Linux.");
    std::process::ExitCode::FAILURE
}
