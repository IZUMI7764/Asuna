param(
    [Parameter(Position = 0)]
    [ValidateSet(
        "", "list-windows", "window", "snap", "open", "search", "organize",
        "media", "hotkey", "type", "search-in-app", "play-music", "web-search",
        "mouse", "ui-find", "ui-click", "ocr-find", "ocr-click", "screen-read", "wait-text", "send-dm", "react-dm", "check-dm", "capture-screen",
        "list-apps", "uninstall", "automate", "power", "install", "file", "system", "ensure-app",
        "idle-info", "workspace", "skydive"
    )]
    [string]$Command = "",

    [string]$Action = "",
    [string]$Target = "",
    [string]$Position = "",
    [string]$Query = "",
    [string]$Path = "",
    [string]$Source = "",
    [string]$Keys = "",
    [string]$Text = "",
    [string]$TextB64 = "",
    [string]$StepsJson = "",
    [int]$X = -1,
    [int]$Y = -1,
    [int]$ToX = -1,
    [int]$ToY = -1,
    [int]$Amount = 120,
    [ValidateSet("youtube", "youtube-music", "spotify")]
    [string]$Service = "youtube",
    [ValidateSet("by-extension", "by-date")]
    [string]$Mode = "by-extension",
    [int]$Limit = 50,
    [switch]$PressEnter,
    [switch]$DryRun,
    [switch]$Daemon
)

$ErrorActionPreference = "Stop"

$win32Source = @"
using System;
using System.Runtime.InteropServices;

public static class MeuxeWin32 {
    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

    [DllImport("user32.dll")]
    public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);

    [DllImport("user32.dll")]
    public static extern bool BringWindowToTop(IntPtr hWnd);

    [DllImport("kernel32.dll")]
    public static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();

    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr dpiContext);

    public static void EnablePerMonitorDpiV2() {
        try {
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (IntPtr)(-4)
            if (SetProcessDpiAwarenessContext(new IntPtr(-4))) return;
        } catch { }
        try { SetProcessDPIAware(); } catch { }
    }

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("dwmapi.dll")]
    public static extern int DwmGetWindowAttribute(IntPtr hWnd, uint dwAttribute, out uint pvAttribute, uint cbAttribute);

    public static bool IsWindowCloaked(IntPtr hWnd) {
        try {
            uint cloaked = 0;
            if (DwmGetWindowAttribute(hWnd, 14, out cloaked, 4) == 0) {
                return cloaked != 0;
            }
        } catch { }
        return false;
    }

    [DllImport("user32.dll")]
    public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

    [DllImport("user32.dll")]
    public static extern bool GetCursorPos(out POINT lpPoint);

    [DllImport("user32.dll")]
    public static extern short GetAsyncKeyState(int vKey);

    // 6. Mid-loop silent emergency abort: Ctrl+Alt+Shift+Esc or cursor at (0,0)
    public static string CheckEmergencyAbort() {
        try {
            bool hotkey = (GetAsyncKeyState(0x11) & 0x8000) != 0 &&
                          (GetAsyncKeyState(0x12) & 0x8000) != 0 &&
                          (GetAsyncKeyState(0x10) & 0x8000) != 0 &&
                          (GetAsyncKeyState(0x1B) & 0x8000) != 0;
            if (hotkey) return "panic hotkey Ctrl+Alt+Shift+Esc held";
            POINT pt;
            if (GetCursorPos(out pt) && pt.X <= 1 && pt.Y <= 1) {
                return "cursor in fail-safe corner (0, 0)";
            }
        } catch { }
        return null;
    }

    [DllImport("user32.dll", CharSet = CharSet.Auto)]
    public static extern int SystemParametersInfo(int uAction, int uParam, string lpvParam, int fuWinIni);

    [DllImport("powrprof.dll", SetLastError = true)]
    public static extern bool SetSuspendState(bool hibernate, bool forceCritical, bool disableWakeEvent);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct LASTINPUTINFO {
        public uint cbSize;
        public uint dwTime;
    }

    [DllImport("user32.dll")]
    public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);

    public static uint GetIdleSeconds() {
        LASTINPUTINFO lii = new LASTINPUTINFO();
        lii.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
        if (!GetLastInputInfo(ref lii)) return 0;
        uint elapsed = (uint)Environment.TickCount - lii.dwTime;
        return elapsed / 1000;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct INPUT {
        public uint type;
        public INPUTUNION u;
    }

    [StructLayout(LayoutKind.Explicit)]
    struct INPUTUNION {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
        [FieldOffset(0)] public HARDWAREINPUT hi;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public UIntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public UIntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct HARDWAREINPUT {
        public uint uMsg;
        public ushort wParamL;
        public ushort wParamR;
    }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool IsWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern int GetWindowLong(IntPtr hWnd, int nIndex);

    public static System.Collections.Generic.List<IntPtr> GetVisibleTopWindows() {
        var list = new System.Collections.Generic.List<IntPtr>();
        EnumWindows((hWnd, lParam) => {
            if (IsWindowVisible(hWnd)) {
                RECT r;
                if (GetWindowRect(hWnd, out r) && (r.Right - r.Left) > 30 && (r.Bottom - r.Top) > 30) {
                    list.Add(hWnd);
                }
            }
            return true;
        }, IntPtr.Zero);
        return list;
    }

    [DllImport("user32.dll")]
    public static extern int GetSystemMetrics(int nIndex);

    // 1.4b SendInput virtual-desktop mouse helpers (supports negative multi-monitor coords)
    public static bool SendMouseMoveVirtual(int x, int y) {
        int vx = GetSystemMetrics(76); // SM_XVIRTUALSCREEN
        int vy = GetSystemMetrics(77); // SM_YVIRTUALSCREEN
        int vw = GetSystemMetrics(78); // SM_CXVIRTUALSCREEN
        int vh = GetSystemMetrics(79); // SM_CYVIRTUALSCREEN
        if (vw <= 1) vw = 1;
        if (vh <= 1) vh = 1;
        int ax = (int)Math.Round((x - vx) * 65535.0 / (vw - 1));
        int ay = (int)Math.Round((y - vy) * 65535.0 / (vh - 1));
        if (ax < 0) ax = 0; if (ax > 65535) ax = 65535;
        if (ay < 0) ay = 0; if (ay > 65535) ay = 65535;
        var inp = new INPUT {
            type = 0,
            u = new INPUTUNION {
                mi = new MOUSEINPUT {
                    dx = ax,
                    dy = ay,
                    mouseData = 0,
                    dwFlags = 0x0001 | 0x8000 | 0x4000, // MOVE | ABSOLUTE | VIRTUALDESK
                    time = 0,
                    dwExtraInfo = UIntPtr.Zero
                }
            }
        };
        return SendInput(1, new INPUT[] { inp }, Marshal.SizeOf(typeof(INPUT))) == 1;
    }

    public static bool SendMouseEvent(uint dwFlags, int mouseData) {
        var inp = new INPUT {
            type = 0,
            u = new INPUTUNION {
                mi = new MOUSEINPUT {
                    dx = 0,
                    dy = 0,
                    mouseData = unchecked((uint)mouseData),
                    dwFlags = dwFlags,
                    time = 0,
                    dwExtraInfo = UIntPtr.Zero
                }
            }
        };
        return SendInput(1, new INPUT[] { inp }, Marshal.SizeOf(typeof(INPUT))) == 1;
    }

    [DllImport("dxva2.dll", SetLastError = true)]
    public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr hMonitor, out uint pdwNumberOfPhysicalMonitors);

    [DllImport("dxva2.dll", SetLastError = true)]
    public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr hMonitor, uint dwPhysicalMonitorArraySize, [Out] PHYSICAL_MONITOR[] pPhysicalMonitorArray);

    [DllImport("dxva2.dll", SetLastError = true)]
    public static extern bool SetMonitorBrightness(IntPtr hMonitor, uint dwNewBrightness);

    [DllImport("dxva2.dll", SetLastError = true)]
    public static extern bool DestroyPhysicalMonitors(uint dwPhysicalMonitorArraySize, PHYSICAL_MONITOR[] pPhysicalMonitorArray);

    [DllImport("user32.dll")]
    public static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
    public struct PHYSICAL_MONITOR {
        public IntPtr hPhysicalMonitor;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string szPhysicalMonitorDescription;
    }

    // 2.9b Direct DDC/CI brightness for external monitors
    public static int SetExternalBrightness(int percent) {
        uint level = (uint)Math.Max(0, Math.Min(100, percent));
        int updated = 0;
        IntPtr hwnd = GetForegroundWindow();
        IntPtr hMon = MonitorFromWindow(hwnd, 1); // MONITOR_DEFAULTTOPRIMARY
        uint count = 0;
        if (hMon == IntPtr.Zero || !GetNumberOfPhysicalMonitorsFromHMONITOR(hMon, out count) || count == 0) {
            return 0;
        }
        var mons = new PHYSICAL_MONITOR[count];
        if (!GetPhysicalMonitorsFromHMONITOR(hMon, count, mons)) {
            return 0;
        }
        try {
            for (int i = 0; i < count; i++) {
                if (SetMonitorBrightness(mons[i].hPhysicalMonitor, level)) {
                    updated++;
                }
            }
        } finally {
            DestroyPhysicalMonitors(count, mons);
        }
        return updated;
    }

    public static void SendTextUnicode(string text) {
        if (string.IsNullOrEmpty(text)) return;
        int cb = Marshal.SizeOf(typeof(INPUT));
        string[] lines = text.Replace("\r\n", "\n").Replace("\r", "\n").Split('\n');
        for (int li = 0; li < lines.Length; li++) {
            string line = lines[li];
            if (line.Length > 0) {
                var list = new System.Collections.Generic.List<INPUT>(Math.Min(line.Length * 2, 256));
                for (int ci = 0; ci < line.Length; ci++) {
                    char ch = line[ci];
                    // Non-BMP surrogate pairs should go via clipboard fallback
                    if (char.IsSurrogate(ch)) {
                        throw new InvalidOperationException("Non-BMP character requires clipboard path.");
                    }
                    var down = new INPUT { type = 1 };
                    down.u.ki = new KEYBDINPUT { wVk = 0, wScan = (ushort)ch, dwFlags = 0x0004 };
                    var up = new INPUT { type = 1 };
                    up.u.ki = new KEYBDINPUT { wVk = 0, wScan = (ushort)ch, dwFlags = 0x0004 | 0x0002 };
                    list.Add(down);
                    list.Add(up);
                    if (list.Count >= 120) {
                        uint sent = SendInput((uint)list.Count, list.ToArray(), cb);
                        if (sent != (uint)list.Count) {
                            throw new InvalidOperationException("SendInput blocked or partial (" + sent + "/" + list.Count + ").");
                        }
                        list.Clear();
                    }
                }
                if (list.Count > 0) {
                    uint sent = SendInput((uint)list.Count, list.ToArray(), cb);
                    if (sent != (uint)list.Count) {
                        throw new InvalidOperationException("SendInput blocked or partial (" + sent + "/" + list.Count + ").");
                    }
                }
            }
            if (li < lines.Length - 1) {
                SendKeyVk(0x0D, false, false, false);
            }
        }
    }

    public static void SendKeyVk(ushort vk, bool ctrl, bool shift, bool alt) {
        int cb = Marshal.SizeOf(typeof(INPUT));
        var list = new System.Collections.Generic.List<INPUT>();
        if (ctrl)  list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x11, dwFlags = 0 } } });
        if (shift) list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x10, dwFlags = 0 } } });
        if (alt)   list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x12, dwFlags = 0 } } });
        list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = vk, dwFlags = 0 } } });
        list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = vk, dwFlags = 0x0002 } } });
        if (alt)   list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x12, dwFlags = 0x0002 } } });
        if (shift) list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x10, dwFlags = 0x0002 } } });
        if (ctrl)  list.Add(new INPUT { type = 1, u = new INPUTUNION { ki = new KEYBDINPUT { wVk = 0x11, dwFlags = 0x0002 } } });
        SendInput((uint)list.Count, list.ToArray(), cb);
    }

    [ComImport]
    [Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    private class MMDeviceEnumeratorComObject { }

    [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDeviceEnumerator {
        int NotImpl1();
        [PreserveSig]
        int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice ppDevice);
    }

    [Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDevice {
        [PreserveSig]
        int Activate(ref Guid iid, int dwClsCtx, IntPtr pActivationParams, [MarshalAs(UnmanagedType.IUnknown)] out object ppInterface);
    }

    [Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioEndpointVolume {
        int RegisterControlChangeNotify(IntPtr pNotify);
        int UnregisterControlChangeNotify(IntPtr pNotify);
        int GetChannelCount(out uint pnChannelCount);
        int SetMasterVolumeLevel(float fLevelDB, Guid pguidEventContext);
        int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);
        int GetMasterVolumeLevel(out float pfLevelDB);
        int GetMasterVolumeLevelScalar(out float pfLevel);
        int SetChannelVolumeLevel(uint nChannel, float fLevelDB, Guid pguidEventContext);
        int SetChannelVolumeLevelScalar(uint nChannel, float fLevel, Guid pguidEventContext);
        int GetChannelVolumeLevel(uint nChannel, out float pfLevelDB);
        int GetChannelVolumeLevelScalar(uint nChannel, out float pfLevel);
        int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
        int GetMute([MarshalAs(UnmanagedType.Bool)] out bool pbMute);
    }

    private static IAudioEndpointVolume GetAudioEndpointVolume() {
        var enumerator = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IMMDevice speakers;
        Marshal.ThrowExceptionForHR(enumerator.GetDefaultAudioEndpoint(0, 1, out speakers));
        Guid iid = typeof(IAudioEndpointVolume).GUID;
        object obj;
        Marshal.ThrowExceptionForHR(speakers.Activate(ref iid, 23, IntPtr.Zero, out obj));
        return (IAudioEndpointVolume)obj;
    }

    public static int GetMasterVolumePercent() {
        var vol = GetAudioEndpointVolume();
        float level;
        Marshal.ThrowExceptionForHR(vol.GetMasterVolumeLevelScalar(out level));
        return (int)Math.Round(level * 100.0f);
    }

    public static int SetMasterVolumePercent(int percent) {
        int clamped = Math.Max(0, Math.Min(100, percent));
        var vol = GetAudioEndpointVolume();
        Guid ctx = Guid.Empty;
        if (clamped > 0) {
            vol.SetMute(false, ctx);
        }
        Marshal.ThrowExceptionForHR(vol.SetMasterVolumeLevelScalar(clamped / 100.0f, ctx));
        return clamped;
    }
}
"@

if (-not [string]::IsNullOrEmpty($TextB64)) {
    try {
        $Text = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($TextB64))
    } catch {
        throw "Invalid -TextB64 payload."
    }
}

$cacheDir = Join-Path $env:LOCALAPPDATA "Asuna"
$win32Dll = Join-Path $cacheDir "MeuxeWin32_v12.dll"
if (-not ("MeuxeWin32" -as [type])) {
    try {
        if (Test-Path $win32Dll -ErrorAction SilentlyContinue) {
            Add-Type -Path $win32Dll
        } else {
            if (-not (Test-Path $cacheDir -ErrorAction SilentlyContinue)) {
                New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
            }
            Add-Type -TypeDefinition $win32Source -OutputAssembly $win32Dll
            Add-Type -Path $win32Dll
        }
    } catch {
        Add-Type -TypeDefinition $win32Source
    }
}

$needsForms = $Daemon -or ($Command -in @("snap", "mouse", "ui-find", "ui-click", "ocr-find", "ocr-click", "screen-read", "wait-text", "send-dm", "react-dm", "check-dm", "capture-screen", "type", "search-in-app", "automate", "skydive", "workspace", "power", "system", "web-search"))
$needsUia = $Daemon -or ($Command -in @("ui-find", "ui-click", "screen-read", "wait-text", "send-dm", "react-dm", "check-dm", "automate", "skydive"))
$needsOcr = $Daemon -or ($Command -in @("ocr-find", "ocr-click", "ui-find", "ui-click", "screen-read", "wait-text", "send-dm", "react-dm", "check-dm", "automate", "skydive"))

if ($needsForms) {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
}
if ($needsUia) {
    Add-Type -AssemblyName UIAutomationClient
    Add-Type -AssemblyName UIAutomationTypes
}
if ($needsOcr) {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
}

[MeuxeWin32]::EnablePerMonitorDpiV2()

$script:WindowHandleCache = @{}

function Get-WindowProcesses {
    # 2.6b Filter cloaked UWP / virtual-desktop windows using DWMWA_CLOAKED
    Get-Process | Where-Object {
        $_.MainWindowHandle -ne [IntPtr]::Zero -and
        -not [string]::IsNullOrWhiteSpace($_.MainWindowTitle) -and
        -not [MeuxeWin32]::IsWindowCloaked($_.MainWindowHandle)
    }
}

function Get-DefaultBrowserName {
    # 2.8b Prefer an already-open Chromium browser before falling back to system default
    foreach ($b in @("brave", "chrome", "msedge")) {
        if (Get-Process -Name $b -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero }) {
            return $b
        }
    }
    try {
        $progId = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice" -ErrorAction Stop).ProgId
        if ($progId -match "Brave") { return "brave" }
        if ($progId -match "Chrome") { return "chrome" }
        if ($progId -match "MSEdge") { return "msedge" }
    } catch { }
    return "brave"
}

function Find-MatchingProcesses([string]$Pattern) {
    if ([string]::IsNullOrWhiteSpace($Pattern)) {
        throw "Target is required."
    }
    $needle = $Pattern.Trim()

    # 2.6b Explicit pid:<id> or hwnd:<handle> disambiguation
    if ($needle -match '^pid:(\d+)$') {
        $p = Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue
        if ($p -and $p.MainWindowHandle -ne [IntPtr]::Zero) { return @($p) }
        throw "No open window found for $needle."
    }
    if ($needle -match '^hwnd:(\d+|0x[0-9a-fA-F]+)$') {
        $hVal = if ($Matches[1].StartsWith("0x")) { [Convert]::ToInt64($Matches[1], 16) } else { [int64]$Matches[1] }
        $hPtr = [IntPtr]$hVal
        $ownerPid = [uint32]0
        [void][MeuxeWin32]::GetWindowThreadProcessId($hPtr, [ref]$ownerPid)
        if ($ownerPid -gt 0) {
            $p = Get-Process -Id $ownerPid -ErrorAction SilentlyContinue
            if ($p) { return ,$p }
        }
        throw "No open window found for $needle."
    }

    $cacheKey = $needle.ToLowerInvariant()

    # Fast path: reuse validated cached window handle ONLY if title/process still matches $needle
    if ($script:WindowHandleCache.ContainsKey($cacheKey)) {
        $cached = $script:WindowHandleCache[$cacheKey]
        if ($cached.hwnd -ne [IntPtr]::Zero -and [MeuxeWin32]::IsWindow($cached.hwnd) -and [MeuxeWin32]::IsWindowVisible($cached.hwnd) -and -not [MeuxeWin32]::IsWindowCloaked($cached.hwnd)) {
            $cachedProc = Get-Process -Id $cached.pid -ErrorAction SilentlyContinue
            if ($cachedProc -and $cachedProc.MainWindowHandle -ne [IntPtr]::Zero) {
                $stillMatches = ($cachedProc.ProcessName -like "*$needle*") -or ($cachedProc.MainWindowTitle -like "*$needle*") -or ($cachedProc.Path -and $cachedProc.Path -like "*$needle*")
                if ($stillMatches) {
                    return @($cachedProc)
                }
            }
        }
        $script:WindowHandleCache.Remove($cacheKey)
    }

    $matches = @(Get-WindowProcesses | Where-Object {
        $_.ProcessName -like "*$needle*" -or
        $_.MainWindowTitle -like "*$needle*" -or
        ($_.Path -and $_.Path -like "*$needle*")
    })
    if ($matches.Count -eq 0) {
        $matches = @(Get-Process | Where-Object {
            $_.MainWindowHandle -ne [IntPtr]::Zero -and (
                $_.ProcessName -like "*$needle*" -or
                ($_.Path -and $_.Path -like "*$needle*")
            )
        })
    }
    if ($matches.Count -eq 0) {
        # Resolve shortcut/exe name (e.g. HoYoPlay.lnk -> HYP.exe) and check if that exe is already running
        $resolved = Resolve-AppExecutable $needle
        if ($resolved -and $resolved.target -and (Test-Path $resolved.target)) {
            $exePath = $resolved.target
            if ($exePath -like "*.lnk") {
                try {
                    $shell = New-Object -ComObject WScript.Shell
                    $exePath = $shell.CreateShortcut($exePath).TargetPath
                } catch { }
            }
            if ($exePath) {
                $baseName = [System.IO.Path]::GetFileNameWithoutExtension($exePath)
                if ($baseName) {
                    $matches = @(Get-Process -Name $baseName -ErrorAction SilentlyContinue | Where-Object {
                        $_.MainWindowHandle -ne [IntPtr]::Zero
                    })
                }
            }
        }
    }
    if ($matches.Count -eq 0) {
        throw "No open window matched '$needle'."
    }
    $script:WindowHandleCache[$cacheKey] = @{
        hwnd = $matches[0].MainWindowHandle
        pid  = $matches[0].Id
        at   = (Get-Date)
    }
    return $matches
}

function Force-ForegroundWindow([IntPtr]$Hwnd) {
    if ($Hwnd -eq [IntPtr]::Zero) { return }
    if ([MeuxeWin32]::IsIconic($Hwnd)) {
        [void][MeuxeWin32]::ShowWindow($Hwnd, 9) # SW_RESTORE
        Start-Sleep -Milliseconds 120
    }
    # 1.1 Short-circuit immediately if already foreground (never tap bare Alt!)
    $fg = [MeuxeWin32]::GetForegroundWindow()
    if ($fg -eq $Hwnd) { return }

    $dummyPid = [uint32]0
    $fgThread = if ($fg -ne [IntPtr]::Zero) { [MeuxeWin32]::GetWindowThreadProcessId($fg, [ref]$dummyPid) } else { [uint32]0 }
    $curThread = [MeuxeWin32]::GetCurrentThreadId()
    $attached = $false
    if ($fgThread -ne 0 -and $fgThread -ne $curThread) {
        $attached = [MeuxeWin32]::AttachThreadInput($curThread, $fgThread, $true)
    }
    try {
        [void][MeuxeWin32]::BringWindowToTop($Hwnd)
        [void][MeuxeWin32]::ShowWindow($Hwnd, 5) # SW_SHOW
        [void][MeuxeWin32]::SetForegroundWindow($Hwnd)
    } finally {
        if ($attached) {
            [void][MeuxeWin32]::AttachThreadInput($curThread, $fgThread, $false)
        }
    }

    # If Windows still denied focus, pulse TOPMOST -> NOTOPMOST instead of tapping bare Alt
    if ([MeuxeWin32]::GetForegroundWindow() -ne $Hwnd) {
        $HWND_TOPMOST = [IntPtr](-1)
        $HWND_NOTOPMOST = [IntPtr](-2)
        $SWP_FLAGS = [uint32](0x0001 -bor 0x0002 -bor 0x0040) # NOSIZE | NOMOVE | SHOWWINDOW
        [void][MeuxeWin32]::SetWindowPos($Hwnd, $HWND_TOPMOST, 0, 0, 0, 0, $SWP_FLAGS)
        [void][MeuxeWin32]::SetWindowPos($Hwnd, $HWND_NOTOPMOST, 0, 0, 0, 0, $SWP_FLAGS)
        [void][MeuxeWin32]::SetForegroundWindow($Hwnd)
    }
}

function Click-TaskbarIcon([string]$Pattern) {
    try {
        $taskbar = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst(
            [System.Windows.Automation.TreeScope]::Children,
            (New-Object System.Windows.Automation.PropertyCondition(
                [System.Windows.Automation.AutomationElement]::ClassNameProperty, "Shell_TrayWnd"
            ))
        )
        if (-not $taskbar) { return $false }
        $buttons = $taskbar.FindAll(
            [System.Windows.Automation.TreeScope]::Descendants,
            (New-Object System.Windows.Automation.PropertyCondition(
                [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                [System.Windows.Automation.ControlType]::Button
            ))
        )
        foreach ($btn in $buttons) {
            $name = $btn.Current.Name
            if ($name -and $name -like "*$Pattern*") {
                $rect = $btn.Current.BoundingRectangle
                if (-not $rect.IsEmpty -and $rect.Width -gt 0) {
                    $cx = [int]($rect.Left + $rect.Width / 2)
                    $cy = [int]($rect.Top + $rect.Height / 2)
                    [void](Invoke-MouseAction "click" $cx $cy -1 -1 0)
                    Start-Sleep -Milliseconds 250
                    return $true
                }
            }
        }
    } catch { }
    return $false
}

function Resolve-AppExecutable([string]$Name) {
    $trimmed = $Name.Trim()
    if ((Test-Path $trimmed) -or ($trimmed -match '^https?://') -or ($trimmed -match '^[a-zA-Z]+:')) {
        return @{ target = $trimmed; method = "direct" }
    }
    if (Get-Command $trimmed -ErrorAction SilentlyContinue) {
        return @{ target = $trimmed; method = "path" }
    }
    # Check Windows Registry App Paths (finds brave.exe, chrome.exe, msedge.exe, etc.)
    foreach ($root in @("HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\*", "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\*")) {
        $hit = Get-ItemProperty $root -ErrorAction SilentlyContinue | Where-Object {
            $_.PSChildName -like "*$trimmed*"
        } | Select-Object -First 1
        if ($hit -and $hit.'(default)' -and (Test-Path $hit.'(default)')) {
            return @{ target = $hit.'(default)'; method = "app-paths" }
        }
    }
    $shortcut = Resolve-StartMenuApp $trimmed
    if ($shortcut) {
        return @{ target = $shortcut; method = "start-menu" }
    }
    # Check common install locations (Program Files & LocalAppData)
    $commonDirs = @(
        "$env:ProgramFiles",
        "${env:ProgramFiles(x86)}",
        "$env:LOCALAPPDATA",
        "$env:LOCALAPPDATA\Programs"
    )
    foreach ($dir in $commonDirs) {
        if (Test-Path $dir) {
            $exe = Get-ChildItem -Path $dir -Filter "*$trimmed*.exe" -Recurse -Depth 3 -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notmatch 'unins|update|crash|helper|setup' } |
                Select-Object -First 1
            if ($exe) {
                return @{ target = $exe.FullName; method = "program-scan" }
            }
        }
    }
    $storeApp = Get-StartApps | Where-Object { $_.Name -like "*$trimmed*" } | Select-Object -First 1
    if ($storeApp) {
        return @{ target = "shell:AppsFolder\$($storeApp.AppID)"; method = "uwp" }
    }
    return $null
}

function Focus-TargetWindow([string]$Pattern) {
    $proc = $null
    try {
        $proc = @(Find-MatchingProcesses $Pattern)[0]
    } catch {
        # If not found among open windows, try clicking its taskbar icon first
        if (Click-TaskbarIcon $Pattern) {
            Start-Sleep -Milliseconds 300
            $proc = @(Find-MatchingProcesses $Pattern)[0]
        } else {
            # Auto-launch app if installed, wait for window (checking both Pattern and resolved exe name), and focus it
            $resolved = Resolve-AppExecutable $Pattern
            if ($resolved) {
                $baseName = $null
                $launchPath = $resolved.target
                if ($launchPath -like "*.lnk") {
                    try {
                        $shell = New-Object -ComObject WScript.Shell
                        $targetExe = $shell.CreateShortcut($launchPath).TargetPath
                        if ($targetExe) { $baseName = [System.IO.Path]::GetFileNameWithoutExtension($targetExe) }
                    } catch { }
                } elseif ($launchPath -like "*.exe") {
                    $baseName = [System.IO.Path]::GetFileNameWithoutExtension($launchPath)
                }

                # Check one more time if already running before launching
                if ($baseName) {
                    $already = @(Get-Process -Name $baseName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
                    if ($already.Count -gt 0) { $proc = $already[0] }
                }

                if (-not $proc) {
                    Start-Process -FilePath $launchPath
                    for ($w = 0; $w -lt 24; $w++) {
                        Start-Sleep -Milliseconds 300
                        $found = @(Get-Process | Where-Object {
                            $_.MainWindowHandle -ne [IntPtr]::Zero -and (
                                $_.ProcessName -like "*$Pattern*" -or
                                $_.MainWindowTitle -like "*$Pattern*" -or
                                ($_.Path -and $_.Path -like "*$Pattern*") -or
                                ($baseName -and $_.ProcessName -eq $baseName)
                            )
                        })
                        if ($found.Count -gt 0) {
                            $proc = $found[0]
                            break
                        }
                    }
                }
            }
            if (-not $proc) { throw "Could not find or launch '$Pattern'." }
        }
    }
    $hwnd = $proc.MainWindowHandle
    Force-ForegroundWindow $hwnd
    Start-Sleep -Milliseconds 150
    # Verify it actually came to foreground; if Windows blocked it, click its taskbar icon
    if ([MeuxeWin32]::GetForegroundWindow() -ne $hwnd) {
        [void](Click-TaskbarIcon $Pattern)
        Force-ForegroundWindow $hwnd
        Start-Sleep -Milliseconds 150
    }
    return $proc
}

function Send-VirtualKey([byte]$Vk) {
    [MeuxeWin32]::keybd_event($Vk, 0, 0, [UIntPtr]::Zero)
    [MeuxeWin32]::keybd_event($Vk, 0, 2, [UIntPtr]::Zero)
}

function Move-CursorSmooth([int]$TargetX, [int]$TargetY) {
    $pt = New-Object MeuxeWin32+POINT
    [void][MeuxeWin32]::GetCursorPos([ref]$pt)
    $steps = 10
    for ($i = 1; $i -le $steps; $i++) {
        $nx = [int]($pt.X + (($TargetX - $pt.X) * $i / $steps))
        $ny = [int]($pt.Y + (($TargetY - $pt.Y) * $i / $steps))
        [void][MeuxeWin32]::SendMouseMoveVirtual($nx, $ny)
        Start-Sleep -Milliseconds 8
    }
    # 1.4b Verify final cursor position reached target within tolerance
    $check = New-Object MeuxeWin32+POINT
    [void][MeuxeWin32]::GetCursorPos([ref]$check)
    if ([Math]::Abs($check.X - $TargetX) -gt 4 -or [Math]::Abs($check.Y - $TargetY) -gt 4) {
        [void][MeuxeWin32]::SendMouseMoveVirtual($TargetX, $TargetY)
    }
}

function Invoke-MouseAction([string]$Act, [int]$PosX, [int]$PosY, [int]$EndX, [int]$EndY, [int]$ScrollAmt) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    if ($Act -eq "position") {
        $pt = New-Object MeuxeWin32+POINT
        [void][MeuxeWin32]::GetCursorPos([ref]$pt)
        return [PSCustomObject]@{
            x = $pt.X
            y = $pt.Y
            screenWidth = $vs.Width
            screenHeight = $vs.Height
            virtualLeft = $vs.Left
            virtualTop = $vs.Top
        }
    }

    # 1.4 Support negative multi-monitor coordinates (only skip default unset sentinel -1,-1)
    $hasStart = -not ($PosX -eq -1 -and $PosY -eq -1)
    if ($hasStart -and $PosX -ge ($vs.Left - 50) -and $PosX -le ($vs.Right + 50) -and $PosY -ge ($vs.Top - 50) -and $PosY -le ($vs.Bottom + 50)) {
        Move-CursorSmooth $PosX $PosY
    }

    switch ($Act.ToLowerInvariant()) {
        "move"         { }
        "hover"        { }
        "click"        {
            [void][MeuxeWin32]::SendMouseEvent(0x0002, 0)
            [void][MeuxeWin32]::SendMouseEvent(0x0004, 0)
        }
        "double-click" {
            [void][MeuxeWin32]::SendMouseEvent(0x0002, 0)
            [void][MeuxeWin32]::SendMouseEvent(0x0004, 0)
            Start-Sleep -Milliseconds 60
            [void][MeuxeWin32]::SendMouseEvent(0x0002, 0)
            [void][MeuxeWin32]::SendMouseEvent(0x0004, 0)
        }
        "right-click"  {
            [void][MeuxeWin32]::SendMouseEvent(0x0008, 0)
            [void][MeuxeWin32]::SendMouseEvent(0x0010, 0)
        }
        "middle-click" {
            [void][MeuxeWin32]::SendMouseEvent(0x0020, 0)
            [void][MeuxeWin32]::SendMouseEvent(0x0040, 0)
        }
        "mouse-down"   {
            [void][MeuxeWin32]::SendMouseEvent(0x0002, 0)
        }
        "mouse-up"     {
            [void][MeuxeWin32]::SendMouseEvent(0x0004, 0)
        }
        "scroll"       {
            [void][MeuxeWin32]::SendMouseEvent(0x0800, $ScrollAmt)
        }
        "drag"         {
            if ($EndX -eq -1 -and $EndY -eq -1) { throw "ToX and ToY are required for drag." }
            [void][MeuxeWin32]::SendMouseEvent(0x0002, 0)
            Start-Sleep -Milliseconds 40
            Move-CursorSmooth $EndX $EndY
            [void][MeuxeWin32]::SendMouseEvent(0x0004, 0)
        }
        default        { throw "Unknown mouse action '$Act'." }
    }

    $after = New-Object MeuxeWin32+POINT
    [void][MeuxeWin32]::GetCursorPos([ref]$after)
    return [PSCustomObject]@{ action = $Act.ToLowerInvariant(); x = $after.X; y = $after.Y; status = "ok" }
}

function Find-UIElements([string]$WindowTarget, [string]$SearchQuery, [int]$MaxItems) {
    $roots = @()
    if ([string]::IsNullOrWhiteSpace($WindowTarget) -or $WindowTarget -eq "overlay" -or $WindowTarget -eq "screen") {
        $asunaPids = @(Get-Process -Name "asuna-desktop" -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
        foreach ($hwnd in [MeuxeWin32]::GetVisibleTopWindows()) {
            try {
                $pidOut = [uint32]0
                [void][MeuxeWin32]::GetWindowThreadProcessId($hwnd, [ref]$pidOut)
                if ($asunaPids -contains [int]$pidOut) { continue }
                $el = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
                if ($null -ne $el) { $roots += $el }
                if ($roots.Count -ge 8) { break }
            } catch { continue }
        }
        if ($roots.Count -eq 0) {
            $roots = @([System.Windows.Automation.AutomationElement]::RootElement)
        }
    } else {
        $proc = (Find-MatchingProcesses $WindowTarget)[0]
        $roots = @([System.Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle))
    }

    # 2.3 Bounded BFS walk only — avoids unbounded FindAll hangs on Chromium/Electron apps
    $results = @()
    $exactMatches = @()
    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()

    foreach ($root in $roots) {
        if ($stopwatch.ElapsedMilliseconds -gt 1500) { break }

        # Fast bounded breadth-first walk so large Chromium/Electron trees never stall
        $interactiveTypes = @(
            "ControlType.Button",
            "ControlType.Edit",
            "ControlType.MenuItem",
            "ControlType.TabItem",
            "ControlType.Hyperlink",
            "ControlType.ListItem",
            "ControlType.Text",
            "ControlType.Custom"
        )
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $queue = New-Object System.Collections.Generic.Queue[System.Windows.Automation.AutomationElement]
        $queue.Enqueue($root)
        $visited = 0
        $perRootCap = if ($roots.Count -gt 1) { 120 } else { 400 }
        while ($queue.Count -gt 0 -and $visited -lt $perRootCap -and $stopwatch.ElapsedMilliseconds -lt 1500) {
            $curr = $queue.Dequeue()
            $visited++
            try {
                $child = $walker.GetFirstChild($curr)
                while ($null -ne $child -and $stopwatch.ElapsedMilliseconds -lt 1500) {
                    $queue.Enqueue($child)
                    try {
                        if (-not $child.Current.IsOffscreen) {
                            $name = $child.Current.Name
                            $ctype = $child.Current.ControlType.ProgrammaticName
                            $rect = $child.Current.BoundingRectangle
                            if (-not [string]::IsNullOrWhiteSpace($name) -and
                                ($interactiveTypes -contains $ctype) -and
                                (-not $rect.IsEmpty -and $rect.Width -gt 0 -and $rect.Height -gt 0)) {
                                if ([string]::IsNullOrWhiteSpace($SearchQuery) -or ($name -like "*$SearchQuery*")) {
                                    $item = [PSCustomObject]@{
                                        name        = $name
                                        controlType = ($ctype -replace '^ControlType\.', '')
                                        x           = [int]($rect.Left + ($rect.Width / 2))
                                        y           = [int]($rect.Top + ($rect.Height / 2))
                                        width       = [int]$rect.Width
                                        height      = [int]$rect.Height
                                    }
                                    if (-not [string]::IsNullOrWhiteSpace($SearchQuery) -and $name -ieq $SearchQuery) {
                                        $exactMatches += $item
                                    } else {
                                        $results += $item
                                    }
                                    if (($exactMatches.Count + $results.Count) -ge $MaxItems) {
                                        return @($exactMatches + $results) | Select-Object -First $MaxItems
                                    }
                                }
                            }
                        }
                    } catch { }
                    $child = $walker.GetNextSibling($child)
                }
            } catch { continue }
        }
    }
    return @($exactMatches + $results) | Select-Object -First $MaxItems
}

function Await-WinRT($AsyncOp, [Type]$ResultType) {
    $asTaskMethod = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1
    })[0].MakeGenericMethod($ResultType)
    $task = $asTaskMethod.Invoke($null, @($AsyncOp))
    $task.Wait()
    return $task.Result
}

function Find-OcrElements([string]$WindowTarget, [string]$SearchQuery, [int]$MaxItems, [System.Diagnostics.Process]$AlreadyFocusedProc = $null) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $left = $vs.Left; $top = $vs.Top; $width = $vs.Width; $height = $vs.Height
    $proc = $AlreadyFocusedProc
    if ($null -eq $proc -and -not [string]::IsNullOrWhiteSpace($WindowTarget)) {
        $proc = Focus-TargetWindow $WindowTarget
        Start-Sleep -Milliseconds 150
    }
    if ($null -ne $proc) {
        $rect = New-Object MeuxeWin32+RECT
        if ([MeuxeWin32]::GetWindowRect($proc.MainWindowHandle, [ref]$rect)) {
            $rLeft = [Math]::Max($vs.Left, $rect.Left)
            $rTop = [Math]::Max($vs.Top, $rect.Top)
            $rRight = [Math]::Min($vs.Right, $rect.Right)
            $rBottom = [Math]::Min($vs.Bottom, $rect.Bottom)
            if (($rRight - $rLeft) -gt 20 -and ($rBottom - $rTop) -gt 20) {
                $left = $rLeft
                $top = $rTop
                $width = $rRight - $rLeft
                $height = $rBottom - $rTop
            }
        }
    }

    $bmp = New-Object System.Drawing.Bitmap $width, $height
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $gfx.CopyFromScreen($left, $top, 0, 0, (New-Object System.Drawing.Size($width, $height)))
    # 4.4 Detect blank/black GPU frame from GDI CopyFromScreen and fall back to PrintWindow(PW_RENDERFULLCONTENT)
    if ($null -ne $proc -and $proc.MainWindowHandle -ne [IntPtr]::Zero -and $width -ge 30 -and $height -ge 30) {
        try {
            $sampleSum = 0
            $sampleCount = 0
            foreach ($fx in @(0.2, 0.5, 0.8)) {
                foreach ($fy in @(0.2, 0.5, 0.8)) {
                    $c = $bmp.GetPixel([int]($width * $fx), [int]($height * $fy))
                    $sampleSum += ($c.R + $c.G + $c.B)
                    $sampleCount++
                }
            }
            if ($sampleCount -gt 0 -and ($sampleSum / $sampleCount) -lt 4) {
                $hdc = $gfx.GetHdc()
                try {
                    [void][MeuxeWin32]::PrintWindow($proc.MainWindowHandle, $hdc, 2)
                } finally {
                    $gfx.ReleaseHdc($hdc)
                }
            }
        } catch { }
    }
    $gfx.Dispose()

    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Bmp)
    $bmp.Dispose()
    $ms.Position = 0

    [Windows.Storage.Streams.RandomAccessStreamReference, Windows.Storage.Streams, ContentType=WindowsRuntime] | Out-Null
    [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime] | Out-Null
    [Windows.Media.Ocr.OcrEngine, Windows.Media.Ocr, ContentType=WindowsRuntime] | Out-Null

    $ras = [System.IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream($ms)
    $decoder = $null
    $softwareBmp = $null
    $ocrResult = $null
    try {
        $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
        if ($null -eq $engine) {
            throw "Windows OCR language pack is not installed. Enable an English/user language pack in Windows Settings > Time & Language > Language."
        }
        $decoder = Await-WinRT ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($ras)) ([Windows.Graphics.Imaging.BitmapDecoder])
        $softwareBmp = Await-WinRT ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
        $ocrResult = Await-WinRT ($engine.RecognizeAsync($softwareBmp)) ([Windows.Media.Ocr.OcrResult])
    } finally {
        # 2.4b Properly dispose WinRT decoder, softwareBitmap, and streams
        if ($null -ne $softwareBmp -and ($softwareBmp -is [IDisposable])) { $softwareBmp.Dispose() }
        if ($null -ne $decoder -and ($decoder -is [IDisposable])) { $decoder.Dispose() }
        if ($null -ne $ras -and ($ras -is [IDisposable])) { $ras.Dispose() }
        $ms.Dispose()
    }

    $results = @()
    $queryTokens = if (-not [string]::IsNullOrWhiteSpace($SearchQuery)) {
        @($SearchQuery.ToLowerInvariant().Split(' ', [System.StringSplitOptions]::RemoveEmptyEntries))
    } else { @() }
    foreach ($line in $ocrResult.Lines) {
        $text = $line.Text
        if ([string]::IsNullOrWhiteSpace($text)) { continue }
        if (-not [string]::IsNullOrWhiteSpace($SearchQuery) -and ($text -notlike "*$SearchQuery*")) { continue }

        $matchedWords = @()
        if ($queryTokens.Count -gt 0) {
            foreach ($w in $line.Words) {
                $wt = $w.Text.ToLowerInvariant()
                foreach ($qt in $queryTokens) {
                    if ($wt -like "*$qt*" -or $qt -like "*$wt*") {
                        $matchedWords += $w
                        break
                    }
                }
            }
        }
        $wordsToUse = if ($matchedWords.Count -gt 0) { $matchedWords } else { $line.Words }

        $minX = [double]::MaxValue; $minY = [double]::MaxValue
        $maxX = 0.0; $maxY = 0.0
        foreach ($w in $wordsToUse) {
            $r = $w.BoundingRect
            if ($r.X -lt $minX) { $minX = $r.X }
            if ($r.Y -lt $minY) { $minY = $r.Y }
            if (($r.X + $r.Width) -gt $maxX) { $maxX = $r.X + $r.Width }
            if (($r.Y + $r.Height) -gt $maxY) { $maxY = $r.Y + $r.Height }
        }
        if ($maxX -le $minX -or $maxY -le $minY) { continue }
        $boxW = $maxX - $minX
        $boxH = $maxY - $minY
        # 2.4b Use geometric center so centered buttons/icons hit accurately
        $clickOffsetX = ($minX + $maxX) / 2.0
        $clickOffsetY = ($minY + $maxY) / 2.0
        $results += [PSCustomObject]@{
            name        = $text
            controlType = "OCR"
            x           = [int]($left + $clickOffsetX)
            y           = [int]($top + $clickOffsetY)
            width       = [int]$boxW
            height      = [int]$boxH
            left        = [int]($left + $minX)
            top         = [int]($top + $minY)
            right       = [int]($left + $maxX)
            bottom      = [int]($top + $maxY)
        }
        if ($results.Count -ge $MaxItems) { break }
    }
    return $results
}

function Wait-ForScreenCondition([scriptblock]$Probe, [int]$TimeoutMs = 10000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $delayMs = 120
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        $hit = & $Probe
        if ($null -ne $hit -and @($hit).Count -gt 0) {
            return $hit
        }
        $remaining = $TimeoutMs - [int]$sw.ElapsedMilliseconds
        if ($remaining -le 0) { break }
        Start-Sleep -Milliseconds ([Math]::Min($delayMs, $remaining))
        $delayMs = [Math]::Min(800, [int]($delayMs * 1.5))
    }
    return $null
}

function Find-ElementWithRetry([string]$WindowTarget, [string]$SearchQuery, [bool]$OcrOnly = $false) {
    $attempts = 3
    $delayMs = 160
    for ($attempt = 1; $attempt -le $attempts; $attempt++) {
        if ($attempt -gt 1 -and -not [string]::IsNullOrWhiteSpace($WindowTarget)) {
            try { [void](Focus-TargetWindow $WindowTarget) } catch { }
        }
        $items = if ($OcrOnly) {
            @(Find-OcrElements $WindowTarget $SearchQuery 1)
        } else {
            $u = @(Find-UIElements $WindowTarget $SearchQuery 1)
            if ($u.Count -gt 0) { $u } else { @(Find-OcrElements $WindowTarget $SearchQuery 1) }
        }
        if ($items.Count -gt 0) { return $items }

        if (-not [string]::IsNullOrWhiteSpace($WindowTarget)) {
            $screenItems = @(Find-OcrElements "" $SearchQuery 1)
            if ($screenItems.Count -gt 0) { return $screenItems }
        }

        # Token-based fuzzy recovery on final attempt
        if ($attempt -eq $attempts -and -not [string]::IsNullOrWhiteSpace($SearchQuery)) {
            $tokens = @($SearchQuery.Split(' ', [System.StringSplitOptions]::RemoveEmptyEntries) | Where-Object { $_.Length -ge 3 })
            if ($tokens.Count -gt 0) {
                $allOcr = @(Find-OcrElements $WindowTarget "" 80)
                foreach ($line in $allOcr) {
                    $allMatch = $true
                    foreach ($tok in $tokens) {
                        if ($line.name -notlike "*$tok*") { $allMatch = $false; break }
                    }
                    if ($allMatch) { return @($line) }
                }
            }
        }

        if ($attempt -lt $attempts) {
            Start-Sleep -Milliseconds $delayMs
            $delayMs = [Math]::Min(600, [int]($delayMs * 1.6))
        }
    }
    return @()
}

function Test-WgcSupported {
    # 4.4b Probe WinRT Windows.Graphics.Capture support safely without throwing
    try {
        [Windows.Graphics.Capture.GraphicsCaptureSession, Windows.Graphics.Capture, ContentType=WindowsRuntime] | Out-Null
        return [bool][Windows.Graphics.Capture.GraphicsCaptureSession]::IsSupported()
    } catch {
        return $false
    }
}

function Try-InvokeUiaPattern([string]$WindowTarget, [string]$SearchQuery, [string]$ValueToSet = "") {
    # 4.2 UI Automation Patterns first (works even when window is resized, scaled, or partly covered)
    if ([string]::IsNullOrWhiteSpace($SearchQuery)) { return $null }
    try {
        $proc = if (-not [string]::IsNullOrWhiteSpace($WindowTarget)) {
            (Find-MatchingProcesses $WindowTarget)[0]
        } else {
            $fg = [MeuxeWin32]::GetForegroundWindow()
            $fp = [uint32]0
            [void][MeuxeWin32]::GetWindowThreadProcessId($fg, [ref]$fp)
            if ($fp -gt 0) { Get-Process -Id $fp -ErrorAction SilentlyContinue } else { $null }
        }
        if ($null -eq $proc -or $proc.MainWindowHandle -eq [IntPtr]::Zero) { return $null }
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
        if ($null -eq $root) { return $null }
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $queue = New-Object System.Collections.Generic.Queue[System.Windows.Automation.AutomationElement]
        $queue.Enqueue($root)
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $visited = 0
        $targetEl = $null
        while ($queue.Count -gt 0 -and $visited -lt 350 -and $sw.ElapsedMilliseconds -lt 1200) {
            $curr = $queue.Dequeue()
            $visited++
            try {
                $child = $walker.GetFirstChild($curr)
                while ($null -ne $child -and $sw.ElapsedMilliseconds -lt 1200) {
                    $queue.Enqueue($child)
                    try {
                        $nm = $child.Current.Name
                        if (-not $child.Current.IsOffscreen -and -not [string]::IsNullOrWhiteSpace($nm) -and $nm -like "*$SearchQuery*") {
                            $targetEl = $child
                            if ($nm -ieq $SearchQuery) { break }
                        }
                    } catch { }
                    $child = $walker.GetNextSibling($child)
                }
                if ($null -ne $targetEl -and $targetEl.Current.Name -ieq $SearchQuery) { break }
            } catch { }
        }
        if ($null -eq $targetEl) { return $null }
        $pat = $null
        if (-not [string]::IsNullOrEmpty($ValueToSet)) {
            if ($targetEl.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pat)) {
                $pat.SetValue($ValueToSet)
                return [PSCustomObject]@{ clicked = $targetEl.Current.Name; type = "UIA-ValuePattern"; verified = $true; status = "ok" }
            }
        }
        if ($targetEl.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) {
            $pat.Invoke()
            return [PSCustomObject]@{ clicked = $targetEl.Current.Name; type = "UIA-InvokePattern"; verified = $true; status = "ok" }
        }
        if ($targetEl.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pat)) {
            $pat.Toggle()
            return [PSCustomObject]@{ clicked = $targetEl.Current.Name; type = "UIA-TogglePattern"; verified = $true; status = "ok" }
        }
        if ($targetEl.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$pat)) {
            $pat.Select()
            return [PSCustomObject]@{ clicked = $targetEl.Current.Name; type = "UIA-SelectionItemPattern"; verified = $true; status = "ok" }
        }
        if ($targetEl.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$pat)) {
            $st = $pat.Current.ExpandCollapseState
            if ($st -eq [System.Windows.Automation.ExpandCollapseState]::Collapsed) { $pat.Expand() } else { $pat.Collapse() }
            return [PSCustomObject]@{ clicked = $targetEl.Current.Name; type = "UIA-ExpandCollapsePattern"; verified = $true; status = "ok" }
        }
    } catch { }
    return $null
}

function Invoke-VerifiedClick([string]$WindowTarget, [string]$SearchQuery, [bool]$OcrOnly = $false) {
    # 4.2 Try direct UI Automation patterns first before moving the mouse cursor
    if (-not $OcrOnly) {
        $uiaRes = Try-InvokeUiaPattern $WindowTarget $SearchQuery
        if ($null -ne $uiaRes) { return $uiaRes }
    }
    $items = @(Find-ElementWithRetry $WindowTarget $SearchQuery $OcrOnly)
    if ($items.Count -eq 0) {
        throw "No UI or OCR element matched '$SearchQuery' after retries."
    }
    $el = $items[0]
    $aimX = [int]$el.x
    $aimY = [int]$el.y
    $adjusted = $false

    # Move cursor first, then run a quick OCR self-correction verify in case target shifted
    Move-CursorSmooth $aimX $aimY
    Start-Sleep -Milliseconds 50
    try {
        $recheck = @(Find-OcrElements $WindowTarget $SearchQuery 1)
        if ($recheck.Count -gt 0) {
            $dx = [Math]::Abs([int]$recheck[0].x - $aimX)
            $dy = [Math]::Abs([int]$recheck[0].y - $aimY)
            if ($dx -gt 8 -or $dy -gt 8) {
                $aimX = [int]$recheck[0].x
                $aimY = [int]$recheck[0].y
                Move-CursorSmooth $aimX $aimY
                $adjusted = $true
            }
        }
    } catch { }

    # 2.5 Capture lightweight before-click state (foreground hwnd + small patch hash)
    $fgBefore = [MeuxeWin32]::GetForegroundWindow()
    $patchBefore = ""
    try {
        $pb = New-Object System.Drawing.Bitmap(48, 48)
        $pg = [System.Drawing.Graphics]::FromImage($pb)
        $pg.CopyFromScreen([Math]::Max(0, $aimX - 24), [Math]::Max(0, $aimY - 24), 0, 0, (New-Object System.Drawing.Size(48, 48)))
        $pg.Dispose()
        $pms = New-Object System.IO.MemoryStream
        $pb.Save($pms, [System.Drawing.Imaging.ImageFormat]::Png)
        $pb.Dispose()
        $patchBefore = [Convert]::ToBase64String($pms.ToArray())
        $pms.Dispose()
    } catch { }

    $res = Invoke-MouseAction "click" $aimX $aimY -1 -1 0
    Start-Sleep -Milliseconds 140
    $effectDetected = $false
    try {
        $fgAfter = [MeuxeWin32]::GetForegroundWindow()
        if ($fgAfter -ne $fgBefore) {
            $effectDetected = $true
        } elseif (-not [string]::IsNullOrEmpty($patchBefore)) {
            $pb2 = New-Object System.Drawing.Bitmap(48, 48)
            $pg2 = [System.Drawing.Graphics]::FromImage($pb2)
            $pg2.CopyFromScreen([Math]::Max(0, $aimX - 24), [Math]::Max(0, $aimY - 24), 0, 0, (New-Object System.Drawing.Size(48, 48)))
            $pg2.Dispose()
            $pms2 = New-Object System.IO.MemoryStream
            $pb2.Save($pms2, [System.Drawing.Imaging.ImageFormat]::Png)
            $pb2.Dispose()
            $patchAfter = [Convert]::ToBase64String($pms2.ToArray())
            $pms2.Dispose()
            $effectDetected = ($patchAfter -ne $patchBefore)
        }
    } catch { }

    return [PSCustomObject]@{
        clicked        = $el.name
        type           = $el.controlType
        x              = $aimX
        y              = $aimY
        adjusted       = $adjusted
        effectDetected = $effectDetected
        status         = $res.status
    }
}

function Invoke-OnStaThread([scriptblock]$Action) {
    # 1.3b Re-entrancy-safe per-call state passed directly to the STA thread
    $state = [hashtable]::Synchronized(@{
        Action = $Action
        Result = $null
        Error  = $null
    })
    $t = New-Object System.Threading.Thread([System.Threading.ParameterizedThreadStart]{
        param($s)
        try {
            $s.Result = & $s.Action
        } catch {
            $s.Error = $_
        }
    })
    $t.SetApartmentState([System.Threading.ApartmentState]::STA)
    $t.Start($state)
    $t.Join(2000) | Out-Null
    if ($null -ne $state.Error) { throw $state.Error }
    return $state.Result
}

function Send-TextClipboard([string]$Value, [bool]$HitEnter) {
    if ([string]::IsNullOrEmpty($Value)) { return $false }
    # 1.3b Snapshot all clipboard formats (text, RTF, HTML, images, file drops) to avoid data loss
    $prevFormats = $null
    $hadPrev = $false
    try {
        $prevObj = Invoke-OnStaThread {
            $dataObj = [System.Windows.Forms.Clipboard]::GetDataObject()
            if ($null -eq $dataObj) { return $null }
            $saved = @{}
            foreach ($fmt in $dataObj.GetFormats($false)) {
                try {
                    $val = $dataObj.GetData($fmt, $false)
                    if ($null -ne $val) { $saved[$fmt] = $val }
                } catch { }
            }
            if ($saved.Count -gt 0) { return $saved }
            return $null
        }
        if ($null -ne $prevObj -and $prevObj.Count -gt 0) {
            $prevFormats = $prevObj
            $hadPrev = $true
        }
    } catch { }

    $copied = $false
    for ($try = 1; $try -le 3 -and -not $copied; $try++) {
        try {
            $null = Invoke-OnStaThread {
                [System.Windows.Forms.Clipboard]::SetText($Value)
                return $true
            }
            $copied = $true
        } catch {
            try {
                Set-Clipboard -Value $Value -ErrorAction Stop
                $copied = $true
            } catch {
                Start-Sleep -Milliseconds 40
            }
        }
    }
    if (-not $copied) { return $false }

    Start-Sleep -Milliseconds 50
    [MeuxeWin32]::SendKeyVk(0x56, $true, $false, $false) # Ctrl+V
    # 1.3 Give slow Electron/Chromium/Notepad apps plenty of time to consume the paste
    Start-Sleep -Milliseconds 260
    if ($HitEnter) {
        [MeuxeWin32]::SendKeyVk(0x0D, $false, $false, $false)
    }

    if ($hadPrev -and $null -ne $prevFormats) {
        Start-Sleep -Milliseconds 90
        try {
            $null = Invoke-OnStaThread {
                $restored = New-Object System.Windows.Forms.DataObject
                foreach ($k in $prevFormats.Keys) {
                    try { $restored.SetData($k, $false, $prevFormats[$k]) } catch { }
                }
                [System.Windows.Forms.Clipboard]::SetDataObject($restored, $true)
                return $true
            }
        } catch { }
    }
    return $true
}

function Send-TextReliable([string]$Value, [bool]$HitEnter, [bool]$ForceClipboard = $false) {
    if ([string]::IsNullOrEmpty($Value)) { return }
    # 1.2 Auto-route multiline text, non-BMP/emoji, or long strings (>40 chars) via verified STA clipboard
    $hasNonBmpOrNewline = ($Value.Contains("`n") -or $Value.Contains("`r"))
    if (-not $hasNonBmpOrNewline) {
        foreach ($ch in $Value.ToCharArray()) {
            if ([char]::IsSurrogate($ch)) { $hasNonBmpOrNewline = $true; break }
        }
    }
    if ($ForceClipboard -or $hasNonBmpOrNewline -or $Value.Length -gt 40) {
        if (Send-TextClipboard $Value $HitEnter) { return }
    }
    try {
        [MeuxeWin32]::SendTextUnicode($Value)
        Start-Sleep -Milliseconds 60
        if ($HitEnter) {
            [MeuxeWin32]::SendKeyVk(0x0D, $false, $false, $false)
        }
    } catch {
        [void](Send-TextClipboard $Value $HitEnter)
    }
}

function Resolve-StartMenuApp([string]$Name) {
    $startDirs = @(
        (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs"),
        (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs")
    )
    foreach ($dir in $startDirs) {
        if (Test-Path $dir) {
            $shortcut = Get-ChildItem -Path $dir -Filter "*$Name*.lnk" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($shortcut) {
                return $shortcut.FullName
            }
        }
    }
    return $null
}

function Get-InstalledAppsList([string]$FilterQuery) {
    $regPaths = @(
        "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*"
    )
    $apps = @()
    foreach ($rp in $regPaths) {
        Get-ItemProperty $rp -ErrorAction SilentlyContinue | Where-Object {
            -not [string]::IsNullOrWhiteSpace($_.DisplayName)
        } | ForEach-Object {
            if ([string]::IsNullOrWhiteSpace($FilterQuery) -or ($_.DisplayName -like "*$FilterQuery*")) {
                $apps += [PSCustomObject]@{
                    name            = $_.DisplayName
                    version         = $_.DisplayVersion
                    publisher       = $_.Publisher
                    uninstallString = $_.UninstallString
                    quietUninstall  = $_.QuietUninstallString
                }
            }
        }
    }
    $apps | Sort-Object name -Unique
}

function Get-ChatSidebarSplitX($OcrItems, $Rect, [int]$WinW) {
    $landmarks = @($OcrItems | Where-Object {
        $_.name -match '^(Search|Chats|Messages)$' -and
        $_.x -lt ($Rect.Left + $WinW * 0.45) -and
        $_.y -lt ($Rect.Top + 260)
    })
    if ($landmarks.Count -gt 0) {
        return [int](($landmarks | Measure-Object -Property right -Maximum).Maximum + 28)
    }
    return [int]($Rect.Left + $WinW * 0.28)
}

function Invoke-WinControlCommand {
param(
    [string]$Command,
    [string]$Action = "",
    [string]$Target = "",
    [string]$Position = "",
    [string]$Query = "",
    [string]$Path = "",
    [string]$Source = "",
    [string]$Keys = "",
    [string]$Text = "",
    [string]$TextB64 = "",
    [string]$StepsJson = "",
    [int]$X = -1,
    [int]$Y = -1,
    [int]$ToX = -1,
    [int]$ToY = -1,
    [int]$Amount = 120,
    [string]$Service = "youtube",
    [string]$Mode = "by-extension",
    [int]$Limit = 50,
    [bool]$PressEnter = $false,
    [bool]$DryRun = $false
)
switch ($Command) {
    "list-windows" {
        $windows = Get-WindowProcesses | ForEach-Object {
            $rect = New-Object MeuxeWin32+RECT
            [void][MeuxeWin32]::GetWindowRect($_.MainWindowHandle, [ref]$rect)
            [PSCustomObject]@{
                pid     = $_.Id
                process = $_.ProcessName
                title   = $_.MainWindowTitle
                hwnd    = $_.MainWindowHandle.ToInt64()
                x       = $rect.Left
                y       = $rect.Top
                width   = $rect.Right - $rect.Left
                height  = $rect.Bottom - $rect.Top
            }
        }
        $windows | ConvertTo-Json -Depth 3
    }

    "window" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (minimize, maximize, restore, focus, close)."
        }
        $procs = Find-MatchingProcesses $Target
        $results = @()
        foreach ($proc in $procs) {
            $hwnd = $proc.MainWindowHandle
            $verified = $false
            switch ($Action.ToLowerInvariant()) {
                "minimize" {
                    [void][MeuxeWin32]::ShowWindow($hwnd, 6)
                    Start-Sleep -Milliseconds 120
                    $verified = [MeuxeWin32]::IsIconic($hwnd)
                    if (-not $verified) {
                        [void][MeuxeWin32]::ShowWindow($hwnd, 6)
                        Start-Sleep -Milliseconds 120
                        $verified = [MeuxeWin32]::IsIconic($hwnd)
                    }
                }
                "maximize" {
                    [void][MeuxeWin32]::ShowWindow($hwnd, 3)
                    Start-Sleep -Milliseconds 120
                    $verified = -not [MeuxeWin32]::IsIconic($hwnd)
                }
                "restore"  {
                    [void][MeuxeWin32]::ShowWindow($hwnd, 9)
                    Start-Sleep -Milliseconds 120
                    $verified = -not [MeuxeWin32]::IsIconic($hwnd)
                }
                "focus"    {
                    Force-ForegroundWindow $hwnd
                    Start-Sleep -Milliseconds 100
                    $verified = ([MeuxeWin32]::GetForegroundWindow() -eq $hwnd)
                    if (-not $verified) {
                        Force-ForegroundWindow $hwnd
                        Start-Sleep -Milliseconds 100
                        $verified = ([MeuxeWin32]::GetForegroundWindow() -eq $hwnd)
                    }
                }
                "close"    {
                    [void]$proc.CloseMainWindow()
                    Start-Sleep -Milliseconds 200
                    $verified = (-not [MeuxeWin32]::IsWindow($hwnd))
                }
                default    { throw "Unknown action '$Action'. Use minimize, maximize, restore, focus, or close." }
            }
            $results += [PSCustomObject]@{
                pid      = $proc.Id
                process  = $proc.ProcessName
                title    = $proc.MainWindowTitle
                action   = $Action.ToLowerInvariant()
                verified = $verified
            }
        }
        $results | ConvertTo-Json -Depth 3
    }

    "snap" {
        if ([string]::IsNullOrWhiteSpace($Position)) {
            throw "Position is required (left, right, top, bottom, center, fullscreen)."
        }
        $proc = (Find-MatchingProcesses $Target)[0]
        $hwnd = $proc.MainWindowHandle
        [void][MeuxeWin32]::ShowWindow($hwnd, 9)

        $screen = [System.Windows.Forms.Screen]::FromHandle($hwnd)
        $area = $screen.WorkingArea
        $x = $area.X; $y = $area.Y; $w = $area.Width; $h = $area.Height

        switch ($Position.ToLowerInvariant()) {
            "left"       { $w = [int]($area.Width / 2) }
            "right"      { $x = $area.X + [int]($area.Width / 2); $w = [int]($area.Width / 2) }
            "top"        { $h = [int]($area.Height / 2) }
            "bottom"     { $y = $area.Y + [int]($area.Height / 2); $h = [int]($area.Height / 2) }
            "center"     {
                $w = [int]($area.Width * 0.7)
                $h = [int]($area.Height * 0.75)
                $x = $area.X + [int](($area.Width - $w) / 2)
                $y = $area.Y + [int](($area.Height - $h) / 2)
            }
            "fullscreen" { }
            default      { throw "Unknown position '$Position'." }
        }

        [void][MeuxeWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, $x, $y, $w, $h, 0x0040)
        [void][MeuxeWin32]::SetForegroundWindow($hwnd)
        # 4.1 Verify snapped window bounds and retry once if window didn't move
        Start-Sleep -Milliseconds 120
        $chkRect = New-Object MeuxeWin32+RECT
        $snapVerified = $false
        if ([MeuxeWin32]::GetWindowRect($hwnd, [ref]$chkRect)) {
            $dx = [Math]::Abs($chkRect.Left - $x)
            $dy = [Math]::Abs($chkRect.Top - $y)
            $snapVerified = ($dx -le 40 -and $dy -le 40)
        }
        if (-not $snapVerified) {
            [void][MeuxeWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, $x, $y, $w, $h, 0x0040)
            Start-Sleep -Milliseconds 120
            if ([MeuxeWin32]::GetWindowRect($hwnd, [ref]$chkRect)) {
                $snapVerified = ([Math]::Abs($chkRect.Left - $x) -le 40 -and [Math]::Abs($chkRect.Top - $y) -le 40)
            }
        }
        [PSCustomObject]@{
            pid      = $proc.Id
            process  = $proc.ProcessName
            title    = $proc.MainWindowTitle
            position = $Position.ToLowerInvariant()
            bounds   = @{ x = $x; y = $y; width = $w; height = $h }
            verified = $snapVerified
        } | ConvertTo-Json -Depth 3
    }

    "open" {
        if ([string]::IsNullOrWhiteSpace($Target)) {
            throw "Target is required."
        }
        $trimmed = $Target.Trim()
        # If it's a URL, file path, or URI scheme, open directly
        if ((Test-Path $trimmed) -or ($trimmed -match '^https?://') -or ($trimmed -match '^[a-zA-Z]+:')) {
            Start-Process -FilePath $trimmed
            [PSCustomObject]@{ opened = $trimmed; method = "direct"; status = "launched" } | ConvertTo-Json -Depth 2
            break
        }
        # If the app is already open, focus it instead of opening a duplicate window
        try {
            $existing = (Find-MatchingProcesses $trimmed)[0]
            Force-ForegroundWindow $existing.MainWindowHandle
            [PSCustomObject]@{ opened = $existing.ProcessName; title = $existing.MainWindowTitle; method = "focused-existing"; status = "focused" } | ConvertTo-Json -Depth 2
            break
        } catch { }

        $resolved = Resolve-AppExecutable $trimmed
        if ($resolved) {
            Start-Process -FilePath $resolved.target
            [PSCustomObject]@{ opened = $resolved.target; method = $resolved.method; status = "launched" } | ConvertTo-Json -Depth 2
        } else {
            Start-Process -FilePath $trimmed
            [PSCustomObject]@{ opened = $trimmed; method = "fallback"; status = "launched" } | ConvertTo-Json -Depth 2
        }
    }

    "ensure-app" {
        if ([string]::IsNullOrWhiteSpace($Target)) {
            throw "Target is required."
        }
        $proc = Focus-TargetWindow $Target
        [PSCustomObject]@{
            pid     = $proc.Id
            process = $proc.ProcessName
            title   = $proc.MainWindowTitle
            status  = "focused"
        } | ConvertTo-Json -Depth 2
    }

    "mouse" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (position, move, hover, click, double-click, right-click, scroll, drag)."
        }
        $isScroll = $Action.ToLowerInvariant() -eq "scroll"
        $posX = $X
        $posY = $Y
        $targetProc = $null
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            $targetProc = Focus-TargetWindow $Target
        } elseif ($isScroll) {
            # If scrolling without -Target, avoid scrolling Asuna itself; pick the topmost non-Asuna app window.
            $fgHwnd = [MeuxeWin32]::GetForegroundWindow()
            $fgPid = [uint32]0
            if ($fgHwnd -ne [IntPtr]::Zero) {
                [void][MeuxeWin32]::GetWindowThreadProcessId($fgHwnd, [ref]$fgPid)
            }
            $fgProc = if ($fgPid -gt 0) { Get-Process -Id $fgPid -ErrorAction SilentlyContinue } else { $null }
            if (-not $fgProc -or $fgProc.ProcessName -match 'meuxe|asuna') {
                $fallback = Get-WindowProcesses | Where-Object {
                    $_.ProcessName -notmatch '^(asuna-desktop|meuxe-desktop|asuna|ApplicationFrameHost|TextInputHost|ShellExperienceHost|SearchHost)$'
                } | Select-Object -First 1
                if ($fallback) {
                    $targetProc = Focus-TargetWindow $fallback.ProcessName
                }
            } else {
                $targetProc = $fgProc
            }
        }
        if ($targetProc -and ($posX -eq -1 -and $posY -eq -1)) {
            $rect = New-Object MeuxeWin32+RECT
            if ([MeuxeWin32]::GetWindowRect($targetProc.MainWindowHandle, [ref]$rect)) {
                $w = $rect.Right - $rect.Left
                $h = $rect.Bottom - $rect.Top
                if ($w -gt 0 -and $h -gt 0) {
                    if ($isScroll) {
                        # Pick an uncovered content point away from left sidebars and outside Asuna's window rect
                        $asunaRects = @()
                        foreach ($ap in (Get-Process -Name "asuna-desktop" -ErrorAction SilentlyContinue)) {
                            if ($ap.MainWindowHandle -ne [IntPtr]::Zero) {
                                $ar = New-Object MeuxeWin32+RECT
                                if ([MeuxeWin32]::GetWindowRect($ap.MainWindowHandle, [ref]$ar)) {
                                    $asunaRects += $ar
                                }
                            }
                        }
                        $candidates = @(
                            @([int]($rect.Left + $w * 0.65), [int]($rect.Top + $h * 0.50)),
                            @([int]($rect.Left + $w * 0.55), [int]($rect.Top + $h * 0.50)),
                            @([int]($rect.Left + $w * 0.75), [int]($rect.Top + $h * 0.30)),
                            @([int]($rect.Left + $w * 0.75), [int]($rect.Top + $h * 0.75)),
                            @([int]($rect.Left + $w * 0.35), [int]($rect.Top + $h * 0.50)),
                            @([int]($rect.Left + $w * 0.50), [int]($rect.Top + $h * 0.80))
                        )
                        $posX = $candidates[0][0]
                        $posY = $candidates[0][1]
                        foreach ($cand in $candidates) {
                            $cx = $cand[0]; $cy = $cand[1]
                            $blocked = $false
                            foreach ($ar in $asunaRects) {
                                if ($cx -ge $ar.Left -and $cx -le $ar.Right -and $cy -ge $ar.Top -and $cy -le $ar.Bottom) {
                                    $blocked = $true
                                    break
                                }
                            }
                            if (-not $blocked) {
                                $posX = $cx
                                $posY = $cy
                                break
                            }
                        }
                    } else {
                        $posX = $rect.Left + [int]($w / 2)
                        $posY = $rect.Top + [int]($h / 2)
                    }
                }
            }
        }
        if ($isScroll) {
            if (-not ($posX -eq -1 -and $posY -eq -1)) {
                Move-CursorSmooth $posX $posY
            }
            $total = if ($Amount -eq 0) { -480 } else { $Amount }
            $step = if ($total -lt 0) { -120 } else { 120 }
            $ticks = [Math]::Max(1, [int][Math]::Ceiling([Math]::Abs($total) / 120.0))
            for ($i = 0; $i -lt $ticks; $i++) {
                [void][MeuxeWin32]::SendMouseEvent(0x0800, $step)
                Start-Sleep -Milliseconds 30
            }
            $after = New-Object MeuxeWin32+POINT
            [void][MeuxeWin32]::GetCursorPos([ref]$after)
            [PSCustomObject]@{ action = "scroll"; target = $Target; x = $after.X; y = $after.Y; amount = $total; status = "ok" } | ConvertTo-Json -Depth 3
            break
        }
        (Invoke-MouseAction $Action $posX $posY $ToX $ToY $Amount) | ConvertTo-Json -Depth 3
    }

    "ui-find" {
        $items = @(Find-UIElements $Target $Query $Limit)
        if ($items.Count -eq 0) {
            $items = @(Find-OcrElements $Target $Query $Limit)
        }
        $items | ConvertTo-Json -Depth 3
    }

    "ui-click" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required for ui-click."
        }
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            [void](Focus-TargetWindow $Target)
        }
        (Invoke-VerifiedClick $Target $Query $false) | ConvertTo-Json -Depth 3
    }

    "capture-screen" {
        $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $left = $vs.Left; $top = $vs.Top; $width = $vs.Width; $height = $vs.Height
        $targetHwnd = [IntPtr]::Zero
        if (-not [string]::IsNullOrWhiteSpace($Target) -and $Target -ne "overlay" -and $Target -ne "screen") {
            $proc = Focus-TargetWindow $Target
            $targetHwnd = $proc.MainWindowHandle
            Start-Sleep -Milliseconds 120
            $rect = New-Object MeuxeWin32+RECT
            if ([MeuxeWin32]::GetWindowRect($targetHwnd, [ref]$rect)) {
                $rLeft = [Math]::Max($vs.Left, $rect.Left)
                $rTop = [Math]::Max($vs.Top, $rect.Top)
                $rRight = [Math]::Min($vs.Right, $rect.Right)
                $rBottom = [Math]::Min($vs.Bottom, $rect.Bottom)
                if (($rRight - $rLeft) -gt 20 -and ($rBottom - $rTop) -gt 20) {
                    $left = $rLeft; $top = $rTop; $width = $rRight - $rLeft; $height = $rBottom - $rTop
                }
            }
        }
        $outPath = if (-not [string]::IsNullOrWhiteSpace($Path)) { $Path } else { Join-Path $env:TEMP "asuna_screen.png" }
        $bmp = New-Object System.Drawing.Bitmap $width, $height
        $gfx = [System.Drawing.Graphics]::FromImage($bmp)
        $gfx.CopyFromScreen($left, $top, 0, 0, (New-Object System.Drawing.Size($width, $height)))
        $captureMethod = "gdi"

        # Helper to sample a 16x16 grid and check whether frame is essentially solid black
        function Test-BitmapBlack($ImageBmp) {
            try {
                $sum = 0.0; $count = 0
                $iw = $ImageBmp.Width; $ih = $ImageBmp.Height
                if ($iw -lt 16 -or $ih -lt 16) { return $false }
                for ($ix = 0; $ix -lt 16; $ix++) {
                    $px = [int](($ix + 0.5) * $iw / 16.0)
                    for ($iy = 0; $iy -lt 16; $iy++) {
                        $py = [int](($iy + 0.5) * $ih / 16.0)
                        $c = $ImageBmp.GetPixel($px, $py)
                        $sum += ($c.R + $c.G + $c.B)
                        $count++
                    }
                }
                return ($count -gt 0 -and ($sum / $count) -lt 4.0)
            } catch { return $false }
        }

        $savedViaWgc = $false
        if ($targetHwnd -ne [IntPtr]::Zero -and (Test-BitmapBlack $bmp)) {
            # Tier 2: PrintWindow(PW_RENDERFULLCONTENT)
            $hdc = $gfx.GetHdc()
            try {
                [void][MeuxeWin32]::PrintWindow($targetHwnd, $hdc, 2)
                $captureMethod = "printwindow"
            } finally {
                $gfx.ReleaseHdc($hdc)
            }

            # Tier 3: Native Rust Windows Graphics Capture (WGC) via daemon if still black
            if (Test-BitmapBlack $bmp) {
                $tempBmp = Join-Path $env:TEMP ("asuna_wgc_" + [Guid]::NewGuid().ToString("N") + ".bmp")
                try {
                    $tokenPath = Join-Path $env:LOCALAPPDATA "Asuna\daemon.token"
                    if (Test-Path $tokenPath) {
                        $tok = (Get-Content $tokenPath -Raw).Trim()
                        $body = @{
                            command = "capture-window"
                            hwnd    = [int64]$targetHwnd
                            path    = $tempBmp
                        } | ConvertTo-Json -Compress
                        $null = Invoke-RestMethod -Uri "http://127.0.0.1:47891/act" -Method Post -Headers @{ "X-Asuna-Token" = $tok } -ContentType "application/json" -Body $body -TimeoutSec 3
                        if (Test-Path $tempBmp) {
                            if ($outPath.ToLowerInvariant().EndsWith(".png")) {
                                $wgcImg = [System.Drawing.Image]::FromFile($tempBmp)
                                try {
                                    $wgcImg.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
                                } finally {
                                    $wgcImg.Dispose()
                                }
                                Remove-Item -Path $tempBmp -Force -ErrorAction SilentlyContinue
                            } else {
                                Move-Item -Path $tempBmp -Destination $outPath -Force
                            }
                            $captureMethod = "wgc"
                            $savedViaWgc = $true
                        }
                    }
                } catch {
                    if (Test-Path $tempBmp) { Remove-Item -Path $tempBmp -Force -ErrorAction SilentlyContinue }
                }
            }
        }

        if (-not $savedViaWgc) {
            $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
        }
        $gfx.Dispose()
        $bmp.Dispose()
        [PSCustomObject]@{ path = $outPath; left = $left; top = $top; width = $width; height = $height; method = $captureMethod } | ConvertTo-Json -Depth 2
    }

    "ocr-find" {
        $items = @(Find-OcrElements $Target $Query $Limit)
        $items | ConvertTo-Json -Depth 3
    }

    "ocr-click" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required for ocr-click."
        }
        (Invoke-VerifiedClick $Target $Query $true) | ConvertTo-Json -Depth 3
    }

    "wait-text" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required for wait-text."
        }
        $timeoutMs = if ($Amount -gt 0 -and $Amount -ne 120) { $Amount } else { 10000 }
        $found = @(Wait-ForScreenCondition {
            $f = @(Find-OcrElements $Target $Query 1)
            if ($f.Count -eq 0) { $f = @(Find-UIElements $Target $Query 1) }
            $f
        } $timeoutMs)
        if ($found.Count -eq 0 -or $null -eq $found[0]) {
            throw "Timed out after ${timeoutMs}ms waiting for '$Query'."
        }
        $found[0] | ConvertTo-Json -Depth 3
    }

    "send-dm" {
        if ([string]::IsNullOrWhiteSpace($Query) -or [string]::IsNullOrWhiteSpace($Text)) {
            throw "Both -Query (recipient) and -Text (message) are required for send-dm."
        }
        $appTarget = if ([string]::IsNullOrWhiteSpace($Target)) { "instagram" } else { $Target.Trim().ToLowerInvariant() }
        $browser = Get-DefaultBrowserName
        $dmUrl = $null
        $nativeFound = $false
        if ($appTarget -notmatch 'insta') {
            try {
                [void](Find-MatchingProcesses $appTarget)
                $browser = $Target.Trim()
                $nativeFound = $true
            } catch { }
        }
        if (-not $nativeFound) {
            if ($appTarget -match 'insta') {
                $dmUrl = "https://www.instagram.com/direct/inbox/"
            } elseif ($appTarget -match 'whatsapp') {
                $dmUrl = "https://web.whatsapp.com/"
            } elseif ($appTarget -match 'messenger') {
                $dmUrl = "https://www.messenger.com/"
            } elseif ($appTarget -match 'telegram') {
                $dmUrl = "https://web.telegram.org/"
            } else {
                $browser = $Target.Trim()
            }
        }

        $proc = Focus-TargetWindow $browser
        $rect = New-Object MeuxeWin32+RECT
        [void][MeuxeWin32]::GetWindowRect($proc.MainWindowHandle, [ref]$rect)
        $winW = $rect.Right - $rect.Left
        $winH = $rect.Bottom - $rect.Top

        # Compute dynamic sidebar split X from OCR landmarks (Search / Chats / Messages)
        $initOcr = @(Find-OcrElements $browser "" 40 $proc)
        $splitX = Get-ChatSidebarSplitX $initOcr $rect $winW

        # Check if we are already on the target chat header (makes repeat DMs instant)
        $alreadyInChat = $false
        $headerHits = @(Find-OcrElements $browser $Query 3 $proc | Where-Object {
            $_.x -gt $splitX -and $_.y -gt ($rect.Top + 60) -and $_.y -lt ($rect.Top + 160)
        })
        if ($headerHits.Count -gt 0) {
            $alreadyInChat = $true
        }

        # Navigate to inbox URL if this is a web DM platform and not already on it
        if ($dmUrl -and -not $alreadyInChat) {
            $needNav = $true
            if ($appTarget -match 'insta' -and $proc.MainWindowTitle -match 'Direct|Chats|Instagram') {
                $alreadyInbox = @(Find-OcrElements $browser "Messages" 1)
                if ($alreadyInbox.Count -gt 0) { $needNav = $false }
            } elseif ($appTarget -match 'whatsapp' -and $proc.MainWindowTitle -match 'WhatsApp') {
                $needNav = $false
            } elseif ($appTarget -match 'messenger' -and $proc.MainWindowTitle -match 'Messenger') {
                $needNav = $false
            } elseif ($appTarget -match 'telegram' -and $proc.MainWindowTitle -match 'Telegram') {
                $needNav = $false
            }
            if ($needNav) {
                [MeuxeWin32]::SendKeyVk(0x54, $true, $false, $false) # Ctrl+T
                Start-Sleep -Milliseconds 140
                [MeuxeWin32]::SendKeyVk(0x4C, $true, $false, $false) # Ctrl+L to confirm address bar focus
                Start-Sleep -Milliseconds 60
                [MeuxeWin32]::SendTextUnicode($dmUrl)
                Start-Sleep -Milliseconds 50
                [MeuxeWin32]::SendKeyVk(0x0D, $false, $false, $false) # Enter
                [void](Wait-ForScreenCondition {
                    $loaded = @(Find-OcrElements $browser $Query 1)
                    if ($loaded.Count -eq 0) { $loaded = @(Find-OcrElements $browser "Messages" 1) }
                    if ($loaded.Count -eq 0) { $loaded = @(Find-OcrElements $browser "Chats" 1) }
                    if ($loaded.Count -eq 0) { $loaded = @(Find-OcrElements $browser "Search" 1) }
                    $loaded
                } 10000)
            }
        }

        $chatHits = $headerHits
        if (-not $alreadyInChat) {
            # Step 1: Locate recipient on screen with smart polling; if not visible, search for them
            $chatHits = @(Find-OcrElements $browser $Query 3 | Where-Object { $_.y -gt ($rect.Top + 70) })
            if ($chatHits.Count -eq 0) {
                $searchHits = @(Find-OcrElements $browser "Search" 3 | Where-Object { $_.y -gt ($rect.Top + 70) -and $_.x -lt ($rect.Left + $winW * 0.45) })
                if ($searchHits.Count -eq 0) {
                    $searchHits = @(Find-UIElements $browser "Search" 3)
                }
                if ($searchHits.Count -gt 0) {
                    [void](Invoke-MouseAction "click" $searchHits[0].x $searchHits[0].y -1 -1 0)
                    Start-Sleep -Milliseconds 180
                    [MeuxeWin32]::SendTextUnicode($Query)
                    $searchY = $searchHits[0].y
                    $chatHits = @(Wait-ForScreenCondition {
                        @(Find-OcrElements $browser $Query 5 | Where-Object { $_.y -gt ($searchY + 20) })
                    } 6000)
                }
            }
            if ($chatHits.Count -eq 0 -or $null -eq $chatHits[0]) {
                throw "Could not find conversation or user '$Query' on screen."
            }
            [void](Invoke-MouseAction "click" $chatHits[0].x $chatHits[0].y -1 -1 0)
            # Wait for chat pane / message input box to render via backoff polling
            [void](Wait-ForScreenCondition {
                $hdr = @(Find-OcrElements $browser $Query 2 | Where-Object { $_.x -gt $splitX -and $_.y -lt ($rect.Top + 180) })
                if ($hdr.Count -gt 0) { return $hdr }
                @(Find-OcrElements $browser "Message" 2 | Where-Object { $_.y -gt ($rect.Top + $winH * 0.60) -and $_.x -gt $splitX })
            } 5000)
        }

        # Record prior occurrences of $Text so repeat identical messages verify cleanly
        $beforeCount = @(Find-OcrElements $browser $Text 20 | Where-Object {
            $_.x -gt $splitX -and $_.y -gt ($rect.Top + 100)
        }).Count

        # Step 2-4: Focus message box, type, send, and verify with autonomous retry
        $verified = $false
        for ($sendAttempt = 1; $sendAttempt -le 2; $sendAttempt++) {
            if ($sendAttempt -gt 1) {
                [void](Focus-TargetWindow $browser)
            }
            # Prefer UIA Edit/Document controls matching common chat input names before OCR/ratio fallback
            $msgBox = @(Find-UIElements $browser "" 25 | Where-Object {
                ($_.controlType -eq "Edit" -or $_.controlType -eq "Document") -and
                $_.name -match 'Message|Type a message|Write a message' -and
                $_.x -gt $splitX
            })
            if ($msgBox.Count -eq 0) {
                $msgBox = @(Find-UIElements $browser "Message" 5 | Where-Object {
                    $_.y -gt ($rect.Top + $winH * 0.65) -and $_.x -gt $splitX
                })
            }
            if ($msgBox.Count -eq 0) {
                $msgBox = @(Find-OcrElements $browser "Message" 5 | Where-Object {
                    $_.y -gt ($rect.Top + $winH * 0.65) -and $_.x -gt $splitX
                })
            }
            if ($msgBox.Count -gt 0) {
                [void](Invoke-MouseAction "click" $msgBox[0].x $msgBox[0].y -1 -1 0)
            } else {
                $fallbackX = [int](($splitX + $rect.Right) / 2)
                $fallbackY = [int]($rect.Bottom - $(if ($sendAttempt -eq 1) { 62 } else { 48 }))
                [void](Invoke-MouseAction "click" $fallbackX $fallbackY -1 -1 0)
            }
            Start-Sleep -Milliseconds 140

            # Attempt 1: direct Win32 SendInput; Attempt 2: universal clipboard fallback (Ctrl+V)
            Send-TextReliable $Text $true ($sendAttempt -gt 1)

            $verifyHits = @(Wait-ForScreenCondition {
                $hits = @(Find-OcrElements $browser $Text 20 | Where-Object {
                    $_.x -gt $splitX -and $_.y -gt ($rect.Top + 100)
                })
                if (($hits.Count -gt $beforeCount) -or ($beforeCount -eq 0 -and $hits.Count -gt 0)) { $hits } else { $null }
            } 3500)
            if ($verifyHits.Count -gt 0 -and $null -ne $verifyHits[0]) {
                $verified = $true
                break
            }
        }
        if (-not $verified) {
            throw "Typed '$Text' for '$Query', but could not verify it appeared in the chat window."
        }
        [PSCustomObject]@{
            status    = "sent"
            verified  = $true
            recipient = $chatHits[0].name
            message   = $Text
            platform  = $appTarget
        } | ConvertTo-Json -Depth 3
    }

    "react-dm" {
        $appTarget = if ([string]::IsNullOrWhiteSpace($Target)) { "instagram" } else { $Target.Trim().ToLowerInvariant() }
        $reactionName = if ([string]::IsNullOrWhiteSpace($Text)) { "heart" } else { $Text.Trim().ToLowerInvariant() }
        $winTarget = if ($appTarget -match 'insta|whatsapp|messenger|telegram') {
            try { [void](Find-MatchingProcesses $appTarget); $Target.Trim() } catch { Get-DefaultBrowserName }
        } else { $Target.Trim() }

        $proc = Focus-TargetWindow $winTarget
        $rect = New-Object MeuxeWin32+RECT
        [void][MeuxeWin32]::GetWindowRect($proc.MainWindowHandle, [ref]$rect)
        $winW = $rect.Right - $rect.Left
        $winH = $rect.Bottom - $rect.Top

        if (-not [string]::IsNullOrWhiteSpace($Query)) {
            $chatHits = @(Find-OcrElements $winTarget $Query 3 | Where-Object { $_.y -gt ($rect.Top + 70) })
            if ($chatHits.Count -gt 0) {
                [void](Invoke-MouseAction "click" $chatHits[0].x $chatHits[0].y -1 -1 0)
                Start-Sleep -Milliseconds 500
            }
        }

        # Locate latest incoming message bubble using dynamic sidebar landmark split
        $allReactOcr = @(Find-OcrElements $winTarget "" 60 $proc)
        $splitX = Get-ChatSidebarSplitX $allReactOcr $rect $winW
        $msgLines = @($allReactOcr | Where-Object {
            $_.x -gt $splitX -and
            $_.x -lt ($rect.Left + $winW * 0.72) -and
            $_.y -gt ($rect.Top + 140) -and
            $_.y -lt ($rect.Bottom - 95)
        } | Sort-Object y -Descending)
        $bubbleX = if ($msgLines.Count -gt 0) { $msgLines[0].x } else { [int]($splitX + ($rect.Right - $splitX) * 0.30) }
        $bubbleY = if ($msgLines.Count -gt 0) { $msgLines[0].y } else { [int]($rect.Bottom - 140) }

        if ($appTarget -match 'insta' -and ($reactionName -match 'heart|love|❤️|❤')) {
            [void](Invoke-MouseAction "double-click" $bubbleX $bubbleY -1 -1 0)
        } else {
            [void](Invoke-MouseAction "hover" $bubbleX $bubbleY -1 -1 0)
            Start-Sleep -Milliseconds 350
            $reactBtn = @(Find-UIElements $winTarget "React" 3)
            if ($reactBtn.Count -eq 0) { $reactBtn = @(Find-UIElements $winTarget "Add reaction" 3) }
            if ($reactBtn.Count -gt 0) {
                [void](Invoke-MouseAction "click" $reactBtn[0].x $reactBtn[0].y -1 -1 0)
                Start-Sleep -Milliseconds 300
                $emoji = switch -Regex ($reactionName) {
                    'heart|love' { "❤️" }
                    'like|thumb' { "👍" }
                    'laugh|haha' { "😂" }
                    'wow'        { "😮" }
                    'sad|cry'    { "😢" }
                    default      { $Text }
                }
                $emojiHit = @(Find-UIElements $winTarget $emoji 1)
                if ($emojiHit.Count -eq 0) { $emojiHit = @(Find-OcrElements $winTarget $emoji 1) }
                if ($emojiHit.Count -gt 0) {
                    [void](Invoke-MouseAction "click" $emojiHit[0].x $emojiHit[0].y -1 -1 0)
                } elseif ($reactionName -match 'heart|love|❤️|❤') {
                    [void](Invoke-MouseAction "double-click" $bubbleX $bubbleY -1 -1 0)
                } else {
                    throw "Reaction emoji '$reactionName' not found in picker (enable CDP 9222 for reliable emoji reactions)."
                }
            } elseif ($reactionName -match 'heart|love|❤️|❤') {
                [void](Invoke-MouseAction "double-click" $bubbleX $bubbleY -1 -1 0)
            } else {
                throw "Reaction picker not found for '$reactionName' (enable CDP 9222 for reliable emoji reactions)."
            }
        }
        [PSCustomObject]@{ status = "reacted"; platform = $appTarget; reaction = $reactionName; x = $bubbleX; y = $bubbleY } | ConvertTo-Json -Depth 2
    }

    "check-dm" {
        $appTarget = if ([string]::IsNullOrWhiteSpace($Target)) { "instagram" } else { $Target.Trim().ToLowerInvariant() }
        $winTarget = if ($appTarget -match 'insta|whatsapp|messenger|telegram') {
            try { [void](Find-MatchingProcesses $appTarget); $Target.Trim() } catch { Get-DefaultBrowserName }
        } else { $Target.Trim() }

        $proc = (Find-MatchingProcesses $winTarget)[0]
        # 2.8b Guard minimized windows (rect -32000) before computing capture rectangles
        if ([MeuxeWin32]::IsIconic($proc.MainWindowHandle)) {
            [void][MeuxeWin32]::ShowWindow($proc.MainWindowHandle, 9)
            Start-Sleep -Milliseconds 180
        }
        $rect = New-Object MeuxeWin32+RECT
        [void][MeuxeWin32]::GetWindowRect($proc.MainWindowHandle, [ref]$rect)
        $winW = $rect.Right - $rect.Left
        $winH = $rect.Bottom - $rect.Top

        $ocr = @(Find-OcrElements $winTarget "" 60 $proc | Sort-Object y, x)
        $splitX = Get-ChatSidebarSplitX $ocr $rect $winW
        $chatLines = @($ocr | Where-Object {
            $_.x -gt $splitX -and $_.y -gt ($rect.Top + 110) -and $_.y -lt ($rect.Bottom - 85)
        } | ForEach-Object { $_.name })
        $sidebarLines = @($ocr | Where-Object {
            $_.x -le $splitX -and $_.y -gt ($rect.Top + 100)
        } | ForEach-Object { $_.name })

        [PSCustomObject]@{
            process      = $proc.ProcessName
            windowTitle  = $proc.MainWindowTitle
            chatLines    = $chatLines
            sidebarLines = $sidebarLines
        } | ConvertTo-Json -Depth 3
    }

    "screen-read" {
        $winTarget = $Target
        $winInfo = $null
        $focusedProc = $null
        if (-not [string]::IsNullOrWhiteSpace($winTarget)) {
            $focusedProc = Focus-TargetWindow $winTarget
            Start-Sleep -Milliseconds 150
            $rect = New-Object MeuxeWin32+RECT
            [void][MeuxeWin32]::GetWindowRect($focusedProc.MainWindowHandle, [ref]$rect)
            $winInfo = [PSCustomObject]@{
                process = $focusedProc.ProcessName
                title   = $focusedProc.MainWindowTitle
                left    = $rect.Left
                top     = $rect.Top
                width   = ($rect.Right - $rect.Left)
                height  = ($rect.Bottom - $rect.Top)
            }
        }
        # 2.4b Reuse already-focused process to avoid double Focus-TargetWindow call
        $ocrItems = @(Find-OcrElements $winTarget $Query $Limit $focusedProc | Sort-Object y, x)
        $uiItems = @(Find-UIElements $winTarget $Query ([Math]::Min($Limit, 30)) | Sort-Object y, x)
        [PSCustomObject]@{
            window      = $winInfo
            visibleText = $ocrItems
            uiElements  = $uiItems
        } | ConvertTo-Json -Depth 4
    }

    "list-apps" {
        $apps = Get-InstalledAppsList $Query | Select-Object -First $Limit name, version, publisher
        $apps | ConvertTo-Json -Depth 3
    }

    "uninstall" {
        if ([string]::IsNullOrWhiteSpace($Target)) {
            throw "Target app name is required."
        }
        if (Get-Command "winget" -ErrorAction SilentlyContinue) {
            $wingetOut = & winget uninstall --name $Target --accept-source-agreements --silent 2>&1
            if ($LASTEXITCODE -eq 0) {
                [PSCustomObject]@{ app = $Target; method = "winget"; status = "uninstalled" } | ConvertTo-Json -Depth 2
                break
            }
        }
        $matched = @(Get-InstalledAppsList $Target)
        if ($matched.Count -gt 0) {
            $app = $matched[0]
            $cmdStr = if (-not [string]::IsNullOrWhiteSpace($app.quietUninstall)) { $app.quietUninstall } else { $app.uninstallString }
            if (-not [string]::IsNullOrWhiteSpace($cmdStr)) {
                # 2.9b Run registry uninstaller visibly with bounded wait so interactive dialogs never hang hidden
                $uninstProc = Start-Process "cmd.exe" -ArgumentList "/C $cmdStr" -PassThru
                $finished = $uninstProc.WaitForExit(120000)
                [PSCustomObject]@{ app = $app.name; method = "registry"; command = $cmdStr; timedOut = (-not $finished); status = $(if ($finished) { "completed" } else { "running_timeout" }) } | ConvertTo-Json -Depth 2
                break
            }
        }
        $pkg = Get-AppxPackage -Name "*$Target*" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($pkg) {
            Remove-AppxPackage -Package $pkg.PackageFullName
            [PSCustomObject]@{ app = $pkg.Name; method = "appx"; status = "uninstalled" } | ConvertTo-Json -Depth 2
            break
        }
        throw "Could not find an uninstaller for '$Target'."
    }

    "automate" {
        if ([string]::IsNullOrWhiteSpace($StepsJson)) {
            throw "StepsJson is required (JSON array of steps)."
        }
        $steps = @($StepsJson | ConvertFrom-Json)
        $log = @()
        $stepResults = @()
        $overallStatus = "completed"
        $stepIndex = 0
        foreach ($step in $steps) {
            $stepIndex++
            $abortReason = [MeuxeWin32]::CheckEmergencyAbort()
            if (-not [string]::IsNullOrEmpty($abortReason)) {
                $stepResults += [PSCustomObject]@{ step = $stepIndex; op = [string]$step.op; ok = $false; verified = $false; detail = "Automation aborted mid-loop: $abortReason" }
                $overallStatus = "aborted"
                break
            }
            $op = [string]$step.op
            $stepTarget = if (-not [string]::IsNullOrWhiteSpace($step.target)) { [string]$step.target } else { $Target }
            $stepOk = $false
            $stepVerified = $false
            $stepDetail = ""
            try {
                switch ($op.ToLowerInvariant()) {
                    "wait"       {
                        $ms = if ($null -ne $step.ms) { [int]$step.ms } else { 300 }
                        Start-Sleep -Milliseconds $ms
                        $stepOk = $true; $stepVerified = $true; $stepDetail = "waited ${ms}ms"
                    }
                    "open"       {
                        $resApp = Resolve-AppExecutable ([string]$step.target)
                        if ($resApp -and $resApp.target) {
                            Start-Process -FilePath $resApp.target
                        } else {
                            Start-Process -FilePath ([string]$step.target)
                        }
                        # Verify a matching process/window appeared within ~3s
                        $opened = $false
                        $swOpen = [System.Diagnostics.Stopwatch]::StartNew()
                        while ($swOpen.ElapsedMilliseconds -lt 3000) {
                            try {
                                $found = @(Find-MatchingProcesses ([string]$step.target))
                                if ($found.Count -gt 0) { $opened = $true; break }
                            } catch { }
                            Start-Sleep -Milliseconds 250
                        }
                        $stepOk = $true; $stepVerified = $opened; $stepDetail = $(if ($opened) { "window appeared" } else { "launched (window not yet confirmed)" })
                    }
                    "focus"      {
                        $p = Focus-TargetWindow ([string]$step.target)
                        $stepOk = $true; $stepVerified = ([MeuxeWin32]::GetForegroundWindow() -eq $p.MainWindowHandle)
                        $stepDetail = $p.ProcessName
                    }
                    "hover"      { [void](Invoke-MouseAction "hover" ([int]$step.x) ([int]$step.y) -1 -1 0); $stepOk = $true; $stepVerified = $true }
                    "move"       { [void](Invoke-MouseAction "move" ([int]$step.x) ([int]$step.y) -1 -1 0); $stepOk = $true; $stepVerified = $true }
                    "click"      {
                        if (-not [string]::IsNullOrWhiteSpace($stepTarget)) { [void](Focus-TargetWindow $stepTarget) }
                        $cx = if ($null -ne $step.x) { [int]$step.x } else { -1 }
                        $cy = if ($null -ne $step.y) { [int]$step.y } else { -1 }
                        $patchX = $cx; $patchY = $cy
                        if ($patchX -eq -1 -or $patchY -eq -1) {
                            $cpt = New-Object MeuxeWin32+POINT
                            if ([MeuxeWin32]::GetCursorPos([ref]$cpt)) { $patchX = $cpt.X; $patchY = $cpt.Y }
                        }
                        $vsClick = [System.Windows.Forms.SystemInformation]::VirtualScreen
                        function Get-ClickPatchHash([int]$PX, [int]$PY, $VB) {
                            try {
                                $left = [Math]::Max($VB.Left, $PX - 32)
                                $top = [Math]::Max($VB.Top, $PY - 32)
                                $right = [Math]::Min($VB.Right, $PX + 32)
                                $bottom = [Math]::Min($VB.Bottom, $PY + 32)
                                $w = $right - $left; $h = $bottom - $top
                                if ($w -lt 8 -or $h -lt 8) { return "" }
                                $bmp = New-Object System.Drawing.Bitmap($w, $h)
                                $gfx = [System.Drawing.Graphics]::FromImage($bmp)
                                $gfx.CopyFromScreen($left, $top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
                                $gfx.Dispose()
                                $ms = New-Object System.IO.MemoryStream
                                $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
                                $bmp.Dispose()
                                $b64 = [Convert]::ToBase64String($ms.ToArray())
                                $ms.Dispose()
                                return $b64
                            } catch { return "" }
                        }
                        $fgBefore = [MeuxeWin32]::GetForegroundWindow()
                        $focusRectBefore = try { [System.Windows.Automation.AutomationElement]::FocusedElement.Current.BoundingRectangle.ToString() } catch { "" }
                        $patchBefore = Get-ClickPatchHash $patchX $patchY $vsClick
                        [void](Invoke-MouseAction "click" $cx $cy -1 -1 0)
                        Start-Sleep -Milliseconds 140
                        $fgChanged = ([MeuxeWin32]::GetForegroundWindow() -ne $fgBefore)
                        $focusRectAfter = try { [System.Windows.Automation.AutomationElement]::FocusedElement.Current.BoundingRectangle.ToString() } catch { "" }
                        $focusElChanged = ($focusRectAfter -ne $focusRectBefore)
                        $patchAfter = Get-ClickPatchHash $patchX $patchY $vsClick
                        $patchChanged = (-not [string]::IsNullOrEmpty($patchBefore) -and -not [string]::IsNullOrEmpty($patchAfter) -and $patchAfter -ne $patchBefore)
                        $stepOk = $true
                        $stepVerified = ($fgChanged -or $focusElChanged -or $patchChanged)
                        $stepDetail = "fg=$fgChanged focus=$focusElChanged px=$patchChanged"
                    }
                    "double-click" {
                        if (-not [string]::IsNullOrWhiteSpace($stepTarget)) { [void](Focus-TargetWindow $stepTarget) }
                        [void](Invoke-MouseAction "double-click" ([int]$step.x) ([int]$step.y) -1 -1 0)
                        $stepOk = $true; $stepVerified = $true
                    }
                    "right-click"  {
                        if (-not [string]::IsNullOrWhiteSpace($stepTarget)) { [void](Focus-TargetWindow $stepTarget) }
                        [void](Invoke-MouseAction "right-click" ([int]$step.x) ([int]$step.y) -1 -1 0)
                        $stepOk = $true; $stepVerified = $true
                    }
                    "scroll"     {
                        $sx = if ($null -ne $step.x) { [int]$step.x } else { -1 }
                        $sy = if ($null -ne $step.y) { [int]$step.y } else { -1 }
                        $amt = if ($null -ne $step.amount) { [int]$step.amount } else { -120 }
                        [void](Invoke-MouseAction "scroll" $sx $sy -1 -1 $amt)
                        $stepOk = $true; $stepVerified = $true
                    }
                    "ui-click"   {
                        if (-not [string]::IsNullOrWhiteSpace($stepTarget)) { [void](Focus-TargetWindow $stepTarget) }
                        $vr = Invoke-VerifiedClick $stepTarget ([string]$step.query) $false
                        $stepOk = $true
                        $stepVerified = [bool]($vr.verified -or $vr.effectDetected)
                        $stepDetail = [string]$vr.type
                    }
                    "type"       {
                        $tJson = Invoke-WinControlCommand -Command "type" -Target $stepTarget -Text ([string]$step.text) -PressEnter ([bool]$step.enter)
                        $tObj = $tJson | ConvertFrom-Json
                        $stepOk = $true; $stepVerified = [bool]$tObj.verified; $stepDetail = [string]$tObj.verifyMethod
                    }
                    "hotkey"     {
                        $hJson = Invoke-WinControlCommand -Command "hotkey" -Target $stepTarget -Keys ([string]$step.keys)
                        $hObj = $hJson | ConvertFrom-Json
                        $stepOk = $true; $stepVerified = [bool]$hObj.verified
                        $stepDetail = "focus=$($hObj.focusChanged) title=$($hObj.titleChanged) px=$($hObj.pixelsChanged)"
                    }
                    default      { throw "Unknown automate step op '$op'." }
                }

                # Optional expect post-condition check (same pattern as skydive)
                $expectStr = if ($null -ne $step.expect) { [string]$step.expect } else { "" }
                if (-not [string]::IsNullOrWhiteSpace($expectStr)) {
                    $timeoutMs = if ($null -ne $step.timeoutMs) { [int]$step.timeoutMs } else { 2500 }
                    $foundExp = @(Wait-ForScreenCondition {
                        $f = @(Find-OcrElements $stepTarget $expectStr 1)
                        if ($f.Count -eq 0) { $f = @(Find-UIElements $stepTarget $expectStr 1) }
                        $f
                    } $timeoutMs)
                    if ($foundExp.Count -gt 0 -and $null -ne $foundExp[0]) {
                        $stepVerified = $true
                        $stepDetail = "expect matched '$expectStr'"
                    } else {
                        $stepOk = $false
                        $stepVerified = $false
                        $stepDetail = "expect '$expectStr' not found within ${timeoutMs}ms"
                    }
                }
            } catch {
                $stepOk = $false
                $stepVerified = $false
                $stepDetail = $_.Exception.Message
            }

            $log += $op
            $stepResults += [PSCustomObject]@{ step = $stepIndex; op = $op; ok = $stepOk; verified = $stepVerified; detail = $stepDetail }
            $stopOnErr = if ($null -ne $step.stopOnError) { [bool]$step.stopOnError } else { $true }
            if (-not $stepOk -and $stopOnErr) {
                $overallStatus = "partial"
                break
            }
        }
        [PSCustomObject]@{
            executed = $log
            status   = $overallStatus
            total    = $steps.Count
            passed   = @($stepResults | Where-Object { $_.ok }).Count
            results  = $stepResults
        } | ConvertTo-Json -Depth 4
    }

    "power" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (shutdown, restart, sleep, hibernate, lock, signout, cancel-shutdown)."
        }
        switch ($Action.ToLowerInvariant()) {
            "shutdown"        { shutdown.exe /s /t 5 /c "Asuna is shutting down your PC..." }
            "restart"         { shutdown.exe /r /t 5 /c "Asuna is restarting your PC..." }
            "cancel-shutdown" { shutdown.exe /a }
            "sleep"           { [void][MeuxeWin32]::SetSuspendState($false, $false, $false) }
            "hibernate"       { [void][MeuxeWin32]::SetSuspendState($true, $false, $false) }
            "lock"            { rundll32.exe user32.dll,LockWorkStation }
            "signout"         { shutdown.exe /l }
            default           { throw "Unknown power action '$Action'." }
        }
        [PSCustomObject]@{ power = $Action.ToLowerInvariant(); status = "ok" } | ConvertTo-Json -Depth 2
    }

    "install" {
        if ([string]::IsNullOrWhiteSpace($Target)) {
            throw "Target app or winget ID is required."
        }
        if (-not (Get-Command "winget" -ErrorAction SilentlyContinue)) {
            throw "winget is not available on this system."
        }
        $isId = $Target -match '\.'
        if ($isId) {
            & winget install --id $Target --accept-package-agreements --accept-source-agreements --silent
        } else {
            & winget install --name $Target --accept-package-agreements --accept-source-agreements --silent
        }
        if ($LASTEXITCODE -ne 0) {
            throw "winget install exited with code $LASTEXITCODE"
        }
        [PSCustomObject]@{ installed = $Target; status = "installed" } | ConvertTo-Json -Depth 2
    }

    "file" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (move, copy, rename, delete, mkdir)."
        }
        switch ($Action.ToLowerInvariant()) {
            "move" {
                if ([string]::IsNullOrWhiteSpace($Source) -or [string]::IsNullOrWhiteSpace($Target)) {
                    throw "-Source and -Target are required for move."
                }
                Move-Item -Path $Source -Destination $Target -Force
                [PSCustomObject]@{ action = "move"; from = $Source; to = $Target; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "copy" {
                if ([string]::IsNullOrWhiteSpace($Source) -or [string]::IsNullOrWhiteSpace($Target)) {
                    throw "-Source and -Target are required for copy."
                }
                Copy-Item -Path $Source -Destination $Target -Recurse -Force
                [PSCustomObject]@{ action = "copy"; from = $Source; to = $Target; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "rename" {
                if ([string]::IsNullOrWhiteSpace($Path) -or [string]::IsNullOrWhiteSpace($Target)) {
                    throw "-Path and -Target (new name) are required for rename."
                }
                Rename-Item -Path $Path -NewName $Target -Force
                [PSCustomObject]@{ action = "rename"; path = $Path; newName = $Target; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "delete" {
                $delTarget = if (-not [string]::IsNullOrWhiteSpace($Path)) { $Path } else { $Target }
                if ([string]::IsNullOrWhiteSpace($delTarget)) {
                    throw "-Path or -Target is required for delete."
                }
                # 2.9 Move to Recycle Bin safely instead of permanent delete
                Add-Type -AssemblyName Microsoft.VisualBasic
                if (Test-Path $delTarget -PathType Container) {
                    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory(
                        $delTarget,
                        [Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs,
                        [Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin
                    )
                } elseif (Test-Path $delTarget -PathType Leaf) {
                    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile(
                        $delTarget,
                        [Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs,
                        [Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin
                    )
                } else {
                    throw "Path not found: $delTarget"
                }
                [PSCustomObject]@{ action = "delete"; path = $delTarget; recycleBin = $true; status = "recycled" } | ConvertTo-Json -Depth 2
            }
            "mkdir" {
                $dirPath = if (-not [string]::IsNullOrWhiteSpace($Path)) { $Path } else { $Target }
                if ([string]::IsNullOrWhiteSpace($dirPath)) {
                    throw "-Path or -Target is required for mkdir."
                }
                New-Item -ItemType Directory -Path $dirPath -Force | Out-Null
                [PSCustomObject]@{ action = "mkdir"; path = $dirPath; status = "created" } | ConvertTo-Json -Depth 2
            }
            default { throw "Unknown file action '$Action'." }
        }
    }

    "system" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (brightness, volume, theme, wifi, wallpaper, screenshot, empty-recycle-bin)."
        }
        switch ($Action.ToLowerInvariant()) {
            "brightness" {
                $level = [Math]::Max(0, [Math]::Min(100, $Amount))
                try {
                    $monitor = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop
                    Invoke-CimMethod -InputObject $monitor -MethodName WmiSetBrightness -Arguments @{ Timeout = [uint32]1; Brightness = [byte]$level } | Out-Null
                    [PSCustomObject]@{ setting = "brightness"; level = $level; method = "wmi"; status = "ok" } | ConvertTo-Json -Depth 2
                } catch {
                    # 2.9b Direct DDC/CI fallback for external monitors via dxva2.dll
                    $updatedCount = [MeuxeWin32]::SetExternalBrightness($level)
                    if ($updatedCount -gt 0) {
                        [PSCustomObject]@{ setting = "brightness"; level = $level; method = "ddc-ci"; monitors = $updatedCount; status = "ok" } | ConvertTo-Json -Depth 2
                    } else {
                        throw "Brightness control unavailable via both WMI and DDC/CI on this display."
                    }
                }
            }
            "volume" {
                if ($Amount -lt 0) {
                    $cur = [MeuxeWin32]::GetMasterVolumePercent()
                    [PSCustomObject]@{ setting = "volume"; level = $cur; method = "coreaudio"; status = "ok" } | ConvertTo-Json -Depth 2
                } else {
                    $setVal = [MeuxeWin32]::SetMasterVolumePercent($Amount)
                    [PSCustomObject]@{ setting = "volume"; level = $setVal; method = "coreaudio"; status = "ok" } | ConvertTo-Json -Depth 2
                }
            }
            "theme" {
                $val = if ($Target -eq "light") { 1 } else { 0 }
                $reg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
                Set-ItemProperty -Path $reg -Name AppsUseLightTheme -Value $val
                Set-ItemProperty -Path $reg -Name SystemUsesLightTheme -Value $val
                [PSCustomObject]@{ setting = "theme"; mode = $(if ($val -eq 1) { "light" } else { "dark" }); status = "ok" } | ConvertTo-Json -Depth 2
            }
            "wifi" {
                # 2.9b Discover Wi-Fi adapter dynamically via Get-NetAdapter
                $state = if ($Target -eq "off") { "disabled" } else { "enabled" }
                $adapter = Get-NetAdapter -Physical -ErrorAction SilentlyContinue | Where-Object {
                    $_.InterfaceDescription -match 'Wi-?Fi|Wireless|802\.11|WLAN' -or $_.Name -match 'Wi-?Fi|Wireless|WLAN'
                } | Select-Object -First 1
                $ifName = if ($adapter) { $adapter.Name } else { "Wi-Fi" }
                netsh interface set interface name="$ifName" admin=$state | Out-Null
                [PSCustomObject]@{ setting = "wifi"; adapter = $ifName; state = $state; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "wallpaper" {
                if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path $Path)) {
                    throw "Valid -Path to image is required."
                }
                [void][MeuxeWin32]::SystemParametersInfo(0x0014, 0, (Resolve-Path $Path).Path, 3)
                [PSCustomObject]@{ setting = "wallpaper"; path = $Path; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "screenshot" {
                $outPath = if (-not [string]::IsNullOrWhiteSpace($Path)) {
                    $Path
                } else {
                    Join-Path ([Environment]::GetFolderPath("Desktop")) ("Asuna_Screenshot_" + (Get-Date -Format "yyyyMMdd_HHmmss") + ".png")
                }
                $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
                $bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
                $gfx = [System.Drawing.Graphics]::FromImage($bmp)
                $gfx.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
                $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
                $gfx.Dispose()
                $bmp.Dispose()
                [PSCustomObject]@{ setting = "screenshot"; path = $outPath; status = "saved" } | ConvertTo-Json -Depth 2
            }
            "empty-recycle-bin" {
                Clear-RecycleBin -Force -ErrorAction SilentlyContinue
                [PSCustomObject]@{ setting = "empty-recycle-bin"; status = "ok" } | ConvertTo-Json -Depth 2
            }
            default { throw "Unknown system action '$Action'." }
        }
    }

    "media" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (play-pause, next, prev, stop, vol-up, vol-down, mute)."
        }
        switch ($Action.ToLowerInvariant()) {
            "play-pause" { Send-VirtualKey 0xB3 }
            "next"       { Send-VirtualKey 0xB0 }
            "prev"       { Send-VirtualKey 0xB1 }
            "stop"       { Send-VirtualKey 0xB2 }
            "mute"       { Send-VirtualKey 0xAD }
            "vol-down"   { Send-VirtualKey 0xAE }
            "vol-up"     { Send-VirtualKey 0xAF }
            default      { throw "Unknown media action '$Action'." }
        }
        [PSCustomObject]@{ media = $Action.ToLowerInvariant(); status = "sent" } | ConvertTo-Json -Depth 2
    }

    "hotkey" {
        if ([string]::IsNullOrWhiteSpace($Keys)) {
            throw "Keys is required (SendKeys format, e.g. '^f', '^l', '%{TAB}')."
        }
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            [void](Focus-TargetWindow $Target)
        }
        $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $fgBefore = [MeuxeWin32]::GetForegroundWindow()
        $titleBefore = ""
        $pidBefore = [uint32]0
        if ($fgBefore -ne [IntPtr]::Zero) {
            [void][MeuxeWin32]::GetWindowThreadProcessId($fgBefore, [ref]$pidBefore)
            if ($pidBefore -gt 0) {
                $pB = Get-Process -Id $pidBefore -ErrorAction SilentlyContinue
                if ($pB) { $titleBefore = [string]$pB.MainWindowTitle }
            }
        }
        function Get-HotkeyThumb([IntPtr]$Hwnd) {
            try {
                $r = New-Object MeuxeWin32+RECT
                if ($Hwnd -eq [IntPtr]::Zero -or -not [MeuxeWin32]::GetWindowRect($Hwnd, [ref]$r)) { return "" }
                $sx = [Math]::Max($vs.Left, $r.Left)
                $sy = [Math]::Max($vs.Top, $r.Top)
                $sw = [Math]::Min($vs.Right, $r.Right) - $sx
                $sh = [Math]::Min($vs.Bottom, $r.Bottom) - $sy
                if ($sw -lt 20 -or $sh -lt 20) { return "" }
                $full = New-Object System.Drawing.Bitmap($sw, $sh)
                $g = [System.Drawing.Graphics]::FromImage($full)
                $g.CopyFromScreen($sx, $sy, 0, 0, (New-Object System.Drawing.Size($sw, $sh)))
                $g.Dispose()
                $th = New-Object System.Drawing.Bitmap(160, 90)
                $tg = [System.Drawing.Graphics]::FromImage($th)
                $tg.DrawImage($full, 0, 0, 160, 90)
                $tg.Dispose(); $full.Dispose()
                $ms = New-Object System.IO.MemoryStream
                $th.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
                $th.Dispose()
                $b64 = [Convert]::ToBase64String($ms.ToArray())
                $ms.Dispose()
                return $b64
            } catch { return "" }
        }
        $thumbBefore = Get-HotkeyThumb $fgBefore

        # Shared SendInput VK hotkey parser supporting modifiers (^ + %), braced tokens ({ENTER}, {TAB}, {F1}..{F12}, etc.),
        # and whitespace-separated sequences like "^a {BACKSPACE}"
        $vkMap = @{
            "ENTER" = 0x0D; "RETURN" = 0x0D; "TAB" = 0x09; "ESC" = 0x1B; "ESCAPE" = 0x1B
            "BACKSPACE" = 0x08; "BS" = 0x08; "DELETE" = 0x2E; "DEL" = 0x2E
            "INSERT" = 0x2D; "INS" = 0x2D; "HOME" = 0x24; "END" = 0x23
            "PGUP" = 0x21; "PGDN" = 0x22; "LEFT" = 0x25; "UP" = 0x26
            "RIGHT" = 0x27; "DOWN" = 0x28; "SPACE" = 0x20
            "F1" = 0x70; "F2" = 0x71; "F3" = 0x72; "F4" = 0x73; "F5" = 0x74; "F6" = 0x75
            "F7" = 0x76; "F8" = 0x77; "F9" = 0x78; "F10" = 0x79; "F11" = 0x7A; "F12" = 0x7B
        }
        $tokens = @($Keys.Trim().Split(' ', [System.StringSplitOptions]::RemoveEmptyEntries))
        foreach ($tok in $tokens) {
            $useCtrl = $tok.Contains("^")
            $useShift = $tok.Contains("+")
            $useAlt = $tok.Contains("%")
            $clean = ($tok -replace '[\^\+%#{}]', '').Trim().ToUpperInvariant()
            if ($vkMap.ContainsKey($clean)) {
                [MeuxeWin32]::SendKeyVk([uint16]$vkMap[$clean], $useCtrl, $useShift, $useAlt)
            } elseif ($clean.Length -eq 1) {
                [MeuxeWin32]::SendKeyVk([uint16][char]$clean, $useCtrl, $useShift, $useAlt)
            } else {
                [System.Windows.Forms.SendKeys]::SendWait($tok)
            }
            if ($tokens.Count -gt 1) { Start-Sleep -Milliseconds 35 }
        }
        Start-Sleep -Milliseconds 160

        $fgAfter = [MeuxeWin32]::GetForegroundWindow()
        $titleAfter = ""
        $pidAfter = [uint32]0
        if ($fgAfter -ne [IntPtr]::Zero) {
            [void][MeuxeWin32]::GetWindowThreadProcessId($fgAfter, [ref]$pidAfter)
            if ($pidAfter -gt 0) {
                $pA = Get-Process -Id $pidAfter -ErrorAction SilentlyContinue
                if ($pA) { $titleAfter = [string]$pA.MainWindowTitle }
            }
        }
        $focusChanged = ($fgAfter -ne $fgBefore)
        $titleChanged = ($titleAfter -ne $titleBefore)
        $thumbAfter = Get-HotkeyThumb $fgAfter
        $pixelsChanged = (-not [string]::IsNullOrEmpty($thumbBefore) -and -not [string]::IsNullOrEmpty($thumbAfter) -and $thumbAfter -ne $thumbBefore)
        $verified = ($focusChanged -or $titleChanged -or $pixelsChanged)

        [PSCustomObject]@{
            target        = $Target
            keys          = $Keys
            verified      = $verified
            focusChanged  = $focusChanged
            titleChanged  = $titleChanged
            pixelsChanged = $pixelsChanged
            status        = "sent"
        } | ConvertTo-Json -Depth 2
    }

    "type" {
        if ([string]::IsNullOrWhiteSpace($Text)) {
            throw "Text is required."
        }
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            [void](Focus-TargetWindow $Target)
        }

        $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $focusedEl = $null
        $valuePat = $null
        $valBefore = $null
        $hasValuePat = $false
        $captureRect = $null
        $verifyMethod = "none"

        # 1. Inspect focused UI Automation element (ValuePattern first, then padded BoundingRectangle)
        try {
            $focusedEl = [System.Windows.Automation.AutomationElement]::FocusedElement
            if ($null -ne $focusedEl) {
                $vpTmp = $null
                if ($focusedEl.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vpTmp)) {
                    $valuePat = $vpTmp
                    $valBefore = [string]$valuePat.Current.Value
                    $hasValuePat = $true
                    $verifyMethod = "uia-value"
                } else {
                    $br = $focusedEl.Current.BoundingRectangle
                    if (-not $br.IsEmpty -and $br.Width -gt 8 -and $br.Height -gt 8) {
                        $pad = 24
                        $cLeft = [Math]::Max($vs.Left, [int]$br.Left - $pad)
                        $cTop = [Math]::Max($vs.Top, [int]$br.Top - $pad)
                        $cRight = [Math]::Min($vs.Right, [int]($br.Left + $br.Width) + $pad)
                        $cBottom = [Math]::Min($vs.Bottom, [int]($br.Top + $br.Height) + $pad)
                        if (($cRight - $cLeft) -gt 12 -and ($cBottom - $cTop) -gt 12) {
                            $captureRect = @{ Left = $cLeft; Top = $cTop; Width = ($cRight - $cLeft); Height = ($cBottom - $cTop) }
                            $verifyMethod = "focused-rect"
                        }
                    }
                }
            }
        } catch { }

        function Get-TypeSnapshotHash {
            param($RectOverride, $VirtualBounds)
            try {
                if ($null -ne $RectOverride) {
                    $sx = $RectOverride.Left; $sy = $RectOverride.Top
                    $sw = $RectOverride.Width; $sh = $RectOverride.Height
                    $fullBmp = New-Object System.Drawing.Bitmap($sw, $sh)
                    $fgGfx = [System.Drawing.Graphics]::FromImage($fullBmp)
                    $fgGfx.CopyFromScreen($sx, $sy, 0, 0, (New-Object System.Drawing.Size($sw, $sh)))
                    $fgGfx.Dispose()
                } else {
                    $fgHwnd = [MeuxeWin32]::GetForegroundWindow()
                    $r = New-Object MeuxeWin32+RECT
                    if ($fgHwnd -eq [IntPtr]::Zero -or -not [MeuxeWin32]::GetWindowRect($fgHwnd, [ref]$r)) { return "" }
                    $sx = [Math]::Max($VirtualBounds.Left, $r.Left)
                    $sy = [Math]::Max($VirtualBounds.Top, $r.Top)
                    $sr = [Math]::Min($VirtualBounds.Right, $r.Right)
                    $sb = [Math]::Min($VirtualBounds.Bottom, $r.Bottom)
                    $sw = $sr - $sx; $sh = $sb - $sy
                    if ($sw -lt 20 -or $sh -lt 20) { return "" }
                    $fullBmp = New-Object System.Drawing.Bitmap($sw, $sh)
                    $fgGfx = [System.Drawing.Graphics]::FromImage($fullBmp)
                    $fgGfx.CopyFromScreen($sx, $sy, 0, 0, (New-Object System.Drawing.Size($sw, $sh)))
                    $fgGfx.Dispose()
                }
                # Downscale to 160x90 thumbnail so changes anywhere in the window/input are caught cheaply
                $thumb = New-Object System.Drawing.Bitmap(160, 90)
                $tg = [System.Drawing.Graphics]::FromImage($thumb)
                $tg.DrawImage($fullBmp, 0, 0, 160, 90)
                $tg.Dispose()
                $fullBmp.Dispose()
                $tms = New-Object System.IO.MemoryStream
                $thumb.Save($tms, [System.Drawing.Imaging.ImageFormat]::Png)
                $thumb.Dispose()
                $b64 = [Convert]::ToBase64String($tms.ToArray())
                $tms.Dispose()
                return $b64
            } catch { return "" }
        }

        function Test-TypeEffect {
            if ($hasValuePat -and $null -ne $valuePat) {
                try {
                    $valAfter = [string]$valuePat.Current.Value
                    return ($valAfter -ne $valBefore) -or $valAfter.Contains($Text)
                } catch { }
            }
            if (-not [string]::IsNullOrEmpty($snapBefore)) {
                $snapAfter = Get-TypeSnapshotHash $captureRect $vs
                return (-not [string]::IsNullOrEmpty($snapAfter) -and $snapAfter -ne $snapBefore)
            }
            return $false
        }

        $snapBefore = ""
        if (-not $hasValuePat) {
            if ($verifyMethod -eq "none") { $verifyMethod = "window-thumb" }
            $snapBefore = Get-TypeSnapshotHash $captureRect $vs
        }

        Send-TextReliable $Text ([bool]$PressEnter)
        Start-Sleep -Milliseconds 140
        $effectDetected = Test-TypeEffect
        $retried = $false

        # 4. Never blind-retry with PressEnter=$true unless ValuePattern PROVED the field was unchanged
        $canSafeRetry = (-not $effectDetected) -and ($hasValuePat -or (-not [bool]$PressEnter))
        if ($canSafeRetry -and ($hasValuePat -or -not [string]::IsNullOrEmpty($snapBefore))) {
            $retried = $true
            Send-TextReliable $Text ([bool]$PressEnter) $true
            Start-Sleep -Milliseconds 180
            $effectDetected = Test-TypeEffect
        }

        [PSCustomObject]@{
            target       = $Target
            typed        = $Text
            enter        = [bool]$PressEnter
            verified     = $effectDetected
            retried      = $retried
            verifyMethod = $verifyMethod
        } | ConvertTo-Json -Depth 2
    }

    "search-in-app" {
        if ([string]::IsNullOrWhiteSpace($Target) -or [string]::IsNullOrWhiteSpace($Query)) {
            throw "Both -Target and -Query are required."
        }
        $proc = Focus-TargetWindow $Target
        [MeuxeWin32]::SendKeyVk(0x46, $true, $false, $false) # Ctrl+F via SendInput
        Start-Sleep -Milliseconds 150
        Send-TextReliable $Query $true
        [PSCustomObject]@{ process = $proc.ProcessName; title = $proc.MainWindowTitle; query = $Query } | ConvertTo-Json -Depth 2
    }

    "play-music" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required."
        }
        $encoded = [Uri]::EscapeDataString($Query)
        $url = switch ($Service) {
            "youtube-music" { "https://music.youtube.com/search?q=$encoded" }
            "spotify"       { "https://open.spotify.com/search/$encoded" }
            default         { "https://www.youtube.com/results?search_query=$encoded" }
        }
        Start-Process $url
        [PSCustomObject]@{ service = $Service; query = $Query; url = $url } | ConvertTo-Json -Depth 2
    }

    "web-search" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required."
        }
        $browser = if ([string]::IsNullOrWhiteSpace($Target)) { Get-DefaultBrowserName } else { $Target.Trim() }
        $proc = Focus-TargetWindow $browser
        Start-Sleep -Milliseconds 120
        [MeuxeWin32]::SendKeyVk(0x54, $true, $false, $false) # Ctrl+T
        Start-Sleep -Milliseconds 140
        $dest = if ($Query -match '^https?://') {
            $Query
        } else {
            "https://www.google.com/search?q=" + [Uri]::EscapeDataString($Query)
        }
        [MeuxeWin32]::SendTextUnicode($dest)
        Start-Sleep -Milliseconds 50
        [MeuxeWin32]::SendKeyVk(0x0D, $false, $false, $false) # Enter
        [PSCustomObject]@{ browser = $proc.ProcessName; query = $Query; url = $dest; status = "opened" } | ConvertTo-Json -Depth 2
    }

    "search" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required."
        }
        $roots = if ([string]::IsNullOrWhiteSpace($Path)) {
            @($env:USERPROFILE)
        } else {
            @($Path)
        }
        $found = @()
        foreach ($root in $roots) {
            if (Test-Path $root) {
                $items = Get-ChildItem -Path $root -Filter "*$Query*" -Recurse -ErrorAction SilentlyContinue |
                    Select-Object -First $Limit FullName, PSIsContainer, Length, LastWriteTime
                $found += $items
            }
        }
        $found | Select-Object -First $Limit | ConvertTo-Json -Depth 3
    }

    "idle-info" {
        $idleSecs = [MeuxeWin32]::GetIdleSeconds()
        $fg = [MeuxeWin32]::GetForegroundWindow()
        $fgTitle = ""
        $fgProc = ""
        if ($fg -ne [IntPtr]::Zero) {
            $fgPid = [uint32]0
            [void][MeuxeWin32]::GetWindowThreadProcessId($fg, [ref]$fgPid)
            if ($fgPid -gt 0) {
                $p = Get-Process -Id $fgPid -ErrorAction SilentlyContinue
                if ($p) {
                    $fgProc = $p.ProcessName
                    $fgTitle = $p.MainWindowTitle
                }
            }
        }
        [PSCustomObject]@{
            idleSeconds     = $idleSecs
            activeProcess   = $fgProc
            activeTitle     = $fgTitle
            timestamp       = (Get-Date).ToString("o")
        } | ConvertTo-Json -Depth 2
    }

    "workspace" {
        $preset = if ([string]::IsNullOrWhiteSpace($Target)) { "dev" } else { $Target.Trim().ToLowerInvariant() }
        $launched = @()
        # 2.9b Load custom workspace presets from %LOCALAPPDATA%\Asuna\workspaces.json (auto-create starter if missing)
        $wsDir = Join-Path $env:LOCALAPPDATA "Asuna"
        $wsConfigPath = Join-Path $wsDir "workspaces.json"
        $defaultBrowser = Get-DefaultBrowserName
        if (-not (Test-Path $wsConfigPath)) {
            try {
                if (-not (Test-Path $wsDir)) { New-Item -ItemType Directory -Path $wsDir -Force | Out-Null }
                $starter = [ordered]@{
                    dev    = @{ apps = @(@{ name = "code"; pos = "left" }, @{ name = $defaultBrowser; pos = "right" }); volume = $null }
                    gaming = @{ apps = @(@{ name = "discord"; pos = "left" }, @{ name = "steam"; pos = "right" }); volume = 65 }
                    focus  = @{ apps = @(@{ name = "notepad"; pos = "" }, @{ name = $defaultBrowser; pos = "" }); volume = 25 }
                }
                $starter | ConvertTo-Json -Depth 5 | Set-Content -Path $wsConfigPath -Encoding UTF8
            } catch { }
        }
        $customPresets = $null
        if (Test-Path $wsConfigPath) {
            try { $customPresets = Get-Content $wsConfigPath -Raw | ConvertFrom-Json } catch { }
        }
        if ($customPresets -and $customPresets.PSObject.Properties[$preset]) {
            $cfg = $customPresets.$preset
            foreach ($a in @($cfg.apps)) {
                try {
                    [void](Focus-TargetWindow ([string]$a.name))
                    if (-not [string]::IsNullOrWhiteSpace([string]$a.pos)) {
                        [void](Invoke-WinControlCommand -Command "snap" -Target ([string]$a.name) -Position ([string]$a.pos))
                    }
                    $launched += [string]$a.name
                } catch { $launched += "$([string]$a.name) (skipped)" }
            }
            if ($null -ne $cfg.volume) {
                try { [void][MeuxeWin32]::SetMasterVolumePercent([int]$cfg.volume); $launched += "volume $($cfg.volume)%" } catch { }
            }
            [PSCustomObject]@{ workspace = $preset; source = "config"; items = $launched; status = "ready" } | ConvertTo-Json -Depth 3
            break
        }
        $skipped = @()
        switch -Regex ($preset) {
            'dev|code|coding|work' {
                $apps = @(
                    @{ name = "code"; pos = "left" },
                    @{ name = $defaultBrowser; pos = "right" }
                )
                foreach ($a in $apps) {
                    try {
                        [void](Focus-TargetWindow $a.name)
                        [void](Invoke-WinControlCommand -Command "snap" -Target $a.name -Position $a.pos)
                        $launched += "$($a.name) ($($a.pos))"
                    } catch {
                        $launched += "$($a.name) (skipped)"
                    }
                }
                try {
                    Start-Process "wt.exe" -ErrorAction Stop
                    $launched += "terminal"
                } catch {
                    try { Start-Process "powershell.exe" -ErrorAction SilentlyContinue; $launched += "powershell" } catch { }
                }
            }
            'gaming|game|play' {
                foreach ($a in @(@{ name = "discord"; pos = "left" }, @{ name = "steam"; pos = "right" })) {
                    try {
                        [void](Focus-TargetWindow $a.name)
                        [void](Invoke-WinControlCommand -Command "snap" -Target $a.name -Position $a.pos)
                        $launched += "$($a.name) ($($a.pos))"
                    } catch {
                        $skipped += $a.name
                    }
                }
                try { [void][MeuxeWin32]::SetMasterVolumePercent(65); $launched += "volume 65%" } catch { }
            }
            'focus|study' {
                foreach ($a in @("notepad", $defaultBrowser)) {
                    try { [void](Focus-TargetWindow $a); $launched += $a } catch { }
                }
                try { [void][MeuxeWin32]::SetMasterVolumePercent(25); $launched += "volume 25%" } catch { }
            }
            'chill|media|movie|music' {
                Start-Process "https://www.youtube.com/"
                $launched += "youtube"
                try { [void][MeuxeWin32]::SetMasterVolumePercent(45); $launched += "volume 45%" } catch { }
            }
            default {
                throw "Unknown workspace preset '$preset'. Use dev, gaming, focus, or chill."
            }
        }
        $out = [ordered]@{ workspace = $preset; items = $launched; status = "ready" }
        if ($skipped.Count -gt 0 -or $preset -match 'gaming|game|play') {
            $out.skipped = $skipped
        }
        [PSCustomObject]$out | ConvertTo-Json -Depth 3
    }

    "skydive" {
        if ([string]::IsNullOrWhiteSpace($StepsJson)) {
            throw "StepsJson is required for skydive (JSON array of command objects)."
        }
        $steps = @($StepsJson | ConvertFrom-Json)
        $results = @()
        $idx = 0
        foreach ($step in $steps) {
            $abortReason = [MeuxeWin32]::CheckEmergencyAbort()
            if (-not [string]::IsNullOrEmpty($abortReason)) {
                $results += [PSCustomObject]@{ step = ($idx + 1); command = [string]$step.command; ok = $false; output = ""; error = "Automation aborted mid-loop: $abortReason" }
                break
            }
            $idx++
            $cmdName = [string]$step.command
            $stepOk = $false
            $stepOut = ""
            $stepErr = ""
            for ($try = 1; $try -le 2; $try++) {
                try {
                    $raw = Invoke-WinControlCommand `
                        -Command $cmdName `
                        -Action ([string]$step.action) `
                        -Target ([string]$step.target) `
                        -Position ([string]$step.position) `
                        -Query ([string]$step.query) `
                        -Path ([string]$step.path) `
                        -Source ([string]$step.source) `
                        -Keys ([string]$step.keys) `
                        -Text ([string]$step.text) `
                        -StepsJson ([string]$step.stepsJson) `
                        -X $(if ($null -ne $step.x) { [int]$step.x } else { -1 }) `
                        -Y $(if ($null -ne $step.y) { [int]$step.y } else { -1 }) `
                        -ToX $(if ($null -ne $step.toX) { [int]$step.toX } else { -1 }) `
                        -ToY $(if ($null -ne $step.toY) { [int]$step.toY } else { -1 }) `
                        -Amount $(if ($null -ne $step.amount) { [int]$step.amount } else { 120 }) `
                        -Service $(if (-not [string]::IsNullOrWhiteSpace($step.service)) { [string]$step.service } else { "youtube" }) `
                        -Mode $(if (-not [string]::IsNullOrWhiteSpace($step.mode)) { [string]$step.mode } else { "by-extension" }) `
                        -Limit $(if ($null -ne $step.limit) { [int]$step.limit } else { 50 }) `
                        -PressEnter $(if ($null -ne $step.pressEnter) { [bool]$step.pressEnter } else { $false }) `
                        -DryRun $(if ($null -ne $step.dryRun) { [bool]$step.dryRun } else { $false })
                    $stepOut = ($raw | Out-String).Trim()
                    $hasJsonErr = $false
                    if ($stepOut.StartsWith("{") -and $stepOut.Contains('"error"')) {
                        try {
                            $parsedOut = $stepOut | ConvertFrom-Json
                            if ($null -ne $parsedOut.error -and -not [string]::IsNullOrWhiteSpace([string]$parsedOut.error)) {
                                $hasJsonErr = $true
                                $stepErr = [string]$parsedOut.error
                            }
                        } catch { }
                    }
                    if (-not $hasJsonErr) {
                        # 2.7b Optional expect post-condition check (substring match on output)
                        $expectStr = if ($null -ne $step.expect) { [string]$step.expect } else { "" }
                        if (-not [string]::IsNullOrWhiteSpace($expectStr) -and -not $stepOut.Contains($expectStr)) {
                            $stepErr = "Post-condition expect '$expectStr' not found in output."
                        } else {
                            $stepOk = $true
                            break
                        }
                    }
                } catch {
                    $stepErr = $_.Exception.Message
                    if ($try -lt 2) { Start-Sleep -Milliseconds 250 }
                }
            }
            $results += [PSCustomObject]@{
                step    = $idx
                command = $cmdName
                ok      = $stepOk
                output  = $stepOut
                error   = $stepErr
            }
            # 2.7b stopOnError defaults to true so dependent steps don't cascade failures
            $stopOnErr = if ($null -ne $step.stopOnError) { [bool]$step.stopOnError } else { $true }
            if (-not $stepOk -and $stopOnErr) { break }
        }
        [PSCustomObject]@{
            mode    = "skydive"
            total   = $steps.Count
            passed  = @($results | Where-Object { $_.ok }).Count
            results = $results
        } | ConvertTo-Json -Depth 4
    }

    "organize" {
        if ([string]::IsNullOrWhiteSpace($Source) -or -not (Test-Path $Source)) {
            throw "Valid -Source directory is required."
        }
        $files = Get-ChildItem -Path $Source -File
        $plan = @()
        foreach ($file in $files) {
            $bucket = if ($Mode -eq "by-date") {
                $file.LastWriteTime.ToString("yyyy-MM")
            } else {
                $ext = $file.Extension.TrimStart(".").ToLowerInvariant()
                if ([string]::IsNullOrWhiteSpace($ext)) { "no-extension" } else { $ext }
            }
            $destDir = Join-Path $Source $bucket
            $destPath = Join-Path $destDir $file.Name
            $plan += [PSCustomObject]@{
                from = $file.FullName
                to   = $destPath
            }
            if (-not $DryRun) {
                if (-not (Test-Path $destDir)) {
                    New-Item -ItemType Directory -Path $destDir | Out-Null
                }
                Move-Item -Path $file.FullName -Destination $destPath -Force
            }
        }
        [PSCustomObject]@{
            mode   = $Mode
            dryRun = [bool]$DryRun
            count  = $plan.Count
            moves  = $plan
        } | ConvertTo-Json -Depth 3
    }
}
}

if ($Daemon) {
    $DAEMON_VERSION = "2.0.1"
    $tokenDir = Join-Path $env:LOCALAPPDATA "Asuna"
    $tokenFile = Join-Path $tokenDir "daemon.token"
    $daemonToken = ""
    try {
        if (-not (Test-Path $tokenDir -ErrorAction SilentlyContinue)) {
            New-Item -ItemType Directory -Path $tokenDir -Force | Out-Null
        }
        $rngBytes = New-Object byte[] 32
        $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
        $rng.GetBytes($rngBytes)
        $rng.Dispose()
        $daemonToken = [Convert]::ToBase64String($rngBytes).Replace("+", "-").Replace("/", "_").TrimEnd("=")
        Set-Content -Path $tokenFile -Value $daemonToken -NoNewline -Encoding ASCII
        # 1.5b Explicit user-only ACL on daemon.token
        try {
            $acl = New-Object System.Security.AccessControl.FileSecurity
            $acl.SetAccessRuleProtection($true, $false)
            $rule = New-Object System.Security.AccessControl.FileSystemAccessRule(
                "$env:USERDOMAIN\$env:USERNAME", "FullControl", "Allow"
            )
            $acl.AddAccessRule($rule)
            Set-Acl -Path $tokenFile -AclObject $acl
        } catch { }
    } catch { }

    $queueFile = Join-Path $cacheDir "task_queue.json"
    $script:TaskQueue = New-Object System.Collections.ArrayList
    $script:EventLog = New-Object System.Collections.ArrayList
    if (Test-Path $queueFile -ErrorAction SilentlyContinue) {
        try {
            $savedQueue = Get-Content $queueFile -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
            if ($savedQueue) {
                foreach ($sq in @($savedQueue)) { [void]$script:TaskQueue.Add($sq) }
            }
        } catch { }
    }

    function Save-DaemonQueue {
        try {
            if (-not (Test-Path $cacheDir -ErrorAction SilentlyContinue)) {
                New-Item -ItemType Directory -Path $cacheDir -Force | Out-Null
            }
            while ($script:TaskQueue.Count -gt 50) { $script:TaskQueue.RemoveAt(0) }
            $recent = @($script:TaskQueue | Select-Object -Last 30)
            $recent | ConvertTo-Json -Depth 5 | Set-Content -Path $queueFile -Encoding UTF8
        } catch { }
    }

    function Add-DaemonEvent([string]$Type, [string]$Message) {
        [void]$script:EventLog.Add([PSCustomObject]@{
            timestamp = (Get-Date).ToString("o")
            type      = $Type
            message   = $Message
        })
        while ($script:EventLog.Count -gt 50) { $script:EventLog.RemoveAt(0) }
    }

    # 1.6 Shared parameter-forwarding helper used by /act, /queue, and skydive
    function Invoke-DaemonPayload($j) {
        $stepsStr = if ($j.stepsJson) {
            [string]$j.stepsJson
        } elseif ($j.steps) {
            ($j.steps | ConvertTo-Json -Depth 6 -Compress)
        } else {
            ""
        }
        if (-not [string]::IsNullOrWhiteSpace($stepsStr) -and [string]$j.command -eq "skydive") {
            return Invoke-WinControlCommand -Command "skydive" -StepsJson $stepsStr
        }
        return Invoke-WinControlCommand `
            -Command ([string]$j.command) `
            -Action ([string]$j.action) `
            -Target ([string]$j.target) `
            -Position ([string]$j.position) `
            -Query ([string]$j.query) `
            -Path ([string]$j.path) `
            -Source ([string]$j.source) `
            -Keys ([string]$j.keys) `
            -Text ([string]$j.text) `
            -StepsJson $stepsStr `
            -X $(if ($null -ne $j.x) { [int]$j.x } else { -1 }) `
            -Y $(if ($null -ne $j.y) { [int]$j.y } else { -1 }) `
            -ToX $(if ($null -ne $j.toX) { [int]$j.toX } else { -1 }) `
            -ToY $(if ($null -ne $j.toY) { [int]$j.toY } else { -1 }) `
            -Amount $(if ($null -ne $j.amount) { [int]$j.amount } else { 120 }) `
            -Service $(if (-not [string]::IsNullOrWhiteSpace($j.service)) { [string]$j.service } else { "youtube" }) `
            -Mode $(if (-not [string]::IsNullOrWhiteSpace($j.mode)) { [string]$j.mode } else { "by-extension" }) `
            -Limit $(if ($null -ne $j.limit) { [int]$j.limit } else { 50 }) `
            -PressEnter $(if ($null -ne $j.pressEnter) { [bool]$j.pressEnter } else { $false }) `
            -DryRun $(if ($null -ne $j.dryRun) { [bool]$j.dryRun } else { $false })
    }

    $listener = New-Object System.Net.HttpListener
    $listener.Prefixes.Add("http://127.0.0.1:47891/")
    try {
        $listener.Start()
    } catch {
        # Another daemon instance is already listening
        exit 0
    }
    Add-DaemonEvent "daemon" "started v$DAEMON_VERSION"

    while ($listener.IsListening) {
        try {
            $ctx = $listener.GetContext()
            $req = $ctx.Request
            $resp = $ctx.Response
            $pathLower = $req.Url.AbsolutePath.ToLowerInvariant()
            $method = $req.HttpMethod.ToUpperInvariant()
            $statusCode = 200
            $outText = ""

            # 1.5 Host & Origin security guard (prevents browser CSRF / DNS rebinding)
            $hostHeader = [string]$req.Headers["Host"]
            $originHeader = [string]$req.Headers["Origin"]
            $hostOk = [string]::IsNullOrWhiteSpace($hostHeader) -or $hostHeader -eq "127.0.0.1:47891" -or $hostHeader -eq "localhost:47891"
            if (-not $hostOk -or -not [string]::IsNullOrWhiteSpace($originHeader)) {
                $statusCode = 403
                $outText = '{"error":"Forbidden origin or host"}'
            } else {
                try {
                    $reader = New-Object System.IO.StreamReader($req.InputStream, [System.Text.Encoding]::UTF8)
                    $body = $reader.ReadToEnd()
                    $reader.Dispose()

                    if ($pathLower -eq "/version" -and $method -eq "GET") {
                        $outText = ([PSCustomObject]@{ version = $DAEMON_VERSION; daemon = "asuna-win-control" } | ConvertTo-Json -Depth 2)
                    } elseif ($pathLower -eq "/status" -or ($method -eq "GET" -and $pathLower -eq "/")) {
                        $pendingCount = @($script:TaskQueue | Where-Object { $_.status -eq "running" -or $_.status -eq "pending" }).Count
                        $completedCount = @($script:TaskQueue | Where-Object { $_.status -eq "completed" }).Count
                        $outText = ([PSCustomObject]@{
                            status         = "ok"
                            daemon         = "asuna-win-control"
                            version        = $DAEMON_VERSION
                            queueLength    = $pendingCount
                            pendingCount   = $pendingCount
                            completedCount = $completedCount
                            historyCount   = $script:TaskQueue.Count
                            idleSeconds    = [MeuxeWin32]::GetIdleSeconds()
                            events         = $script:EventLog.Count
                        } | ConvertTo-Json -Depth 3)
                    } elseif ($pathLower -eq "/events" -and $method -eq "GET") {
                        $outText = (@($script:EventLog) | ConvertTo-Json -Depth 3)
                    } elseif ($pathLower -eq "/queue" -and $method -eq "GET") {
                        $outText = (@($script:TaskQueue | Select-Object -Last 20) | ConvertTo-Json -Depth 5)
                    } elseif ($method -eq "POST") {
                        # Require bearer token on mutating endpoints when a token file is active
                        $providedToken = [string]$req.Headers["X-Asuna-Token"]
                        if (-not [string]::IsNullOrWhiteSpace($daemonToken) -and $providedToken -ne $daemonToken) {
                            $statusCode = 401
                            $outText = '{"error":"Unauthorized: missing or invalid X-Asuna-Token"}'
                        } elseif ($pathLower -eq "/shutdown") {
                            $outText = '{"status":"shutting_down"}'
                            Add-DaemonEvent "daemon" "shutdown requested"
                            $bytes = [System.Text.Encoding]::UTF8.GetBytes($outText)
                            $resp.StatusCode = 200
                            $resp.ContentType = "application/json; charset=utf-8"
                            $resp.ContentLength64 = $bytes.Length
                            $resp.OutputStream.Write($bytes, 0, $bytes.Length)
                            $resp.OutputStream.Close()
                            $listener.Stop()
                            break
                        } elseif ($pathLower -eq "/events") {
                            $ev = $body | ConvertFrom-Json
                            Add-DaemonEvent ([string]$ev.type) ([string]$ev.message)
                            $outText = '{"status":"recorded"}'
                        } elseif ($pathLower -eq "/queue") {
                            $j = $body | ConvertFrom-Json
                            $taskId = [Guid]::NewGuid().ToString("N").Substring(0, 8)
                            $entry = [PSCustomObject]@{
                                id        = $taskId
                                status    = "running"
                                createdAt = (Get-Date).ToString("o")
                                payload   = $j
                                result    = ""
                                error     = ""
                            }
                            [void]$script:TaskQueue.Add($entry)
                            Save-DaemonQueue
                            try {
                                $res = Invoke-DaemonPayload $j
                                $entry.status = "completed"
                                $entry.result = ($res | Out-String).Trim()
                                Add-DaemonEvent "task_completed" "task $taskId ($([string]$j.command)) finished"
                            } catch {
                                $entry.status = "failed"
                                $entry.error = $_.Exception.Message
                                Add-DaemonEvent "task_failed" "task $taskId failed: $($_.Exception.Message)"
                            }
                            Save-DaemonQueue
                            $outText = ($entry | ConvertTo-Json -Depth 5)
                        } elseif ([string]::IsNullOrWhiteSpace($body)) {
                            $outText = '{"status":"ok","daemon":"asuna-win-control"}'
                        } else {
                            $j = $body | ConvertFrom-Json
                            $res = Invoke-DaemonPayload $j
                            Add-DaemonEvent "act" "command=$([string]$j.command) action=$([string]$j.action)"
                            $outText = ($res | Out-String).Trim()
                            # 4.7 Append-only action audit log
                            try {
                                $auditDir = Join-Path $env:LOCALAPPDATA "Asuna"
                                if (-not (Test-Path $auditDir)) { New-Item -ItemType Directory -Path $auditDir -Force | Out-Null }
                                $auditPath = Join-Path $auditDir "action_audit.log"
                                $auditEntry = ([PSCustomObject]@{
                                    ts      = (Get-Date).ToString("o")
                                    command = [string]$j.command
                                    action  = [string]$j.action
                                    target  = [string]$j.target
                                    ok      = (-not $outText.Contains('"error"'))
                                } | ConvertTo-Json -Compress)
                                Add-Content -Path $auditPath -Value $auditEntry -Encoding UTF8 -ErrorAction SilentlyContinue
                            } catch { }
                        }
                    } else {
                        $statusCode = 404
                        $outText = '{"error":"Not found"}'
                    }
                } catch {
                    $statusCode = 500
                    Add-DaemonEvent "error" $_.Exception.Message
                    $outText = ([PSCustomObject]@{ error = $_.Exception.Message } | ConvertTo-Json -Depth 2)
                }
            }
            $bytes = [System.Text.Encoding]::UTF8.GetBytes($outText)
            $resp.StatusCode = $statusCode
            $resp.ContentType = "application/json; charset=utf-8"
            $resp.ContentLength64 = $bytes.Length
            $resp.OutputStream.Write($bytes, 0, $bytes.Length)
            $resp.OutputStream.Close()
        } catch {
            try { Add-DaemonEvent "listener_error" $_.Exception.Message } catch { }
        }
    }
} else {
    if ([string]::IsNullOrWhiteSpace($Command)) {
        throw "Command is required unless -Daemon is specified."
    }
    Invoke-WinControlCommand `
        -Command $Command -Action $Action -Target $Target -Position $Position `
        -Query $Query -Path $Path -Source $Source -Keys $Keys -Text $Text -StepsJson $StepsJson `
        -X $X -Y $Y -ToX $ToX -ToY $ToY -Amount $Amount -Service $Service -Mode $Mode `
        -Limit $Limit -PressEnter ([bool]$PressEnter) -DryRun ([bool]$DryRun)
}
