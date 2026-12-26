use std::io::Read;

use waki::{Client, Method};

pub struct HttpResp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub fn request(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<String>,
) -> Result<HttpResp, String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("无效地址".to_string());
    }
    let m = match method.to_ascii_uppercase().as_str() {
        "GET" => Method::Get,
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "DELETE" => Method::Delete,
        "HEAD" => Method::Head,
        "PATCH" => Method::Patch,
        other => return Err(format!("不支持的请求方法: {other}")),
    };
    let client = Client::new();
    let mut req = client.request(m, url);
    for (k, v) in headers {
        match waki::header::HeaderName::try_from(k.as_str()) {
            Ok(name) => req = req.header(name, v.as_str()),
            Err(_) => continue,
        }
    }
    if let Some(b) = body {
        req = req.body(b.into_bytes());
    }
    let resp = req.send().map_err(|e| format!("网络不可达: {e}"))?;
    let status = resp.status_code();
    let mut out_headers: Vec<(String, String)> = Vec::new();
    for (name, value) in resp.headers().iter() {
        out_headers.push((
            name.as_str().to_string(),
            value.to_str().unwrap_or("").to_string(),
        ));
    }
    let raw = resp.body().map_err(|e| format!("读取响应失败: {e}"))?;
    let body = decode_body(&out_headers, raw);
    Ok(HttpResp {
        status,
        headers: out_headers,
        body,
    })
}

fn decode_body(headers: &[(String, String)], raw: Vec<u8>) -> Vec<u8> {
    let enc = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
        .map(|(_, v)| v.to_ascii_lowercase())
        .unwrap_or_default();
    if enc.contains("gzip") {
        let mut out = Vec::new();
        if flate2::read::GzDecoder::new(raw.as_slice())
            .read_to_end(&mut out)
            .is_ok()
        {
            return out;
        }
    } else if enc.contains("deflate") {
        let mut out = Vec::new();
        if flate2::read::ZlibDecoder::new(raw.as_slice())
            .read_to_end(&mut out)
            .is_ok()
        {
            return out;
        }
        let mut out2 = Vec::new();
        if flate2::read::DeflateDecoder::new(raw.as_slice())
            .read_to_end(&mut out2)
            .is_ok()
        {
            return out2;
        }
    }
    raw
}

pub fn body_text(resp: &HttpResp) -> String {
    String::from_utf8_lossy(&resp.body).to_string()
}

pub fn header_value<'a>(headers: &'a [(String, String)], key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}
