# YARA 2.0 (alpha) on Windows: the native client on your YARA profile. Started by yara-2.cmd.
#
# - If YARA is already running (its daemon answers on 127.0.0.1:9337), the native window opens on it,
#   beside the YARA 1.x window: both show the same messages.
# - Otherwise this starts the bundled daemon on your profile exactly as YARA 1.x's launcher does on
#   Windows, opens the native window, and stops the daemon when the window closes.
#
# Your profile must already exist: run YARA 1.x once to create it (or to import from MeshChat).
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

# The selected identity profile, as YARA 1.x's identity manager records it.
$active = 'default'
$registry = Join-Path $root 'identity-profiles.json'
if (Test-Path $registry) { $active = (Get-Content $registry -Raw | ConvertFrom-Json).active }
if ($active -notmatch '^(default|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$') { Fail "YARA's identity profile list is invalid: $registry" }
$dir = if ($active -eq 'default') { $root } else { Join-Path $root "profiles\$active" }
foreach ($f in 'identity', 'managed-config.toml') {
    if (-not (Test-Path (Join-Path $dir $f))) { Fail "No YARA profile in $dir (missing $f). Run YARA 1.x once to create it, then start YARA 2 again." }
}

$daemonArgs = @('--db', (Q (Join-Path $dir 'reticulum.db')), '--identity', (Q (Join-Path $dir 'identity')), '--config', (Q (Join-Path $dir 'managed-config.toml')),
    '--rpc', '127.0.0.1:0', '--meshchat-bind', $bind, '--meshchat-assets', (Q (Join-Path $here 'public')))
$daemon = Start-Process (Join-Path $here 'reticulumd.exe') -ArgumentList $daemonArgs -WindowStyle Hidden -PassThru
try {
    for ($i = 0; $i -lt 150 -and -not (Up); $i++) {
        if ($daemon.HasExited) { Fail "The daemon stopped while starting (exit $($daemon.ExitCode))." }
        Start-Sleep -Milliseconds 100
    }
    if (-not (Up)) { Fail "The daemon did not answer on $bind." }
    Start-Process $native -ArgumentList '--daemon', $bind -Wait
}
finally {
    if (-not $daemon.HasExited) { Stop-Process -Id $daemon.Id -Force }
}
