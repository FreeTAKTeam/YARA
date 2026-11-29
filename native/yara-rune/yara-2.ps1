# YARA 2.0 (alpha) on Windows: the native client on your YARA profile. Started by yara-2.cmd.
#
# - If YARA is already running (its daemon answers on 127.0.0.1:9337), the native window opens on it,
#   beside the YARA 1.x window: both show the same messages.
# - Otherwise this starts the bundled daemon on your profile exactly as YARA 1.x's launcher does on
#   Windows, opens the native window beside it (its splash waits for the daemon), and stops the
#   daemon when the window closes. "Restart Now" in the window (exit code 75) starts both again,
#   on the identity profile chosen in "Manage identities".
#
# First start (no profile yet), as YARA 1.x's first launch does: if exactly one MeshChat profile is
# found, its identity and message history are imported; otherwise a new identity is made. The new
# profile connects to YARA's default R3AKT backbone server. An existing YARA profile is never changed.
# YARA_MESHCHAT_IDENTITY picks the MeshChat identity file to import; YARA_IMPORT_MESHCHAT=0 skips the import.
# RUST_POC_STATE_DIR and RUST_POC_BIND choose another profile folder and port, as for YARA 1.x.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
function Fail($msg) { [System.Windows.Forms.MessageBox]::Show($msg, 'YARA 2') | Out-Null; exit 1 }

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = if ($env:RUST_POC_STATE_DIR) { $env:RUST_POC_STATE_DIR } else { Join-Path $HOME '.yara' }
$bind = if ($env:RUST_POC_BIND) { $env:RUST_POC_BIND } else { '127.0.0.1:9337' }
$hostName, $port = $bind -split ':'
function Up {
    try { $c = [Net.Sockets.TcpClient]::new(); $c.Connect($hostName, [int]$port); $c.Close(); $true } catch { $false }
}
$native = Join-Path $here 'yara-rune.exe'
function Q($s) { '"' + $s + '"' }

if (Up) {
    Start-Process $native -ArgumentList '--daemon', $bind -Wait
    exit 0
}

# Each pass starts the daemon and the window once; "Restart Now" starts another.
while ($true) {
    # The selected identity profile, as YARA 1.x's identity manager records it.
    $active = 'default'
    $registry = Join-Path $root 'identity-profiles.json'
    if (Test-Path $registry) { $active = (Get-Content $registry -Raw | ConvertFrom-Json).active }
    if ($active -notmatch '^(default|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$') { Fail "YARA's identity profile list is invalid: $registry" }
    $dir = if ($active -eq 'default') { $root } else { Join-Path $root "profiles\$active" }
    if ($active -ne 'default') {
        foreach ($f in 'identity', 'managed-config.toml') {
            if (-not (Test-Path (Join-Path $dir $f))) { Fail "The selected YARA profile in $dir is missing $f. Restore it, or choose another identity in YARA 1.x." }
        }
    }
    function Say($msg) { [System.Windows.Forms.MessageBox]::Show($msg, 'YARA 2') | Out-Null }
    # Without a BOM, which Windows PowerShell's Set-Content adds and the daemon's TOML reader rejects.
    function WriteText($path, $text) { [IO.File]::WriteAllText($path, $text, [Text.UTF8Encoding]::new($false)) }
    $identity = Join-Path $dir 'identity'

    # First start: bring a MeshChat identity and its history in, as YARA 1.x offers to on its first launch.
    if (-not (Test-Path $identity) -and $env:YARA_IMPORT_MESHCHAT -ne '0') {
        $sources = @(if ($env:YARA_MESHCHAT_IDENTITY) { $env:YARA_MESHCHAT_IDENTITY } else {
            foreach ($d in '.reticulum-meshchat', 'storage', '.reticulum', '.reticulum\storage') {
                $f = Join-Path (Join-Path $HOME $d) 'identity'
                if (Test-Path $f -PathType Leaf) { $f }
            }
        })
        if ($sources.Count -gt 1) {
            Fail "Several MeshChat profiles were found ($($sources -join ', ')). Start YARA 2 with YARA_MESHCHAT_IDENTITY set to the identity file to import, or YARA_IMPORT_MESHCHAT=0 to start with a new identity."
        }
        if ($sources.Count -eq 1) {
            $src = $sources[0]
            if (-not (Test-Path $src -PathType Leaf) -or (Get-Item $src).Length -ne 64) { Fail "Invalid MeshChat identity: $src. Expected a 64-byte private identity file." }
            New-Item -ItemType Directory -Force $dir | Out-Null
            Copy-Item $src $identity
            # Close MeshChat first: its files are only read, never changed; history already present is skipped.
            $ErrorActionPreference = 'Continue'
            $summary = (& (Join-Path $here 'meshchat-import.exe') --source-identity $src --identity $identity --db (Join-Path $dir 'reticulum.db') 2>&1 | Out-String).Trim()
            $code = $LASTEXITCODE
            $ErrorActionPreference = 'Stop'
            if ($code -ne 0) {
                Remove-Item $identity -Force
                Fail "Importing the MeshChat profile from $src failed: $summary"
            }
            try { $parsed = $summary | ConvertFrom-Json } catch { $parsed = $summary }
            WriteText (Join-Path $dir 'meshchat-import.json') (@{ status = 'imported'; source = $src; summary = $parsed } | ConvertTo-Json -Depth 10 -Compress)
            $count = if ($parsed.imported -ne $null) { $parsed.imported } else { 'its' }
            Say "Imported your MeshChat identity from $src with $count messages. MeshChat's files are unchanged."
        }
    }

    # First start: the network settings YARA 1.x gives a new profile (its default R3AKT backbone server).
    $config = Join-Path $dir 'managed-config.toml'
    if (-not (Test-Path $config)) {
        New-Item -ItemType Directory -Force $dir | Out-Null
        WriteText $config "display_name = `"YARA`"`n`n[[interfaces]]`ntype = `"BackboneClientInterface`"`nenabled = true`nname = `"R3AKT Server`"`ntarget_host = `"134.122.46.48`"`ntarget_port = 37428`n"
        if (-not (Test-Path $identity)) { Say "Created your YARA profile with a new identity in $dir." }
    }

    $daemonArgs = @('--db', (Q (Join-Path $dir 'reticulum.db')), '--identity', (Q $identity), '--config', (Q $config),
        '--rpc', '127.0.0.1:0', '--meshchat-bind', $bind, '--meshchat-assets', (Q (Join-Path $here 'public')))
    $daemon = Start-Process (Join-Path $here 'reticulumd.exe') -ArgumentList $daemonArgs -WindowStyle Hidden -PassThru
    try {
        # The window shows its splash while the daemon starts; a daemon that stops first closes it.
        $client = Start-Process $native -ArgumentList '--daemon', $bind, '--managed' -PassThru
        $null = $client.Handle # keeps the exit code readable after the process ends
        # As long as the daemon needs: restoring a large path table can take well over 15 s (issue #7).
        while (-not (Up) -and -not $client.HasExited) {
            if ($daemon.HasExited) {
                if (-not $client.HasExited) { Stop-Process -Id $client.Id -Force }
                Fail "The daemon stopped while starting (exit $($daemon.ExitCode))."
            }
            Start-Sleep -Milliseconds 100
        }
        $client.WaitForExit()
        $code = $client.ExitCode
    }
    finally {
        if (-not $daemon.HasExited) { Stop-Process -Id $daemon.Id -Force; $daemon.WaitForExit() }
    }
    # "Restart Now" (exit code 75): start the daemon and the window again, on the chosen profile.
    if ($code -ne 75) { exit $code }
}
