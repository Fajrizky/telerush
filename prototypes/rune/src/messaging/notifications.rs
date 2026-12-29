use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_AGE: u64 = 30;
const MAX_SEEN: usize = 512;

#[derive(Default)]
pub(super) struct Alerts {
    enabled: Option<(u64, Arc<()>)>,
    seen: HashMap<i64, u64>,
    last: Option<Instant>,
}

fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

impl Alerts {
    pub(super) fn set_enabled(&mut self, enabled: bool) -> Result<(), &'static str> {
        if !enabled {
            self.enabled = None;
            self.seen.clear();
        } else if self.enabled.is_none() {
            let start = now().ok_or("Check the system clock before enabling notifications.")?;
            self.enabled = Some((start, Arc::new(())));
        }
        Ok(())
    }

    pub(super) fn update(
        &mut self,
        v: &Value,
        eligible: impl Fn(i64) -> bool,
    ) -> Option<&'static str> {
        let (start, session) = self.enabled.as_ref()?;
        let time = now()?;
        // updateNotification edits an existing item; snapshots and restored groups
        // are not new arrivals. Mentions can use the sender's mute settings instead.
        if v["@type"] != "updateNotificationGroup"
            || v["type"]["@type"] != "notificationGroupTypeMessages"
        {
            return None;
        }
        let chat = v["chat_id"].as_i64()?;
        let sound = &v["notification_sound_id"];
        let sound = sound.as_i64().or_else(|| sound.as_str()?.parse().ok())?;
        // TDLib checks ordinary chat mutes before adding notifications. Default
        // sound is -1; zero also covers silent re-additions after group changes.
        let allowed = chat != 0
            && v["notification_settings_chat_id"].as_i64() == Some(chat)
            && (sound == -1 || sound > 0)
            && eligible(chat);
        let mut notify = false;
        for item in v["added_notifications"].as_array()? {
            let (Some(id), Some(date)) = (item["id"].as_i64(), item["date"].as_u64()) else {
                continue;
            };
            // Exclude the entire enable second: TDLib dates have second precision.
            if id <= 0 || date <= *start || date > time || time - date > MAX_AGE {
                continue;
            }
            if self.seen.len() == MAX_SEEN {
                self.seen.retain(|_, d| time.saturating_sub(*d) <= MAX_AGE);
            }
            // Consume suppressed items and the entire batch, even during cooldown.
            if self.seen.len() == MAX_SEEN || self.seen.insert(id, date).is_some() {
                continue;
            }
            let kind = &item["type"];
            let message = &kind["message"];
            notify |= allowed
                && item["is_silent"] == false
                && kind["@type"] == "notificationTypeNewMessage"
                && message["chat_id"].as_i64() == Some(chat)
                && message["date"].as_u64() == Some(date)
                && message["is_outgoing"] == false;
        }
        if !notify
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return None;
        }
        self.last = Some(Instant::now());
        dispatch(Arc::downgrade(session)).err()
    }
}

// macOS may attribute osascript banners to Script Editor. Allow notifications
// for it in System Settings; successful execution doesn't guarantee a banner.
#[cfg(not(test))]
fn dispatch(session: std::sync::Weak<()>) -> Result<(), &'static str> {
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};

    // No queue, and at most one child even across reconnects or a stalled prompt.
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Acquire) {
        return Ok(());
    }
    std::thread::Builder::new()
        .spawn(move || {
            if session.upgrade().is_some() {
                #[cfg(target_os = "macos")]
                let _ = Command::new("/usr/bin/osascript")
                    .args([
                        "-e",
                        r#"display notification "New message" with title "TeleRush""#,
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                #[cfg(target_os = "linux")]
                let _ = Command::new("notify-send")
                    .args(["TeleRush", "New message"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            BUSY.store(false, Ordering::Release);
        })
        .map(|_| ())
        .map_err(|_| {
            BUSY.store(false, Ordering::Release);
            "Could not start desktop notification."
        })
}

#[cfg(test)]
fn dispatch(_: std::sync::Weak<()>) -> Result<(), &'static str> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn group(date: u64) -> Value {
        json!({
            "@type": "updateNotificationGroup", "chat_id": -7,
            "type": {"@type": "notificationGroupTypeMessages"},
            "notification_settings_chat_id": -7, "notification_sound_id": "-1",
            "added_notifications": [{
                "id": 1, "date": date, "is_silent": false,
                "type": {"@type": "notificationTypeNewMessage",
                         "message": {"chat_id": -7, "is_outgoing": false, "date": date}}
            }]
        })
    }

    #[test]
    fn opt_in_only_consumes_new_batches_once() {
        let mut alerts = Alerts::default();
        let date = now().unwrap();
        let mut v = group(date);
        alerts.update(&v, |_| true);
        assert!(alerts.last.is_none());
        alerts.set_enabled(true).unwrap();
        alerts.update(&v, |_| true);
        assert!(alerts.last.is_none());
        alerts.enabled.as_mut().unwrap().0 = date - 1;
        let mut second = v["added_notifications"][0].clone();
        second["id"] = json!(2);
        v["added_notifications"]
            .as_array_mut()
            .unwrap()
            .push(second);
        alerts.update(&v, |chat| chat == -7);
        assert!(alerts.last.take().is_some());
        alerts.update(&v, |_| true);
        assert!(alerts.last.is_none());
        alerts.set_enabled(false).unwrap();
        alerts.update(&v, |_| true);
        assert!(alerts.last.is_none());
    }

    #[test]
    fn suppresses_edits_restores_silent_own_stale_and_ineligible() {
        let date = now().unwrap();
        for (path, value) in [
            ("/@type", json!("updateNotification")),
            ("/@type", json!("updateActiveNotifications")),
            ("/type/@type", json!("notificationGroupTypeMentions")),
            ("/notification_sound_id", json!("0")),
            ("/notification_settings_chat_id", json!(0)),
            ("/added_notifications/0/is_silent", json!(true)),
            (
                "/added_notifications/0/type/message/is_outgoing",
                json!(true),
            ),
        ] {
            let mut alerts = Alerts {
                enabled: Some((date - 60, Arc::new(()))),
                ..Default::default()
            };
            let mut v = group(date);
            *v.pointer_mut(path).unwrap() = value;
            alerts.update(&v, |_| true);
            assert!(alerts.last.is_none(), "{path}");
        }
        let mut alerts = Alerts {
            enabled: Some((date - 60, Arc::new(()))),
            ..Default::default()
        };
        alerts.update(&group(date - 40), |_| true);
        alerts.update(&group(date), |_| false);
        alerts.update(&group(date), |_| true);
        assert!(alerts.last.is_none());
    }
}
