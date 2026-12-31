# English item and modifier dictionaries

Wayglass embeds these six tables for local matching. Updates to the game can change the available modifiers and ranges. An unknown line never creates an automatic trade filter.

## Exiled Exchange 2

[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) version 1.0.101 supplied the English matchers and category mappings. Its [MIT notice](LICENSE) accompanies the derived tables.

| File | Rows | Inputs and fields |
| --- | ---: | --- |
| [items.tsv](items.tsv) | 4,535 | Derived from `data/en/items.ndjson` and the renderer's trade category mapping. Each row contains display name, namespace, craft category or unique base, trade category, trade tag and optional canonical English name. Icons and asset URLs are omitted. |
| [stats.tsv](stats.tsv) | 11,895 | Derived from `data/en/stats.ndjson`. Each row contains a lowercase matcher, modifier type, trade ID, preferred numeric direction, flags, an optional fixed or selection value and a category selector. |

The flags 1, 2, 4, 8 and 16 encode negation, inversion, options, alternative IDs and decimal precision. Item class, modifier type or the exact unique name can disambiguate a matcher. Wayglass computes supported aggregate filters in Rust.

## RePoE modifier data

[RePoE's PoE2 export](https://github.com/repoe-fork/poe2) supplied the [modifier records](https://repoe-fork.github.io/poe2/mods.json) on 28 December 2026 UTC. The source SHA-256 is `B543A47E497260C38B918EA5C409B4C17366CAB0D022EB7D57E278E1685E4AF7`. The [published MIT notice](https://github.com/repoe-fork/poe2/blob/master/LICENSE.txt) is included in [Third-party license texts](../../THIRD-PARTY-LICENSES.txt).

- [abyss.tsv](abyss.tsv) contains 466 modifier records from the desecrated domain. The conversion omitted two internal map placeholders and two zero-value passive overrides. Each row gives source ID, item family, affix, name, modifier level, positive base-weight flag and displayed effect. A vertical bar separates hybrid lines. The catalogue retains zero-weight records as reference entries. [PoE2DB's Desecrated Modifiers](https://poe2db.tw/us/Desecrated_Modifiers) and [Heart of the Well](https://poe2db.tw/us/Heart_of_the_Well) helped check values, including a missing 3–6% minion area line.
- [well.tsv](well.tsv) groups 1,397 numeric tier variants into 420 ordinary item templates. The inputs are prefixes and suffixes with positive equipment or regular jewel weights. Essence-only records are excluded. `E` indicates equipment and `J` a regular jewel. Each `#` takes the next range from a comma-separated tuple. A slash separates alternative tuples and a single hyphen means the effect is fixed.

The [catalogue](../../src/abyss.rs) and [visible choice matcher](../../src/well_match.rs) serve different purposes. The catalogue also includes Genesis and radius-jewel records. The automatic matcher leaves those and zero-weight records out. Matching a line cannot establish its eligibility on a particular item or the odds of revealing it.

## Currency Exchange identifiers

[exchange.tsv](exchange.tsv) maps English names to exchange item identifiers. The initial lookup combined [items.tsv](items.tsv) with the public [RePoE base item export](https://repoe-fork.github.io/poe2/base_items.json) and checked shared identifiers against [Path of Building Community’s currency table](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Data/CurrencyNames.lua). Later additions include [Soul Core of Vizoma](https://poe2db.tw/us/Soul_Core_of_Vizoma) and [Call of the Shadows](https://poe2db.tw/us/Call_of_the_Shadows). A known identifier does not guarantee trades for a given league and hour.

| Public source | SHA-256 of the input used on 28 December 2026 UTC |
| --- | --- |
| RePoE `base_items.json` | `52F789882FDF7A8EC81A2E937C42C15D7AD7D14AFC74DB9D4CF5E93D709491FC` |
| Path of Building `CurrencyNames.lua` | `3523C373D328AE103527DD9C23714BC44FDD1D331F504E0BCA45594507FC7246` |

The table contains no prices. The [exchange reader](../../src/exchange.rs) uses the latest completed hour from [GGG’s public PoE2 history](https://www.pathofexile.com/developer/docs/reference#currency-exchange). It matches the item and league locally. The app does not request individual listings from the exchange.

## Specialty stash slots

[stash.tsv](stash.tsv) maps 482 fixed positions across 12 pages. Each tab-separated row gives the internal page name, slot centre X and Y in an 850 × 850 square measured from the top left, and the exact English exchange name. The [stash lookup](../../src/exchange.rs) resolves [Expedition Logbook](https://poe2db.tw/us/Expedition_Logbook) and [An Audience with the King](https://poe2db.tw/us/An_Audience_with_the_King) only in fixed slots. These names are ambiguous in ordinary item searches. The table excludes the wide central Ritual slot and flexible storage. Check page geometry and item identity together when updating a layout. See [layout references](../../NOTICES.md#specialty-stash-references) and [supported pages](../../GUIDE.md#which-layouts-work).

Item and modifier text belongs to Grinding Gear Games or its respective owners. See [project credits and notices](../../NOTICES.md).
