$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    $manifest = Get-Content -LiteralPath 'Cargo.toml' -Raw
    $version = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    if ($version -notmatch '^\d+\.\d+\.\d+(?:-[A-Za-z0-9.]+)?$') { throw 'Invalid Cargo version.' }
    $executable = Join-Path $projectRoot 'target/release/gitfromidea.exe'
    if (-not (Test-Path -LiteralPath $executable)) { throw 'Run cargo build --release --locked first.' }
    $sourceFiles = @(Get-ChildItem -LiteralPath 'desktop','vendor' -Recurse -File) + @(Get-Item -LiteralPath 'Cargo.toml','Cargo.lock','build.rs','.cargo/config.toml')
    $newestSource = $sourceFiles | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if ((Get-Item -LiteralPath $executable).LastWriteTimeUtc -lt $newestSource.LastWriteTimeUtc) { throw 'The executable is older than the source. Rebuild before packaging.' }
    $release = Join-Path $projectRoot 'release'
    $stage = Join-Path $release "gitfromidea-windows-x64-$version"
    $resolvedRelease = [IO.Path]::GetFullPath($release).TrimEnd('\') + '\'
    $resolvedStage = [IO.Path]::GetFullPath($stage)
    if (-not $resolvedStage.StartsWith($resolvedRelease,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($resolvedStage) -ne "gitfromidea-windows-x64-$version") { throw 'Invalid package staging directory.' }
    if (Test-Path -LiteralPath $resolvedStage) { Remove-Item -LiteralPath $resolvedStage -Recurse -Force }
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    Copy-Item -LiteralPath $executable -Destination (Join-Path $stage 'gitfromidea.exe')
    Copy-Item -LiteralPath 'LICENSE','README.md' -Destination $stage
    Copy-Item -LiteralPath 'scripts/install-desktop.ps1' -Destination (Join-Path $stage 'install.ps1')
    [IO.File]::WriteAllText((Join-Path $stage 'VERSION'),$version)
    Copy-Item -LiteralPath 'third_party' -Destination $stage -Recurse -Force
    $docs = Join-Path $stage 'docs'
    New-Item -ItemType Directory -Path $docs -Force | Out-Null
    Copy-Item -LiteralPath 'docs/desktop.md','docs/desktop-parity.md','docs/git4idea-actions.md','docs/releases.md' -Destination $docs
    $metadataText = & cargo metadata --format-version 1 --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed.' }
    $metadata = $metadataText | ConvertFrom-Json
    $licenses = Join-Path $stage 'third_party/rust'
    New-Item -ItemType Directory -Path $licenses -Force | Out-Null
    $index = @()
    foreach ($package in $metadata.packages) {
        if ($package.name -eq 'gitfromidea') { continue }
        $packageRoot = Split-Path $package.manifest_path -Parent
        $destination = Join-Path $licenses ($package.name + '-' + $package.version)
        New-Item -ItemType Directory -Path $destination -Force | Out-Null
        Get-ChildItem -LiteralPath $packageRoot -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE)' } | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $destination }
        if ($package.name -eq 'eframe') { Copy-Item -LiteralPath (Join-Path $packageRoot 'PATCHES.md') -Destination $destination }
        if ($package.license_file) {
            $licenseFile = [IO.Path]::GetFullPath((Join-Path $packageRoot $package.license_file))
            if ($licenseFile.StartsWith($packageRoot + [IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $licenseFile -PathType Leaf)) { Copy-Item -LiteralPath $licenseFile -Destination $destination }
        }
        $index += [pscustomobject]@{ name=$package.name; version=$package.version; license=$package.license; repository=$package.repository }
    }
    $index | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $licenses 'index.json') -Encoding utf8
    Get-ChildItem -LiteralPath $stage -Recurse -File | Where-Object { $_.LastWriteTimeUtc.Year -lt 1980 } | ForEach-Object { $_.LastWriteTimeUtc = [datetime]'1980-01-01T00:00:00Z' }
    $zip = Join-Path $release "gitfromidea-windows-x64-$version.zip"
    Compress-Archive -LiteralPath $stage -DestinationPath $zip -Force
    $nuget = Join-Path $projectRoot '.runtime/nuget-6.13.2.exe'
    New-Item -ItemType Directory -Path (Split-Path $nuget -Parent) -Force | Out-Null
    if (-not (Test-Path -LiteralPath $nuget)) { Invoke-WebRequest -Uri 'https://dist.nuget.org/win-x86-commandline/v6.13.2/nuget.exe' -OutFile $nuget -TimeoutSec 60 }
    if ((Get-FileHash -LiteralPath $nuget -Algorithm SHA256).Hash -ne '506085572A662F03BEC1A5FFE43F81A240FF99B3765B8DBC0E22C33532775227') { throw 'NuGet tool hash mismatch.' }
    $specification = @"
<?xml version="1.0"?>
<package><metadata>
<id>GITFROMIDEA.Desktop</id><version>$version</version><authors>roolefight</authors>
<description>Native Windows Git desktop client. Contains a Rust executable, not a .NET library. Requires system Git.</description>
<license type="file">tools/win-x64/LICENSE</license><readme>README.md</readme>
<projectUrl>https://github.com/roolefight/git4codex</projectUrl>
<repository type="git" url="https://github.com/roolefight/git4codex.git" />
<tags>git native desktop windows rust</tags>
</metadata><files>
<file src="**" target="tools\win-x64" />
<file src="README.md" target="README.md" />
</files></package>
"@
    $specPath = Join-Path $projectRoot '.runtime/GITFROMIDEA.Desktop.nuspec'
    [IO.File]::WriteAllText($specPath,$specification)
    & $nuget pack $specPath -BasePath $stage -OutputDirectory $release -NoPackageAnalysis -NonInteractive
    if ($LASTEXITCODE -ne 0) { throw 'NuGet packaging failed.' }
    foreach ($artifact in @($zip,(Join-Path $release "GITFROMIDEA.Desktop.$version.nupkg"))) {
        $hash = (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText(($artifact + '.sha256'), ($hash + '  ' + [IO.Path]::GetFileName($artifact) + "`n"))
        Get-Item -LiteralPath $artifact | Select-Object Name,Length
    }
} finally { Pop-Location }
