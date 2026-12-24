<#
.SYNOPSIS
Packs a release build into the portable zip and its .sha256 file.

.DESCRIPTION
Puts splitpass.exe, engines\, LICENSE, NOTICE and licenses\ into
dist\SplitPass\, ready to run, zips that folder as splitpass-windows-x64.zip
and writes splitpass-windows-x64.zip.sha256 next to it in the usual
"<hash>  <file name>" format. Before packing, it checks every engine file
against tools/engines.json, so a release can never ship an engine the app
itself would refuse to run.

.PARAMETER Output
Where to put the result. Defaults to dist\.
#>
[CmdletBinding()]
param(
    [string]$Output
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 leaves $PSScriptRoot empty in parameter defaults.
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $Output) { $Output = Join-Path $root 'dist' }

$exe = Join-Path $root 'target\release\splitpass.exe'
$engines = Join-Path $root 'engines'
$name = 'splitpass-windows-x64.zip'
if (-not (Test-Path -LiteralPath $exe)) {
    throw "No splitpass.exe yet. Run 'cargo build --release' first."
}

# Every pinned engine file must be there, with the pinned hash.
$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'engines.json') | ConvertFrom-Json
foreach ($engine in $manifest.engines) {
    foreach ($file in $engine.files) {
        $path = Join-Path $engines $file.to
        if (-not (Test-Path -LiteralPath $path)) {
            throw "Missing $($file.to) in engines\. Run tools\fetch_engines.ps1 first."
        }
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
        if ($hash -ne $file.sha256) {
            throw "$($file.to) doesn't match its pinned hash."
        }
    }
}

New-Item -ItemType Directory -Force -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$app = Join-Path $Output 'SplitPass'
if (Test-Path -LiteralPath $app) { Remove-Item -LiteralPath $app -Recurse -Force }
New-Item -ItemType Directory -Path $app | Out-Null
Copy-Item -LiteralPath $exe, (Join-Path $root 'LICENSE'), (Join-Path $root 'NOTICE') -Destination $app
Copy-Item -LiteralPath (Join-Path $root 'licenses') -Destination $app -Recurse
# Only the pinned files, in case something else ended up in engines\.
foreach ($file in $manifest.engines.files) {
    $to = Join-Path (Join-Path $app 'engines') $file.to
    New-Item -ItemType Directory -Force -Path (Split-Path $to) | Out-Null
    Copy-Item -LiteralPath (Join-Path $engines $file.to) -Destination $to
}

$zip = Join-Path $Output $name
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
# Entries are named by hand with '/': Compress-Archive and ZipFile on Windows
# PowerShell 5.1 write '\', which other unzip tools read as part of the file
# name instead of a folder.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($file in Get-ChildItem -LiteralPath $app -Recurse -File) {
        $relative = $file.FullName.Substring($Output.TrimEnd('\').Length + 1).Replace('\', '/')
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
