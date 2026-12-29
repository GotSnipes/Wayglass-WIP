# Wayglass changelog

Changes since the published [2.0.6 release](https://github.com/GotSnipes/Wayglass-WIP/releases/tag/v2.0.6). See the [player guide](GUIDE.md) for current controls.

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

- Removed the standalone weapon and skill DPS calculator and its shortcut. **Character → Damage** still displays the figures saved in your PoB2 export. Comparing item rolls does not recalculate skill damage.
