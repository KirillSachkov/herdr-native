//! Windows and WSL. Fixed PowerShell programs read names as data, and the
//! clipboard receives either a file-drop list or the bytes of a single image.
use super::platform::{self, Handler, Target};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn powershell(script: &str, data: &[u8]) -> io::Result<Vec<u8>> {
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = child
        .stdin
        .take()
        .ok_or(io::ErrorKind::BrokenPipe)?
        .write_all(data);
    let output = child.wait_with_output()?;
    result?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(io::Error::other(output.status.to_string()))
    }
}

pub fn local(path: &Path) -> io::Result<PathBuf> {
    if cfg!(windows)
        || path.to_str().is_some_and(|p| {
            p.starts_with(r"\\") || matches!(p.as_bytes(), [_, b':', b'\\' | b'/', ..])
        })
    {
        return Ok(path.to_owned());
    }
    let output = Command::new("wslpath").arg("-w").arg(path).output()?;
    if !output.status.success() {
        return Err(io::Error::other(output.status.to_string()));
    }
    let path = std::str::from_utf8(&output.stdout)
        .map_err(io::Error::other)?
        .trim_end_matches(['\r', '\n']);
    if path.is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(path.into())
}

pub fn browsers() -> io::Result<Vec<Handler>> {
    let data = powershell(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$id = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice' -ErrorAction SilentlyContinue).ProgId
$rows = foreach ($hive in 'HKCU:', 'HKLM:') {
  foreach ($reg in Get-ChildItem "$hive\Software\Clients\StartMenuInternet" -ErrorAction SilentlyContinue) {
    $cmd = $reg.OpenSubKey('shell\open\command')
    if (-not $cmd) { continue }
    $line = [Environment]::ExpandEnvironmentVariables($cmd.GetValue(''))
    if ($line -notmatch '^\s*"?(.+?\.exe)"?(?:\s|$)') { continue }
    $path = $Matches[1]
    if (-not [IO.Path]::IsPathRooted($path) -or -not [IO.File]::Exists($path)) { continue }
    $assoc = $reg.OpenSubKey('Capabilities\URLAssociations')
    [pscustomobject]@{ name=[string]$reg.GetValue(''); path=$path; first=[bool]($id -and $assoc -and $assoc.GetValue('https') -eq $id) }
  }
}
ConvertTo-Json -Compress -InputObject @($rows)
"#,
        &[],
    )?;
    #[derive(serde::Deserialize)]
    struct App {
        name: String,
        path: PathBuf,
        first: bool,
    }
    let items: Vec<App> = serde_json::from_slice(&data)?;
    Ok(items
        .into_iter()
        .map(|a| Handler {
            name: a.name,
            path: a.path,
            default: a.first,
        })
        .collect())
}

pub fn choose(file: &Path) -> io::Result<()> {
    platform::checked(
        Command::new("rundll32.exe")
            .arg("shell32.dll,OpenAs_RunDLL")
            .arg(local(file)?),
    )
}

pub fn reveal(file: &Path) -> io::Result<()> {
    platform::checked(
        Command::new("explorer.exe").arg(format!("/select,{}", local(file)?.display())),
    )
}

pub fn open(target: &Target, app: Option<&Path>) -> io::Result<()> {
    if let Some(app) = app {
        let data = serde_json::to_vec(&(app, target.address()))?;
        powershell(
            r#"
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false)
$a = ConvertFrom-Json -InputObject ([Console]::In.ReadToEnd())
Start-Process -FilePath $a[0] -ArgumentList ('"' + $a[1].Replace('"','%22') + '"')
"#,
            &data,
        )?;
        Ok(())
    } else if let Some(file) = target.path() {
        platform::checked(Command::new("explorer.exe").arg(file))
    } else {
        platform::checked(
            Command::new("rundll32.exe")
                .arg("url.dll,FileProtocolHandler")
                .arg(target.address()),
        )
    }
}

pub fn copy_file(path: &Path) -> io::Result<()> {
    powershell(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Windows.Forms
$files = [System.Collections.Specialized.StringCollection]::new()
[void]$files.Add([Console]::In.ReadToEnd())
[Windows.Forms.Clipboard]::SetFileDropList($files)
"#,
        local(path)?.to_string_lossy().as_bytes(),
    )?;
    Ok(())
}

pub fn copy_pixels(png: &[u8]) -> io::Result<()> {
    powershell(
        r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$stream = [System.IO.MemoryStream]::new()
[Console]::OpenStandardInput().CopyTo($stream)
$stream.Position = 0
$image = [System.Drawing.Image]::FromStream($stream)
try { [Windows.Forms.Clipboard]::SetImage($image) } finally { $image.Dispose(); $stream.Dispose() }
"#,
        png,
    )?;
    Ok(())
}
