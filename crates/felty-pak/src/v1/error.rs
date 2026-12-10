use std::fmt;

/// パッケージの読み書きで発生するエラー
#[derive(Debug)]
pub enum Error {
    /// 入出力エラー
    Io(std::io::Error),
    /// マジックナンバーが一致しない
    InvalidMagic,
    /// 未対応のバージョン
    UnsupportedVersion(u8),
    /// パッケージのデータが壊れている
    BrokenFile,
    /// パッケージ内のパスが不正
    InvalidPath,
    /// 同じパスが複数回追加された
    DuplicateEntry(String),
    /// 読み込む範囲が不正
    InvalidRange,
    /// プラットフォームの制約により値を表現できない
    PlatformLimitation,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "I/O error: {}", error),
            Error::InvalidMagic => write!(f, "invalid magic number"),
            Error::UnsupportedVersion(version) => write!(f, "unsupported version: 0x{:02x}", version),
            Error::BrokenFile => write!(f, "broken package file"),
            Error::InvalidPath => write!(f, "invalid package path"),
            Error::DuplicateEntry(path) => write!(f, "duplicate package entry: {}", path),
            Error::InvalidRange => write!(f, "invalid read range"),
            Error::PlatformLimitation => write!(f, "value cannot be represented on this platform"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}

impl From<std::string::FromUtf8Error> for Error {
    fn from(_: std::string::FromUtf8Error) -> Self {
        Error::BrokenFile
    }
}

impl From<std::num::TryFromIntError> for Error {
    fn from(_: std::num::TryFromIntError) -> Self {
        Error::PlatformLimitation
    }
}
