//! Pages of Windows' own settings, found by typing as in its Start menu: name, other words for it, and what opens it.

/// `ms-settings:` is left out of what starts with a colon; the rest are programs that come with Windows
pub const PAGES: &[(&str, &str, &str)] = &[
    ("Bluetooth & Devices", "bluetooth pair headphones headset earbuds wireless controller add device", ":bluetooth"),
    ("Printers & Scanners", "printer add print scan", ":printers"),
    ("Mouse", "pointer speed cursor sensitivity acceleration scroll", ":mousetouchpad"),
    ("Mouse Properties", "enhance pointer precision acceleration cursor scheme", "main.cpl"),
    ("Touchpad", "gestures trackpad", ":devices-touchpad"),
    ("Typing", "keyboard autocorrect spelling suggestions", ":typing"),
    ("Pen & Windows Ink", "stylus", ":pen"),
    ("AutoPlay", "usb memory card", ":autoplay"),
    ("USB", "usb notifications", ":usb"),
    ("Cameras", "webcam", ":camera"),
    ("Your Phone", "phone link android iphone mobile", ":mobile-devices"),
    ("Display", "screen resolution brightness scale scaling monitor multiple monitors arrange orientation rotate", ":display"),
    ("Advanced Display", "refresh rate hz hertz monitor", ":display-advanced"),
    ("Graphics", "gpu graphics card performance hardware accelerated scheduling vrr", ":display-advancedgraphics"),
    ("HDR", "high dynamic range color", ":display-hdr"),
    ("Night Light", "blue light warm", ":nightlight"),
    ("Sound", "audio volume output input speakers microphone mic headphones", ":sound"),
    ("Sound Devices", "audio playback recording default device properties", "mmsys.cpl"),
    ("Volume Mixer", "app volume audio per app", ":apps-volume"),
    ("Notifications", "alerts banners do not disturb", ":notifications"),
    ("Focus", "focus assist quiet do not disturb", ":quiethours"),
    ("Power & Battery", "sleep screen timeout battery saver power mode energy", ":powersleep"),
    ("Power Plans", "power options high performance balanced lid button fast startup", "powercfg.cpl"),
    ("Storage", "disk space free up storage sense cleanup temporary files", ":storagesense"),
    ("Disks & Volumes", "partition drive letter format", ":disksandvolumes"),
    ("Disk Management", "partition drive letter format volume", "diskmgmt.msc"),
    ("Disk Cleanup", "free space temporary files clean", "cleanmgr.exe"),
    ("Defragment and Optimize Drives", "defrag trim ssd", "dfrgui.exe"),
    ("Multitasking", "snap windows alt tab virtual desktops", ":multitasking"),
    ("Activation", "product key license windows", ":activation"),
    ("Troubleshoot", "troubleshooter fix problems", ":troubleshoot"),
    ("Recovery", "reset this pc advanced startup go back safe mode bios uefi", ":recovery"),
    ("Create a Restore Point", "system restore protection restore point backup undo", "SystemPropertiesProtection.exe"),
    ("System Restore", "restore point go back undo recover", "rstrui.exe"),
    ("Projecting to This PC", "cast miracast wireless display", ":project"),
    ("Remote Desktop", "rdp remote", ":remotedesktop"),
    ("Clipboard", "clipboard history copy paste sync", ":clipboard"),
    ("About This PC", "about specs specifications system information rename computer name device windows version ram", ":about"),
    ("System Information", "specs hardware msinfo32", "msinfo32.exe"),
    ("DirectX Diagnostics", "dxdiag graphics card directx", "dxdiag.exe"),
    ("Advanced System Settings", "performance options virtual memory page file paging visual effects", "SystemPropertiesAdvanced.exe"),
    ("Performance Options", "visual effects animations virtual memory page file", "SystemPropertiesPerformance.exe"),
    ("Environment Variables", "path variable edit the system environment variables", "SystemPropertiesAdvanced.exe"),
    ("Network & Internet", "network internet connection status", ":network-status"),
    ("Wi-Fi", "wifi wireless network internet known networks", ":network-wifi"),
    ("Ethernet", "wired lan network ip address dns", ":network-ethernet"),
    ("VPN", "virtual private network", ":network-vpn"),
    ("Mobile Hotspot", "tethering share internet", ":network-mobilehotspot"),
    ("Airplane Mode", "flight mode", ":network-airplanemode"),
    ("Proxy", "proxy server", ":network-proxy"),
    ("Data Usage", "metered network", ":datausage"),
    ("Network Connections", "adapter change adapter options ip address dns ipv4", "ncpa.cpl"),
    ("Personalization", "customize theme look", ":personalization"),
    ("Background", "wallpaper desktop background picture slideshow", ":personalization-background"),
    ("Colors", "dark mode light mode accent color colour transparency", ":colors"),
    ("Themes", "theme desktop icons", ":themes"),
    ("Lock Screen", "lock screen screen saver", ":lockscreen"),
    ("Start", "start menu recommended", ":personalization-start"),
    ("Taskbar", "taskbar system tray icons widgets", ":taskbar"),
    ("Fonts", "font install", ":fonts"),
    ("Installed Apps", "uninstall remove programs apps features add", ":appsfeatures"),
    ("Programs and Features", "uninstall programs add remove", "appwiz.cpl"),
    ("Turn Windows Features On or Off", "optional features hyper-v wsl sandbox", "OptionalFeatures.exe"),
    ("Default Apps", "default browser file association open with", ":defaultapps"),
    ("Optional Features", "add feature", ":optionalfeatures"),
    ("Startup Apps", "startup programs launch at login autostart boot", ":startupapps"),
    ("Accounts", "your info profile picture account", ":yourinfo"),
    ("Sign-in Options", "password pin fingerprint face windows hello login", ":signinoptions"),
    ("Email & Accounts", "mail microsoft account", ":emailandaccounts"),
    ("Other Users", "add user family account", ":otherusers"),
    ("Windows Backup", "backup sync onedrive settings", ":backup"),
    ("User Account Control", "uac admin prompts", "UserAccountControlSettings.exe"),
    ("Date & Time", "clock time zone timezone set time", ":dateandtime"),
    ("Language & Region", "language keyboard layout input region country format", ":regionlanguage"),
    ("Speech", "voice recognition", ":speech"),
    ("Game Bar", "xbox game bar overlay gaming", ":gaming-gamebar"),
    ("Captures", "record screen recording clips game dvr", ":gaming-gamedvr"),
    ("Game Mode", "gaming performance", ":gaming-gamemode"),
    ("Game Controllers", "gamepad joystick controller calibrate", "joy.cpl"),
    ("Accessibility", "ease of access", ":easeofaccess"),
    ("Text Size", "bigger text larger font size", ":easeofaccess-display"),
    ("Visual Effects", "animations transparency scrollbars", ":easeofaccess-visualeffects"),
    ("Mouse Pointer and Touch", "cursor size color colour", ":easeofaccess-mousepointer"),
    ("Magnifier", "zoom", ":easeofaccess-magnifier"),
    ("Narrator", "screen reader", ":easeofaccess-narrator"),
    ("Accessibility: Keyboard", "sticky keys filter keys on-screen keyboard print screen", ":easeofaccess-keyboard"),
    ("Privacy & Security", "privacy permissions", ":privacy"),
    ("Microphone Privacy", "mic permission access allow apps", ":privacy-microphone"),
    ("Camera Privacy", "webcam permission access allow apps", ":privacy-webcam"),
    ("Location", "location gps permission", ":privacy-location"),
    ("Windows Security", "defender antivirus virus threat protection scan", ":windowsdefender"),
    ("Windows Firewall", "firewall ports inbound outbound rules", "wf.msc"),
    ("Device Encryption", "bitlocker encrypt", ":deviceencryption"),
    ("For Developers", "developer mode", ":developers"),
    ("Searching Windows", "search index indexing", ":cortana-windowssearch"),
    ("Windows Update", "check for updates update", ":windowsupdate"),
    ("Update History", "installed updates uninstall update", ":windowsupdate-history"),
    ("Advanced Update Options", "pause updates active hours", ":windowsupdate-options"),
    ("Device Manager", "drivers driver hardware devices", "devmgmt.msc"),
    ("Services", "service background", "services.msc"),
    ("Task Scheduler", "scheduled tasks", "taskschd.msc"),
    ("Event Viewer", "logs errors crash", "eventvwr.msc"),
    ("Computer Management", "manage", "compmgmt.msc"),
    ("Resource Monitor", "cpu memory disk network usage", "resmon.exe"),
    ("System Configuration", "msconfig boot safe mode", "msconfig.exe"),
    ("Registry Editor", "regedit", "..\\regedit.exe"),
    ("Control Panel", "settings classic", "control.exe"),
];

/// The pages for what was typed, best first, each with how well it fits, in the same numbers as apps get
pub fn find(wanted: &str) -> Vec<(u32, usize)> {
    let words: Vec<String> = wanted.to_lowercase().split_whitespace().filter(|w| !["settings", "setting", "windows", "change", "the", "my", "a", "to", "turn", "on", "off", "open", "and", "for"].contains(w)).map(plain).collect();
    let whole = words.join(" ");
    if whole.chars().count() < 3 {
        return Vec::new();
    }
    let typed = plain(wanted);
    let mut all: Vec<(u32, usize)> = PAGES.iter().enumerate().filter_map(|(i, (name, more, _))| Some((fit(&plain(name), &plain(more), &words, &whole, &typed)?, i))).collect();
    all.sort_by_key(|a| (u32::MAX - a.0, a.1));
    all.truncate(4);
    all
}

/// "Wi-Fi" is typed as wifi, and "&" not at all
fn plain(s: &str) -> String {
    s.to_lowercase().replace('-', "").replace(['&', ':'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fit(name: &str, more: &str, words: &[String], whole: &str, typed: &str) -> Option<u32> {
    if name == whole || name == typed {
        return Some(115);
    }
    if name.starts_with(whole) || name.starts_with(typed) {
        return Some(95);
    }
    let any = |all: &str, w: &str| all.split(' ').any(|n| n.starts_with(w));
    if words.iter().all(|w| any(name, w)) {
        return Some(78);
    }
    if format!(" {more} ").contains(&format!(" {whole} ")) {
        return Some(76);
    }
    words.iter().all(|w| any(name, w) || any(more, w)).then_some(58)
}

/// What opens a page
pub fn path(n: usize) -> String {
    match PAGES[n].2.strip_prefix(':') {
        Some(page) => format!("ms-settings:{page}"),
        None => format!("{}\\System32\\{}", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()), PAGES[n].2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_pages() {
        for (typed, name) in [
            ("bluetooth", "Bluetooth & Devices"),
            ("blue", "Bluetooth & Devices"),
            ("restore point", "Create a Restore Point"),
            ("create a restore point", "Create a Restore Point"),
            ("wifi", "Wi-Fi"),
            ("wi-fi settings", "Wi-Fi"),
            ("dark mode", "Colors"),
            ("resolution", "Display"),
            ("refresh rate", "Advanced Display"),
            ("uninstall", "Installed Apps"),
            ("windows update", "Windows Update"),
            ("windows sec", "Windows Security"),
            ("turn on bluetooth", "Bluetooth & Devices"),
            ("environment var", "Environment Variables"),
            ("default browser", "Default Apps"),
            ("vpn", "VPN"),
            ("sound settings", "Sound"),
            ("device manager", "Device Manager"),
        ] {
            assert_eq!(find(typed).first().map(|f| PAGES[f.1].0), Some(name), "{typed}: {:?}", find(typed).iter().map(|f| PAGES[f.1].0).collect::<Vec<_>>());
        }
        for none in ["", "a", "wi", "settings", "spotify", "valorant", "zzz"] {
            assert!(find(none).is_empty(), "{none}");
        }
        assert!(find("s".repeat(3).as_str()).len() <= 4);
    }

    #[cfg(windows)]
    #[test]
    fn programs_are_there() {
        // A server lacks some of them
        let gone: Vec<&str> = (0..PAGES.len()).filter(|n| !PAGES[*n].2.starts_with(':') && !std::path::Path::new(&path(*n)).exists()).map(|n| PAGES[n].0).collect();
        assert!(gone.len() < 4, "{gone:?}");
        println!("not here: {gone:?}");
    }
}
