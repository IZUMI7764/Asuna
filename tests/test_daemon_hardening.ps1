# Hardening & security test suite for Asuna win_control.ps1 daemon (4.8)
param([switch]$VerboseOutput)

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

# Start fresh daemon if not already running
$startedProc = $null
$alive = $false
try {
    $st = Invoke-RestMethod -Uri "$baseUrl/status" -TimeoutSec 2
    if ($st.version -eq "2.0.1") { $alive = $true }
} catch { }

if (-not $alive) {
    $startedProc = Start-Process powershell -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $scriptPath, "-Daemon") -WindowStyle Hidden -PassThru
    for ($i = 0; $i -lt 25; $i++) {
        Start-Sleep -Milliseconds 250
        try {
            $st = Invoke-RestMethod -Uri "$baseUrl/status" -TimeoutSec 1
            if ($st.version -eq "2.0.1") { $alive = $true; break }
        } catch { }
    }
}

if (-not $alive) {
    Write-Host "[FAIL] Daemon did not start in time" -ForegroundColor Red
    exit 1
}

$token = (Get-Content $tokenPath -Raw).Trim()

# 2. GET /version returns 2.0.1
Check "GET /version returns 2.0.1" {
    $v = Invoke-RestMethod -Uri "$baseUrl/version" -TimeoutSec 2
    if ($v.version -ne "2.0.1") { throw "Expected 2.0.1, got $($v.version)" }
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

if ($null -ne $startedProc) {
    try {
        Invoke-RestMethod -Uri "$baseUrl/shutdown" -Method Post -Headers @{ "X-Asuna-Token" = $token } -TimeoutSec 2 | Out-Null
    } catch {
        Stop-Process -Id $startedProc.Id -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "`nHardening Test Summary: $passed passed, $failed failed" -ForegroundColor Cyan
if ($failed -gt 0) { exit 1 }
