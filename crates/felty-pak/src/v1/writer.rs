use std::{
    collections::HashSet,
    io::{Seek, Write},
};

use crate::{
    util::{crc32, normalize_path},
    v1::{entry::Entry, error::Error, MAGIC_NUMBER, VERSION},
};

/// パッケージを生成するためのライタ
pub struct PackageWriter<W: Write + Seek> {
    /// 書き込み先
    writer: W,
    /// 追加されたエントリ
    entries: Vec<Entry>,
    /// 追加済みのパス
    paths: HashSet<String>,
}

impl<W: Write + Seek> PackageWriter<W> {
    /// 新しいパッケージライタを作成します。
    ///
    /// 現在の書き込み位置からデータを記録します。
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            entries: Vec::new(),
            paths: HashSet::new(),
        }
    }

    /// パスとデータを追加します。
    pub fn add(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        let path = normalize_path(path).ok_or(Error::InvalidPath)?;
        if !self.paths.insert(path.clone()) {
            return Err(Error::DuplicateEntry(path));
        }

        let offset = self.writer.stream_position()?;
        self.writer.write_all(data)?;
        self.entries.push(Entry {
            path,
            offset,
            size: data.len() as u64,
            checksum: crc32(data),
        });

        Ok(())
    }

    /// インデックスとフッターを書き込み、パッケージを完成させます。
    pub fn finish(mut self) -> Result<W, Error> {
        let index_offset = self.writer.stream_position()?;
        let entry_count: u32 = self.entries.len().try_into()?;

        let mut index = Vec::new();
        for entry in &self.entries {
            let path_length: u16 = entry.path.len().try_into()?;
            index.extend_from_slice(&path_length.to_le_bytes());
            index.extend_from_slice(entry.path.as_bytes());
            index.extend_from_slice(&entry.offset.to_le_bytes());
            index.extend_from_slice(&entry.size.to_le_bytes());
            index.extend_from_slice(&entry.checksum.to_le_bytes());
        }

        let index_checksum = crc32(&index);
        self.writer.write_all(&index)?;

        self.writer.write_all(&index_offset.to_le_bytes())?;
        self.writer.write_all(&entry_count.to_le_bytes())?;
        self.writer.write_all(&index_checksum.to_le_bytes())?;
        self.writer.write_all(&MAGIC_NUMBER)?;
        self.writer.write_all(&[VERSION])?;
        self.writer.flush()?;

        Ok(self.writer)
    }
}
