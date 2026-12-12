# Run a Hydra test instance whose windows never show on the user's
# screen: every visible top-level window of the process is moved just left of
# the desktop (and to the bottom of the z-order, without activation) within a
# few milliseconds of appearing, before the compositor shows it. Waits for the
# process to exit (a HYDRA_BP_SCRIPT ending in `quit`), kills it by PID after
# -TimeoutSec. PrintWindow (`shot`) still reads a window there. The environment
# (HYDRA_USER_DATA, HYDRA_BP_*) is inherited from the caller.
#
#   powershell -File tools/run-hidden.ps1 -Exe C:\...\hydra.exe -Args "--big-picture --hidden"
#
# -RecordDir <dir> -RecordFromMs <ms> -RecordMs <ms>: also record the window's
# frames from outside (PrintWindow every ~16 ms, kept in memory, written as
# <dir>\NNNN.png and frames.json once the recording ends), from RecordFromMs
# after the window appeared, for RecordMs. Hydra's own `shot` takes ~120 ms in
# a debug build, too slow for a transition; this keeps up with 60 Hz.
#
# Prints Hydra's stderr / stdout after it exits; exit code is Hydra's (124 on timeout).
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Args = "",
    # NAME=value; repeatable, or one string with entries separated by a newline
    [string[]]$Env = @(),
    [int]$TimeoutSec = 120,
    [string]$Log = "",
    [string]$RecordDir = "",
    [int]$RecordFromMs = 0,
    [int]$RecordMs = 0
)
$ErrorActionPreference = "Stop"
# FFmpeg / dav1d DLLs on PATH (without them hydra.exe exits 0xC0000135)
. (Join-Path $PSScriptRoot "env-windows.ps1")
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class NeoRun {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder text, int max);

    static Bitmap Grab(IntPtr h) {
        RECT c; GetClientRect(h, out c);
        if (c.R <= 0 || c.B <= 0) return null;
        var bmp = new Bitmap(c.R, c.B, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) {
            IntPtr dc = g.GetHdc();
            PrintWindow(h, dc, 3); // PW_CLIENTONLY | PW_RENDERFULLCONTENT
            g.ReleaseHdc(dc);
        }
        return bmp;
    }

    // Moves every visible window of the process left of the desktop until it
    // exits, recording frames when asked; returns the exit code (124 after
    // the timeout, the tree killed).
    public static int Run(Process p, int timeoutMs, List<string> log, string recordDir, int recordFrom, int recordMs) {
        try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch { }
        var sw = Stopwatch.StartNew();
        uint pid = (uint)p.Id;
        IntPtr main = IntPtr.Zero;
        long appeared = -1, lastGrab = -1000;
        var frames = new List<KeyValuePair<double, Bitmap>>();
        bool saved = false;
        while (!p.HasExited) {
            EnumWindows((h, l) => {
                uint owner; GetWindowThreadProcessId(h, out owner);
                if (owner != pid || !IsWindowVisible(h)) return true;
                RECT r; GetWindowRect(h, out r);
                int w = r.R - r.L;
                // the window to record: the first one shown, wherever it is
                // (the shell's test window opens off the desktop since 9c6db3982)
                if (main == IntPtr.Zero) { main = h; appeared = sw.ElapsedMilliseconds; }
                if (r.R > -50) {
                    // HWND_BOTTOM, SWP_NOSIZE | SWP_NOACTIVATE. Far left, so
                    // a later resize (the test window grows to its client
                    // size after it shows) can't reach the desktop.
                    SetWindowPos(h, new IntPtr(1), -8000, 0, 0, 0, 0x0011);
                    var title = new System.Text.StringBuilder(256); GetWindowText(h, title, 256);
                    log.Add(String.Format("{0} ms: window '{5}' {1}x{2} at {3},{4} moved off the desktop", sw.ElapsedMilliseconds, w, r.B - r.T, r.L, r.T, title));
                }
                return true;
            }, IntPtr.Zero);
            if (!String.IsNullOrEmpty(recordDir) && main != IntPtr.Zero && !saved) {
                long since = sw.ElapsedMilliseconds - appeared;
                if (since >= recordFrom && since < recordFrom + recordMs) {
                    double t = sw.Elapsed.TotalMilliseconds;
                    if (t - lastGrab >= 15.5) {
                        lastGrab = (long)t;
                        var b = Grab(main);
                        if (b != null) frames.Add(new KeyValuePair<double, Bitmap>(t - appeared, b));
                    }
                } else if (since >= recordFrom + recordMs) {
                    Save(frames, recordDir, log);
                    saved = true;
                }
            }
            if (sw.ElapsedMilliseconds > timeoutMs) {
                Process.Start("taskkill", "/PID " + pid + " /T /F").WaitForExit();
                return 124;
            }
            Thread.Sleep(1);
        }
        if (!String.IsNullOrEmpty(recordDir) && !saved) Save(frames, recordDir, log);
        return p.ExitCode;
    }

    static void Save(List<KeyValuePair<double, Bitmap>> frames, string dir, List<string> log) {
        Directory.CreateDirectory(dir);
        var json = new System.Text.StringBuilder("{\n \"zero\": \"the window appearing\",\n \"frames\": [");
        for (int i = 0; i < frames.Count; i++) {
            string name = i.ToString("D4") + ".png";
            using (var opaque = frames[i].Value.Clone(new Rectangle(0, 0, frames[i].Value.Width, frames[i].Value.Height), PixelFormat.Format24bppRgb))
                opaque.Save(Path.Combine(dir, name), ImageFormat.Png);
            frames[i].Value.Dispose();
            json.AppendFormat(System.Globalization.CultureInfo.InvariantCulture, "{0}\n  {{ \"file\": \"{1}\", \"ms\": {2:F1} }}", i == 0 ? "" : ",", name, frames[i].Key);
        }
        json.Append("\n ]\n}\n");
        File.WriteAllText(Path.Combine(dir, "frames.json"), json.ToString());
        log.Add(String.Format("recorded {0} frames into {1}", frames.Count, dir));
    }
}
'@
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $Exe
$psi.Arguments = $Args
$psi.UseShellExecute = $false
$psi.RedirectStandardError = $true
$psi.RedirectStandardOutput = $true
$psi.CreateNoWindow = $true
foreach ($entry in ($Env | ForEach-Object { $_ -split "`n" } | Where-Object { $_ })) {
    $at = $entry.IndexOf("=")
    $psi.EnvironmentVariables[$entry.Substring(0, $at)] = $entry.Substring($at + 1)
}
# Test mode on every run (hydra_core::test_mode: no account writes, no process
# watcher, no cloud saves). A Hydra instance started here without HYDRA_BP_SIZE or
# HYDRA_MAIN_TEST would be an ordinary, logged-in app: refuse it. On
# 2026-11-14 Hydra instances run without test mode tracked Resident Evil 4 and
# sent its lastTimePlayed to the account.
$psi.EnvironmentVariables["HYDRA_TEST_MODE"] = "1"
# File pickers answered by HYDRA_DEV_PICK_*: only harmless stand-ins from the
# fixtures folder (on 2026-11-15 02:41 a picker fed C:\Windows\notepad.exe
# made Hydra's emulator version probe run it twice on the user's machine).
$fixtures = (Join-Path $env:USERPROFILE "hydra-bp-fixtures") + "\"
foreach ($key in @($psi.EnvironmentVariables.Keys)) {
    if ($key -notmatch '^HYDRA_DEV_PICK_') { continue }
    foreach ($value in ($psi.EnvironmentVariables[$key] -split [IO.Path]::PathSeparator | Where-Object { $_ })) {
        $full = [IO.Path]::GetFullPath($value)
        if (-not $full.StartsWith($fixtures, [StringComparison]::OrdinalIgnoreCase)) {
            throw "run-hidden: refusing $key=$value (pickers may only point into $fixtures)"
        }
        if ((Test-Path $full -PathType Leaf) -and (Get-Item $full).Length -gt 0 -and $full -match '\.(exe|bat|cmd|com|ps1|lnk|msi|scr)$') {
            throw "run-hidden: refusing $key=$value (a non-empty executable, even in the fixtures folder)"
        }
    }
}
if (-not $psi.EnvironmentVariables["HYDRA_BP_SIZE"] -and -not $psi.EnvironmentVariables["HYDRA_MAIN_TEST"]) {
    throw "run-hidden: refusing to start Hydra without HYDRA_BP_SIZE or HYDRA_MAIN_TEST (test mode)"
}
$p = [System.Diagnostics.Process]::Start($psi)
$errTask = $p.StandardError.ReadToEndAsync()
$outTask = $p.StandardOutput.ReadToEndAsync()
$lines = New-Object 'System.Collections.Generic.List[string]'
# [NullString]::Value: PowerShell 5.1 hands $null to a C# string as "".
$record = if ($RecordDir -and $RecordMs -gt 0) { $RecordDir } else { [NullString]::Value }
$code = [NeoRun]::Run($p, $TimeoutSec * 1000, $lines, $record, $RecordFromMs, $RecordMs)
# A panic restarts Hydra on its error screen (services/error_screen.rs): a new
# hydra.exe, child of the crashed one, that would open a window on the user's
# screen once the crashed run is gone. Ours to stop, by PID.
# Only a hydra.exe created after this run's process: Windows reuses PIDs, and
# a process whose parent died long ago keeps that dead parent's PID.
$started = $p.StartTime
foreach ($child in @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='hydra.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CreationDate -ge $started })) {
    taskkill /PID $child.ProcessId /T /F 2>$null | Out-Null
    $lines.Add("run-hidden: stopped PID $($child.ProcessId) ($($child.Name)), started by the run (the error screen's restart after a panic)")
}
$text = ($lines -join "`n") + "`n" + $outTask.Result + $errTask.Result
# A build without hydra_core's test-mode gate would track games
# and could launch them: its run fails, whatever it captured.
$gated = $text -match "test mode: blocked process watcher"
if (-not $gated) { $text += "`nrun-hidden: the run's log has no 'test mode: blocked process watcher': a Hydra build without the test-mode gate; the run is failed`n" }
if ($Log) { Set-Content -Path $Log -Value $text -Encoding utf8 }
$text
if ($code -eq 124) { "run-hidden: killed PID $($p.Id) after $TimeoutSec s" }
if (-not $gated) { exit 86 }
exit $code
