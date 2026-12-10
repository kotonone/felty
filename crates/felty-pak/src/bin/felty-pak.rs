use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    process,
};

use felty_pak::v1::{Package, PackageWriter};

fn print_help() {
    println!(
        "\
felty-pak - felty のパッケージを操作します

Usage:
  felty-pak pack <source> <destination>
  felty-pak unpack <package> <destination>
  felty-pak list <package>

Commands:
  pack      ディレクトリをパッケージにまとめます
  unpack    パッケージをディレクトリに展開します
  list      パッケージ内のエントリを一覧します"
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    let result: Result<(), Box<dyn std::error::Error>> = match args.as_slice() {
        [command, source, destination] if command == "pack" => pack(Path::new(source), Path::new(destination)),
        [command, package, destination] if command == "unpack" => unpack(Path::new(package), Path::new(destination)),
        [command, package] if command == "list" => list(Path::new(package)),
        [command] if command == "-h" || command == "--help" => {
            print_help();
            Ok(())
        }
        _ => {
            print_help();
            process::exit(2);
        }
    };

    if let Err(error) = result {
        eprintln!("felty-pak: {}", error);
        process::exit(1);
    }
}

fn pack(source: &Path, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !source.is_dir() {
        return Err(format!("Source is not a directory: {}", source.display()).into());
    }
    if destination.is_dir() {
        return Err(format!("Destination is a directory: {}", destination.display()).into());
    }
    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut files = Vec::new();
    collect_files(source, source, &mut files)?;
    files.sort_by(|left, right| left.0.cmp(&right.0));

    let mut writer = PackageWriter::new(fs::File::create(destination)?);
    for (path, source_path) in &files {
        writer.add(path, &fs::read(source_path)?)?;
    }
    writer.finish()?;

    println!("Packed {} files into {}", files.len(), destination.display());
    Ok(())
}

fn unpack(package_path: &Path, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut package = Package::open(package_path)?;
    let entries = package.entries().cloned().collect::<Vec<_>>();

    for entry in &entries {
        let target = safe_join(destination, &entry.path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = package
            .read(&entry.path)?
            .ok_or_else(|| format!("Entry disappeared: {}", entry.path))?;
        fs::write(target, data)?;
    }

    println!("Unpacked {} files into {}", entries.len(), destination.display());
    Ok(())
}

fn list(package_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let package = Package::open(package_path)?;
    let mut entries = package.entries().collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.path.as_str());

    for entry in entries {
        println!("{}\t{}", entry.size, entry.path);
    }

    Ok(())
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        let file_type = entry.file_type()?;

        if file_type.is_dir() {
            collect_files(root, &path, files)?;
        } else if file_type.is_file() {
            push_file(root, &path, files);
        } else if file_type.is_symlink() {
            if entry.metadata()?.is_dir() {
                collect_files(root, &path, files)?;
            } else {
                push_file(root, &path, files);
            }
        }
    }

    Ok(())
}

fn push_file(root: &Path, path: &Path, files: &mut Vec<(String, PathBuf)>) {
    let relative = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    files.push((relative, path.to_owned()));
}

fn safe_join(base: &Path, path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(path);
    if relative.is_absolute()
        || !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(format!("Invalid package path: {}", path));
    }

    Ok(base.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_paths_cannot_escape_the_destination() {
        let base = Path::new("/tmp/felty-pak-test");

        assert_eq!(safe_join(base, "assets/app.js").unwrap(), base.join("assets/app.js"));
        assert!(safe_join(base, "../secret").is_err());
        assert!(safe_join(base, "/etc/passwd").is_err());
    }
}
