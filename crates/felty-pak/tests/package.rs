use std::io::Cursor;

use felty_pak::v1::{Package, PackageWriter};

fn create_package(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = PackageWriter::new(Cursor::new(Vec::new()));
    for (path, data) in entries {
        writer.add(path, data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn entries_round_trip() {
    let bytes = create_package(&[
        ("index.html", b"<html></html>"),
        ("assets/app.js", b"console.log(1)"),
        ("assets/nested/data.txt", b"data"),
    ]);
    let mut package = Package::new(Cursor::new(bytes)).unwrap();

    assert_eq!(package.read("index.html").unwrap().unwrap(), b"<html></html>");
    assert_eq!(package.read("assets/app.js").unwrap().unwrap(), b"console.log(1)");
    assert_eq!(package.read("missing.txt").unwrap(), None);
    assert_eq!(package.entry("assets/nested/data.txt").unwrap().size, 4);
    assert_eq!(package.entries().count(), 3);
}

#[test]
fn empty_package_round_trips() {
    let bytes = create_package(&[]);
    let package = Package::new(Cursor::new(bytes)).unwrap();

    assert_eq!(package.entries().count(), 0);
}

#[test]
fn ranges_read_only_the_requested_bytes() {
    let bytes = create_package(&[("movie.bin", &[0, 1, 2, 3, 4, 5, 6, 7])]);
    let mut package = Package::new(Cursor::new(bytes)).unwrap();

    assert_eq!(package.read_range("movie.bin", 2..5).unwrap().unwrap(), vec![2, 3, 4]);
    assert_eq!(package.read_range("movie.bin", 6..8).unwrap().unwrap(), vec![6, 7]);
    assert_eq!(package.read_range("movie.bin", 4..4).unwrap().unwrap(), Vec::<u8>::new());
    assert!(package.read_range("movie.bin", 5..3).is_err());
    assert!(package.read_range("movie.bin", 0..9).is_err());
    assert_eq!(package.read_range("missing.bin", 0..1).unwrap(), None);
}

#[test]
fn paths_are_normalized_and_traversal_is_rejected() {
    let mut writer = PackageWriter::new(Cursor::new(Vec::new()));
    writer.add("/assets/./app.js", b"js").unwrap();
    assert!(writer.add("../secret", b"secret").is_err());
    assert!(writer.add("assets/../secret", b"secret").is_err());
    assert!(writer.add("assets/app.js", b"duplicate").is_err());

    let bytes = writer.finish().unwrap().into_inner();
    let mut package = Package::new(Cursor::new(bytes)).unwrap();
    assert!(package.read("assets/app.js").unwrap().is_some());
}

#[test]
fn corrupted_data_is_detected() {
    let mut bytes = create_package(&[("index.html", b"hello")]);
    let position = bytes.windows(5).position(|window| window == b"hello").unwrap();
    bytes[position] ^= 0xFF;

    let mut package = Package::new(Cursor::new(bytes)).unwrap();
    assert!(package.read("index.html").is_err());
}

#[test]
fn corrupted_index_is_detected() {
    let mut bytes = create_package(&[("index.html", b"hello")]);
    let footer_offset = bytes.len() - 21;
    let index_offset = u64::from_le_bytes(bytes[footer_offset..footer_offset + 8].try_into().unwrap()) as usize;
    bytes[index_offset + 2] ^= 0xFF;

    assert!(Package::new(Cursor::new(bytes)).is_err());
}

#[test]
fn invalid_magic_and_version_are_rejected() {
    let mut bytes = create_package(&[("index.html", b"hello")]);
    let length = bytes.len();
    bytes[length - 5] = b'X';
    assert!(Package::new(Cursor::new(bytes)).is_err());

    let mut bytes = create_package(&[("index.html", b"hello")]);
    let length = bytes.len();
    bytes[length - 1] = 0x20;
    assert!(Package::new(Cursor::new(bytes)).is_err());
}
