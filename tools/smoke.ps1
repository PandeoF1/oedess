# Runs oedess on a real desktop, uses it like a person would, and measures what it costs.
# Needs an interactive session (GitHub's Windows runners have one).
# -Parts: 'all', or some of pictures, panels, tray, launcher, goings, menus, edges, windows, settings, snow, live, taskbar, screens,
# figures. Starting, showing up and leaving are always checked. `tools/changed.sh` says which parts a change calls for.
param([string]$Exe = 'target/release/oedess.exe', [string]$Out = 'shots', [string]$Parts = 'all')

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$Exe = (Resolve-Path $Exe).Path
$Out = (Resolve-Path $Out).Path
$config = "$env:APPDATA\oedess\config.toml"
$failures = @()
$wanted = @($Parts -split '[, ]+')
$clock = [Diagnostics.Stopwatch]::StartNew()
$env:OEDESS_TRACE = '1'

Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint a, uint b, string c, uint d);
    [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, ref RECT c, uint d);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
    public static bool Answers() {
        IntPtr r, h = FindWindowEx(IntPtr.Zero, IntPtr.Zero, "oedess.controller", null);
        return h != IntPtr.Zero && SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 2000, out r) != IntPtr.Zero;
    }
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static void Report(bool write) { PostMessage(FindWindowEx(IntPtr.Zero, IntPtr.Zero, "oedess.controller", null), 0x8018, (IntPtr)(write ? 1 : 0), IntPtr.Zero); }
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr p, out ulong c);
    public static ulong Cycles(IntPtr p) { ulong c; QueryProcessCycleTime(p, out c); return c; }
    public struct RECT { public int L, T, R, B; }
    // Visibility of the taskbar that belongs to Explorer, not to us.
    public static bool Taskbar(uint notPid) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, "Shell_TrayWnd", null)) != IntPtr.Zero) {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid != notPid && IsWindowVisible(h)) return true;
        }
        return false;
    }
    [DllImport("user32.dll")] static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll", EntryPoint = "GetWindowRect")] static extern bool Bounds(IntPtr h, out RECT r);
    // Whether a window of the desktop of Explorer has this title. That is where the programs that animate the wallpaper put theirs.
    public static bool Inside(string title) { return FindWindowEx(GetShellWindow(), IntPtr.Zero, null, title) != IntPtr.Zero; }
    public static string Within(string title) { IntPtr h = FindWindowEx(GetShellWindow(), IntPtr.Zero, null, title); RECT a; Bounds(h, out a); return "the wallpaper: " + a.L + "," + a.T + "," + a.R + "," + a.B + ", visible: " + IsWindowVisible(h); }
    // Whether it hides all of a part of the screen, as a game does.
    public static bool Fills(IntPtr h, int l, int t, int r, int b) { RECT a; return Bounds(h, out a) && a.L <= l && a.T <= t && a.R >= r && a.B >= b; }
    public static bool Hidden(IntPtr h) { uint a; return GetWindowDisplayAffinity(h, out a) && a != 0; }
    [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint c);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(System.Drawing.Point p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    // Who gets a click there.
    public static IntPtr At(int x, int y) { return GetAncestor(WindowFromPoint(new System.Drawing.Point(x, y)), 2); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    public static string Class(IntPtr h) { var s = new System.Text.StringBuilder(64); GetClassName(h, s, 64); return s.ToString(); }
    // Notepad opens a little lower every time, and ends up over the dock, which then leaves as it should.
    public static void Aside(IntPtr h) { SetWindowPos(h, IntPtr.Zero, 200, 120, 900, 600, 0x0014); }
    public static void Topmost(IntPtr h) { SetWindowPos(h, new IntPtr(-1), 0, 0, 0, 0, 3); }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
    // Keeps a window busy, as real ones are, and counts how often the dock comes or goes meanwhile.
    public static int Restless(IntPtr h, IntPtr dock, int ms) {
        var c = System.Diagnostics.Stopwatch.StartNew(); int turns = 0, n = 0; bool there = Catches(dock) > 4;
        while (c.ElapsedMilliseconds < ms) {
            if (n++ % 10 == 0) SendMessage(h, 12, IntPtr.Zero, "Busy " + n);
            System.Threading.Thread.Sleep(15);
            bool now = Catches(dock) > 4; if (now != there) { turns++; there = now; }
        }
        return turns;
    }
    public static bool Above(IntPtr a, IntPtr b) { for (IntPtr h = GetWindow(a, 2); h != IntPtr.Zero; h = GetWindow(h, 2)) if (h == b) return true; return false; }
    // PowerShell cannot pass a null string.
    public static IntPtr Named(string title) { return FindWindowEx(IntPtr.Zero, IntPtr.Zero, null, title); }
    public static IntPtr Ours(string title) { return FindWindowEx(IntPtr.Zero, IntPtr.Zero, "oedess", title); }
    // Height of what the dock keeps for itself: two pixels when it is out of sight.
    public static int Catches(IntPtr h) { RECT r; return GetWindowRgnBox(h, out r) == 0 ? -1 : r.B - r.T; }
    public static void Tap(byte vk) { keybd_event(vk, 0, 1, UIntPtr.Zero); System.Threading.Thread.Sleep(40); keybd_event(vk, 0, 3, UIntPtr.Zero); }
    // Turns a window into a borderless one that covers the screen, and says how long `bar` stays in sight.
    public static double Cover(IntPtr h, IntPtr bar, int w, int t) {
        SetWindowLong(h, -16, unchecked((int)0x90000000));
        var c = System.Diagnostics.Stopwatch.StartNew();
        SetWindowPos(h, IntPtr.Zero, 0, 0, w, t, 0x0024);
        while (IsWindowVisible(bar) && c.ElapsedMilliseconds < 3000) System.Threading.Thread.Sleep(1);
        return c.Elapsed.TotalMilliseconds;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    public static IntPtr Settings() {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, "oedess", null)) != IntPtr.Zero) {
            var s = new StringBuilder(80); GetWindowText(h, s, 80);
            if (IsWindowVisible(h) && (s.ToString().EndsWith("Settings") || s.ToString().EndsWith("glages"))) return h;
        }
        return IntPtr.Zero;
    }
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
    public static void Put(IntPtr h, int x, int y) { SetWindowPos(h, IntPtr.Zero, x, y, 0, 0, 0x15); }
    // Moves a window down as fast as a hand does, and says how blue it was at worst, that far from its corner.
    public static int Drop(IntPtr h, int x, int y, int by, int dx, int dy) {
        IntPtr dc = GetDC(IntPtr.Zero); int worst = -255, step = 0;
        var c = System.Diagnostics.Stopwatch.StartNew();
        while (c.ElapsedMilliseconds < 900) {
            if (step < 5) { step++; Put(h, x, y + by * step / 5); }
            uint p = GetPixel(dc, x + dx, y + by * step / 5 + dy);
            worst = Math.Max(worst, (int)(p >> 16 & 255) - (int)(p & 255));
            System.Threading.Thread.Sleep(8);
        }
        ReleaseDC(IntPtr.Zero, dc);
        return worst;
    }
    public static string WorkArea() { var r = new RECT(); SystemParametersInfo(0x30, 0, ref r, 0); return r.L + "," + r.T + "," + r.R + "," + r.B; }
}
'@
[void][Win]::SetProcessDPIAware()

function Check($name, $ok) {
    Write-Host ("{0}  {1}" -f $(if ($ok) { 'ok    ' } else { 'FAILED' }), $name)
    if (-not $ok) { $script:failures += $name }
}
function Want($part) {
    $yes = $script:wanted -contains 'all' -or $script:wanted -contains $part
    if ($yes) { Write-Host ("--- {0} ({1:N0} s)" -f $part, $script:clock.Elapsed.TotalSeconds) }
    return $yes
}
# Waits for something to become true, and no longer than that.
function Until($seconds, $what) {
    $w = [Diagnostics.Stopwatch]::StartNew()
    do { if (& $what) { return $true }; Start-Sleep -Milliseconds 60 } while ($w.Elapsed.TotalSeconds -lt $seconds)
    return $false
}
function Shot($name) {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $bmp.Save("$Out\$name.png")
    $g.Dispose(); $bmp.Dispose()
}
function Click($x, $y, [switch]$Right) {
    [void][Win]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 250
    $d, $u = if ($Right) { 8, 16 } else { 2, 4 }
    [Win]::mouse_event($d, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
    [Win]::mouse_event($u, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 600
}
# By hand, from one place to another: what is carried has to notice.
function Carry($x, $y, $tox, $toy, $seen) {
    [void][Win]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 500
    [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
    foreach ($i in 1..20) { [void][Win]::SetCursorPos($x + ($tox - $x) * $i / 20, $y + ($toy - $y) * $i / 20); Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds 700
    if ($seen) { Shot $seen }
    [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 900
}
function Find($window, $name) {
    # The accessibility tree is how the test finds its way around: if a screen reader could not, neither can we.
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $byPid = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ProcessIdProperty), $script:p.Id
    foreach ($w in $root.FindAll('Children', $byPid)) {
        if ($w.Current.Name -notmatch $window) { continue }
        foreach ($e in $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) {
            if ($e.Current.Name -match $name) { return $e }
        }
    }
}
# What the dock keeps. Programs may go by a name that says nothing.
function Pins { if ((Get-Content $config -Raw) -match '(?s)pinned = \[([^\]]*)\]') { [regex]::Matches($Matches[1], "'[^']*'|""[^""]*""") | ForEach-Object Value } }
function Surfaces($name) {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $byPid = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ProcessIdProperty), $script:p.Id
    @($root.FindAll('Children', $byPid) | Where-Object { $_.Current.Name -match $name })
}
function Edit-Config($from, $to) {
    (Get-Content $config -Raw) -replace $from, $to | Set-Content $config -NoNewline
    Start-Sleep -Milliseconds 1200
}
function Send($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 700 }
function Middle($e) { $r = $e.Current.BoundingRectangle; [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2) }
function Measure-Idle($label, $seconds) {
    # Processor time is only accounted in steps of 15.6 ms, more than a whole second of idling costs. Cycles are exact.
    $watch = [Diagnostics.Stopwatch]::StartNew(); $c0 = [Win]::Cycles($script:p.Handle)
    Start-Sleep $seconds
    $cpu = ([Win]::Cycles($script:p.Handle) - $c0) / ($watch.Elapsed.TotalSeconds * $mhz * 1e6) * 100
    $script:p.Refresh()
    $private = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($script:p.Id)").WorkingSetPrivate / 1MB
    Write-Host ("{0}: cpu {1:N3} % of one core, private working set {2:N1} MB, commit {3:N1} MB, threads {4}, handles {5}" -f `
        $label, $cpu, $private, ($script:p.PrivateMemorySize64 / 1MB), $script:p.Threads.Count, $script:p.HandleCount)
    # The guard that puts the taskbar back after a crash is ours too, so it counts.
    foreach ($g in Get-Process oedess -ErrorAction SilentlyContinue | Where-Object Id -ne $script:p.Id) {
        $own = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($g.Id)").WorkingSetPrivate / 1MB
        Write-Host ("{0}: guard process, private working set {1:N1} MB" -f $label, $own)
    }
    return $cpu
}
function Traces { @(Get-Content "$env:LOCALAPPDATA\oedess\oedess.log" -ErrorAction SilentlyContinue | Select-String '^trace:') }
# What a gesture costs, from its first moment to the last frame it leads to. Without a graphics card, drawing is counted too.
function Measure-Work($label, $what) {
    [Win]::Report($false)
    $n = @(Traces).Count
    $c0 = [Win]::Cycles($script:p.Handle)
    & $what
    Start-Sleep -Milliseconds 700
    Write-Host ("work: {0}: {1:N0} ms of one core" -f $label, (([Win]::Cycles($script:p.Handle) - $c0) / ($mhz * 1e3)))
    # What it was spent on. See `trace.rs`: an older version has nothing to say.
    [Win]::Report($true); Start-Sleep -Milliseconds 300
    $all = @(Traces)
    $script:trace = if ($all.Count -gt $n) { "$($all[-1])" } else { '' }
    Write-Host "        $trace"
}
function Weigh($after) {
    # What is left once a panel has closed and the memory it used was given back.
    if ($script:wanted -notcontains 'all' -and $script:wanted -notcontains 'figures') { Start-Sleep -Milliseconds 400; return }
    Start-Sleep 3
    $script:p.Refresh()
    $private = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($script:p.Id)").WorkingSetPrivate / 1MB
    Write-Host ("        memory after {0}: {1:N1} MB, commit {2:N1} MB, {3} handles, {4} modules" -f `
        $after, $private, ($script:p.PrivateMemorySize64 / 1MB), $script:p.HandleCount, $script:p.Modules.Count)
}
function Start-Oedess {
    $script:p = Start-Process $Exe -PassThru
    [void](Until 15 { $script:p.HasExited -or ([Win]::Answers() -and [Win]::IsWindowVisible([Win]::Ours('Dock'))) })
    Start-Sleep 2
    if ($script:p.HasExited) {
        Get-Content "$env:LOCALAPPDATA\oedess\oedess.log" -ErrorAction SilentlyContinue | Write-Host
        throw 'oedess stopped right after starting'
    }
}

try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { Write-Host "resolution unchanged: $_" }
Start-Sleep 2
$mhz = (Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed
Write-Host "processor: $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name), $mhz MHz"
Get-CimInstance Win32_VideoController | ForEach-Object { Write-Host "display: $($_.Name) $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" }

# Pictures of every style, drawn without the desktop ------------------------------------------------------------------
$pictures = @(, @('wallpaper', '--scene', 'wallpaper'))
if (Want 'pictures') {
    $pictures += @(
        @('onde', '--style', 'onde', '--pointer', '0.45'), @('cupertino', '--style', 'cupertino', '--scene', 'menu'),
        @('cristal', '--style', 'cristal', '--scene', 'control', '--pointer', '0.42'), @('aurore', '--style', 'aurore', '--scene', 'cpu', '--pointer', '0.42'),
        @('ilots', '--style', 'ilots', '--scene', 'memory'), @('settings', '--scene', 'settings'), @('control', '--scene', 'control', '--widgets', 'on'), @('launcher', '--scene', 'launcher', '--size', '3440x1440', '--ultrawide', 'center', '--widgets', 'on'),
        @('side', '--scene', 'network', '--edge', 'left', '--pointer', '0.4'), @('about', '--scene', 'about', '--style', 'ilots', '--widgets', 'on'), @('light', '--theme', 'light', '--scene', 'settings', '--tab', 'dock'), @('tray', '--scene', 'tray'), @('bar', '--scene', 'settings', '--tab', 'bar'),
        @('snow', '--scene', 'snow', '--style', 'cristal'), @('snow-light', '--scene', 'snow', '--theme', 'light'), @('snow-hat', '--scene', 'snow', '--style', 'cristal', '--size', '1200x800', '--opening', '0.35'), @('leaving', '--scene', 'power'))
}
$running = foreach ($a in $pictures) {
    $file = "$Out\preview-$($a[0]).png"
    $r = Start-Process $Exe -ArgumentList (@('--preview', "`"$file`"") + $a[1..($a.Length - 1)]) -PassThru
    [void]$r.Handle # without it the exit code is lost
    @{ Name = $a[0]; File = $file; Process = $r }
}
foreach ($r in $running) {
    $r.Process.WaitForExit()
    Check "preview $($r.Name)" ($r.Process.ExitCode -eq 0 -and (Test-Path $r.File))
}
if (Want 'pictures') {
    # The hat of a snowman that has been knocked over was a black square, corners included.
    $b = New-Object System.Drawing.Bitmap "$Out\preview-snow-hat.png"
    $corners = @(@(745, 515), @(845, 515), @(745, 615), @(845, 615)) | ForEach-Object { $c = $b.GetPixel($_[0], $_[1]); $c.R + $c.G + $c.B }
    $b.Dispose()
    Check 'the hat of a snowman is no square' (@($corners | Where-Object { $_ -eq 0 }).Count -eq 0)
}
[void][Win]::SystemParametersInfo(20, 0, "$Out\preview-wallpaper.png", 3)

# The real thing -------------------------------------------------------------------------------------------------------
$before = [Win]::WorkArea()
Start-Oedess
# Server editions turn animations off, and oedess follows. Here we want to see them.
(Get-Content $config -Raw) -replace '(\[motion\]\s*mode = )"auto"', '${1}"full"' | Set-Content $config -NoNewline
[void][Win]::SetCursorPos(960, 400)
Start-Sleep 1
Shot '1-desktop'
Check 'the Windows taskbar is hidden' (-not [Win]::Taskbar($p.Id))
Write-Host "work area: $before -> $([Win]::WorkArea())"
Check 'space is reserved for the bar and the dock' ([Win]::WorkArea() -ne $before)

if (Want 'figures') {
    Start-Sleep 6 # icons, shaders and the first trim are start-up work
    $cpu = Measure-Idle 'idle' 20
    Check 'idle costs less than 0.5 % of one core' ($cpu -lt 0.5)
}

$notepad = Start-Process notepad -PassThru
[void](Until 10 { $notepad.Refresh(); $notepad.MainWindowHandle -ne 0 }); Start-Sleep 1
Shot '2-window'
$trash = Find 'Dock' 'Recycle Bin|Corbeille'
Check 'the dock is readable by a screen reader' ($null -ne $trash)
if ($trash) {
    $x, $y = Middle $trash
    for ($i = 500; $i -ge 0; $i -= 20) { [void][Win]::SetCursorPos($x - $i, $y); Start-Sleep -Milliseconds 16 }
    [void][Win]::SetCursorPos($x - 180, $y)
    Start-Sleep -Milliseconds 700
    Shot '3-magnification'
    Click $x $y -Right
    Shot '4-dock-menu'
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Milliseconds 500
}
if (Want 'panels') {
    foreach ($t in @(@('5-cpu', 'Processor|Processeur'), @('6-memory', 'Memory|M.moire'), @('7-edit-menu', '^(Edit|.dition)$'),
            @('10-control', 'Control Center|Centre de contr'), @('11-calendar', '\d:\d\d'), @('12-network', '^(Network|R.seau)'), @('13-app', 'Notepad|Bloc'))) {
        $e = Find 'Menu Bar|Barre des menus' $t[1]
        Check "the menu bar has $($t[0])" ($null -ne $e)
        if ($e) {
            $x, $y = Middle $e
            Click $x $y
            Start-Sleep -Milliseconds 900
            Shot $t[0]
            [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
            Weigh $t[0]
        }
    }

    # A right click on the bar, away from anything: the task manager comes first
    Click 960 12 -Right
    $menu = Surfaces '^Menu$' | Select-Object -First 1
    $e = Find '^Menu$' 'Task Manager|Gestionnaire'
    Shot '14-quick-menu'
    Check 'a right click on the bar offers the task manager first' ($null -ne $e -and $e.Current.BoundingRectangle.Y - $menu.Current.BoundingRectangle.Y -lt 60)
    Send '{ESC}'

    # About this PC, from the menu of the mark
    $e = Find 'Menu Bar|Barre des menus' '^(oe|.)dess$'
    if ($e) { $x, $y = Middle $e; Click $x $y }
    $e = Find '^Menu$' 'About This PC|propos de ce PC'
    Check 'the system menu leads to the description of this PC' ($null -ne $e)
    if ($e) {
        $x, $y = Middle $e; Click $x $y
        Shot '14-about'
        Check 'it knows the processor' ($null -ne (Find 'About This PC|propos de ce PC' '^(Processor|Processeur): \w'))
        Send '{ESC}'
        Weigh 'about'
    }

    # A notification of Windows: the bell shows up in the bar, and lists it. No bubble here: this machine is set to Do not disturb.
    $toast = @'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$x = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]::new()
$x.LoadXml('<toast><visual><binding template="ToastGeneric"><text>Seedlings</text><text>They have arrived</text></binding></visual></toast>')
$id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
$n = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id)
Write-Host "        notifications: $($n.Setting)"
$n.Show([Windows.UI.Notifications.ToastNotification]::new($x))
'@
    Set-Content "$Out\toast.ps1" $toast
    # Off on a server, where nobody has an account to speak of.
    foreach ($root in 'HKLM:', 'HKCU:') {
        $key = "$root\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener"
        New-Item $key -Force | Set-ItemProperty -Name Value -Value Allow
        New-Item "$key\NonPackaged" -Force | Set-ItemProperty -Name Value -Value Allow
    }
    $access = powershell -NoProfile -Command '[Windows.UI.Notifications.Management.UserNotificationListener, Windows.UI.Notifications.Management, ContentType = WindowsRuntime]::Current.GetAccessStatus()'
    Write-Host "        access to the notifications: $access"
    powershell -NoProfile -ExecutionPolicy Bypass -File "$Out\toast.ps1" | Write-Host
    $rang = Until 8 { $null -ne (Find 'Menu Bar|Barre des menus' '^Notifications \d') }
    if ($rang -or "$access" -match 'Allowed') { Check 'a notification rings the bell' $rang }
    else {
        # Then the user is told, and the bubbles of Windows stay.
        Write-Host '        NOT TESTED: this machine does not let programs read the notifications'
        Check 'it says why there are no notifications' ([bool](Select-String 'does not let us read them: ' "$env:LOCALAPPDATA\oedess\oedess.log" -Quiet))
    }
    $e = Find 'Menu Bar|Barre des menus' '^Notifications \d'
    if ($e) {
        $x, $y = Middle $e; Click $x $y; Start-Sleep 1
        Shot '14-notifications'
        Check 'the list says what it says' ($null -ne (Find '^Notifications$' 'Seedlings They have arrived'))
        $e = Find '^Notifications$' '^(Clear all|Tout effacer)$'
        if ($e) { $x, $y = Middle $e; Click $x $y }
        Check 'and lets it go' (Until 5 { $null -eq (Find 'Menu Bar|Barre des menus' '^Notifications \d') })
        Weigh 'notifications'
    }
}

if (Want 'tray') {
    # The icon of an application like Discord or Steam: it says how it is clicked, and where Windows believes it is.
    $said = "$Out\tray-clicks.txt"
    $chat = @"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class T {
    [StructLayout(LayoutKind.Sequential)] public struct I { public int size; public IntPtr window; public int id; public Guid guid; }
    [DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref I i, out System.Drawing.Rectangle r); }' -ReferencedAssemblies System.Drawing
`$b = New-Object Drawing.Bitmap 32, 32
`$g = [Drawing.Graphics]::FromImage(`$b); `$g.SmoothingMode = 'AntiAlias'; `$g.FillEllipse([Drawing.Brushes]::OrangeRed, 1, 1, 30, 30)
`$n = New-Object Windows.Forms.NotifyIcon -Property @{ Icon = [Drawing.Icon]::FromHandle(`$b.GetHicon()); Text = 'Chat, 3 unread' }
`$leave = { `$n.Visible = `$false; [Windows.Forms.Application]::Exit() }
`$n.ContextMenu = New-Object Windows.Forms.ContextMenu (, (New-Object Windows.Forms.MenuItem 'Leave', `$leave))
`$n.add_MouseClick({
    `$get = { param(`$f) [Windows.Forms.NotifyIcon].GetField(`$f, 'NonPublic, Instance').GetValue(`$n) }
    `$i = New-Object T+I; `$i.size = [Runtime.InteropServices.Marshal]::SizeOf(`$i); `$i.window = (& `$get 'window').Handle; `$i.id = & `$get 'id'
    `$r = New-Object Drawing.Rectangle; `$hr = [T]::Shell_NotifyIconGetRect([ref]`$i, [ref]`$r)
    Add-Content '$said' "click `$(`$_.Button) `$hr `$(`$r.X) `$(`$r.Y) `$(`$r.Width) `$(`$r.Height)"
})
`$n.add_MouseDoubleClick({ Set-Content '$said.double' 'yes' })
`$n.Visible = `$true
Set-Content '$said.ready' 'yes'
[Windows.Forms.Application]::Run()
"@
    $chat = Start-Process powershell.exe -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($chat)))
    Check 'the application has started' (Until 30 { Test-Path "$said.ready" }); Start-Sleep -Milliseconds 500
    # PowerShell is a part of Windows, whose icons stay behind the arrows.
    $e = $null
    [void](Until 20 { $null -ne ($script:e = Find 'Menu Bar|Barre des menus' 'Background|arri.re-plan') })
    Check 'the icons of Windows wait behind the arrows' ($null -ne $e -and $null -eq (Find 'Menu Bar|Barre des menus' '^Chat'))
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Shot '8-tray'
    Check 'where they can be found' ($null -ne (Find 'Background|arri.re-plan' '^Chat'))
    Send '{ESC}'
    Edit-Config '(?m)^(\[bar\.apps\].*)$' "`$1`npowershell = true"
    [void](Until 8 { $null -ne ($script:e = Find 'Menu Bar|Barre des menus' '^Chat') })
    Check 'an application can have its icon in the bar' ($null -ne $e)
    if ($e) {
        $x, $y = Middle $e
        Click $x $y
        Start-Sleep 1
        Click $x $y; Shot '8-tray-in-the-bar'
        Check 'which receives the clicks' (Until 5 { (Get-Content $said -ErrorAction SilentlyContinue) -match '^click Left' })
        [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90
        [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
        Check 'and the double clicks' (Until 5 { Test-Path "$said.double" })
        Get-Content $said | Write-Host
        $at = @((Get-Content $said) -match '^click Left')[0] -split ' '
        Check 'Windows says it is where we show it' ($at[2] -eq '0' -and [Math]::Abs([int]$at[3] - $x) -lt 30 -and [Math]::Abs([int]$at[4] - $y) -lt 30 -and [int]$at[5] - $x -in 0..60)
        Click $x $y -Right
        $menu = [Win]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, '#32768', [NullString]::Value)
        Shot '8-tray-menu'
        Check 'its own menu opens over the bar' ([Win]::IsWindowVisible($menu) -and [Win]::Above($menu, [Win]::Ours('Menu Bar')))
        Click ($x - 50) ($y + 14)
        Check 'and it goes with its application' (Until 5 { $null -eq (Find 'Menu Bar|Barre des menus' '^Chat') })
    }
    $chat | Stop-Process -Force -ErrorAction SilentlyContinue
}

if (Want 'launcher') {
    # The launcher: open, type, start something
    $e = Find 'Menu Bar|Barre des menus' '^(Search|Rechercher)$'
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Start-Sleep 2
    Shot '15-launcher'
    $listed = $null -ne (Find '^(Launcher|Lanceur)$' 'PowerShell|Notepad|Settings')
    # The first page may be the one of favorites and of what was opened last.
    for ($i = 0; $i -lt 6 -and -not $listed; $i++) { Send '{PGDN}'; $listed = $null -ne (Find '^(Launcher|Lanceur)$' 'PowerShell|Notepad|Settings') }
    Check 'the launcher lists programs' $listed
    Send 'powersh'
    Shot '16-search'
    Check 'typing narrows them down' ($null -ne (Find '^(Launcher|Lanceur)$' ': powersh$') -and $null -eq (Find '^(Launcher|Lanceur)$' '^(Calculator|Paint)$'))
    # Into the dock, by hand.
    $e = Find '^(Launcher|Lanceur)$' '^(Windows )?PowerShell'
    if (-not $e) { Surfaces '^(Launcher|Lanceur)$' | ForEach-Object { $_.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) } | ForEach-Object { Write-Host "        $($_.Current.Name)" } }
    $explorer = Find '^Dock$' '^(File Explorer|Windows Explorer|Explorateur.*)(,|$)'
    $had = @(Find '^Dock$' '^(Windows )?PowerShell').Count
    $pins = @(Pins)
    if ($e -and $explorer) { $x, $y = Middle $e; $tox, $toy = Middle $explorer; Carry $x $y $tox $toy '16-on-its-way' }
    Shot '16-into-the-dock'
    # The first change writes the whole list, with what the taskbar had: Explorer, and shortcuts.
    $new = @(Pins | Where-Object { $_ -notin $pins -and $_ -notmatch 'explorer\.exe|\.lnk' })
    Write-Host "        from $x, $y ($($e.Current.Name)) to $tox, $toy ($($explorer.Current.Name)); new: $($new -join ', ')"
    Check "a program goes from the launcher to the dock ($had before)" ($e -and $explorer -and $had -eq 0 -and (Find '^Dock$' '^(Windows )?PowerShell') -and $new.Count -eq 1)
    $old = @(Get-Process powershell, pwsh, WindowsTerminal -ErrorAction SilentlyContinue).Id
    Send '{ENTER}'
    for ($i = 0; $i -lt 10; $i++) {
        $new = @(Get-Process powershell, pwsh, WindowsTerminal -ErrorAction SilentlyContinue | Where-Object Id -notin $old)
        if ($new) { break }; Start-Sleep 1
    }
    Check 'Enter starts the first answer' ($new.Count -gt 0)
    $new | Stop-Process -Force -ErrorAction SilentlyContinue

    # It works out sums, and knows how to leave. That one asks first, over the whole screen: here it is never told yes.
    for ($i = 0; $i -lt 20 -and -not ($e = Find 'Menu Bar|Barre des menus' '^(Search|Rechercher)$'); $i++) { Start-Sleep -Milliseconds 250 }
    if ($i) { Write-Host "        the bar had no search for $($i / 4) s" }
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Send '12*3.5'
    Shot '16-sum'
    Check 'the launcher works out sums' (Until 3 { $null -ne (Find '^(Launcher|Lanceur)$' '(^|\D)42(\D|$)') })
    Send '^a'; Send 'shut do'
    Shot '16-actions'
    $e = Find '^(Launcher|Lanceur)$' '^(Shut Down|.teindre)$'
    Check 'and finds what the computer can do' ($null -ne $e)
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    Shot '16-shut-down'
    $asks = Surfaces '^(Shut Down|.teindre)$' | Select-Object -First 1
    $r = if ($asks) { $asks.Current.BoundingRectangle }
    Check 'shutting down is asked over the whole screen' ($asks -and $r.Width -ge 1920 -and $r.Height -ge 1080)
    Send '{ESC}'; Start-Sleep 1
    Check 'and Escape goes back to work' ((Surfaces '^(Shut Down|.teindre)$').Count -eq 0 -and [Win]::Answers())
    Weigh 'the launcher'
    Start-Sleep 1
}

if (Want 'goings') {
    # A timer from the launcher: it counts in the middle of the bar, opens from there, and says when time is up
    function Search($text) {
        $e = Find $bar '^(Search|Rechercher)$'
        if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
        Send $text
    }
    $bar = 'Menu Bar|Barre des menus'
    $counts = '^(Timer|Minuteur) \d'
    Search 'timer 25'
    Shot '17-timer-asked'
    Send '{ENTER}'
    Check 'a timer starts from the launcher' (Until 4 { $null -ne (Find $bar $counts) })
    $one = (Find $bar $counts).Current.Name; Start-Sleep 2; $e = Find $bar $counts
    Shot '17-timer'
    Check "and counts in the bar ($one, then $($e.Current.Name))" ($e -and $e.Current.Name -ne $one)
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    Shot '17-timer-open'
    $e = Find '^(Timer|Minuteur)$' '^(Stop the timer|Arr.ter le minuteur)$'
    Check 'a click on it opens it' ($null -ne $e)
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Check 'and it can be stopped' (Until 4 { $null -eq (Find $bar $counts) })
    Send '{ESC}'
    Search 'timer 3s'; Send '{ENTER}'
    Check 'it says when time is up' (Until 10 { $null -ne (Find '^Notifications$' '(Time is up|C.est l.heure)') })
    Shot '17-timer-ends'
    $e = Find '^Notifications$' '(Time is up|C.est l.heure)'
    if ($e) { $x, $y = Middle $e; Click $x $y }

    # Answers of other kinds, and the rest of the word
    Search 'notep'
    Shot '17-search'
    Check 'the launcher offers to look on the web' ($null -ne (Find '^(Launcher|Lanceur)$' '(Search|Chercher).*notep.*Google'))
    Send '{TAB}'
    Check 'Tab writes the rest of the name' ($null -ne (Find '^(Launcher|Lanceur)$' ': Notepad'))
    $e = Find '^(Launcher|Lanceur)$' '^(Files|Fichiers)$'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    Shot '17-search-files'
    Check 'one can look among the files only' ($e -and $null -eq (Find '^(Launcher|Lanceur)$' '^Notepad$'))
    Send '{ESC}'; Send '{ESC}'

    # The buttons of the control centre are for the user to choose
    $e = Find 'Menu Bar|Barre des menus' 'Control Center|Centre de contr'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    $c = '^(Control Center|Centre de contr.le)$'
    $e = Find $c '^(Change the buttons|Changer les boutons)$'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    Shot '17-buttons'
    $e = Find $c '^(Take out|Retirer) ?: .*(Lock|Verrouiller)'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    $kept = { if ((Get-Content $config -Raw) -match '(?m)^tiles = \[(.*)\]') { $Matches[1] } }
    Check 'a button can be taken out of the control centre' ($e -and (& $kept) -and (& $kept) -notmatch 'lock')
    $a, $b = (Find $c '^(Take out|Retirer) ?: .*(Dark|sombre)'), (Find $c '^(Take out|Retirer) ?: .*(Timer|Minuteur)')
    if ($a -and $b) { $x, $y = Middle $a; $tox, $toy = Middle $b; Carry $x $y $tox $toy '17-button-carried' }
    Write-Host "        $(& $kept)"
    Check 'and another carried to its place' ((& $kept) -match 'dark-mode"$')
    $e = Find $c '^(Add|Ajouter) ?: .*(Lock|Verrouiller)'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    Check 'what was taken out can come back' ((& $kept) -match 'lock"$')
    Send '{ESC}'
    Check 'and all of it still answers' ([Win]::Answers())
    Weigh 'the timer and the search'
}

if (Want 'menus') {
    # An application with a menu bar of its own: its real menus take the place of the generic ones
    $mark = "$Out\menu-clicked.txt"
    $form = @"
Add-Type -AssemblyName System.Windows.Forms
`$f = New-Object Windows.Forms.Form -Property @{ Text = 'Classic'; Width = 700; Height = 400 }
`$m = New-Object Windows.Forms.MainMenu
`$tools = `$m.MenuItems.Add('&Tools')
[void]`$m.MenuItems.Add('&Help').MenuItems.Add('Topics')
[void]`$tools.MenuItems.Add('Nothing')
`$more = `$tools.MenuItems.Add('More')
[void]`$more.MenuItems.Add('Write', { Set-Content '$mark' 'yes' })
`$f.Menu = `$m
`$f.Add_Shown({ `$f.Activate() })
[void]`$f.ShowDialog()
"@
    $classic = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($form)))
    for ($i = 0; $i -lt 15 -and -not ($e = Find 'Menu Bar|Barre des menus' '^Tools$'); $i++) { Start-Sleep 1 }
    Check 'the menus of the application are shown' ($null -ne $e)
    foreach ($step in '^More$', '^Write$') {
        if (-not $e) { break }
        $x, $y = Middle $e; Click $x $y
        Shot "17-own-menu$($step -replace '\W')"
        $e = Find '^Menu$' $step
    }
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Start-Sleep 1
    Check 'its commands run' (Test-Path $mark)
    $classic | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep 1

    Weigh 'the menus of an application'
}

if (Want 'edges') {
    # Widgets, and a dock on the side
    $area = [Win]::WorkArea()
    Edit-Config '(\[widgets\]\s*enabled = )false' '${1}true'
    $e = $null
    [void](Until 8 { $null -ne ($script:e = Find '^(Desktop|Bureau)$' 'RAM') }); $e = $script:e
    Check 'widgets show up on the desktop' ($null -ne $e)
    # From the menu of one of them, that no window covers, to its own look.
    $e = Find '^(Desktop|Bureau)$' '^(Choose a city|Choisir une ville)'
    if ($e) { $x, $y = Middle $e; Click $x $y -Right }
    $e = Find '.' '^(Customize this widget|Personnaliser ce widget)'
    if ($e) { $x, $y = Middle $e; Click $x $y }
    [void](Until 5 { [Win]::Settings() -ne [IntPtr]::Zero }); Start-Sleep 1
    Shot '18-widget-page'
    # The page slides in, and only says where things are once it stands still: on a slow machine the first click may miss.
    Check 'a widget has a look of its own' (Until 10 {
        $e = Find 'dess . ' '^(None|Aucun)$'
        if ($e) { $x, $y = Middle $e; Click $x $y }
        (Get-Content $config -Raw) -match '(?s)\[widgets\.looks\.weather\][^\[]*ground = "none"'
    })
    Shot '18-widget-dressed'
    [void][Win]::SetForegroundWindow([Win]::Settings()); Send '{ESC}'
    $notepad | Stop-Process -ErrorAction SilentlyContinue
    Edit-Config '(?m)^visibility = "smart"' 'visibility = "always"'
    # Explorer sometimes loses a strip that replaces another. It must be asked again within seconds, every time.
    foreach ($n in 1..3) {
        Edit-Config '(?m)^position = "(bottom|right)"' 'position = "left"'
        for ($i = 0; $i -lt 12 -and [int]([Win]::WorkArea() -split ',')[0] -le 40; $i++) { Start-Sleep -Milliseconds 500 }
        Write-Host "work area: $area -> $([Win]::WorkArea()), settled after $($i / 2 + 2) s"
        Check "a dock on the left reserves the left, try $n" ([int]([Win]::WorkArea() -split ',')[0] -gt 40)
        if ($n -lt 3) { Edit-Config '(?m)^position = "left"' 'position = "right"' }
    }
    Shot '18-left-dock-widgets'
    Edit-Config '(?m)^position = "left"' 'position = "bottom"'
    Edit-Config '(?m)^visibility = "always"' 'visibility = "smart"'
    Edit-Config '(\[widgets\]\s*enabled = )true' '${1}false'
    for ($i = 0; $i -lt 12 -and [Win]::WorkArea() -ne $area; $i++) { Start-Sleep -Milliseconds 500 }
    Check 'and gives it back' ([Win]::WorkArea() -eq $area)
    Weigh 'widgets'

    # The window of the test machine cannot be minimised: this is beside it.
    # With no icons at all the desktop is ours, and a rectangle of glass can be pulled out of it.
    Edit-Config '(?m)^icons = "windows"' 'icons = "none"'
    (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
    function Patch { $b = New-Object System.Drawing.Bitmap 420, 320; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(1200, 450, 0, 0, $b.Size); $g.Dispose(); $b }
    function Apart($a, $b) { $sum = 0; for ($i = 0; $i -lt 420; $i += 6) { for ($j = 0; $j -lt 320; $j += 6) { $p1 = $a.GetPixel($i, $j); $p2 = $b.GetPixel($i, $j); if ([math]::Abs($p1.R - $p2.R) + [math]::Abs($p1.G - $p2.G) + [math]::Abs($p1.B - $p2.B) -gt 12) { $sum++ } } }; $sum }
    [void][Win]::SetCursorPos(1210, 460); Start-Sleep -Milliseconds 400
    $empty = Patch
    [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    foreach ($n in 1..10) { [void][Win]::SetCursorPos(1210 + 38 * $n, 460 + 29 * $n); Start-Sleep -Milliseconds 40 }
    Start-Sleep 1
    $during = Patch; Shot '18-selection'
    [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep 2
    $again = Patch
    $shown = Apart $empty $during; $traces = Apart $empty $again
    Write-Host "        points the selection changes: $shown while it is pulled, $traces afterwards"
    Check 'a rectangle of glass follows the pointer on an empty desktop' ($shown -gt 300)
    Check 'and leaves nothing behind' ($traces -lt 40)
    (New-Object -ComObject Shell.Application).UndoMinimizeALL(); Start-Sleep 1
    Edit-Config '(?m)^icons = "none"' 'icons = "windows"'
    $notepad = Start-Process notepad -PassThru
    Start-Sleep 2
}

$dock = [Win]::Ours('Dock'); $bar = [Win]::Ours('Menu Bar')
if (Want 'windows') {
    # The Windows key
    [Win]::Tap(0x5B); Start-Sleep -Milliseconds 1500
    Shot '20-windows-key'
    Check 'the Windows key opens the launcher' ((Surfaces '^(Launcher|Lanceur)$').Count -eq 1)
    [Win]::Tap(0x5B); Start-Sleep -Milliseconds 1200
    Check 'and closes it' ((Surfaces '^(Launcher|Lanceur)$').Count -eq 0)

    # Some games make that key disappear, with a hook they set after ours.
    $game = @'
Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition 'using System; using System.Runtime.InteropServices; using System.Windows.Forms;
public class Game : Form {
    delegate IntPtr Proc(int c, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, Proc p, IntPtr m, uint t);
    [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
    [DllImport("kernel32.dll")] static extern IntPtr GetModuleHandle(string n);
    static Proc keep = (c, w, l) => Marshal.ReadInt32(l) == 0x5B ? (IntPtr)1 : CallNextHookEx(IntPtr.Zero, c, w, l);
    public Game() { Text = "Game"; TopMost = true; SetWindowsHookEx(13, keep, GetModuleHandle(null), 0); Shown += (s, e) => Activate(); }
}'
[System.Windows.Forms.Application]::Run((New-Object Game))
'@
    $played = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($game)))
    for ($i = 0; $i -lt 15 -and [Win]::Named('Game') -eq [IntPtr]::Zero; $i++) { Start-Sleep 1 }
    [void][Win]::SetForegroundWindow([Win]::Named('Game'))
    Start-Sleep 2
    [Win]::Tap(0x5B); Start-Sleep -Milliseconds 1500
    Shot '20-windows-key-over-a-game'
    Check 'the Windows key works even if a game swallows it' ([Win]::Named('Game') -ne [IntPtr]::Zero -and (Surfaces '^(Launcher|Lanceur)$').Count -eq 1)
    [Win]::Tap(0x5B); Start-Sleep -Milliseconds 1200
    Check 'and closes the launcher again' ((Surfaces '^(Launcher|Lanceur)$').Count -eq 0)
    # Nor may the buttons of the control centre depend on it.
    $e = Find 'Menu Bar|Barre des menus' 'Control Center|Centre de contr'
    if ($e) { $x, $y = Middle $e; Click $x $y; Start-Sleep 1 }
    $e = Find '^(Control Center|Centre de contr.le)$' '^(Screenshot|Capture)'
    if ($e) { $x, $y = Middle $e; Click $x $y }
    Check 'the screenshot button works even then' ($null -ne $e -and (Until 8 { $null -ne (Get-Process SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue) }))
    Shot '20-screenshot-over-a-game'
    Send '{ESC}'
    Get-Process SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue | Stop-Process -Force
    $played | Stop-Process -Force
    Start-Sleep 2

    # A maximised window gets the place of the dock, which comes back at the edge
    [void][Win]::SetCursorPos(960, 500)
    $notepad.Refresh()
    [Win]::Aside($notepad.MainWindowHandle)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 3); Start-Sleep 2
    Shot '21-maximised'
    Write-Host "the dock catches $([Win]::Catches($dock)) px"
    Check 'the dock leaves when a window is maximised' ([Win]::Catches($dock) -in 1..4)
    $turns = [Win]::Restless($notepad.MainWindowHandle, $dock, 4000)
    Check "and does not come and go while the window lives its life ($turns times)" ($turns -eq 0)
    [void][Win]::SetCursorPos(960, 1079); Start-Sleep -Milliseconds 300
    [void][Win]::SetCursorPos(962, 1079); Start-Sleep -Milliseconds 900
    Shot '22-dock-called'
    Check 'and comes back at the edge' ([Win]::Catches($dock) -gt 40)
    [void][Win]::SetCursorPos(960, 500); Start-Sleep 2
    Check 'then leaves again' ([Win]::Catches($dock) -in 1..4)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 9); Start-Sleep 1
    Check 'and stays once there is room' ([Win]::Catches($dock) -gt 40)
    Check 'without flickering either' ([Win]::Restless($notepad.MainWindowHandle, $dock, 2000) -eq 0)

    # A game, over widgets
    function Card {
        # Coarse enough for a clock or a cloud on it not to matter.
        $r = $script:card; $bmp = New-Object System.Drawing.Bitmap ([int]$r.Width), ([int]$r.Height)
        $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen([int]$r.X, [int]$r.Y, 0, 0, $bmp.Size); $g.Dispose()
        foreach ($i in 0..399) { $c = $bmp.GetPixel([int](($i % 20 + 0.5) * $bmp.Width / 20), [int](([Math]::Floor($i / 20) + 0.5) * $bmp.Height / 20)); [int]$c.R + $c.G + $c.B }
        $bmp.Dispose()
    }
    function Apart($a, $b) { $sum = 0; foreach ($i in 0..399) { $sum += [Math]::Abs($a[$i] - $b[$i]) }; $sum / 400 }
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 6); Start-Sleep 1
    Edit-Config '(\[widgets\]\s*enabled = )false' '${1}true'
    Check 'widgets are there before the game' (Until 6 { $null -ne ($script:one = Find '^(Desktop|Bureau)$' 'New York') }) # One that no window covers.
    Start-Sleep 4
    $script:p.Refresh(); $held = $script:p.PrivateMemorySize64 / 1MB
    $script:card = if ($script:one) { $script:one.Current.BoundingRectangle } else { New-Object System.Windows.Rect 100, 100, 200, 200 }
    $with = Card
    $game = @'
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form -Property @{ Text = 'Game - Level 1'; Width = 800; Height = 500; Left = 1000; Top = 300; StartPosition = 'Manual'; BackColor = 'DarkGreen' }
$f.Add_Shown({ $f.Activate() })
[void]$f.ShowDialog()
'@
    $g = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($game)))
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $h = [Win]::Named('Game - Level 1') }
    Check 'the game has started' ($h -ne [IntPtr]::Zero)
    [void][Win]::ShowWindow($h, 9); Start-Sleep 1 # it starts minimised, like the console it comes from
    # Some games claim to be above everything, like us.
    Click 700 900 # the desktop, where there is no widget
    [Win]::Topmost($h); Click 1400 600
    Shot '23-on-top'
    Check 'the bar and the dock stay above a window that wants to be on top' ([Win]::Above($dock, $h) -and [Win]::Above($bar, $h))
    $ms = [Win]::Cover($h, $bar, 1920, 1080)
    Write-Host ("the bar is gone {0:N0} ms after the game went full screen" -f $ms)
    Check 'full screen hides the bar at once' ($ms -lt 60)
    Start-Sleep 1
    Check 'and the dock' (-not [Win]::IsWindowVisible($dock))
    Shot '24-game'
    [Win]::Tap(0x5B); Start-Sleep -Milliseconds 1500
    Shot '25-over-the-game'
    Check 'the Windows key brings everything over the game' ([Win]::IsWindowVisible($bar) -and [Win]::IsWindowVisible($dock) -and (Surfaces '^(Launcher|Lanceur)$').Count -eq 1)
    [Win]::Tap(0x5B); Start-Sleep 2
    Check 'and sends it away' (-not [Win]::IsWindowVisible($bar) -and -not [Win]::IsWindowVisible($dock))
    # Without a graphics card, the pictures of a window hardly count as ours: the figures are there to be read.
    $given = Until 12 { [bool](Select-String 'the widgets gave their pictures back' "$env:LOCALAPPDATA\oedess\oedess.log" -Quiet) }
    $script:p.Refresh()
    Check ("the widgets give their memory back meanwhile ({0:N1} MB, then {1:N1})" -f $held, ($script:p.PrivateMemorySize64 / 1MB)) $given
    $g | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep 2
    Check 'the bar is back after the game' ([Win]::IsWindowVisible($bar))
    Shot '26-after-the-game'
    $after = Card
    Edit-Config '(\[widgets\]\s*enabled = )true' '${1}false'; Start-Sleep 2
    $none = Card
    $far, $near = (Apart $with $none), (Apart $with $after)
    Check ("and the widgets as well ({0:N1} from what they were, {1:N1} without them)" -f $near, $far) ($far -gt 4 -and $near -lt $far / 2)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 9); Start-Sleep 1
}

if (Want 'settings') {
    # Starting it again opens the settings
    Start-Process $Exe -Wait
    Start-Sleep 2
    Shot '9-settings'
    $glass = Find 'Settings|R.glages' '^(Glass|Verre)$'
    Check 'the settings window opens and is readable' ($null -ne $glass)
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep 1

    # The other styles, applied by editing the file while it runs
    foreach ($style in 'cupertino', 'ilots') {
        (Get-Content $config -Raw) -replace '(?m)^style = "\w+"', "style = `"$style`"" | Set-Content $config -NoNewline
        Start-Sleep 2
        Shot "style-$style"
        Check "$style is applied" ([Win]::Answers())
    }
    (Get-Content $config -Raw) -replace '(?m)^style = "\w+"', 'style = "onde"' | Set-Content $config -NoNewline
    Start-Sleep 1
}

if (Want 'figures') {
    $cpu = Measure-Idle 'after use' 20
    Check 'still idle after use' ($cpu -lt 0.5)

    Edit-Config '(?m)^(\[glass\][^\r\n]*)' "`$1`ntint = 0.30"
    Measure-Work 'a slider of the glass, 20 steps' {
        foreach ($i in 31..50) { (Get-Content $config -Raw) -replace '(?m)^tint = 0\.\d+', "tint = 0.$i" | Set-Content $config -NoNewline; Start-Sleep -Milliseconds 80 }
    }
    Check 'every change of the settings is seen' (-not $trace -or $trace -match 'settings x(1[5-9]|2\d)')
    Edit-Config '(?m)^tint = 0\.\d+\r?\n' ''
    $notepad.Refresh(); $h = $notepad.MainWindowHandle
    [void][Win]::ShowWindow($h, 9); [Win]::Aside($h); Start-Sleep 1
    Measure-Work 'a window that is moved for two seconds' { foreach ($i in 1..100) { [Win]::Put($h, 200 + 3 * $i, 120 + $i); Start-Sleep -Milliseconds 15 } }
    Measure-Work 'a window that changes its title 27 times' { [void][Win]::Restless($h, [Win]::Ours('Dock'), 4000) }
}
Check 'still answering' ([Win]::Answers())

if (Want 'snow') {
    # Large flakes, and many: there is not all day.
    $notepad.Refresh()
    $n = $notepad.MainWindowHandle
    [void][Win]::ShowWindow($n, 9); [Win]::Aside($n); [void][Win]::SetForegroundWindow($n)
    [void][Win]::SetCursorPos(1500, 500)
    Edit-Config '(\[snow\][^\r\n]*\s+enabled = )false' '${1}true'
    Edit-Config '(?m)^amount = 1\.0' 'amount = 2.0'
    Edit-Config '(?m)^size = 1\.0' 'size = 2.0'
    Edit-Config '(?m)^depth = 0\.5' 'depth = 1.0'
    Check 'it snows' (Until 30 { [Win]::IsWindowVisible([Win]::Ours('Snow')) })
    $net = [Win]::Ours('Take it in hand')
    Check 'it settles, and can be taken in hand' (Until 60 { [Win]::At(300, 1077) -eq $net })
    [void](Measure-Idle 'while it snows' 3)
    Measure-Work 'it snows for three seconds' { Edit-Config '(?m)^wind = 0\.2' 'wind = 0.3'; Start-Sleep -Milliseconds 1800 }
    Check 'while it does, settings are followed' ($trace -match 'settings x1')
    Shot '27-snow'
    Check 'and lets clicks through everywhere else' ([Win]::At(600, 400) -eq $n -and [Win]::Above([Win]::Ours('Snow'), $n))
    # Some of it, up into the air, and thrown.
    [void][Win]::SetCursorPos(300, 1076); Start-Sleep -Milliseconds 300
    [Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    foreach ($i in 1..12) { [void][Win]::SetCursorPos(300 + 14 * $i, 1076 - 26 * $i); Start-Sleep -Milliseconds 40 }
    Start-Sleep -Milliseconds 600; Shot '27-snowball'
    # White, in front of what was dark.
    $b = New-Object System.Drawing.Bitmap "$Out\27-snowball.png"; $c = $b.GetPixel(468, 760); $b.Dispose()
    Check "a ball follows the hand ($c)" ($c.GetBrightness() -gt 0.6)
    foreach ($i in 1..6) { [void][Win]::SetCursorPos(468 + 40 * $i, 764 - 30 * $i); Start-Sleep -Milliseconds 16 }
    [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 250; Shot '27-snowball-thrown'
    Check 'and leaves it' (Until 5 { [Win]::At(708, 584) -ne $net })
    # As it was, it would be back before one could look: it takes less than two seconds to settle.
    Edit-Config '(?m)^amount = 2\.0' 'amount = 0.1'
    Start-Sleep 4
    Click 300 1077 -Right
    Shot '27-snow-menu'
    $e = Find '^Menu$' '^(Clear It Away|D.neiger)$'
    if ($e) { $x, $y = Middle $e; Click $x $y }
    $away = $e -and (Until 6 { [Win]::At(300, 1077) -ne $net })
    Shot '27-snow-cleared'
    Check "it can be cleared away (menu: $($null -ne $e))" $away
    # Nobody wants it on a film.
    $film = "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form -Property @{ Text = 'Film'; Width = 800; Height = 500; Left = 1000; Top = 300; StartPosition = 'Manual'; BackColor = 'Black' }; `$f.Add_Shown({ `$f.Activate() }); [void]`$f.ShowDialog()"
    $f = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($film)))
    [void](Until 20 { [Win]::Named('Film') -ne [IntPtr]::Zero })
    $h = [Win]::Named('Film'); [void][Win]::ShowWindow($h, 9); Start-Sleep 1
    # Windows may refuse to bring it to the front for a script, never for a click.
    Click 1400 600
    $front = Until 5 { [Win]::GetForegroundWindow() -eq $h }
    $ms = [Win]::Cover($h, [Win]::Ours('Snow'), 1920, 1080)
    if ($ms -ge 1000) { Shot '27-snow-on-the-film' }
    Check ("it never falls on what fills the screen ({0:N0} ms, in front: {1})" -f $ms, $front) ($ms -lt 1000)
    $f | Stop-Process -Force -ErrorAction SilentlyContinue
    Check 'but goes on afterwards' (Until 5 { [Win]::IsWindowVisible([Win]::Ours('Snow')) })
    Edit-Config '(\[snow\][^\r\n]*\s+enabled = )true' '${1}false'
    $since = [Diagnostics.Stopwatch]::StartNew()
    $gone = Until 40 { [Win]::Ours('Snow') -eq [IntPtr]::Zero }
    if (-not $gone) { Shot '27-snow-stays'; Measure-Work 'it still snows' { Start-Sleep 2 } }
    Check ("and melts when it has been enough ({0:N0} s)" -f $since.Elapsed.TotalSeconds) $gone
    Check 'still answering after the snow' ([Win]::Answers())
    Start-Sleep 6 # what it needed is given back
    [void](Measure-Idle 'after the snow' 5)
}

if (Want 'live') {
    # Real refraction of windows. Without a graphics card it has to be asked for.
    Start-Process $Exe -ArgumentList '--quit' -Wait
    [void]$p.WaitForExit(5000)
    $env:OEDESS_LIVE = '1'
    Start-Oedess
    $env:OEDESS_LIVE = $null
    $dock = [Win]::Ours('Dock')
    $notepad.Refresh()
    # The dock stays under the pointer, which the first steps have left there.
    [void][Win]::SetCursorPos(960, 500)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 3)
    $since = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep 1
    $rests = Until 5 { -not [Win]::Hidden($dock) }
    Write-Host ("        the dock was away after {0:N1} s, on screen: {1}" -f $since.Elapsed.TotalSeconds, [Win]::IsWindowVisible($dock))
    if (-not $rests) {
        Shot '26-dock-stays'
        Write-Host "        the dock catches $([Win]::Catches($dock)) px, pointer at $([System.Windows.Forms.Cursor]::Position)"
        Surfaces '.' | ForEach-Object { Write-Host "        $($_.Current.Name): $($_.Current.BoundingRectangle), hidden: $([Win]::Hidden([IntPtr]$_.Current.NativeWindowHandle))" }
    }
    Start-Sleep 1
    Check 'nothing hides from captures while the dock is away' ($rests -and -not [Win]::Hidden($dock))
    [void][Win]::SetCursorPos(960, 1079); Start-Sleep -Milliseconds 300
    [void][Win]::SetCursorPos(962, 1079)
    Check 'the glass turns to the window behind it' (Until 5 { [Win]::Hidden($dock) })
    Start-Sleep 1
    Check 'and keeps answering' ([Win]::Answers())
    [Win]::Tap(0x2C)
    $since = [Diagnostics.Stopwatch]::StartNew()
    Check 'a screenshot has the dock on it' (Until 2 { -not [Win]::Hidden($dock) })
    # The capture tool of Windows covers everything until one is done with it, and the dock leaves meanwhile.
    Start-Sleep 1; Send '{ESC}'
    # Left alone, the glass stands still for four seconds.
    [Win]::Tap(0x5B)
    $live = Until 2 { @('Launcher', 'Lanceur' | ForEach-Object { [Win]::Ours($_) } | Where-Object { $_ -ne [IntPtr]::Zero -and [Win]::Hidden($_) }).Count -gt 0 }
    Write-Host ("        live again after {0:N1} s" -f $since.Elapsed.TotalSeconds)
    Check 'what opens after a screenshot is live at once' ($live -and $since.Elapsed.TotalSeconds -lt 3.8)
    # It is live before it has the keyboard.
    Start-Sleep 1; Send '{ESC}'
    $gone = Until 3 { (Surfaces '^(Launcher|Lanceur)$').Count -eq 0 }
    if (-not $gone) { Shot '26-launcher-stays' }
    Check 'and closes' $gone
    [void][Win]::SetCursorPos(960, 900); Start-Sleep 1
    [void][Win]::SetCursorPos(960, 1079); Start-Sleep -Milliseconds 300
    [void][Win]::SetCursorPos(962, 1079)
    Check 'then the glass is live again' (Until 8 { [Win]::Hidden($dock) })
    if (-not [Win]::Hidden($dock)) {
        # On whose account?
        Shot '26-not-live'
        $front = [System.Windows.Automation.AutomationElement]::FocusedElement.Current
        Write-Host "        dock on screen: $([Win]::IsWindowVisible($dock)), focus: $($front.ClassName) of $((Get-Process -Id $front.ProcessId).Name)"
        Get-Process SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "        still there: $($_.Name)" }
    }
    [void][Win]::SetCursorPos(960, 500)
    Check 'and rests once the dock has left' (Until 5 { -not [Win]::Hidden($dock) })
    $cpu = Measure-Idle 'after live glass' 5
    Check 'it rests for good' ($cpu -lt 1)
    # Something under the dock changes all the time.
    $film = "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form -Property @{ Text = 'Busy'; FormBorderStyle = 'None'; StartPosition = 'Manual'; Left = 760; Top = 990; Width = 400; Height = 60 }; `$t = New-Object Windows.Forms.Timer -Property @{ Interval = 30 }; `$n = 0; `$t.add_Tick({ `$script:n += 9; `$f.BackColor = [Drawing.Color]::FromArgb(`$script:n % 256, 90, 160) }); `$t.Start(); [void]`$f.ShowDialog()"
    $busy = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($film)))
    [void](Until 20 { [Win]::Named('Busy') -ne [IntPtr]::Zero }); Start-Sleep 1
    [void][Win]::ShowWindow([Win]::Named('Busy'), 9)
    [void][Win]::SetCursorPos(960, 1079); Start-Sleep -Milliseconds 300
    [void][Win]::SetCursorPos(962, 1079); Start-Sleep 2
    Measure-Work "a film behind the dock for four seconds, live: $([Win]::Hidden($dock))" { Start-Sleep 4 }
    Shot '26-film-behind-the-dock'
    $busy | Stop-Process -Force -ErrorAction SilentlyContinue
    [void][Win]::SetCursorPos(960, 500); [void](Until 5 { -not [Win]::Hidden($dock) }); Start-Sleep 1
    Get-Process SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue | Stop-Process -Force
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 9)
    # Our own windows look at those behind them one by one. When another one comes into view, they must not show the bare wallpaper
    # until its picture is there.
    $blue = "$Out\blue.png"
    $b = New-Object System.Drawing.Bitmap 64, 36
    $g = [System.Drawing.Graphics]::FromImage($b); $g.Clear([System.Drawing.Color]::Blue); $g.Dispose(); $b.Save($blue); $b.Dispose()
    [void][Win]::SystemParametersInfo(20, 0, $blue, 3)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 6)
    $greys = @"
Add-Type -AssemblyName System.Windows.Forms
foreach (`$r in @(200, 0, 1400, 850), @(200, 850, 1400, 230)) {
    `$f = New-Object Windows.Forms.Form -Property @{ FormBorderStyle = 'None'; StartPosition = 'Manual'; Text = 'Grey'; BackColor = [Drawing.Color]::FromArgb(60, 60, 60) }
    `$f.Bounds = New-Object Drawing.Rectangle `$r; `$f.Show()
}
[Windows.Forms.Application]::Run()
"@
    $grey = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', $greys
    [void](Until 10 { [Win]::Named('Grey') -ne [IntPtr]::Zero }); Start-Sleep 2
    Start-Process $Exe -Wait
    [void](Until 5 { [Win]::Settings() -ne [IntPtr]::Zero }); Start-Sleep 2
    $h = [Win]::Settings()
    [Win]::Put($h, 500, -30); Start-Sleep 1
    $rest = [Win]::Drop($h, 500, -30, 0, 90, 640)
    $worst = 0
    foreach ($n in 1..5) { [Win]::Put($h, 500, -30); Start-Sleep -Milliseconds 900; $worst = [math]::Max($worst, [Win]::Drop($h, 500, -30, 270, 90, 640)) }
    Shot '27-dropped'
    Write-Host "        blue at rest: $rest, while it moves: $worst"
    Check 'a window that moves fast never shows the bare wallpaper' ($h -ne [IntPtr]::Zero -and $rest -lt 40 -and $worst -lt 40)
    Stop-Process -Id $grey.Id -Force

    # The widgets are part of what is behind it.
    Edit-Config '(\[widgets\]\s*enabled = )false' '${1}true'
    Start-Sleep 2
    # One that no window covers.
    [void](Until 10 { $null -ne ($script:card = Find '^(Desktop|Bureau)$' 'New York') })
    $card = $script:card.Current.BoundingRectangle
    # Next to the title there is nothing but glass.
    $x = [int]($card.X + $card.Width / 2); $y = [int]($card.Y + $card.Height / 2)
    [Win]::Put($h, $x - 32 - 460, $y - 32 - 35); Start-Sleep 2
    function Strip { $b = New-Object System.Drawing.Bitmap 160, 40; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x - 80, $y - 20, 0, 0, $b.Size); $g.Dispose(); $b }
    $with = Strip; Shot '28-widgets-behind'
    Edit-Config '(\[widgets\]\s*enabled = )true' '${1}false'
    Start-Sleep 3
    $without = Strip; $sum = 0
    for ($i = 0; $i -lt 160; $i += 4) { for ($j = 0; $j -lt 40; $j += 4) { $p1 = $with.GetPixel($i, $j); $p2 = $without.GetPixel($i, $j); $sum += [math]::Abs($p1.R - $p2.R) + [math]::Abs($p1.G - $p2.G) + [math]::Abs($p1.B - $p2.B) } }
    Write-Host "        difference the widgets make behind the glass: $([int]($sum / 400))"
    Check 'widgets show through the windows above them' ($sum / 400 -gt 6)
    Send '{ESC}'
    # An animated wallpaper is a window under the icons, and stands still behind a game: nothing of ours may pass for one.
    Edit-Config '(\[widgets\]\s*enabled = )false' '${1}true'
    $desk = [IntPtr]::Zero
    [void](Until 10 { foreach ($n in 'Desktop', 'Bureau') { $o = [Win]::Ours($n); if ($o -ne [IntPtr]::Zero) { $script:desk = $o } }; $script:desk -ne [IntPtr]::Zero })
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    Check 'the desktop does not pass for a game' ($desk -ne [IntPtr]::Zero -and -not [Win]::Fills($desk, 0, 0, 1920, 1080) -and -not [Win]::Fills($desk, $area.Left, $area.Top, $area.Right, $area.Bottom))
    [void][Win]::SetCursorPos(960, 500)
    $rests = Until 8 { [Win]::IsWindowVisible($dock) -and -not [Win]::Hidden($dock) }
    # It goes there by itself, with the same idea of pixels as Explorer: Windows does not mix them.
    $film = @'
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition 'using System; using System.Drawing; using System.Windows.Forms; using System.Runtime.InteropServices;
public class Film : Form {
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SetParent(IntPtr h, IntPtr to);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
    int n; string log;
    public static void Play(string log) {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        Application.Run(new Film { Text = "Animated wallpaper", log = log, FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual });
    }
    protected override void OnLoad(EventArgs e) {
        base.OnLoad(e);
        var t = new Timer { Interval = 30 };
        t.Tick += delegate { if (++n == 20) Settle(); BackColor = Color.FromArgb(n * 9 % 256, 90, 160); };
        t.Start();
    }
    void Settle() {
        WindowState = FormWindowState.Normal;
        SetWindowLong(Handle, -16, 0x50000000);
        IntPtr was = SetParent(Handle, GetShellWindow()); int error = Marshal.GetLastWin32Error();
        SetWindowPos(Handle, IntPtr.Zero, 0, 0, 1920, 1080, 0x0070);
        System.IO.File.WriteAllText(log, "shell " + GetShellWindow() + ", was " + was + ", error " + error);
    }
}'
[Film]::Play('LOG')
'@.Replace('LOG', "$Out\film.txt")
    $busy = Start-Process powershell.exe -PassThru -WindowStyle Minimized -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($film)))
    [void](Until 20 { Test-Path "$Out\film.txt" }); Start-Sleep 1
    Write-Host "        $(Get-Content "$Out\film.txt" -ErrorAction SilentlyContinue)"
    $under = [Win]::Inside('Animated wallpaper')
    $since = [Diagnostics.Stopwatch]::StartNew()
    $follows = Until 12 { [Win]::Hidden($dock) }
    Write-Host ("        at rest before: $rests, under the icons: $under, followed after {0:N1} s" -f $since.Elapsed.TotalSeconds)
    if (-not $follows) { Write-Host "        dock on screen: $([Win]::IsWindowVisible($dock)), it catches $([Win]::Catches($dock)) px, $([Win]::Within('Animated wallpaper'))" }
    Shot '28-animated-wallpaper'
    Check 'the glass follows an animated wallpaper' ($rests -and $under -and $follows)
    Check 'and keeps answering meanwhile' ([Win]::Answers())
    $busy | Stop-Process -Force -ErrorAction SilentlyContinue
    Check 'and rests when it is gone' (Until 12 { -not [Win]::Hidden($dock) })
    Edit-Config '(\[widgets\]\s*enabled = )true' '${1}false'
    # Something keeps the screen from being copied, for a while: panels then look at the windows behind them as those above do.
    Start-Process $Exe -ArgumentList '--quit' -Wait; [void]$p.WaitForExit(5000)
    $env:OEDESS_LIVE = 'held'; Start-Oedess; $env:OEDESS_LIVE = '1'
    $grey = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', $greys
    [void](Until 10 { [Win]::Named('Grey') -ne [IntPtr]::Zero }); Start-Sleep 1
    [Win]::Tap(0x5B)
    [void](Until 5 { (Surfaces '^(Launcher|Lanceur)$').Count -gt 0 }); Start-Sleep 2
    Shot '29-launcher-alone'
    $l = [Win]::Ours('Launcher'); if ($l -eq [IntPtr]::Zero) { $l = [Win]::Ours('Lanceur') }
    # The wallpaper is blue, and the window is not.
    $b = New-Object System.Drawing.Bitmap "$Out\29-launcher-alone.png"; $most = 0
    foreach ($x in 700, 850, 1000, 1150) { $c = $b.GetPixel($x, 520); $most = [math]::Max($most, $c.B - $c.R) }
    $b.Dispose()
    Check "a panel sees the window behind it when the screen cannot be copied (blue: $most)" ($most -lt 60 -and -not [Win]::Hidden($l))
    Check 'and is live again as soon as it can' (Until 20 { [Win]::Hidden($l) })
    Check 'still answering after that' ([Win]::Answers())
    Send '{ESC}'
    Stop-Process -Id $grey.Id -Force
    Start-Process $Exe -ArgumentList '--quit' -Wait; [void]$p.WaitForExit(5000)
    Start-Oedess; $env:OEDESS_LIVE = $null
    [void][Win]::SystemParametersInfo(20, 0, "$Out\preview-wallpaper.png", 3)
    [void][Win]::ShowWindow($notepad.MainWindowHandle, 9); Start-Sleep 1
    # Without anything to say, there is no log at all.
    $log = "$env:LOCALAPPDATA\oedess\oedess.log"
    Check 'glass was never unavailable' (-not (Test-Path $log) -or -not (Select-String -Path $log -Pattern 'live glass unavailable' -Quiet))
}

if (Want 'taskbar') {
    # Explorer crashes and comes back: it must not bring its taskbar with it, nor lose the space we reserved.
    $area = [Win]::WorkArea()
    Stop-Process -Name explorer -Force
    Start-Sleep 6
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 6 }
    # It shows its taskbar at some point while starting; what counts is that it goes away and stays away.
    for ($i = 0; $i -lt 10 -and ([Win]::WorkArea() -ne $area -or [Win]::Taskbar($p.Id)); $i++) { Start-Sleep 1 }
    Write-Host "work area: $area -> $([Win]::WorkArea()), settled after $i s"
    Start-Sleep 4 # it may be granted, then forgotten
    $seen = 0; foreach ($n in 1..30) { $seen += [int][Win]::Taskbar($p.Id); Start-Sleep -Milliseconds 100 }
    Check 'Explorer restarting does not bring the taskbar back' ($seen -eq 0)
    Check 'the reserved space survives Explorer restarting' ([Win]::WorkArea() -eq $area)
    Shot 'explorer-restarted'
}

if (Want 'screens') {
    # Two monitors of different densities, as far as one can pretend to have them ------------------------------------------
    Start-Process $Exe -ArgumentList '--quit' -Wait
    [void]$p.WaitForExit(5000)
    $env:OEDESS_SCREENS = '0,0,960,1080,1;960,0,1920,1080,1.25'
    # A folder that was put on the second one.
    $folder = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Carried'
    $places = Join-Path (Split-Path $config) 'desktop.txt'
    [void](New-Item $folder -ItemType Directory -Force)
    Set-Content $places "# taken over from Explorer`n300`t300`t$folder`tmonitor 2"
    Edit-Config '(?m)^icons = "windows"' 'icons = "own"'
    # The icon of Notepad crashes whoever reads it: the others must come all the same, and its window gives its own.
    $env:OEDESS_FAULT = 'notepad'
    Start-Oedess
    $env:OEDESS_SCREENS = $null
    $env:OEDESS_FAULT = $null
    Shot '26-icons-after-a-crash'
    [void][Win]::SetCursorPos(480, 500)
    $notepad.Refresh()
    [Win]::Aside($notepad.MainWindowHandle); Start-Sleep 1
    $bars = Surfaces 'Menu Bar|Barre des menus'
    $docks = Surfaces '^Dock$'
    Check 'each monitor has its bar and its dock' ($bars.Count -eq 2 -and $docks.Count -eq 2)
    foreach ($b in $bars) {
        $left = $b.Current.BoundingRectangle.X
        $e = $b.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match '\d:\d\d' } | Select-Object -First 1
        if (-not $e) { Check "the clock of the monitor at $left" $false; continue }
        $x, $y = Middle $e; Click $x $y
        $panel = Surfaces 'Date and time|Date et heure' | Select-Object -First 1
        Shot "19-screen-at-$left"
        $r = $panel.Current.BoundingRectangle
        Check "the calendar opens on the monitor at $left" ($panel -and $r.X + $r.Width / 2 -gt $left -and $r.X + $r.Width / 2 -lt $left + 960)
        Send '{ESC}'
    }
    # What is open goes first in the dock, when that is where it is put.
    $main = $docks | Sort-Object { $_.Current.BoundingRectangle.X } | Select-Object -First 1
    function Icon($name) { $main.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match $name } | Select-Object -First 1 }
    $a, $b = (Icon '^(File Explorer|Windows Explorer|Explorateur.*)(,|$)'), (Icon '^(Notepad|Bloc-notes)(,|$)')
    if ($a -and $b) { $x, $y = Middle $b; $tox, $toy = Middle $a; Carry $x $y ($tox - 12) $toy }
    Shot '28-dock-in-another-order'
    $a, $b = (Icon '^(File Explorer|Windows Explorer|Explorateur.*)(,|$)'), (Icon '^(Notepad|Bloc-notes)(,|$)')
    Check 'an icon of the dock goes where it is carried' ($a -and $b -and $b.Current.BoundingRectangle.X -lt $a.Current.BoundingRectangle.X)
    Check 'and that is written down' ((Get-Content $config -Raw) -match '(?is)pinned = \[[^\]]*notepad[^\]]*explorer')
    # The folder, from the second monitor to the first.
    (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
    $e = Find '.' '^Carried$'
    Shot '28-folder-on-the-second'
    Check 'a folder lies on the monitor it was put on' ($e -and $e.Current.BoundingRectangle.X -gt 960)
    # Where no window is in the way.
    $free = @(foreach ($y in 750, 650, 550, 450, 350, 250) { foreach ($x in 850, 650, 450, 250) { if ([Win]::Class([Win]::At($x, $y)) -eq 'oedess') { , @($x, $y) } } })
    if ($e -and $free) { $x, $y = Middle $e; Carry $x $y $free[0][0] $free[0][1] }
    $e = Find '.' '^Carried$'
    Shot '28-folder-on-the-first'
    Check 'and can be carried to the other one' ($e -and $free -and $e.Current.BoundingRectangle.X -lt 960)
    Check 'which is written down' ((Get-Content $places) -match 'Carried$')
    Remove-Item $folder, $places -Recurse -Force -ErrorAction SilentlyContinue
    Edit-Config '(?m)^icons = "own"' 'icons = "windows"'
    $cpu = Measure-Idle 'two monitors, idle' 5
    Check 'two monitors still cost little' ($cpu -lt 0.8)
}

# What is asked once a day, by a process of its own. GitHub may well refuse to answer a machine that thousands share.
$said = (& $Exe --find portable | Out-String).Trim()
Check "there is an answer about newer versions ($said)" ($said -match '^(latest|silent|ready|broken)')

# Leaving, politely and otherwise ----------------------------------------------------------------------------------------
Start-Process $Exe -ArgumentList '--quit' -Wait
$left = $p.WaitForExit(5000)
Check 'quits when asked' $left
if (-not $left) { Stop-Process $p -Force }
Start-Sleep 2
Check 'the taskbar is back after quitting' ([Win]::Taskbar(0))
Check 'the work area is back after quitting' ([Win]::WorkArea() -eq $before)
if (Want 'taskbar') {
    Start-Oedess
    Stop-Process $p -Force
    Start-Sleep 3
    Check 'the taskbar is back after a crash' ([Win]::Taskbar(0))
}

Shot 'end'

$notepad | Stop-Process -ErrorAction SilentlyContinue
$log = Get-Content "$env:LOCALAPPDATA\oedess\oedess.log" -ErrorAction SilentlyContinue
Check 'nothing ever kept it from resting' (-not ($log -match '^no rest'))
$log = @($log) -notmatch '^trace:'
if ($log) { Write-Host '--- log of oedess'; $log | Write-Host }
Write-Host ("{0:N0} s" -f $clock.Elapsed.TotalSeconds)
if ($failures) { Write-Host "`n$($failures.Count) failed"; exit 1 }
