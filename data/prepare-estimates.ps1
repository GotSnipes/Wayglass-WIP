# Offline, reproducible conversion of the StashSage v1.0.6 mobile data archive.
# Use the published numerical tables only. No Python or serialized objects.
param([Parameter(Mandatory)] [string]$Archive)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$expected = '21ECFC082603E3AA30B41C0E8BA160EE454323F1CB58CEFC1469749756ED7AA8'
if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $expected) { throw 'Unexpected data pack' }
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Archive).ProviderPath)
$mem = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($mem)
try {
    $writer.Write([Text.Encoding]::ASCII.GetBytes('WGP1'))
    $root = 'assets/models/conquerors-of-wraeclast'
    $segments = @($zip.Entries | Where-Object { $_.FullName -cmatch "^$root/[a-z0-9_-]+/model\.json$" } | ForEach-Object { $_.FullName.Split('/')[3] })
    if ($segments.Count -ne 68) { throw 'Unexpected layout' }
    [Array]::Sort($segments, [StringComparer]::Ordinal)
    $total = 0
    foreach ($key in $segments) {
        if ($key.StartsWith('waystone_')) { continue }
        $name = [Text.Encoding]::ASCII.GetBytes($key)
        $writer.Write([byte]$name.Length)
        $writer.Write($name)
        $data = [IO.MemoryStream]::new()
        $stream = [IO.Compression.DeflateStream]::new($data, [IO.Compression.CompressionLevel]::Optimal, $true)
        try {
            foreach ($file in 'model.json','knn.f32','prices.f32') {
                $entry = $zip.GetEntry("$root/$key/$file")
                if (!$entry -or $entry.Length -le 0 -or $entry.Length -gt 17MB) { throw 'Table length' }
                if ($file -eq 'prices.f32') { $total += $entry.Length/4 }
                if ($file -eq 'model.json') {
                    # Retain only numerical inference inputs and segment identity.
                    # Upstream debug paths and unused algorithms have no place here.
                    $reader=[IO.StreamReader]::new($entry.Open())
                    try { $k=($reader.ReadToEnd()|ConvertFrom-Json -AsHashtable).knn } finally { $reader.Dispose() }
                    $snapshot=$k.training_conversion_snapshot
                    $meta=[ordered]@{ knn=[ordered]@{
                        features=$k.features; rows=$k.rows; k=$k.k; tie_policy=$k.tie_policy
                        mean=$k.mean; scale=$k.scale; sqrt_weights=$k.sqrt_weights
                        training_conversion_snapshot=[ordered]@{
                            conversions=@{ league=$snapshot.conversions.league }
                            context=[ordered]@{ category=$snapshot.context.category; segment=$snapshot.context.segment }
                        }
                    }}
                    $bytes=[Text.Encoding]::UTF8.GetBytes(($meta|ConvertTo-Json -Depth 10 -Compress))
                    $writer.Write([int]$bytes.Length)
                    $stream.Write($bytes,0,$bytes.Length)
                    continue
                }
                $writer.Write([int]$entry.Length)
                $read = $entry.Open()
                try { $read.CopyTo($stream) } finally { $read.Dispose() }
            }
        } finally { $stream.Dispose() }
        $writer.Write([int]$data.Length)
        $data.WriteTo($mem)
        $data.Dispose()
    }
    $writer.Flush()
    $file = Join-Path $PSScriptRoot 'estimates.bin'
    [IO.File]::WriteAllBytes($file, $mem.ToArray())
    "Wrote $total comparison rows, $($mem.Length) bytes."
} finally {
    $writer.Dispose()
    $mem.Dispose()
    $zip.Dispose()
}
