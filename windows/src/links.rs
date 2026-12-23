//! How this computer is connected: by cable or Wi-Fi, through a VPN or not, and what is on Bluetooth.

use std::{
    sync::{Mutex, Once},
    time::Duration,
};
use windows::Win32::{
    Devices::Bluetooth::*,
    Foundation::*,
    NetworkManagement::{IpHelper::*, Ndis::*},
};

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
pub enum By {
    #[default]
    Nothing,
    Cable,
    Wifi,
    /// A phone's network
    Mobile,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct Links {
    pub by: By,
    /// In bits a second
    pub speed: u64,
    pub vpn: bool,
    /// The names of what is connected, or None without Bluetooth or with it off
    pub bluetooth: Option<Vec<String>>,
}

static NOW: Mutex<Option<Links>> = Mutex::new(None);

/// As of a few seconds ago. Asking Bluetooth can take a while, so the dock doesn't wait for it.
pub fn now() -> Links {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            loop {
                let mut links = network();
                links.bluetooth = bluetooth();
                *NOW.lock().unwrap() = Some(links);
                std::thread::sleep(Duration::from_secs(4));
            }
        });
    });
    // Until it is known, as most are
    NOW.lock().unwrap().clone().unwrap_or(Links { by: By::Cable, ..Default::default() })
}

/// The same, or none until it is known
pub fn known() -> Option<Links> {
    NOW.lock().unwrap().clone()
}

fn kind(row: &MIB_IF_ROW2) -> By {
    // Bluetooth has a network too, which is a cable by its type
    if row.PhysicalMediumType == NdisPhysicalMediumBluetooth {
        return By::Nothing;
    }
    match row.Type {
        6 => By::Cable,
        71 => By::Wifi,
        243 | 244 => By::Mobile,
        _ => By::Nothing,
    }
}

/// Whether what a public address is reached by, which isn't a real card, is a VPN. Hyper-V puts a card of its own
/// before the real one, and networks for games have a way out that is only taken when there is no other.
fn is_vpn(row: &MIB_IF_ROW2, metric: u32) -> bool {
    let name = String::from_utf16_lossy(&row.Description);
    match row.Type {
        // By telephone as Windows' own are, of its own kind, or a tunnel
        23 | 53 | 131 => metric < 5000,
        6 => metric < 5000 && row.PhysicalMediumType != NdisPhysicalMediumBluetooth && !name.starts_with("Hyper-V") && !name.contains("Bridge"),
        _ => false,
    }
}

fn network() -> Links {
    let mut links = Links::default();
    unsafe {
        // The one that a public address is reached by
        let (mut row, mut way) = (MIB_IF_ROW2::default(), MIB_IPFORWARDROW::default());
        let mut found = GetBestRoute(u32::from_ne_bytes([1, 1, 1, 1]), None, &mut way) == 0;
        row.InterfaceIndex = way.dwForwardIfIndex;
        found = found && GetIfEntry2(&mut row) == NO_ERROR;
        let real = |r: &MIB_IF_ROW2| r.InterfaceAndOperStatusFlags._bitfield & 1 == 1;
        if found && real(&row) {
            (links.by, links.speed) = (kind(&row), row.TransmitLinkSpeed);
            return links;
        }
        links.vpn = found && is_vpn(&row, way.dwForwardMetric1);
        // What a VPN goes through, or a network without the internet
        let mut table = std::ptr::null_mut();
        if GetIfTable2(&mut table) == NO_ERROR && !table.is_null() {
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for r in rows.iter().filter(|r| real(r) && r.OperStatus == IfOperStatusUp && kind(r) != By::Nothing) {
                // A cable goes first, as it does for Windows
                if links.by == By::Nothing || kind(r) == By::Cable {
                    (links.by, links.speed) = (kind(r), r.TransmitLinkSpeed);
                }
            }
            FreeMibTable(table as *const _);
        }
    }
    links.vpn &= links.by != By::Nothing; // it goes through nothing
    links
}

fn bluetooth() -> Option<Vec<String>> {
    unsafe {
        let mut radio = HANDLE::default();
        let ask = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        // Only one that is on is found
        let find = BluetoothFindFirstRadio(&ask, &mut radio).ok()?;
        let _ = BluetoothFindRadioClose(find);
        let _ = CloseHandle(radio);
        let ask = BLUETOOTH_DEVICE_SEARCH_PARAMS { dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32, fReturnConnected: true.into(), ..Default::default() };
        let mut device = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        let mut names = Vec::new();
        if let Ok(find) = BluetoothFindFirstDevice(&ask, &mut device) {
            loop {
                let n = device.szName.iter().position(|c| *c == 0).unwrap_or(0);
                if device.fConnected.as_bool() && n > 0 {
                    names.push(String::from_utf16_lossy(&device.szName[..n]));
                }
                if names.len() > 8 || BluetoothFindNextDevice(find, &mut device).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
        Some(names)
    }
}

impl Links {
    pub fn say(&self, online: bool) -> String {
        let by = match self.by {
            By::Nothing => return "Not connected".into(),
            By::Cable => "Ethernet",
            By::Wifi => "Wi-Fi",
            By::Mobile => "Mobile network",
        };
        let speed = match self.speed {
            0 | u64::MAX => String::new(),
            s if s >= 1_000_000_000 => format!(", {} Gbps", (s / 100_000_000) as f32 / 10.0),
            s => format!(", {} Mbps", s / 1_000_000),
        };
        format!("{by}{speed}{}{}", if self.vpn { ", VPN" } else { "" }, if online { "" } else { ", no internet" })
    }

    pub fn say_bluetooth(&self) -> String {
        match self.bluetooth.as_deref() {
            // Not that nothing is connected: Windows leaves out what uses little power, such as many mice
            Some([]) | None => "Bluetooth is on".into(),
            Some(all) => all.join(", "),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_it_is_connected() {
        let mut l = Links { by: By::Cable, speed: 1_000_000_000, ..Default::default() };
        assert_eq!(l.say(true), "Ethernet, 1 Gbps");
        (l.speed, l.vpn) = (2_500_000_000, true);
        assert_eq!(l.say(false), "Ethernet, 2.5 Gbps, VPN, no internet");
        (l.by, l.speed, l.vpn) = (By::Wifi, 866_000_000, false);
        assert_eq!(l.say(true), "Wi-Fi, 866 Mbps");
        assert_eq!(Links::default().say(true), "Not connected");
    }

    #[test]
    fn tells_a_vpn() {
        let row = |kind: u32, name: &str| {
            let mut r = MIB_IF_ROW2 { Type: kind, ..Default::default() };
            name.encode_utf16().enumerate().for_each(|(i, c)| r.Description[i] = c);
            r
        };
        assert!(is_vpn(&row(53, "WireGuard Tunnel"), 5));
        assert!(is_vpn(&row(23, "Work"), 26));
        assert!(is_vpn(&row(6, "TAP-Windows Adapter V9"), 25));
        assert!(!is_vpn(&row(6, "Famatech Radmin VPN Ethernet Adapter"), 9257));
        assert!(!is_vpn(&row(6, "Hyper-V Virtual Ethernet Adapter #2"), 25));
        assert!(!is_vpn(&row(6, "MAC Bridge Miniport"), 25));
        assert!(!is_vpn(&row(24, "Loopback"), 1));
    }

    #[test]
    #[ignore]
    fn say_links() {
        let mut l = network();
        l.bluetooth = bluetooth();
        println!("links: {:?} speed {} vpn {} bluetooth {:?}", l.by, l.speed, l.vpn, l.bluetooth.map(|b| b.len()));
    }
}
