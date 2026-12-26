use std::future::IntoFuture;

use base64::Engine;
use serde_json::{Map, Value};

use crate::astrobox::psys_host::{device, interconnect, register};
use crate::{net, store};

const CHUNK_CHARS: usize = 12000;
const RAW_CHUNK_THRESHOLD: usize = 16 * 1024;

pub struct ParsedMessage {
    pub addr: String,
    pub pkg_name: String,
    pub data: String,
}

pub fn parse_message(payload: &str) -> ParsedMessage {
    let envelope: Option<Value> = serde_json::from_str(payload).ok();
    let data = envelope
        .as_ref()
        .and_then(|v| v.get("payloadText").and_then(|p| p.as_str()).map(str::to_string))
        .unwrap_or_else(|| payload.to_string());
    let pkg_name = envelope
        .as_ref()
        .and_then(|v| v.get("pkgName").and_then(|p| p.as_str()))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| store::with(|s| s.cfg.package.clone()));
    let addr = envelope
        .as_ref()
        .and_then(|v| v.get("addr").and_then(|p| p.as_str()))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_default();
    ParsedMessage {
        addr,
        pkg_name,
        data,
    }
}

fn send_json(addr: &str, pkg: &str, type_name: &str, status: &str, data: Value) -> bool {
    let mut obj = Map::new();
    obj.insert("type".to_string(), Value::String(type_name.to_string()));
    if !status.is_empty() {
        obj.insert("status".to_string(), Value::String(status.to_string()));
    }
    obj.insert("data".to_string(), data);
    let text = Value::Object(obj).to_string();
    let result = wit_bindgen::block_on(
        interconnect::send_qaic_message(addr, pkg, &text).into_future(),
    );
    result.is_ok()
}

pub fn refresh_connected_devices() -> usize {
    let devices = wit_bindgen::block_on(device::get_connected_device_list().into_future());
    let list: Vec<(String, String)> = devices
        .into_iter()
        .map(|d| (d.addr, d.name))
        .collect();
    let n = list.len();
    store::with(|s| s.devices = list);
    n
}

pub fn register_for_all_devices(pkg: &str) -> usize {
    let devices = store::with(|s| s.devices.clone());
    let mut ok = 0usize;
    if devices.is_empty() {
        if wit_bindgen::block_on(register::register_interconnect_recv("", pkg).into_future()).is_ok() {
            ok = 1;
        }
        return ok;
    }
    for (addr, _) in devices {
        if wit_bindgen::block_on(register::register_interconnect_recv(&addr, pkg).into_future())
            .is_ok()
        {
            ok += 1;
        }
    }
    ok
}

pub fn remote_addr() -> String {
    match store::with(|s| s.devices.first().map(|(a, _)| a.clone())) {
        Some(a) => a,
        None => String::new(),
    }
}

/// 把 refresh / carId / PIN 推给手环（消息 type=CFG，手环 bridge.cjs 已内置处理）
pub fn push_cfg_to(addr: &str, pkg: &str) -> bool {
    let cfg = store::snapshot_cfg();
    if cfg.refresh.is_empty() || cfg.car_id.is_empty() {
        return false;
    }
    let mut data = Map::new();
    data.insert("refresh".to_string(), Value::String(cfg.refresh));
    data.insert("carId".to_string(), Value::String(cfg.car_id));
    data.insert("carName".to_string(), Value::String(cfg.car_name));
    data.insert("pin".to_string(), Value::String(cfg.pin));
    data.insert("phone".to_string(), Value::String(cfg.phone));
    send_json(addr, pkg, "CFG", "OK", Value::Object(data))
}

pub fn push_cfg_all() -> (usize, usize) {
    let cfg = store::snapshot_cfg();
    if cfg.refresh.is_empty() || cfg.car_id.is_empty() {
        return (0, 0);
    }
    let pkg = cfg.package.clone();
    let devices = store::with(|s| s.devices.clone());
    if devices.is_empty() {
        let addr = remote_addr();
        if push_cfg_to(&addr, &pkg) {
            return (1, 1);
        }
        return (0, 0);
    }
    let mut ok = 0;
    for (addr, _) in &devices {
        if push_cfg_to(addr, &pkg) {
            ok += 1;
        }
    }
    (ok, devices.len())
}

pub async fn dispatch(parsed: &ParsedMessage) {
    let value: Value = match serde_json::from_str(&parsed.data) {
        Ok(v) => v,
        Err(_) => return,
    };
    let map = match value.as_object() {
        Some(m) => m,
        None => return,
    };
    let type_name = map
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let addr = parsed.addr.clone();
    let pkg = parsed.pkg_name.clone();
    match type_name.as_str() {
        "SF_HANDSHAKE" => {
            send_json(&addr, &pkg, "SF_HANDSHAKE_ACK", "OK", Value::Object(Map::new()));
            let _ = push_cfg_to(&addr, &pkg);
        }
        "SF_HANDSHAKE_ACK" => {
            let _ = push_cfg_to(&addr, &pkg);
        }
        "SF_PING" => {
            let data = map.get("data").cloned().unwrap_or(Value::Object(Map::new()));
            send_json(&addr, &pkg, "SF_PONG", "OK", data);
        }
        "SF_CLOSE_BRIDGE" => {
            send_json(&addr, &pkg, "SF_CLOSE_BRIDGE_ACK", "OK", Value::Object(Map::new()));
        }
        "SF_REQUEST" => {
            handle_fetch(&addr, &pkg, map.get("data").cloned().unwrap_or(Value::Null)).await;
        }
        _ => {}
    }
}

async fn handle_fetch(addr: &str, pkg: &str, data: Value) {
    let id = data.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let url = data.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let method = data
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("GET")
        .to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(h) = data.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in h {
            let val = match v {
                Value::String(s) => s.clone(),
                Value::Null => continue,
                other => other.to_string(),
            };
            headers.push((k.clone(), val));
        }
    }
    let body = match data.get("body") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
    };

    match net::request(&method, &url, &headers, body) {
        Ok(resp) => {
            let text = net::body_text(&resp);
            let mut hmap = Map::new();
            for (k, v) in &resp.headers {
                hmap.insert(k.clone(), Value::String(v.clone()));
            }
            if text.len() <= RAW_CHUNK_THRESHOLD {
                let mut d = Map::new();
                d.insert("id".to_string(), Value::String(id));
                d.insert("statusCode".to_string(), Value::Number(resp.status.into()));
                d.insert("headers".to_string(), Value::Object(hmap));
                d.insert("body".to_string(), Value::String(text));
                d.insert("chunk".to_string(), Value::Number(0.into()));
                d.insert("totalChunks".to_string(), Value::Number(0.into()));
                send_json(addr, pkg, "SF_RESPONSE", "OK", Value::Object(d));
            } else {
                let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
                let chunks: Vec<&str> = b64
                    .as_bytes()
                    .chunks(CHUNK_CHARS)
                    .map(|c| std::str::from_utf8(c).unwrap_or(""))
                    .collect();
                let total = chunks.len();
                for (i, chunk) in chunks.iter().enumerate() {
                    let mut d = Map::new();
                    d.insert("id".to_string(), Value::String(id.clone()));
                    d.insert("body".to_string(), Value::String((*chunk).to_string()));
                    d.insert("chunk".to_string(), Value::Number((i + 1).into()));
                    d.insert("totalChunks".to_string(), Value::Number(total.into()));
                    if i == 0 {
                        d.insert("statusCode".to_string(), Value::Number(resp.status.into()));
                        d.insert("headers".to_string(), Value::Object(hmap.clone()));
                    }
                    send_json(addr, pkg, "SF_RESPONSE", "OK", Value::Object(d));
                }
            }
        }
        Err(err) => {
            let mut d = Map::new();
            d.insert("id".to_string(), Value::String(id));
            d.insert("statusCode".to_string(), Value::Number(0.into()));
            send_json(addr, pkg, "SF_RESPONSE", &err, Value::Object(d));
        }
    }
}
