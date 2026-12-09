param([switch]$DesktopShortcut)
$ErrorActionPreference = 'Stop'
$executable = Join-Path $PSScriptRoot 'gitfromidea.exe'
$version = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'VERSION') -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+(?:-[A-Za-z0-9.]+)?$' -or -not (Test-Path -LiteralPath $executable -PathType Leaf)) { throw 'Run this installer from the extracted GITFROMIDEA package.' }
$destination = Join-Path $env:LOCALAPPDATA "Programs/GITFROMIDEA/$version"
New-Item -ItemType Directory -Path $destination -Force | Out-Null
if ([IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\') -ne [IO.Path]::GetFullPath($destination).TrimEnd('\')) {
    Get-ChildItem -LiteralPath $PSScriptRoot | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $destination -Recurse -Force }
}
$shell = New-Object -ComObject WScript.Shell
$locations = @([Environment]::GetFolderPath('Programs'))
if ($DesktopShortcut) { $locations += [Environment]::GetFolderPath('DesktopDirectory') }
foreach ($location in $locations) {
    $shortcut = $shell.CreateShortcut((Join-Path $location 'GITFROMIDEA.lnk'))
    $shortcut.TargetPath = Join-Path $destination 'gitfromidea.exe'
    $shortcut.WorkingDirectory = $destination
    $shortcut.Description = 'Native Git desktop workbench'
    $shortcut.Save()
    $oldShortcut = Join-Path $location 'Git Workbench.lnk'
    if (Test-Path -LiteralPath $oldShortcut) {
        $oldTarget = $shell.CreateShortcut($oldShortcut).TargetPath
        $oldRoot = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs/GitWorkbench')).TrimEnd('\') + '\'
        if ($oldTarget -and [IO.Path]::GetFullPath($oldTarget).StartsWith($oldRoot,[StringComparison]::OrdinalIgnoreCase) -and [IO.Path]::GetFileName($oldTarget) -eq 'git-workbench.exe') {
            Remove-Item -LiteralPath $oldShortcut
        }
    }
}
Write-Output "Installed GITFROMIDEA $version to $destination"
Write-Output 'Open GITFROMIDEA from the Start menu. No background service was installed.'
