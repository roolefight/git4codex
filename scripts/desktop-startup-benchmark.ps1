param([string]$Repository, [string]$Executable, [string]$RestoreState, [ValidateSet('zh','en')][string]$Language = 'zh')
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
if (-not $Executable) { $Executable = Join-Path $projectRoot 'target/release/gitfromidea.exe' }
$capture = Join-Path $projectRoot ('.runtime/startup-' + [guid]::NewGuid().ToString('N') + '.png')
New-Item -ItemType Directory -Path (Split-Path $capture) -Force | Out-Null
$previousCapture = $env:GIT_WORKBENCH_CAPTURE
$previousView = $env:GIT_WORKBENCH_SMOKE_VIEW
$previousLanguage = $env:GITFROMIDEA_SMOKE_LANGUAGE
try {
    $env:GIT_WORKBENCH_CAPTURE = $capture
    $env:GIT_WORKBENCH_SMOKE_VIEW = if ($Repository) { 'Startup' } else { 'Welcome' }
    if ($RestoreState) {
        Copy-Item -LiteralPath $RestoreState -Destination ([IO.Path]::ChangeExtension($capture, 'state.ron'))
        $env:GIT_WORKBENCH_SMOKE_VIEW = 'StartupRestore'
    }
    $env:GITFROMIDEA_SMOKE_LANGUAGE = $Language
    $arguments = @('--smoke')
    if ($Repository) { $arguments += '"' + (Resolve-Path -LiteralPath $Repository).Path + '"' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $Executable -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardError ([IO.Path]::ChangeExtension($capture, 'stderr'))
    $visibleMs = $null
    $peakMemory = 0
    $ready = $false
    while (-not $process.HasExited -and $timer.Elapsed.TotalSeconds -lt 45) {
        $process.Refresh()
        if ($null -eq $visibleMs -and $process.MainWindowHandle -ne 0) { $visibleMs = $timer.Elapsed.TotalMilliseconds }
        $peakMemory = [math]::Max($peakMemory, $process.WorkingSet64)
        $timingPath = [IO.Path]::ChangeExtension($capture, 'startup.json')
        if (Test-Path -LiteralPath $timingPath) {
            # The app rewrites this small file at each checkpoint; read a copy
            # shared with the writer so an in-progress checkpoint is retried.
            $json = Get-Content -LiteralPath $timingPath -Raw -ErrorAction SilentlyContinue
            if ($json -and $json.TrimEnd().EndsWith(']')) {
                $samples = $json | ConvertFrom-Json
                $names = @($samples | ForEach-Object { $_[0] })
                $ready = 'first_presented_frame' -in $names -and (-not $Repository -or ('initial_load_complete' -in $names -and 'startup_state_saved' -in $names))
            }
        }
        if ($ready -and (Test-Path -LiteralPath ([IO.Path]::ChangeExtension($capture, 'first.png')))) { break }
        Start-Sleep -Milliseconds 20
    }
    if (-not $ready) { throw 'Native startup did not complete; inspect the captured stderr and timings.' }
    if ($RestoreState -and 'project_view_restored' -notin $names) { throw 'The saved project view was not restored before Git verification.' }
    $report = [pscustomobject]@{VisibleMilliseconds=$visibleMs;PeakWorkingSetMiB=[math]::Round($peakMemory/1MB,2);Checkpoints=$samples;Capture=[IO.Path]::ChangeExtension($capture,'first.png');SavedState=[IO.Path]::ChangeExtension($capture,'state.ron')}
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath ([IO.Path]::ChangeExtension($capture, 'report.json'))
    $report | ConvertTo-Json -Depth 5
} finally {
    # This PID belongs only to the isolated smoke instance created above.
    if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id }
    $env:GIT_WORKBENCH_CAPTURE = $previousCapture
    $env:GIT_WORKBENCH_SMOKE_VIEW = $previousView
    $env:GITFROMIDEA_SMOKE_LANGUAGE = $previousLanguage
}
