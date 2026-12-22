param(
    [switch]$Live
)

$ErrorActionPreference = "Stop"
$winControlPath = Join-Path $PSScriptRoot "..\src-tauri\src\acp\win_control.ps1"
$fastPathRs = Join-Path $PSScriptRoot "..\src-tauri\src\acp\fast_path.rs"

$wcContent = Get-Content -Path $winControlPath -Raw
$fpContent = Get-Content -Path $fastPathRs -Raw

$passed = 0
$failed = 0

function Assert-Check([string]$Name, [scriptblock]$Body) {
    try {
        & $Body
        Write-Host "[PASS] $Name" -ForegroundColor Green
        $script:passed++
    } catch {
        Write-Host "[FAIL] $Name : $($_.Exception.Message)" -ForegroundColor Red
        $script:failed++
    }
}

$platforms = @(
    @{ name = "Instagram"; key = "insta"; url = "https://www.instagram.com/direct/inbox/" },
    @{ name = "WhatsApp";  key = "whatsapp"; url = "https://web.whatsapp.com/" },
    @{ name = "Messenger"; key = "messenger"; url = "https://www.messenger.com/" },
    @{ name = "Telegram";  key = "telegram"; url = "https://web.telegram.org/" }
)

foreach ($p in $platforms) {
    Assert-Check "$($p.name): URL mapping present in send-dm" {
        if ($wcContent -notlike "*$($p.url)*") {
            throw "Missing URL $($p.url) in win_control.ps1"
        }
    }
    Assert-Check "$($p.name): fast_path.rs recognizes platform" {
        if ($fpContent -notlike "*$($p.key)*") {
            throw "Missing platform keyword '$($p.key)' in fast_path.rs"
        }
    }
}

Assert-Check "send-dm uses Wait-ForScreenCondition backoff polling" {
    if ($wcContent -notlike "*Wait-ForScreenCondition*") {
        throw "Wait-ForScreenCondition missing from win_control.ps1"
    }
}

Assert-Check "send-dm tracks beforeCount for repeat identical message verification" {
    if ($wcContent -notlike "*`$beforeCount*") {
        throw "beforeCount verification tracking missing"
    }
}

Assert-Check "send-dm includes universal Ctrl+V clipboard fallback retry" {
    if ($wcContent -notlike "*Send-TextClipboard*" -or $wcContent -notlike "*Send-TextReliable*") {
        throw "Clipboard fallback helper missing"
    }
}

Assert-Check "react-dm and check-dm commands are registered in ValidateSet" {
    if ($wcContent -notlike '*"react-dm"*' -or $wcContent -notlike '*"check-dm"*') {
        throw "react-dm or check-dm missing from ValidateSet"
    }
}

Assert-Check "check-dm separates chatLines and sidebarLines for accurate monitoring" {
    if ($wcContent -notlike "*chatLines*" -or $wcContent -notlike "*sidebarLines*") {
        throw "chatLines or sidebarLines missing from check-dm"
    }
}

Assert-Check "Self-correction verified click (Invoke-VerifiedClick) is active" {
    if ($wcContent -notlike "*Invoke-VerifiedClick*") {
        throw "Invoke-VerifiedClick missing"
    }
}

Assert-Check "Window handle cache validates IsWindow and IsWindowVisible" {
    if ($wcContent -notlike "*`$script:WindowHandleCache*" -or $wcContent -notlike "*IsWindowVisible*") {
        throw "WindowHandleCache validation missing"
    }
}

if ($Live) {
    foreach ($p in $platforms) {
        Assert-Check "LIVE $($p.name): check-dm executes cleanly when open" {
            $raw = & powershell -NoProfile -ExecutionPolicy Bypass -File $winControlPath check-dm -Target $p.key 2>&1
            if ($LASTEXITCODE -ne 0) {
                throw "check-dm failed: $($raw -join ' ')"
            }
        }
    }
}

Write-Host ""
Write-Host "Chat Regression Suite Summary: $passed passed, $failed failed" -ForegroundColor Cyan
if ($failed -gt 0) { exit 1 }
exit 0
