param(
    [switch]$SkipGui
)

$ErrorActionPreference = "Stop"
$scriptPath = Join-Path $PSScriptRoot "..\src-tauri\src\acp\win_control.ps1"
if (-not (Test-Path $scriptPath)) {
    throw "win_control.ps1 not found at $scriptPath"
}

$passed = 0
$failed = 0
$skipped = 0

function Run-Test([string]$Name, [scriptblock]$Body) {
    try {
        & $Body
        Write-Host "[PASS] $Name" -ForegroundColor Green
        $script:passed++
    } catch {
        Write-Host "[FAIL] $Name : $($_.Exception.Message)" -ForegroundColor Red
        $script:failed++
    }
}

function Invoke-WinControl([string[]]$ArgsList) {
    $raw = & powershell -NoProfile -ExecutionPolicy Bypass -File $scriptPath @ArgsList 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Exit $LASTEXITCODE : $($raw -join ' ')"
    }
    return ($raw -join "`n").Trim()
}

# 1. PowerShell syntax check
Run-Test "win_control.ps1 parses without syntax errors" {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$tokens, [ref]$errors)
    if ($errors.Count -gt 0) {
        throw ($errors | ForEach-Object { $_.Message }) -join "; "
    }
}

# 2. CoreAudio volume read
Run-Test "CoreAudio get volume returns 0..100" {
    $out = Invoke-WinControl @("system", "-Action", "volume", "-Amount", "-1") | ConvertFrom-Json
    if ($out.method -ne "coreaudio") { throw "Expected method=coreaudio, got $($out.method)" }
    if ($out.level -lt 0 -or $out.level -gt 100) { throw "Volume out of range: $($out.level)" }
}

# 3. Idle awareness
Run-Test "idle-info returns valid idleSeconds" {
    $out = Invoke-WinControl @("idle-info") | ConvertFrom-Json
    if ($null -eq $out.idleSeconds -or $out.idleSeconds -lt 0) {
        throw "Invalid idleSeconds: $($out.idleSeconds)"
    }
}

# 4. Window listing
Run-Test "list-windows executes cleanly" {
    $raw = Invoke-WinControl @("list-windows")
    if (-not [string]::IsNullOrWhiteSpace($raw)) {
        $parsed = $raw | ConvertFrom-Json
        if ($null -eq $parsed) { throw "list-windows returned null JSON" }
    }
}

# 5. OCR bounding box schema
Run-Test "ocr-find returns refined bounding box fields" {
    $raw = Invoke-WinControl @("ocr-find", "-Limit", "3")
    if (-not [string]::IsNullOrWhiteSpace($raw)) {
        $items = @($raw | ConvertFrom-Json)
        if ($items.Count -gt 0) {
            $first = $items[0]
            foreach ($prop in @("name", "x", "y", "left", "top", "right", "bottom")) {
                if ($null -eq $first.$prop) { throw "Missing property '$prop' on OCR item" }
            }
        }
    }
}

# 6. Combined screen-read
Run-Test "screen-read returns visibleText and uiElements" {
    $out = Invoke-WinControl @("screen-read", "-Limit", "5") | ConvertFrom-Json
    if ($null -eq $out.visibleText -or $null -eq $out.uiElements) {
        throw "screen-read missing visibleText or uiElements"
    }
}

# 7. App open / focus / type round-trip using Notepad
if ($SkipGui) {
    Write-Host "[SKIP] Notepad open/focus/type round-trip (-SkipGui)" -ForegroundColor Yellow
    $skipped++
} else {
    Run-Test "Notepad open -> focus -> type -> close round-trip" {
        $np = $null
        try {
            $np = Start-Process "notepad.exe" -PassThru
            Start-Sleep -Milliseconds 900
            $focusOut = Invoke-WinControl @("window", "-Action", "focus", "-Target", "notepad")
            if ([string]::IsNullOrWhiteSpace($focusOut)) { throw "focus returned empty output" }
            $typeOut = Invoke-WinControl @("type", "-Target", "notepad", "-Text", "Asuna smoke test") | ConvertFrom-Json
            if ($typeOut.typed -ne "Asuna smoke test") { throw "Unexpected typed result: $($typeOut.typed)" }
        } finally {
            if ($np -and -not $np.HasExited) {
                Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
            }
        }
    }
}

# 8. Persistent daemon /status check
Run-Test "Daemon /status responds with ok" {
    $startedProc = $null
    try {
        $alreadyUp = $false
        try {
            $resp = Invoke-RestMethod -Uri "http://127.0.0.1:47891/status" -TimeoutSec 2
            if ($resp.status -eq "ok") { $alreadyUp = $true }
        } catch { }

        if (-not $alreadyUp) {
            $startedProc = Start-Process powershell -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$scriptPath`" -Daemon" -WindowStyle Hidden -PassThru
            $ok = $false
            for ($i = 0; $i -lt 12; $i++) {
                Start-Sleep -Milliseconds 350
                try {
                    $resp = Invoke-RestMethod -Uri "http://127.0.0.1:47891/status" -TimeoutSec 2
                    if ($resp.status -eq "ok") { $ok = $true; break }
                } catch { }
            }
            if (-not $ok) { throw "Daemon did not respond on /status in time" }
        }
    } finally {
        if ($startedProc -and -not $startedProc.HasExited) {
            Stop-Process -Id $startedProc.Id -Force -ErrorAction SilentlyContinue
        }
    }
}

Write-Host ""
Write-Host "Smoke Test Summary: $passed passed, $failed failed, $skipped skipped" -ForegroundColor Cyan
if ($failed -gt 0) { exit 1 }
exit 0
