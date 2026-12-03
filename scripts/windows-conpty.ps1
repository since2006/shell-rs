# Puts conpty.dll and OpenConsole.exe in the given folder: Microsoft's
# ConPTY, the console host of Windows Terminal (MIT), from its NuGet
# package. The release puts them beside shellrs.exe, in the installer and
# the portable zip. portable-pty loads a conpty.dll beside the program in
# preference to the one in Windows, and that conpty.dll starts the
# OpenConsole.exe beside it instead of the system's conhost.exe, which
# lags behind Windows Terminal's: in a local terminal on it, the wheel
# reached a full-screen program as Up and Down (issue #189: Pi in Git Bash
# or PowerShell, fine over SSH and in Zed). Zed and WezTerm ship ConPTY the
# same way.
#
# The package is pinned by version and SHA-256 (NuGet's own record of it
# gives the same file); moving to another is a change here. Run by the
# release workflow after it builds, and by the windows workflow, whose
# tests then start local terminals on it.
param([Parameter(Mandatory)] [string] $Folder)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$version = '1.25.261109001'
$sha256 = '3D77F535DF848E44225C2A8912AC844FECB23F3057732B639F3034B587496F09'
$url = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/$version/microsoft.windows.console.conpty.$version.nupkg"
# The x64 ones, as ShellRS is: conpty.dll finds OpenConsole.exe beside it.
$files = 'runtimes/win-x64/native/conpty.dll', 'build/native/runtimes/x64/OpenConsole.exe'

$package = Join-Path ([IO.Path]::GetTempPath()) "Microsoft.Windows.Console.ConPTY.$version.nupkg"
Invoke-WebRequest -Uri $url -OutFile $package -MaximumRetryCount 3 -RetryIntervalSec 5
$actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $package).Hash
if ($actual -ne $sha256) {
  Write-Host "The ConPTY package from $url has SHA-256 $actual, not $sha256"
  exit 1
}

$Folder = (New-Item -ItemType Directory -Force -Path $Folder).FullName
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($package)
$missing = @($files | Where-Object { -not $zip.GetEntry($_) })
if ($missing.Count -eq 0) {
  foreach ($file in $files) {
    $entry = $zip.GetEntry($file)
    $target = Join-Path $Folder $entry.Name
    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
    Write-Host "$target (ConPTY $version)"
  }
}
$zip.Dispose()
Remove-Item -LiteralPath $package
if ($missing.Count -gt 0) {
  Write-Host "The ConPTY package has no $($missing -join ', ')"
  exit 1
}
