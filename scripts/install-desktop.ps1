param([switch]$DesktopShortcut)
$ErrorActionPreference = 'Stop'
$executable = Join-Path $PSScriptRoot 'git-workbench.exe'
$version = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'VERSION') -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+(?:-[A-Za-z0-9.]+)?$' -or -not (Test-Path -LiteralPath $executable -PathType Leaf)) { throw 'Run this installer from the extracted Git Workbench package.' }
$destination = Join-Path $env:LOCALAPPDATA "Programs/GitWorkbench/$version"
New-Item -ItemType Directory -Path $destination -Force | Out-Null
if ([IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\') -ne [IO.Path]::GetFullPath($destination).TrimEnd('\')) {
    Get-ChildItem -LiteralPath $PSScriptRoot | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $destination -Recurse -Force }
}
$shell = New-Object -ComObject WScript.Shell
$locations = @([Environment]::GetFolderPath('Programs'))
if ($DesktopShortcut) { $locations += [Environment]::GetFolderPath('DesktopDirectory') }
foreach ($location in $locations) {
    $shortcut = $shell.CreateShortcut((Join-Path $location 'Git Workbench.lnk'))
    $shortcut.TargetPath = Join-Path $destination 'git-workbench.exe'
    $shortcut.WorkingDirectory = $destination
    $shortcut.Description = 'Native Git desktop workbench'
    $shortcut.Save()
}
Write-Output "Installed Git Workbench $version to $destination"
Write-Output 'Open Git Workbench from the Start menu. No background service was installed.'
