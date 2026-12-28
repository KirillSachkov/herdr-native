# Test a built Native window in a disposable Windows profile. With -Window
# this also requires the real sibling engine and a desktop capable of GPUI.
param(
    [string]$Binary = (Join-Path $PSScriptRoot '..\target\debug\herdr-app.exe'),
    [string]$Engine,
    [switch]$Window
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this test on Windows.' }

function Start-HerdrNativeProbe($Program, $Arguments, $AppDirectory) {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Program
    $start.Arguments = $Arguments
    $start.WorkingDirectory = $scratch
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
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
    $environment['HERDR_NATIVE_HOME'] = "$scratch\engine"
    $environment['HERDR_KIT_STATE'] = "$scratch\state"
    $environment['HERDR_NATIVE_DEFER_PROBES'] = '1'
    $environment['HERDR_NATIVE_DRAWN'] = '1'
    $environment['HERDR_NATIVE_BACKGROUND'] = '1'
    $environment['HC_SESSION'] = "test-$nonce"
    $process = [Diagnostics.Process]::Start($start)
    [pscustomobject]@{
        Process = $process
        Output = $process.StandardOutput.ReadToEndAsync()
        Errors = $process.StandardError.ReadToEndAsync()
    }
}

function Complete-HerdrNativeProbe($Run, $Expected = 0) {
    $process = $Run.Process
    try {
        if (-not $process.WaitForExit(20000)) {
            $process.Kill()
            $process.WaitForExit()
            throw 'Native command timed out.'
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

function Test-HerdrNativeWindow($Mode) {
    [IO.File]::WriteAllText("$app\settings.json", (@{appearance=$Mode} | ConvertTo-Json))
    $run = Start-HerdrNativeProbe $windowExe '--native' $app
    $process = $run.Process
    try {
        $limit = [DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 100
            $process.Refresh()
        } while (-not $process.HasExited -and [DateTime]::UtcNow -lt $limit -and
                 ($process.MainWindowHandle -eq 0 -or -not (Test-Path -LiteralPath "$scratch\engine\journal.db")))
        if (-not $process.HasExited) {
            # The drawing counter is reported once a second.
            Start-Sleep -Milliseconds 1500
            if (-not $process.CloseMainWindow()) { throw "No Native $Mode window to close." }
        }
        try { $log = Complete-HerdrNativeProbe $run }
        finally { $process = $null }
        if ($log -notmatch "native theme $Mode" -or $log -notmatch 'drawn [1-9]' -or
            $log -notmatch 'native engine connected') {
            throw "The $Mode window did not draw and connect to the engine. $log"
        }
    } finally {
        if ($process) {
            if (-not $process.HasExited) {
                $process.Kill()
                $process.WaitForExit()
            }
            $process.Dispose()
        }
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
}

$source = (Resolve-Path -LiteralPath $Binary).Path
if ($Window -and -not $Engine) { $Engine = Join-Path (Split-Path $source) 'herdr-native-engine.exe' }
if ($Engine) { $Engine = (Resolve-Path -LiteralPath $Engine).Path }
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
    foreach ($directory in @('bin', 'config\herdr-app', 'source', 'Shop tools', 'Local', 'Roaming')) {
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
    if ($Window) {
        foreach ($mode in @('light', 'dark')) { Test-HerdrNativeWindow $mode }
        Write-Host 'Native Windows GPUI and engine startup passed in both themes.'
    }
} finally {
    Remove-Item -LiteralPath $scratch -Recurse -Force
}
