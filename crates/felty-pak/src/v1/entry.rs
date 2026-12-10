/// パッケージ内の 1 エントリ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// パッケージ内の相対パス
    pub path: String,
    /// データの開始位置
    pub offset: u64,
    /// データの長さ
    pub size: u64,
    /// データの CRC32
    pub checksum: u32,
}
