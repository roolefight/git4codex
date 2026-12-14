param([ValidateSet('Commit','Push','Conflict','Welcome','Narrow','RestoreSmall','Accounts','Clone','NewWorktree','Selection','TabCycle','DiffBlocks','DiffUneven','FileSwitch','LogLayout','StartupMaximized','RestoreMaximized','Menu','MenuNarrow')][string]$View = 'Commit', [ValidateRange(0,10000)][int]$ExtraFiles = 0, [ValidateSet('zh','en')][string]$Language = 'zh')
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$fixture = Join-Path $projectRoot ('.test-repos/desktop-' + [guid]::NewGuid().ToString('N'))
$runtime = Join-Path $projectRoot '.runtime'
New-Item -ItemType Directory -Path $fixture,$runtime -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $fixture 'src'),(Join-Path $fixture 'config') -Force | Out-Null
function Git-Fixture([string[]]$GitArguments) {
    & git -C $fixture @GitArguments | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Git fixture failed: $GitArguments" }
}
Git-Fixture @('init','-b','main')
Git-Fixture @('config','user.name','Workbench Test')
Git-Fixture @('config','user.email','test@example.invalid')
Git-Fixture @('config','core.autocrlf','false')
$source = @'
export interface Project {
  id: string;
  name: string;
  directory: string;
}

export async function loadProjects(): Promise<Project[]> {
  const projects = await repository.list();
  return projects;
}

export function selectProject(project: Project) {
  return project.directory;
}
'@
if ($View -eq 'DiffUneven') {
    $source = @'
type Entry = { name: string }

async function loadEntry(id: string) {
  const response = await request(id, { retry: true })
  if (!response.ok) throw Error("No entry")
  const body = await response.json()
  if (!body || typeof body !== 'object' || body.id !== id
      || typeof body.name !== 'string') {
    throw Error("Invalid entry")
  }
  return body.name
}

export const key = "entry"
'@
}
[IO.File]::WriteAllText((Join-Path $fixture 'src/projects.ts'),$source)
[IO.File]::WriteAllText((Join-Path $fixture 'README.md'),"# GITFROMIDEA`nNative desktop client.`n")
[IO.File]::WriteAllText((Join-Path $fixture 'config/settings.json'),"{`"theme`":`"dark`"}`n")
if ($View -eq 'DiffBlocks') {
    [IO.File]::WriteAllText((Join-Path $fixture 'config/production.sql'), "-- 生产：配置现有数据库`n-- 执行前备份数据库`nSET NAMES utf8mb4;`nSTART TRANSACTION;`n`nINSERT INTO config (code, name, value) VALUES ('access_entry', '单位准入权限项', '1536');`nCOMMIT;`n")
}
Git-Fixture @('add','.')
Git-Fixture @('commit','-m','Initialize project management')
if ($View -eq 'Narrow') {
    Git-Fixture @('branch','backup/project-with-a-long-name-before-rebase-20261209')
    Git-Fixture @('branch','feature/review-individual-lines-without-changing-other-files')
}
if ($View -eq 'Push') {
    $remote = Join-Path $projectRoot ('.test-repos/remote-' + [guid]::NewGuid().ToString('N') + '.git')
    & git init --bare $remote | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Create local test remote failed.' }
    Git-Fixture @('remote','add','origin',$remote)
    Git-Fixture @('push','-u','origin','main')
    [IO.File]::WriteAllText((Join-Path $fixture 'src/projects.ts'),$source.Replace('return projects;','return projects.filter(project => project.directory.length > 0);'))
    Git-Fixture @('add','.')
    Git-Fixture @('commit','-m','Keep valid project directories')
}
if ($View -eq 'Conflict') {
    Git-Fixture @('config','merge.conflictStyle','diff3')
    Git-Fixture @('checkout','-b','feature')
    [IO.File]::WriteAllText((Join-Path $fixture 'src/projects.ts'),$source.Replace('return projects;','return projects.filter(project => project.name.length > 0);'))
    Git-Fixture @('commit','-am','Filter project names')
    Git-Fixture @('checkout','main')
    [IO.File]::WriteAllText((Join-Path $fixture 'src/projects.ts'),$source.Replace('return projects;','return projects.filter(project => project.directory.length > 0);'))
    Git-Fixture @('commit','-am','Filter project paths')
    & git -C $fixture merge feature | Out-Null
    if ($LASTEXITCODE -ne 1) { throw 'Expected a text conflict in the test fixture.' }
}
[IO.File]::WriteAllText((Join-Path $fixture 'README.md'),"# GITFROMIDEA`nNative desktop client with project switching.`n")
Git-Fixture @('add','README.md')
$modified = $source.Replace('return projects;',"return projects.filter(project => project.directory.length > 0);").Replace('return project.directory;',"// Keep the selected worktree separate from the main checkout.`n  return { path: project.directory, id: project.id };")
if ($View -eq 'DiffUneven') {
    $modified = @'
type Entry = { name: string }

async function readEntry(id: string) {
  const result = await request(id)
  return result.json()
}

async function loadEntry(id: string) {
  const body = await readEntry(id)
  if (body?.id !== id || typeof body.name !== 'string') {
    throw Error("Invalid entry")
  }
  return body.name
}

export const key = "entry"
'@
}
if ($View -ne 'Conflict') { [IO.File]::WriteAllText((Join-Path $fixture 'src/projects.ts'),$modified) }
[IO.File]::WriteAllText((Join-Path $fixture 'src/worktree.rs'),"pub fn is_clean(changes: usize) -> bool { changes == 0 }`n")
if ($ExtraFiles -gt 0) {
    $extraDirectory = Join-Path $fixture 'many-files'
    New-Item -ItemType Directory -Path $extraDirectory -Force | Out-Null
    for ($index=0; $index -lt $ExtraFiles; $index++) { [IO.File]::WriteAllText((Join-Path $extraDirectory "file-$index.rs"),"pub const VALUE: usize = $index;`n") }
}
if ($View -eq 'DiffBlocks') {
    [IO.File]::WriteAllText((Join-Path $fixture 'config/production.sql'), "-- 生产：配置现有数据库及新增项目`n-- 执行前备份数据库并检查服务连接`n-- 先将下面集中填写区填写完整`nSET NAMES utf8mb4;`nSTART TRANSACTION;`n`n-- 集中填写区`n-- 保留数据库原值`nSET @project = 'production';`nINSERT INTO config (code, name, value) VALUES ('access_entry', '单位准入权限项', '2048');`nCOMMIT;`n")
}
$capture = Join-Path $runtime ('desktop-' + [guid]::NewGuid().ToString('N') + '.png')
if ($View -eq 'RestoreSmall') {
    @{ window = '(inner_position_pixels:None,outer_position_pixels:None,fullscreen:false,maximized:false,inner_size_points:Some((x:64.0,y:64.0)))' } | ConvertTo-Json | Set-Content -LiteralPath ([IO.Path]::ChangeExtension($capture,'state.ron')) -Encoding utf8
}
if ($View -eq 'RestoreMaximized') {
    @{ window = '(inner_position_pixels:None,outer_position_pixels:None,fullscreen:false,maximized:true,inner_size_points:Some((x:1360.0,y:900.0)))' } | ConvertTo-Json | Set-Content -LiteralPath ([IO.Path]::ChangeExtension($capture,'state.ron')) -Encoding utf8
}
$env:GIT_WORKBENCH_CAPTURE = $capture
$env:GIT_WORKBENCH_SMOKE_VIEW = $View
$env:GITFROMIDEA_SMOKE_LANGUAGE = $Language
$executable = Join-Path $projectRoot 'target/release/gitfromidea.exe'
$process = Start-Process -FilePath $executable -ArgumentList @('--smoke',('"' + $fixture + '"')) -WindowStyle Hidden -PassThru -RedirectStandardError ([IO.Path]::ChangeExtension($capture,'stderr'))
$samples = @()
$started = Get-Date
while (-not $process.HasExited -and ((Get-Date)-$started).TotalSeconds -lt 60) {
    $process.Refresh()
    $samples += [pscustomobject]@{ Seconds=[math]::Round(((Get-Date)-$started).TotalSeconds,2); WorkingSetMiB=[math]::Round($process.WorkingSet64/1MB,2); PrivateMiB=[math]::Round($process.PrivateMemorySize64/1MB,2); CpuSeconds=$process.TotalProcessorTime.TotalSeconds }
    Start-Sleep -Seconds 1
}
if (-not $process.HasExited) { Stop-Process -Id $process.Id; throw 'Application did not exit after smoke test.' }
$process.WaitForExit()
$report = [pscustomobject]@{ ExitCode=$process.ExitCode; Capture=$capture; Fixture=$fixture; View=$View; Language=$Language; ExtraFiles=$ExtraFiles; Samples=$samples }
$report | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $runtime 'desktop-memory.json')
$report | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $runtime "desktop-memory-$View-$Language-$ExtraFiles.json")
$report | Select-Object ExitCode,Capture,Fixture | ConvertTo-Json
$samples | Select-Object -Last 5 | ConvertTo-Json
if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $capture)) { Get-Content ([IO.Path]::ChangeExtension($capture,'stderr')); throw 'Native rendering smoke test failed.' }
Add-Type -AssemblyName System.Drawing
$captureImage = [Drawing.Image]::FromFile($capture)
try { if ($captureImage.Width -lt 900 -or $captureImage.Height -lt 600) { throw 'The framebuffer is too small to verify the desktop layout.' } } finally { $captureImage.Dispose() }

if ($View -eq 'TabCycle') {
    $layout = Get-Content -LiteralPath ([IO.Path]::ChangeExtension($capture,'layout.json')) -Raw | ConvertFrom-Json
    if ($layout.tabs -ne 6) { throw 'Native tab switching was not verified.' }
    Write-Output "Verified native tab switching: 6 tabs, stable height $($layout.height) px"
}

if (-not (Test-Path -LiteralPath ([IO.Path]::ChangeExtension($capture,'first.png')))) { throw 'The first native frame was not verified.' }
if ($View -eq 'Narrow') {
    $firstImage = [Drawing.Image]::FromFile([IO.Path]::ChangeExtension($capture,'first.png'))
    $finalImage = [Drawing.Image]::FromFile($capture)
    try {
        if ($firstImage.Width -ne $finalImage.Width -or $firstImage.Height -ne $finalImage.Height) { throw 'The window size changed during the narrow layout check; this capture does not verify narrow layout.' }
        Write-Output "Verified narrow framebuffer: $($finalImage.Width) x $($finalImage.Height)"
    } finally { $firstImage.Dispose(); $finalImage.Dispose() }
}
if ($View -eq 'FileSwitch') {
    $switches = Get-Content -LiteralPath ([IO.Path]::ChangeExtension($capture,'switches.json')) -Raw | ConvertFrom-Json
    if ($switches.Count -ne 12) { throw 'File switching was not verified.' }
    $switches | ConvertTo-Json
}
