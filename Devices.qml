import QtQuick
import Quickshell.Bluetooth

// Says when something connects over Bluetooth
Item {
    id: devices

    signal arrived(name: string, charge: int)

    property var known: Bluetooth.devices.values.filter(d => d.connected)
    property var told: []
    property bool first: true

    // How full it is comes a moment later
    onKnownChanged: wait.restart()

    Timer {
        id: wait

        interval: 1200
        running: true
        onTriggered: {
            const fresh = devices.known.filter(d => !devices.told.includes(d.address));
            devices.told = devices.known.map(d => d.address);
            if (!devices.first)
                for (const d of fresh)
                    devices.arrived(d.name, d.batteryAvailable ? Math.round(d.battery * 100) : -1);
            devices.first = false;
        }
    }
}
