# Wayglass changelog

Changes since the published [2.0.6 release](https://github.com/GotSnipes/Wayglass-WIP/releases/tag/v2.0.6). See the [player guide](GUIDE.md) for current controls.

## 2.0.19 — Stash pages and consistent controls

Both **Standard** and **Live Listings** include the following changes unless marked otherwise.

### Added

- Stash Value shows a short description of each page and supports optional local item icons. See the [player guide](GUIDE.md#optional-stash-icons) for filenames.
- Clearing a passive route requires a second press. Choosing another route action cancels the confirmation.

---

### Changed

- **Last stop** continues the route from your last destination. **Nearest** starts each new segment from the closest allocated or planned node. The first stop from **My build** still uses the nearest allocation.
- Gear tabs keep their positions after an import. The exchange calculator, gear plan and comparison panels keep common actions in consistent positions.
- Waystone search now labels the stricter option **Match filters**. Price Check shows a locked base as a label. In **Live Listings**, the button for opening prices stays in the same place when you switch back to the estimate.

---

### Removed

- Removed the generated stash crests and the “13 + 13” shorthand from the Breach page name. The layout still covers 13 regular and 13 refined Catalysts.

---

## 2.0.18 — Specialty stash pages and scan reliability

Both **Standard** and **Live Listings** include the following changes.

### Added

- **Essences** and **Ritual** bring Stash Value to 12 pages with 482 mapped positions. The wide Ritual key slot is excluded.
- **Paste image** reads a screenshot from the clipboard on request. If screen capture fails, press **Win+Shift+S**, select the full stash grid and click **Paste image**. Processing stays on your PC.

---

### Changed

- **Rescan** checks the stash side of the game. A window over the inventory on the right no longer blocks an otherwise visible stash. Covered areas are excluded from capture.
- Updated **Soul Cores**, **Runes**, **Kalguuran Runes**, **Idols**, **Ancient Augments**, **Expedition** and **Breach** positions. Breach uses the 13 + 13 Catalyst layout. Review any older slot assignments.
- Improved recognition of tightly cropped pages, pale icon highlights and clipped digits. Check **Qty** against the game before relying on a subtotal. Blank or unpriced slots contribute nothing.
- Pricing skips empty slots and accepts rate replies that arrived while you were editing. After a failed scan, correcting one stack keeps the **Last subtotal** warning until a fresh scan succeeds.
- Wrapped bulk prices and ambiguous conditional resistance bonuses now get stricter checks. Fixed shortcut hints, unnecessary map redraws and mouse input staying registered after an interrupted tree scan.

---

### Removed

- Removed the two **Custom** pages. **Fix layout** still lets you correct individual slots on a supported page.

## 2.0.17 — Stash scanning and navigation

Both **Standard** and **Live Listings** include the following changes.

### Added

- **Set scan area** lets you draw a box around the item grid on a local picture of the stash. Use it only if automatic detection misses the grid or you are setting up a custom page.
- **Last subtotal** identifies results from a previous scan if the next attempt fails. Your counts and corrections stay available until a new scan succeeds.

---

### Changed

- Click **Rescan** with Wayglass in front of the visible game. The scanner checks the game window again and excludes covering windows from the picture.
- **Back** and **Esc** inside layout settings return one step at a time. Leaving settings restores the selected page, list position and counts.
- **Fix layout → Assign items** lets you correct a fixed slot by hovering its stack in PoE2 and pressing **Ctrl+F**. Existing saved positions still work.

---

### Removed

- Removed the **Align** and **Learn** buttons from the results view and the two corner hotkey prompts. Preset pages scan as soon as you choose one.

## 2.0.16 — Stash Value and adaptive prices

Both **Standard** and **Live Listings** include the following changes.

- Press **Ctrl+Alt+V** to scan a visible specialty stash page. Ten presets cover 333 mapped positions across Abyss, Breach, Expedition, Delirium, five Augment pages and Currency. Two custom pages support fixed slots you teach manually.
- Choose a page by its illustrated crest. The matching crest stays above the result, alignment and learning views. The Exchange panel also links to Stash Value.
- See a ranked stack list and the page subtotal in Exalted, Chaos and Divine. **Check qty** and **No rate** rows are excluded. Use **All slots** to review blanks, correct counts or exclude a slot with zero. **Rescan** replaces counts. **Rates** reprices them.
- Price Check now chooses a readable denomination for supported estimates and comparisons when rates are available. A rare check can fetch public currency ratios for that conversion. The underlying rare sample remains historical. Live Listings keeps the seller’s original ask.
- Counts and screen pixels stay local. Only learned item names, positions and calibration are saved for the scanner. No background scanning or account connection.
- **Limitations** — Presets reflect 0.5-era layouts. Breach requires 12 regular and 12 refined catalysts. Small counts, changed slot arrangements and unsupported items can make a subtotal incomplete. Check names and quantities before trading. [Player guide](GUIDE.md#value-a-specialty-stash-page).

Standard opens matches on the official site. Live Listings also offers manual in-panel searches via undocumented trade endpoints. [Read the differences and risks](GUIDE.md#choose-an-edition).

## 2.0.15 — Standard and Live Listings

- Removed the Character → Damage tab and its saved PoB2 skill and DPS figures. Existing profiles still load. Wayglass ignores old damage fields and omits them on the next save.
- Kept weapon comparison under **Ctrl+F → Compare**. Check damage ranges, attack speed and modifiers against equipped gear or use **Set reference** to compare two weapons without a build.
- Gear plans, passive reviews and defensive values from PoB2, including maximum hits and effective hit pool, remain available.

## 2.0.14 — Standard and Live Listings

- Removed routine activity and diagnostic logs. Errors appear in the overlay. Moved documentation screenshot generation into the test build.
- Limited clipboard reads during item checks, stopped reading previous clipboard text when copying a filter, and narrowed shortcut polling.
- Protected unreadable profiles from accidental replacement. Incomplete equipped item references now produce an import error. Seller notes are excluded from item comparisons and new gear imports.
- Fixed stale exchange quotes and ambiguous listing quantities. Live searches have a response deadline and respect longer server cooldowns.
- Preserved the selected ring through build imports and Back navigation. Corrected block and accuracy comparisons, uncertain rolls, and incomplete Chaos Inoculation defences.
- Fixed accidental double-click actions, planner recovery at the stop limit and the final drag position on the saved map. Escape and the passive-tree shortcut can dismiss a pending scan.
- Rejected pasted profile URLs with trailing prose and invalid item headings. Kept seller notes out of stack quantities and corruption snapshots.
- Fixed overlapping pasted-price clicks and stale hints after switching modes. Unavailable shortcuts now show a working fallback when available. Rapid clicks no longer trigger newly exposed actions on another panel.
- Kept the selected hand when clearing a temporary weapon reference. Saved weapons use the full copied tooltip limit, and unfinished modifier headers no longer count as complete gear.
- Rejected out-of-range Waystone filter entries instead of silently copying a different value. Corrected unidentified Waystone handling, shield estimates and stale Well results.

## 2.0.13 — Live Listings search fix (included in 2.0.14)

- Reduced the number of filters sent by **Live prices** and **Refresh**. The trade site had begun rejecting some ordinary item checks as too complex for guest searches (HTTP 400).
- Kept the selected roll thresholds in the search. Wayglass checks common exclusions and groups sellers locally before calculating prices. The panel counts the sampled asks used for the median. A sample can contain fewer than ten eligible offers.
- Added guidance when the trade site still rejects a complex search. **View matches** keeps the complete filter set. This fix first shipped locally and is included in the public 2.0.14 Live Listings download.

## 2.0.12 — Currency exchange and two Windows editions

**Standard** includes local rare-item estimates, **View matches** in your browser and hourly currency returns. **Live Listings** adds current asking prices inside Price Check. Choose Standard if you prefer to avoid direct requests to the trade website’s undocumented search and fetch endpoints. Both editions use the same local profile. Exit Wayglass before switching editions.

**Live Listings** adds **Live prices**, local paging and a manual **Refresh** button. The first two accepted refreshes have no extra delay beyond the normal two-second spacing and any server limits. Wait 15 seconds for the third, 30 for the fourth and 60 for each further refresh. The sequence resets after two minutes without an accepted refresh. Longer server waits take priority.

[Exiled Exchange 2](https://kvan7.github.io/Exiled-Exchange-2/faq) and [Windhover](https://github.com/Hawkeye2303/Windhover) also offer in-app price checks. We found no public confirmation of written permission for those checks. Private agreements may exist. We found [reports of rate limiting](https://github.com/Kvan7/Exiled-Exchange-2/issues/1001) and no verified account ban solely for a routine manual Exiled Exchange 2 lookup in the reports reviewed. That evidence is too limited to estimate account risk.

[GGG’s developer policy](https://www.pathofexile.com/developer/docs#available-resources) prohibits reverse engineering undocumented endpoints. Its [Terms of Use, section 7](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) restrict website data extraction and reverse engineering without prior written approval. Wayglass has no such approval. Manual requests and cooldowns reduce traffic. They cannot guarantee account safety.

### Added

- **Value** shows what one item and the whole stack would have returned in Exalted, Chaos and Divine Orbs during the last complete UTC hour in your league.
- Each row distinguishes direct trades, converted estimates, currency you already hold and missing prices. Only comparable direct markets qualify for the highest return. A tie, a missing cross rate or fewer than two direct markets leaves the ranking open.
- Edit the exchange quantity independently of the original price check and manual offer. Historical returns can differ from current offers.

### Fixed

- Added elapsed time and network status to hourly checks. The panel stops waiting after 30 seconds, processes replies while hidden and redraws after focus returns.
- A passive rescan waits for the click to finish before asking the game for focus. Picking still requires a verified game view.
- Capture short **F6** and **F7** taps through temporary Windows shortcuts. Limit **F6** and **F7** to the active Waystone view so switching windows keeps those shortcuts out of unrelated apps.
- Update the stash regex character count as you edit the draft, including before you save it.
- Keep the saved passive map usable offline. Ignore clicks on nodes beyond the map edge, clear stale hover and drag state on focus loss, and let you pick a starting node when the import has no usable allocations.
- Combined requests for the same hour, dropped outdated responses and kept manually entered rates when the hour changes.

## 2.0.11 — Equipment comparison and reliability

### Added

- **Ctrl+F → Compare** pairs the last checked item with equipped gear from your active Path of Building 2 (PoB2) import. Choose the ring slot or weapon hand when several match. **Item stats** shows changes, new rolls and lost rolls across weapons, armour and jewellery.
- Compare two weapons without an import using **Set reference**. Clear it to return to equipped gear. A successful import or exiting Wayglass also clears the reference.

### Changed and fixed

- Switch between **Item stats** and **Resistances** without losing the comparison. Different weapon types can appear as **Preview only**. Reimport older builds if equipped properties are missing.
- Unpinned checks and comparisons wait for the pointer to enter before starting any dismissal countdown. Returning from another app restores the panel and resets that countdown. Switching ring slots preserves the pin state.
- Fixed incomplete corruption comparisons, wrapped price quantities, Waystone critical modifier checks, and misread grouped defence values.
- Improved panel borders and control spacing across display scales. The passive route map keeps its zoom when focusing a selected leg.

## 2.0.7–2.0.10 — Item checks and navigation

### Added

- The header **Back** button returns to the previous panel. Starting a new check resets navigation.
- **View matches** opens a filtered search in the official trade site. **Paste prices** can compare copied asks locally. In-panel requests are available only in Live Listings.

### Changed

- Item check moved from **Ctrl+D** to **Ctrl+F**, pin from **Ctrl+Alt+D** to **Ctrl+Alt+F**, and Well of Souls from **Ctrl+Alt+A** to **Ctrl+Alt+E**.
- The passive review separates character and tree details, explains missing allocations and offers a shorter import walkthrough. The tray’s **Passive tree report** opens the saved build if both passive shortcuts are unavailable.
- Passive plans check the imported allocations before restoring a route. Panning and rescanning preserve valid stops, and offscreen nodes no longer use up the visible marker limit.

### Removed

- Removed the standalone weapon and skill DPS calculator and its shortcut. That version retained a separate display of imported PoB2 damage figures until 2.0.15.
