use anyhow::{bail, Context, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
};
use walkdir::WalkDir;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarGz,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::TarGz => "tar.gz",
        }
    }

    pub fn detect(path: &Path) -> Result<Self> {
        let name = path.to_string_lossy().to_lowercase();
        if name.ends_with(".zip") {
            Ok(Self::Zip)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Ok(Self::TarGz)
        } else {
            bail!("Supported archives: .zip, .tar.gz and .tgz")
        }
    }
}

struct Entry {
    source: PathBuf,
    name: PathBuf,
    directory: bool,
}

fn collect_entries(sources: &[PathBuf], output: &Path) -> Result<Vec<Entry>> {
    let parent = output.parent().context("Choose a destination folder")?;
    let parent = parent.canonicalize().context("Destination folder does not exist")?;
    let output = parent.join(output.file_name().context("Invalid output name")?);
    let mut names = HashSet::new();
    let mut entries = Vec::new();

    for source in sources {
        let metadata = fs::symlink_metadata(source)?;
        if metadata.file_type().is_symlink() {
            bail!("Symbolic links are unsupported: {}", source.display());
        }
        let source = source.canonicalize()?;
        if output == source || (source.is_dir() && output.starts_with(&source)) {
            bail!("Choose a destination outside the source folder");
        }
        let root = source.file_name().context("Cannot archive a filesystem root")?;
        if !names.insert(root.to_os_string()) {
            bail!("Selected items have the same name: {}", root.to_string_lossy());
        }
        for item in WalkDir::new(&source).follow_links(false) {
            let item = item?;
            let kind = item.file_type();
            if !kind.is_dir() && !kind.is_file() {
                bail!("Unsupported file type: {}", item.path().display());
            }
            let name = PathBuf::from(root).join(item.path().strip_prefix(&source)?);
            entries.push(Entry {
                source: item.into_path(),
                name,
                directory: kind.is_dir(),
            });
        }
    }
    if entries.is_empty() {
        bail!("Add files or folders first");
    }
    Ok(entries)
}

fn zip_name(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        let Component::Normal(part) = component else {
            bail!("Invalid archive path");
        };
        let part = part.to_str().context("ZIP filenames must be valid UTF-8")?;
        if part.contains('\\') || part.contains(':') {
            bail!("Filename is incompatible with ZIP on Windows: {part}");
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn create_file(path: &Path) -> Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
        .with_context(|| format!("Cannot create {} (it may already exist)", path.display()))
}

pub fn compress(
    sources: &[PathBuf], output: &Path, format: Format, level: u32,
    mut progress: impl FnMut(usize, usize),
) -> Result<()> {
    let entries = collect_entries(sources, output)?;
    let file = create_file(output)?;
    let result = (|| -> Result<()> {
        match format {
            Format::Zip => {
                let mut writer = ZipWriter::new(file);
                let options = SimpleFileOptions::default()
                    .compression_method(CompressionMethod::Deflated)
                    .compression_level(Some(i64::from(level)))
                    .large_file(true)
                    .unix_permissions(0o644);
                for (index, entry) in entries.iter().enumerate() {
                    let name = zip_name(&entry.name)?;
                    if entry.directory {
                        writer.add_directory(format!("{name}/"), options.unix_permissions(0o755))?;
                    } else {
                        writer.start_file(name, options)?;
                        io::copy(&mut File::open(&entry.source)?, &mut writer)?;
                    }
                    progress(index + 1, entries.len());
                }
                writer.finish()?.sync_all()?;
            }
            Format::TarGz => {
                let encoder = GzEncoder::new(file, Compression::new(level));
                let mut writer = tar::Builder::new(encoder);
                writer.follow_symlinks(false);
                for (index, entry) in entries.iter().enumerate() {
                    writer.append_path_with_name(&entry.source, &entry.name)?;
                    progress(index + 1, entries.len());
                }
                writer.into_inner()?.finish()?.sync_all()?;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(output);
    }
    result
}

fn safe_path(path: &Path) -> Result<PathBuf> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => {
                let text = name.to_string_lossy();
                if text.contains('\\') || text.contains(':') {
                    bail!("Unsafe archive path: {}", path.display());
                }
                clean.push(name);
            }
            Component::CurDir => {}
            _ => bail!("Unsafe archive path: {}", path.display()),
        }
    }
    if clean.as_os_str().is_empty() {
        bail!("Empty archive path");
    }
    Ok(clean)
}

fn extract_entry(
    destination: &Path, relative: &Path, directory: bool, reader: &mut impl io::Read,
) -> Result<()> {
    let target = destination.join(safe_path(relative)?);
    if directory {
        fs::create_dir_all(target)?;
    } else {
        fs::create_dir_all(target.parent().context("Invalid archive path")?)?;
        io::copy(reader, &mut create_file(&target)?)?;
    }
    Ok(())
}

pub fn extract(
    source: &Path, destination: &Path, mut progress: impl FnMut(usize, usize),
) -> Result<()> {
    let format = Format::detect(source)?;
    let file = File::open(source)?;
    fs::create_dir(destination).with_context(|| {
        format!("Cannot create {} (choose a new folder name)", destination.display())
    })?;
    let result = (|| -> Result<()> {
        match format {
            Format::Zip => {
                let mut archive = ZipArchive::new(file)?;
                let total = archive.len();
                for index in 0..total {
                    let mut entry = archive.by_index(index)?;
                    let path = entry.enclosed_name().context("Unsafe ZIP entry path")?;
                    if entry.unix_mode().is_some_and(|mode| {
                        let kind = mode & 0o170000;
                        kind != 0 && kind != 0o100000 && kind != 0o040000
                    }) {
                        bail!("Archive contains a link or special file");
                    }
                    let directory = entry.is_dir();
                    extract_entry(destination, &path, directory, &mut entry)?;
                    progress(index + 1, total);
                }
            }
            Format::TarGz => {
                let mut archive = tar::Archive::new(GzDecoder::new(file));
                for (index, entry) in archive.entries()?.enumerate() {
                    let mut entry = entry?;
                    let kind = entry.header().entry_type();
                    if !kind.is_dir() && !kind.is_file() {
                        bail!("Archive contains a link or special file");
                    }
                    let path = entry.path()?.into_owned();
                    if kind.is_dir() && path.components().all(|part| part == Component::CurDir) {
                        continue;
                    }
                    extract_entry(destination, &path, kind.is_dir(), &mut entry)?;
                    progress(index + 1, 0);
                }
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(destination);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_paths() {
        for path in ["../escape", "/absolute", "a/../../escape", "C:/file", "a\\..\\escape"] {
            assert!(safe_path(Path::new(path)).is_err(), "{path}");
        }
        assert_eq!(safe_path(Path::new("folder/file.txt")).unwrap(), Path::new("folder/file.txt"));
    }

    #[test]
    fn round_trip_both_formats() {
        let base = std::env::temp_dir().join(format!("clearzip-test-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let input = base.join("input");
        fs::create_dir_all(input.join("empty")).unwrap();
        fs::write(input.join("hello.txt"), b"hello world").unwrap();
        for format in [Format::Zip, Format::TarGz] {
            let archive = base.join(format!("bundle.{}", format.extension()));
            let output = base.join(format!("out-{}", format.extension()));
            compress(&[input.clone()], &archive, format, 6, |_, _| {}).unwrap();
            assert!(compress(&[input.clone()], &archive, format, 6, |_, _| {}).is_err());
            extract(&archive, &output, |_, _| {}).unwrap();
            assert_eq!(fs::read(output.join("input/hello.txt")).unwrap(), b"hello world");
            assert!(output.join("input/empty").is_dir());
            assert!(extract(&archive, &output, |_, _| {}).is_err());
        }
        fs::remove_dir_all(base).unwrap();
    }
}
