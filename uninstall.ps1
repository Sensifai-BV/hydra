# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Remove the hydra command from Windows.
#
#   irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.ps1 | iex
#
# Removes exactly what install.ps1 created: hydra.exe and hya.exe in
# %LOCALAPPDATA%\Programs\Hydra, and that directory's user PATH entry.
# Downloads are never touched.

param(
  [string]$InstallDir = ""
)

$ErrorActionPreference = "Stop"

if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Hydra" }
$Removed = $false

foreach ($Name in "hya.exe", "hydra.exe") {
  $Path = Join-Path $InstallDir $Name
  if (Test-Path $Path) {
    try {
      Remove-Item $Path -Force
      Write-Host "removed $Path"
      $Removed = $true
    } catch {
      Write-Warning "could not remove $Path ($($_.Exception.Message)); close any running hydra and try again."
    }
  }
}

# Anything else in the directory is not install.ps1's to delete.
$Empty = (Test-Path $InstallDir) -and -not (Get-ChildItem $InstallDir -Force)
if ($Empty) {
  Remove-Item $InstallDir -Force
  Write-Host "removed $InstallDir"
}

if (-not (Test-Path $InstallDir)) {
  $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
  if ($UserPath) {
    $NewPath = ($UserPath -split ";" | Where-Object { $_ -and $_ -ne $InstallDir }) -join ";"
    if ($NewPath -ne $UserPath) {
      [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
      Write-Host "removed $InstallDir from your user PATH"
      $Removed = $true
    }
  }
}

if ($Removed) { Write-Host "done." }
else { Write-Host "nothing to remove; hydra does not appear to be installed." }
