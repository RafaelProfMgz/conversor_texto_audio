use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{ensure, Context, Result};
use rustix::fs::{renameat_with, RenameFlags, CWD};

use crate::package::{Manifest, Package};

pub fn data_home() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
}

pub struct Installed {
    pub folder: PathBuf,
    pub executable: PathBuf,
    pub shortcut_error: Option<String>,
}

impl Installed {
    pub fn launch(&self) -> Result<()> {
        Command::new(&self.executable)
            .current_dir(&self.folder)
            .spawn()?;
        Ok(())
    }
}

pub fn install(
    mut package: Package,
    destination: &Path,
    applications: Option<&Path>,
    progress: impl Fn(&'static str),
) -> Result<Installed> {
    ensure!(
        destination.is_absolute() && destination.file_name().is_some(),
        "Informe o caminho completo da nova pasta de instalação."
    );
    let parent = destination
        .parent()
        .context("Escolha uma pasta de instalação válida.")?;
    fs::create_dir_all(parent).context("Criando a pasta que receberá a instalação")?;
    let destination = parent
        .canonicalize()?
        .join(destination.file_name().unwrap());
    require_available(&destination)?;

    progress("Extraindo os arquivos…");
    let working = tempfile::tempdir_in(parent).context("Criando a pasta temporária")?;
    let extracted = working.path().join("app");
    fs::create_dir(&extracted)?;
    package
        .extract(&extracted)
        .context("Extraindo os arquivos do programa")?;

    progress("Finalizando a instalação…");
    match renameat_with(CWD, &extracted, CWD, &destination, RenameFlags::NOREPLACE) {
        Err(rustix::io::Errno::EXIST | rustix::io::Errno::NOTEMPTY) => anyhow::bail!(
            "Já existe um arquivo ou pasta neste local. Escolha uma nova pasta para instalar."
        ),
        other => other.context("Movendo o programa para a pasta de instalação")?,
    };

    let manifest = &package.manifest;
    let shortcut_error = applications.and_then(|directory| {
        progress("Criando o atalho no menu…");
        create_shortcut(manifest, &destination, directory)
            .err()
            .map(|error| format!("{error:#}"))
    });
    Ok(Installed {
        executable: destination.join(&manifest.executable),
        folder: destination,
        shortcut_error,
    })
}

fn require_available(destination: &Path) -> Result<()> {
    match fs::symlink_metadata(destination) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!(
            "Já existe um arquivo ou pasta neste local. Escolha uma nova pasta para instalar."
        ),
    }
}

fn desktop_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn create_shortcut(manifest: &Manifest, folder: &Path, applications: &Path) -> Result<()> {
    let program = folder.join(&manifest.executable);
    let program = program
        .to_str()
        .context("O caminho do programa precisa estar em UTF-8.")?;
    let quoted = program
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    // O GLib valida o primeiro token antes de expandir %% no caminho.
    let mut body = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=env \"{}\"\nPath={}\nTerminal=false\n",
        desktop_value(&manifest.name),
        desktop_value(&quoted),
        desktop_value(
            folder
                .to_str()
                .context("O caminho da pasta precisa estar em UTF-8.")?
        ),
    );
    if let Some(icon) = &manifest.icon {
        let icon = folder.join(icon);
        let icon = icon
            .to_str()
            .context("O caminho do ícone precisa estar em UTF-8.")?;
        body.push_str(&format!("Icon={}\n", desktop_value(icon)));
    }
    fs::create_dir_all(applications)?;
    let shortcut = applications.join(format!("{}.desktop", manifest.id));
    let mut temporary = tempfile::NamedTempFile::new_in(applications)?;
    temporary.write_all(body.as_bytes())?;
    temporary
        .persist_noclobber(&shortcut)
        .with_context(|| format!("Gravando o atalho {}", shortcut.display()))?;
    Ok(())
}
