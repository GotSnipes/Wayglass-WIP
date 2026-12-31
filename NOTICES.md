# Wayglass 2.0.18 credits and notices

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.

The [project license](LICENSE) covers original Wayglass code. Third-party projects retain their own terms. See [Third-party license texts](THIRD-PARTY-LICENSES.txt) for the complete notices that accompany these components. Keep both files with distributed copies.

## Specialty stash references

The [slot map](data/trade/stash.tsv) uses visible stash layouts, including the illustrated 0.5 layouts in [VULKK’s PoE2 stash tab guide](https://vulkk.com/2025/02/20/path-of-exile-2-stash-tabs-explained/) and later in-game views. Additional references include [Grinding Gear Games’ showcase](https://www.youtube.com/watch?v=jRN0k_l2qQE) and PoE2DB’s [Runes](https://poe2db.tw/us/Rune), [Ritual](https://poe2db.tw/us/Ritual) and [Expedition](https://poe2db.tw/us/Expedition) pages. The table contains page names, coordinates and item names. Reference screenshots and extracted game assets are excluded from the release. The original stash ornaments were generated with Google Gemini’s Nano Banana using public layout images as visual references.

## Tools that shaped Wayglass

### StashSage

[StashSage](https://github.com/rheinze08/StashSage) by Budodude provides the [v1.0.6 mobile data pack](https://github.com/rheinze08/StashSage/releases/tag/v1.0.6). Wayglass uses numeric feature data, scaling weights and comparison prices from the Conquerors of Wraeclast snapshot. The local Rust implementation calculates its own nearest-neighbor median and quartiles. See [source, limitations, data checks and license](data/ESTIMATES.md).

### Exiled Exchange 2

Thank you to Kvan7 and the [Exiled Exchange 2 contributors](https://github.com/Kvan7/Exiled-Exchange-2) for their work on Path of Exile 2 item checking. Their workflow inspired the shortcut for checking a hovered item, selecting modifiers and opening a matching trade search.

Wayglass also uses two concrete derivatives of the English data in Exiled Exchange 2 version 1.0.101. [items.tsv](data/trade/items.tsv) contains item names, categories and search tags. [stats.tsv](data/trade/stats.tsv) contains modifier matchers, trade IDs and matching rules. These tables incorporate category mappings from the Exiled Exchange 2 renderer. Its example item formats also informed the test fixtures. See [how the tables were compiled](data/trade/README.md).

Wayglass implements its Windows interface, item parser and trade query builder in Rust. It does not bundle the Exiled Exchange 2 application, its Electron runtime or its game icons. Exiled Exchange 2 is a fork of [Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade). The [accompanying MIT notice](data/trade/LICENSE) credits Alexander Drozdov.

### PoE Overlay

[PoE Overlay](https://www.poeoverlay.com/) by [Kyusung Interactive](https://www.poeoverlay.com/about) inspired the idea of viewing item information in a compact panel while playing. This is a design credit only. Wayglass includes no PoE Overlay code, artwork or data.

## Build and modifier data

- [Path of Building Community for PoE2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2) provides the published passive trees, geometry and gem records used to build the [passive and skill dictionaries](data/passives/README.md). The [project’s MIT notice](data/passives/LICENSE) credits David Gowor. Wayglass reads [saved defensive values](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/Build.lua#L1122-L1186) from a player’s export. The [display definitions](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/BuildDisplayStats.lua) and [defence calculations](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua) informed the [snapshot reader](src/pob.rs) and [local estimates](MECHANICS.md#maximum-hit). Wayglass does not bundle or run PoB2’s Lua calculation engine.
- [RePoE fork for PoE2](https://github.com/repoe-fork/poe2) publishes the modifier reference behind the Abyss catalogue and ordinary Well ranges. The [upstream license](https://github.com/repoe-fork/poe2/blob/master/LICENSE.txt) is reproduced as published, including the placeholders in its copyright line. [PoE2DB](https://poe2db.tw/us/Desecrated_Modifiers) helped verify the displayed ranges. The [trade dictionary notes](data/trade/README.md) identify the snapshot and transformations.
- The Waystone rules and reconstructed clipboard examples adapt earlier Wayglass work. [Fixture notes](data/stone/fixtures.json) identify the Exiled Exchange 2 item format and [Waystone modifier examples](https://poexile.com/farming/waystones/) used for testing.

## Game content and graphics

Path of Exile 2, its game content, names, trademarks and descriptions belong to Grinding Gear Games or their respective owners. The upstream software licenses do not grant rights to the underlying game content. The distribution includes no item icons from Grinding Gear Games. Users may supply local PNGs as described in the [player guide](GUIDE.md#optional-currency-artwork). The game’s currency designs remain the property of Grinding Gear Games and are outside the Wayglass software license.

The interface uses native Rust drawing and original artwork. Google Gemini (Nano Banana) assisted with material and frame designs for the Well, the passive tree, Waystones, equipment and workshop panels. The interface uses native text and interactive controls. Reference screenshots are excluded from the software.

## Currency Exchange and trade

Wayglass uses [Grinding Gear Games’ public Currency Exchange history](https://www.pathofexile.com/developer/docs/reference#currency-exchange) for hourly rates and traded quantities. The request identifies the last completed UTC hour. Wayglass selects the league and item locally from the returned market totals. No account, character, clipboard text or item details are sent in the request.

The [exchange dictionary](data/trade/exchange.tsv) pairs English names from the Exiled Exchange 2 item data with [RePoE base item identifiers](https://repoe-fork.github.io/poe2/base_items.json). Shared currency IDs were checked against [Path of Building Community’s currency table](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Data/CurrencyNames.lua). The [dictionary notes](data/trade/README.md) record source checksums.

Wayglass checks items and constructs listing filters locally. Choosing to view matching listings opens the [official trade site](https://www.pathofexile.com/trade2) in the browser. Other external links also open in the browser.

## Build dependencies

[Cargo.lock](Cargo.lock) pins the Rust packages. [Third-party license texts](THIRD-PARTY-LICENSES.txt) lists the packages, versions and license expressions, including build tools and dependencies for other targets. It also includes MinGW-w64, Winpthreads and GCC runtime notices for the Windows GNU build.
