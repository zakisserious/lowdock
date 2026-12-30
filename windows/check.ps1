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
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, out R r, uint f);
    public static string Room() { R r; SystemParametersInfo(0x30, 0, out r, 0); return "room for windows down to " + r.B; }
    public struct P { public int X, Y; }
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
    public static string Name(IntPtr h) { var s = new System.Text.StringBuilder(200); GetClassName(h, s, 200); uint pid; GetWindowThreadProcessId(h, out pid); R r; GetWindowRect(h, out r);
        string p = "?"; try { p = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch { }
        return s + " of " + p + " " + r.L + "," + r.T + "-" + r.Rt + "," + r.B + " style " + GetWindowLongPtr(h, -20).ToInt64().ToString("x"); }
    public static IntPtr Under(int x, int y) { P p; p.X = x; p.Y = y; return WindowFromPoint(p); }
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
    public static bool Seen(IntPtr h) { uint k, f; byte a; if (!IsWindowVisible(h)) return false; return !(GetLayeredWindowAttributes(h, out k, out a, out f) && (f & 2) != 0 && a == 0); }
    public static void Click(bool right) { mouse_event(right ? 8u : 2u, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(right ? 16u : 4u, 0, 0, 0, UIntPtr.Zero); }
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool draw);
    public static void Middle() { mouse_event(32u, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(64u, 0, 0, 0, UIntPtr.Zero); }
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
function Real-Taskbar {
    $h = [IntPtr]::Zero
    while (($h = [W]::FindWindowEx([IntPtr]::Zero, $h, "Shell_TrayWnd", $null)) -ne [IntPtr]::Zero) {
        $id = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$id)
        if ($id -eq $explorer) { return $h }
    }
    return [IntPtr]::Zero
}
function Taskbar-Shown { [W]::Seen((Real-Taskbar)) }
# Looks as often as it can, as a flash is what a person would see
function Taskbar-Flashes($seconds) { $h = Real-Taskbar; $n = 0; $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if ([W]::Seen($h)) { $n++ }; [System.Windows.Forms.Application]::DoEvents() }; $n }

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
    askedLogin = $true # the question has a part of its own below
    updates = $false # a newer version would add a row to the menus
    effects = "full" # by itself it would choose light on some of GitHub's machines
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
[W]::Key(0x5B); $n = Taskbar-Flashes 3; Picture "1-start"; [W]::Key(0x1B); $n += Taskbar-Flashes 1.5
Expect "the taskbar doesn't show when Start opens ($n)" ($n -eq 0)
$n = 0; 1..5 | ForEach-Object { [void][W]::ShowWindow((Real-Taskbar), 5); $n += Taskbar-Flashes 0.4 }
Expect "the taskbar can't be brought back by force ($n)" ($n -eq 0)

# Icons are 62 apart: Start, four apps, a divider, search, the folder and the bin. Counted from the first app
$y = $b.Height - 42
$mid = [int]($b.Width / 2)
$row = 8 * 62 + 17
$left = $mid - $row / 2
function Icon($n) { [int]($left + ($n + 1) * 62 + 31 + $(if ($n -ge 4) { 17 } else { 0 })) }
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

# A timer, a conversion, and asking twice
function Send-Text($t) { foreach ($c in $t.ToUpper().ToCharArray()) { [W]::Key([byte][int]$c) } }
At (Icon 0) $y; Wait-A 0.5; Send-Text "TIMER 5"; Wait-A 0.6; [W]::Key(0x0D); Wait-A 1
At (Icon 0) $y; Wait-A 0.5; Send-Text "10 KM IN MILES"; Wait-A 0.6
Picture "5-convert"
[W]::Key(0x1B); Wait-A 0.2; Send-Text "RESTART"; Wait-A 0.4; [W]::Key(0x0D); Wait-A 0.6
Picture "5-restart"
[W]::Key(0x1B); [W]::Key(0x1B); Wait-A 0.5; At 20 200; Wait-A 1
Picture "5-timer"

# The divider's menu, then the settings
# The timer started above has made the dock an icon wider, half of that to the left
$divider = [int]($left - 31 + 5 * 62 + 8)
At $divider $y; [W]::Click($true); Wait-A 0.8
Picture "6-dock-menu"
At 489 327; [W]::Click($false); Wait-A 3
Picture "6-task-manager"
$up = Get-Process Taskmgr -ErrorAction SilentlyContinue
Expect "the menu opens Task Manager" ($null -ne $up)
$up | Stop-Process -Force -ErrorAction SilentlyContinue; Wait-A 1
At $divider $y; [W]::Click($true); Wait-A 0.8
At 489 495; [W]::Click($false); Wait-A 1.5
Picture "6-settings"
At 500 400; [W]::mouse_event(0x800, 0, 0, [uint32]::MaxValue - 1199, [UIntPtr]::Zero); Wait-A 0.6
Picture "6-settings-end"
[W]::Key(0x1B); Wait-A 0.5
At 20 200; Wait-A 1

# The tray: the first icon of the bar in the corner
$corner = [W]::FindWindow("lowdock-status", "lowdock clock")
Expect "the clock is showing" ([W]::IsWindowVisible($corner))
# More programs make the dock wider, until the clock has to make way, before the pointer gets there
$q = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$q)
$more = "charmap", "mspaint", "winver" | ForEach-Object { Start-Process $_ -PassThru -ErrorAction SilentlyContinue }; Wait-A 3
$r = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$r)
Picture "7-wide"
Expect "the clock makes way for a wider dock ($($q.B) then $($r.B))" ($r.B -lt $b.Height - 40)
$r = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$r)
At ($r.Rt - 60) ($r.B - 46)
$q = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$q)
Expect "the clock stays put when the pointer gets there ($($r.B) then $($q.B))" ($r.B -eq $q.B)
Picture "7-clock"
# The arrow opens a drawer with the tray icons, which makes the window taller
$tall = $r.B - $r.T
for ($x = $r.Rt - 215; $x -lt $r.Rt - 150; $x += 12) {
    At $x ($r.B - 46); $over = [W]::Name([W]::Under($x, ($r.B - 46))); [W]::Click($false); Wait-A 0.6
    $c = [System.Windows.Forms.Cursor]::Position
    "arrow: over $over, in front $([W]::Name([W]::GetForegroundWindow())), pointer $($c.X),$($c.Y), wanted $x,$($r.B - 46)"
    $q = New-Object W+R; [void][W]::GetWindowRect($corner, [ref]$q)
    "arrow: click at $($r.Rt - $x) from the right, $tall -> $($q.B - $q.T)"
    if ($q.B - $q.T -gt $tall) { break }
}
Expect "the arrow opens the tray" ($q.B - $q.T -gt $tall)
# Every press counts, not just most of them. It ends open, as it began.
$missed = 0
1..12 | ForEach-Object {
    $was = $q.B - $q.T; [W]::Click($false); Wait-A 0.5
    [void][W]::GetWindowRect($corner, [ref]$q); if ($q.B - $q.T -eq $was) { $missed++ }
}
Expect "the arrow answers every press (missed $missed)" ($missed -eq 0)
Picture "8-tray"
for ($k = 0; $k -lt 12 -and -not $script:clicked; $k++) { [W]::Key(0x1B); At ($q.Rt - 48 - 36 * [math]::Floor($k / 2)) ($q.B - 124); [W]::Click($false); Wait-A 0.4 }
Expect "a tray icon can be clicked" $script:clicked
[W]::Key(0x1B); At 20 200; Wait-A 1

$more | Stop-Process -ErrorAction SilentlyContinue

# On the left, always out
Stop-Process $dock; Wait-A 2
Expect "the taskbar is back after a crash" (Taskbar-Shown)
# Ended along with all it has started, as Task Manager can
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 4
$away = -not (Taskbar-Shown); taskkill /F /T /PID $dock.Id | Out-Null; Wait-A 3
Expect "and after all of it was ended at once" ($away -and (Taskbar-Shown))

# A maximised window fills the screen now that the taskbar is away, and isn't a fullscreen one
function Dock-At($x, $y) { $d = [W]::FindWindow("lowdock", "lowdock"); [W]::IsWindowVisible($d) -and [W]::Under($x, $y) -eq $d }
function Maximised { Start-Process notepad; Wait-A 2; Get-Process notepad | ForEach-Object { [void][W]::ShowWindow($_.MainWindowHandle, 3) }; Wait-A 1.5 }
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3; Maximised
Expect "the dock hides from a maximised window" (-not (Dock-At (Icon 1) $y))
At (Icon 1) ($b.Height - 1); Wait-A 0.6
Expect "the edge brings it over a maximised window" (Dock-At (Icon 1) $y)
At 20 200; Wait-A 1; Get-Process notepad | Stop-Process; Stop-Process $dock; Wait-A 1.5
$j = Get-Content $settings | ConvertFrom-Json
$j | Add-Member -Force autoHide $false; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3; Maximised
$n = New-Object W+R; [void][W]::GetWindowRect((Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle, [ref]$n)
Expect "a maximised window has the whole screen with hiding off ($($n.B) of $($b.Height))" ($n.B -ge $b.Height)
Expect "the dock stays over it" (Dock-At (Icon 1) $y)
$dead = @(($b.Height - 80), ($b.Height - 60), ($b.Height - 20), ($b.Height - 10), ($b.Height - 4), ($b.Height - 1)) | Where-Object { -not (Dock-At (Icon 1) $_) }
Expect "all of it can be touched, down to the edge (dead: $dead)" (-not $dead)
Picture "9-maximised"
Get-Process notepad | Stop-Process; Stop-Process $dock; Wait-A 1.5

$j = Get-Content $settings | ConvertFrom-Json
$j | Add-Member -Force position "left"; $j | Add-Member -Force autoHide $false
$j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$before = [System.Windows.Forms.SystemInformation]::WorkingArea.Width
$dock = Start-Process target/release/lowdock.exe -PassThru
Wait-A 4
Expect "windows keep all their room with hiding off" ([System.Windows.Forms.SystemInformation]::WorkingArea.Width -ge $before)
At 40 ([int]($b.Height / 2) - 60); [W]::Click($true); Wait-A 0.8
Picture "9-left"
At 500 100; Wait-A 1

$dock.Refresh()
if ($dock.HasExited) { throw "It stopped while in use: $($dock.ExitCode)" }
"Memory: {0:N0} MB, CPU: {1:N1} s" -f ($dock.WorkingSet64 / 1MB), $dock.TotalProcessorTime.TotalSeconds
[void]$dock.CloseMainWindow(); Stop-Process $dock -ErrorAction SilentlyContinue; Wait-A 2
Expect "the taskbar is back at the end" (Taskbar-Shown)

# Used as a person would: hiding switched from the menu, the edge chosen in the settings while it runs, and
# apps clicked with a maximised window behind. Also with many apps, and as on a screen set to 150%.
function Box {
    $l = Get-Content "$env:APPDATA/lowdock/log.txt" | Where-Object { $_ -notmatch "^slow: " } | Select-Object -Last 1
    if ($l -notmatch 'dock (\d+)x(\d+) at (-?\d+),(-?\d+), icons (\d+)') { throw "no log: $l" }
    [pscustomobject]@{ W = [int]$Matches[1]; H = [int]$Matches[2]; X = [int]$Matches[3]; Y = [int]$Matches[4]; Icon = [int]$Matches[5]; Line = $l }
}
function Spot($n) { # the middle of an app's icon at rest, after Start
    $k = Box; $along = [int](8 * $s + ($k.Icon + 10 * $s) * ($n + 1.5))
    if ($k.W -gt $k.H) { ($k.X + $along), ($k.Y + [int]($k.H / 2)) } else { ($k.X + [int]($k.W / 2)), ($k.Y + $along) }
}
function Press-App($n) { $p = Spot $n; At $p[0] $p[1]; [W]::Click($false); Wait-A 1 }
function Front { $id = 0; [void][W]::GetWindowThreadProcessId([W]::GetForegroundWindow(), [ref]$id); (Get-Process -Id $id).ProcessName }
function Away { At ([int]($b.Width / 2)) ([int]($b.Height / 3)); Wait-A 0.6 }
$apps = "explorer.exe", "System32\notepad.exe", "System32\cmd.exe", "regedit.exe", "System32\charmap.exe", "System32\mspaint.exe", "System32\msinfo32.exe", "System32\dxdiag.exe", "System32\cleanmgr.exe", "System32\Taskmgr.exe", "System32\perfmon.exe", "System32\mmc.exe"
foreach ($s in 1.0, 1.5) {
    $env:LOWDOCK_SCALE = "$s"
    $j = Get-Content $settings | ConvertFrom-Json
    $j | Add-Member -Force position "bottom"; $j | Add-Member -Force autoHide $true
    $j | Add-Member -Force pinned @($apps | ForEach-Object { @{ name = (Split-Path $_ -LeafBase); path = "C:\Windows\$_" } })
    $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
    $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3
    Start-Process regedit; Wait-A 1.5; Start-Process notepad; Wait-A 2
    # Notepad last, so that it's in front: a click on the app in front puts it away
    foreach ($p in "regedit", "notepad") { Get-Process $p | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { [void][W]::ShowWindow($_.MainWindowHandle, 3) } }; Wait-A 1
    foreach ($edge in "bottom", "left", "right") {
        foreach ($hide in $true, $false) {
            # Edited in the file for the edge, and switched in the settings for hiding where the panel can be reached
            $j = Get-Content $settings | ConvertFrom-Json; $j.position = $edge; $j.autoHide = $hide
            $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings; Wait-A 2.2; Away
            $what = "$edge, hiding $(if ($hide) { 'on' } else { 'off' }), $($s * 100)%"
            $k = Box
            Expect "it fits the screen ($what)" ($k.X -ge 0 -and $k.Y -ge 0 -and $k.X + $k.W -le $b.Width -and $k.Y + $k.H -le $b.Height)
            foreach ($go in @(3, "regedit"), @(1, "notepad"), @(3, "regedit"), @(1, "notepad")) {
                if ($hide) { if ($edge -eq "bottom") { At ([int]($b.Width / 2)) ($b.Height - 1) } elseif ($edge -eq "left") { At 0 ([int]($b.Height / 2)) } else { At ($b.Width - 1) ([int]($b.Height / 2)) }; Wait-A 0.7 }
                $p = Spot $go[0]
                $there = Dock-At $p[0] $p[1]
                Press-App $go[0]; $f = Front
                Expect "clicking $($go[1]) goes to it ($what)" ($there -and $f -eq $go[1])
                if (-not $there -or $f -ne $go[1]) { "use: there $there, front $f, at $($p -join ','), over $([W]::Name([W]::Under($p[0], $p[1])))"; "use: $((Box).Line)" }
                Away
            }
            if ($edge -eq "bottom" -and -not $hide) {
                Press-App 1; Expect "another click puts notepad away ($what)" ((Front) -ne "notepad"); Away
                Press-App 1; Expect "and one more brings it back ($what)" ((Front) -eq "notepad"); Away
            }
            if ($hide) { if ($edge -eq "bottom") { At ([int]($b.Width / 2)) ($b.Height - 1) } elseif ($edge -eq "left") { At 0 ([int]($b.Height / 2)) } else { At ($b.Width - 1) ([int]($b.Height / 2)) }; Wait-A 0.7 }
            $p = Spot 3; At $p[0] $p[1]; Wait-A 1.4; Picture "u-$edge-$hide-$s"
            [W]::Click($true); Wait-A 0.7; Picture "u-$edge-$hide-$s-menu"; [W]::Key(0x1B); Away
        }
    }
    # The same switches by hand. The dock is out, at the right
    foreach ($q in @("left", 240), @("bottom", 372), @("right", 504)) {
        if (-not [W]::IsWindowVisible([W]::FindWindow("lowdock-settings", "Dock Settings"))) {
            $j = Get-Content $settings | ConvertFrom-Json; $j.position = "bottom"; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings; Wait-A 2.2
            $k = Box; At ([int]($k.X + 16 * $s + 13 * ($k.Icon + 10 * $s))) ([int]($k.Y + $k.H / 2)); [W]::Click($true); Wait-A 0.8; Picture "u-hand-menu-$s"
            $r = New-Object W+R; $d = [W]::FindWindow("lowdock", "lowdock"); [void][W]::GetWindowRect($d, [ref]$r)
            $x = [int]($k.X + 16 * $s + 13 * ($k.Icon + 10 * $s))
            foreach ($up in $(if ($s -eq 1) { 188 } else { 170 }), 180, 175, 192) { At $x ([int]($k.Y - $up * $s)); [W]::Click($false); Wait-A 0.7; if ([W]::IsWindowVisible([W]::FindWindow("lowdock-settings", "Dock Settings"))) { "use: settings opened $up above"; break }; [W]::Key(0x1B); Wait-A 0.4; At $x ([int]($k.Y + $k.H / 2)); [W]::Click($true); Wait-A 0.6 }
        }
        $r = New-Object W+R; [void][W]::GetWindowRect([W]::FindWindow("lowdock-settings", "Dock Settings"), [ref]$r)
        # The Dock page, then the side and the three ways it stays when windows are open
        At ([int]($r.L + 80 * $s)) ([int]($r.T + 114 * $s)); [W]::Click($false); Wait-A 0.5
        At ([int]($r.L + $q[1] * $s)) ([int]($r.T + 58 * $s)); [W]::Click($false); Wait-A 1
        Expect "the settings move it to the $($q[0]) ($($s * 100)%)" ((Box).Line.StartsWith($q[0]))
        At ([int]($r.L + 372 * $s)) ([int]($r.T + 122 * $s)); [W]::Click($false); Wait-A 1
        foreach ($n in 1, 2) { # hiding on, and off again
            $was = (Get-Content $settings | ConvertFrom-Json).autoHide
            $bx = if ($was) { 372 } else { 240 }
            At ([int]($r.L + $bx * $s)) ([int]($r.T + 122 * $s)); [W]::Click($false); Wait-A 1
            Expect "the settings switch hiding ($($q[0]), $($s * 100)%)" ((Get-Content $settings | ConvertFrom-Json).autoHide -ne $was)
        }
    }
    Picture "u-hand-$s"
    [W]::Key(0x1B); Wait-A 0.6; Away
    $p = Spot 3; $there = Dock-At $p[0] $p[1]; Press-App 3
    Expect "it can still be used after all that ($($s * 100)%)" ($there -and (Front) -eq "regedit")
    "use: $((Box).Line)"
    Get-Process notepad, regedit -ErrorAction SilentlyContinue | Stop-Process; Stop-Process $dock; Wait-A 1.5
}
Get-Content "$env:APPDATA/lowdock/log.txt" | Where-Object { $_ -match "^slow: " } | ForEach-Object { "waited: $_" }
Copy-Item "$env:APPDATA/lowdock/log.txt" "$pwd/use-log.png" # so that it is kept with the pictures
Remove-Item Env:LOWDOCK_SCALE

# Files are found by typing, and a window is closed from its picture
$docs = [Environment]::GetFolderPath("MyDocuments"); New-Item -ItemType Directory -Force "$docs/deep" | Out-Null
"hello" | Set-Content "$docs/deep/zebra notes & more.txt"
$j = Get-Content $settings | ConvertFrom-Json; $j.position = "bottom"; $j.autoHide = $false; $j | Add-Member -Force searchFiles $true
$j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3
function Titles { (Get-Process notepad -ErrorAction SilentlyContinue).MainWindowTitle -join "|" }
# C: stands in for a USB stick. After it are only the bin and the edge
$w0 = (Box).W; $env:LOWDOCK_DRIVE = "C:\"; Stop-Process $dock; Wait-A 1.5
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 4; Remove-Item Env:LOWDOCK_DRIVE; Away
$k = Box; Expect "a drive that is put in shows on the dock ($w0 then $($k.W))" ($k.W -gt $w0 -or $k.Icon -lt 52)
At ([int]($k.X + $k.W - 8 - 1.5 * ($k.Icon + 10))) ([int]($k.Y + $k.H / 2)); Wait-A 0.8; Picture "f-drive"; [W]::Click($true); Wait-A 0.8; Picture "f-drive-menu"; [W]::Click($true); Wait-A 0.4; Away
$p = Spot 0; At $p[0] $p[1]; Wait-A 0.6; Send-Text "ZEBRA"; Wait-A 1.5; Picture "f-files"
[W]::Key(0x0D); Wait-A 3; "files: $(Titles)"
Expect "typing finds a file and Enter opens it" ((Titles) -match "zebra notes & more")
Away
$p = Spot 1; At $p[0] $p[1]; Wait-A 1.5; Picture "f-preview"
At $p[0] ([int]((Box).Y - 100)); Wait-A 0.6; Picture "f-preview-over"; [W]::Middle(); Wait-A 1.5
Expect "the middle button on a picture closes the window" (-not (Get-Process notepad -ErrorAction SilentlyContinue))
Away
$j = Get-Content $settings | ConvertFrom-Json; $j.searchFiles = $false; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings; Wait-A 2.2
$p = Spot 0; At $p[0] $p[1]; Wait-A 0.6; Send-Text "ZEBRA"; Wait-A 1.2; Picture "f-files-off"; [W]::Key(0x1B); [W]::Key(0x1B); Wait-A 0.5
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process; Stop-Process $dock; Wait-A 1.5; Remove-Item -Recurse "$docs/deep"

# Fullscreen: the dock goes, a touch of the edge isn't enough, and holding the pointer there is
foreach ($hide in $true, $false) {
    $j = Get-Content $settings | ConvertFrom-Json; $j.position = "bottom"; $j.autoHide = $hide; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
    $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3
    $film = New-Object System.Windows.Forms.Form -Property @{ FormBorderStyle = "None"; StartPosition = "Manual"; Bounds = $b; BackColor = "DarkGreen"; TopMost = $true; Text = "film" }
    $film.Show(); $film.Activate(); Away; Wait-A 1.5
    $mx = [int]($b.Width / 2); $what = "hiding $(if ($hide) { 'on' } else { 'off' })"
    function Out { [W]::IsWindowVisible([W]::FindWindow("lowdock", "lowdock")) -and (Dock-At $mx ($b.Height - 30)) }
    Expect "the dock goes when something is fullscreen ($what)" (-not (Out))
    [void][W]::SetCursorPos($mx, $b.Height - 1); Wait-A 0.2; Away
    Expect "a touch of the edge doesn't bring it ($what)" (-not (Out))
    [void][W]::SetCursorPos($mx, $b.Height - 1); Wait-A 1.3; Picture "e-held-$hide"; Expect "holding the pointer there does ($what)" (Out)
    [void][W]::SetCursorPos($mx, $b.Height - 30); Wait-A 1; Expect "it stays while it's used ($what)" (Out)
    Away; Wait-A 0.8; Expect "and goes again ($what)" (-not (Out)); Picture "e-gone-$hide"
    "fullscreen: $((Box).Line)"
    $film.Close(); $film.Dispose(); Wait-A 1.5
    if (-not $hide) { Expect "it's back when that ends ($what)" (Out) }
    Stop-Process $dock; Wait-A 1.5
}

# What plays is paused from the preview of its window, and so are the next and the one before. A window of
# Windows PowerShell stands in for a music player: it has a list of three, and writes down what it is doing.
$tune = "$env:TEMP/tune.wav"; $said = "$env:TEMP/player.txt"
$sound = New-Object byte[] (8000 * 90); for ($i = 0; $i -lt $sound.Length; $i++) { $sound[$i] = 128 + 6 * [math]::Sign([math]::Sin($i * 0.35)) }
$w = New-Object IO.BinaryWriter ([IO.File]::Create($tune)); $w.Write([Text.Encoding]::ASCII.GetBytes("RIFF")); $w.Write([int](36 + $sound.Length)); $w.Write([Text.Encoding]::ASCII.GetBytes("WAVEfmt "))
$w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]8000); $w.Write([int16]1); $w.Write([int16]8); $w.Write([Text.Encoding]::ASCII.GetBytes("data")); $w.Write([int]$sound.Length); $w.Write($sound); $w.Close()
@'
Add-Type -AssemblyName System.Windows.Forms
foreach ($t in "MediaPlayer", "MediaPlaybackList", "MediaPlaybackItem") { $null = Invoke-Expression "[Windows.Media.Playback.$t, Windows.Media, ContentType = WindowsRuntime]" }
$null = [Windows.Media.Core.MediaSource, Windows.Media, ContentType = WindowsRuntime]
$list = New-Object Windows.Media.Playback.MediaPlaybackList
$add = [Collections.Generic.ICollection[Windows.Media.Playback.MediaPlaybackItem]].GetMethod("Add")
foreach ($n in "One", "Two", "Three") {
    $i = New-Object Windows.Media.Playback.MediaPlaybackItem ([Windows.Media.Core.MediaSource]::CreateFromUri([Uri]("file:///" + "$env:TEMP/tune.wav".Replace("\", "/"))))
    $p = $i.GetDisplayProperties(); $p.Type = "Music"; $p.MusicProperties.Title = "Song $n"; $p.MusicProperties.Artist = "Nobody"; $i.ApplyDisplayProperties($p); [void]$add.Invoke($list.Items, @($i.PSObject.BaseObject))
}
$player = New-Object Windows.Media.Playback.MediaPlayer; $player.Source = $list; $player.Play()
$f = New-Object Windows.Forms.Form; $f.Text = "Test player"; $f.StartPosition = "Manual"; $f.Left = 200; $f.Top = 60; $f.Width = 640; $f.Height = 360; $f.BackColor = "MidnightBlue"
$t = New-Object Windows.Forms.Timer; $t.Interval = 200; $t.add_Tick({ "$($player.PlaybackSession.PlaybackState) $($list.CurrentItemIndex)" | Set-Content "$env:TEMP/player.txt" }); $t.Start()
[Windows.Forms.Application]::Run($f)
'@ | Set-Content "$env:TEMP/player.ps1"
$shell = "C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
$before = Get-Content $settings -Raw
# Lyrics come from a file here, and are made up
"[00:00.00]The kettle hums at seven", "[00:03.00]Two cups wait on the shelf", "[00:06.00]Pour it slow" | Set-Content "$env:TEMP/tea.lrc"; $env:LOWDOCK_LYRICS = "$env:TEMP/tea.lrc"
$j = $before | ConvertFrom-Json; $j | Add-Member -Force lyrics $true; $j | Add-Member -Force position "bottom"; $j | Add-Member -Force autoHide $false; $j.pinned = @([pscustomobject]@{ name = "Test player"; path = $shell }) + @($j.pinned); $j.ignored = @($j.ignored | Where-Object { $_ -ne $shell.ToLower() })
$j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$s = 1
$play = Start-Process $shell -ArgumentList "-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File", "$env:TEMP\player.ps1" -PassThru
Wait-A 5; "player: $(Get-Content $said)"
$dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5
# It is empty for a moment each time it is written
function Said { foreach ($k in 1..20) { $now = "$(Get-Content $said -ErrorAction SilentlyContinue)"; if ($now) { return $now }; Start-Sleep -Milliseconds 30 } }
function Open-Preview { $p = Spot 0; At $p[0] $p[1]; Wait-A 1.5; $script:px = [Math]::Max(188, $p[0]) + 116; $script:py = [int]((Box).Y + 4 - 0.6 * (Box).Icon - 28 - 6); At $px ($py - 70) }
function Press-It($along, $name) { At ($px + $along) $py; Picture "m-$name"; [W]::Click($false); Wait-A 1.5; $now = Said; Write-Host "media: $name, $now"; $now }
Open-Preview; Picture "m-preview"
$plays = (Said) -like "Playing*"
Expect "the preview's button pauses" ("$(@(Press-It 0 "pause")[-1])" -like "Paused*")
# Without a sound device, as on GitHub's machines, the player never gets to play
if (-not $plays) { "skipped: play, next and back, as nothing can play here" } else {
Expect "and in the same place plays it again" ((Press-It 0 "play")[-1] -eq "Playing 0")
Expect "the next" ((Press-It 36 "next")[-1] -eq "Playing 1")
Expect "and the one before" ((Press-It -36 "back")[-1] -eq "Playing 0")
}
# After what plays are only the folder and the bin
Away; $k = Box; At ([int]($k.X + $k.W - 8 - 2.5 * ($k.Icon + 10))) ([int]($k.Y + $k.H / 2)); Wait-A 2.5; Picture "m-lyrics"
Away; Stop-Process $dock, $play; Remove-Item Env:LOWDOCK_LYRICS; Wait-A 1.5; $before | Set-Content -NoNewline -Encoding utf8NoBOM $settings

# A page of Windows' settings is found by typing, and a website on the dock gets its own icon
$before = Get-Content $settings -Raw; $sites = "$env:APPDATA/lowdock/sites"; Remove-Item $sites -Recurse -ErrorAction SilentlyContinue
$j = $before | ConvertFrom-Json; $j | Add-Member -Force position "bottom"; $j | Add-Member -Force autoHide $false; $j.pinned = @([pscustomobject]@{ name = "en.wikipedia.org"; path = "https://en.wikipedia.org" }) + @($j.pinned)
$j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$s = 1; $dock = Start-Process target/release/lowdock.exe -PassThru
for ($i = 0; $i -lt 25 -and -not (Test-Path "$sites/en.wikipedia.org"); $i++) { Wait-A 1 }; Wait-A 1; Picture "o-site"
Expect "a website's icon is fetched" ((Get-Item "$sites/en.wikipedia.org" -ErrorAction SilentlyContinue).Length -gt 1000)
[W]::Key(0x5B); Wait-A 1; Send-Text "bluetooth"; Wait-A 1; Picture "o-bluetooth"
[W]::Key(0x1B); Wait-A 0.6; [W]::Key(0x1B); Wait-A 0.6; [W]::Key(0x5B); Wait-A 1; Send-Text "event viewer"; Wait-A 1; Picture "o-events"; [W]::Key(0x0D); Wait-A 5; Picture "o-opened"
Expect "a page of the settings opens from Start" ([bool](Get-Process mmc -ErrorAction SilentlyContinue))
Get-Process mmc, SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force; Away; Stop-Process $dock; Wait-A 1.5; $before | Set-Content -NoNewline -Encoding utf8NoBOM $settings

# Whether to start with Windows is asked until it's answered, and again of another copy. It never changes by itself
$run = "HKCU:/Software/Microsoft/Windows/CurrentVersion/Run"
function At-Login { (Get-ItemProperty $run -ErrorAction SilentlyContinue).lowdock }
function Ask-Again { $j = Get-Content $settings | ConvertFrom-Json; $j.position = "bottom"; $j.autoHide = $true; $j.askedLogin = $false; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings }
function Answered { (Get-Content $settings | ConvertFrom-Json).askedLogin }
function Answer($up) { $k = Box; At ([int]($k.X + $k.W / 2)) ([int]($k.Y + 4 - 0.6 * $k.Icon - $up)); Picture "l-$up"; [W]::Click($false); Wait-A 1.2 }
Ask-Again; Away; $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5; Picture "l-asks"
At 20 200; [W]::Click($false); Wait-A 0.8; Picture "l-closed"; Answer 51
Expect "a click elsewhere closes the question, and is no answer" (-not (Answered) -and -not (At-Login))
Stop-Process $dock; Wait-A 1.5; $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5
Answer 21; Expect "Not Now is kept, and it doesn't start with Windows" ((Answered) -and -not (At-Login))
Away; Stop-Process $dock; Wait-A 1.5; $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5; Picture "l-quiet"
Answer 51; Expect "it isn't asked again" (-not (At-Login))
Stop-Process $dock; Wait-A 1.5; Ask-Again; Away; $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5
Answer 51; "login: $(At-Login)"; Expect "Yes has it start with Windows" ((Answered) -and (At-Login) -like '"*release\lowdock.exe" --login')
Stop-Process $dock; Wait-A 1.5
New-Item -ItemType Directory -Force "$env:TEMP/moved" | Out-Null; Copy-Item target/release/lowdock.exe "$env:TEMP/moved/lowdock.exe"
$dock = Start-Process "$env:TEMP/moved/lowdock.exe" -PassThru; Wait-A 4; "login: $(At-Login)"
Expect "a copy somewhere else leaves that as it is, and asks" ((At-Login) -like '"*release\lowdock.exe" --login')
Answer 51; "login: $(At-Login)"; Expect "Yes has that one start instead" ((At-Login) -like '"*moved\lowdock.exe" --login')
Stop-Process $dock; Wait-A 1.5; Remove-ItemProperty $run lowdock -ErrorAction SilentlyContinue

# Windows itself may have something to say on a new computer
Get-Process SystemProperties*, systempropertiesperformance -ErrorAction SilentlyContinue | Stop-Process
# Windows are put on a half, over the screen and on the next screen from the menu. Two pretend screens, as there is only one
$j = Get-Content $settings | ConvertFrom-Json; $j.position = "bottom"; $j.autoHide = $false; $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
$s = 1 # Spot goes by it, and it's still what the screen was set to above
function Note-At { $r = New-Object W+R; $h = (Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle; [void][W]::GetWindowRect($h, [ref]$r); $r }
function Move-To($up) { # so far above the menu's foot
    $k = Box; $foot = $k.Y + 4 - 0.6 * $k.Icon; $p = Spot 1; Away
    At $p[0] $p[1]; [W]::Click($true); Wait-A 0.8; Picture "m-$split-$full-$up-menu"; At $p[0] ([int]($foot - 81)); [W]::Click($false); Wait-A 0.7; Picture "m-$split-$full-$up-moves"
    At $p[0] ([int]($foot - $up)); [W]::Click($false); Wait-A 1.2; $r = Note-At; Write-Host "move: $($r.L),$($r.T) to $($r.Rt),$($r.B) | $((Box).Line)"; $r
}
function Near($a, $b) { [math]::Abs($a - $b) -le 12 }
foreach ($full in $false, $true) { foreach ($split in $false, $true) {
    if ($full) { Start-Process winver; Start-Process control; Wait-A 2 } # more apps, so that the dock is as long as the screen
    if ($split) { $env:LOWDOCK_SPLIT = "1" }
    $wide = if ($split) { $b.Width / 2 } else { $b.Width }; $more = if ($split) { 39 } else { 0 }
    $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 3; Start-Process notepad; Wait-A 2.5
    # Windows opens it anywhere, and it goes to a half of the screen that most of it is on
    [void][W]::MoveWindow((Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle, 40, 40, 420, 400, $true); Wait-A 0.5
    if ($split) {
        At ([int]($wide * 1.5)) ($b.Height - 1); Wait-A 1; Expect "the dock goes to the other screen" ((Box).X -ge $wide); Picture "m-second"; Away
        At ([int]($wide / 2)) ($b.Height - 1); Wait-A 1; Expect "and comes back" ((Box).X -lt $wide); Away
    }
    $r = Move-To (81 + $more); Expect "a window goes to the left half (split $split, full $full)" ((Near $r.L 0) -and (Near $r.Rt ($wide / 2)) -and (Near $r.B $b.Height))
    $r = Move-To (51 + $more); Expect "and to the right half (split $split, full $full)" ((Near $r.L ($wide / 2)) -and (Near $r.Rt $wide))
    if ($split) { $r = Move-To 21; Expect "and to the next screen (full $full)" (($r.L + $r.Rt) / 2 -gt $wide) }
    else { $r = Move-To 21; Expect "and over the whole screen (full $full)" ((Near $r.L 0) -and (Near $r.Rt $b.Width)) }
    Get-Process notepad, winver -ErrorAction SilentlyContinue | Stop-Process; Stop-Process $dock; Wait-A 1.5; Remove-Item Env:LOWDOCK_SPLIT -ErrorAction SilentlyContinue
} }

# The icons on the desktop stay where they are: arranged by Windows or by hand, coming, going and crashing
function Icons { (cargo test --locked say_icons -- --ignored --nocapture 2>$null | Select-String "icons: .*").Matches.Value }
$desk = [Environment]::GetFolderPath("Desktop")
1..45 | ForEach-Object { "x" | Set-Content "$desk/Icon $_.txt" }; Wait-A 3
# Loose, on the grid (4), arranged (1) and both
foreach ($a in "0", "4", "5") {
    $env:ICONS_ARRANGED = $a; if ($a -ne "5") { $env:ICONS_LOOSE = "1" }
    $was = Icons
    Remove-Item Env:ICONS_ARRANGED, Env:ICONS_LOOSE -ErrorAction SilentlyContinue
    "icons before: $was"
    foreach ($end in "quit", "crash") {
        $dock = Start-Process target/release/lowdock.exe -PassThru; Wait-A 5
        "icons: dock running $(-not $dock.HasExited), taskbar shown $(Taskbar-Shown), $([W]::Room())"
        Expect "the dock starts (arranged $a, $end)" (-not $dock.HasExited -and -not (Taskbar-Shown))
        $in = Icons
        Expect "icons stay when the dock starts (arranged $a, $end)" ($was -and ($in -replace "arranged=\w+") -eq ($was -replace "arranged=\w+"))
        if ($end -eq "quit") { [void][W]::PostMessage([W]::FindWindow("lowdock", "lowdock"), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) } else { Stop-Process $dock }
        Wait-A 4
        "icons: dock gone, taskbar shown $(Taskbar-Shown), $([W]::Room())"
        Expect "the dock is gone (arranged $a, $end)" ($dock.HasExited -and (Taskbar-Shown))
        if (-not $dock.HasExited) { "icons: still there, its threads: $(($dock.Threads | ForEach-Object { "$($_.ThreadState)/$($_.WaitReason)" }) -join ' ')"; Stop-Process $dock }
        $after = Icons
        Expect "icons stay when it ends (arranged $a, $end)" ($was -and $after -eq $was)
        if ($in -ne $was -or $after -ne $was) { "icons during: $in"; "icons after:  $after" }
    }
}
Get-Process lowdock -ErrorAction SilentlyContinue | Stop-Process
Expect "the taskbar is back after all that" (Taskbar-Shown)

# What it takes, beside what it may take. This only tells, as these machines aren't all as fast. "Held" is on one core
# and at a low priority, which is the nearest there is here to a slow computer, and still not one.
function Cost($what, $most, $seconds = 15) {
    $dock.Refresh(); $was = $dock.TotalProcessorTime.TotalMilliseconds; $t = [Diagnostics.Stopwatch]::StartNew()
    Wait-A $seconds; $dock.Refresh()
    $part = ($dock.TotalProcessorTime.TotalMilliseconds - $was) / $t.Elapsed.TotalMilliseconds * 100
    "limit: {0}: {1:N2}% of one core, at most {2}%: {3}" -f $what, $part, $most, $(if ($part -le $most) { "met" } else { "NOT MET" })
}
function Private-Memory($what, $most) {
    $m = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($dock.Id)").WorkingSetPrivate / 1MB
    "limit: memory {0}: {1:N1} MB, at most {2}: {3}" -f $what, $m, $most, $(if ($m -le $most) { "met" } else { "NOT MET" })
}
function Start-With($more) {
    $j = Get-Content $settings | ConvertFrom-Json
    $j | Add-Member -Force position "bottom"; $j | Add-Member -Force autoHide $false; $j | Add-Member -Force dance $true; $j | Add-Member -Force musicColors $true
    $more.Keys | ForEach-Object { $j | Add-Member -Force $_ $more[$_] }
    $j | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM $settings
    $t = [Diagnostics.Stopwatch]::StartNew(); $script:dock = Start-Process target/release/lowdock.exe -PassThru
    while ($t.Elapsed.TotalSeconds -lt 10 -and -not [W]::IsWindowVisible([W]::FindWindow("lowdock", "lowdock"))) { Start-Sleep -Milliseconds 5 }
    $script:took = $t.ElapsedMilliseconds
}
function Hold { $dock.ProcessorAffinity = 1; $dock.PriorityClass = "BelowNormal" }
Away
Start-With @{ effects = "auto" }; Wait-A 4; "effects chosen here: $((Box).Line -replace '.*effects ' -replace ' \| in front.*')"; Stop-Process $dock; Wait-A 1.5
foreach ($how in "full", "light") {
    Start-With @{ effects = $how }
    "limit: on the screen after $took ms, $how, at most 1000: $(if ($took -le 1000) { "met" } else { "NOT MET" })"
    Wait-A 12; Picture "l-rest-$how"
    Private-Memory "at rest, $how" 20
    Cost "at rest, $how" 0.3
    $p = Spot 0; At $p[0] $p[1]; Wait-A 1; [W]::Click($true); Wait-A 1; [W]::Key(0x1B); Away; Wait-A 5
    Private-Memory "after a menu, $how" 20
    [W]::Key(0x5B); Wait-A 1
    Private-Memory "with Start open, $how" 22
    [W]::Key(0x1B); Away; Wait-A 5
    Private-Memory "after Start, $how" 20
    Stop-Process $dock; Wait-A 1.5
    $env:LOWDOCK_DANCE = "1"; Start-With @{ effects = $how }; Remove-Item Env:LOWDOCK_DANCE; Wait-A 3; Picture "l-dance-$how"
    Cost "dancing, $how" $(if ($how -eq "full") { 12 } else { 5 })
    Hold; Cost "dancing, $how, held" $(if ($how -eq "full") { 12 } else { 5 })
    Private-Memory "dancing, $how" 20
    Stop-Process $dock; Wait-A 1.5
}
Start-With @{ autoHide = $true; showOnEmpty = $false }; Wait-A 10; Cost "hidden" 0.3; Stop-Process $dock; Wait-A 1.5
$env:LOWDOCK_DANCE = "1"; Start-With @{}; Remove-Item Env:LOWDOCK_DANCE; Wait-A 3
$film = New-Object System.Windows.Forms.Form -Property @{ FormBorderStyle = "None"; StartPosition = "Manual"; Bounds = $b; BackColor = "DarkGreen"; TopMost = $true; Text = "game" }
$film.Show(); $film.Activate(); Wait-A 5; Cost "during a fullscreen game, with music" 0.05 20
$film.Close(); $film.Dispose(); Wait-A 1; "after the game the dock is there: $([W]::IsWindowVisible([W]::FindWindow("lowdock", "lowdock")))"; Stop-Process $dock; Wait-A 1.5
function Times { (cargo test --release --locked say_times -- --ignored --nocapture 2>$null | Select-String "times: .*").Matches.Value }
Times
$me = Get-Process -Id $PID; $cores = $me.ProcessorAffinity; $me.ProcessorAffinity = 1; $me.PriorityClass = "BelowNormal"
"held:"; Times
$me.ProcessorAffinity = $cores; $me.PriorityClass = "Normal"
$tray.Dispose()
Stop-Transcript | Out-Null
if ($script:bad) { throw "Wrong: $($script:bad -join '; ')" }
