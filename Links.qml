import QtQuick
import Quickshell.Bluetooth
import Quickshell.Networking

// The network and Bluetooth, for the bar in the corner. On its own, so that the bar still works where these can't be
// asked about.
QtObject {
    id: links

    readonly property bool known: Networking.backend !== NetworkBackendType.None
    readonly property var cable: Networking.devices.values.find(d => d.type === DeviceType.Wired && d.connected) ?? null
    readonly property var radio: Networking.devices.values.find(d => d.type === DeviceType.Wifi && d.connected) ?? null
    readonly property var wifi: radio?.networks.values.find(n => n.connected) ?? null
    readonly property real strength: wifi?.signalStrength ?? 1
    readonly property bool hasWifi: Networking.devices.values.some(d => d.type === DeviceType.Wifi)
    readonly property bool wifiOn: Networking.wifiEnabled
    readonly property string name: cable ? "Ethernet" : radio ? wifi?.name || "Wi-Fi" : "Not connected"

    readonly property bool hasBluetooth: Bluetooth.defaultAdapter !== null
    readonly property bool bluetooth: Bluetooth.defaultAdapter?.enabled ?? false
    readonly property var paired: bluetooth ? Bluetooth.devices.values.filter(d => d.connected) : []
    readonly property string pairedNames: paired.length ? paired.map(d => d.batteryAvailable ? `${d.name} ${Math.round(d.battery * 100)}%` : d.name).join(", ") : "Bluetooth, nothing connected"

    function toggleWifi(): void {
        Networking.wifiEnabled = !Networking.wifiEnabled;
    }

    function toggleBluetooth(): void {
        Bluetooth.defaultAdapter.enabled = !Bluetooth.defaultAdapter.enabled;
    }
}
