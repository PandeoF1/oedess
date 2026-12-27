# Asks the second process for the icon of every installed program and of what usually sits in a dock.
param([string]$Exe = 'target/release/oedess.exe', [int]$Seconds = 25)

$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
public static class Clerk {
    // Returns the time taken, or -1, and fills `missing` with what was never answered.
    public static double Run(string exe, string mode, string[] targets, int seconds, List<string> missing, List<string> programs) {
        var p = Process.Start(new ProcessStartInfo(exe, "--clerk" + mode) { UseShellExecute = false, RedirectStandardInput = true, RedirectStandardOutput = true });
        var left = new HashSet<string>(targets);
        var clock = Stopwatch.StartNew(); double took = -1;
        var reader = new Thread(() => {
            try {
                var r = new BinaryReader(p.StandardOutput.BaseStream);
                while (left.Count > 0 || programs != null) {
                    char kind = (char)r.ReadByte();
                    string name = Encoding.UTF8.GetString(r.ReadBytes(r.ReadInt32()));
                    byte[] data = r.ReadBytes(r.ReadInt32());
                    if (kind == 'l') { foreach (var l in Encoding.UTF8.GetString(data).Split('\n')) if (l.Contains("\t")) programs.Add(l.Split('\t')[1]); break; }
                    if (kind == 'i' || kind == 'p') lock (left) left.Remove(name);
                }
                took = clock.Elapsed.TotalSeconds;
            } catch (Exception) { }
        });
        reader.Start();
        var s = new StringBuilder();
        if (programs != null) s.Append("programs\n");
        foreach (var t in targets) s.Append("icon\t" + t + "\t" + t + "\n");
        s.Append("\n");
        var bytes = Encoding.UTF8.GetBytes(s.ToString());
        try { p.StandardInput.BaseStream.Write(bytes, 0, bytes.Length); p.StandardInput.BaseStream.Flush(); } catch (Exception) { }
        reader.Join(seconds * 1000);
        try { p.StandardInput.Close(); } catch (Exception) { }
        if (!p.WaitForExit(5000)) { missing.Add("(the process never ended)"); p.Kill(); }
        lock (left) missing.AddRange(left);
        return took;
    }
}
'@
$Exe = (Resolve-Path $Exe).Path
$programs = [Collections.Generic.List[string]]::new()
[void][Clerk]::Run($Exe, '', @(), $Seconds, [Collections.Generic.List[string]]::new(), $programs)
$dock = 'C:\Windows\explorer.exe', 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe', 'C:\Windows\System32\notepad.exe', 'C:\Windows\regedit.exe'
$targets = @($dock | Where-Object { Test-Path $_ }) + $programs
Write-Host "$($programs.Count) programs, $((Get-CimInstance Win32_ComputerSystem).NumberOfLogicalProcessors) processors"
$bad = 0
foreach ($n in 1..3) {
    $missing = [Collections.Generic.List[string]]::new()
    $t = [Clerk]::Run($Exe, '', $targets, $Seconds, $missing, $null)
    Write-Host ("{0}  every icon is answered, try {1}: {2:N1} s, {3} missing of {4}" -f $(if ($missing.Count) { 'FAILED' } else { 'ok    ' }), $n, $t, $missing.Count, $targets.Count)
    $missing | Select-Object -First 12 | ForEach-Object { Write-Host "        $_" }
    $bad += $missing.Count
}
if ($bad) { exit 1 }
