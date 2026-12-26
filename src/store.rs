use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const CONFIG_PATH: &str = "./carctl-bridge.config.json";
pub const DEFAULT_PKG: &str = "com.dream.carctl";

fn default_pkg() -> String {
    DEFAULT_PKG.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_pkg")]
    pub package: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub access: String,
    #[serde(default)]
    pub refresh: String,
    /// access token 过期时间（unix 秒）
    #[serde(default)]
    pub expiry: u64,
    #[serde(default)]
    pub car_id: String,
    #[serde(default)]
    pub car_name: String,
    #[serde(default)]
    pub pin: String,
    #[serde(default)]
    pub updated_at: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            package: DEFAULT_PKG.to_string(),
            phone: String::new(),
            access: String::new(),
            refresh: String::new(),
            expiry: 0,
            car_id: String::new(),
            car_name: String::new(),
            pin: String::new(),
            updated_at: 0,
        }
    }
}

pub struct Runtime {
    pub cfg: Config,
    pub notice: String,
    pub root: Option<String>,
    pub devices: Vec<(String, String)>,
    pub pending_code: String,
    pub pending_pin: String,
    pub pending_pkg: String,
}

impl Runtime {
    fn new(cfg: Config) -> Self {
        let pkg = cfg.package.clone();
        Self {
            cfg,
            notice: String::new(),
            root: None,
            devices: Vec::new(),
            pending_code: String::new(),
            pending_pin: String::new(),
            pending_pkg: pkg,
        }
    }
}

static STATE: OnceLock<Mutex<Runtime>> = OnceLock::new();

pub fn init() {
    let _ = state();
}

fn state() -> MutexGuard<'static, Runtime> {
    let m = STATE.get_or_init(|| Mutex::new(Runtime::new(load_config())));
    match m.lock() {
        Ok(g) => g,
        Err(poison) => poison.into_inner(),
    }
}

pub fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut g = state();
    f(&mut g)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn load_config() -> Config {
    let path = Path::new(CONFIG_PATH);
    if !path.exists() {
        return Config::default();
    }
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Config>(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    }
}

pub fn save_config(cfg: &Config) {
    let text = match serde_json::to_string_pretty(cfg) {
        Ok(t) => t,
        Err(_) => return,
    };
    let tmp = format!("{CONFIG_PATH}.tmp");
    if fs::write(&tmp, &text).is_ok() && fs::rename(&tmp, CONFIG_PATH).is_ok() {
        return;
    }
    let _ = fs::write(CONFIG_PATH, &text);
}

pub fn set_notice(text: impl Into<String>) {
    with(|s| s.notice = text.into());
}

pub fn snapshot_cfg() -> Config {
    with(|s| s.cfg.clone())
}

pub fn update_cfg<R>(f: impl FnOnce(&mut Config) -> R) -> R {
    let (r, cfg) = with(|s| {
        let r = f(&mut s.cfg);
        (r, s.cfg.clone())
    });
    save_config(&cfg);
    r
}

pub fn ready_to_push() -> bool {
    with(|s| !s.cfg.refresh.is_empty() && !s.cfg.car_id.is_empty())
}
