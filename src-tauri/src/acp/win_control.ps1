param(
    [Parameter(Position = 0, Mandatory = $true)]
    [ValidateSet(
        "list-windows", "window", "snap", "open", "search", "organize",
        "media", "hotkey", "type", "search-in-app", "play-music",
        "mouse", "ui-find", "ui-click", "list-apps", "uninstall", "automate",
        "power", "install", "file", "system"
    )]
    [string]$Command,

    [string]$Action = "",
    [string]$Target = "",
    [string]$Position = "",
    [string]$Query = "",
    [string]$Path = "",
    [string]$Source = "",
    [string]$Keys = "",
    [string]$Text = "",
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

    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int X, int Y);

    [DllImport("user32.dll")]
    public static extern bool GetCursorPos(out POINT lpPoint);

    [DllImport("user32.dll")]
    public static extern void mouse_event(uint dwFlags, int dx, int dy, int dwData, UIntPtr dwExtraInfo);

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
    public struct POINT {
        public int X;
        public int Y;
    }
}
"@

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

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

function Move-CursorSmooth([int]$TargetX, [int]$TargetY) {
    $pt = New-Object MeuxeWin32+POINT
    [void][MeuxeWin32]::GetCursorPos([ref]$pt)
    $steps = 12
    for ($i = 1; $i -le $steps; $i++) {
        $nx = [int]($pt.X + (($TargetX - $pt.X) * $i / $steps))
        $ny = [int]($pt.Y + (($TargetY - $pt.Y) * $i / $steps))
        [void][MeuxeWin32]::SetCursorPos($nx, $ny)
        Start-Sleep -Milliseconds 10
    }
}

function Invoke-MouseAction([string]$Act, [int]$PosX, [int]$PosY, [int]$EndX, [int]$EndY, [int]$ScrollAmt) {
    if ($Act -eq "position") {
        $pt = New-Object MeuxeWin32+POINT
        [void][MeuxeWin32]::GetCursorPos([ref]$pt)
        $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        return [PSCustomObject]@{ x = $pt.X; y = $pt.Y; screenWidth = $screen.Width; screenHeight = $screen.Height }
    }

    if ($PosX -ge 0 -and $PosY -ge 0) {
        Move-CursorSmooth $PosX $PosY
    }

    switch ($Act.ToLowerInvariant()) {
        "move"         { }
        "hover"        { }
        "click"        {
            [MeuxeWin32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            [MeuxeWin32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        }
        "double-click" {
            [MeuxeWin32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            [MeuxeWin32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 60
            [MeuxeWin32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            [MeuxeWin32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        }
        "right-click"  {
            [MeuxeWin32]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
            [MeuxeWin32]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
        }
        "scroll"       {
            [MeuxeWin32]::mouse_event(0x0800, 0, 0, $ScrollAmt, [UIntPtr]::Zero)
        }
        "drag"         {
            if ($EndX -lt 0 -or $EndY -lt 0) { throw "ToX and ToY are required for drag." }
            [MeuxeWin32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 40
            Move-CursorSmooth $EndX $EndY
            [MeuxeWin32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        }
        default        { throw "Unknown mouse action '$Act'." }
    }

    $after = New-Object MeuxeWin32+POINT
    [void][MeuxeWin32]::GetCursorPos([ref]$after)
    return [PSCustomObject]@{ action = $Act.ToLowerInvariant(); x = $after.X; y = $after.Y; status = "ok" }
}

function Find-UIElements([string]$WindowTarget, [string]$SearchQuery, [int]$MaxItems) {
    $root = if ([string]::IsNullOrWhiteSpace($WindowTarget)) {
        [System.Windows.Automation.AutomationElement]::RootElement
    } else {
        $proc = (Find-MatchingProcesses $WindowTarget)[0]
        [System.Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
    }
    $condition = [System.Windows.Automation.Condition]::TrueCondition
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)
    $results = @()
    foreach ($el in $all) {
        try {
            $name = $el.Current.Name
            $ctrlType = $el.Current.ControlType.ProgrammaticName -replace '^ControlType\.', ''
            $rect = $el.Current.BoundingRectangle
            if ($rect.IsEmpty -or $rect.Width -le 0 -or $rect.Height -le 0) { continue }
            if (-not [string]::IsNullOrWhiteSpace($SearchQuery)) {
                if ([string]::IsNullOrWhiteSpace($name) -or ($name -notlike "*$SearchQuery*")) { continue }
            } elseif ([string]::IsNullOrWhiteSpace($name)) {
                continue
            }
            $results += [PSCustomObject]@{
                name        = $name
                controlType = $ctrlType
                x           = [int]($rect.Left + ($rect.Width / 2))
                y           = [int]($rect.Top + ($rect.Height / 2))
                width       = [int]$rect.Width
                height      = [int]$rect.Height
            }
            if ($results.Count -ge $MaxItems) { break }
        } catch {
            continue
        }
    }
    return $results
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

    "mouse" {
        if ([string]::IsNullOrWhiteSpace($Action)) {
            throw "Action is required (position, move, hover, click, double-click, right-click, scroll, drag)."
        }
        (Invoke-MouseAction $Action $X $Y $ToX $ToY $Amount) | ConvertTo-Json -Depth 3
    }

    "ui-find" {
        $items = Find-UIElements $Target $Query $Limit
        $items | ConvertTo-Json -Depth 3
    }

    "ui-click" {
        if ([string]::IsNullOrWhiteSpace($Query)) {
            throw "Query is required for ui-click."
        }
        if (-not [string]::IsNullOrWhiteSpace($Target)) {
            [void](Focus-TargetWindow $Target)
        }
        $items = @(Find-UIElements $Target $Query 1)
        if ($items.Count -eq 0) {
            throw "No UI element matched '$Query'."
        }
        $el = $items[0]
        $res = Invoke-MouseAction "click" $el.x $el.y -1 -1 0
        [PSCustomObject]@{
            clicked = $el.name
            type    = $el.controlType
            x       = $el.x
            y       = $el.y
            status  = $res.status
        } | ConvertTo-Json -Depth 3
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
                Start-Process "cmd.exe" -ArgumentList "/C $cmdStr"
                [PSCustomObject]@{ app = $app.name; method = "registry"; command = $cmdStr; status = "started" } | ConvertTo-Json -Depth 2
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
        $steps = $StepsJson | ConvertFrom-Json
        $log = @()
        foreach ($step in $steps) {
            $op = [string]$step.op
            switch ($op.ToLowerInvariant()) {
                "wait"       { $ms = if ($null -ne $step.ms) { [int]$step.ms } else { 300 }; Start-Sleep -Milliseconds $ms }
                "open"       { Start-Process -FilePath ([string]$step.target) }
                "focus"      { [void](Focus-TargetWindow ([string]$step.target)) }
                "hover"      { [void](Invoke-MouseAction "hover" ([int]$step.x) ([int]$step.y) -1 -1 0) }
                "move"       { [void](Invoke-MouseAction "move" ([int]$step.x) ([int]$step.y) -1 -1 0) }
                "click"      {
                    $cx = if ($null -ne $step.x) { [int]$step.x } else { -1 }
                    $cy = if ($null -ne $step.y) { [int]$step.y } else { -1 }
                    [void](Invoke-MouseAction "click" $cx $cy -1 -1 0)
                }
                "double-click" { [void](Invoke-MouseAction "double-click" ([int]$step.x) ([int]$step.y) -1 -1 0) }
                "right-click"  { [void](Invoke-MouseAction "right-click" ([int]$step.x) ([int]$step.y) -1 -1 0) }
                "scroll"     {
                    $sx = if ($null -ne $step.x) { [int]$step.x } else { -1 }
                    $sy = if ($null -ne $step.y) { [int]$step.y } else { -1 }
                    $amt = if ($null -ne $step.amount) { [int]$step.amount } else { -120 }
                    [void](Invoke-MouseAction "scroll" $sx $sy -1 -1 $amt)
                }
                "ui-click"   {
                    $items = @(Find-UIElements ([string]$step.target) ([string]$step.query) 1)
                    if ($items.Count -eq 0) { throw "automate ui-click: '$($step.query)' not found" }
                    [void](Invoke-MouseAction "click" $items[0].x $items[0].y -1 -1 0)
                }
                "type"       {
                    $escaped = [System.Text.RegularExpressions.Regex]::Replace(([string]$step.text), '([+^%~(){}\[\]])', '{$1}')
                    [System.Windows.Forms.SendKeys]::SendWait($escaped)
                    if ($step.enter) { [System.Windows.Forms.SendKeys]::SendWait("{ENTER}") }
                }
                "hotkey"     { [System.Windows.Forms.SendKeys]::SendWait(([string]$step.keys)) }
                default      { throw "Unknown automate step op '$op'." }
            }
            $log += $op
        }
        [PSCustomObject]@{ executed = $log; status = "completed" } | ConvertTo-Json -Depth 3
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
                Remove-Item -Path $delTarget -Recurse -Force
                [PSCustomObject]@{ action = "delete"; path = $delTarget; status = "deleted" } | ConvertTo-Json -Depth 2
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
                $monitor = Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods -ErrorAction Stop
                $monitor.WmiSetBrightness(1, $level)
                [PSCustomObject]@{ setting = "brightness"; level = $level; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "volume" {
                # Step volume down 50 ticks then up to target percentage (2% per tick)
                $level = [Math]::Max(0, [Math]::Min(100, $Amount))
                for ($i = 0; $i -lt 50; $i++) { Send-VirtualKey 0xAE }
                $steps = [int][Math]::Round($level / 2)
                for ($i = 0; $i -lt $steps; $i++) { Send-VirtualKey 0xAF }
                [PSCustomObject]@{ setting = "volume"; level = $level; status = "ok" } | ConvertTo-Json -Depth 2
            }
            "theme" {
                $val = if ($Target -eq "light") { 1 } else { 0 }
                $reg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
                Set-ItemProperty -Path $reg -Name AppsUseLightTheme -Value $val
                Set-ItemProperty -Path $reg -Name SystemUsesLightTheme -Value $val
                [PSCustomObject]@{ setting = "theme"; mode = $(if ($val -eq 1) { "light" } else { "dark" }); status = "ok" } | ConvertTo-Json -Depth 2
            }
            "wifi" {
                $state = if ($Target -eq "off") { "disabled" } else { "enabled" }
                netsh interface set interface name="Wi-Fi" admin=$state | Out-Null
                [PSCustomObject]@{ setting = "wifi"; state = $state; status = "ok" } | ConvertTo-Json -Depth 2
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
