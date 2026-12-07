param(
    [string]$GameDir = "C:\Users\agame\Documents\Codex\projects\RimWorld",
    [string]$ToolsDir = "C:\Users\agame\Documents\Codex\tools\ilspy",
    [string]$OutDir = "C:\Users\agame\Documents\Codex\tools\rimworld-1.7-decompiled",
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$ExpectedGameVersion = "1.7.5028 rev893"
$ExpectedAssemblyBytes = 15654400L
$ExpectedAssemblySha256 = "2C7329071431F108378CC1D2C2B0D2A3DCEBD5D3053D7BD4F60684FD00966919"
$IlspyCmdVersion = "9.1.0.7988"
$IlspyCmdUrl = "https://api.nuget.org/v3-flatcontainer/ilspycmd/$IlspyCmdVersion/ilspycmd.$IlspyCmdVersion.nupkg"
$IlspyGuiVersion = "11.2.0.10050"
$IlspyGuiUrl = "https://github.com/icsharpcode/ILSpy/releases/download/v11.2/ILSpy_windows_selfcontained_11.2.0.10050-x64.zip"

function Assert-OutsideRepo {
    param([string]$TargetPath, [string]$RepoRoot, [string]$Label)
    $repoFull = [System.IO.Path]::GetFullPath($RepoRoot).TrimEnd('\') + '\'
    $targetFull = [System.IO.Path]::GetFullPath($TargetPath).TrimEnd('\') + '\'
    if ($targetFull.StartsWith($repoFull, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to place $Label inside pd-world repository: $TargetPath (repo root: $RepoRoot)"
    }
}

$RepoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\.."))
Assert-OutsideRepo -TargetPath $ToolsDir -RepoRoot $RepoRoot -Label "ILSpy tools"
Assert-OutsideRepo -TargetPath $OutDir -RepoRoot $RepoRoot -Label "decompiled RimWorld source"

if (-not (Test-Path $GameDir)) {
    throw "RimWorld directory not found: $GameDir"
}
$versionFile = Join-Path $GameDir "Version.txt"
if (-not (Test-Path $versionFile)) {
    throw "Missing Version.txt in $GameDir"
}
$actualVersion = (Get-Content -Raw -Encoding UTF8 $versionFile).Trim()
if ($actualVersion -ne $ExpectedGameVersion) {
    throw "Unexpected RimWorld version: expected '$ExpectedGameVersion', found '$actualVersion'"
}

$assemblyPath = Join-Path $GameDir "Assembly-CSharp.dll"
if (-not (Test-Path $assemblyPath)) {
    throw "Missing Assembly-CSharp.dll in $GameDir"
}
$assemblyInfo = Get-Item $assemblyPath
$actualSha256 = (Get-FileHash -Path $assemblyPath -Algorithm SHA256).Hash.ToUpperInvariant()
if ($assemblyInfo.Length -ne $ExpectedAssemblyBytes -or $actualSha256 -ne $ExpectedAssemblySha256) {
    throw "Assembly-CSharp.dll mismatch: expected $ExpectedAssemblyBytes bytes / $ExpectedAssemblySha256, found $($assemblyInfo.Length) bytes / $actualSha256"
}

$dotnetCmd = Get-Command "dotnet" -ErrorAction SilentlyContinue
if (-not $dotnetCmd) {
    $fallbackDotnet = "C:\Program Files\dotnet\dotnet.exe"
    if (Test-Path $fallbackDotnet) {
        $dotnetExe = $fallbackDotnet
    } else {
        throw "dotnet runtime not found in PATH or C:\Program Files\dotnet\dotnet.exe"
    }
} else {
    $dotnetExe = $dotnetCmd.Source
}

$downloadsDir = Join-Path $ToolsDir "_downloads"
$cliDir = Join-Path $ToolsDir "cli"
$guiDir = Join-Path $ToolsDir "gui"
New-Item -ItemType Directory -Force -Path $downloadsDir, $cliDir, $guiDir | Out-Null

$ilspyCmdDll = Join-Path $cliDir "tools\net8.0\any\ilspycmd.dll"
if ($Force -or -not (Test-Path $ilspyCmdDll)) {
    $nupkgZip = Join-Path $downloadsDir "ilspycmd.$IlspyCmdVersion.zip"
    Write-Host "[decompile] Downloading ilspycmd $IlspyCmdVersion (net8.0)..."
    Invoke-WebRequest -Uri $IlspyCmdUrl -OutFile $nupkgZip -UseBasicParsing
    if (Test-Path $cliDir) { Remove-Item -Recurse -Force $cliDir }
    Expand-Archive -Path $nupkgZip -DestinationPath $cliDir -Force
}
if (-not (Test-Path $ilspyCmdDll)) {
    throw "ilspycmd.dll not found at $ilspyCmdDll after extraction"
}
$cliVersionOut = (& $dotnetExe $ilspyCmdDll --version | Out-String).Trim()
Write-Host "[decompile] ilspycmd ready: $cliVersionOut"

$guiExe = Join-Path $guiDir "ILSpy.exe"
if ($Force -or -not (Test-Path $guiExe)) {
    $guiZip = Join-Path $downloadsDir "ILSpy_windows_selfcontained_$IlspyGuiVersion-x64.zip"
    Write-Host "[decompile] Downloading ILSpy GUI $IlspyGuiVersion (windows-x64 self-contained)..."
    Invoke-WebRequest -Uri $IlspyGuiUrl -OutFile $guiZip -UseBasicParsing
    if (Test-Path $guiDir) { Remove-Item -Recurse -Force $guiDir }
    Expand-Archive -Path $guiZip -DestinationPath $guiDir -Force
}
if (-not (Test-Path $guiExe)) {
    throw "ILSpy.exe not found at $guiExe after extraction"
}
Write-Host "[decompile] ILSpy GUI ready: $guiExe"

$projectOut = Join-Path $OutDir "Assembly-CSharp"
$csprojPath = Join-Path $projectOut "Assembly-CSharp.csproj"
$decompiledNow = $false
if ($Force -or -not (Test-Path $csprojPath)) {
    if (Test-Path $projectOut) {
        Remove-Item -Recurse -Force $projectOut
    }
    New-Item -ItemType Directory -Force -Path $projectOut | Out-Null
    Write-Host "[decompile] Decompiling Assembly-CSharp.dll ($ExpectedGameVersion) -> $projectOut ..."
    & $dotnetExe $ilspyCmdDll -p -o $projectOut -r $GameDir $assemblyPath
    if ($LASTEXITCODE -ne 0) {
        throw "ilspycmd exited with code $LASTEXITCODE"
    }
    $decompiledNow = $true
} else {
    Write-Host "[decompile] Using existing decompiled project at $projectOut (pass -Force to regenerate)."
}

if (-not (Test-Path $csprojPath)) {
    throw "Expected project file missing after decompile: $csprojPath"
}

$csCount = (Get-ChildItem -Path $projectOut -Recurse -Filter "*.cs" | Measure-Object).Count
Write-Host "[decompile] Verified $csCount decompiled .cs files under $projectOut"

$metaPath = Join-Path $OutDir "decompile-meta.json"
$meta = [ordered]@{
    game_version = $actualVersion
    assembly_path = $assemblyPath
    assembly_bytes = $assemblyInfo.Length
    assembly_sha256 = $actualSha256.ToLowerInvariant()
    ilspycmd_version = $IlspyCmdVersion
    ilspycmd_cli_output = $cliVersionOut
    ilspy_gui_version = $IlspyGuiVersion
    ilspy_gui_exe = $guiExe
    decompiled_project_dir = $projectOut
    cs_file_count = $csCount
    generated_at = (Get-Date).ToString("o")
}
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8
Write-Host "[decompile] Wrote metadata stamp: $metaPath"
