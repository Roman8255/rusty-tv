# Installs the newest Rusty TV release for this computer (Windows 10 or newer).
#   irm https://raw.githubusercontent.com/Roman8255/rusty-tv/main/install.ps1 | iex
# $env:RUSTY_TV_VERSION = '0.1.0' picks a version.
$ErrorActionPreference = 'Stop'

# All in a function, so a download cut off half way runs nothing.
function Install-RustyTv {
    $repo = 'https://github.com/Roman8255/rusty-tv'
    $machine = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    $arch = switch ($machine) {
        'AMD64' { 'x86_64' }
        'ARM64' { 'aarch64' }
        default { throw "Rusty TV: no build for $machine" }
    }
    $name = "rusty-tv-windows-$arch"
    # The real curl: in Windows PowerShell "curl" alone is something else.
    $curl = "$env:SystemRoot\System32\curl.exe"

    $version = $env:RUSTY_TV_VERSION
    if (-not $version) {
        $latest = & $curl -fsSL -o NUL -w '%{url_effective}' "$repo/releases/latest"
        if ($latest -notmatch '/releases/tag/v(.+)$') { throw 'Rusty TV: there is no release yet' }
        $version = $Matches[1]
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        Write-Host "Downloading Rusty TV $version (windows, $arch)"
        $release = "$repo/releases/download/v$version"
        foreach ($file in "$name.zip", 'SHA256SUMS') {
            & $curl -fsSL -o (Join-Path $tmp $file) "$release/$file"
            if ($LASTEXITCODE) { throw "Rusty TV: could not download $file" }
        }
        $line = Get-Content (Join-Path $tmp 'SHA256SUMS') | Where-Object { $_ -match "[ *]$([regex]::Escape("$name.zip"))$" }
        if (-not $line) { throw "Rusty TV: no checksum for $name" }
        $found = (Get-FileHash (Join-Path $tmp "$name.zip") -Algorithm SHA256).Hash
        if ($found -ne ($line -split '\s+')[0]) { throw 'Rusty TV: the download is damaged (checksum differs)' }
        Expand-Archive (Join-Path $tmp "$name.zip") $tmp

        $dir = Join-Path $env:LOCALAPPDATA 'Programs\rusty-tv'
        New-Item -ItemType Directory -Force $dir | Out-Null
        $program = Join-Path $dir 'rusty-tv.exe'
        Copy-Item (Join-Path $tmp "$name\rusty-tv.exe") $program -Force

        $menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Rusty TV.lnk'
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($menu)
        $link.TargetPath = $program
        $link.Save()
        Write-Host "Installed $program (also in the Start menu)"
    } finally {
        Remove-Item -Recurse -Force $tmp
    }
}

Install-RustyTv
