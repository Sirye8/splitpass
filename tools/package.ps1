<#
.SYNOPSIS
Packs a release build into the setup file, the portable zip and their .sha256 files.

.DESCRIPTION
Both hold splitpass.exe, engines\, LICENSE, NOTICE and licenses\. The zip also
has portable.txt, which makes the app keep its settings in its own folder. The
setup file is splitpass.exe with the other files compressed behind it;
src/pack.rs describes the format and reads it.

Before packing, every engine file is checked against tools/engines.json, so a
release can never ship an engine the app itself would refuse to run.

.PARAMETER Output
Where to put the results. Defaults to dist\.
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
$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "(\d+\.\d+)').Matches[0].Groups[1].Value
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
$zip = Join-Path $Output "SplitPass-$version-portable.zip"
$setup = Join-Path $Output "SplitPass-$version-setup.exe"

# Name in the package -> file on disk. Only the pinned engine files, in case
# something else ended up in engines\.
$files = [ordered]@{}
foreach ($file in $manifest.engines.files) { $files["engines/$($file.to)"] = Join-Path $engines $file.to }
foreach ($file in Get-ChildItem -LiteralPath (Join-Path $root 'licenses') -File) { $files["licenses/$($file.Name)"] = $file.FullName }
foreach ($name in 'LICENSE', 'NOTICE') { $files[$name] = Join-Path $root $name }

# The portable zip. Entries are named by hand with '/': Compress-Archive and
# ZipFile on Windows PowerShell 5.1 write '\', which other unzip tools read as
# part of the file name instead of a folder.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
$archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
try {
    $all = [ordered]@{ 'splitpass.exe' = $exe; 'portable.txt' = Join-Path $root 'assets\portable.txt' }
    foreach ($name in $files.Keys) { $all[$name] = $files[$name] }
    foreach ($name in $all.Keys) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, $all[$name], "SplitPass/$name", [IO.Compression.CompressionLevel]::Optimal)
    }
}
finally {
    $archive.Dispose()
}

# The setup file, compressed by Windows itself (LZMS).
Add-Type -Namespace SplitPass -Name Lzms -MemberDefinition @'
[DllImport("cabinet.dll", SetLastError = true)]
public static extern bool CreateCompressor(uint algorithm, IntPtr routines, out IntPtr handle);
[DllImport("cabinet.dll", SetLastError = true)]
public static extern bool Compress(IntPtr handle, byte[] data, UIntPtr size, byte[] to, UIntPtr room, out UIntPtr used);
[DllImport("cabinet.dll")]
public static extern bool CloseCompressor(IntPtr handle);
'@
$plain = New-Object IO.MemoryStream
$writer = New-Object IO.BinaryWriter $plain
foreach ($name in $files.Keys) {
    foreach ($part in [Text.Encoding]::UTF8.GetBytes($name), [IO.File]::ReadAllBytes($files[$name])) {
        $writer.Write([uint64]$part.Length)
        $writer.Write([byte[]]$part)
    }
}
$writer.Flush()
$data = $plain.ToArray()
$packed = New-Object byte[] ($data.Length + 65536)
$handle = [IntPtr]::Zero
$used = [UIntPtr]::Zero
if (-not [SplitPass.Lzms]::CreateCompressor(5, [IntPtr]::Zero, [ref]$handle)) { throw "Windows couldn't start compressing." }
$ok = [SplitPass.Lzms]::Compress($handle, $data, [UIntPtr][uint64]$data.Length, $packed, [UIntPtr][uint64]$packed.Length, [ref]$used)
[void][SplitPass.Lzms]::CloseCompressor($handle)
if (-not $ok) { throw "Windows couldn't compress the setup file." }

$out = New-Object IO.BinaryWriter ([IO.File]::Create($setup))
try {
    $out.Write([IO.File]::ReadAllBytes($exe))
    $out.Write($packed, 0, [int]$used.ToUInt64())
    $out.Write($used.ToUInt64())
    $out.Write([uint64]$data.Length)
    $out.Write([Text.Encoding]::ASCII.GetBytes('SPLTPASS'))
}
finally {
    $out.Dispose()
}

foreach ($file in $setup, $zip) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    $name = Split-Path $file -Leaf
    # LF line ending and no BOM, so `sha256sum -c` works on it as-is.
    [IO.File]::WriteAllText("$file.sha256", "$hash  $name`n")
    Write-Host ('{0,6:N1} MB  {1}  {2}' -f ((Get-Item -LiteralPath $file).Length / 1MB), $name, $hash)
}
