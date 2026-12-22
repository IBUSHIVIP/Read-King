//! 规则引擎的 HTTP 层：统一客户端（带 CookieJar）、请求构造、编码探测与解码。

use encoding_rs::{Encoding, UTF_8};
use reqwest::blocking::Client;
use reqwest::header::{HeaderName, HeaderValue};
use reqwest::Method;
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

pub const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

pub fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(12))
            .cookie_store(true)
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .expect("build http client")
    })
}

#[derive(Debug, Clone)]
pub struct RequestOptions {
    pub url: String,
    pub method: Method,
    pub body: Option<String>,
    pub headers: Vec<(String, String)>,
    pub charset: Option<String>,
    /// 单次请求的总超时（秒）；None 使用客户端默认的 20 秒。
    pub timeout_secs: Option<u64>,
}

impl RequestOptions {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            method: Method::GET,
            body: None,
            headers: Vec::new(),
            charset: None,
            timeout_secs: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Fetched {
    pub url: Url,
    pub body: String,
}

/// 发送请求并按正确的字符编码解码响应。
pub fn fetch(opts: &RequestOptions) -> Result<Fetched, String> {
    let url = Url::parse(opts.url.trim()).map_err(|e| format!("地址无效：{}（{e}）", opts.url))?;
    let mut rb = client().request(opts.method.clone(), url.clone());
    if let Some(secs) = opts.timeout_secs {
        rb = rb.timeout(Duration::from_secs(secs));
    }
    let mut has_ua = false;
    let mut has_ct = false;
    let mut has_accept = false;
    for (k, v) in &opts.headers {
        let Ok(name) = HeaderName::from_bytes(k.trim().as_bytes()) else {
            continue;
        };
        let Ok(value) = HeaderValue::from_str(v.trim()) else {
            continue;
        };
        let lower = k.trim().to_ascii_lowercase();
        if lower == "user-agent" {
            has_ua = true;
        } else if lower == "content-type" {
            has_ct = true;
        } else if lower == "accept" {
            has_accept = true;
        }
        rb = rb.header(name, value);
    }
    if !has_ua {
        rb = rb.header("User-Agent", DEFAULT_UA);
    }
    if !has_accept {
        rb = rb.header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        );
    }
    rb = rb.header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.7");
    if let Some(body) = &opts.body {
        if !has_ct {
            rb = rb.header("Content-Type", "application/x-www-form-urlencoded");
        }
        rb = rb.body(body.clone());
    }
    let resp = rb.send().map_err(|e| {
        if e.is_timeout() {
            "请求超时".to_string()
        } else if e.is_connect() {
            format!("无法连接网站（{e}）")
        } else {
            format!("请求失败：{e}")
        }
    })?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("网站返回 HTTP {}", status.as_u16()));
    }
    let final_url = resp.url().clone();
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let bytes = resp.bytes().map_err(|e| format!("读取响应失败：{e}"))?;
    let enc = detect_encoding(&bytes, content_type.as_deref(), opts.charset.as_deref());
    let body = decode_bytes(&bytes, enc);
    Ok(Fetched {
        url: final_url,
        body,
    })
}

/// 用指定 charset 标签把字符串编码成字节（URL 参数编码用）。
pub fn encode_text(text: &str, charset: Option<&str>) -> Vec<u8> {
    let enc = charset
        .and_then(|c| Encoding::for_label(c.trim().as_bytes()))
        .unwrap_or(UTF_8);
    let (cow, _, _) = enc.encode(text);
    cow.into_owned()
}

/// 百分号编码（用于 URL 参数 / 表单 body），按目标网站字符集编码。
pub fn percent_encode(text: &str, charset: Option<&str>) -> String {
    let bytes = encode_text(text, charset);
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn decode_bytes(bytes: &[u8], enc: &'static Encoding) -> String {
    let (cow, _, _) = enc.decode(bytes);
    cow.into_owned()
}

fn detect_encoding(
    bytes: &[u8],
    content_type: Option<&str>,
    explicit: Option<&str>,
) -> &'static Encoding {
    if let Some(label) = explicit {
        if let Some(e) = Encoding::for_label(label.trim().as_bytes()) {
            return e;
        }
    }
    if let Some(ct) = content_type {
        if let Some(e) = encoding_from_charset_param(ct) {
            return e;
        }
    }
    if let Some(label) = sniff_meta_charset(bytes) {
        if let Some(e) = Encoding::for_label(label.as_bytes()) {
            return e;
        }
    }
    if std::str::from_utf8(bytes).is_ok() {
        return UTF_8;
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    detector.guess(None, chardetng::Utf8Detection::Allow)
}

fn encoding_from_charset_param(ct: &str) -> Option<&'static Encoding> {
    let lower = ct.to_ascii_lowercase();
    let pos = lower.find("charset=")?;
    let rest = &ct[pos + 8..];
    let label = rest
        .trim_start()
        .trim_start_matches(['"', '\''])
        .split(['"', '\'', ';', ' ', ','])
        .next()
        .unwrap_or("")
        .trim();
    if label.is_empty() {
        return None;
    }
    Encoding::for_label(label.as_bytes())
}

fn sniff_meta_charset(bytes: &[u8]) -> Option<String> {
    let head_len = bytes.len().min(4096);
    let head = String::from_utf8_lossy(&bytes[..head_len]).to_ascii_lowercase();
    let pos = head.find("charset=")?;
    let rest = &head[pos + 8..];
    let label: String = rest
        .trim_start()
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if label.is_empty() {
        None
    } else {
        Some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encode_utf8_and_gbk() {
        assert_eq!(percent_encode("a b", None), "a%20b");
        assert_eq!(percent_encode("斗罗", None), "%E6%96%97%E7%BD%97");
        assert_eq!(percent_encode("斗罗", Some("gbk")), "%B6%B7%C2%DE");
    }

    #[test]
    fn detect_gbk_from_content_type_and_meta() {
        let enc = detect_encoding(b"", Some("text/html; charset=gb2312"), None);
        assert_eq!(enc, encoding_rs::GBK);
        let enc = detect_encoding(
            br#"<html><head><meta charset="gbk"></head></html>"#,
            None,
            Some("GBK"),
        );
        assert_eq!(enc, encoding_rs::GBK);
    }
}