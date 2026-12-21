# Runs the dock on a real desktop and takes pictures of it: at rest, under the pointer and searching
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[void][W]::SetProcessDPIAware()
$screen = [System.Windows.Forms.Screen]::PrimaryScreen

function Picture($name) {
    $b = $screen.Bounds
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
    $i.Save("$pwd/$name.png")
}

$pins = @(
    @{ name = "File Explorer"; path = "C:\Windows\explorer.exe" },
    @{ name = "Notepad"; path = "C:\Windows\System32\notepad.exe" },
    @{ name = "Command Prompt"; path = "C:\Windows\System32\cmd.exe" },
    @{ name = "Registry Editor"; path = "C:\Windows\regedit.exe" }
)
New-Item -ItemType Directory -Force "$env:APPDATA/lowdock" | Out-Null
@{ pinned = $pins; stay = "always" } | ConvertTo-Json | Set-Content -Encoding utf8NoBOM "$env:APPDATA/lowdock/dock.json"

$before = $screen.WorkingArea.Bottom
Start-Process notepad
$dock = Start-Process target/release/lowdock.exe -PassThru
Start-Sleep 5
if ($dock.HasExited) { throw "It stopped by itself: $($dock.ExitCode)" }
$h = [W]::FindWindow("lowdock", "lowdock")
if ($h -eq [IntPtr]::Zero) { throw "No dock window" }
"Window: $h, visible: $([W]::IsWindowVisible($h))"
$after = ([System.Windows.Forms.Screen]::AllScreens | Where-Object Primary).WorkingArea.Bottom
"Room for windows ended at $before, now at $after"
Picture "rest"

# Another window behind it, which the glass should pick up by itself
$cover = New-Object System.Windows.Forms.Form
$cover.FormBorderStyle = "None"; $cover.StartPosition = "Manual"; $cover.BackColor = "OrangeRed"; $cover.Text = "cover"
$cover.Bounds = New-Object System.Drawing.Rectangle 0, 600, ([int]($screen.Bounds.Width / 2)), 120
$cover.Show(); $cover.Refresh()
for ($i = 0; $i -lt 20; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 }
Picture "covered"
$cover.Close(); [System.Windows.Forms.Application]::DoEvents()
Start-Sleep 1

$x = [int]($screen.Bounds.Width / 2) - 60
[void][W]::SetCursorPos($x, $before - 45)
Start-Sleep 1
Picture "pointer"
[void][W]::SetCursorPos(20, 300)
Start-Sleep 1

# Ctrl+Alt+D, then typing
[void][W]::PostMessage($h, 0x0312, [IntPtr]1, [IntPtr]0)
Start-Sleep -Milliseconds 700
foreach ($c in "note".ToCharArray()) { [void][W]::PostMessage($h, 0x0102, [IntPtr][int]$c, [IntPtr]0) }
Start-Sleep -Milliseconds 700
Picture "search"

# Again with nothing else on the screen, for the README
[void][W]::PostMessage($h, 0x0100, [IntPtr]27, [IntPtr]0)
[void][W]::PostMessage($h, 0x0100, [IntPtr]27, [IntPtr]0)
Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Id -ne $dock.Id } | ForEach-Object { [void][W]::ShowWindow($_.MainWindowHandle, 6) }
Start-Sleep 2
[void][W]::SetCursorPos($x, $before - 45)
Start-Sleep 1
Picture "clean-pointer"
[void][W]::SetCursorPos(20, 300)
Start-Sleep 1
[void][W]::PostMessage($h, 0x0312, [IntPtr]1, [IntPtr]0)
Start-Sleep -Milliseconds 700
foreach ($c in "(12+8)*3.5".ToCharArray()) { [void][W]::PostMessage($h, 0x0102, [IntPtr][int]$c, [IntPtr]0) }
Start-Sleep -Milliseconds 900
Picture "clean-search"

$dock.Refresh()
if ($dock.HasExited) { throw "It stopped while in use: $($dock.ExitCode)" }
"Memory: {0:N0} MB, CPU: {1:N1} s" -f ($dock.WorkingSet64 / 1MB), $dock.TotalProcessorTime.TotalSeconds
Stop-Process $dock
