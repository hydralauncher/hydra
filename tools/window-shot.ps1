# Capture a Hydra window to a PNG of its client area, without bringing it
# to the front or moving the mouse. PrintWindow with PW_RENDERFULLCONTENT reads
# the window's own DirectComposition content, so it works while the window is
# covered by others (not while it is minimized).
#
#   powershell -File tools/window-shot.ps1 -ProcessId 1234 -Out C:\temp\hydra.png
#   powershell -File tools/window-shot.ps1 -ProcessId 1234 -Out C:\temp\hydra.png -ClientSize 1920x1080 -ToBack
#   powershell -File tools/window-shot.ps1 -ProcessId 1234 -List
#
# -ClientSize  first make the window's client area exactly this size (the
#              frame is added on top; a window can't be larger than the
#              desktop, 3440x1440 here), wait -SettleMs, then capture. The
#              script fails if the client area isn't that size afterwards.
# -Title       pick the window whose title contains this (default: the
#              process's largest visible top-level window).
# -ToBack      send the window behind the others, without activating it.
param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [string]$Out = "",
    [string]$ClientSize = "",
    [string]$Title = "",
    [int]$SettleMs = 600,
    [switch]$ToBack,
    [switch]$List
)
$ErrorActionPreference = "Stop"
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class NeoShot {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr value);

    public class Win { public IntPtr Handle; public string Title; public int W, H, ClientW, ClientH; public bool Minimized; }

    public static void DpiAware() { try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch { } }

    public static List<Win> Windows(uint pid) {
        var list = new List<Win>();
        EnumWindows((h, l) => {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            RECT w, c; GetWindowRect(h, out w); GetClientRect(h, out c);
            var text = new StringBuilder(256); GetWindowText(h, text, 256);
            list.Add(new Win { Handle = h, Title = text.ToString(), W = w.R - w.L, H = w.B - w.T, ClientW = c.R, ClientH = c.B, Minimized = IsIconic(h) });
            return true;
        }, IntPtr.Zero);
        return list;
    }

    // SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
    public static void SetClientSize(Win win, int w, int h) {
        SetWindowPos(win.Handle, IntPtr.Zero, 0, 0, w + (win.W - win.ClientW), h + (win.H - win.ClientH), 0x16);
    }

    // HWND_BOTTOM, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
    public static void ToBack(Win win) { SetWindowPos(win.Handle, new IntPtr(1), 0, 0, 0, 0, 0x13); }

    public static int[] Capture(IntPtr hWnd, string path) {
        RECT c; GetClientRect(hWnd, out c);
        using (var bmp = new Bitmap(c.R, c.B, PixelFormat.Format32bppArgb)) {
            using (var g = Graphics.FromImage(bmp)) {
                IntPtr dc = g.GetHdc();
                // PW_CLIENTONLY | PW_RENDERFULLCONTENT
                bool ok = PrintWindow(hWnd, dc, 3);
                g.ReleaseHdc(dc);
                if (!ok) throw new Exception("PrintWindow failed");
            }
            // PrintWindow leaves alpha at 0: write an opaque 24-bit PNG.
            using (var opaque = bmp.Clone(new Rectangle(0, 0, bmp.Width, bmp.Height), PixelFormat.Format24bppRgb))
                opaque.Save(path, ImageFormat.Png);
            return new[] { c.R, c.B };
        }
    }
}
'@
[NeoShot]::DpiAware()

function Find-Window {
    $all = [NeoShot]::Windows([uint32]$ProcessId)
    if ($Title) { $all = $all | Where-Object { $_.Title -like "*$Title*" } }
    $all | Sort-Object { $_.ClientW * $_.ClientH } -Descending | Select-Object -First 1
}

if ($List) {
    [NeoShot]::Windows([uint32]$ProcessId) | ForEach-Object { "{0}  client {1}x{2}  window {3}x{4}  minimized={5}  '{6}'" -f $_.Handle, $_.ClientW, $_.ClientH, $_.W, $_.H, $_.Minimized, $_.Title }
    return
}
if (-not $Out) { throw "-Out <file.png> is required" }
$win = Find-Window
if (-not $win) { throw "process $ProcessId has no visible window$(if ($Title) { " titled *$Title*" })" }
if ($win.Minimized) { throw "the window is minimized: PrintWindow can't read it" }

if ($ClientSize) {
    if ($ClientSize -notmatch '^(\d+)x(\d+)$') { throw "-ClientSize wants <w>x<h>" }
    $w = [int]$Matches[1]; $h = [int]$Matches[2]
    if ($win.ClientW -ne $w -or $win.ClientH -ne $h) {
        [NeoShot]::SetClientSize($win, $w, $h)
        Start-Sleep -Milliseconds $SettleMs
        $win = Find-Window
    }
    if ($win.ClientW -ne $w -or $win.ClientH -ne $h) { throw "client area is $($win.ClientW)x$($win.ClientH), wanted $ClientSize" }
}
if ($ToBack) { [NeoShot]::ToBack($win) }

$size = [NeoShot]::Capture($win.Handle, $Out)
"saved $Out ($($size[0])x$($size[1]), '$($win.Title)')"
