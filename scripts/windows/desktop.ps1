# Sourced only by the explicit GitHub-hosted tests in test-native-windows.ps1.
# An absent shell must skip WI-2 without disabling the private desktop in WI-8.
function Get-HerdrEmptyShell {
    if (-not (Test-HerdrHostedDesktop)) { return }
    if (-not ('HerdrTest.Desktop' -as [type])) {
        Add-Type -Namespace HerdrTest -Name Desktop -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern System.IntPtr GetShellWindow();
'@
    }
    # Never start the shell on a machine without one.
    if ([HerdrTest.Desktop]::GetShellWindow() -eq [IntPtr]::Zero) { return }
    $shell = New-Object -ComObject Shell.Application
    if ($shell.Windows().Count -eq 0) { return $shell }
}

function Write-HerdrDesktopAvailability {
    $interactive = Test-HerdrHostedDesktop
    $shell = $false
    if ($interactive) {
        try { $shell = $null -ne (Get-HerdrEmptyShell) }
        catch { $shell = $false }
    }
    "interactive=$($interactive.ToString().ToLowerInvariant())" >> $env:GITHUB_OUTPUT
    "shell=$($shell.ToString().ToLowerInvariant())" >> $env:GITHUB_OUTPUT
    Write-Host "Interactive session: $interactive. Explorer available with no open folders: $shell."
    if (!$shell) {
        $reason = if (!$interactive) { 'WI-2 and WI-8 skipped because the runner has no interactive desktop.' }
                  else { 'WI-2 skipped because an empty Explorer shell is unavailable.' }
        Write-Host "::warning::$reason"
        $reason >> $env:GITHUB_STEP_SUMMARY
    }
}

# The runner started with no open folders. Only use the single new window
# while it points to this fixture. Never switch focus or send global keys.
function Get-HerdrFixtureWindow($Shell, $Folder) {
    try {
        $list = $Shell.Windows()
        if ($list.Count -ne 1) { return }
        $view = $list.Item(0)
        if ($Folder -icontains $view.Document.Folder.Self.Path) { return $view }
    } catch [Runtime.InteropServices.COMException] {
        # A newly registered view can still be navigating.
        return
    }
}

function Test-HerdrExplorerSelection {
    $token = [Guid]::NewGuid().ToString('N')
    $root = Join-Path $env:RUNNER_TEMP "hn-desktop-$token"
    $folder = Join-Path $root 'Shop Чай'
    $file = Join-Path $folder 'item, two.txt'
    $other = Join-Path $folder 'first.txt'
    $previous = $env:HERDR_NATIVE_EXPLORER_TEST
    New-Item -ItemType Directory -Path $root | Out-Null
    try {
        New-Item -ItemType Directory -Path $folder | Out-Null
        [IO.File]::WriteAllText($file, $token)
        [IO.File]::WriteAllText($other, 'first')
        $env:HERDR_NATIVE_EXPLORER_TEST = $token
        $case = 'platform::tests::explorer_selects_the_private_hosted_fixture'
        $options = @('--config', 'profile.dev.package."*".opt-level=0',
                     '--config', 'profile.dev.package.herdr-shell.opt-level=0')
        Invoke-HerdrSelection $folder $file {
            $result = & cargo test --locked -p gpui-pre-windows --lib @options -- --color never --ignored --exact $case
            $result | Write-Host
            if ($LASTEXITCODE -ne 0 -or $result -cnotcontains "test $case ... ok") {
                throw 'The GPUI file reveal test did not complete.'
            }
        }
    } finally {
        $env:HERDR_NATIVE_EXPLORER_TEST = $previous
        [IO.File]::Delete($file)
        [IO.File]::Delete($other)
        if ([IO.Directory]::Exists($folder)) { [IO.Directory]::Delete($folder) }
        [IO.Directory]::Delete($root)
    }
}

function Invoke-HerdrSelection([string[]]$Folders, [string[]]$Files, [scriptblock]$Reveal) {
    $shell = Get-HerdrEmptyShell
    if (!$shell) { throw 'WI-2 requires an empty, interactive Explorer shell.' }
    $handle = $null
    $view = $null
    try {
        & $Reveal
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            if ($shell.Windows().Count -gt 1) { throw 'A second Explorer window appeared.' }
            $current = Get-HerdrFixtureWindow $shell $Folders
            if ($null -ne $current) {
                $view = $current
                if ($null -eq $handle) { $handle = $view.HWND }
                if (!$handle -or $view.HWND -ne $handle) { throw 'Explorer changed windows.' }
                $selected = $view.Document.SelectedItems()
                if ($selected.Count -eq 1 -and $Files -icontains $selected.Item(0).Path) {
                    Write-Host 'WI-2 verified the single requested file in the Explorer selection.'
                    return
                }
            }
            Start-Sleep -Milliseconds 100
        } while ($timer.Elapsed.TotalSeconds -lt 12)
        # Print it: a failed clean-up below would replace this error.
        $seen = @($shell.Windows() | ForEach-Object { $_.LocationURL }) -join ', '
        Write-Host "::warning::Explorer did not select the one requested file. It shows: $seen"
        throw 'Explorer did not select the one requested file.'
    } finally {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        while ($null -eq $view -and $shell.Windows().Count -eq 1 -and $timer.Elapsed.TotalSeconds -lt 3) {
            $view = Get-HerdrFixtureWindow $shell $Folders
            if ($null -eq $view) {
                Start-Sleep -Milliseconds 100
            }
        }
        if ($null -ne $view -and $Folders -icontains $view.Document.Folder.Self.Path -and
            ($null -eq $handle -or $view.HWND -eq $handle)) {
            $view.Quit()
            $timer = [Diagnostics.Stopwatch]::StartNew()
            while ($shell.Windows().Count -gt 0 -and $timer.Elapsed.TotalSeconds -lt 5) {
                Start-Sleep -Milliseconds 100
            }
        }
        if ($shell.Windows().Count -ne 0) { throw 'Explorer did not close the test window.' }
    }
}
