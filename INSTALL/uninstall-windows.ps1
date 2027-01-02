<#
.SYNOPSIS
  Counts -- Safe Uninstaller for Windows 11 / Windows Server
  Made by Kushagra Karira (kushagrakarira.com)

.DESCRIPTION
  Cleanly removes Counts Desktop and/or the PostgreSQL server configuration
  created by setup-windows-postgres.ps1.
  By default, keeps your PostgreSQL database and backup files intact unless
  -DropDatabase or -PurgeBackups are explicitly specified.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1 -ClientOnly

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\INSTALL\uninstall-windows.ps1 -DropDatabase -PurgeBackups -PurgeConfig -Force
#>

[CmdletBinding()]
param(
    [string]$DbName = "counts_mandi",
    [string]$DbUser = "counts_user",
    [string]$BackupDir = "C:\CountsBackups",
    [string]$AppInstallDir = "C:\CountsApp",
    [switch]$ClientOnly,
    [switch]$DropDatabase,
    [switch]$PurgeBackups,
    [switch]$PurgeConfig,
    [switch]$RemovePostgres,
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Confirm-Action([string]$Message) {
    if ($Force) { return $true }
    $ans = Read-Host "$Message [y/N]"
    return ($ans -match '^[Yy]$')
}

function Find-PostgresInstall {
    $svc = Get-Service -Name "postgresql*" -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Select-Object -First 1

    $pgRoot = "C:\Program Files\PostgreSQL"
    $verDir = $null
    if (Test-Path $pgRoot) {
        $verDir = Get-ChildItem -Path $pgRoot -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^\d+$' } |
            Sort-Object { [int]$_.Name } -Descending |
            Select-Object -First 1
    }
    if ($null -eq $verDir) { return $null }

    $binDir = Join-Path $verDir.FullName "bin"
    $dataDir = Join-Path $verDir.FullName "data"
    $psqlPath = Join-Path $binDir "psql.exe"
    if (-not (Test-Path $psqlPath)) { return $null }
    if ($null -eq $svc) {
        $svc = Get-Service -Name "postgresql-x64-$($verDir.Name)" -ErrorAction SilentlyContinue
    }
    return [pscustomobject]@{
        Version     = $verDir.Name
        BaseDir     = $verDir.FullName
        DataDir     = $dataDir
        Psql        = $psqlPath
        ConfFile    = (Join-Path $dataDir "postgresql.conf")
        HbaFile     = (Join-Path $dataDir "pg_hba.conf")
        ServiceName = if ($null -ne $svc) { $svc.Name } else { "postgresql-x64-$($verDir.Name)" }
    }
}

$needsAdmin = (-not $ClientOnly) -or (Test-Path $AppInstallDir)
if ($needsAdmin -and -not (Test-IsAdmin)) {
    Write-Host "Requesting Administrator privileges..." -ForegroundColor Yellow
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"")
    foreach ($kv in $PSBoundParameters.GetEnumerator()) {
        if ($kv.Value -is [switch]) {
            if ($kv.Value.IsPresent) { $argList += "-$($kv.Key)" }
        } else {
            $argList += "-$($kv.Key)"
            $argList += "`"$($kv.Value)`""
        }
    }
    Start-Process -FilePath "powershell.exe" -ArgumentList $argList -Verb RunAs
    exit 0
}

Write-Host "==> Counts Uninstaller (Windows)" -ForegroundColor Cyan

# 1. Stop running counts.exe if open
$running = Get-Process -Name "counts" -ErrorAction SilentlyContinue
if ($null -ne $running) {
    Write-Host "==> Stopping running counts.exe..."
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
}

# 2. Remove Desktop shortcuts and installed desktop app
$shortcutPaths = @(
    (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Counts.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "Counts.lnk")
)
foreach ($sc in $shortcutPaths) {
    if (Test-Path $sc) {
        Write-Host "==> Removing shortcut $sc..."
        Remove-Item -Path $sc -Force -ErrorAction SilentlyContinue
    }
}

if (Test-Path $AppInstallDir) {
    Write-Host "==> Removing application folder $AppInstallDir..."
    Remove-Item -Path $AppInstallDir -Recurse -Force -ErrorAction SilentlyContinue
}

# 3. Optional workstation config & local hourly backup cleanup
$userConfigDir = Join-Path $env:APPDATA "counts"
$userLocalDataDir = Join-Path $env:LOCALAPPDATA "counts"

if ($PurgeConfig -and (Test-Path $userConfigDir)) {
    if (Confirm-Action "Delete workstation config in $userConfigDir?") {
        Write-Host "==> Removing $userConfigDir..."
        Remove-Item -Path $userConfigDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($PurgeBackups -and (Test-Path $userLocalDataDir)) {
    if (Confirm-Action "Delete local app auto-backups in $userLocalDataDir?") {
        Write-Host "==> Removing $userLocalDataDir..."
        Remove-Item -Path $userLocalDataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($ClientOnly) {
    Write-Host "==> Client-only uninstall complete." -ForegroundColor Green
    exit 0
}

# 4. Remove Scheduled Task & backup scripts (preserve .dump backups unless -PurgeBackups)
$taskName = "Counts-PostgreSQL-Backup"
$existingTask = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
if ($null -ne $existingTask) {
    Write-Host "==> Removing Scheduled Task '$taskName'..."
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue
}

if (Test-Path $BackupDir) {
    foreach ($f in @("counts-backup.ps1", ".pgpass")) {
        $fp = Join-Path $BackupDir $f
        if (Test-Path $fp) {
            Remove-Item -Path $fp -Force -ErrorAction SilentlyContinue
        }
    }
    if ($PurgeBackups) {
        if (Confirm-Action "PERMANENTLY DELETE server backup folder $BackupDir?") {
            Write-Host "==> Deleting $BackupDir..."
            Remove-Item -Path $BackupDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

# 5. Remove Windows Defender Firewall rule
$ruleName = "Counts PostgreSQL LAN"
$fwRule = Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
if ($null -ne $fwRule) {
    Write-Host "==> Removing Windows Firewall rule '$ruleName'..."
    Remove-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
}

# 6. Revert PostgreSQL managed tuning & LAN pg_hba rule
$pg = Find-PostgresInstall
if ($null -ne $pg) {
    if (Test-Path $pg.ConfFile) {
        $confRaw = Get-Content -Path $pg.ConfFile -Raw
        $beginMarker = "# >>> Counts managed tuning >>>"
        $endMarker = "# <<< Counts managed tuning <<<"
        $markerPattern = "(?s)\r?\n?\r?\n?" + [regex]::Escape($beginMarker) + ".*?" + [regex]::Escape($endMarker) + "\r?\n?"
        if ($confRaw -match [regex]::Escape($beginMarker)) {
            Write-Host "==> Removing Counts tuning block from $($pg.ConfFile)..."
            $confClean = [regex]::Replace($confRaw, $markerPattern, "`r`n")
            [System.IO.File]::WriteAllText($pg.ConfFile, $confClean, (New-Object System.Text.UTF8Encoding($false)))
        }
    }

    if (Test-Path $pg.HbaFile) {
        $hbaLines = Get-Content -Path $pg.HbaFile
        $filtered = @()
        $pattern = "^host\s+" + [regex]::Escape($DbName) + "\s+" + [regex]::Escape($DbUser) + "\s+"
        foreach ($line in $hbaLines) {
            if ($line -eq "# Counts LAN access" -or $line -match $pattern) {
                continue
            }
            $filtered += $line
        }
        if ($filtered.Count -ne $hbaLines.Count) {
            Write-Host "==> Removing Counts LAN access rule from $($pg.HbaFile)..."
            Set-Content -Path $pg.HbaFile -Value $filtered -Encoding ASCII
        }
    }

    $svcObj = Get-Service -Name $pg.ServiceName -ErrorAction SilentlyContinue
    if ($null -ne $svcObj -and $svcObj.Status -eq "Running") {
        if ($DropDatabase) {
            if (Confirm-Action "PERMANENTLY DROP PostgreSQL database '$DbName' and user '$DbUser'?") {
                $superSec = Read-Host "Enter 'postgres' superuser password (leave blank if trust/pgpass)" -AsSecureString
                $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($superSec)
                try {
                    $superPlain = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
                } finally {
                    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
                }
                if (-not [string]::IsNullOrWhiteSpace($superPlain)) {
                    $env:PGPASSWORD = $superPlain
                }
                try {
                    Write-Host "==> Dropping database '$DbName' and role '$DbUser'..."
                    & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -c "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '$DbName' AND pid <> pg_backend_pid();" | Out-Null
                    & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -c "DROP DATABASE IF EXISTS `"$DbName`";"
                    & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -c "DROP USER IF EXISTS `"$DbUser`";"
                } finally {
                    Remove-Item Env:PGPASSWORD -ErrorAction SilentlyContinue
                }
            }
        }

        if (-not $RemovePostgres) {
            Write-Host "==> Restarting PostgreSQL service '$($pg.ServiceName)'..."
            Restart-Service -Name $pg.ServiceName -Force -ErrorAction SilentlyContinue
        }
    }

    if ($RemovePostgres) {
        if (Confirm-Action "Uninstall PostgreSQL $($pg.Version) from this machine?") {
            $uninstaller = Join-Path $pg.BaseDir "uninstall-postgresql.exe"
            if (Test-Path $uninstaller) {
                Write-Host "==> Running PostgreSQL uninstaller..."
                & $uninstaller --mode unattended
            } else {
                $winget = Get-Command winget -ErrorAction SilentlyContinue
                if ($null -ne $winget) {
                    & winget uninstall --id "PostgreSQL.PostgreSQL.$($pg.Version)" --silent
                }
            }
        }
    }
}

Write-Host ""
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Counts Uninstall Complete (Windows)" -ForegroundColor Green
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Removed:"
Write-Host "    - Desktop app ($AppInstallDir) and Desktop shortcut"
Write-Host "    - Scheduled backup task ('$taskName')"
Write-Host "    - Firewall rule ('$ruleName') & PostgreSQL LAN/tuning edits"
if (-not $DropDatabase) {
    Write-Host "  Preserved:"
    Write-Host "    - PostgreSQL database '$DbName' (pass -DropDatabase to delete)"
}
if (-not $PurgeBackups) {
    Write-Host "    - Backups in $BackupDir and $userLocalDataDir (pass -PurgeBackups to delete)"
}
Write-Host "==================================================================" -ForegroundColor Green
