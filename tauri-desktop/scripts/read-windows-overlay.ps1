[CmdletBinding(DefaultParameterSetName = 'Once')]
param(
    [Parameter(Mandatory = $true)][ValidateRange(1, 2147483647)][int]$OwnerProcessId,
    [Parameter(ParameterSetName = 'Interactive', Mandatory = $true)][switch]$Interactive,
    [Parameter(ParameterSetName = 'Watch', Mandatory = $true)][ValidateRange(1, 1800)][int]$WatchSeconds,
    [Parameter(ParameterSetName = 'Watch')][ValidateRange(1, 2147483647)][int]$GameProcessId
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class WfHelperOverlayProbe {
    public class Panel {
        public string Text;
        public bool Visible;
        public long ExtendedStyle;
        public int Left;
        public int Top;
        public int Width;
        public int Height;
        public int? Alpha;
    }

    public class ClientBounds {
        public int Left;
        public int Top;
        public int Width;
        public int Height;
    }

    private delegate bool EnumProc(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc callback, IntPtr data);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder value, int capacity);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd, StringBuilder value, int capacity);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [StructLayout(LayoutKind.Sequential)] private struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] private struct Point { public int X, Y; }
    [DllImport("user32.dll")] private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] private static extern bool GetClientRect(IntPtr hwnd, out Rect bounds);
    [DllImport("user32.dll")] private static extern bool ClientToScreen(IntPtr hwnd, ref Point origin);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr hwnd, out Rect bounds);
    [DllImport("user32.dll")] private static extern bool GetLayeredWindowAttributes(IntPtr hwnd, IntPtr color, out byte alpha, out uint flags);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] private static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);

    public static uint ForegroundProcessId() {
        uint processId;
        GetWindowThreadProcessId(GetForegroundWindow(), out processId);
        return processId;
    }

    public static IntPtr UsePhysicalPixels() {
        return SetThreadDpiAwarenessContext(new IntPtr(-4));
    }

    public static void RestoreDpiContext(IntPtr previous) {
        if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous);
    }

    public static ClientBounds ReadClient(IntPtr hwnd) {
        Rect bounds;
        var origin = new Point();
        if (hwnd == IntPtr.Zero || !GetClientRect(hwnd, out bounds) || !ClientToScreen(hwnd, ref origin)) {
            return null;
        }
        return new ClientBounds {
            Left = origin.X,
            Top = origin.Y,
            Width = bounds.Right - bounds.Left,
            Height = bounds.Bottom - bounds.Top,
        };
    }

    public static Panel[] Read(uint owner) {
        var matches = new List<Panel>();
        EnumWindows((hwnd, data) => {
            uint pid;
            GetWindowThreadProcessId(hwnd, out pid);
            if (pid != owner) return true;
            var name = new StringBuilder(128);
            GetClassName(hwnd, name, name.Capacity);
            if (name.ToString() != "WFHelperRustOverlay") return true;
            var text = new StringBuilder(4096);
            GetWindowText(hwnd, text, text.Capacity);
            Rect bounds;
            if (!GetWindowRect(hwnd, out bounds)) return true;
            byte alpha;
            uint flags;
            bool hasAlpha = GetLayeredWindowAttributes(hwnd, IntPtr.Zero, out alpha, out flags)
                && (flags & 2) != 0;
            matches.Add(new Panel {
                Text = text.ToString(),
                Visible = IsWindowVisible(hwnd),
                ExtendedStyle = GetWindowLongPtr(hwnd, -20).ToInt64(),
                Left = bounds.Left,
                Top = bounds.Top,
                Width = bounds.Right - bounds.Left,
                Height = bounds.Bottom - bounds.Top,
                Alpha = hasAlpha ? (int?)alpha : null,
            });
            return true;
        }, IntPtr.Zero);
        return matches.ToArray();
    }
}
'@

if ($PSCmdlet.ParameterSetName -eq 'Watch') {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $previous = $null
    do {
        $dpiContext = [WfHelperOverlayProbe]::UsePhysicalPixels()
        try {
            $observation = [ordered]@{
                foregroundProcessId = [WfHelperOverlayProbe]::ForegroundProcessId()
                panels = @([WfHelperOverlayProbe]::Read($OwnerProcessId) | Sort-Object Left, Top)
            }
            if ($GameProcessId) {
                $game = Get-Process -Id $GameProcessId -ErrorAction SilentlyContinue
                $observation['gameClient'] = if ($game) {
                    [WfHelperOverlayProbe]::ReadClient($game.MainWindowHandle)
                }
            }
        } finally {
            [WfHelperOverlayProbe]::RestoreDpiContext($dpiContext)
        }
        $current = ConvertTo-Json -Compress -EscapeHandling EscapeNonAscii -InputObject $observation
        if ($current -ne $previous) {
            $observation['time'] = [DateTimeOffset]::UtcNow.ToString('o')
            [Console]::WriteLine((ConvertTo-Json -Compress -EscapeHandling EscapeNonAscii -InputObject $observation))
            $previous = $current
        }
        if (-not (Get-Process -Id $OwnerProcessId -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 125
    } while ($timer.Elapsed.TotalSeconds -lt $WatchSeconds)
    return
}

do {
    if ($Interactive) {
        if ([Console]::ReadLine() -ne 'read') { break }
    }
    $result = ConvertTo-Json -Compress -EscapeHandling EscapeNonAscii -InputObject @([WfHelperOverlayProbe]::Read($OwnerProcessId))
    [Console]::WriteLine($result)
} while ($Interactive)
