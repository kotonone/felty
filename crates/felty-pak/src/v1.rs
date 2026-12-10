mod entry;
mod error;
mod package;
#[cfg(feature = "writer")]
mod writer;

pub use entry::Entry;
pub use error::Error;
pub use package::Package;
#[cfg(feature = "writer")]
pub use writer::PackageWriter;

/// パッケージのマジックナンバー
pub const MAGIC_NUMBER: [u8; 4] = *b"FPAK";
/// 現在のバージョン。上位 4 bit がメジャー、下位 4 bit がマイナー
pub const VERSION: u8 = 0x10;
