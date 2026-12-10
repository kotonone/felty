/// CRC32 (IEEE) の計算に使用するテーブル
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut index = 0;

    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;

        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }

        table[index] = value;
        index += 1;
    }

    table
};

/// データの CRC32 を計算します。
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;

    for byte in data {
        crc = CRC32_TABLE[((crc ^ *byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }

    crc ^ u32::MAX
}

/// パッケージ内のパスを正規化します。
///
/// 空のパス、NUL を含むパス、および親ディレクトリを指すパスは None を返します。
pub(crate) fn normalize_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }

    let normalized = path.replace('\\', "/");
    let mut components = Vec::new();
    for component in normalized.split('/') {
        match component {
            "" | "." => continue,
            ".." => return None,
            other => components.push(other),
        }
    }

    if components.is_empty() {
        None
    } else {
        Some(components.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_known_values() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn paths_are_normalized() {
        assert_eq!(normalize_path("/assets/./app.js").as_deref(), Some("assets/app.js"));
        assert_eq!(normalize_path("assets\\app.js").as_deref(), Some("assets/app.js"));
        assert_eq!(normalize_path("../secret"), None);
        assert_eq!(normalize_path("assets/../secret"), None);
        assert_eq!(normalize_path(""), None);
        assert_eq!(normalize_path("a\0b"), None);
    }
}
