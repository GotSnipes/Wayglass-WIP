<h1 align="center">Wayglass</h1>

<p align="center">A free, open-source Path of Exile 2 overlay for Windows x64 · Work in progress</p>

<p align="center">
  <a href="GUIDE.md">Player guide</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="https://github.com/GotSnipes/Wayglass-WIP/tree/main/docs">Screenshots</a> ·
  <a href="https://github.com/GotSnipes/Wayglass-WIP/releases">All releases</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

## Standard or Live Listings?

**Choose Standard** if you’re happy to check current offers in your browser. **Choose Live Listings** if you want to see sellers’ asking prices inside the game. Download one ZIP. Both contain the full Wayglass app.

| Wayglass 2.0.18 | Standard · Recommended | Live Listings |
| --- | --- | --- |
| Windows x64 | [Download Standard](https://github.com/GotSnipes/Wayglass-WIP/releases/download/v2.0.18/Wayglass-2.0.18-Standard-Windows-x64.zip) | [Download Live Listings](https://github.com/GotSnipes/Wayglass-WIP/releases/download/v2.0.18/Wayglass-2.0.18-Live-Listings-Windows-x64.zip) |
| Historical rare-item estimates in the overlay | Yes | Yes |
| **View matches** opens the official trade site with your filters | Yes | Yes |
| Fetch current asking prices inside the overlay | No | **Live prices** fetches up to 10 offers |
| Refresh those offers | Refresh the trade page in your browser | **Refresh** runs another search |
| Direct requests to the trade site’s undocumented search and fetch endpoints | No | Yes, on request |

The league name in the top-right corner of Price Check can say **Standard** in either edition. It tells you which league you’re searching.

**Both editions** include Stash Value, hourly currency returns, Waystone checks, stash filters, gear comparisons, passive route planning, corruption snapshots, Well of Souls ranges and Path of Building 2 (PoB2) build review.

> **Before choosing Live Listings**
>
> Wayglass has no written approval from Grinding Gear Games to use the undocumented trade endpoints. The account risk is unknown. [Read about the requests and limits](GUIDE.md#choose-an-edition).

## Your first price check

1. Extract your ZIP and run **Wayglass.exe**. Right-click the Wayglass icon in the Windows notification area, choose **Settings and league**, enter your exact league name and press **Enter**.
2. With PoE2 in front, hover an identified item with an English tooltip and press **Ctrl+F**. This can replace your clipboard contents.
3. Choose the rolls you care about. In either edition, select **View matches** to search the official trade site. In Live Listings, select **Live prices** on supported items to see offers without leaving the game.

**Estimated price** comes from ten similar items in a [historical Conquerors of Wraeclast sample](data/ESTIMATES.md). Wayglass shows it only for supported rare equipment in that league when it finds enough comparable rolls. The **Live prices** button fetches a sample of current asking prices. It doesn’t refresh automatically.

To switch editions, exit Wayglass from the tray before launching the other copy. Both use the same local profile.

## Value a stash page

Open a specialty tab in PoE2, move the pointer off the stacks and press **Ctrl+Alt+V**. Choose the matching page to scan it. **Rescan** reads the visible grid again. If screen capture fails, use **Win+Shift+S** to copy the entire square stash area, then select **Paste image**. [View all 12 layouts and scan tips](GUIDE.md#value-a-specialty-stash-page).

Wayglass shows the **same subtotal in Exalted, Chaos and Divine** and emphasizes the largest unit worth at least one whole orb. Price Check uses this scale when rates are available.

<table><tr><td width="50%"><img src="docs/StashPages.png" alt="Twelve illustrated stash page choices"></td><td width="50%"><img src="docs/Stash.png" alt="Abyss stash with sample stack quantities, values and a three-currency subtotal"></td></tr></table>

Wayglass maps 482 fixed slots across 12 pages, including Ritual and Essences. Check item names and counts in **All slots** before trading. **Check qty** means you need to enter a count. **No rate** means the hour has no usable price. Both are excluded from the subtotal. If the grid or item names are wrong, see [Fix layout](GUIDE.md#fix-a-stash-layout).

## Weapon comparisons, gear and defences

| What you want to check | What Wayglass shows |
| --- | --- |
| **Compare two weapons** | **Ctrl+F → Compare** shows item properties such as damage ranges, attack speed and modifiers. Use **Set reference** to compare two weapons without importing a build. |
| **Plan gear upgrades** | **Compare → Plan swap** combines changes to attributes and resistances across several replacements. |
| **Check survivability** | **Defences** estimates damage from incoming hits and displays maximum hits and effective hit pool when PoB2 provides them. |

**Compare** shows the stats on each weapon. For character or skill DPS, equip the replacement in Path of Building 2.

To import a build, copy your PoB2 export code and choose **Settings and league → Import PoB2**. Wayglass keeps that snapshot across restarts. Pasting a poe.ninja profile URL saves a link only.

## Other in-game tools

- **Currency exchange** — Hover a stack and choose **Ctrl+F → Value**. Compare returns in Exalted, Chaos and Divine using the last complete hour of trades. Only direct trades count toward the best return.
- **Passive routes** — Open the passive tree and press **Ctrl+Alt+T**. Choose **Open planning map** if the overlay can’t match the screen. Select **My build** and click destinations to count the points required. Wayglass never allocates points.
- **Corruption comparison** — Select the camera in Price Check before corrupting an item. Press **Esc**, corrupt it in game, then check it again with **Ctrl+F** to see visible changes to rolls, sockets and item status.

## In-game shortcuts

Keep the game in front. Left-click the tray icon for **Stash regex** or right-click for **Exit Wayglass**.

| Shortcut | Action |
| --- | --- |
| **Ctrl+Alt+V** | Value a visible specialty stash page or rescan the selected page. |
| **Ctrl+F** · **Ctrl+Alt+F** | Inspect the item under your pointer or pin the check. Use **Value** for exchange returns and **Calculator** for manual offers. |
| **F6** · **F7** | From a Waystone card, toggle details or open similar Waystones on the trade site. |
| **Ctrl+Alt+G** | Open inventory first. Review gear, defences and maximum hits. |
| **Ctrl+Alt+T** | With the passive tree open, scan or rescan it to review passives, measure a route or plan branches. |
| **Ctrl+Alt+E** | Read revealed Well of Souls choices once using optional English Windows OCR. |
| **Ctrl+Alt+Space** · **Esc** | Open settings or dismiss a panel. |

For **Ctrl+Alt+F**, hold the pointer still over the item and release **Alt** within 1.2 seconds.

[All controls and route planning](GUIDE.md) · [Trade and Value](TRADE.md) · [Calculations and limits](MECHANICS.md)

## Privacy and connections

Wayglass writes no activity or error logs. Errors appear in the overlay.

Live Listings sends your league and selected filters to the trade website when you request listings. It uses no login cookies. [See how manual refresh works](TRADE.md#live-listings).

Rare-item estimates and pasted-price comparisons run locally. **View matches** opens the official trade site in your browser with the league and filters in the URL. A saved poe.ninja link also opens on request.

Scanning priced stash stacks, checking a supported exchange item, converting an eligible rare estimate without manual rates or choosing **Hourly rates** can request [Grinding Gear Games’ public exchange history](https://www.pathofexile.com/developer/docs/reference#currency-exchange) for the last complete UTC hour. The request contains no item, league, account or build details. Wayglass selects your league locally. Historical rates can differ from current offers.

Item checks may replace clipboard contents. Stash, passive and Well checks inspect the visible game area locally. Only **Paste image** reads a stash picture from the clipboard. Wayglass never reads game files or game memory. Settings, assigned item names, scan areas, fixed slot positions and the imported review stay in `%APPDATA%\Wayglass Community\profile.json`. Stash images and counts, pasted prices, gear plans and corruption snapshots are never saved to your profile.

The Windows download uses currency names. [Optional local icons](GUIDE.md#optional-currency-artwork) appear beside the same values without changing how prices are calculated.

## Build from source

The `main` branch builds Standard. For the optional edition use the [Live Listings source](https://github.com/GotSnipes/Wayglass-WIP/tree/live-listings-2.0.18).

Wayglass is written in Rust. Install [rustup](https://rustup.rs/) and x64 MinGW-w64 with MSVCRT. Put `gcc.exe` and GNU `windres.exe` on your PATH. Open PowerShell in the repository root and fetch the locked dependencies.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
cargo fetch --locked
```

In the same terminal, choose one build.

- **Build, test and render previews** with English Windows OCR installed. Run `.\build.ps1 -Render`. The script runs the tests offline and checks sample panels in a temporary folder. Tool hashes may differ from the reference build.
- **Build only** with or without OCR. Run the two commands below. The manual **Abyss** catalogue works without OCR.

```powershell
$env:RUSTFLAGS = '-C link-self-contained=no'
cargo build --locked --offline --release --bin wayglass
```

Both options produce `target\release\wayglass.exe`. Run it directly or copy the executable to another folder.

## Credits and license

- **[StashSage](https://github.com/rheinze08/StashSage)** by Budodude supplies the numeric comparisons for local rare-item pricing. Wayglass calculates the median and quartiles in Rust. See [sample dates, matching criteria, credits and refresh instructions](data/ESTIMATES.md).
- **[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2)** by Kvan7 and contributors supplied the English item and modifier data behind the [trade dictionaries](data/trade/README.md) and inspired the item filter workflow.
- **[PoE Overlay](https://github.com/Kyusung4698/PoE-Overlay)** by [Kyusung Interactive](https://www.poeoverlay.com/about) inspired the compact in-game panels. This credit is for design inspiration only.
- **[Path of Building Community](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)** supplied passive trees and skill tags. Its calculations informed the defence estimates.
- **[RePoE fork for PoE2](https://github.com/repoe-fork/poe2)** supplied modifier records for Abyss and ordinary roll ranges. [PoE2DB](https://poe2db.tw/us/Desecrated_Modifiers) helped verify the ranges.

The [MIT license](LICENSE) covers original Wayglass code. Third-party materials retain their own terms. See the [credits](NOTICES.md) and [third-party licenses](THIRD-PARTY-LICENSES.txt).

## Contributing

[Report a bug](https://github.com/GotSnipes/Wayglass-WIP/issues) with the steps, Windows version, display scale and an anonymized example. Keep build exports, account details and credentials private. For pull requests, describe the change and the checks you ran.

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
