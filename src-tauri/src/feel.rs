//! Light and triggers of PlayStation controllers. The controller keeps what it was told until someone tells it something
//! else, so Vapor writes only when something changes, and nothing at all as long as the user has not chosen anything.
//! Layout of the reports: Linux' hid-playstation.c and dualsensectl, trigger effects: Nielk1's TriggerEffectGenerator (MIT).
use crate::store::{self, change_games, find};
use crate::{bridge, controllers};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const LOOK_SECS: u64 = 4;
const PREVIEW: Duration = Duration::from_secs(20);
/// Steam sets its own light when a controller appears, maybe after Vapor did: tell it more than once.
const REPEATS: u8 = 3;

type Rgb = [u8; 3];
/// Strength from 0 (off) to 8 of L2 for aiming and R2 for shooting.
pub type Triggers = [u8; 2];

struct State {
    light: Option<Rgb>,
    /// Tried out on the game page.
    preview: Option<(Triggers, Instant)>,
    /// What the controllers were told last: which ones, light, triggers.
    told: (Vec<String>, Option<Rgb>, Triggers),
    times: u8,
    /// Vapor has switched triggers on and not yet safely off again.
    stiff: bool,
}

static STATE: Mutex<State> = Mutex::new(State { light: None, preview: None, told: (Vec::new(), None, [0, 0]), times: REPEATS, stiff: false });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Aiming: a steady resistance once the trigger moves.
fn resist(strength: u8) -> [u8; 11] {
    const FROM: u32 = 2;
    let Some(force) = strength.checked_sub(1) else { return OFF };
    let zones = (FROM..10).fold(0u16, |all, zone| all | 1 << zone).to_le_bytes();
    let forces = (FROM..10).fold(0u32, |all, zone| all | u32::from(force & 7) << (3 * zone)).to_le_bytes();
    [0x21, zones[0], zones[1], forces[0], forces[1], forces[2], forces[3], 0, 0, 0, 0]
}

/// Shooting: a pressure point that gives way like a real trigger.
fn snap(strength: u8) -> [u8; 11] {
    let Some(force) = strength.checked_sub(1) else { return OFF };
    let zones = (1u16 << 3 | 1 << 6).to_le_bytes();
    [0x25, zones[0], zones[1], force & 7, 0, 0, 0, 0, 0, 0, 0]
}

const OFF: [u8; 11] = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// CRC-32 as in zip files.
fn crc(bytes: impl Iterator<Item = u8>) -> u32 {
    !bytes.fold(!0, |crc, byte| (0..8).fold(crc ^ u32::from(byte), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}

/// One output report. Only the parts that are given are marked as valid, so rumble and everything else stay as they are.
fn report(dualsense: bool, bluetooth: bool, light: Option<Rgb>, triggers: Option<Triggers>, first: bool) -> Vec<u8> {
    let mut out: Vec<u8> = match (dualsense, bluetooth) {
        (true, false) => vec![0x02],
        (true, true) => vec![0x31, 0, 0x10],
        (false, false) => vec![0x05],
        (false, true) => vec![0x11, 0xc0, 0],
    };
    let head = out.len();
    out.resize(if bluetooth { 78 } else if dualsense { 48 } else { 32 }, 0);
    let body = &mut out[head..];
    if dualsense {
        if let Some([aim, shoot]) = triggers {
            body[0] = 0x04 | 0x08;
            body[10..21].copy_from_slice(&snap(shoot));
            body[21..32].copy_from_slice(&resist(aim));
        }
        if let Some(rgb) = light {
            body[1] = 0x04;
            if first {
                // Ends the blue fade the controller shows after it was connected.
                (body[38], body[41]) = (0x02, 0x02);
            }
            body[44..47].copy_from_slice(&rgb);
        }
    } else if let Some(rgb) = light {
        body[0] = 0x02;
        body[5..8].copy_from_slice(&rgb);
    }
    if bluetooth {
        let sum = crc(std::iter::once(0xa2).chain(out[..74].iter().copied()));
        out[74..].copy_from_slice(&sum.to_le_bytes());
    }
    out
}

/// Triggers of the game that runs. Only looks at the processes when some game has them set.
fn of_running_game(app: &AppHandle, system: &mut sysinfo::System) -> Triggers {
    let games: Vec<_> = store::games(app).unwrap_or_default().into_iter().filter(|g| g.triggers != [0, 0] && !g.hidden).collect();
    if games.is_empty() {
        return [0, 0];
    }
    let exes = crate::processes(system);
    crate::with_targets(games).iter().find(|g| exes.iter().any(|e| crate::runs(g, e))).map_or([0, 0], |g| g.triggers)
}

/// Tells every controller what it does not know yet.
fn tell(state: &mut State, running: Triggers) {
    let pads: Vec<_> = controllers::found().into_iter().filter(|d| d.vendor == controllers::SONY && controllers::known_sony(d.product)).collect();
    state.preview = state.preview.take_if(|(_, since)| since.elapsed() < PREVIEW);
    let triggers = state.preview.map_or(running, |p| p.0);
    let now = (pads.iter().map(|d| d.path.clone()).collect(), state.light, triggers);
    let mut fresh = false;
    if state.told != now {
        fresh = state.told.0 != now.0;
        state.times = 0;
        state.told = now;
    }
    if state.times >= REPEATS {
        return;
    }
    state.times += 1;
    // Off is worth a report only after Vapor had switched something on: a game may use the triggers itself.
    let (light, triggers) = (state.light, (triggers != [0, 0] || state.stiff).then_some(triggers));
    state.stiff = triggers.is_some_and(|t| t != [0, 0] || state.times < REPEATS);
    if light.is_none() && triggers.is_none() {
        return;
    }
    for pad in &pads {
        // One that was just unplugged or that another program holds alone: the next look tries again.
        if fresh && light.is_some() {
            let _ = bridge::send(pad, |dualsense, bluetooth| report(dualsense, bluetooth, light, None, true));
        }
        let _ = bridge::send(pad, |dualsense, bluetooth| report(dualsense, bluetooth, light, triggers, false));
    }
}

/// Runs as long as Vapor does.
pub fn keep(app: &AppHandle) {
    let mut system = sysinfo::System::new();
    loop {
        std::thread::sleep(Duration::from_secs(LOOK_SECS));
        let there = controllers::found().iter().any(|d| d.vendor == controllers::SONY);
        let running = if there { of_running_game(app, &mut system) } else { [0, 0] };
        tell(&mut state(), running);
    }
}

/// Vapor closes: no trigger may stay stiff.
pub fn release() {
    let mut state = state();
    state.preview = None;
    tell(&mut state, [0, 0]);
}

/// The colour of the light bar, none leaves it to Steam and the games.
#[tauri::command]
pub async fn set_light(rgb: Option<Rgb>) {
    let mut state = state();
    state.light = rgb;
    let running = state.told.2;
    tell(&mut state, running);
}

/// Saves the triggers for a game and lets the user feel them for a moment.
#[tauri::command]
pub async fn set_triggers(app: AppHandle, id: String, triggers: Triggers) -> Result<(), String> {
    if triggers.iter().any(|t| *t > 8) {
        return Err("Unbekannte Stärke".into());
    }
    change_games(&app, |games| {
        find(games, &id)?.triggers = triggers;
        Ok(())
    })?;
    let mut state = state();
    state.preview = Some((triggers, Instant::now()));
    tell(&mut state, triggers);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_reports() {
        assert_eq!(crc(b"123456789".iter().copied()), 0xcbf4_3926);
        let usb = report(true, false, Some([1, 2, 3]), Some([8, 1]), false);
        assert_eq!((usb.len(), usb[0], usb[1], usb[2]), (48, 0x02, 0x0c, 0x04));
        assert_eq!(usb[11..15], [0x25, 0b0100_1000, 0, 0]); // R2: zones 3 and 6, weakest
        assert_eq!(usb[22..29], [0x21, 0b1111_1100, 0b11, 0b1100_0000, 0xff, 0xff, 0x3f]); // L2: zones 2 to 9, strongest
        assert_eq!(usb[45..48], [1, 2, 3]);
        // Nothing but the light is touched.
        let light = report(true, false, Some([9, 9, 9]), None, false);
        assert_eq!((light[1], light[2], light[11]), (0, 0x04, 0));
        let off = report(true, false, None, Some([0, 0]), false);
        assert_eq!((off[1], off[2], off[11], off[22]), (0x0c, 0, 0x05, 0x05));

        let bt = report(true, true, Some([1, 2, 3]), None, true);
        assert_eq!((bt.len(), bt[0], bt[2], bt[4]), (78, 0x31, 0x10, 0x04));
        assert_eq!((&bt[47..50], bt[41], bt[44]), (&[1, 2, 3][..], 2, 2));
        assert_eq!(bt[74..], crc([0xa2].into_iter().chain(bt[..74].iter().copied())).to_le_bytes());

        assert_eq!(report(false, false, Some([1, 2, 3]), Some([8, 8]), true)[..9], [0x05, 0x02, 0, 0, 0, 0, 1, 2, 3]);
        assert_eq!(report(false, true, Some([1, 2, 3]), None, true)[..11], [0x11, 0xc0, 0, 0x02, 0, 0, 0, 0, 1, 2, 3]);
    }
}
