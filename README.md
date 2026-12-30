<h1 align="center">Wayglass</h1>

<p align="center"><strong>Work in progress</strong> · Open-source Path of Exile 2 overlay for Windows x64</p>

<p align="center">Check an item’s price, plan a passive route and see how your armour handles a hit.</p>

<p align="center">
  <a href="https://github.com/GotSnipes/Wayglass-WIP/releases/download/v2.0.14/Wayglass-2.0.14-Standard-Windows-x64.zip"><strong>Standard for Windows x64</strong></a> (recommended) ·
  <a href="https://github.com/GotSnipes/Wayglass-WIP/releases/download/v2.0.14/Wayglass-2.0.14-Live-Listings-Windows-x64.zip"><strong>Live Listings for Windows x64</strong></a> (optional)
</p>

<p align="center">
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="GUIDE.md">Player guide</a> ·
  <a href="https://github.com/GotSnipes/Wayglass-WIP/releases">All releases</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#credits-and-license">Credits and license</a>
</p>

<p align="center">
  <a href="docs/Check.png"><img src="docs/Check.png" width="27%" alt="Price Check with a 37 Exalted median and selected filters for a rare amulet"></a>
  <a href="docs/RouteMap.png"><img src="docs/RouteMap.png" width="42%" alt="Saved passive tree with three planned stops costing 15 new points"></a>
  <a href="docs/Defence.png"><img src="docs/Defence.png" width="27%" alt="Defences with armour, life and energy shield loss, and maximum hits from Path of Building 2"></a>
</p>

<p align="center">
  <a href="docs/Check.png">Price check</a> ·
  <a href="docs/RouteMap.png">Passive route map</a> ·
  <a href="docs/Defence.png">Armour and maximum hits</a>
</p>

<details>
<summary><strong>More example panels</strong></summary>

| Character | Items | Passive routes |
| --- | --- | --- |
| [Gear review](docs/Gear.png) | [Currency and stack value](docs/Value.png) | [Choose a start](docs/PlanStart.png) |
| [Compare a ring](docs/Swap.png) | [Price check](docs/Check.png) | [Chain or branch](docs/PlanClicks.png) |
| [Plan multiple swaps](docs/Plan.png) | [Before and after corruption](docs/Corruption.png) | [Review every step](docs/PlanSteps.png) |
| [Build damage](docs/Damage.png) | [Well of Souls](docs/Well.png) | [Measure distance](docs/Distance.png) |

</details>

## What changed in 2.0.14

- **Compare** remembers your selected ring or weapon through navigation and warns when a new build no longer has that slot.
- **Passive routes** keep the final position after a drag. A second click on a changing menu no longer removes a stop or opens a different control.
- **Live Listings** handles more guest searches that previously returned HTTP 400. It also distinguishes ordinary buyouts from bulk offers.

Neither edition writes an activity or error log. Errors appear in the overlay. [Read the full changelog](CHANGELOG.md).

## Start playing

**Standard** includes local rare-item estimates, **View matches** in your browser and hourly currency returns. **Live Listings** adds current asking prices inside Price Check. Choose Standard if you prefer to avoid direct requests to the trade website’s undocumented search and fetch endpoints. Both editions use the same local profile. Exit Wayglass before switching editions.

**Before choosing Live Listings**, read [how the editions differ](GUIDE.md#choose-an-edition). Live Listings uses an undocumented service without written GGG approval. Account risk is unknown.

1. Extract the ZIP you chose and run **Wayglass.exe**. The portable app runs from the Windows notification area.
2. Right-click the tray icon, choose **Settings and league**, enter your exact league name and press **Enter**.
3. With Path of Exile 2 in front, hover an item with English text and press **Ctrl+F**. This copies the tooltip and can replace your clipboard contents.
4. Choose the rolls that matter and select **View matches**. Your browser opens the official trade site with your league and filters.

**How reliable is the price?** The amulet above has a median of **37 Exalted**, but the middle half of recorded prices spans **8.5–202 Exalted**. Check the rolls on current listings before trading.

Wayglass compares supported rare equipment against ten similar items from a [historical Conquerors of Wraeclast sample](data/ESTIMATES.md). It skips estimates for other leagues and weak matches. The calculation runs locally without an account or API key.

**Before corrupting an item**, use the camera at the top left of Price Check to save a snapshot. Press **Esc**, corrupt the item in game, then hover it and press **Ctrl+F** again. The comparison highlights visible changes to rolls, sockets and item status.

## Use your build

Copy your **Path of Building 2 export code** and choose **Settings and league → Import PoB2**. The review stays available across restarts. Import a fresh code when your build changes. Pasting a poe.ninja profile URL saves a link only.

- To **plan a route**, open the game’s passive tree and press **Ctrl+Alt+T**. If Wayglass can’t match the screen, choose **Open planning map**. Select **My build** and click destinations to see the cost in new points. The [route planner](GUIDE.md#plan-without-a-screen-match) leaves your passives unchanged.
- To **compare gear**, hover a replacement, press **Ctrl+F** and choose **Compare → Plan swap**. Repeat for each replacement. The plan shows combined attribute changes and how much resistance you could lose after using any excess above your cap. Verify conditional bonuses and requirements before spending currency.
- Open **Character → Damage** for the [damage figures](MECHANICS.md#imported-pob2-damage) saved by PoB2. **Defences** shows armour and estimated hit damage. It uses PoB2’s maximum hits and effective hit pool when available.

## In-game shortcuts

Keep the game in front. Left-click the tray icon for **Stash regex** or right-click for **Exit Wayglass**.

| Shortcut | Action |
| --- | --- |
| **Ctrl+F** · **Ctrl+Alt+F** | Inspect the item under your pointer or pin the check. Use **Value** for exchange returns and **Calculator** for manual offers. |
| **F6** · **F7** | From a Waystone card, toggle details or open similar Waystones on the trade site. |
| **Ctrl+Alt+G** | Open inventory first. Review equipment, build damage and maximum hits. |
| **Ctrl+Alt+T** | With the passive tree open, scan or rescan it to review passives, measure a route or plan branches. |
| **Ctrl+Alt+E** | Read revealed Well of Souls choices once using optional English Windows OCR. |
| **Ctrl+Alt+Space** · **Esc** | Open settings or dismiss a panel. |

For **Ctrl+Alt+F**, hold the pointer still over the item and release **Alt** within 1.2 seconds.

[All controls and route planning](GUIDE.md) · [Trade and Value](TRADE.md) · [Calculations and limits](MECHANICS.md)

## Compare currency returns

Hover a stack, press **Ctrl+F**, then choose **Value**. Change the item name or quantity and press **Enter**. Wayglass compares actual trades from the last complete hour in your league. It shows each stack return in Exalted, Chaos and Divine, with the Exalted equivalent underneath. A converted estimate never wins the comparison.

[See an exchange example](docs/Exchange.png) · [Compare two weapons](docs/CompareBow.png) · [Check belt rolls](docs/CompareBelt.png) · [See all shortcuts](docs/Setup.png)

## Privacy and connections

Live Listings sends your league and selected filters to the trade website when you request listings. It uses no login cookies. [See how manual refresh works](TRADE.md#live-listings).

Rare-item estimates and pasted-price comparisons run locally. **View matches** opens the official trade site in your browser with the league and filters in the URL. A saved poe.ninja link also opens on request.

Checking a supported exchange item or choosing **Hourly rates** requests [Grinding Gear Games’ public exchange history](https://www.pathofexile.com/developer/docs/reference#currency-exchange) for the last complete UTC hour. The request contains no item, league, account or build details. Wayglass selects your league locally. Historical rates can differ from current offers.

Item checks may replace clipboard contents. Passive and Well checks inspect the visible game area locally. Wayglass never reads game files or game memory. Settings and the imported review stay in `%APPDATA%\Wayglass Community\profile.json`. Pasted prices, gear plans and corruption snapshots are never saved to your profile.

The Windows download uses currency names. [Optional local icons](GUIDE.md#optional-currency-artwork) appear beside the same values without changing how prices are calculated.

## Build from source

The `main` branch builds Standard. For the optional edition use the [Live Listings source](https://github.com/GotSnipes/Wayglass-WIP/tree/live-listings-2.0.14).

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
