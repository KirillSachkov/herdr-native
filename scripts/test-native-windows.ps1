# Test a built Native window in a disposable Windows profile. Only an
# interactive GitHub-hosted desktop opts in to -Window automatically.
param(
    [string]$Binary = (Join-Path $PSScriptRoot '..\target\debug\herdr-app.exe'),
    [string]$Engine,
    [switch]$Window,
    [switch]$CheckHostedDesktop,
    [switch]$HostedExplorer,
    [switch]$HostedWslExplorer
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this test on Windows.' }

function Test-HerdrHostedDesktop {
    if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
        $env:RUNNER_OS -cne 'Windows' -or -not [Environment]::UserInteractive) { return $false }
    $current = [Diagnostics.Process]::GetCurrentProcess()
    try { return $current.SessionId -gt 0 }
    finally { $current.Dispose() }
}

if ($CheckHostedDesktop -or $HostedExplorer -or $HostedWslExplorer) {
    if (@($CheckHostedDesktop, $HostedExplorer, $HostedWslExplorer).Where({ $_ }).Count -ne 1) {
        throw 'Choose exactly one hosted probe.'
    }
    if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
        $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or !$env:RUNNER_TEMP) {
        throw 'Only the disposable Windows x64 GitHub runner can run this probe.'
    }
    . (Join-Path $PSScriptRoot 'windows/desktop.ps1')
    if ($CheckHostedDesktop) { Write-HerdrDesktopAvailability; return }
    if (!(Test-HerdrHostedDesktop)) { throw 'WI-2 requires an interactive desktop.' }
    $gate = [Threading.Mutex]::new($false, 'Local\Herdr-Native-WI-2')
    try {
        if (!$gate.WaitOne(0)) { throw 'An Explorer selection test is already running.' }
        try {
            if ($HostedWslExplorer) {
                . (Join-Path $PSScriptRoot 'windows/wsl-explorer.ps1')
                Test-HerdrWslSelection
            } else { Test-HerdrExplorerSelection }
        } finally { $gate.ReleaseMutex() }
    } finally { $gate.Dispose() }
    return
}

$hostedDesktop = $Engine -and (Test-HerdrHostedDesktop)

function Start-HerdrNativeProbe($Program, $Arguments, $AppDirectory, $EngineDirectory = "$scratch\engine") {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Program
    $start.Arguments = $Arguments
    $start.WorkingDirectory = $scratch
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardErrorEncoding = [Text.UTF8Encoding]::new($false)
    $environment = $start.EnvironmentVariables
    $environment.Clear()
    $environment['SystemRoot'] = $env:SystemRoot
    $environment['WINDIR'] = $env:SystemRoot
    $environment['PATH'] = "$env:SystemRoot\System32"
    $environment['TEMP'] = $scratch
    $environment['TMP'] = $scratch
    $environment['HOME'] = $scratch
    $environment['USERPROFILE'] = $scratch
    $environment['APPDATA'] = "$scratch\Roaming"
    $environment['LOCALAPPDATA'] = "$scratch\Local"
    $environment['XDG_CONFIG_HOME'] = "$scratch\config"
    $environment['XDG_STATE_HOME'] = "$scratch\state"
    $environment['HERDR_APP_HOME'] = $AppDirectory
    $environment['HERDR_NATIVE_HOME'] = $EngineDirectory
    $environment['HERDR_KIT_STATE'] = "$scratch\state"
    $environment['STAND_IN_HOME'] = "$scratch\agents"
    $environment['CLAUDE_CONFIG_DIR'] = "$scratch\agents\claude"
    $environment['CODEX_HOME'] = "$scratch\agents\codex"
    $environment['HERDR_NATIVE_DEFER_PROBES'] = '1'
    $environment['HERDR_NATIVE_DRAWN'] = '1'
    $environment['HERDR_NATIVE_BACKGROUND'] = '1'
    $environment['HC_SESSION'] = "test-$nonce"
    if ($hostedDesktop) { $environment['GPUI_DISABLE_DIRECT_COMPOSITION'] = '1' }
    if ($observePhone -and $Arguments -ceq '--native') { $environment['HERDR_NATIVE_PHONE_TEST'] = '1' }
    $process = [Diagnostics.Process]::Start($start)
    [pscustomobject]@{
        Process = $process
        Output = $process.StandardOutput.ReadToEndAsync()
        Errors = $process.StandardError.ReadToEndAsync()
    }
}

function Complete-HerdrNativeProbe($Run, $Expected = 0, [switch]$StopEngine) {
    $process = $Run.Process
    try {
        try {
            if (-not $process.WaitForExit(20000)) {
                $process.Kill()
                $process.WaitForExit()
                throw 'Native command timed out.'
            }
        } finally {
            # The engine outlives the window. An inherited handle can keep
            # its diagnostics pipe open until this private engine exits too.
            if ($StopEngine) { Stop-HerdrScratchEngine }
        }
        if (-not $Run.Errors.Wait(5000)) { throw 'A child kept the diagnostics pipe open.' }
        $errors = $Run.Errors.GetAwaiter().GetResult()
        if ($process.ExitCode -ne $Expected) {
            throw "Unexpected exit $($process.ExitCode). $errors"
        }
        return $errors
    } finally {
        $process.Dispose()
    }
}

function Stop-HerdrScratchEngine {
    try {
        $stop = Start-HerdrNativeProbe $engineExe 'stop' $app
        $null = Complete-HerdrNativeProbe $stop
    } finally {
        # The acknowledgement can precede process exit. Only our private
        # copy can keep this particular executable busy.
        foreach ($child in (Get-Process -Name 'herdr-native-engine' -ErrorAction SilentlyContinue)) {
            if ($child.Path -eq $engineExe -and -not $child.WaitForExit(5000)) {
                $child.Kill()
                $child.WaitForExit()
                throw 'The scratch engine did not shut down normally.'
            }
        }
    }
}

function Test-HerdrNativeWslSelection {
    # Never select or enter a real distribution. The check is always for a
    # different machine, so the engine must reject it before running wsl.exe.
    $directory = Join-Path $scratch 'Choice profile'
    $state = Join-Path $scratch 'Choice state'
    $settings = Join-Path $directory 'settings.json'
    $marker = Join-Path $state 'wsl-distribution'
    New-Item -ItemType Directory -Path $directory | Out-Null
    $selected = "Shop $name $nonce"
    $other = "Site $name $nonce"
    $check = 'wsl --check "' + $other + '"'
    $message = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe $check $directory $state) 1
    if (-not $message.Contains("uses Windows, but this is $other") -or
        -not $message.Contains('herdr-native.ps1 wsl "' + $other + '"') -or
        (Test-Path -LiteralPath $marker)) { throw 'WSL check changed a Windows profile or lost the requested name.' }

    $utf8 = [Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText($settings, (@{wsl=$selected} | ConvertTo-Json), $utf8)
    $message = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe 'wsl --windows' $directory $state) 1
    if (-not $message.Contains("settings.json selects $selected") -or
        (Test-Path -LiteralPath $marker)) { throw 'A conflicting WSL setting was ignored.' }
    [IO.File]::Delete($settings)

    # This one-off process has exited. Reuse its empty private file so the
    # synthetic selection keeps the engine's owner SID and ACL even in CI.
    [IO.File]::Move((Join-Path $state 'engine.lock'), $marker)
    [IO.File]::WriteAllText($marker, $selected, $utf8)
    $message = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe $check $directory $state) 1
    if (-not $message.Contains("uses $selected, but this is $other") -or
        -not $message.Contains('herdr-native.ps1 wsl "' + $other + '"') -or
        [IO.File]::ReadAllText($marker) -cne $selected) { throw 'WSL check lost the selection or the recovery command.' }

    $projects = Join-Path $state 'first-projects.json'
    [IO.File]::Copy((Join-Path $scratch 'engine\first-projects.json'), $projects)
    $message = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe 'wsl --windows' $directory $state) 1
    if (-not $message.Contains('already has chats or projects') -or
        [IO.File]::ReadAllText($marker) -cne $selected) { throw 'The machine changed under an imported project.' }
    [IO.File]::Delete($projects)
    $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe 'wsl --windows' $directory $state)
    if (Test-Path -LiteralPath $marker) { throw 'Empty profile kept the WSL selection.' }
    Write-Host 'WSL selection, conflicting names and return to Windows passed without entering WSL.'
}

function Wait-HerdrPhoneTheme($Path, $Offset, $Mode, $Clock, $Limit) {
    # Inspect only fresh lines from this engine. Never print its log.
    while ($Clock.ElapsedMilliseconds -lt $Limit) {
        if (Test-Path -LiteralPath $Path) {
            $file = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
            try {
                $null = $file.Seek($Offset, 'Begin')
                $reader = [IO.StreamReader]::new($file)
                try { $lines = $reader.ReadToEnd() }
                finally { $reader.Dispose() }
            } finally { $file.Dispose() }
            if ($lines -cmatch "(?m)^native test phone $Mode\r?$" -and $Clock.ElapsedMilliseconds -lt $Limit) {
                return $Clock.ElapsedMilliseconds
            }
        }
        Start-Sleep -Milliseconds 20
    }
    throw "The engine did not receive the $Mode phone palette within $Limit ms."
}

function Test-HerdrPhoneTheme($Mode, $Path, $Offset) {
    # The window sends its first palette once connected. Change appearance
    # only in that running window's scratch profile, never at the OS level.
    $null = Wait-HerdrPhoneTheme $Path $Offset $Mode ([Diagnostics.Stopwatch]::StartNew()) 5000
    $other = if ($Mode -eq 'light') { 'dark' } else { 'light' }
    foreach ($next in @($other, $Mode)) {
        $pending = Join-Path $app 'next.json'
        [IO.File]::WriteAllText($pending, (@{appearance=$next} | ConvertTo-Json))
        $offset = (Get-Item -LiteralPath $Path).Length
        $clock = [Diagnostics.Stopwatch]::StartNew()
        [IO.File]::Replace($pending, (Join-Path $app 'settings.json'), (Join-Path $scratch "old-$Mode-$next.json"))
        $elapsed = Wait-HerdrPhoneTheme $Path $offset $next $clock 2000
        Write-Host "Windows profile to engine phone palette $next in $elapsed ms."
    }
}

function Test-HerdrNativeWindow($Mode) {
    [IO.File]::WriteAllText("$app\settings.json", (@{appearance=$Mode} | ConvertTo-Json))
    $path = Join-Path $scratch 'engine\engine.log'
    $offset = if (Test-Path -LiteralPath $path) { (Get-Item -LiteralPath $path).Length } else { 0 }
    $run = Start-HerdrNativeProbe $windowExe '--native' $app
    $process = $run.Process
    try {
        $limit = [DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 100
            $process.Refresh()
        } while (-not $process.HasExited -and [DateTime]::UtcNow -lt $limit -and
                 ($process.MainWindowHandle -eq 0 -or -not (Test-Path -LiteralPath "$scratch\engine\journal.db")))
        $visible = -not $process.HasExited -and $process.MainWindowHandle -ne 0
        if ($visible) {
            # The drawing counter is reported once a second.
            Start-Sleep -Milliseconds 2000
            if ($observePhone) { Test-HerdrPhoneTheme $Mode $path $offset }
            if (-not $process.CloseMainWindow()) { throw "No Native $Mode window to close." }
        } elseif (-not $process.HasExited) {
            throw "Timed out waiting for a visible Native $Mode window."
        }
        try { $log = Complete-HerdrNativeProbe $run -StopEngine }
        finally { $process = $null }
        if (-not $visible -or $log -notmatch "native theme $Mode" -or $log -notmatch 'drawn [1-9]' -or
            $log -notmatch 'native engine connected') {
            throw "The $Mode window did not draw and connect to the engine. $log"
        }
        Write-Host "Native Windows GPUI window $Mode opened, drew and connected to its engine."
    } finally {
        if ($process) {
            if (-not $process.HasExited) {
                $process.Kill()
                $process.WaitForExit()
            }
            $process.Dispose()
            Stop-HerdrScratchEngine
        }
    }
}

$source = (Resolve-Path -LiteralPath $Binary).Path
if ($Window -and -not $Engine) { $Engine = Join-Path (Split-Path $source) 'herdr-native-engine.exe' }
if ($Engine) { $Engine = (Resolve-Path -LiteralPath $Engine).Path }
$observePhone = $hostedDesktop -and (Split-Path (Split-Path $Engine) -Leaf) -ceq 'debug'
$wireSource = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\crates\talk\src\wire.rs'))
if ($wireSource -notmatch 'pub const VERSION: u32 = (\d+);') { throw 'Missing wire version.' }
$wire = [int]$Matches[1]
$nonce = [guid]::NewGuid().ToString('N').Substring(0, 12)
# Keep the script ASCII for Windows PowerShell, but exercise a Cyrillic name.
$name = -join ([char[]]@(0x427, 0x430, 0x439))
$scratch = Join-Path ([IO.Path]::GetTempPath()) "hn $name $nonce"
$app = "$scratch\profile"
$windowExe = "$scratch\bin\window.exe"
$engineExe = "$scratch\bin\herdr-native-engine.exe"
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    foreach ($directory in @('bin', 'config\herdr-app', 'source', 'Shop tools', 'Local', 'Roaming', 'agents')) {
        New-Item -ItemType Directory -Path (Join-Path $scratch $directory) | Out-Null
    }
    Copy-Item -LiteralPath $source -Destination $windowExe
    if ($Engine) {
        Copy-Item -LiteralPath $Engine -Destination $engineExe
        $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $engineExe "--check $wire" $app)
    }
    $ordinary = "$scratch\config\herdr-app"
    $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $windowExe "--native --check $wire" $ordinary) 1
    if (Get-ChildItem -LiteralPath $ordinary -Force) { throw 'The ordinary profile changed.' }
    $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $windowExe "--native --check $($wire+1)" $app) 1
    if (Test-Path -LiteralPath "$app\layouts\kit.json") { throw 'The wrong wire version was accepted.' }
    $project = "$scratch\Shop tools"
    $slash = $project.Replace('\', '/')
    $shared = @{'kit.projects'=@($project, $slash); 'kit.project'=$project; 'kit.draft'='private'}
    [IO.File]::WriteAllText("$scratch\source\shared.json", ($shared | ConvertTo-Json))
    [IO.File]::WriteAllText("$scratch\source\keys.json", '{"layout:kit":{"cmd-n":"kit.new","ctrl-shift-n":null,"f7":"kit.file"}}')
    $import = '--native --import-projects "' + "$scratch\source" + '"'
    $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $windowExe $import $app)
    $null = Complete-HerdrNativeProbe (Start-HerdrNativeProbe $windowExe "--native --check $wire" $app)
    if (-not (Test-Path -LiteralPath "$app\layouts\kit.json")) { throw 'Missing Native layout.' }
    $list = [IO.File]::ReadAllText("$scratch\engine\first-projects.json") | ConvertFrom-Json
    $prefs = [IO.File]::ReadAllText("$app\shared.json") | ConvertFrom-Json
    if ($list.added.Count -ne 1 -or $list.added[0] -cne $slash -or
        $prefs.'kit.project' -cne $slash -or $prefs.'kit.draft') { throw 'Unexpected imported projects.' }
    $keys = ([IO.File]::ReadAllText("$app\keys.json") | ConvertFrom-Json).'layout:kit'
    if ($keys.'cmd-n' -or 'ctrl-shift-n' -notin $keys.PSObject.Properties.Name -or
        $null -ne $keys.'ctrl-shift-n' -or $keys.f7 -ne 'kit.file') { throw 'Unexpected Windows keys.' }
    Write-Host "Native Windows profile, projects, wire $wire and shortcuts passed."
    if ($Engine) { Test-HerdrNativeWslSelection }
    if ($Window -or $hostedDesktop) {
        foreach ($mode in @('light', 'dark')) { Test-HerdrNativeWindow $mode }
        Write-Host 'Native Windows GPUI and engine startup passed in both themes.'
    }
} finally {
    Remove-Item -LiteralPath $scratch -Recurse -Force
}
