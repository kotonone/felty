mod responder;

pub use responder::Responder;

use std::{fs, path::PathBuf, process};

use http::{Method, Request, StatusCode};
use wry::RequestAsyncResponder;

use crate::core::open_webview_manual;

/// MIME タイプを予測します。
fn guess_mime(path: &str) -> &'static str {
    let path = path.to_ascii_lowercase();

    if path.ends_with(".html") || path.ends_with(".htm") {
        "text/html"
    } else if path.ends_with(".css") {
        "text/css"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "text/javascript"
    } else if path.ends_with(".json") || path.ends_with(".map") {
        "application/json"
    } else if path.ends_with(".webmanifest") {
        "application/manifest+json"
    } else if path.ends_with(".xml") {
        "application/xml"
    } else if path.ends_with(".txt") || path.ends_with(".yaml") || path.ends_with(".yml") || path.ends_with(".toml") {
        "text/plain"
    } else if path.ends_with(".md") {
        "text/markdown"
    } else if path.ends_with(".csv") {
        "text/csv"
    } else if path.ends_with(".pdf") {
        "application/pdf"
    } else if path.ends_with(".mp3") {
        "audio/mpeg"
    } else if path.ends_with(".wav") {
        "audio/wav"
    } else if path.ends_with(".m4a") {
        "audio/mp4"
    } else if path.ends_with(".aac") {
        "audio/aac"
    } else if path.ends_with(".flac") {
        "audio/flac"
    } else if path.ends_with(".ogg") || path.ends_with(".opus") {
        "audio/ogg"
    } else if path.ends_with(".mp4") || path.ends_with(".m4v") {
        "video/mp4"
    } else if path.ends_with(".webm") {
        "video/webm"
    } else if path.ends_with(".ogv") {
        "video/ogg"
    } else if path.ends_with(".mov") {
        "video/quicktime"
    } else if path.ends_with(".mkv") {
        "video/x-matroska"
    } else if path.ends_with(".m3u8") {
        "application/vnd.apple.mpegurl"
    } else if path.ends_with(".mpd") {
        "application/dash+xml"
    } else if path.ends_with(".vtt") {
        "text/vtt"
    } else if path.ends_with(".srt") {
        "application/x-subrip"
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        "image/jpeg"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".gif") {
        "image/gif"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".webp") {
        "image/webp"
    } else if path.ends_with(".avif") {
        "image/avif"
    } else if path.ends_with(".bmp") {
        "image/bmp"
    } else if path.ends_with(".tif") || path.ends_with(".tiff") {
        "image/tiff"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else if path.ends_with(".ttf") {
        "font/ttf"
    } else if path.ends_with(".otf") {
        "font/otf"
    } else if path.ends_with(".woff") {
        "font/woff"
    } else if path.ends_with(".woff2") {
        "font/woff2"
    } else if path.ends_with(".eot") {
        "application/vnd.ms-fontobject"
    } else if path.ends_with(".wasm") {
        "application/wasm"
    } else if path.ends_with(".glb") {
        "model/gltf-binary"
    } else if path.ends_with(".gltf") {
        "model/gltf+json"
    } else if path.ends_with(".obj") {
        "model/obj"
    } else if path.ends_with(".zip") {
        "application/zip"
    } else if path.ends_with(".gz") {
        "application/gzip"
    } else {
        "application/octet-stream"
    }
}

/// カスタムプロトコルを使用した URL を、パッケージおよびパスに変換します。
///
/// OS やバックエンドの WebView (WebView2 / WebKit) の仕様により、
/// 要求される URL のスキーマやホスト名が異なるパターンが存在するため、複数のパターンでフォールバック処理を行います。
///
/// また、URL のパスに `package_prefix` が含まれるかどうかでパッケージを判別します:
/// - ルートへのアクセス (例: `protocol://host/index.html`) -> `(runtime_package, "index.html")`
/// - 別パッケージへのアクセス (例: `protocol://host/package_prefix/Assets.pak/img.png`) -> `("Assets.pak", "img.png")`
pub fn to_package_and_path(url: &str) -> Option<(String, String)> {
    let config = crate::config::get_global();

    // NOTE: OS や wry のバージョンによって渡される URL の形式が異なるため、以下の3パターンをすべて許容する
    // 1. http(s)://protocol.host/ (Windows のフォールバック)
    // 2. protocol://host/ (カスタムプロトコル)
    let prefix_windows_http = format!("http://{}.{}/", config.internal_protocol, config.internal_host);
    let prefix_windows_https = format!("https://{}.{}/", config.internal_protocol, config.internal_host);
    let prefix_custom_protocol = format!("{}://{}/", config.internal_protocol, config.internal_host);

    let path_part = if url.starts_with(&prefix_windows_http) {
        &url[prefix_windows_http.len()..]
    } else if url.starts_with(&prefix_windows_https) {
        &url[prefix_windows_https.len()..]
    } else if url.starts_with(&prefix_custom_protocol) {
        &url[prefix_custom_protocol.len()..]
    } else {
        return None;
    };

    // NOTE: 先頭のスラッシュを取り除いたプレフィックスを取得 (例: "/_pkg/" -> "_pkg/")
    let prefix = if config.package_prefix.starts_with('/') {
        &config.package_prefix[1..]
    } else {
        &config.package_prefix
    };

    // NOTE: パスが package_prefix から始まる場合は他パッケージへのアクセスとみなす
    // 例: "_pkg/Assets.pak/images/logo.png" -> package: "Assets.pak", path: "images/logo.png"
    if path_part.starts_with(prefix) {
        let rest = &path_part[prefix.len()..];
        let (package, path) = rest.split_once('/').unwrap_or((rest, ""));
        Some((package.to_string(), path.to_string()))
    } else {
        // NOTE: プレフィックスを持たない通常のアクセスは、ランタイムパッケージへのアクセスとして扱う
        let clean_path = if path_part.starts_with('/') {
            &path_part[1..]
        } else {
            path_part
        };
        Some((config.runtime_package.clone(), clean_path.to_string()))
    }
}

/// パッケージおよびパスを、カスタムプロトコルを使用した URL に変換します。
///
/// `to_package_and_path` の逆の処理を行います。
///
/// - ランタイムパッケージ: `protocol://host/index.html`
/// - 別パッケージ: `protocol://host/package_prefix/Assets.pak/img.png`
pub fn to_custom_protocol_path(package: &str, path: &str) -> String {
    let config = crate::config::get_global();

    // NOTE: `protocol://host` をベース URL に設定
    let base = format!("{}://{}", config.internal_protocol, config.internal_host);

    let clean_path = if path.starts_with('/') { &path[1..] } else { path };
    if package == config.runtime_package {
        // NOTE: ランタイムパッケージへのアクセスは、ルート直下にマッピング
        format!("{}/{}", base, clean_path)
    } else {
        // NOTE: 他のパッケージへのアクセスは、プレフィックスを付与してルーティング用の URL を組み立てる
        let prefix = if config.package_prefix.starts_with('/') {
            &config.package_prefix[1..]
        } else {
            &config.package_prefix
        };
        format!("{}/{}{}/{}", base, prefix, package, clean_path)
    }
}

/// パーセントエンコードされた文字列をデコードします。
///
/// 不正なエンコード、または UTF-8 として解釈できない場合は None を返します。
fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = (*bytes.get(index + 1)? as char).to_digit(16)?;
            let low = (*bytes.get(index + 2)? as char).to_digit(16)?;
            result.push((high * 16 + low) as u8);
            index += 3;
        } else {
            result.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8(result).ok()
}

/// リクエストパスを正規化します。
///
/// query と fragment を除去し、パーセントエンコードをデコードします。
/// 空の要素と `.` は無視し、`..` を含むパスは拒否します。
fn normalize_request_path(request_path: &str) -> Result<String, StatusCode> {
    let path = request_path.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(path).ok_or(StatusCode::BAD_REQUEST)?;

    if decoded.contains('\0') {
        return Err(StatusCode::BAD_REQUEST);
    }

    let mut components = Vec::new();
    for component in decoded.split(['/', '\\']) {
        match component {
            "" | "." => continue,
            ".." => return Err(StatusCode::FORBIDDEN),
            other => components.push(other),
        }
    }

    Ok(components.join("/"))
}

/// パッケージのルートディレクトリとリクエストパスから、実際のファイルパスを解決します。
///
/// パッケージの外を指すパス、絶対パス、および不正なパーセントエンコードは拒否します。
#[cfg_attr(not(debug_assertions), allow(dead_code))]
fn resolve_package_path(base: &std::path::Path, request_path: &str) -> Result<PathBuf, StatusCode> {
    let normalized = normalize_request_path(request_path)?;
    let relative: PathBuf = normalized.split('/').filter(|component| !component.is_empty()).collect();

    if !relative.components().all(|component| matches!(component, std::path::Component::Normal(_))) {
        return Err(StatusCode::FORBIDDEN);
    }

    let base = fs::canonicalize(base).map_err(|error| {
        log::debug!("Failed to canonicalize package directory: {}", error);
        match error.kind() {
            std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
            std::io::ErrorKind::PermissionDenied => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    })?;
    let target = fs::canonicalize(base.join(relative)).map_err(|error| {
        log::debug!("Failed to canonicalize package entry: {}", error);
        match error.kind() {
            std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
            std::io::ErrorKind::PermissionDenied => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    })?;

    if !target.starts_with(&base) {
        return Err(StatusCode::FORBIDDEN);
    }

    Ok(target)
}

/// パッケージのルートディレクトリとリクエストパスから、配信するファイルパスを解決します。
///
/// 空パス、末尾がスラッシュのパス、およびディレクトリは index.html に解決します。
#[cfg_attr(not(debug_assertions), allow(dead_code))]
fn resolve_package_file(base: &std::path::Path, request_path: &str) -> Result<PathBuf, StatusCode> {
    let target = resolve_package_path(base, request_path)?;
    if target.is_dir() {
        let index = target.join("index.html");
        let index = fs::canonicalize(index).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
            std::io::ErrorKind::PermissionDenied => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
        let base = fs::canonicalize(base).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if !index.starts_with(&base) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(index)
    } else {
        Ok(target)
    }
}

/// dev_server のオリジンから WebSocket のオリジンを組み立てます。
///
/// 例: `http://localhost:5173` は `ws://localhost:5173` になります。
#[cfg_attr(not(debug_assertions), allow(dead_code))]
fn dev_server_websocket_origin(dev_server: &str) -> String {
    let origin = dev_server.trim_end_matches('/');

    if let Some(rest) = origin.strip_prefix("https://") {
        format!("wss://{}", rest)
    } else if let Some(rest) = origin.strip_prefix("http://") {
        format!("ws://{}", rest)
    } else if origin.starts_with("ws://") || origin.starts_with("wss://") {
        origin.to_owned()
    } else {
        format!("ws://{}", origin)
    }
}

/// Range ヘッダーを解析します。
///
/// 戻り値は開始位置と終了位置で、両端を含みます。
/// Range ヘッダーがない場合は None、不正または満たせない範囲の場合は Err(()) を返します。
fn parse_range(value: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    let spec = spec.split(',').next().unwrap_or("").trim();
    let (start, end) = spec.split_once('-').ok_or(())?;

    if size == 0 {
        return Err(());
    }

    if start.is_empty() {
        let suffix: u64 = end.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        Ok(Some((size.saturating_sub(suffix), size - 1)))
    } else {
        let start: u64 = start.parse().map_err(|_| ())?;
        if start >= size {
            return Err(());
        }
        let end = if end.is_empty() {
            size - 1
        } else {
            end.parse::<u64>().map_err(|_| ())?.min(size - 1)
        };
        if end < start {
            return Err(());
        }
        Ok(Some((start, end)))
    }
}

/// パッケージファイルからリクエストされたデータを返します。
fn respond_package_file(
    package_path: &std::path::Path,
    request_path: &str,
    request: &Request<Vec<u8>>,
    responder: RequestAsyncResponder,
) {
    use felty_pak::v1::Package;

    if !matches!(request.method(), &Method::GET | &Method::HEAD) {
        responder.respond_with(StatusCode::METHOD_NOT_ALLOWED);
        return;
    }

    let path = match normalize_request_path(request_path) {
        Ok(path) if path.is_empty() => "index.html".to_owned(),
        Ok(path) => path,
        Err(status) => {
            responder.respond_with(status);
            return;
        }
    };

    let mut package = match Package::open(package_path) {
        Ok(package) => package,
        Err(error) => {
            log::debug!("Failed to open package {}: {}", package_path.display(), error);
            responder.respond_with(StatusCode::NOT_FOUND);
            return;
        }
    };

    let Some(entry) = package.entry(&path).cloned() else {
        responder.respond_with(StatusCode::NOT_FOUND);
        return;
    };

    let range = request
        .headers()
        .get(http::header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(|value| parse_range(value, entry.size));

    let (status, start, end, body_length) = match range {
        None => (StatusCode::OK, 0, entry.size.saturating_sub(1), entry.size),
        Some(Ok(None)) => (StatusCode::OK, 0, entry.size.saturating_sub(1), entry.size),
        Some(Ok(Some((start, end)))) => (StatusCode::PARTIAL_CONTENT, start, end, end - start + 1),
        Some(Err(())) => {
            let response = http::Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header("Content-Type", guess_mime(&path))
                .header("Content-Range", format!("bytes */{}", entry.size))
                .body(Vec::new())
                .unwrap();
            responder.respond(response);
            return;
        }
    };

    let body = if request.method() == Method::HEAD {
        Vec::new()
    } else if status == StatusCode::PARTIAL_CONTENT {
        match package.read_range(&path, start..end + 1) {
            Ok(Some(body)) => body,
            Ok(None) => {
                responder.respond_with(StatusCode::NOT_FOUND);
                return;
            }
            Err(error) => {
                log::debug!("Failed to read package entry {}: {}", path, error);
                responder.respond_with(StatusCode::INTERNAL_SERVER_ERROR);
                return;
            }
        }
    } else {
        match package.read(&path) {
            Ok(Some(body)) => body,
            Ok(None) => {
                responder.respond_with(StatusCode::NOT_FOUND);
                return;
            }
            Err(error) => {
                log::debug!("Failed to read package entry {}: {}", path, error);
                responder.respond_with(StatusCode::INTERNAL_SERVER_ERROR);
                return;
            }
        }
    };

    let mut builder = http::Response::builder()
        .status(status)
        .header("Content-Type", guess_mime(&path))
        .header("Content-Length", body_length.to_string())
        .header("Accept-Ranges", "bytes");
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header("Content-Range", format!("bytes {}-{}/{}", start, end, entry.size));
    }

    responder.respond(builder.body(body).unwrap());
}

pub async fn respond(request: Request<Vec<u8>>, responder: RequestAsyncResponder) {
    let config = crate::config::get_global();
    log::debug!("Raw URI: {}", request.uri().to_string());
    match request.uri().path() {
        // TODO: ユーザーが指定できるようにする
        "/_/update_webview" => {
            match request.method() {
                &Method::POST => {
                    open_webview_manual(&config.webview_install_url, true);
                    process::exit(1);
                },
                _ => responder.respond_with(StatusCode::METHOD_NOT_ALLOWED),
            }
        },
        "/_/version" => {
            match request.method() {
                &Method::GET => responder.respond_with(config.version.clone()),
                _ => responder.respond_with(StatusCode::METHOD_NOT_ALLOWED),
            }
        },
        "/_/config" => {
            let config_path = PathBuf::from(&config.save_directory).join("carat.cfg");
            match request.method() {
                &Method::GET => responder.respond_with(fs::read(config_path)),
                &Method::POST => responder.respond_with(fs::write(config_path, request.body())),
                &Method::DELETE => responder.respond_with(fs::remove_file(config_path)),
                _ => responder.respond_with(StatusCode::METHOD_NOT_ALLOWED),
            }
        },
        #[cfg(debug_assertions)]
        _ => respond_in_develop(request, responder).await,
        #[cfg(not(debug_assertions))]
        _ => respond_in_release(request, responder).await,
    }
}

#[cfg(not(debug_assertions))]
async fn respond_in_release(request: Request<Vec<u8>>, responder: RequestAsyncResponder) {
    let config = crate::config::get_global();

    let Some((package, path)) = to_package_and_path(&request.uri().to_string()) else {
        responder.respond_with(StatusCode::NOT_FOUND);
        return;
    };

    if package != config.runtime_package && package != config.assets_package {
        responder.respond_with(StatusCode::NOT_FOUND);
        return;
    }

    let package_path = PathBuf::from(&config.assets_directory).join(package);
    respond_package_file(&package_path, &path, &request, responder);
}

#[cfg(debug_assertions)]
async fn respond_in_develop(request: Request<Vec<u8>>, responder: RequestAsyncResponder) {
    use std::{path::PathBuf, str::FromStr};

    use http::{HeaderName, HeaderValue};
    use responder::Response;
    let config = crate::config::get_global();

    let (package, path) = to_package_and_path(&request.uri().to_string()).unwrap_or(("".to_string(), "".to_string()));
    if !path.starts_with("@fs") && !path.starts_with("@vite") {
        log::debug!("Asset requested: {}/{}", package, path);
    }

    if package == config.runtime_package {
        // NOTE: ランタイムパッケージは Vite に転送する
        // TODO: シャルフェルトの仕様を引き継いでいるので直したい
        let mut body = Vec::new();
        if let Ok(response) = http_req::request::get(format!("{}/{}", config.dev_server, path), &mut body) {
            // NOTE: ビルダーを作成し、ステータスをコピーする
            let mut builder = http::Response::builder()
                .status::<u16>(response.status_code().into());

            // NOTE: ヘッダーをコピーする
            let builder_headers = builder.headers_mut().unwrap();
            for (key, value) in response.headers().iter() {
                builder_headers.append(HeaderName::from_str(key).unwrap(), HeaderValue::from_str(value).unwrap());
            }
            let websocket_origin = dev_server_websocket_origin(&config.dev_server);
            let content_security_policy = format!("default-src 'self' data: blob:; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline' blob:; style-src 'self' 'unsafe-inline'; connect-src 'self' blob: ipc: http://ipc.localhost {}", websocket_origin);
            builder_headers.append("Content-Security-Policy", HeaderValue::from_str(&content_security_policy).unwrap());

            // NOTE: ボディをコピーする
            responder.respond(
                builder
                    .body(body)
                    .unwrap()
            );
        } else {
            responder.respond_with(StatusCode::BAD_GATEWAY);
        }
    } else if package == config.assets_package {
        let package_path = PathBuf::from(&config.assets_directory).join(&config.assets_package);

        // NOTE: 開発時はディレクトリでも良いが、リリース時はパッケージファイルしか読まない
        if package_path.is_dir() {
            if request.headers().get("accept").is_some_and(|v| v.to_str().is_ok_and(|v| v == "inode/directory")) {
                match resolve_package_path(&package_path, &path) {
                    Ok(target_path) => responder.respond_with(fs::read_dir(target_path)),
                    Err(status) => responder.respond_with(status),
                }
            } else {
                match resolve_package_file(&package_path, &path) {
                    Ok(target_path) => match fs::read(target_path) {
                        Ok(body) => {
                            responder.respond_with(Response {
                                code: StatusCode::OK,
                                mime: guess_mime(&path).to_owned(),
                                body
                            });
                        },
                        Err(error) => responder.respond_with(error),
                    },
                    Err(status) => responder.respond_with(status),
                }
            }
        } else {
            respond_package_file(&package_path, &path, &request, responder);
        }
    } else {
        responder.respond_with(StatusCode::NOT_IMPLEMENTED);
        todo!("開発環境でカスタムパッケージを呼び出すシステムは実装されていません ({})", path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIRECTORY_ID: AtomicU64 = AtomicU64::new(0);

    fn create_test_directory() -> PathBuf {
        let id = TEST_DIRECTORY_ID.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!("felty-protocol-test-{}-{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(directory.join("assets/nested")).unwrap();
        fs::write(directory.join("index.html"), b"index").unwrap();
        fs::write(directory.join("assets/index.html"), b"assets").unwrap();
        fs::write(directory.join("assets/app.js"), b"console.log(1)").unwrap();
        fs::write(directory.join("assets/nested/data.txt"), b"data").unwrap();
        directory
    }

    #[test]
    fn mime_types_are_guessed_case_insensitively() {
        assert_eq!(guess_mime("index.HTML"), "text/html");
        assert_eq!(guess_mime("movie.mp4"), "video/mp4");
        assert_eq!(guess_mime("audio.opus"), "audio/ogg");
        assert_eq!(guess_mime("manifest.webmanifest"), "application/manifest+json");
        assert_eq!(guess_mime("unknown.bin"), "application/octet-stream");
    }

    #[test]
    fn websocket_origin_follows_dev_server() {
        assert_eq!(dev_server_websocket_origin("http://localhost:5173"), "ws://localhost:5173");
        assert_eq!(dev_server_websocket_origin("https://example.com/"), "wss://example.com");
        assert_eq!(dev_server_websocket_origin("ws://localhost:1421"), "ws://localhost:1421");
    }

    #[test]
    fn ranges_are_parsed() {
        assert_eq!(parse_range("bytes=0-4", 10).unwrap(), Some((0, 4)));
        assert_eq!(parse_range("bytes=5-", 10).unwrap(), Some((5, 9)));
        assert_eq!(parse_range("bytes=-3", 10).unwrap(), Some((7, 9)));
        assert_eq!(parse_range("bytes=8-20", 10).unwrap(), Some((8, 9)));
        assert_eq!(parse_range("items=0-4", 10).unwrap(), None);
        assert!(parse_range("bytes=10-", 10).is_err());
        assert!(parse_range("bytes=4-2", 10).is_err());
        assert!(parse_range("bytes=0-1", 0).is_err());
    }

    #[test]
    fn request_paths_are_normalized() {
        assert_eq!(normalize_request_path("/assets/app.js?t=1").unwrap(), "assets/app.js");
        assert_eq!(normalize_request_path("").unwrap(), "");
        assert!(normalize_request_path("../secret").is_err());
        assert!(normalize_request_path("%2e%2e/secret").is_err());
        assert!(normalize_request_path("%00").is_err());
    }

    #[test]
    fn package_paths_are_resolved_inside_the_package() {
        let directory = create_test_directory();

        assert_eq!(
            resolve_package_file(&directory, "").unwrap(),
            fs::canonicalize(directory.join("index.html")).unwrap()
        );
        assert_eq!(
            resolve_package_file(&directory, "assets/").unwrap(),
            fs::canonicalize(directory.join("assets/index.html")).unwrap()
        );
        assert_eq!(
            resolve_package_file(&directory, "assets/app.js?t=1").unwrap(),
            fs::canonicalize(directory.join("assets/app.js")).unwrap()
        );

        assert_eq!(resolve_package_file(&directory, "../secret").unwrap_err(), StatusCode::FORBIDDEN);
        assert_eq!(resolve_package_file(&directory, "%2e%2e/secret").unwrap_err(), StatusCode::FORBIDDEN);
        assert_eq!(resolve_package_file(&directory, "..%2fsecret").unwrap_err(), StatusCode::FORBIDDEN);
        assert_eq!(resolve_package_file(&directory, "%00").unwrap_err(), StatusCode::BAD_REQUEST);
        assert_eq!(resolve_package_file(&directory, "/etc/passwd").unwrap_err(), StatusCode::NOT_FOUND);

        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_escaping_the_package_are_rejected() {
        use std::os::unix::fs::symlink;

        let directory = create_test_directory();
        let outside = directory.with_extension("outside");
        let _ = fs::remove_dir_all(&outside);
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), b"secret").unwrap();
        symlink(&outside, directory.join("escape")).unwrap();

        assert_eq!(resolve_package_file(&directory, "escape/secret.txt").unwrap_err(), StatusCode::FORBIDDEN);

        let _ = fs::remove_dir_all(directory);
        let _ = fs::remove_dir_all(outside);
    }
}
