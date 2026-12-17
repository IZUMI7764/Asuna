param(
    [Parameter(Position = 0, Mandatory = $true)]
    [ValidateSet("list-windows", "window", "snap", "open", "search", "organize", "media", "hotkey", "type", "search-in-app", "play-music")]
    [string]$Command,

    [string]$Action = "",
    [string]$Target = "",
    [string]$Position = "",
    [string]$Query = "",
    [string]$Path = "",
    [string]$Source = "",
    [string]$Keys = "",
    [string]$Text = "",
    [ValidateSet("youtube", "youtube-music", "spotify")]
    [string]$Service = "youtube",
    [ValidateSet("by-extension", "by-date")]
    [string]$Mode = "by-extension",
    [int]$Limit = 50,
    [switch]$PressEnter,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;

public static class MeuxeWin32 {
    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }
}
"@

Add-Type -AssemblyName System.Windows.Forms

function Get-WindowProcesses {
    Get-Process | Where-Object {
        $_.MainWindowHandle -ne [IntPtr]::Zero -and -not [string]::IsNullOrWhiteSpace($_.MainWindowTitle)
    }
}

function Find-MatchingProcesses([string]$Pattern) {
    if ([string]::IsNullOrWhiteSpace($Pattern)) {
        throw "Target is required."
    }
    $needle = $Pattern.Trim()
    $matches = @(Get-WindowProcesses | Where-Object {
        $_.ProcessName -like "*$needle*" -or $_.MainWindowTitle -like "*$needle*"
    })
    if ($matches.Count -eq 0) {
        throw "No open window matched '$needle'."
    }
    return $matches
}

function Focus-TargetWindow([string]$Pattern) {
    $proc = (Find-MatchingProcesses $Pattern)[0]
    $hwnd = $proc.MainWindowHandle
    if ([MeuxeWin32]::IsIconic($hwnd)) {
        [void][MeuxeWin32]::ShowWindow($hwnd, 9)
    }
    [void][MeuxeWin32]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 180
    return $proc
}

function Send-VirtualKey([byte]$Vk) {
    [MeuxeWin32]::keybd_event($Vk, 0, 0, [UIntPtr]::Zero)
    [MeuxeWin32]::keybd_event($Vk, 0, 2, [UIntPtr]::Zero)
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
            switch ($Action.ToLowerInvariant()) {
                "minimize" { [void][MeuxeWin32]::ShowWindow($hwnd, 6) }
                "maximize" { [void][MeuxeWin32]::ShowWindow($hwnd, 3) }
                "restore"  { [void][MeuxeWin32]::ShowWindow($hwnd, 9) }
                "focus"    {
                    if ([MeuxeWin32]::IsIconic($hwnd)) {
                        [void][MeuxeWin32]::ShowWindow($hwnd, 9)
                    }
                    [void][MeuxeWin32]::SetForegroundWindow($hwnd)
                }
                "close"    { [void]$proc.CloseMainWindow() }
                default    { throw "Unknown action '$Action'. Use minimize, maximize, restore, focus, or close." }
            }
            $results += [PSCustomObject]@{
                pid     = $proc.Id
                process = $proc.ProcessName
                title   = $proc.MainWindowTitle
                action  = $Action.ToLowerInvariant()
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
        [PSCustomObject]@{
            pid      = $proc.Id
            process  = $proc.ProcessName
            title    = $proc.MainWindowTitle
            position = $Position.ToLowerInvariant()
            bounds   = @{ x = $x; y = $y; width = $w; height = $h }
        } | ConvertTo-Json -Depth 3
    }

    "open" {
        if ([string]::IsNullOrWhiteSpace($Target)) {
            throw "Target is required."
        }
        $trimmed = $Target.Trim()
        if ((Test-Path $trimmed) -or ($trimmed -match '^https?://') -or ($trimmed -match '^[a-zA-Z]+:')) {
            Start-Process -FilePath $trimmed
            [PSCustomObject]@{ opened = $trimmed; method = "direct"; status = "launched" } | ConvertTo-Json -Depth 2
            break
        }
        if (Get-Command $trimmed -ErrorAction SilentlyContinue) {
            Start-Process -FilePath $trimmed
            [PSCustomObject]@{ opened = $trimmed; method = "path"; status = "launched" } | ConvertTo-Json -Depth 2
            break
        }
        $shortcut = Resolve-StartMenuApp $trimmed
        if ($shortcut) {
            Start-Process -FilePath $shortcut
            [PSCustomObject]@{ opened = $shortcut; method = "start-menu"; status = "launched" } | ConvertTo-Json -Depth 2
            break
        }
        $storeApp = Get-StartApps | Where-Object { $_.Name -like "*$trimmed*" } | Select-Object -First 1
        if ($storeApp) {
            Start-Process "shell:AppsFolder\$($storeApp.AppID)"
            [PSCustomObject]@{ opened = $storeApp.Name; method = "uwp"; status = "launched" } | ConvertTo-Json -Depth 2
            break
        }
        Start-Process -FilePath $trimmed
        [PSCustomObject]@{ opened = $trimmed; method = "fallback"; status = "launched" } | ConvertTo-Json -Depth 2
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
        [System.Windows.Forms.SendKeys]::SendWait($Keys)
        [PSCustomObject]@{ target = $Target; keys = $Keys; status = "sent" } | ConvertTo-Json -Depth 2
    }

    "type" {
        if ([string]::IsNullOrWhiteSpace($Text)) {
            throw "Text is required."
        }
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            [void](Focus-TargetWindow $Target)
        }
        $escaped = [System.Text.RegularExpressions.Regex]::Replace($Text, '([+^%~(){}\[\]])', '{$1}')
        [System.Windows.Forms.SendKeys]::SendWait($escaped)
        if ($PressEnter) {
            [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
        }
        [PSCustomObject]@{ target = $Target; typed = $Text; enter = [bool]$PressEnter } | ConvertTo-Json -Depth 2
    }

    "search-in-app" {
        if ([string]::IsNullOrWhiteSpace($Target) -or [string]::IsNullOrWhiteSpace($Query)) {
            throw "Both -Target and -Query are required."
        }
        $proc = Focus-TargetWindow $Target
        [System.Windows.Forms.SendKeys]::SendWait("^f")
        Start-Sleep -Milliseconds 150
        $escaped = [System.Text.RegularExpressions.Regex]::Replace($Query, '([+^%~(){}\[\]])', '{$1}')
        [System.Windows.Forms.SendKeys]::SendWait($escaped)
        [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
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
