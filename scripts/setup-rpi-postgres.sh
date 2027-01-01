<#
.SYNOPSIS
  Counts -- Turnkey PostgreSQL Server Setup for Windows 11 / Windows Server
  Made by Kushagra Karira (kushagrakarira.com) for JJ Fruits

.DESCRIPTION
  Idempotent, turnkey installer that:
    1. Detects an existing PostgreSQL 14+ install, or installs PostgreSQL automatically (winget / Chocolatey).
    2. Auto-tunes postgresql.conf for the server's RAM and enables LAN listening on port 5432.
    3. Adds a scram-sha-256 rule in pg_hba.conf restricted to the local LAN subnet only.
    4. Creates database (counts_mandi), app user (counts_user), schema grants, and pgcrypto extension.
    5. Configures Windows Defender Firewall (TCP/5432, Private profile, LAN subnet only).
    6. Disables AC sleep/standby so the server stays online for shop counters (opt-out: -NoPowerTuning).
    7. Installs a nightly compressed pg_dump backup script + Windows Scheduled Task (30-day retention).
    8. Optionally downloads, SHA-256 verifies, and installs Counts Desktop to C:\CountsApp (-DownloadCounts).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\setup-windows-postgres.ps1

.EXAMPLE
  Full turnkey server + desktop client in one command:
    powershell -NoProfile -ExecutionPolicy Bypass -File .\setup-windows-postgres.ps1 -DownloadCounts
#>

[CmdletBinding()]
param(
    [string]$DbName = "counts_mandi",
    [string]$DbUser = "counts_user",
    [string]$DbPass = "",
    [string]$SuperUserPass = "1234",
    [string]$PgVersion = "17",
    [string]$LanSubnet = "",
    [string]$BackupDir = "C:\CountsBackups",
    [int]$BackupHour = 2,
    [int]$RetentionDays = 30,
    [string]$AppInstallDir = "C:\CountsApp",
    [switch]$NoFirewall,
    [switch]$NoBackup,
    [switch]$NoPowerTuning,
    [switch]$DownloadCounts
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function New-RandomPassword([int]$Length = 24) {
    $chars = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789"
    $bytes = New-Object byte[] $Length
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $rng.GetBytes($bytes)
    } finally {
        $rng.Dispose()
    }
    $sb = New-Object System.Text.StringBuilder
    foreach ($b in $bytes) {
        [void]$sb.Append($chars[$b % $chars.Length])
    }
    return $sb.ToString()
}

function ConvertFrom-SecureStringPlain([Security.SecureString]$Sec) {
    if ($null -eq $Sec) { return "" }
    $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($Sec)
    try {
        return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
    } finally {
        [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
    }
}

function Escape-PgPassField([string]$Value) {
    return $Value.Replace("\", "\\").Replace(":", "\:")
}

function Convert-PrefixLengthToSubnet([string]$IpAddress, [int]$PrefixLength) {
    $ipBytes = ([System.Net.IPAddress]::Parse($IpAddress)).GetAddressBytes()
    $mask = [uint32]0
    for ($i = 0; $i -lt $PrefixLength; $i++) {
        $mask = $mask -bor ([uint32]1 -shl (31 - $i))
    }
    $netBytes = New-Object byte[] 4
    for ($i = 0; $i -lt 4; $i++) {
        $maskByte = [byte](($mask -shr (24 - (8 * $i))) -band 0xFF)
        $netBytes[$i] = $ipBytes[$i] -band $maskByte
    }
    $netIp = (New-Object System.Net.IPAddress(,$netBytes)).IPAddressToString
    return "$netIp/$PrefixLength"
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

    if ($null -eq $verDir) {
        return $null
    }

    $binDir = Join-Path $verDir.FullName "bin"
    $dataDir = Join-Path $verDir.FullName "data"
    $psqlPath = Join-Path $binDir "psql.exe"
    $pgDumpPath = Join-Path $binDir "pg_dump.exe"
    $pgRestorePath = Join-Path $binDir "pg_restore.exe"
    if (-not (Test-Path $psqlPath)) {
        return $null
    }

    # If service name wasn't matched cleanly by wildcard, try standard EDB naming
    if ($null -eq $svc) {
        $candidateName = "postgresql-x64-$($verDir.Name)"
        $svc = Get-Service -Name $candidateName -ErrorAction SilentlyContinue
    }

    return [pscustomobject]@{
        Version     = $verDir.Name
        BaseDir     = $verDir.FullName
        BinDir      = $binDir
        DataDir     = $dataDir
        Psql        = $psqlPath
        PgDump      = $pgDumpPath
        PgRestore   = $pgRestorePath
        ConfFile    = (Join-Path $dataDir "postgresql.conf")
        HbaFile     = (Join-Path $dataDir "pg_hba.conf")
        ServiceName = if ($null -ne $svc) { $svc.Name } else { "postgresql-x64-$($verDir.Name)" }
    }
}

# ---------------------------------------------------------------------------
# Pre-flight validation & automatic UAC privilege escalation
# ---------------------------------------------------------------------------
if (-not (Test-IsAdmin)) {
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

if ($DbName -notmatch '^[a-zA-Z_][a-zA-Z0-9_]*$') {
    Write-Error "Invalid DbName '$DbName'. Use letters, digits, and underscores only."
    exit 1
}
if ($DbUser -notmatch '^[a-zA-Z_][a-zA-Z0-9_]*$') {
    Write-Error "Invalid DbUser '$DbUser'. Use letters, digits, and underscores only."
    exit 1
}
if ($BackupHour -lt 0 -or $BackupHour -gt 23) {
    Write-Error "Invalid BackupHour '$BackupHour'. Use 0-23."
    exit 1
}
if ($RetentionDays -lt 1) {
    Write-Error "Invalid RetentionDays '$RetentionDays'. Use a positive integer."
    exit 1
}

Write-Host "==> Counts Turnkey PostgreSQL Server Setup (Windows)" -ForegroundColor Cyan

# Detect RAM
$ramBytes = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
$totalRamMb = [int]([math]::Floor($ramBytes / 1MB))
Write-Host "    Detected RAM : $totalRamMb MB"

# Detect primary LAN IPv4 & subnet
$primaryIp = $null
$detectedSubnet = $null
$ipCandidates = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
    Where-Object {
        $_.IPAddress -notlike "127.*" -and
        $_.IPAddress -notlike "169.254.*" -and
        $_.InterfaceAlias -notmatch "Loopback|vEthernet|WSL|Docker|VMware|VirtualBox|Tailscale|ZeroTier|Bluetooth"
    } |
    Sort-Object InterfaceMetric

$firstIp = $ipCandidates | Select-Object -First 1
if ($null -ne $firstIp) {
    $primaryIp = $firstIp.IPAddress
    $detectedSubnet = Convert-PrefixLengthToSubnet -IpAddress $firstIp.IPAddress -PrefixLength $firstIp.PrefixLength
}

if ([string]::IsNullOrWhiteSpace($LanSubnet)) {
    if ($null -ne $detectedSubnet) {
        $LanSubnet = $detectedSubnet
        Write-Host "    Detected LAN : $LanSubnet (server IP: $primaryIp)"
    } else {
        $LanSubnet = "192.168.1.0/24"
        Write-Host "    LAN fallback : $LanSubnet"
    }
}
if ($null -eq $primaryIp) {
    $primaryIp = "<this-server-ip>"
}

if ($LanSubnet -notmatch '^\d+\.\d+\.\d+\.\d+/\d+$') {
    Write-Error "Invalid LanSubnet '$LanSubnet'. Expected CIDR format like 192.168.1.0/24."
    exit 1
}

# Check network profile (Private vs Public)
$publicAdapters = Get-NetConnectionProfile -ErrorAction SilentlyContinue |
    Where-Object { $_.NetworkCategory -eq "Public" -and $_.InterfaceAlias -notmatch "Loopback|vEthernet|WSL|Docker" }
if ($null -ne $publicAdapters -and @($publicAdapters).Count -gt 0 -and -not $NoFirewall) {
    Write-Host "    NOTE: Active network is set to 'Public'. Setting it to 'Private' is recommended for LAN firewall rules." -ForegroundColor Yellow
}

# ---------------------------------------------------------------------------
# 1. Install PostgreSQL if not already installed
# ---------------------------------------------------------------------------
$pg = Find-PostgresInstall
$generatedSuperPass = $false

if ($null -eq $pg) {
    Write-Host "==> PostgreSQL not found. Installing PostgreSQL $PgVersion..." -ForegroundColor Cyan

    if ([string]::IsNullOrWhiteSpace($SuperUserPass)) {
        $SuperUserPass = New-RandomPassword -Length 24
        $generatedSuperPass = $true
    }

    $winget = Get-Command winget -ErrorAction SilentlyContinue
    $choco = Get-Command choco -ErrorAction SilentlyContinue

    if ($null -ne $winget) {
        Write-Host "    Installing via winget (PostgreSQL.PostgreSQL.$PgVersion)..."
        $overrideArgs = "--mode unattended --unattendedmodeui none --superpassword `"$SuperUserPass`" --serverport 5432"
        & winget install --id "PostgreSQL.PostgreSQL.$PgVersion" -e --silent `
            --accept-package-agreements --accept-source-agreements `
            --override $overrideArgs
        if ($LASTEXITCODE -ne 0) {
            Write-Error "winget PostgreSQL installation failed (exit code $LASTEXITCODE). Install manually from https://www.postgresql.org/download/windows/ and re-run this script."
            exit 1
        }
    } elseif ($null -ne $choco) {
        Write-Host "    Installing via Chocolatey (postgresql$PgVersion)..."
        & choco install "postgresql$PgVersion" -y --params "/Password:$SuperUserPass /Port:5432"
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Chocolatey PostgreSQL installation failed (exit code $LASTEXITCODE). Install manually from https://www.postgresql.org/download/windows/ and re-run this script."
            exit 1
        }
    } else {
        Write-Error @"
Neither winget nor Chocolatey was found on this Windows machine.
Please install PostgreSQL $PgVersion (or 14+) from:
  https://www.postgresql.org/download/windows/
Keep default port 5432, then re-run this script to finish configuring everything automatically.
"@
        exit 1
    }

    # Wait briefly for Windows service & files to finish initializing
    for ($i = 0; $i -lt 30; $i++) {
        $pg = Find-PostgresInstall
        if ($null -ne $pg -and (Test-Path $pg.ConfFile)) { break }
        Start-Sleep -Seconds 2
    }
    if ($null -eq $pg) {
        Write-Error "PostgreSQL installed, but could not locate binaries/data directory under C:\Program Files\PostgreSQL."
        exit 1
    }
} else {
    Write-Host "==> Found existing PostgreSQL $($pg.Version) ($($pg.ServiceName))" -ForegroundColor Green
    if ([int]$pg.Version -lt 14) {
        Write-Host "    WARNING: PostgreSQL 14+ is recommended (detected $($pg.Version))." -ForegroundColor Yellow
    }
}

# Prompt for superuser password if connecting to an existing install and none was provided
if ([string]::IsNullOrWhiteSpace($SuperUserPass)) {
    # First test if passwordless local auth works (rare on Windows, safe to check)
    $prevPw = $env:PGPASSWORD
    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        Remove-Item Env:PGPASSWORD -ErrorAction SilentlyContinue
        & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -w -tAc "SELECT 1" *> $null
        if ($LASTEXITCODE -ne 0) {
            $secSuper = Read-Host "Enter existing 'postgres' superuser password" -AsSecureString
            $SuperUserPass = ConvertFrom-SecureStringPlain $secSuper
        }
    } finally {
        $ErrorActionPreference = $prevEap
        if ($null -ne $prevPw) { $env:PGPASSWORD = $prevPw }
    }
}

# Prompt or generate application DB user password
$generatedDbPass = $false
if ([string]::IsNullOrWhiteSpace($DbPass)) {
    if ([Environment]::UserInteractive) {
        $secDb = Read-Host "Enter password for Counts DB user '$DbUser' (leave blank to auto-generate)" -AsSecureString
        $DbPass = ConvertFrom-SecureStringPlain $secDb
        if (-not [string]::IsNullOrWhiteSpace($DbPass)) {
            $secConfirm = Read-Host "Confirm password for '$DbUser'" -AsSecureString
            $confirmPlain = ConvertFrom-SecureStringPlain $secConfirm
            if ($DbPass -ne $confirmPlain) {
                Write-Error "Passwords do not match."
                exit 1
            }
        }
    }
}
if ([string]::IsNullOrWhiteSpace($DbPass)) {
    $DbPass = New-RandomPassword -Length 24
    $generatedDbPass = $true
}

# ---------------------------------------------------------------------------
# 2. Tune postgresql.conf (idempotent managed block)
# ---------------------------------------------------------------------------
if ($totalRamMb -le 4096) {
    $sharedBuffers = "512MB"
    $workMem = "8MB"
    $maintWorkMem = "128MB"
    $effectiveCache = "1536MB"
    $walBuffers = "8MB"
    $maxConnections = "50"
} elseif ($totalRamMb -le 8192) {
    $sharedBuffers = "1GB"
    $workMem = "12MB"
    $maintWorkMem = "256MB"
    $effectiveCache = "3GB"
    $walBuffers = "16MB"
    $maxConnections = "60"
} else {
    $sharedBuffers = "2GB"
    $workMem = "16MB"
    $maintWorkMem = "512MB"
    $effectiveCache = "6GB"
    $walBuffers = "16MB"
    $maxConnections = "80"
}

Write-Host "==> Configuring $($pg.ConfFile)..." -ForegroundColor Cyan
$confBackup = "$($pg.ConfFile).counts.bak"
if (-not (Test-Path $confBackup)) {
    Copy-Item -Path $pg.ConfFile -Destination $confBackup -Force
}

$beginMarker = "# >>> Counts managed tuning >>>"
$endMarker = "# <<< Counts managed tuning <<<"
$tuningBlock = @"
$beginMarker
# Managed by Counts setup-windows-postgres.ps1 ($totalRamMb MB RAM)
listen_addresses = '*'
port = 5432
max_connections = $maxConnections

# Memory tuning
shared_buffers = $sharedBuffers
work_mem = $workMem
maintenance_work_mem = $maintWorkMem
effective_cache_size = $effectiveCache
wal_buffers = $walBuffers

# Durability & SSD tuning
synchronous_commit = on
wal_level = replica
checkpoint_completion_target = 0.9
max_wal_size = 1GB
min_wal_size = 80MB
random_page_cost = 1.1

# Auth & timezone
password_encryption = scram-sha-256
log_timezone = 'Asia/Kolkata'
timezone = 'Asia/Kolkata'
$endMarker
"@

$confRaw = Get-Content -Path $pg.ConfFile -Raw
$markerPattern = "(?s)" + [regex]::Escape($beginMarker) + ".*?" + [regex]::Escape($endMarker)
if ($confRaw -match $markerPattern) {
    $confNew = [regex]::Replace($confRaw, $markerPattern, $tuningBlock)
} else {
    $confNew = $confRaw.TrimEnd() + "`r`n`r`n" + $tuningBlock + "`r`n"
}
[System.IO.File]::WriteAllText($pg.ConfFile, $confNew, (New-Object System.Text.UTF8Encoding($false)))

# ---------------------------------------------------------------------------
# 3. Update pg_hba.conf idempotently for LAN subnet only
# ---------------------------------------------------------------------------
Write-Host "==> Configuring LAN access in $($pg.HbaFile)..." -ForegroundColor Cyan
$hbaBackup = "$($pg.HbaFile).counts.bak"
if (-not (Test-Path $hbaBackup)) {
    Copy-Item -Path $pg.HbaFile -Destination $hbaBackup -Force
}

$hbaRule = "host    $DbName    $DbUser    $LanSubnet    scram-sha-256"
$hbaLines = Get-Content -Path $pg.HbaFile
if (-not ($hbaLines -contains $hbaRule)) {
    $addition = @(
        ""
        "# Counts LAN access"
        $hbaRule
    )
    Add-Content -Path $pg.HbaFile -Value $addition -Encoding ASCII
}

# ---------------------------------------------------------------------------
# 4. Ensure PostgreSQL service is Automatic and restarted
# ---------------------------------------------------------------------------
Write-Host "==> Restarting service '$($pg.ServiceName)'..." -ForegroundColor Cyan
Set-Service -Name $pg.ServiceName -StartupType Automatic
Restart-Service -Name $pg.ServiceName -Force

$svcReady = $false
for ($i = 0; $i -lt 30; $i++) {
    $st = (Get-Service -Name $pg.ServiceName).Status
    if ($st -eq "Running") {
        $svcReady = $true
        break
    }
    Start-Sleep -Seconds 1
}
if (-not $svcReady) {
    Write-Error "Service '$($pg.ServiceName)' did not reach Running state. Check Windows Event Viewer and $($pg.DataDir)\log."
    exit 1
}

# ---------------------------------------------------------------------------
# 5. Create/update DB user, database, schema grant, and pgcrypto extension
# ---------------------------------------------------------------------------
Write-Host "==> Creating database '$DbName', user '$DbUser', and pgcrypto extension..." -ForegroundColor Cyan
$prevPgPass = $env:PGPASSWORD
try {
    if (-not [string]::IsNullOrWhiteSpace($SuperUserPass)) {
        $env:PGPASSWORD = $SuperUserPass
    } else {
        Remove-Item Env:PGPASSWORD -ErrorAction SilentlyContinue
    }

    $dbPassSql = $DbPass.Replace("'", "''")
    $roleExists = & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 -tAc "SELECT 1 FROM pg_roles WHERE rolname='$DbUser'"
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Failed to connect to PostgreSQL as 'postgres'. Double-check the superuser password."
        exit 1
    }

    if ("$roleExists".Trim() -ne "1") {
        $roleSql = "CREATE USER `"$DbUser`" WITH PASSWORD '$dbPassSql';"
    } else {
        $roleSql = "ALTER USER `"$DbUser`" WITH PASSWORD '$dbPassSql';"
    }
    $roleSql | & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Failed to create or update database role '$DbUser'."
        exit 1
    }

    $dbExists = & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 -tAc "SELECT 1 FROM pg_database WHERE datname='$DbName'"
    if ("$dbExists".Trim() -ne "1") {
        $createDbSql = "CREATE DATABASE `"$DbName`" OWNER `"$DbUser`";"
        $createDbSql | & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d postgres -v ON_ERROR_STOP=1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Failed to create database '$DbName'."
            exit 1
        }
    }

    $grantSql = @"
GRANT ALL PRIVILEGES ON DATABASE "$DbName" TO "$DbUser";
GRANT ALL ON SCHEMA public TO "$DbUser";
CREATE EXTENSION IF NOT EXISTS pgcrypto;
"@
    $grantSql | & $pg.Psql -h 127.0.0.1 -p 5432 -U postgres -d $DbName -v ON_ERROR_STOP=1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Failed to grant schema privileges or enable pgcrypto extension."
        exit 1
    }
} finally {
    if ($null -ne $prevPgPass) {
        $env:PGPASSWORD = $prevPgPass
    } else {
        Remove-Item Env:PGPASSWORD -ErrorAction SilentlyContinue
    }
}

# ---------------------------------------------------------------------------
# 6. Configure Windows Defender Firewall (TCP/5432, Private profile, LAN only)
# ---------------------------------------------------------------------------
if (-not $NoFirewall) {
    Write-Host "==> Configuring Windows Defender Firewall (TCP/5432 from $LanSubnet only)..." -ForegroundColor Cyan
    $ruleName = "Counts PostgreSQL LAN"
    Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue | Remove-NetFirewallRule -ErrorAction SilentlyContinue
    New-NetFirewallRule `
        -DisplayName $ruleName `
        -Direction Inbound `
        -Action Allow `
        -Protocol TCP `
        -LocalPort 5432 `
        -RemoteAddress $LanSubnet `
        -Profile Private `
        -Description "Allows Counts counter PCs on the local shop LAN to reach PostgreSQL." | Out-Null
}

# ---------------------------------------------------------------------------
# 7. Prevent AC sleep/standby on the database server PC
# ---------------------------------------------------------------------------
if (-not $NoPowerTuning) {
    Write-Host "==> Setting AC power plan to never sleep or hibernate..." -ForegroundColor Cyan
    & powercfg /change standby-timeout-ac 0 | Out-Null
    & powercfg /change hibernate-timeout-ac 0 | Out-Null
}

# ---------------------------------------------------------------------------
# 8. Configure nightly compressed pg_dump backup via Windows Task Scheduler
# ---------------------------------------------------------------------------
if (-not $NoBackup) {
    Write-Host "==> Setting up nightly backup in $BackupDir (keeps $RetentionDays days)..." -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $BackupDir | Out-Null

    # Restrict backup folder ACL to SYSTEM and Administrators only
    & icacls $BackupDir /inheritance:r /grant:r "SYSTEM:(OI)(CI)F" "Administrators:(OI)(CI)F" | Out-Null

    # Store app user credentials in a locked-down pgpass file (never passed on CLI)
    $pgPassFile = Join-Path $BackupDir ".pgpass"
    $pgPassLine = "127.0.0.1:5432:$(Escape-PgPassField $DbName):$(Escape-PgPassField $DbUser):$(Escape-PgPassField $DbPass)"
    [System.IO.File]::WriteAllText($pgPassFile, "$pgPassLine`n", (New-Object System.Text.UTF8Encoding($false)))
    & icacls $pgPassFile /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" | Out-Null

    $backupScript = Join-Path $BackupDir "counts-backup.ps1"
    $backupScriptBody = @"
Set-StrictMode -Version Latest
`$ErrorActionPreference = "Stop"

`$env:PGPASSFILE = "$pgPassFile"
`$stamp = Get-Date -Format "yyyy-MM-dd"
`$outFile = Join-Path "$BackupDir" "${DbName}_`$stamp.dump"
`$tmpFile = "`$outFile.tmp"

try {
    & "$($pg.PgDump)" -h 127.0.0.1 -p 5432 -U "$DbUser" -d "$DbName" -Fc -w -f "`$tmpFile"
    if (`$LASTEXITCODE -ne 0 -or -not (Test-Path "`$tmpFile") -or (Get-Item "`$tmpFile").Length -eq 0) {
        throw "pg_dump failed with exit code `$LASTEXITCODE"
    }
    Move-Item -Path "`$tmpFile" -Destination "`$outFile" -Force

    `$cutoff = (Get-Date).AddDays(-$RetentionDays)
    Get-ChildItem -Path "$BackupDir" -Filter "${DbName}_*.dump" -File |
        Where-Object { `$_.LastWriteTime -lt `$cutoff } |
        Remove-Item -Force -ErrorAction SilentlyContinue
} finally {
    Remove-Item Env:PGPASSFILE -ErrorAction SilentlyContinue
}
"@
    [System.IO.File]::WriteAllText($backupScript, $backupScriptBody, (New-Object System.Text.UTF8Encoding($false)))

    $taskName = "Counts-PostgreSQL-Backup"
    $taskAction = New-ScheduledTaskAction `
        -Execute "powershell.exe" `
        -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$backupScript`""
    $triggerTime = "{0:D2}:00" -f $BackupHour
    $taskTrigger = New-ScheduledTaskTrigger -Daily -At $triggerTime
    $taskPrincipal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
    $taskSettings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries

    Register-ScheduledTask `
        -TaskName $taskName `
        -Action $taskAction `
        -Trigger $taskTrigger `
        -Principal $taskPrincipal `
        -Settings $taskSettings `
        -Description "Nightly compressed PostgreSQL backup for Counts (JJ Fruits)." `
        -Force | Out-Null

    # Smoke-test backup immediately
    Write-Host "    Running immediate smoke-test backup..."
    & powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $backupScript
    if ($LASTEXITCODE -ne 0) {
        Write-Host "    WARNING: Smoke-test backup failed. Verify $BackupDir permissions and pg_hba.conf." -ForegroundColor Yellow
    }
}

# ---------------------------------------------------------------------------
# 9. Optional: Download, SHA-256 verify & install Counts desktop app
# ---------------------------------------------------------------------------
if ($DownloadCounts) {
    Write-Host "==> Downloading latest Counts Windows release..." -ForegroundColor Cyan
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $headers = @{
        "User-Agent" = "Counts-Setup/1.0 (https://kushagrakarira.com)"
        "Accept"     = "application/vnd.github+json"
    }
    $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/KushagraKarira/Counts/releases/latest" -Headers $headers
    $zipAsset = $rel.assets | Where-Object { $_.name -like "*windows-x86_64.zip" } | Select-Object -First 1
    if ($null -eq $zipAsset) {
        Write-Host "    WARNING: No windows-x86_64.zip asset found on latest release ($($rel.tag_name)). Skipping app install." -ForegroundColor Yellow
    } else {
        $tmpZip = Join-Path $env:TEMP $zipAsset.name
        Invoke-WebRequest -Uri $zipAsset.browser_download_url -OutFile $tmpZip -UseBasicParsing

        $shaAsset = $rel.assets | Where-Object { $_.name -eq "$($zipAsset.name).sha256" } | Select-Object -First 1
        if ($null -ne $shaAsset) {
            $tmpSha = "$tmpZip.sha256"
            Invoke-WebRequest -Uri $shaAsset.browser_download_url -OutFile $tmpSha -UseBasicParsing
            $expected = ((Get-Content $tmpSha -Raw).Trim() -split '\s+')[0].ToLower()
            $actual = (Get-FileHash -Algorithm SHA256 $tmpZip).Hash.ToLower()
            if ($expected -ne $actual) {
                Remove-Item $tmpZip, $tmpSha -Force -ErrorAction SilentlyContinue
                Write-Error "SHA-256 mismatch for $($zipAsset.name)! Expected $expected, got $actual."
                exit 1
            }
            Write-Host "    SHA-256 verified OK." -ForegroundColor Green
            Remove-Item $tmpSha -Force -ErrorAction SilentlyContinue
        }

        $tmpExtract = Join-Path $env:TEMP ("counts-extract-" + [guid]::NewGuid().ToString("N"))
        Expand-Archive -Path $tmpZip -DestinationPath $tmpExtract -Force
        $innerDir = Get-ChildItem -Path $tmpExtract -Directory | Select-Object -First 1
        $sourceDir = if ($null -ne $innerDir) { $innerDir.FullName } else { $tmpExtract }

        New-Item -ItemType Directory -Force -Path $AppInstallDir | Out-Null
        Copy-Item -Path (Join-Path $sourceDir "*") -Destination $AppInstallDir -Recurse -Force
        # Allow standard counter users to auto-update Counts without UAC prompts
        & icacls $AppInstallDir /grant "Users:(OI)(CI)M" | Out-Null

        # Create public Desktop shortcut
        $exePath = Join-Path $AppInstallDir "counts.exe"
        if (Test-Path $exePath) {
            $shell = New-Object -ComObject WScript.Shell
            $shortcutPath = Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Counts.lnk"
            $shortcut = $shell.CreateShortcut($shortcutPath)
            $shortcut.TargetPath = $exePath
            $shortcut.WorkingDirectory = $AppInstallDir
            $shortcut.Description = "Counts -- JJ Fruits Wholesale Accounting"
            $shortcut.Save()
            Write-Host "    Installed Counts $($rel.tag_name) to $AppInstallDir (Desktop shortcut created)." -ForegroundColor Green
        }

        Remove-Item $tmpZip, $tmpExtract -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
Write-Host ""
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Counts PostgreSQL Server is READY on this Windows machine" -ForegroundColor Green
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Enter these values in Counts on every counter PC:"
Write-Host "    Host / Server IP : $primaryIp"
Write-Host "    Port             : 5432"
Write-Host "    Database         : $DbName"
Write-Host "    Username         : $DbUser"
if ($generatedDbPass) {
    Write-Host "    Password         : $DbPass   (save this now -- shown once!)" -ForegroundColor Yellow
} else {
    Write-Host "    Password         : (the password you entered)"
}
if ($generatedSuperPass) {
    Write-Host "    postgres pass    : $SuperUserPass   (save this now -- shown once!)" -ForegroundColor Yellow
}
Write-Host ""
Write-Host "  PostgreSQL version : $($pg.Version) ($($pg.ServiceName))"
Write-Host "  Allowed LAN subnet : $LanSubnet"
if (-not $NoBackup) {
    Write-Host ("  Nightly backups    : {0}\ (at {1:D2}:00, keeps {2} days)" -f $BackupDir, $BackupHour, $RetentionDays)
    Write-Host "  Restore command    : `"$($pg.PgRestore)`" -h 127.0.0.1 -U postgres -d $DbName --clean --if-exists `"$BackupDir\${DbName}_YYYY-MM-DD.dump`""
}
if ($DownloadCounts) {
    Write-Host "  Desktop app        : $AppInstallDir\counts.exe"
}
Write-Host ""
Write-Host "  Tip: Give this PC a static DHCP reservation on your router so its"
Write-Host "       IP address ($primaryIp) never changes."
Write-Host "  Tip: Protect the server PC with a small UPS and copy backups off-site."
Write-Host "==================================================================" -ForegroundColor Green
Read-Host "Press Enter to close"
