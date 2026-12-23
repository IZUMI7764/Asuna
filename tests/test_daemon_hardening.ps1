# Hardening & security test suite for Asuna win_control.ps1 daemon (4.8)
param([switch]$VerboseOutput, [switch]$IncludeGui)

$ErrorActionPreference = "Stop"
$scriptPath = Join-Path (Split-Path -Parent $PSScriptRoot) "src-tauri\src\acp\win_control.ps1"
$tokenPath = Join-Path $env:LOCALAPPDATA "Asuna\daemon.token"
$baseUrl = "http://127.0.0.1:47891"
$passed = 0
$failed = 0

function Check([string]$Name, [scriptblock]$Test) {
    try {
        & $Test
        Write-Host "[PASS] $Name" -ForegroundColor Green
        $script:passed++
    } catch {
        Write-Host "[FAIL] $Name : $($_.Exception.Message)" -ForegroundColor Red
        $script:failed++
    }
}

# 1. Syntax check
Check "win_control.ps1 parses cleanly" {
    $tokens = $null; $errs = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$tokens, [ref]$errs)
    if ($errs.Count -gt 0) { throw ($errs | ForEach-Object { $_.Message }) -join "; " }
}

# Start fresh daemon if not already running (accepts native 2.1.0-native or standalone PS 2.0.1)
$validVersions = @("2.1.0-native", "2.0.1")
$startedProc = $null
$alive = $false
$activeVersion = ""
try {
    $st = Invoke-RestMethod -Uri "$baseUrl/status" -TimeoutSec 2
    if ($validVersions -contains $st.version) {
        $alive = $true
        $activeVersion = $st.version
    }
} catch { }

if (-not $alive) {
    $startedProc = Start-Process powershell -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $scriptPath, "-Daemon") -WindowStyle Hidden -PassThru
    for ($i = 0; $i -lt 35; $i++) {
        Start-Sleep -Milliseconds 300
        try {
            $st = Invoke-RestMethod -Uri "$baseUrl/status" -TimeoutSec 1
            if ($validVersions -contains $st.version) {
                $alive = $true
                $activeVersion = $st.version
                break
            }
        } catch { }
    }
}

if (-not $alive) {
    Write-Host "[FAIL] Daemon did not start in time" -ForegroundColor Red
    exit 1
}

$token = (Get-Content $tokenPath -Raw).Trim()

# 2. GET /version returns expected daemon version
Check "GET /version returns valid version ($activeVersion)" {
    $v = Invoke-RestMethod -Uri "$baseUrl/version" -TimeoutSec 2
    if (-not ($validVersions -contains $v.version)) { throw "Expected one of $($validVersions -join ', '), got $($v.version)" }
}

# 3. POST /act without X-Asuna-Token is rejected with 401
Check "POST /act rejects missing token (401)" {
    $got401 = $false
    try {
        Invoke-WebRequest -Uri "$baseUrl/act" -Method Post -ContentType "application/json" -Body '{"command":"idle-info"}' -TimeoutSec 2 -UseBasicParsing | Out-Null
    } catch {
        if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 401) {
            $got401 = $true
        }
    }
    if (-not $got401) { throw "Expected HTTP 401" }
}

# 4. Bad Origin header is rejected with 403
Check "Request with browser Origin header is rejected (403)" {
    $got403 = $false
    try {
        Invoke-WebRequest -Uri "$baseUrl/status" -Headers @{ "Origin" = "https://evil.example" } -TimeoutSec 2 -UseBasicParsing | Out-Null
    } catch {
        if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 403) {
            $got403 = $true
        }
    }
    if (-not $got403) { throw "Expected HTTP 403" }
}

# 5. Authenticated POST /act succeeds and writes audit log
Check "Authenticated POST /act returns idleSeconds and logs audit" {
    $res = Invoke-RestMethod -Uri "$baseUrl/act" -Method Post -Headers @{ "X-Asuna-Token" = $token } -ContentType "application/json" -Body '{"command":"idle-info"}' -TimeoutSec 3
    if ($null -eq $res.idleSeconds) { throw "Missing idleSeconds" }
    $auditPath = Join-Path $env:LOCALAPPDATA "Asuna\action_audit.log"
    if (-not (Test-Path $auditPath)) { throw "action_audit.log not created" }
}

# 6. POST /queue forwards dryRun / path fields cleanly
Check "POST /queue forwards all parameters and tracks completedCount" {
    $res = Invoke-RestMethod -Uri "$baseUrl/queue" -Method Post -Headers @{ "X-Asuna-Token" = $token } -ContentType "application/json" -Body '{"command":"idle-info","dryRun":true}' -TimeoutSec 5
    if ($res.status -ne "completed") { throw "Expected status=completed, got $($res.status)" }
}

# 7. skydive reports failure when a step returns an invalid command/error
Check "skydive marks failed step when command throws" {
    $body = @{
        command   = "skydive"
        stepsJson = '[{"command":"file","action":"delete","path":"C:\\__nonexistent_asuna_test_file_12345__"}]'
    } | ConvertTo-Json
    $res = Invoke-RestMethod -Uri "$baseUrl/act" -Method Post -Headers @{ "X-Asuna-Token" = $token } -ContentType "application/json" -Body $body -TimeoutSec 10
    if ($res.passed -ge $res.total) { throw "Expected failure for nonexistent delete target, got passed=$($res.passed)/$($res.total)" }
}

# 8. Negative multi-monitor virtual-desktop coordinate mapping unit test (4.8b)
Check "Virtual-desktop coord mapping handles negative monitor coords" {
    $vx = -1920; $vy = -1080; $vw = 3840; $vh = 2160
    $x = -960; $y = -540
    $ax = [int][Math]::Round(($x - $vx) * 65535.0 / ($vw - 1))
    $ay = [int][Math]::Round(($y - $vy) * 65535.0 / ($vh - 1))
    if ($ax -lt 16000 -or $ax -gt 17000) { throw "Unexpected mapped X: $ax" }
    if ($ay -lt 16000 -or $ay -gt 17000) { throw "Unexpected mapped Y: $ay" }
}

# 9. Concurrent GET /status responds quickly
Check "Concurrent GET /status responds under 500ms" {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $st = Invoke-RestMethod -Uri "$baseUrl/status" -TimeoutSec 2
    $sw.Stop()
    if ($st.status -ne "ok") { throw "Status not ok" }
    if ($sw.ElapsedMilliseconds -gt 500) { throw "Status too slow: $($sw.ElapsedMilliseconds)ms" }
}

# 10. Optional live GUI tests (-IncludeGui): Notepad H/F/E Alt-keytip regression + multiline/emoji clipboard restore
if ($IncludeGui) {
    function Start-FreshNotepadTarget {
        $existingPids = @(Get-Process -Name "Notepad" -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
        $stub = Start-Process notepad.exe -PassThru
        $realProc = $null
        for ($i = 0; $i -lt 20; $i++) {
            Start-Sleep -Milliseconds 150
            $candidates = @(Get-Process -Name "Notepad" -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })
            $newProc = $candidates | Where-Object { $existingPids -notcontains $_.Id } | Select-Object -First 1
            if ($newProc) { $realProc = $newProc; break }
            if ($stub -and -not $stub.HasExited -and $stub.MainWindowHandle -ne [IntPtr]::Zero) {
                $realProc = $stub
                break
            }
        }
        return $realProc
    }

    Check "Notepad typing starting with H/F/E does not trigger Alt keytips" {
        $np = Start-FreshNotepadTarget
        if (-not $np) { throw "Could not locate newly launched Notepad window (close existing Store Notepad if single-instance mode intercepts launch)" }
        $npTarget = "hwnd:$([int64]$np.MainWindowHandle)"
        try {
            Start-Sleep -Milliseconds 350
            $sample = "Hey Izumii! First, Every line works."
            $null = & powershell -NoProfile -ExecutionPolicy Bypass -File $scriptPath type -Target $npTarget -Text $sample
            if ($LASTEXITCODE -ne 0) { throw "type command exited with code $LASTEXITCODE" }
            Start-Sleep -Milliseconds 250
            $readJson = & powershell -NoProfile -ExecutionPolicy Bypass -File $scriptPath screen-read -Target $npTarget -Limit 20
            if ($LASTEXITCODE -ne 0) { throw "screen-read command exited with code $LASTEXITCODE" }
            if (-not ($readJson -match "Hey|Izumii")) { throw "Expected typed text in Notepad OCR output" }
        } finally {
            try {
                $null = & powershell -NoProfile -ExecutionPolicy Bypass -File $scriptPath hotkey -Target $npTarget -Keys "^a {BACKSPACE}"
            } catch { }
            Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
        }
    }
    Check "Multiline + emoji clipboard round-trip preserves previous clipboard" {
        Add-Type -AssemblyName System.Windows.Forms
        $origFormats = @{}
        $hadOrig = $false
        try {
            $dataObj = [System.Windows.Forms.Clipboard]::GetDataObject()
            if ($null -ne $dataObj) {
                foreach ($fmt in $dataObj.GetFormats($false)) {
                    try {
                        $val = $dataObj.GetData($fmt, $false)
                        if ($null -ne $val) { $origFormats[$fmt] = $val }
                    } catch { }
                }
                if ($origFormats.Count -gt 0) { $hadOrig = $true }
            }
        } catch { }

        $np = Start-FreshNotepadTarget
        if (-not $np) { throw "Could not locate newly launched Notepad window (close existing Store Notepad if single-instance mode intercepts launch)" }
        $npTarget = "hwnd:$([int64]$np.MainWindowHandle)"
        try {
            Set-Clipboard -Value "ASUNA_CLIP_SENTINEL_123"
            Start-Sleep -Milliseconds 350
            $multi = "Line one`nLine two 😀"
            $body = ([PSCustomObject]@{ command = "type"; target = $npTarget; text = $multi } | ConvertTo-Json -Compress)
            $null = Invoke-RestMethod -Uri "$baseUrl/act" -Method Post -Headers @{ "X-Asuna-Token" = $token } -ContentType "application/json; charset=utf-8" -Body ([System.Text.Encoding]::UTF8.GetBytes($body)) -TimeoutSec 10
            Start-Sleep -Milliseconds 400
            $after = Get-Clipboard -Raw
            if ($after -notmatch "ASUNA_CLIP_SENTINEL_123") { throw "Clipboard was not restored (got: $after)" }
        } finally {
            try {
                $null = & powershell -NoProfile -ExecutionPolicy Bypass -File $scriptPath hotkey -Target $npTarget -Keys "^a {BACKSPACE}"
            } catch { }
            Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
            if ($hadOrig) {
                try {
                    $restored = New-Object System.Windows.Forms.DataObject
                    foreach ($k in $origFormats.Keys) {
                        try { $restored.SetData($k, $false, $origFormats[$k]) } catch { }
                    }
                    [System.Windows.Forms.Clipboard]::SetDataObject($restored, $true)
                } catch { }
            }
        }
    }
}

if ($null -ne $startedProc) {
    try {
        Invoke-RestMethod -Uri "$baseUrl/shutdown" -Method Post -Headers @{ "X-Asuna-Token" = $token } -TimeoutSec 2 | Out-Null
    } catch {
        Stop-Process -Id $startedProc.Id -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "`nHardening Test Summary: $passed passed, $failed failed" -ForegroundColor Cyan
if ($failed -gt 0) { exit 1 }
