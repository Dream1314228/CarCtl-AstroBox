use serde::Deserialize;

use crate::astrobox::psys_host::ui_v3 as ui;
use crate::{bridge, login, store};

const EVENT_PHONE: &str = "input:phone";
const EVENT_SEND_CODE: &str = "action:send-code";
const EVENT_CODE: &str = "input:code";
const EVENT_LOGIN: &str = "action:login";
const EVENT_PIN: &str = "input:pin";
const EVENT_SAVE_PIN: &str = "action:save-pin";
const EVENT_PUSH: &str = "action:push";
const EVENT_REFRESH_DEVICES: &str = "action:refresh-devices";
const EVENT_PKG: &str = "input:pkg";
const EVENT_SAVE_PKG: &str = "action:save-pkg";

const C_TEXT: &str = "#f4f4f5";
const C_TEXT2: &str = "#a1a1aa";
const C_DIV: &str = "#27272a";
const C_ACCENT: &str = "#60a5fa";
const C_OK: &str = "#4ade80";
const C_ERR: &str = "#f87171";
const C_BTN: &str = "#2563eb";
const C_GHOST: &str = "#27272a";

#[derive(Default, Deserialize)]
struct UiPayload {
    #[serde(default)]
    value: Option<String>,
}

pub fn render_main_ui(element_id: &str) {
    store::with(|s| s.root = Some(element_id.to_string()));
    rerender();
}

pub fn rerender() {
    let root = store::with(|s| s.root.clone());
    if let Some(root) = root {
        ui::render(&root, build_root());
    }
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn mask_phone(p: &str) -> String {
    if p.len() == 11 {
        format!("{}****{}", &p[..3], &p[7..])
    } else {
        p.to_string()
    }
}

pub fn ui_event_processor(event_id: &str, payload_raw: &str) {
    let payload: UiPayload = serde_json::from_str(payload_raw).unwrap_or_default();
    let value = payload.value.unwrap_or_default();
    match event_id {
        EVENT_PHONE => {
            store::update_cfg(|c| c.phone = value.trim().to_string());
            rerender();
        }
        EVENT_CODE => {
            store::with(|s| s.pending_code = digits(&value));
            rerender();
        }
        EVENT_PIN => {
            store::with(|s| s.pending_pin = digits(&value));
            rerender();
        }
        EVENT_PKG => {
            store::with(|s| s.pending_pkg = value.trim().to_string());
            rerender();
        }
        EVENT_SEND_CODE => {
            let phone = store::snapshot_cfg().phone;
            match login::send_code(&phone) {
                Ok(()) => store::set_notice("验证码已发送，留意手机短信"),
                Err(e) => store::set_notice(format!("发送失败：{e}")),
            }
            rerender();
        }
        EVENT_LOGIN => {
            let (phone, code) = store::with(|s| (s.cfg.phone.clone(), s.pending_code.clone()));
            match login::login(&phone, &code) {
                Ok(t) => match login::fetch_cars(&t.access) {
                    Ok(cars) => {
                        let first = &cars[0];
                        let now = store::now_secs();
                        store::update_cfg(|c| {
                            c.access = t.access.clone();
                            c.refresh = t.refresh.clone();
                            c.expiry = now + 3000;
                            c.car_id = first.car_id.clone();
                            c.car_name = first.car_name.clone();
                            c.updated_at = now;
                        });
                        store::with(|s| s.pending_code.clear());
                        bridge::refresh_connected_devices();
                        bridge::register_for_all_devices(&store::snapshot_cfg().package);
                        let (ok, total) = bridge::push_cfg_all();
                        store::set_notice(if ok > 0 {
                            format!("登录成功 · {}（{ok}/{total} 台设备已收到凭据）", first.car_name)
                        } else {
                            format!("登录成功 · {}", first.car_name)
                        });
                    }
                    Err(e) => store::set_notice(format!("登录成功但取车失败：{e}")),
                },
                Err(e) => store::set_notice(e),
            }
            rerender();
        }
        EVENT_SAVE_PIN => {
            let pin = store::with(|s| digits(&s.pending_pin));
            if pin.len() < 4 || pin.len() > 8 {
                store::set_notice("PIN 要 4-8 位数字");
                rerender();
                return;
            }
            store::update_cfg(|c| c.pin = pin.clone());
            let (ok, total) = bridge::push_cfg_all();
            store::set_notice(if ok > 0 {
                format!("PIN 已保存并推送（{ok}/{total}）")
            } else {
                "PIN 已保存".to_string()
            });
            rerender();
        }
        EVENT_PUSH => {
            if !store::ready_to_push() {
                store::set_notice("还没登录成功，先完成短信登录");
            } else {
                bridge::refresh_connected_devices();
                let pkg = store::snapshot_cfg().package;
                bridge::register_for_all_devices(&pkg);
                let (ok, total) = bridge::push_cfg_all();
                store::set_notice(if total == 0 {
                    "没有已连接设备".to_string()
                } else {
                    format!("已推送凭据：{ok}/{total} 台设备")
                });
            }
            rerender();
        }
        EVENT_REFRESH_DEVICES => {
            let n = bridge::refresh_connected_devices();
            let pkg = store::snapshot_cfg().package;
            let r = bridge::register_for_all_devices(&pkg);
            store::set_notice(format!("已连接 {n} 台设备，注册监听 {r} 处"));
            rerender();
        }
        EVENT_SAVE_PKG => {
            let pkg = store::with(|s| s.pending_pkg.trim().to_string());
            if pkg.is_empty() {
                store::set_notice("包名不能为空");
            } else {
                store::update_cfg(|c| c.package = pkg.clone());
                bridge::refresh_connected_devices();
                let r = bridge::register_for_all_devices(&pkg);
                store::set_notice(format!("已改为监听 {pkg}（{r} 处注册）"));
            }
            rerender();
        }
        _ => {}
    }
}

fn text_button(label: &str, bg: &str) -> ui::Element {
    ui::Element::new(ui::ElementType::Button, Some(label.to_string()))
        .padding(10)
        .radius(8)
        .bg(bg)
        .text_color(C_TEXT)
        .size(14)
}

fn divider() -> ui::Element {
    ui::Element::new(ui::ElementType::Div, None)
        .width_full()
        .height(1)
        .bg(C_DIV)
}

fn label(text: &str) -> ui::Element {
    ui::Element::new(ui::ElementType::P, Some(text.to_string()))
        .size(14)
        .text_color(C_TEXT2)
}

fn build_root() -> ui::Element {
    let cfg = store::snapshot_cfg();
    let (notice, devices, pending_code, pending_pin, pending_pkg) =
        store::with(|s| {
            (
                s.notice.clone(),
                s.devices.len(),
                s.pending_code.clone(),
                s.pending_pin.clone(),
                s.pending_pkg.clone(),
            )
        });

    let mut root = ui::Element::new(ui::ElementType::Div, None)
        .flex()
        .flex_direction(ui::FlexDirection::Column)
        .width_full()
        .padding(28)
        .gap(14);

    root = root
        .child(
            ui::Element::new(ui::ElementType::P, Some("CarCtl 手机桥".to_string()))
                .size(28)
                .text_color(C_TEXT),
        )
        .child(
            ui::Element::new(
                ui::ElementType::P,
                Some(
                    "手机端完成长安账号短信登录，把 refreshToken / carId / PIN 推给手环，并代手环发 HTTP 请求。"
                        .to_string(),
                ),
            )
            .size(14)
            .text_color(C_TEXT2),
        );

    if !notice.is_empty() {
        root = root.child(
            ui::Element::new(ui::ElementType::P, Some(notice))
                .size(14)
                .text_color(C_ACCENT),
        );
    }

    // 设备与包名
    root = root.child(divider());
    let refresh_btn = text_button("刷新设备", C_GHOST).on(ui::Event::Click, EVENT_REFRESH_DEVICES);
    let dev_row = ui::Element::new(ui::ElementType::Div, None)
        .flex()
        .flex_direction(ui::FlexDirection::Row)
        .align_center()
        .gap(12)
        .child(
            ui::Element::new(
                ui::ElementType::P,
                Some(format!("已连接 {devices} 台设备 · 监听 {}", cfg.package)),
            )
            .size(14)
            .text_color(C_TEXT2)
            .flex_grow(1.0),
        )
        .child(refresh_btn);
    root = root.child(dev_row);

    let pkg_input = ui::Element::new(ui::ElementType::Input, None)
        .prop("placeholder", "手环快应用包名")
        .prop("value", pending_pkg)
        .flex_grow(1.0)
        .padding(10)
        .text_color(C_TEXT)
        .on(ui::Event::Input, EVENT_PKG);
    let pkg_save = text_button("保存包名", C_GHOST).on(ui::Event::Click, EVENT_SAVE_PKG);
    root = root.child(
        ui::Element::new(ui::ElementType::Div, None)
            .flex()
            .flex_direction(ui::FlexDirection::Row)
            .gap(10)
            .align_center()
            .child(pkg_input)
            .child(pkg_save),
    );

    // 登录
    root = root.child(divider());
    root = root.child(
        ui::Element::new(ui::ElementType::P, Some("长安账号（短信验证码登录）".to_string()))
            .size(16)
            .text_color(C_TEXT),
    );

    let phone_input = ui::Element::new(ui::ElementType::Input, None)
        .prop("placeholder", "手机号")
        .prop("value", cfg.phone.clone())
        .flex_grow(1.0)
        .padding(10)
        .text_color(C_TEXT)
        .on(ui::Event::Input, EVENT_PHONE);
    let send_btn = text_button("发送验证码", C_BTN).on(ui::Event::Click, EVENT_SEND_CODE);
    root = root.child(
        ui::Element::new(ui::ElementType::Div, None)
            .flex()
            .flex_direction(ui::FlexDirection::Row)
            .gap(10)
            .align_center()
            .child(phone_input)
            .child(send_btn),
    );

    let code_input = ui::Element::new(ui::ElementType::Input, None)
        .prop("placeholder", "短信验证码")
        .prop("value", pending_code)
        .flex_grow(1.0)
        .padding(10)
        .text_color(C_TEXT)
        .on(ui::Event::Input, EVENT_CODE);
    let login_btn = text_button("登录", C_BTN).on(ui::Event::Click, EVENT_LOGIN);
    root = root.child(
        ui::Element::new(ui::ElementType::Div, None)
            .flex()
            .flex_direction(ui::FlexDirection::Row)
            .gap(10)
            .align_center()
            .child(code_input)
            .child(login_btn),
    );

    // 状态
    let status_text = if !cfg.refresh.is_empty() && !cfg.car_id.is_empty() {
        let now = store::now_secs();
        let token_note = if cfg.expiry > now + 60 {
            format!("token 约 {} 分钟后过期", (cfg.expiry - now) / 60)
        } else {
            "token 过期后手环会自动用 refresh 续期".to_string()
        };
        format!(
            "已登录：{} · 车辆 {} · PIN {} · {}",
            mask_phone(&cfg.phone),
            if cfg.car_name.is_empty() { cfg.car_id.clone() } else { cfg.car_name.clone() },
            if cfg.pin.is_empty() { "未设置" } else { "已设置" },
            token_note
        )
    } else {
        "未登录：填手机号 → 发送验证码 → 填短信码 → 登录".to_string()
    };
    root = root.child(
        ui::Element::new(ui::ElementType::P, Some(status_text))
            .size(14)
            .text_color(if cfg.refresh.is_empty() { C_TEXT2 } else { C_OK }),
    );

    // PIN
    root = root.child(divider());
    root = root.child(label("控车 PIN（4-8 位数字，手环控车时要用）"));
    let pin_input = ui::Element::new(ui::ElementType::Input, None)
        .prop("placeholder", "控车 PIN")
        .prop("value", pending_pin)
        .flex_grow(1.0)
        .padding(10)
        .text_color(C_TEXT)
        .on(ui::Event::Input, EVENT_PIN);
    let pin_save = text_button("保存 PIN", C_BTN).on(ui::Event::Click, EVENT_SAVE_PIN);
    root = root.child(
        ui::Element::new(ui::ElementType::Div, None)
            .flex()
            .flex_direction(ui::FlexDirection::Row)
            .gap(10)
            .align_center()
            .child(pin_input)
            .child(pin_save),
    );

    // 推送
    root = root.child(divider());
    root = root.child(
        ui::Element::new(
            ui::ElementType::P,
            Some("手环打开 CarCtl 握手后会自动收到凭据，也可以点下面手动推一次。".to_string()),
        )
        .size(13)
        .text_color(C_TEXT2),
    );
    let push_btn = text_button("推送到手环", C_BTN).on(ui::Event::Click, EVENT_PUSH);
    root = root.child(
        ui::Element::new(ui::ElementType::Div, None)
            .flex()
            .flex_direction(ui::FlexDirection::Row)
            .gap(10)
            .child(push_btn),
    );

    let _ = C_ERR;
    root
}
