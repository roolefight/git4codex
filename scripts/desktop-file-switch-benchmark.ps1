param([Parameter(Mandatory=$true)][string]$Repository)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$repositoryPath = (Resolve-Path -LiteralPath $Repository).Path
$executable = Join-Path $projectRoot 'target/release/gitfromidea.exe'
$capture = Join-Path $projectRoot ('.runtime/file-switch-' + [guid]::NewGuid().ToString('N') + '.png')
$previousCapture = $env:GIT_WORKBENCH_CAPTURE
$previousView = $env:GIT_WORKBENCH_SMOKE_VIEW
$samples = @()
try {
    # This mode only opens, refreshes and selects files. It uses isolated app
    # preferences and never stages, commits or writes to the measured repository.
    $env:GIT_WORKBENCH_CAPTURE = $capture
    $env:GIT_WORKBENCH_SMOKE_VIEW = 'FileSwitch'
    $process = Start-Process -FilePath $executable -ArgumentList @('--smoke', ('"' + $repositoryPath + '"')) -PassThru -WindowStyle Hidden -RedirectStandardError ([IO.Path]::ChangeExtension($capture,'stderr'))
    $started = [Diagnostics.Stopwatch]::StartNew()
    while (-not $process.HasExited -and $started.Elapsed.TotalSeconds -lt 60) {
        $process.Refresh()
        $samples += [pscustomobject]@{WorkingSetMiB=[math]::Round($process.WorkingSet64/1MB,2);PrivateMiB=[math]::Round($process.PrivateMemorySize64/1MB,2)}
        Start-Sleep -Milliseconds 500
    }
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id
        throw 'The isolated benchmark did not finish.'
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { Get-Content ([IO.Path]::ChangeExtension($capture,'stderr')); throw 'Native file-switch benchmark failed.' }
    $results = Get-Content ([IO.Path]::ChangeExtension($capture,'switches.json')) -Raw | ConvertFrom-Json
    if ($results.Count -ne 12 -or @($results | Where-Object { $null -eq $_.display_ms }).Count -ne 0) { throw 'Native display timing is incomplete.' }
    $sorted = @($results.display_ms | Sort-Object)
    [pscustomobject]@{Capture=$capture;Switches=$results.Count;MedianDisplayMs=$sorted[5];MaximumDisplayMs=$sorted[-1];PeakWorkingSetMiB=($samples.WorkingSetMiB | Measure-Object -Maximum).Maximum} | ConvertTo-Json
} finally {
    $env:GIT_WORKBENCH_CAPTURE = $previousCapture
    $env:GIT_WORKBENCH_SMOKE_VIEW = $previousView
}
