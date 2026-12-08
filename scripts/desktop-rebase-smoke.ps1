$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$fixture = Join-Path $projectRoot ('.test-repos/rebase smoke ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture -Force | Out-Null
function Git-Fixture([string[]]$GitArguments) {
    $result = & git -C $fixture @GitArguments
    if ($LASTEXITCODE -ne 0) { throw "Git fixture failed: $GitArguments" }
    return $result
}
Git-Fixture @('init','-b','main') | Out-Null
Git-Fixture @('config','user.name','Workbench Test') | Out-Null
Git-Fixture @('config','user.email','test@example.invalid') | Out-Null
Git-Fixture @('config','core.autocrlf','false') | Out-Null
$commits = @()
foreach ($name in @('base','b','c','d','e')) {
    [IO.File]::WriteAllText((Join-Path $fixture "$name.txt"), "$name`n")
    Git-Fixture @('add','--',"$name.txt") | Out-Null
    Git-Fixture @('commit','-m',$name) | Out-Null
    $commits += (Git-Fixture @('rev-parse','HEAD')).Trim()
}
$entries = @(
    @{hash=$commits[3];action='reword';message='Reordered message with literal $() and quotes'},
    @{hash=$commits[2];action='fixup';message='c'},
    @{hash=$commits[1];action='pick';message='b'},
    @{hash=$commits[4];action='drop';message='e'}
)
$plan = Join-Path $fixture '.git/git-workbench-rebase.json'
[IO.File]::WriteAllText($plan, (@{base=$commits[0];head=$commits[4];entries=$entries} | ConvertTo-Json -Depth 4))
function Quote-GitShell([string]$Value) { return "'" + $Value.Replace('\','/').Replace("'", "'\''") + "'" }
$executable = Quote-GitShell (Join-Path $projectRoot 'target/release/git-workbench.exe')
$quotedPlan = Quote-GitShell $plan
$sequence = "sequence.editor=$executable --rebase-sequence $quotedPlan"
$editor = "core.editor=$executable --rebase-message $quotedPlan"
Git-Fixture @('-c',$sequence,'-c',$editor,'rebase','--interactive','--no-update-refs',$commits[0]) | Out-Null
$subjects = @(Git-Fixture @('log','--format=%s'))
if ($subjects.Count -ne 3 -or $subjects[1] -ne $entries[0].message) { throw 'Reword / Fixup / ordering failed.' }
if (Test-Path (Join-Path $fixture 'e.txt')) { throw 'Drop did not remove the dropped commit.' }
foreach ($name in @('b','c','d')) { if (-not (Test-Path (Join-Path $fixture "$name.txt"))) { throw "Missing retained file: $name" } }
if (Git-Fixture @('status','--porcelain')) { throw 'Rebase left unexpected changes.' }
Write-Output "Native Git editor integration passed: $fixture"
