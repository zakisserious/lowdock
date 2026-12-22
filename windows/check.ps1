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
for ($k = 0; $k -lt 6 -and -not $script:clicked; $k++) { At ($q.Rt - 48 - 36 * $k) ($q.B - 104); [W]::Click($false); Wait-A 0.4 }
Expect "a tray icon can be clicked" $script:clicked
[W]::Key(0x1B); At 20 200; Wait-A 1

$more | Stop-Process -ErrorAction SilentlyContinue

# On the left, always out
Stop-Process $dock; Wait-A 2
Expect "the taskbar is back after a crash" (Taskbar-Shown)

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
$tray.Dispose()
Stop-Transcript | Out-Null
if ($script:bad) { throw "Wrong: $($script:bad -join '; ')" }
