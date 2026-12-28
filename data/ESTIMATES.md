# Local rare item estimates

Wayglass derives `data/estimates.bin` from [StashSage](https://github.com/rheinze08/StashSage) by **Budodude** (GitHub account **rheinze08**). The source is the [v1.0.6 release](https://github.com/rheinze08/StashSage/releases/tag/v1.0.6) of 27 December 2026. The estimator uses a fixed **Conquerors of Wraeclast** snapshot. The individual training conversion records are dated 27 December 2026 UTC. Individual observations may be older.

## How to read the range

For supported rare items, Wayglass matches recognized English tooltip values to the appropriate item category. It treats missing rolls as zero before applying the segment's centering, scaling and feature weights. It selects the ten closest rows by squared distance, breaking ties in source order. A check needs at least two usable features. Comparable values have the same sign and fall between one quarter and four times the copied value in magnitude. At least five neighbors must share two comparable features and reduce the squared error on observed features by at least 10% relative to an empty item.

The displayed range covers the **25th to 75th percentiles** of those ten recorded Exalted prices. The separate median averages the fifth and sixth prices in sorted order. The range can be wide. Similar items can differ in valuable rolls, and the samples may be old or repeated. These figures do not establish a current asking price or completed sale. Confirm important rolls and prices on the trade site.

The [Rust estimator](../src/estimate/neighbors.rs) runs locally. This calculation requires no credentials, network requests or game files. The conversion script selects only required numeric features, scaling parameters and category labels from `model.json`. It packs that metadata with `knn.f32` and `prices.f32` for 65 of 68 segments, omitting the three Waystone segments. Wayglass uses the nearest-neighbor metadata and numeric rows. It does not run StashSage, its tree models or its price calibration.

## Recreate the pinned data

1. Download [stashsage-mobile-pack-1.0.6.zip](https://github.com/rheinze08/StashSage/releases/download/v1.0.6/stashsage-mobile-pack-1.0.6.zip) into the directory **above** the repository. Leave it zipped. Check the 41,083,552-byte archive against the [upstream release metadata](https://api.github.com/repos/rheinze08/StashSage/releases/tags/v1.0.6).
2. From the repository root, run the following in PowerShell 7. [prepare-estimates.ps1](prepare-estimates.ps1) verifies the input hash before replacing `data/estimates.bin`.

```powershell
$archive = '..\stashsage-mobile-pack-1.0.6.zip'
Get-FileHash -LiteralPath $archive -Algorithm SHA256
.\data\prepare-estimates.ps1 -Archive $archive
Get-FileHash -LiteralPath .\data\estimates.bin -Algorithm SHA256
```

| File | SHA-256 |
| --- | --- |
| Original mobile ZIP | `21ECFC082603E3AA30B41C0E8BA160EE454323F1CB58CEFC1469749756ED7AA8` |
| Reference output, 805,260 rows and 19,542,656 bytes | `ECB0B453FC8E5FF419170FD5AE0E7955C8267B19A2EF716FDD3B20E36CA16858` |

Compression libraries can produce different output bytes. Investigate any mismatch and verify the source digest, layout, row counts and decoded tables before using the result.

For a newer snapshot, review the upstream license and release metadata, verify the new archive, then update the script's pinned digest, league path and layout checks as needed. Verify feature order, scaling and price units against known examples. Update the [league check](../src/estimate.rs), dates, hashes and tests together. Rebuild and test using the [project instructions](../README.md). The executable embeds the tables at build time.

## Attribution and redistribution

The [StashSage repository license at v1.0.6](https://github.com/rheinze08/StashSage/blob/v1.0.6/LICENSE) is reproduced below. The archive contains no separate dataset license. Confirm rights to redistribute the release data and underlying game material before sharing derived tables or a binary containing them. Keep the upstream notice with copies.

```text
MIT License

Copyright (c) 2026 Budodude

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
