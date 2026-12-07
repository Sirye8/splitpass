<#
.SYNOPSIS
Downloads the pinned engine binaries into windows/engines/.

.DESCRIPTION
Reads tools/engines.json, downloads each archive to a temp folder, checks its
SHA-256, and copies only the listed files into windows/engines/<engine>/,
checking each file's SHA-256 too. Files that are already present with the
right hash are left alone, so running the script again changes nothing.
Any mismatch stops the script with an error and leaves no partial file.

.PARAMETER Destination
Where to put the engines. Defaults to windows/engines next to this script.
#>
[CmdletBinding()]
param(
    [string]$Destination
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 leaves $PSScriptRoot empty in parameter defaults.
if (-not $Destination) {
    $Destination = Join-Path $PSScriptRoot '..\windows\engines'
}
$ProgressPreference = 'SilentlyContinue'

function Get-Sha256([string]$Path) {
    (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Test-FileHash([string]$Path, [string]$Expected) {
    (Test-Path -LiteralPath $Path) -and ((Get-Sha256 $Path) -eq $Expected)
}

$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'engines.json') | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$Destination = (Resolve-Path -LiteralPath $Destination).Path

foreach ($engine in $manifest.engines) {
    $label = "$($engine.name) $($engine.version)"
    $missing = @($engine.files | Where-Object {
        -not (Test-FileHash (Join-Path $Destination $_.to) $_.sha256)
    })
    if ($missing.Count -eq 0) {
        Write-Host "$label is up to date"
        continue
    }

    $work = Join-Path ([IO.Path]::GetTempPath()) ("splitpass-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        Write-Host "Downloading $label"
        $archive = Join-Path $work 'archive.zip'
        Invoke-WebRequest -Uri $engine.url -OutFile $archive -UseBasicParsing

        $actual = Get-Sha256 $archive
        if ($actual -ne $engine.sha256) {
            throw "SHA-256 mismatch for $($engine.url)`n  expected $($engine.sha256)`n  got      $actual"
        }

        $unpacked = Join-Path $work 'unpacked'
        Expand-Archive -LiteralPath $archive -DestinationPath $unpacked

        foreach ($file in $engine.files) {
            $source = Join-Path $unpacked $file.from
            if (-not (Test-Path -LiteralPath $source)) {
                throw "$($file.from) is missing from the $label archive"
            }
            $actual = Get-Sha256 $source
            if ($actual -ne $file.sha256) {
                throw "SHA-256 mismatch for $($file.from)`n  expected $($file.sha256)`n  got      $actual"
            }
        }

        # Every file checked out, so only now touch the destination.
        foreach ($file in $engine.files) {
            $target = Join-Path $Destination $file.to
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
            Copy-Item -LiteralPath (Join-Path $unpacked $file.from) -Destination $target -Force
            Write-Host "  $($file.to)"
        }
    }
    finally {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "Engines are in $Destination"
