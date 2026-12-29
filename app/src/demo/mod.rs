mod fixtures;
mod state;
mod view;

#[cfg(test)]
mod tests;

use rune::AppSpec;
use state::State;
use telerush_rune::settings::AppConfig;
use view::view;

pub fn run(empty: bool) {
    let mut state = State::default();
    state.empty = empty;
    state.persist_settings = !empty;
    if !empty {
        state.apply_config(AppConfig::load());
    }
    let app = AppSpec::<State> {
        min_size: Some((420.0, 480.0)),
        families: ("system-ui", "ui-monospace"),
        on_key: Some(State::on_key),
        ..AppSpec::without_init("TeleRush", (1000.0, 700.0), view)
    }
    .with_state(state)
    .chrome(rune::Chrome {
        full_size_content: false,
        traffic_lights: None,
        drag_regions: false,
    });
    if !empty {
        let handle = app.handle();
        let stored = handle.clone();
        handle.update(move |s, _| s.app_handle = Some(stored));
    }
    let _ = app.try_run();
}
