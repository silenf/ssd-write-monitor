<#
.SYNOPSIS
Installs/uninstalls disk-write-logger.ps1 as a scheduled task that starts at logon.

.DESCRIPTION
Registers the task "SsdWriteLogger" to run the logger hidden at logon, restarts it on failure,
and starts it immediately. Administrator is not required; an elevated prompt only raises the
task's run level (useful later for Defender/Search inspection).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\install-disk-write-logger.ps1

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\install-disk-write-logger.ps1 -IntervalSec 5

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\install-disk-write-logger.ps1 -Uninstall
#>
[CmdletBinding()]
param(
    [switch]$Uninstall,
    [ValidateRange(1, 3600)][int]$IntervalSec = 10,
    [switch]$AtStartup
)

$ErrorActionPreference = 'Stop'

$taskName = 'SsdWriteLogger'
$scriptPath = Join-Path $PSScriptRoot 'disk-write-logger.ps1'
$logDir = Join-Path $env:LOCALAPPDATA 'ssd-write-logger\logs'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)

if ($Uninstall) {
    if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
        Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
        Write-Host "Removed scheduled task '$taskName'."
    } else {
        Write-Host "Scheduled task '$taskName' is not installed."
    }
    return
}

if (-not (Test-Path -LiteralPath $scriptPath)) {
    throw "Logger not found next to this script: $scriptPath"
}

$action = New-ScheduledTaskAction -Execute 'powershell.exe' `
    -Argument ('-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -IntervalSec {1} -Quiet' -f $scriptPath, $IntervalSec)

if ($AtStartup) {
    if (-not $isAdmin) { throw 'AtStartup needs an elevated PowerShell.' }
    $trigger = New-ScheduledTaskTrigger -AtStartup
} else {
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
}

$settings = New-ScheduledTaskSettingsSet `
    -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
    -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) `
    -MultipleInstances IgnoreNew -StartWhenAvailable

$runLevel = if ($isAdmin) { 'Highest' } else { 'Limited' }
$principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel $runLevel

Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger `
    -Settings $settings -Principal $principal -Force | Out-Null

Start-ScheduledTask -TaskName $taskName

Write-Host "Installed task '$taskName' (run level: $runLevel, interval: ${IntervalSec}s)."
Write-Host "Logs: $logDir"
Write-Host "Report: powershell -NoProfile -ExecutionPolicy Bypass -File `"$PSScriptRoot\disk-write-report.ps1`" -Hours 24"
Write-Host "Remove: .\install-disk-write-logger.ps1 -Uninstall"
