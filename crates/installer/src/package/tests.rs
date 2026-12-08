use super::*;
use crate::install;

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let files = root.join("files");
    fs::create_dir_all(files.join("assets/empty")).unwrap();
    let app = files.join("example");
    fs::write(&app, b"#!/bin/sh\nprintf ok > launched\n").unwrap();
    fs::set_permissions(&app, Permissions::from_mode(0o755)).unwrap();
    fs::write(files.join("assets/resource.txt"), b"recurso").unwrap();
    let manifest = root.join("app.json");
    fs::write(
        &manifest,
        br#"{"id":"example","name":"Exemplo","version":"1.0","executable":"example"}"#,
    )
    .unwrap();
    let output = root.join("installer");
    let template = root.join("template");
    fs::write(&template, b"template").unwrap();
    pack_from(&template, &manifest, &files, &output).unwrap();
    (directory, output)
}

#[test]
fn installs_contents_and_shortcut_and_rejects_existing_destination() {
    let (directory, source) = fixture();
    let destination = directory.path().join("Meu programa 100%");
    let menu = directory.path().join("applications");
    let install = || {
        install::install(
            Package::open(&source).unwrap(),
            &destination,
            Some(&menu),
            |_| {},
        )
    };
    let result = install().unwrap();
    assert!(result.shortcut_error.is_none());
    assert_eq!(
        fs::read(destination.join("assets/resource.txt")).unwrap(),
        b"recurso"
    );
    assert!(destination.join("assets/empty").is_dir());
    assert_ne!(
        fs::metadata(&result.executable)
            .unwrap()
            .permissions()
            .mode()
            & 0o111,
        0
    );
    let shortcut = fs::read_to_string(menu.join("example.desktop")).unwrap();
    assert!(shortcut.contains("Meu programa 100%%/example"));
    assert!(install().is_err());
    assert_eq!(
        fs::read(&result.executable).unwrap(),
        b"#!/bin/sh\nprintf ok > launched\n"
    );
}

#[test]
fn damaged_archive_leaves_no_partial_installation() {
    let (directory, source) = fixture();
    let mut file = File::open(&source).unwrap();
    let (_, end) = embedded_offsets(&mut file).unwrap().unwrap();
    let mut bytes = fs::read(&source).unwrap();
    bytes[end as usize - 8] ^= 0xff; // CRC do gzip
    fs::write(&source, bytes).unwrap();
    let destination = directory.path().join("example");
    assert!(install::install(Package::open(&source).unwrap(), &destination, None, |_| {}).is_err());
    assert!(!destination.exists());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 4);
}

#[test]
fn packaging_rejects_symlinks() {
    let (directory, source) = fixture();
    let root = directory.path();
    std::os::unix::fs::symlink("assets", root.join("files/link")).unwrap();
    let result = pack_from(
        &source,
        &root.join("app.json"),
        &root.join("files"),
        &root.join("other"),
    );
    assert!(result.is_err());
    assert!(!root.join("other").exists());
}
