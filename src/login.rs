use serde_json::Value;

use crate::net;

pub const BASE: &str = "https://m.iov.changan.com.cn";
pub const UA: &str =
    "TestApp/3.2.0 (com.changan.uni; build:268; iOS 27.0.1) Alamofire/5.11.0";
pub const CLIENT_ID: &str = "bce34639784c4b159e7ebeda9a5d13bb";
const CT_FORM: &str = "application/x-www-form-urlencoded; charset=UTF-8";

pub struct Tokens {
    pub access: String,
    pub refresh: String,
}

pub struct Car {
    pub car_id: String,
    pub car_name: String,
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn parse_json(resp: &net::HttpResp) -> Result<Value, String> {
    let text = net::body_text(resp);
    serde_json::from_str(&text).map_err(|_| {
        if resp.status >= 400 {
            format!("服务器返回 HTTP {}", resp.status)
        } else {
            "返回的不是 JSON".to_string()
        }
    })
}

fn pick<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let obj = v.as_object()?;
    for k in keys {
        if let Some(val) = obj.get(*k) {
            if !val.is_null() {
                return Some(val);
            }
        }
    }
    None
}

fn deep_find<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    if let Some(found) = pick(v, keys) {
        return Some(found);
    }
    match v {
        Value::Object(map) => {
            for (_, val) in map {
                if let Some(f) = deep_find(val, keys) {
                    return Some(f);
                }
            }
            None
        }
        Value::Array(arr) => {
            for val in arr {
                if let Some(f) = deep_find(val, keys) {
                    return Some(f);
                }
            }
            None
        }
        _ => None,
    }
}

fn as_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn form_pairs(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn form_headers() -> Vec<(String, String)> {
    vec![
        ("User-Agent".to_string(), UA.to_string()),
        ("Content-Type".to_string(), CT_FORM.to_string()),
    ]
}

fn msg_of(d: &Value) -> String {
    let m = as_text(pick(d, &["msg", "message", "error", "errMsg"]));
    if !m.is_empty() {
        return m;
    }
    if let Some(fail) = deep_find(d, &["msg", "message"]) {
        let f = as_text(Some(fail));
        if !f.is_empty() {
            return f;
        }
    }
    String::new()
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

pub fn send_code(phone: &str) -> Result<(), String> {
    let p = digits(phone);
    if p.len() != 11 {
        return Err("手机号要 11 位".to_string());
    }
    let body = form_pairs(&[("mobile", &p), ("phone", &p)]);
    let resp = net::request(
        "POST",
        &format!("{BASE}/app2/api/user/login/code"),
        &form_headers(),
        Some(body),
    )?;
    let d = parse_json(&resp)?;
    let ok = if let Some(s) = d.get("success") {
        *s == Value::Bool(true) || as_text(Some(s)) == "true" || as_text(Some(s)) == "1"
    } else if let Some(c) = d.get("code") {
        matches!(as_text(Some(c)).as_str(), "0" | "200")
    } else {
        (200..300).contains(&resp.status)
    };
    if !ok {
        let m = msg_of(&d);
        return Err(if m.is_empty() {
            format!("发送失败 (HTTP {})", resp.status)
        } else {
            m
        });
    }
    Ok(())
}

pub fn login(phone: &str, code: &str) -> Result<Tokens, String> {
    let p = digits(phone);
    let v = digits(code);
    if p.len() != 11 {
        return Err("手机号要 11 位".to_string());
    }
    if v.len() < 4 {
        return Err("短信验证码没填".to_string());
    }
    let body = form_pairs(&[("mobile", &p), ("vercode", &v), ("clientId", CLIENT_ID)]);
    let resp = net::request(
        "POST",
        &format!("{BASE}/app2/api/oauth2login/token/stageOne"),
        &form_headers(),
        Some(body),
    )?;
    let d0 = parse_json(&resp)?;
    let inner = match d0.get("data") {
        Some(v @ Value::Object(_)) => v,
        _ => &d0,
    };
    let access = pick(inner, &["access_token", "accessToken"])
        .or_else(|| deep_find(&d0, &["access_token", "accessToken"]))
        .map(|v| as_text(Some(v)))
        .unwrap_or_default();
    if access.is_empty() {
        let m = {
            let a = msg_of(&d0);
            if a.is_empty() {
                format!("登录失败 (HTTP {})", resp.status)
            } else {
                a
            }
        };
        if m.contains("图形") {
            return Err("需要图形验证码，暂时登不了".to_string());
        }
        if m.contains("二次") || m.to_ascii_lowercase().contains("stage") {
            return Err("服务端要求二次校验，暂未接入".to_string());
        }
        return Err(format!("登录失败: {m}"));
    }
    let refresh = pick(inner, &["refresh_token", "refreshToken"])
        .or_else(|| deep_find(&d0, &["refresh_token", "refreshToken"]))
        .map(|v| as_text(Some(v)))
        .unwrap_or_default();
    Ok(Tokens { access, refresh })
}

pub fn fetch_cars(access: &str) -> Result<Vec<Car>, String> {
    if access.is_empty() {
        return Err("缺少 access token".to_string());
    }
    let url = format!("{BASE}/app2/api/user/cars?type=2&token={}", enc(access));
    let headers = vec![("User-Agent".to_string(), UA.to_string())];
    let resp = net::request("GET", &url, &headers, None)?;
    let d0 = parse_json(&resp)?;
    let mut arr: Option<&Vec<Value>> = d0.get("data").and_then(|v| v.as_array());
    if arr.is_none() {
        arr = deep_find(&d0, &["cars"]).and_then(|v| v.as_array());
    }
    let mut out = Vec::new();
    if let Some(items) = arr {
        for it in items {
            let cid = pick(it, &["carId", "car_id"])
                .map(|v| as_text(Some(v)))
                .unwrap_or_default();
            if cid.is_empty() {
                continue;
            }
            let name = pick(it, &["carName", "confName"])
                .map(|v| as_text(Some(v)))
                .unwrap_or_default();
            out.push(Car {
                car_id: cid,
                car_name: name,
            });
        }
    }
    if out.is_empty() {
        let m = msg_of(&d0);
        return Err(if m.is_empty() {
            "没有绑定车辆".to_string()
        } else {
            m
        });
    }
    Ok(out)
}
