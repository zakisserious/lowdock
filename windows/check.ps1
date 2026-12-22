# Runs the dock on a real desktop, uses it with the mouse and the keyboard, and takes pictures
$ErrorActionPreference = "Stop"
Start-Transcript "$pwd/results.txt" | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
    public struct R { public int L, T, Rt, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public static void Click(bool right) { mouse_event(right ? 8u : 2u, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(right ? 16u : 4u, 0, 0, 0, UIntPtr.Zero); }
    public static void Key(byte k) { keybd_event(k, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(30); keybd_event(k, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(50); }
}
"@
[void][W]::SetProcessDPIAware()
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$explorer = (Get-Process explorer | Select-Object -First 1).Id
$script:bad = @()

function Wait-A($s) { $n = [int]($s * 10); for ($i = 0; $i -lt $n; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 } }
function Picture($name) {
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
    $i.Save("$pwd/$name.png")
}
function Expect($what, $ok) { if ($ok) { "ok    $what" } else { "WRONG $what"; $script:bad += $what } }
function Taskbar-Shown {
    $h = [IntPtr]::Zero
    while (($h = [W]::FindWindowEx([IntPtr]::Zero, $h, "Shell_TrayWnd", $null)) -ne [IntPtr]::Zero) {
        $id = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$id)
        if ($id -eq $explorer) { return [W]::IsWindowVisible($h) }
    }
    return $false
}

$files = "$env:TEMP/lowdock-folder"
New-Item -ItemType Directory -Force $files | Out-Null
"Trip plan", "Packing list", "Recipes", "Budget" | ForEach-Object { "hello" | Set-Content "$files/$_.txt" }
$art = New-Object System.Drawing.Bitmap 400, 260
$gr = [System.Drawing.Graphics]::FromImage($art); $gr.Clear([System.Drawing.Color]::MediumSlateBlue); $gr.FillEllipse([System.Drawing.Brushes]::Gold, 120, 50, 160, 160); $art.Save("$files/Sunset.png")

New-Item -ItemType Directory -Force "$env:APPDATA/lowdock" | Out-Null
$settings = "$env:APPDATA/lowdock/dock.json"
@{
    pinned = @(
        @{ name = "File Explorer"; path = "C:\Windows\explorer.exe" }, @{ name = "Notepad"; path = "C:\Windows\System32\notepad.exe" },
        @{ name = "Command Prompt"; path = "C:\Windows\System32\cmd.exe" }, @{ name = "Registry Editor"; path = "C:\Windows\regedit.exe" })
    folders = @($files)
    # The terminal this runs in, so that icons are where they are expected
    ignored = @(Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Path } | ForEach-Object { $_.Path.ToLower() } | Select-Object -Unique)
} | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings

# Nothing else on the screen
Get-Process | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { [void][W]::ShowWindow($_.MainWindowHandle, 6) }
$tray = New-Object System.Windows.Forms.NotifyIcon
$tray.Icon = [System.Drawing.SystemIcons]::Information; $tray.Text = "A test program"; $tray.Visible = $true
$script:clicked = $false; $tray.add_MouseClick({ $script:clicked = $true })

Expect "the taskbar is there to begin with" (Taskbar-Shown)
$dock = Start-Process target/release/lowdock.exe -PassThru
Wait-A 5
if ($dock.HasExited) { throw "It stopped by itself: $($dock.ExitCode)" }
Expect "the taskbar has stepped aside" (-not (Taskbar-Shown))
Picture "1-rest"

# Icons are 62 apart: four apps, a divider, search, the folder and the bin
$y = $b.Height - 42
$mid = [int]($b.Width / 2)
$row = 7 * 62 + 17
$left = $mid - $row / 2
function Icon($n) { [int]($left + $n * 62 + 31 + $(if ($n -ge 4) { 17 } else { 0 })) }
function At($x, $y) { [void][W]::SetCursorPos($x, $y); Wait-A 0.4 }

Start-Process notepad; Wait-A 2
Get-Process notepad | ForEach-Object { [void][W]::ShowWindow($_.MainWindowHandle, 9) }
Wait-A 1
At (Icon 1) ($b.Height - 1); At (Icon 1) $y; Wait-A 1.2
Picture "2-preview"
[W]::Click($true); Wait-A 0.8
Picture "3-menu"
At 20 200; Wait-A 1
Get-Process notepad | Stop-Process; Wait-A 1

At (Icon 5) $y; [W]::Click($false); Wait-A 1
Picture "4-folder"
At 20 200; Wait-A 1

# Typing with the pointer on the dock
At (Icon 0) $y; Wait-A 0.5
[W]::Key(0x52); Wait-A 0.8; [W]::Key(0x45); [W]::Key(0x47); Wait-A 0.8
Picture "5-typed"
[W]::Key(0x1B); [W]::Key(0x1B); Wait-A 0.5
At 20 200; Wait-A 1

# The divider's menu, then the settings
$divider = [int]($left + 4 * 62 + 8)
At $divider $y; [W]::Click($true); Wait-A 0.8
Picture "6-dock-menu"
At 489 495; [W]::Click($false); Wait-A 1.5
Picture "6-settings"
At 500 400; [W]::mouse_event(0x800, 0, 0, [uint32]::MaxValue - 1199, [UIntPtr]::Zero); Wait-A 0.6
Picture "6-settings-end"
[W]::Key(0x1B); Wait-A 0.5
At 20 200; Wait-A 1

# The tray: the first icon of the bar in the corner
$corner = [W]::FindWindow("lowdock-status", "lowdock clock")
Expect "the clock is showing" ([W]::IsWindowVisible($corner))
$r = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$r)
At ($r.Rt - 60) ($r.B - 24)
Picture "7-clock"
# Ours is the last tray icon, before the network and the sound
for ($x = $r.Rt - 230; $x -gt $r.L -and -not $script:clicked; $x -= 14) { At $x ($r.B - 24); if ($x -gt $r.Rt - 260) { Picture "8-tray" }; [W]::Click($false); Wait-A 0.4 }
Expect "a tray icon can be clicked" $script:clicked
[W]::Key(0x1B); At 20 200; Wait-A 1

# On the left, always out
Stop-Process $dock; Wait-A 2
Expect "the taskbar is back after a crash" (Taskbar-Shown)
$j = Get-Content $settings | ConvertFrom-Json
$j | Add-Member -Force position "left"; $j | Add-Member -Force autoHide $false
$j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$dock = Start-Process target/release/lowdock.exe -PassThru
Wait-A 4
At 40 ([int]($b.Height / 2) - 60); [W]::Click($true); Wait-A 0.8
Picture "9-left"
At 500 100; Wait-A 1

$dock.Refresh()
if ($dock.HasExited) { throw "It stopped while in use: $($dock.ExitCode)" }
"Memory: {0:N0} MB, CPU: {1:N1} s" -f ($dock.WorkingSet64 / 1MB), $dock.TotalProcessorTime.TotalSeconds
[void]$dock.CloseMainWindow(); Stop-Process $dock -ErrorAction SilentlyContinue; Wait-A 2
Expect "the taskbar is back at the end" (Taskbar-Shown)
$tray.Dispose()
Stop-Transcript | Out-Null
if ($script:bad) { throw "Wrong: $($script:bad -join '; ')" }
