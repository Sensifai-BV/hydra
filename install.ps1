# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Install the hydra command on Windows.
#
#   irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.ps1 | iex
#
# or, from a file:
#   powershell -ExecutionPolicy Bypass -File install.ps1
#   powershell -ExecutionPolicy Bypass -File install.ps1 -Version vX.Y.Z
#   powershell -ExecutionPolicy Bypass -File install.ps1 -Beta   # newest -rc pre-release when ahead of latest
#
# Installs hydra.exe and its short name hya.exe into
# %LOCALAPPDATA%\Programs\Hydra and puts that directory on the user PATH.

param(
  [switch]$Beta,
  [string]$Version = "",
  [string]$InstallDir = ""
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = "Sensifai-BV/hydra"
if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Hydra" }

switch ($env:PROCESSOR_ARCHITECTURE) {
  "AMD64" { $Arch = "amd64" }
  "ARM64" { $Arch = "arm64" }
  default { throw "unsupported architecture: $env:PROCESSOR_ARCHITECTURE" }
}

function Get-CoreVersion([string]$Tag) {
  # v0.3.0-rc1 -> [version]0.3.0 (the numeric core decides channel order)
  [version](($Tag.TrimStart("v") -split "[-+]")[0])
}

if (-not $Version) {
  if ($Beta) {
    # The newest -rc pre-release wins only while its version is ahead of the
    # stable release; once stable catches up, -Beta installs stable.
    $Releases = Invoke-RestMethod -UseBasicParsing `
      -Uri "https://api.github.com/repos/$Repo/releases?per_page=30"
    $Stable = ($Releases | Where-Object { -not $_.prerelease } | Select-Object -First 1).tag_name
    $Rc = ($Releases | Where-Object { $_.prerelease -or $_.tag_name -match "-rc" } |
      Select-Object -First 1).tag_name
    if (-not $Stable -and -not $Rc) { throw "could not resolve a release tag" }
    if ($Rc -and (-not $Stable -or ((Get-CoreVersion $Rc) -gt (Get-CoreVersion $Stable)))) {
      $Version = $Rc
    } else {
      $Version = $Stable
    }
  } else {
    $Version = (Invoke-RestMethod -UseBasicParsing `
      -Uri "https://api.github.com/repos/$Repo/releases/latest").tag_name
    if (-not $Version) { throw "could not resolve the latest release tag" }
  }
}
$Ver = $Version.TrimStart("v")

# Assets are named from the workspace manifest version, which may stay on the
# plain release version while the tag carries a pre-release suffix: the
# v0.3.2-rc release ships hydra-0.3.2-* files. Try the tag spelling first, then
# the tag without its suffix.
$Core = $Ver -replace '-.*$', ''
$Candidates = if ($Core -ne $Ver) { @($Ver, $Core) } else { @($Ver) }
$DlBase = "https://github.com/$Repo/releases/download/$Version"

Write-Host "hydra $Version -> $InstallDir  [windows/$Arch]"

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("hydra-install-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
try {
  $Name = $null
  $Zip = $null
  foreach ($Cand in $Candidates) {
    $Try = "hydra-cli-$Cand-windows-$Arch"
    $Dest = Join-Path $Tmp "$Try.zip"
    Write-Host "downloading $DlBase/$Try.zip"
    try {
      Invoke-WebRequest -UseBasicParsing -Uri "$DlBase/$Try.zip" -OutFile $Dest
      $Name = $Try; $Zip = $Dest; break
    } catch {
      Remove-Item $Dest -Force -ErrorAction SilentlyContinue
      # Missing the first spelling is expected on a pre-release tag; only the
      # last candidate's failure is fatal.
      if ($Cand -eq $Candidates[-1]) { throw }
    }
  }
  Expand-Archive -Path $Zip -DestinationPath $Tmp
  $Src = Join-Path $Tmp $Name

  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

  Copy-Item (Join-Path $Src "hydra.exe") $InstallDir -Force
  Write-Host "installed $InstallDir\hydra.exe"

  # `hydra` is also THC-Hydra, the login auditor that Linux distributions and
  # Homebrew ship, and three letters is a friendlier thing to type for a
  # command run as often as a download - so the CLI answers to `hya` too.
  #
  # Windows hands out symbolic links only to an elevated shell or with
  # Developer Mode on, so this falls back to a hard link and then to a copy.
  function New-CliAlias {
    $HydraExe = Join-Path $InstallDir "hydra.exe"
    $HyaExe = Join-Path $InstallDir "hya.exe"
    Remove-Item $HyaExe -Force -ErrorAction SilentlyContinue
    foreach ($Kind in "SymbolicLink", "HardLink") {
      try {
        New-Item -ItemType $Kind -Path $HyaExe -Target $HydraExe -ErrorAction Stop | Out-Null
        Write-Host "installed $HyaExe ($Kind -> hydra.exe)"
        return
      } catch {
        # Not available on this machine or filesystem; try the next shape.
      }
    }
    Copy-Item $HydraExe $HyaExe -Force
    Write-Host "installed $HyaExe (copy of hydra.exe)"
  }
  try {
    New-CliAlias
  } catch {
    # The short name is a convenience: `hydra` itself is already installed.
    Write-Warning "could not install the hya shorthand: $($_.Exception.Message)"
  }

  # Put the install dir on the user PATH so `hydra` works in new shells.
  $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
  if (($UserPath -split ";") -notcontains $InstallDir) {
    # A user with no PATH of their own must not get a leading ";".
    $NewPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
    # .NET broadcasts WM_SETTINGCHANGE for a User-scope write, so newly
    # started programs pick this up without a sign-out.
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    Write-Host "added $InstallDir to your user PATH (open a new terminal to pick it up)"
  }

  Write-Host "done."
}
finally {
  Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}
