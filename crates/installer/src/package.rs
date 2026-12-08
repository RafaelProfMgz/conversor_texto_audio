use std::{
    fs::{self, File, Permissions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::PermissionsExt,
    path::{Component, Path, PathBuf},
};

use anyhow::{ensure, Context, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};

const SIGNATURE: &[u8; 16] = b"RustInstaller-v1";
const FOOTER_SIZE: u64 = 32;
const MAX_MANIFEST: u64 = 64 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub executable: PathBuf,
    pub icon: Option<PathBuf>,
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.is_empty()
                && self.id.len() <= 80
                && self.id.as_bytes()[0].is_ascii_alphanumeric()
                && self.id.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'-')),
            "O identificador deve usar letras minúsculas, dígitos, pontos ou hífens."
        );
        for value in [&self.name, &self.version] {
            ensure!(
                !value.trim().is_empty()
                    && value.len() <= 100
                    && !value.chars().any(char::is_control),
                "Nome ou versão inválidos."
            );
        }
        validate_relative(&self.executable)?;
        if let Some(icon) = &self.icon {
            validate_relative(icon)?;
        }
        Ok(())
    }

    fn validate_files(&self, root: &Path) -> Result<()> {
        let executable = root.join(&self.executable);
        let meta = fs::symlink_metadata(&executable)
            .with_context(|| format!("Executável ausente: {}", self.executable.display()))?;
        ensure!(
            meta.is_file() && meta.permissions().mode() & 0o111 != 0,
            "O arquivo {} precisa ter permissão de execução.",
            self.executable.display()
        );
        if let Some(icon) = &self.icon {
            ensure!(
                root.join(icon).is_file(),
                "Ícone ausente: {}",
                icon.display()
            );
        }
        Ok(())
    }
}

fn validate_relative(path: &Path) -> Result<()> {
    ensure!(
        !path.as_os_str().is_empty()
            && path
                .components()
                .all(|part| matches!(part, Component::Normal(_))),
        "Caminho inválido no pacote: {}",
        path.display()
    );
    Ok(())
}

pub fn pack(manifest: &Path, files: &Path, output: &Path) -> Result<()> {
    pack_from(&std::env::current_exe()?, manifest, files, output)
}

fn pack_from(template: &Path, manifest: &Path, files: &Path, output: &Path) -> Result<()> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(manifest)?)?;
    manifest.validate()?;
    let files = files.canonicalize()?;
    ensure!(
        files.is_dir(),
        "Selecione uma pasta com os arquivos para distribuir."
    );
    manifest.validate_files(&files)?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .canonicalize()?;
    ensure!(
        !parent.starts_with(&files),
        "Grave o instalador fora da pasta empacotada."
    );

    let data = serde_json::to_vec(&manifest)?;
    let mut output_file = tempfile::NamedTempFile::new_in(parent)?;
    let mut template = File::open(template)?;
    let start =
        embedded_offsets(&mut template)?.map_or(template.metadata()?.len(), |(start, _)| start);
    template.rewind()?;
    io::copy(&mut template.take(start), &mut output_file)?;

    let mut archive = tar::Builder::new(GzEncoder::new(&mut output_file, Compression::fast()));
    append_files(&mut archive, &files, &files)?;
    archive.into_inner()?.finish()?;
    output_file.write_all(&data)?;
    output_file.write_all(&start.to_le_bytes())?;
    output_file.write_all(&(data.len() as u64).to_le_bytes())?;
    output_file.write_all(SIGNATURE)?;
    output_file
        .as_file()
        .set_permissions(Permissions::from_mode(0o755))?;
    output_file
        .persist(output)
        .with_context(|| format!("Gravando {}", output.display()))?;
    Ok(())
}

fn append_files(
    archive: &mut tar::Builder<impl Write>,
    root: &Path,
    directory: &Path,
) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let name = path.strip_prefix(root)?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            archive.append_dir(name, &path)?;
            append_files(archive, root, &path)?;
        } else if kind.is_file() {
            archive.append_file(name, &mut File::open(&path)?)?;
        } else {
            anyhow::bail!(
                "O pacote só aceita arquivos e pastas comuns: {}",
                path.display()
            );
        }
    }
    Ok(())
}

fn embedded_offsets(file: &mut File) -> Result<Option<(u64, u64)>> {
    let length = file.metadata()?.len();
    if length < FOOTER_SIZE {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
    let mut start = [0; 8];
    let mut manifest_size = [0; 8];
    let mut signature = [0; 16];
    file.read_exact(&mut start)?;
    file.read_exact(&mut manifest_size)?;
    file.read_exact(&mut signature)?;
    if &signature != SIGNATURE {
        return Ok(None);
    }
    let start = u64::from_le_bytes(start);
    let manifest_size = u64::from_le_bytes(manifest_size);
    ensure!(
        manifest_size <= MAX_MANIFEST,
        "O manifesto do instalador é grande demais."
    );
    let manifest = (length - FOOTER_SIZE)
        .checked_sub(manifest_size)
        .filter(|&offset| offset > start)
        .context("Pacote incompleto ou danificado.")?;
    Ok(Some((start, manifest)))
}

pub struct Package {
    pub manifest: Manifest,
    file: File,
    start: u64,
    compressed_size: u64,
}

impl Package {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let (start, manifest_offset) = embedded_offsets(&mut file)?.context(
            "Este executável ainda está sem pacote. Use o comando pack para preparar o instalador.",
        )?;
        let manifest_size = file.metadata()?.len() - FOOTER_SIZE - manifest_offset;
        file.seek(SeekFrom::Start(manifest_offset))?;
        let manifest: Manifest = serde_json::from_reader((&mut file).take(manifest_size))?;
        manifest.validate()?;
        Ok(Self {
            manifest,
            file,
            start,
            compressed_size: manifest_offset - start,
        })
    }

    pub fn extract(&mut self, root: &Path) -> Result<()> {
        self.file.seek(SeekFrom::Start(self.start))?;
        let stream = GzDecoder::new((&mut self.file).take(self.compressed_size));
        let mut archive = tar::Archive::new(stream);
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?;
            validate_relative(&path)?;
            let destination = root.join(path);
            let kind = entry.header().entry_type();
            if kind.is_dir() {
                fs::create_dir_all(destination)?;
            } else {
                ensure!(
                    kind.is_file(),
                    "O pacote contém um tipo de arquivo não suportado."
                );
                fs::create_dir_all(
                    destination
                        .parent()
                        .context("Arquivo sem pasta de destino.")?,
                )?;
                let mut file = File::create_new(&destination)?;
                io::copy(&mut entry, &mut file)?;
                let mode = if entry.header().mode()? & 0o111 == 0 {
                    0o644
                } else {
                    0o755
                };
                file.set_permissions(Permissions::from_mode(mode))?;
            }
        }
        // O tar pode terminar antes do rodapé gzip, onde ficam o tamanho e o CRC.
        io::copy(&mut archive.into_inner(), &mut io::sink())?;
        self.manifest.validate_files(root)
    }
}

#[cfg(test)]
mod tests;
