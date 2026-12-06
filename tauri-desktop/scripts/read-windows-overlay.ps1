param([Parameter(Mandatory = $true)][int]$OwnerProcessId)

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
        public int Width;
    }

    private delegate bool EnumProc(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc callback, IntPtr data);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder value, int capacity);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd, StringBuilder value, int capacity);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
    [StructLayout(LayoutKind.Sequential)] private struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr hwnd, out Rect bounds);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] private static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);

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
            GetWindowRect(hwnd, out bounds);
            matches.Add(new Panel {
                Text = text.ToString(),
                Visible = IsWindowVisible(hwnd),
                ExtendedStyle = GetWindowLongPtr(hwnd, -20).ToInt64(),
                Width = bounds.Right - bounds.Left,
            });
            return true;
        }, IntPtr.Zero);
        return matches.ToArray();
    }
}
'@

ConvertTo-Json -Compress -EscapeHandling EscapeNonAscii -InputObject @([WfHelperOverlayProbe]::Read($OwnerProcessId))
