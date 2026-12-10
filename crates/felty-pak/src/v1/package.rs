use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
};

use crate::{
    util::{crc32, normalize_path},
    v1::{entry::Entry, error::Error, MAGIC_NUMBER, VERSION},
};

/// v1 のフッター長
const FOOTER_LENGTH: u64 = 21;
/// フッター末尾のマジックナンバーとバージョンの長さ
const FOOTER_TRAILER_LENGTH: u64 = 5;

/// パッケージを読み込むための型
pub struct Package<R> {
    /// パッケージの読み込み元
    source: R,
    /// パスからエントリへの対応
    entries: HashMap<String, Entry>,
}

impl<R: Read + Seek> Package<R> {
    /// パッケージを読み込み、エントリの一覧を準備します。
    pub fn new(mut source: R) -> Result<Self, Error> {
        let end = source.seek(SeekFrom::End(0))?;
        if end < FOOTER_TRAILER_LENGTH {
            return Err(Error::BrokenFile);
        }

        source.seek(SeekFrom::End(-(FOOTER_TRAILER_LENGTH as i64)))?;
        let mut trailer = [0u8; FOOTER_TRAILER_LENGTH as usize];
        source.read_exact(&mut trailer)?;

        if trailer[..4] != MAGIC_NUMBER {
            return Err(Error::InvalidMagic);
        }
        let version = trailer[4];
        if version != VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if end < FOOTER_LENGTH {
            return Err(Error::BrokenFile);
        }

        let footer_offset = end - FOOTER_LENGTH;
        source.seek(SeekFrom::Start(footer_offset))?;
        let index_offset = read_u64(&mut source)?;
        let entry_count = read_u32(&mut source)?;
        let index_checksum = read_u32(&mut source)?;

        if index_offset > footer_offset {
            return Err(Error::BrokenFile);
        }

        let index_length: usize = (footer_offset - index_offset).try_into()?;
        let mut index = vec![0u8; index_length];
        source.seek(SeekFrom::Start(index_offset))?;
        source.read_exact(&mut index)?;

        if crc32(&index) != index_checksum {
            return Err(Error::BrokenFile);
        }

        let mut entries = HashMap::new();
        let mut cursor = 0;
        for _ in 0..entry_count {
            let path_length = read_u16_from(&index, &mut cursor)? as usize;
            let path = read_slice(&index, &mut cursor, path_length)?;
            let path = String::from_utf8(path.to_vec())?;
            let offset = read_u64_from(&index, &mut cursor)?;
            let size = read_u64_from(&index, &mut cursor)?;
            let checksum = read_u32_from(&index, &mut cursor)?;

            let normalized = normalize_path(&path).ok_or(Error::InvalidPath)?;
            if normalized != path {
                return Err(Error::InvalidPath);
            }
            if offset.checked_add(size).map_or(true, |data_end| data_end > index_offset) {
                return Err(Error::BrokenFile);
            }
            if entries.insert(path.clone(), Entry { path, offset, size, checksum }).is_some() {
                return Err(Error::BrokenFile);
            }
        }

        if cursor != index.len() {
            return Err(Error::BrokenFile);
        }

        Ok(Self { source, entries })
    }

    /// 指定されたパスのエントリを返します。
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.get(path)
    }

    /// パッケージ内のエントリを返します。
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    /// 指定されたパスのデータ全体を読み込みます。
    ///
    /// エントリが存在しない場合は None を返します。
    pub fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some(entry) = self.entries.get(path).cloned() else {
            return Ok(None);
        };

        let data = self.read_bytes(entry.offset, entry.size)?;
        if crc32(&data) != entry.checksum {
            return Err(Error::BrokenFile);
        }

        Ok(Some(data))
    }

    /// 指定されたパスのデータの範囲を読み込みます。
    ///
    /// エントリが存在しない場合は None を返します。
    pub fn read_range(&mut self, path: &str, range: Range<u64>) -> Result<Option<Vec<u8>>, Error> {
        let Some(entry) = self.entries.get(path).cloned() else {
            return Ok(None);
        };
        if range.start > range.end || range.end > entry.size {
            return Err(Error::InvalidRange);
        }

        let offset = entry.offset.checked_add(range.start).ok_or(Error::InvalidRange)?;
        self.read_bytes(offset, range.end - range.start).map(Some)
    }

    fn read_bytes(&mut self, offset: u64, size: u64) -> Result<Vec<u8>, Error> {
        let size: usize = size.try_into()?;
        let mut data = vec![0u8; size];
        self.source.seek(SeekFrom::Start(offset))?;
        self.source.read_exact(&mut data)?;
        Ok(data)
    }
}

impl Package<BufReader<File>> {
    /// パッケージファイルを開きます。
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

fn read_u32(source: &mut impl Read) -> Result<u32, Error> {
    let mut bytes = [0u8; 4];
    source.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(source: &mut impl Read) -> Result<u64, Error> {
    let mut bytes = [0u8; 8];
    source.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_slice<'a>(index: &'a [u8], cursor: &mut usize, length: usize) -> Result<&'a [u8], Error> {
    let end = cursor.checked_add(length).ok_or(Error::BrokenFile)?;
    if end > index.len() {
        return Err(Error::BrokenFile);
    }

    let slice = &index[*cursor..end];
    *cursor = end;
    Ok(slice)
}

fn read_u16_from(index: &[u8], cursor: &mut usize) -> Result<u16, Error> {
    let bytes = read_slice(index, cursor, 2)?;
    Ok(u16::from_le_bytes(bytes.try_into().unwrap()))
}

fn read_u32_from(index: &[u8], cursor: &mut usize) -> Result<u32, Error> {
    let bytes = read_slice(index, cursor, 4)?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}

fn read_u64_from(index: &[u8], cursor: &mut usize) -> Result<u64, Error> {
    let bytes = read_slice(index, cursor, 8)?;
    Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
}
