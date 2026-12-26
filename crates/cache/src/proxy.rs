use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use parking_lot::RwLock;
use reqwest::Client;
use tikfast_core::models::ProviderError;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

use crate::lru::DiskLruCache;

const MAX_HEADER_BYTES: usize = 64 * 1024;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug)]
struct HttpRequestHead {
    method: String,
    target: String,
    range_header: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRange {
    FromTo { start: u64, end: Option<u64> },
    Suffix(u64),
}

/// Lightweight local HTTP Range streaming proxy bound to `127.0.0.1:0`.
pub struct StreamingProxy {
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl StreamingProxy {
    pub async fn start(
        cache: Arc<DiskLruCache>,
        client: Arc<RwLock<Client>>,
    ) -> Result<Self, ProviderError> {
        let listener =
            TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|err| ProviderError::Internal {
                    message: format!("failed to bind local streaming proxy: {err}"),
                })?;
        let addr = listener
            .local_addr()
            .map_err(|err| ProviderError::Internal {
                message: format!("failed to read proxy local addr: {err}"),
            })?;

        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let cache = Arc::clone(&cache);
                        let client = Arc::clone(&client);
                        tokio::spawn(async move {
                            if let Err(err) = handle_connection(stream, cache, client).await {
                                log::debug!("proxy connection closed: {err}");
                            }
                        });
                    }
                    Err(err) => log::warn!("proxy accept error: {err}"),
                }
            }
        });

        Ok(Self { addr, task })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub fn stream_url(&self, item_id: &str, original_url: &str) -> String {
        let mut url = Url::parse(&format!("{}/stream/", self.base_url()))
            .expect("base_url is always valid loopback HTTP URL");
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop_if_empty();
            segments.push(item_id);
        }
        url.query_pairs_mut().append_pair("url", original_url);
        url.to_string()
    }
}

impl Drop for StreamingProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    cache: Arc<DiskLruCache>,
    client: Arc<RwLock<Client>>,
) -> std::io::Result<()> {
    let Some(req) = read_request_head(&mut stream).await? else {
        return Ok(());
    };

    let is_head = req.method.eq_ignore_ascii_case("HEAD");
    if !is_head && !req.method.eq_ignore_ascii_case("GET") {
        return write_simple_response(&mut stream, 405, "Method Not Allowed", "Method Not Allowed")
            .await;
    }

    let parsed = match Url::parse(&format!("http://127.0.0.1{}", req.target)) {
        Ok(u) => u,
        Err(_) => {
            return write_simple_response(&mut stream, 400, "Bad Request", "Invalid URI").await;
        }
    };

    let Some(raw_item_id) = parsed.path().strip_prefix("/stream/") else {
        return write_simple_response(&mut stream, 404, "Not Found", "Not Found").await;
    };
    if raw_item_id.is_empty() {
        return write_simple_response(&mut stream, 400, "Bad Request", "Missing item_id").await;
    }
    let item_id = percent_decode(raw_item_id);

    let upstream_url = parsed
        .query_pairs()
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty());

    let Some(upstream_url) = upstream_url else {
        return write_simple_response(&mut stream, 400, "Bad Request", "Missing url").await;
    };

    if let Some(cached_path) = cache.get_file(&item_id) {
        return serve_cached_file(
            &mut stream,
            &cached_path,
            req.range_header.as_deref(),
            is_head,
        )
        .await;
    }

    let http_client = client.read().clone();
    let resp = match http_client.get(&upstream_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return write_simple_response(
                &mut stream,
                502,
                "Bad Gateway",
                &format!("upstream HTTP {}", r.status()),
            )
            .await;
        }
        Err(e) => {
            return write_simple_response(
                &mut stream,
                502,
                "Bad Gateway",
                &format!("upstream error: {e}"),
            )
            .await;
        }
    };

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            return write_simple_response(
                &mut stream,
                502,
                "Bad Gateway",
                &format!("failed to read upstream bytes: {e}"),
            )
            .await;
        }
    };

    if let Ok(cached_path) = cache.put_bytes(&item_id, &bytes) {
        return serve_cached_file(
            &mut stream,
            &cached_path,
            req.range_header.as_deref(),
            is_head,
        )
        .await;
    }

    serve_memory_bytes(&mut stream, &bytes, req.range_header.as_deref(), is_head).await
}

async fn read_request_head(stream: &mut TcpStream) -> std::io::Result<Option<HttpRequestHead>> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];

    let header_end = loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > MAX_HEADER_BYTES {
            write_simple_response(stream, 431, "Request Header Fields Too Large", "Too large")
                .await?;
            return Ok(None);
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.split("\r\n");
    let Some(request_line) = lines.next() else {
        return Ok(None);
    };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(_version)) = (parts.next(), parts.next(), parts.next())
    else {
        write_simple_response(stream, 400, "Bad Request", "Malformed request line").await?;
        return Ok(None);
    };

    let mut range_header = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(value.trim().to_string());
            }
        }
    }

    Ok(Some(HttpRequestHead {
        method: method.to_string(),
        target: target.to_string(),
        range_header,
    }))
}

fn parse_range_header(header: &str) -> Option<ByteRange> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let first_range = spec.split(',').next()?.trim();
    let (start_str, end_str) = first_range.split_once('-')?;
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if start_str.is_empty() {
        let suffix: u64 = end_str.parse().ok()?;
        return (suffix > 0).then_some(ByteRange::Suffix(suffix));
    }

    let start: u64 = start_str.parse().ok()?;
    if end_str.is_empty() {
        Some(ByteRange::FromTo { start, end: None })
    } else {
        let end: u64 = end_str.parse().ok()?;
        (end >= start).then_some(ByteRange::FromTo {
            start,
            end: Some(end),
        })
    }
}

fn resolve_byte_range(range: ByteRange, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    match range {
        ByteRange::FromTo { start, end } => {
            if start >= total_len {
                return None;
            }
            let resolved_end = end.unwrap_or(total_len - 1).min(total_len - 1);
            (resolved_end >= start).then_some((start, resolved_end))
        }
        ByteRange::Suffix(suffix) => {
            if suffix >= total_len {
                Some((0, total_len - 1))
            } else {
                Some((total_len - suffix, total_len - 1))
            }
        }
    }
}

async fn serve_cached_file(
    stream: &mut TcpStream,
    path: &Path,
    range_header: Option<&str>,
    is_head: bool,
) -> std::io::Result<()> {
    let mut file = tokio::fs::File::open(path).await?;
    let total_len = file.metadata().await?.len();

    let (status_line, start, length, content_range) = match range_header {
        Some(raw) => match parse_range_header(raw).and_then(|r| resolve_byte_range(r, total_len)) {
            Some((s, e)) => (
                "HTTP/1.1 206 Partial Content",
                s,
                e - s + 1,
                Some(format!("bytes {s}-{e}/{total_len}")),
            ),
            None => {
                let headers = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\n\
                     Content-Range: bytes */{total_len}\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                );
                stream.write_all(headers.as_bytes()).await?;
                return stream.flush().await;
            }
        },
        None => ("HTTP/1.1 200 OK", 0, total_len, None),
    };

    let mut headers = format!(
        "{status_line}\r\n\
         Content-Type: video/mp4\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {length}\r\n"
    );
    if let Some(cr) = content_range {
        headers.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    headers.push_str("Connection: close\r\n\r\n");
    stream.write_all(headers.as_bytes()).await?;

    if !is_head && length > 0 {
        file.seek(SeekFrom::Start(start)).await?;
        let mut remaining = length;
        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        while remaining > 0 {
            let to_read = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
            let n = file.read(&mut buf[..to_read]).await?;
            if n == 0 {
                break;
            }
            stream.write_all(&buf[..n]).await?;
            remaining -= n as u64;
        }
    }

    stream.flush().await
}

async fn serve_memory_bytes(
    stream: &mut TcpStream,
    data: &[u8],
    range_header: Option<&str>,
    is_head: bool,
) -> std::io::Result<()> {
    let total_len = data.len() as u64;
    let (status_line, start, end, content_range) = match range_header {
        Some(raw) => match parse_range_header(raw).and_then(|r| resolve_byte_range(r, total_len)) {
            Some((s, e)) => (
                "HTTP/1.1 206 Partial Content",
                s,
                e,
                Some(format!("bytes {s}-{e}/{total_len}")),
            ),
            None => {
                let headers = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\n\
                     Content-Range: bytes */{total_len}\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                );
                stream.write_all(headers.as_bytes()).await?;
                return stream.flush().await;
            }
        },
        None => ("HTTP/1.1 200 OK", 0, total_len.saturating_sub(1), None),
    };

    let slice = if total_len == 0 {
        &[][..]
    } else {
        &data[start as usize..=end as usize]
    };

    let mut headers = format!(
        "{status_line}\r\n\
         Content-Type: video/mp4\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {}\r\n",
        slice.len()
    );
    if let Some(cr) = content_range {
        headers.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    headers.push_str("Connection: close\r\n\r\n");
    stream.write_all(headers.as_bytes()).await?;
    if !is_head && !slice.is_empty() {
        stream.write_all(slice).await?;
    }
    stream.flush().await
}

async fn write_simple_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
