use wit_bindgen::FutureReader;

use crate::exports::astrobox::psys_plugin::{
    event_v3 as event, event_v3::EventType, lifecycle,
};

pub mod bridge;
pub mod login;
pub mod net;
pub mod store;
pub mod ui;

wit_bindgen::generate!({
    path: "wit",
    world: "psys-world-v3",
    generate_all,
});

struct CarCtlBridge;

impl event::Guest for CarCtlBridge {
    fn on_event(event_type: EventType, event_payload: _rt::String) -> FutureReader<String> {
        match event_type {
            EventType::InterconnectMessage => {
                let parsed = bridge::parse_message(&event_payload);
                wit_bindgen::block_on(bridge::dispatch(&parsed));
            }
            EventType::DeviceAction => {
                bridge::refresh_connected_devices();
                let pkg = store::snapshot_cfg().package;
                bridge::register_for_all_devices(&pkg);
                ui::rerender();
            }
            _ => {}
        }
        immediate_string(String::new())
    }

    fn on_ui_event_v3(
        event_id: _rt::String,
        _event: event::Event,
        event_payload: _rt::String,
    ) -> FutureReader<_rt::String> {
        ui::ui_event_processor(&event_id, &event_payload);
        immediate_string(String::new())
    }

    fn on_ui_render(element_id: _rt::String) -> FutureReader<()> {
        ui::render_main_ui(&element_id);
        immediate_unit()
    }

    fn on_card_render(_card_id: _rt::String) -> FutureReader<()> {
        immediate_unit()
    }
}

impl lifecycle::Guest for CarCtlBridge {
    fn on_load() {
        store::init();
        bridge::refresh_connected_devices();
        let pkg = store::snapshot_cfg().package;
        bridge::register_for_all_devices(&pkg);
    }
}

fn immediate_string(value: String) -> FutureReader<String> {
    let (writer, reader) = wit_future::new(String::new);
    wit_bindgen::spawn(async move {
        let _ = writer.write(value).await;
    });
    reader
}

fn immediate_unit() -> FutureReader<()> {
    let (writer, reader) = wit_future::new::<()>(|| ());
    wit_bindgen::spawn(async move {
        let _ = writer.write(()).await;
    });
    reader
}

export!(CarCtlBridge);
