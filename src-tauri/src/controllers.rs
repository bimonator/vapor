//! Which game controllers are plugged in or paired. Windows lists them itself, no driver and no access to the device needed.
use serde::Serialize;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO, RIDI_DEVICENAME, RIM_TYPEHID,
};

#[derive(Serialize, PartialEq, Debug)]
pub struct Pad {
    /// "xbox", "playstation", "nintendo" or "other".
    kind: &'static str,
    name: &'static str,
}

pub const SONY: u32 = 0x054c;

pub fn is_dualsense(product: u32) -> bool {
    matches!(product, 0x0ce6 | 0x0df2)
}

/// Those whose reports feel.rs knows: DualSense and DualShock 4.
pub fn known_sony(product: u32) -> bool {
    is_dualsense(product) || matches!(product, 0x05c4 | 0x09cc | 0x0ba0)
}

/// "IG_" in Windows' name of the device marks everything that speaks Xbox, whoever made it.
pub fn speaks_xbox(path: &str) -> bool {
    path.to_ascii_uppercase().contains("IG_")
}

fn pad(vendor: u32, product: u32, path: &str) -> Pad {
    let (kind, name) = match (vendor, product) {
        (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => ("playstation", "DualShock 4"),
        (0x054c, 0x0ce6) => ("playstation", "DualSense"),
        (0x054c, 0x0df2) => ("playstation", "DualSense Edge"),
        (0x054c, _) => ("playstation", "PlayStation-Controller"),
        (0x057e, 0x2009) => ("nintendo", "Switch Pro Controller"),
        (0x057e, 0x2006 | 0x2007) => ("nintendo", "Joy-Con"),
        (0x057e, _) => ("nintendo", "Nintendo-Controller"),
        (0x045e, _) => ("xbox", "Xbox-Controller"),
        _ if speaks_xbox(path) => ("xbox", "Xbox-Controller"),
        _ => ("other", "Controller"),
    };
    Pad { kind, name }
}

/// Vendor and product of a device if it is a gamepad or joystick.
fn ids(device: HANDLE) -> Option<(u32, u32)> {
    let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut size = info.cbSize;
    // SAFETY: info is as large as size says, and dwType tells which part of the union Windows filled.
    unsafe {
        if GetRawInputDeviceInfoW(device, RIDI_DEVICEINFO, (&raw mut info).cast(), &mut size) as i32 <= 0 || info.dwType != RIM_TYPEHID {
            return None;
        }
        let hid = info.Anonymous.hid;
        // HID usage page 1 "generic desktop": 4 = joystick, 5 = gamepad.
        (hid.usUsagePage == 1 && matches!(hid.usUsage, 4 | 5)).then_some((hid.dwVendorId, hid.dwProductId))
    }
}

fn path(device: HANDLE) -> String {
    let mut buffer = [0u16; 512];
    let mut size = buffer.len() as u32;
    // SAFETY: size is the length of the buffer in characters, as RIDI_DEVICENAME wants it.
    let written = unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, buffer.as_mut_ptr().cast(), &mut size) } as i32;
    String::from_utf16_lossy(&buffer[..usize::try_from(written).unwrap_or(0).min(buffer.len())]).trim_end_matches('\0').into()
}

pub struct Found {
    pub vendor: u32,
    pub product: u32,
    pub path: String,
}

#[tauri::command]
pub fn controllers() -> Vec<Pad> {
    // The virtual Xbox controller of bridge.rs is not one the user holds.
    let translating = crate::bridge::active();
    found().iter().map(|d| pad(d.vendor, d.product, &d.path)).filter(|p| !translating || p.kind != "xbox").collect()
}

pub fn found() -> Vec<Found> {
    let entry = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: without a list Windows only writes the count.
    unsafe { GetRawInputDeviceList(null_mut(), &mut count, entry) };
    // Room for some that are plugged in between the two calls.
    count += 8;
    let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
    // SAFETY: the list has room for count entries.
    let found = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut count, entry) } as i32;
    list.truncate(usize::try_from(found).unwrap_or(0));
    list.iter().filter_map(|d| ids(d.hDevice).map(|(vendor, product)| Found { vendor, product, path: path(d.hDevice) })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_controllers() {
        let is = |v, p, path| {
            let pad = pad(v, p, path);
            (pad.kind, pad.name)
        };
        assert_eq!(is(0x054c, 0x09cc, ""), ("playstation", "DualShock 4"));
        assert_eq!(is(0x057e, 0x2009, ""), ("nintendo", "Switch Pro Controller"));
        assert_eq!(is(0x045e, 0x0b13, ""), ("xbox", "Xbox-Controller"));
        assert_eq!(is(0x2dc8, 0x3106, r"\\?\HID#VID_2DC8&PID_3106&IG_00#8"), ("xbox", "Xbox-Controller"));
        assert_eq!(is(0x2dc8, 0x3106, r"\\?\HID#VID_2DC8&PID_3106#8"), ("other", "Controller"));
        controllers(); // whatever is plugged in, it must not fail
    }
}
