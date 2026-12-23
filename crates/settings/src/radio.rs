use crate::win::*;
use crate::{on_off_text, one, switch, Control, Kind, Spot};
use windows::Devices::Radios::*;

pub fn radios() -> R<Vec<Radio>> {
    let v = Radio::GetRadiosAsync().and_then(|o| o.join()).map_err(wes("radios"))?;
    (0..v.Size().map_err(wes("radios"))?).map(|i| v.GetAt(i).map_err(wes("radios"))).collect()
}

fn read(k: RadioKind) -> R<Vec<Spot>> {
    let mut on = None;
    for r in radios()? {
        if r.Kind() == Ok(k) {
            match r.State() {
                Ok(RadioState::On) => on = Some(true),
                Ok(RadioState::Off) => on = on.or(Some(false)),
                _ => {}
            }
        }
    }
    on.map_or(Ok(vec![]), |on| one(on_off(on)))
}

fn write(k: RadioKind, v: &str) -> R<()> {
    let want = if v == "on" { RadioState::On } else { RadioState::Off };
    let refused = || "Windows didn't let Rivoli switch that.".to_string();
    let a = Radio::RequestAccessAsync().and_then(|o| o.join()).map_err(wes("radios"))?;
    if a != RadioAccessStatus::Allowed {
        return Err(refused());
    }
    for r in radios()? {
        if r.Kind() == Ok(k) && r.SetStateAsync(want).and_then(|o| o.join()).map_err(wes("radios"))? != RadioAccessStatus::Allowed {
            return Err(refused());
        }
    }
    Ok(())
}

const SWITCH: fn(&str, &str) -> Control = switch;

pub const KINDS: [Kind; 2] = [
    Kind {
        id: "bluetooth",
        name: "Bluetooth",
        words: "wireless headphones devices pair",
        link: "ms-settings:bluetooth",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || read(RadioKind::Bluetooth),
        write: |_, v| write(RadioKind::Bluetooth, v),
        show: on_off_text,
        control: SWITCH,
    },
    Kind {
        id: "wifi",
        name: "Wi-Fi",
        words: "wifi wireless network internet",
        link: "ms-settings:network-wifi",
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || read(RadioKind::WiFi),
        write: |_, v| write(RadioKind::WiFi, v),
        show: on_off_text,
        control: SWITCH,
    },
];
