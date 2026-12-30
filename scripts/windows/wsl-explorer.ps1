# Run only after scripts/test-native-wsl confirms its one imported WSL1 guest.
# The token in its test files is independent of the distribution name.
function Assert-HerdrWslGuest {
    $name = $env:HERDR_TEST_WSL
    if ($env:HERDR_TEST_WSL_EXPLORER -cne '1' -or
        $env:GITHUB_EVENT_NAME -cnotin @('schedule', 'workflow_dispatch') -or
        $name -cnotmatch '^hn-wsl-[0-9a-f]{32}$' -or $env:WSLENV -or
        $env:HC_SESSION -cne "test-clipboard-$($name.Substring(7))" -or
        $env:TEMP -cne $env:TMP -or $env:TEMP -cnotmatch '^[A-Za-z]:\\.+\\hn-wsl-[a-z0-9_-]+$' -or
        $env:HERDR_APP_HOME -cne "$env:TEMP\app" -or $env:HERDR_NATIVE_HOME -cne "$env:TEMP\engine") {
        throw 'Expected the disposable WSL fixture.'
    }
    $guests = @(Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss' |
        Where-Object { $_.GetValue('DistributionName') })
    # Version is the file system's format, 2 for a new WSL1 guest too. WSL2 has
    # LXSS_DISTRO_FLAGS_VM_MODE (0x8) in Flags, see wslservice.idl of microsoft/WSL.
    if ($guests.Count -ne 1 -or $guests[0].GetValue('DistributionName') -cne $name -or
        $null -eq $guests[0].GetValue('Flags') -or $guests[0].GetValue('Flags') -band 8) {
        throw 'Unexpected WSL registration.'
    }
    $location = $guests[0].GetValue('BasePath')
    if ($location.StartsWith('\\?\')) { $location = $location.Substring(4) }
    if ($location.TrimEnd('\') -ine "$env:TEMP\linux") { throw 'Unexpected WSL root.' }
}

function Invoke-HerdrAlpine($Operation, $Token, $Target = '-') {
    Assert-HerdrWslGuest
    $program = @'
[ "$WSL_DISTRO_NAME" = "$1" ] && [ -f /etc/alpine-release ] && [ "$HOME" = /root ] || exit 2
folder="/tmp/hn-desktop-$2"
file="$folder/Shop Чай.txt"
case "$3" in
    create)
        umask 077
        set -C
        mkdir "$folder"
        printf '%s' "$2" > "$file"
        printf first > "$folder/first.txt"
        wslpath -w "$file" || printf 'wslpath exit %s' "$?"
        exit 0 ;;
    clean)
        [ ! -L "$folder" ] && [ ! -L "$file" ] && [ "$(cat "$file")" = "$2" ] || exit 3
        rm "$file" "$folder/first.txt"
        rmdir "$folder"
        exit 0 ;;
    drive) file=$(wslpath -u "$4") ;;
    linux) ;;
    *) exit 4 ;;
esac
[ -f "$file" ] && [ ! -L "$file" ] && [ "$(cat "$file")" = "$2" ] || exit 5
selected=$(wslpath -w "$file")
[ "$selected" = "$4" ] && [ "$(command -v explorer.exe)" = "$(wslpath -u "$5")" ] || exit 6
status=0
option='/select,'
explorer.exe "$option" "$selected" </dev/null >/dev/null 2>&1 || status=$?
printf '%s\n%s\n%s' "$status" "$option" "$selected"
'@
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = "$env:SystemRoot\System32\wsl.exe"
    $start.WorkingDirectory = $env:TEMP
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.Environment.Clear()
    foreach ($key in @('SystemRoot', 'WINDIR', 'TEMP', 'TMP')) {
        $start.Environment[$key] = [Environment]::GetEnvironmentVariable($key)
    }
    $start.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    $start.Environment['WSL_UTF8'] = '1'
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
    foreach ($arg in @('--distribution', $env:HERDR_TEST_WSL, '--cd', '/', '--exec', '/bin/sh',
                       '-eu', '-c', $program.Replace([string][char]13, ''), '--', $env:HERDR_TEST_WSL,
                       $Token, $Operation, $Target, "$env:SystemRoot\explorer.exe")) {
        $start.ArgumentList.Add($arg)
    }
    $p = [Diagnostics.Process]::Start($start)
    try {
        $output = $p.StandardOutput.ReadToEndAsync()
        if (!$p.WaitForExit(15000)) { $p.Kill(); throw "WSL $Operation timed out." }
        if ($p.ExitCode -ne 0) { throw "WSL $Operation failed with status $($p.ExitCode)." }
        if (!$output.Wait(2000)) { throw "WSL $Operation left output open." }
        return $output.Result.TrimEnd([char]13, [char]10)
    } finally { $p.Dispose() }
}

function Test-HerdrWslSelection {
    $token = [Guid]::NewGuid().ToString('N')
    $leaf = 'Shop Чай.txt'
    $name = $env:HERDR_TEST_WSL
    $folders = @("\\wsl.localhost\$name\tmp\hn-desktop-$token", "\\wsl$\$name\tmp\hn-desktop-$token")
    $files = @($folders | ForEach-Object { "$_\$leaf" })
    $target = Invoke-HerdrAlpine create $token
    $drive = $null
    try {
        $mode = 'linux'
        $reason = $null
        if ($target -cmatch '^wslpath exit [0-9]+$') {
            $reason = $target
        } elseif ($files -cnotcontains $target) {
            throw 'Unexpected result from wslpath.'
        } else {
            # No UNC lookup until the server, distro and full path are known.
            try { $marker = [IO.File]::ReadAllText($target) }
            catch {
                $ex = $_.Exception.GetBaseException()
                if ($ex -isnot [IO.IOException] -and $ex -isnot [UnauthorizedAccessException]) { throw }
                $reason = 'Windows read failed with {0} (0x{1:X8})' -f $ex.GetType().Name, $ex.HResult
            }
            if (!$reason -and $marker -cne $token) { throw 'WSL file identity mismatch.' }
        }
        if ($reason) {
            $message = "WI-2 WSL UNC unavailable. $reason. Checking the private DrvFS file instead."
            Write-Host "::warning::$message"
            $message >> $env:GITHUB_STEP_SUMMARY
            $mode = 'drive'
            $drive = (New-Item -ItemType Directory -Path "$env:TEMP\hn-desktop-$token").FullName
            $target = "$drive\$leaf"
            [IO.File]::WriteAllText($target, $token)
            [IO.File]::WriteAllText("$drive\first.txt", 'first')
            $folders = @($drive)
            $files = @($target)
        }
        $status = Invoke-HerdrSelection $folders $files {
            $reply = Invoke-HerdrAlpine $mode $token $target
            $code, $option, $sent = $reply -split '\r?\n', 3
            if ($code -cnotmatch '^[0-9]{1,3}$') { throw 'Missing explorer.exe exit status.' }
            & "$env:TEMP\wsl-explorer.exe" $target $option $sent $code
            if ($LASTEXITCODE -ne 0) { throw 'Explorer dispatch did not match the Linux window.' }
            Write-Host "WI-2 WSL $mode wslpath -w verified. explorer.exe exited with status $code."
            return [int]$code
        }
        if ($null -eq $status -or $status -notin @(0, 1)) { throw 'Unexpected explorer.exe result.' }
        "WI-2 WSL $mode selection verified by Explorer. Process status $status." >> $env:GITHUB_STEP_SUMMARY
    } finally {
        if ($drive) {
            [IO.File]::Delete("$drive\$leaf")
            [IO.File]::Delete("$drive\first.txt")
            [IO.Directory]::Delete($drive)
        }
        $null = Invoke-HerdrAlpine clean $token
    }
}
