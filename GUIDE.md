# Wayglass 2.0.19 player guide

## What stays on your PC

Wayglass saves settings, your optional character link and the imported build summary in `%APPDATA%\Wayglass Community\profile.json`. The file can contain equipment and passive choices. Wayglass ignores character DPS from older profiles and drops those fields the next time it saves. Keep it private. If Wayglass cannot read it at startup, it pauses saving until you resolve the problem and restart. If an older import included seller notes, reimport the build to replace the stored summary.

There is no activity log or error log. Errors appear in the panel. Item checks can replace the Windows clipboard. Copying a Waystone filter also replaces clipboard text. Wayglass does not keep a copy of the previous clipboard.

**Stash Value** reads the visible game window or a clipboard picture you choose with **Paste image**. Windows OCR reads the numbers locally. Wayglass saves scan areas and manual slot assignments in your profile. It never saves or uploads stash images or quantities. Windows clipboard history and Snipping Tool may keep copies according to your settings. **Assign items** replaces clipboard text just like an item check.

Both editions can request hourly rates. Only Live Listings can request in-panel trade results. The trade site receives search filters and league when you request listings. See [trade and privacy details](TRADE.md).

## Getting started

Extract the Windows ZIP and run **Wayglass.exe**. Right-click the icon in the Windows notification area, choose **Settings and league**, enter the exact league name and press **Enter**. Left-click the tray icon to open **Stash regex**. Choose **Exit Wayglass** from the right-click menu to quit.

## What changed

[Stash Value](#value-a-specialty-stash-page) adds **Ritual**, **Essences** and **Paste image**. The two Custom pages have been retired. Check your slot assignments after upgrading, especially on the updated Augments, Expedition and Breach pages. For one stack, use **Ctrl+F → Value**. The **←** button goes back one view. Each shortcut starts a fresh history. [Read the changelog](CHANGELOG.md).

## Choose an edition

**Standard** includes local rare-item estimates, **View matches** in your browser and hourly currency returns. **Live Listings** adds current asking prices inside Price Check. Choose Standard if you prefer to avoid direct requests to the trade website’s undocumented search and fetch endpoints. Both editions use the same local profile. Exit Wayglass before switching editions.

In Live Listings, press **Ctrl+F** on identified rare equipment or a supported magic or unique item. Choose **Live prices**. The panel shows up to ten asks, three at a time. Use the arrows or wheel to browse the same results. **Refresh** runs one search with your current filters. Nothing polls in the background.

The median uses eligible offers from a sample of up to ten. If the search exceeds the guest filter limit, uncheck a less important roll and choose **Live prices** again, or use **View matches** to keep the full search.

The first two accepted refreshes have no extra delay beyond the normal two-second spacing and any server limits. Wait 15 seconds for the third, 30 for the fourth and 60 for each further refresh. The sequence resets after two minutes without an accepted refresh. Longer server waits take priority.

[Exiled Exchange 2](https://kvan7.github.io/Exiled-Exchange-2/faq) and [Windhover](https://github.com/Hawkeye2303/Windhover) also offer in-app price checks. We found no public confirmation of written permission for those checks. Private agreements may exist. We found [reports of rate limiting](https://github.com/Kvan7/Exiled-Exchange-2/issues/1001) and no verified account ban solely for a routine manual Exiled Exchange 2 lookup in the reports reviewed. That evidence is too limited to estimate account risk.

[GGG’s developer policy](https://www.pathofexile.com/developer/docs#available-resources) prohibits reverse engineering undocumented endpoints. Its [Terms of Use, section 7](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) restrict website data extraction and reverse engineering without prior written approval. Wayglass has no such approval. Manual requests and cooldowns reduce traffic. They cannot guarantee account safety.

See the [listing example](docs/Listings.png) and [trade guide](TRADE.md#live-listings) for details.

## Optional currency artwork

Wayglass displays currency names by default. If you have permission to use local item icons, place transparent square PNGs in a folder named `Currency` beside `Wayglass.exe`. Restart Wayglass after changing them. It looks for `exa.png`, `chaos.png`, `divine.png`, `annul.png` and `gold.png`. Images should be 16–256 pixels on each side and at most 256 KiB. Missing or invalid images leave the text intact.

### Optional stash icons

Page names and descriptions work without icons. To add your own icons, use the same PNG limits as above and place files you have permission to use in a `Stash` folder beside `Wayglass.exe`. Restart Wayglass. These images only identify pages in the overlay and do not affect counting or pricing.

| Page | Filename | Page | Filename |
| --- | --- | --- | --- |
| Currency | `currency.png` | Essences | `essences.png` |
| Abyss | `abyss.png` | Breach | `breach.png` |
| Expedition | `expedition.png` | Delirium | `delirium.png` |
| Ritual | `ritual.png` | Runes | `runes.png` |
| Kalguuran Runes | `kalguuran.png` | Soul Cores | `cores.png` |
| Idols | `idols.png` | Ancient Augments | `ancient.png` |

Gold is an item symbol only. The exchange calculator accepts Exalted, Chaos and Divine. Wayglass never searches the game installation for artwork.

## Your first check

1. With Path of Exile 2 in front, hover an item with English text and press **Ctrl+F**. The check uses a single tooltip copy and can replace the clipboard contents.
2. Select the modifiers that matter. Click a minimum or maximum to edit it and press **Enter** or **Tab** to save. Scroll to see more filters.
3. **Estimated price** uses the median of ten similar items in the bundled Conquerors of Wraeclast sample. The range covers the middle half. Other leagues or weak matches show an unavailable message. For supported exchange items, **Ctrl+F** requests the last complete hour of aggregate trading data.
4. Choose **View matches** to open the official trade site with your league, category or base, and selected filters. Review current listings there. Editing trade filters leaves the estimate based on the original tooltip.

**Last price check** restores the last successful item and its filters after an unreadable item or a Waystone check. Check the item name before opening trade.

**Ctrl+F → Compare** keeps your chosen pin state, including when switching rings. Read for as long as you like. An unpinned price or comparison panel waits for you to enter it first. It closes only after the pointer stays outside its 96-pixel margin for 2.5 seconds. The margin scales with your display. Moving back resets the countdown. A switch to another app hides the panel and returning to the game restores it. After switching back, move into the panel to re-enable pointer dismissal. Click a field to resume editing.

Use **Ctrl+Alt+F** or click the pin to keep a check open wherever the pointer goes. Some actions such as editing a filter or saving a snapshot pin the panel automatically. Click the pin again to allow automatic dismissal. Drag the title bar to move a panel. **Esc** backs out of a picker, cancels an edit or closes the panel. Hover a tray panel first.

| Shortcut | Action |
| --- | --- |
| **Ctrl+F** | Inspect the hovered item. An identified Waystone opens a compact card. |
| **Ctrl+Alt+F** | Pin the item check. |
| **F6** | Open pinned Waystone details from the card. Press again to close. |
| **F7** | Open similar Waystones on the official trade site from a card or its details. |
| **Ctrl+Alt+G** | With inventory open, review gear and defences. |
| **Ctrl+Alt+T** | With the passive tree open, review passives or plan a route. |
| **Ctrl+Alt+E** | Scan the revealed Well of Souls choices once. |
| **Ctrl+Alt+V** | Open Stash Value. With a page selected, rescan it. |
| **Ctrl+Alt+Space** | Open **Settings and league**. |

With the game in focus and a Waystone card or its details visible, tap **F6** or **F7** without modifiers. Release the key before pressing it again. These shortcuts are active only in that Waystone view.

For **Ctrl+Alt+F**, keep the pointer still over the item and release **Alt** within 1.2 seconds. Moving first cancels the check. Use **Ctrl+Alt+F8** for passives only when Wayglass offers it after a shortcut conflict. If Windows blocks both passive shortcuts, right-click the tray icon and choose **Passive tree report** to read the saved build without placing markers. Normal **Ctrl+C** and **Shift+Space** stay free.

## Value a specialty stash page

1. Check your league in **Ctrl+Alt+Space**. Open a specialty stash in PoE2 and select the exact page you want to value. Leave upgrade mode, clear any search that dims items and move the pointer off the stacks so no tooltip covers them.
2. Press **Ctrl+Alt+V** in PoE2. Move Wayglass clear of the stash and choose the matching page. The scan starts automatically. You can click **Rescan** from Wayglass while the grid stays visible.
3. Review the **Qty** column against the game. Click a count, type the whole quantity and press **Enter**. Enter **0** to exclude a slot. **Check qty** marks a possible stack whose count could not be read. Type its count to include it. Use **All slots** to inspect every mapped position, including blanks the reader may have missed. Use the arrows to page through the list and **Stacks** to return to the value ranking.
4. Read **Page subtotal** in Exalted, Chaos and Divine. These are three ways to express the same amount. Only stacks with a count and a usable hourly price contribute. A dash means a value is unavailable. Check how many stacks were priced before relying on the subtotal.
5. Choose **Rates** to reprice the current counts when the UTC hour changes or if pricing times out. **Rescan** or **Ctrl+Alt+V** reads the screen again. A successful scan replaces manual counts. If it fails, **Last subtotal** refers to the previous counts. To switch pages, choose **‹ Pages** and match the new page in the game.

**If the screen scan fails**, keep the matching page selected. Press **Win+Shift+S** and drag around the whole square stash area, including the category buttons and all empty slots. Leave a little margin on each side. Keep the image at its original size. The picture must be at least 450 × 450 pixels. If the square grid is less than about 515 pixels wide, enlarge it in the game or enter counts by hand. Once the copy finishes, click **Paste image**. This reads the copied picture once and ignores your saved scan area. Use **Rates** to retry pricing without replacing these counts. **Rescan** returns to the live screen.

![Stash page picker](docs/StashPages.png)

![Stash Value with sample rates and counts](docs/Stash.png)

### Which layouts work?

Wayglass maps 482 positions across 12 pages. It identifies an item by its slot. A different layout can attach the wrong name to a readable count. Check labels and quantities in **All slots**.

| In the game | Choose in Wayglass |
| --- | --- |
| League stash | **Abyss**, **Breach**, **Expedition**, **Delirium** or **Ritual** |
| Augments | **Basic Runes**, **Kalguuran Runes**, **Soul Cores**, **Idols** or **Ancient Augments** |
| Currency and crafting | **Currency** or **Essences** |

- **Breach** requires 13 regular and 13 refined catalysts, including the Necrotic pair. Skip the older 12 + 12 layout and Wombgifts, where numbers can be levels.
- **Ritual** skips the wide central Head of the King slot.
- **All slots** lists mapped positions only. Ordinary stash grids, gear and flexible slots have no fixed item identity and are unsupported.

### Fix a stash layout

For a preset page, try **Rescan** first. If just one count is wrong, click the number to correct it. Open **Fix layout** only when the grid or item names are wrong.

- **Set scan area** shows a still picture inside Wayglass. Drag around the square containing all the item slots, including empty ones. Leave out the tab names and search bar. Check the outline, then choose **Save and rescan**. If the game size or UI scale changes, select the area again.
- **Assign items** corrects a missing or misnamed item. Hover the middle of its stack in PoE2 and press **Ctrl+F** once. Repeat only for slots that need correcting. This replaces the clipboard text and requires an English item in the exchange catalogue. Choose **Done** to see your totals.
- **After upgrading**, recheck manual item assignments. Wayglass ignores older assignments on the revised Basic Runes, Kalguuran Runes, Soul Cores, Idols, Expedition and Breach layouts. Saved scan areas are separate.
- **Back** or **Esc** inside these settings goes up one step. Confirm **Reset this page** twice to forget only that page’s saved area and item positions.

![Optional scan area and fixed slot controls](docs/StashLayout.png)

### How currency values are chosen

Wayglass uses the last complete UTC hour of trading for your league. A stash scan shares one hourly snapshot across all stacks. The estimate uses the market with the most units of each item traded against the three currencies. Wayglass adds unrounded stack values in Exalted, then converts the subtotal where rates are available. Unreadable counts, unmapped items and stacks without a conversion to Exalted are excluded. Actual offers can differ.

For a compact price, Wayglass prefers Divine when the amount reaches one Divine, then Chaos when it reaches one Chaos, then Exalted. A unit price and a stack total can use different currencies. The highlighted unit makes the amount easier to read. **Best direct** in Currency Exchange is a separate comparison of actual trade returns.

For eligible rare equipment, Price Check can request hourly conversion rates automatically when you have no custom rates. The median and range still come from the historical StashSage sample. They share one currency and stay in Exalted when the other rates are unavailable.

## Compare a stack or check an order

[Example with 20 Orbs of Augmentation](docs/Exchange.png)

1. Hover a supported exchange item, press **Ctrl+F** and choose **Value**. Currency Exchange starts with the checked item and stack size. A pasted order opens **Calculator** instead. Choose **Exchange** to see stack returns.
2. Enter a full English name under **Item to exchange** and press **Enter**. Set **Quantity** to 1–1,000,000 whole items. Clear the name and press **Enter** to restore the original item and quantity. A fresh **Ctrl+F** also resets the exchange fields, even on the same item.
3. Compare **Per item** and **Est. return** in Exalted, Chaos and Divine. **Direct** uses trades in that pair. **Converted** estimates through another currency. **Already held** means you started with that currency. **Best direct** highlights the strongest comparable return in Exalted during the last complete UTC hour. Check current offers before trading.
4. The status shows elapsed seconds. You can use **Calculator** while waiting. The panel stops waiting after 30 seconds. Use **Calculator** for manual rates or retry with **Hourly rates** after the cooldown. Temporary network errors can be cached for a minute.

**Calculator** keeps the original order separate from your exchange preview. Enter the total for the whole lot and choose its currency. Choose **Exchange** to return to stack returns or **‹ Price check** to return to the inspected item.

## Items and Waystones

- **Calculator** divides the whole order price by the number of items. Enter your own rates in Exalted per Chaos and Exalted per Divine or choose **Hourly rates** for the previous complete UTC hour. Once all prices convert to Exalted, the pasted list sorts by cost per item. See [price formats and examples](TRADE.md#paste-prices).
- **Waystone details** show rewards and risk. Right-click the tray icon and choose **Waystone searches** to return to the last Waystone. **Similar**, **Match filters** and **Same tier** open different searches on the official trade site. Review dangerous modifiers before running a map.
- **Stash regex** builds a search string. Choose **Use latest** or enter your own thresholds. The preview and character count update as you type. Keep the draft within 250 characters. Press **Enter**, then select **Copy regex** and paste the result into the stash search box.
- **Corruption** starts with the small camera at the top left of Price Check. Click it once before corrupting the identified item. Press **Esc**, corrupt the item yourself, then hover it and press **Ctrl+F**. A matching item with a new corruption opens the comparison once. **Saved** reopens the comparison and **Clear snapshot** returns to prices. If its name or rarity changed, choose **Saved** and verify both items yourself. One snapshot stays in memory until cleared or Wayglass exits.

## Check the Well of Souls

Reveal the choices, move the pointer off the text and press **Ctrl+Alt+E**. English Windows OCR reads one local image of the visible game area. Verify the wording and numbers. Clicks pass through to the game. A click, **Esc**, switching away or another shortcut dismisses the badges. Rescan after a reroll.

A brass marker shows a single clear roll’s position in its range. A **?** marks an uncertain reading or several possible ranges. Fixed, ambiguous and multi-roll choices have no position marker. A higher number can be worse.

Without English OCR, use **Ctrl+Alt+Space → Abyss**. Search by item and effect, for example **heart cooldown**. Use **Up** and **Down** to page through matches. **Tooltip range** comes from copied text. **Possible** and **Ambiguous** come from the bundled catalogue. Check the [range limitations](MECHANICS.md#abyss-ranges).

## Import a character

1. Copy a **Path of Building 2 export code** from PoB2 or your character page on poe.ninja. A profile URL alone saves a link in Wayglass.
2. Choose **Settings and league → Import PoB2** to read the code from your clipboard. Check the import date, weapon set and **Defences**.
3. **Upgrading from 2.0.3 or earlier?** Import again to load max hits and resistance above cap where PoB2 reports them. Refresh after changing equipment, skills, passives or combat settings.

Wayglass keeps the last imported build review across restarts. A new import replaces it, resets manual defence edits and clears the gear plan.

### Compare and plan swaps

After importing your build, hover the replacement in game, press **Ctrl+F** and choose **Compare**. If the tooltip says **Unidentified**, identify the item in game first. You don’t need a price estimate or a trade search.

**Last checked** is the item you inspected with **Ctrl+F**. **PoB2 equipped** is from the active set in your last import. Select the ring slot or weapon hand you want to replace when several match. **Item stat** shows rolls specific to the item, such as physical damage ranges and attack speed on a bow, charm slots on a belt or Spirit on an amulet. Scroll to see more. **Change** is the new value minus the old value. **New** and **Lost** identify modifiers on just one item. A dash can mean a property was unavailable. Reimport older builds if properties are missing.

Choose **Resistances** for direct resistance changes and estimated losses after spare resistance. Use **Item stats** to return. Open **Defences** to review the build, then choose **‹ Result** to return to the comparison.

To compare two weapons without an import, check the first weapon with **Ctrl+F → Compare → Set reference**. Check the second with **Ctrl+F → Compare**. **Clear ref.** restores the equipped comparison. A successful import or exit also clears the saved reference. A different weapon type can appear as **Preview only**. Check both hands in PoB2 before switching types. Wayglass compares the weapons themselves. Use PoB2 to see how a swap affects character or skill DPS.

Choose **Plan swap** for each replacement. Reusing a slot replaces its planned item. Open **Settings and league → Character → Gear plan** to review the combined changes. **Compare** reopens the comparison for the last item checked with **Ctrl+F**. **Price check** returns to Price Check.

When available, **Over cap now** shows the spare resistance in your PoB2 import. **Effective loss** shows the estimated drop for one swap. The plan’s **Loss** uses that spare once per resistance across all swaps. For example, losing 12 points of fire resistance with 8 above cap costs 4 points. This assumes unchanged caps and scaling. **Check** or **Check PoB2** flags an uncertain effect.

- **Was** identifies the imported item. **Worn** marks unchanged slots. Scroll to see the rest.
- **Remove** restores one slot. **Clear plan** restores every slot. Exiting also clears the plan.
- **No PoB threshold** means the export lacked a usable attribute total or requirement. Check the proposed set in PoB2 before spending currency.

### Equipment and defences

Open inventory and press **Ctrl+Alt+G**. Hover a marker or choose a slot under **Equipment**. Red suggests an unused bonus, amber invites review and green means the checks found no mismatch. If markers are offset, choose **Align**. Hover the helmet centre and press **Ctrl+Alt+G**, then repeat over the boots. **Reset slots** clears inventory alignment.

Under **Defences**, check life, energy shield, armour, capped resistances and additional physical reduction.

- **PoB2 max hit** and effective hit pool (**EHP**) use the exported settings where available. If only some max hits are available, **PoB2** and **Local** identify each row’s source.
- The **500**, **2,000** and **5,000** columns use local estimates of life and shield lost. Red marks lethal hits only when all max hits use the local model.
- Manual edits switch the table to local estimates. Editing the shared armour percentage overrides all three elemental shares. Choose **Restore** to clear that override. PoB2 values return once all inputs match the import again.

## Passive tree

Open the passive tree in PoE2. If you need to locate a passive, use the game’s search before starting a plan. Press **Ctrl+Alt+T**. Wayglass tries to match your imported build to the nodes on screen. After a pan or zoom, press the shortcut or choose **Rescan**. There are no calibration points to click. **Esc** or **×** closes the panel when you’re finished.

Each rescan shows a numbered result at the top of the panel. If Wayglass can’t match the view, zoom out until several allocated branches are visible and move any large tooltip away. Click **Map** under **Rings paused**, or **Open planning map** under **Tree not recognised**, to start immediately using your imported tree. **Use saved tree** opens the review.

- **Notables** toggles teal rings on allocated landmarks. Red suggests an unused bonus, amber invites review and **Spare stats** shows optional attribute choices. At most 90 rings appear on screen at once; the panel notes when some are omitted. Check both weapon sets and shared requirements before refunding points.
- In **Report**, scroll past the findings for the small-passive count. If the report requests fresh checks, import a new PoB2 export once. **Path only** means a point with a potentially unused bonus may connect other allocations. Keep the link while checking any proposed detour.

### Measure or plan a route

1. Choose **Distance** and hover a notable. The starting node shown is the cheapest way in from your build. **Hold** freezes the measurement. **Hover** lets you try a different destination.
2. Click **Plan +** to keep that route as the first leg. Move onto the tree and wait for the **crosshair**. **Only click on the game tree while the crosshair is visible.** Click the next node, then another. Each stop updates the counter. Scrolling or switching windows ends picking. If the crosshair disappears, choose **Pick nodes** again or use **Map**. Right-click or press **Done** or **Esc** once to finish picking and keep the plan.
3. **Last stop** continues from the last stop. **Nearest** finds the fewest steps from any allocated or planned node. When starting from **My build**, both modes use the nearest allocation for the first stop. Use **Pick nodes** to resume. To choose a different starting point, press **Clear** twice, then choose **Pick start**, or use **Plan route** before hovering anything. **My build** starts from your allocated passives.
4. To move the game view, finish picking first. Pan or zoom, press **Ctrl+Alt+T**, then choose **Pick nodes**. The plan survives a missed scan while this panel stays open.
5. Use the arrows by the destination to review each leg. **Steps** lists its path; on legs with reused steps, **already allocated** / **owned** counts only imported nodes on that path, excluding its start, any chosen detached start and earlier planned legs. **Undo last** removes the newest stop. Closing the overlay, resizing the game window or importing a build clears the temporary plan. Wayglass treats **P** in the game as closing the tree, even in a game text field.

### Plan without a screen match

With a supported imported tree, you can plan on the saved map without a scan. A screen match is needed to place rings or pick nodes on the game screen. Choose **Map** in the route panel or **Open planning map** if detection fails. Drag to pan, scroll or use **−** and **+** to zoom, and choose **Focus** to centre the selected route leg, start or measured target at your current zoom. Without a target, **Centre** returns to your build. Click a starting node or choose **My build**, then click as many destinations as you need, up to 64. The map uses your imported build and shares the route with the compact panel. **‹ Route** returns to that panel.

Use **‹** and **›** on the map to focus the previous or next leg without changing zoom. The selected-leg counter and **travel** describe the same leg on the map and in the compact panel. Reopening a plan or rescanning the same build keeps the selected leg and zoom. **Plan +N** is the whole route’s cost in distinct new points. A manually chosen start is assumed available. Pick **My build** for a plan connected to your character. A branch can reuse earlier points at no extra cost.

Wayglass draws a preview and never allocates points for you. Use click planning only while the Wayglass crosshair is visible. Outside picking mode, clicks on the tree go to PoE2. Ascendancies, jewel jumps and special allocation rules can change what’s reachable.

The overlay follows Windows display scaling. Controller menus use a different layout. The extra ring and expanded charm positions are approximate. See [calculations and marker limits](MECHANICS.md) and [trade filters](TRADE.md).
