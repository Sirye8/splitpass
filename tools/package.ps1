<#
.SYNOPSIS
Packs a release build into the portable zip and its .sha256 file.

.DESCRIPTION
Copies the built app (splitpass.exe, its DLLs, data\ and engines\) into a
SplitPass\ folder together with LICENSE, NOTICE and licenses\, zips it as
splitpass-windows-x64.zip and writes splitpass-windows-x64.zip.sha256 next to
it in the usual "<hash>  <file name>" format. Before packing, it checks every
engine file against tools/engines.json, so a release can never ship an engine
the app itself would refuse to run.

.PARAMETER Build
The release build folder. Defaults to build\windows\x64\runner\Release.

.PARAMETER Output
Where to put the zip and its checksum. Defaults to dist\.
#>
[CmdletBinding()]
param(
    [string]$Build,
    [string]$Output
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 leaves $PSScriptRoot empty in parameter defaults.
$root = Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')
if (-not $Build) { $Build = Join-Path $root 'build\windows\x64\runner\Release' }
if (-not $Output) { $Output = Join-Path $root 'dist' }

$name = 'splitpass-windows-x64.zip'
if (-not (Test-Path -LiteralPath (Join-Path $Build 'splitpass.exe'))) {
    throw "No splitpass.exe in $Build. Run 'flutter build windows --release' first."
}

# Every pinned engine file must be in the build, with the pinned hash.
$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'engines.json') | ConvertFrom-Json
foreach ($engine in $manifest.engines) {
    foreach ($file in $engine.files) {
        $path = Join-Path $Build (Join-Path 'engines' $file.to)
        if (-not (Test-Path -LiteralPath $path)) {
            throw "Missing $($file.to) in the build. Run tools\fetch_engines.ps1, then build again."
        }
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
        if ($hash -ne $file.sha256) {
            throw "$($file.to) in the build doesn't match its pinned hash."
        }
    }
}

$stage = Join-Path ([IO.Path]::GetTempPath()) ("splitpass-package-" + [Guid]::NewGuid())
$app = Join-Path $stage 'SplitPass'
try {
    New-Item -ItemType Directory -Force -Path $app | Out-Null
    Copy-Item -Path (Join-Path $Build '*') -Destination $app -Recurse
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE'), (Join-Path $root 'NOTICE') -Destination $app
    Copy-Item -LiteralPath (Join-Path $root 'licenses') -Destination $app -Recurse

    New-Item -ItemType Directory -Force -Path $Output | Out-Null
    $zip = Join-Path (Resolve-Path -LiteralPath $Output) $name
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
    # Entries are named by hand with '/': Compress-Archive and ZipFile on
    # Windows PowerShell 5.1 write '\', which other unzip tools read as part
    # of the file name instead of a folder.
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in Get-ChildItem -LiteralPath $app -Recurse -File) {
            $relative = $file.FullName.Substring($stage.Length + 1).Replace('\', '/')
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $file.FullName, $relative, [IO.Compression.CompressionLevel]::Optimal)
        }
    }
    finally {
        $archive.Dispose()
    }

    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
    # LF line ending and no BOM, so `sha256sum -c` works on it as-is.
    [IO.File]::WriteAllText("$zip.sha256", "$hash  $name`n")
    Write-Host "$name  $hash"
}
finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
