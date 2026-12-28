# Wayglass 2.0.6 player guide

Extract the Windows ZIP and run **Wayglass.exe**. Right-click the icon in the Windows notification area, choose **Settings and league**, enter the exact league name and press **Enter**. Left-click the tray icon to open **Stash regex**. Choose **Exit Wayglass** from the right-click menu to quit.

## Optional currency artwork

Wayglass displays currency names by default. If you have permission to use local item icons, place transparent square PNGs in a folder named `Currency` beside `Wayglass.exe`. Restart Wayglass after changing them. It looks for `exa.png`, `chaos.png`, `divine.png`, `annul.png` and `gold.png`. Images should be 16–256 pixels on each side and at most 256 KiB. Missing or invalid images leave the text intact.

Gold is an item symbol only. The exchange calculator accepts Exalted, Chaos and Divine. Wayglass never searches the game installation for artwork.

## Your first check

1. With Path of Exile 2 in front, hover an item with English text and press **Ctrl+D**. The check uses a single tooltip copy and can replace the clipboard contents.
2. Select the modifiers that matter. Click a minimum or maximum to edit it and press **Enter** or **Tab** to save. Scroll to see more filters.
3. **Estimated price** uses the median of ten similar items in the bundled Conquerors of Wraeclast sample. The range covers the middle half. Other leagues or weak matches show an unavailable message. For supported exchange items, **Ctrl+D** requests the last complete hour of aggregate trading data.
4. Choose **View matches** to open the official trade site with your league, category or base, and selected filters. Review current listings there. Editing trade filters leaves the estimate based on the original tooltip.

**Last price check** restores the last successful item and its filters after an unreadable item or a Waystone check. Check the item name before opening trade.

**Ctrl+D → Compare** keeps your chosen pin state, including when switching rings. Read for as long as you like. An unpinned panel closes only after the pointer stays outside its 96-pixel margin for 2.5 seconds. The margin scales with your display. Moving back resets the countdown. A switch to another app hides the panel and returning to the game restores it. After switching back, move near the panel to re-enable pointer dismissal. Click a field to resume editing.

Use **Ctrl+Alt+D** or click the pin to keep a check open wherever the pointer goes. Some actions such as editing a filter or saving a snapshot pin the panel automatically. Click the pin again to allow automatic dismissal. Drag the title bar to move a panel. **Esc** cancels an edit or closes the panel. Hover a tray panel first.

| Shortcut | Action |
| --- | --- |
| **Ctrl+D** | Inspect the hovered item. An identified Waystone opens a compact card. |
| **Ctrl+Alt+D** | Pin the item check. |
| **F6** | Open pinned Waystone details from the card. Press again to close. |
| **F7** | Open similar Waystones on the official trade site from a card or its details. |
| **Ctrl+Alt+W** | Show weapon DPS before character and skill effects. |
| **Ctrl+Alt+G** | With inventory open, review gear, damage and defences. |
| **Ctrl+Alt+T** | With the passive tree open, review passives or plan a route. |
| **Ctrl+Alt+A** | Scan the revealed Well of Souls choices once. |
| **Ctrl+Alt+Space** | Open **Settings and league**. |

For **Ctrl+Alt+D** and **Ctrl+Alt+W**, keep the pointer still over the item and release **Alt** within 1.2 seconds. Moving first cancels the check. Use **Ctrl+Alt+F8** for passives only when Wayglass offers it after a shortcut conflict. If Windows blocks both passive shortcuts, right-click the tray icon and choose **Passive tree report** to read the saved build without placing markers. Normal **Ctrl+C** and **Shift+Space** stay free.

## Items and Waystones

- **Value** divides the whole order price by the number of items. Enter your own rates in Exalted per Chaos and Exalted per Divine or choose **Hourly rates** for the previous complete UTC hour. Once all prices convert to Exalted, the pasted list sorts by cost per item. See [price formats and examples](TRADE.md#paste-prices).
- **Waystone details** show rewards and risk. Right-click the tray icon and choose **Waystone searches** to return to the last Waystone. **Similar**, **All mods** and **Same tier** open different searches on the official trade site. Review dangerous modifiers before running a map.
- **Stash regex** builds a search string. Choose **Use latest** or enter your own thresholds. Select **Copy regex** and paste the result into the stash search box.
- **Corruption** starts with the small camera at the top left of Price Check. Click it once before corrupting the identified item. Press **Esc**, corrupt the item yourself, then hover it and press **Ctrl+D**. A matching item with a new corruption opens the comparison once. **Saved** reopens the comparison and **Clear snapshot** returns to prices. If its name or rarity changed, choose **Saved** and verify both items yourself. One snapshot stays in memory until cleared or Wayglass exits.

## Check the Well of Souls

Reveal the choices, move the pointer off the text and press **Ctrl+Alt+A**. English Windows OCR reads one local image of the visible game area. Verify the wording and numbers. Clicks pass through to the game. A click, **Esc**, switching away or another shortcut dismisses the badges. Rescan after a reroll.

A brass marker shows a single clear roll’s position in its range. A **?** marks an uncertain reading or several possible ranges. Fixed, ambiguous and multi-roll choices have no position marker. A higher number can be worse.

Without English OCR, use **Ctrl+Alt+Space → Abyss**. Search by item and effect, for example **heart cooldown**. Use **Up** and **Down** to page through matches. **Tooltip range** comes from copied text. **Possible** and **Ambiguous** come from the bundled catalogue. Check the [range limitations](MECHANICS.md#abyss-ranges).

## Import a character

1. Copy a **Path of Building 2 export code** from PoB2 or your character page on poe.ninja. A profile URL alone saves a link in Wayglass.
2. Choose **Settings and league → Import PoB2** to read the code from your clipboard. Check the import date, weapon set and **Defences**.
3. **Upgrading from 2.0.3 or earlier?** Import again to load skill damage, max hits and resistance above cap where PoB2 reports them. Refresh after changing equipment, skills, passives or combat settings.

Wayglass keeps the last imported build review across restarts. A new import replaces it, resets manual defence edits and clears the gear plan.

### Skill damage and weapon DPS

After importing, open **Settings and league → Character → Damage** or choose **Build damage** in **Weapon DPS** (**Ctrl+Alt+W**). The damage tab shows the skill figures saved by PoB2 for that build and its combat settings. **Full DPS** already includes the contributions PoB2 counted. If you see **No damage values saved**, select your main skill in PoB2, include the desired groups in Full DPS, then export and import again.

**Weapon DPS** uses the hovered weapon’s attack speed and average hit. Hovering a replacement or planning a swap leaves the imported skill numbers unchanged. Equip the item in PoB2 to test its effect on your build.

### Compare and plan swaps

After importing your build, hover the replacement in game, press **Ctrl+D** and choose **Compare**. If the tooltip says **Unidentified**, identify the item in game first. You don’t need a price estimate or a trade search.

**Last checked** is the item under your pointer when you pressed **Ctrl+D**. **PoB2 equipped** is the matching item from your last PoB2 import. For a ring, select the ring slot you’d replace. **Change** shows the difference in direct resistance bonuses in percentage points. Open **Defences** to review your build, then choose **‹ Result** to return to the comparison.

Choose **Plan swap** for each replacement. Reusing a slot replaces its planned item. Open **Settings and league → Character → Plan** (or **Gear plan**) to review the combined changes. **Last item** reopens the comparison for the last item checked with **Ctrl+D**. **Last price** returns to Price Check.

When available, **Over cap now** shows the spare resistance in your PoB2 import. **Effective loss** shows the estimated drop for one swap. The plan’s **Loss** uses that spare once per resistance across all swaps. For example, losing 12 points of fire resistance with 8 above cap costs 4 points. This assumes unchanged caps and scaling. **Check** or **Check PoB2** flags an uncertain effect.

- **Was** identifies the imported item. **Worn** marks unchanged slots. Scroll to see the rest.
- **Remove** restores one slot. **Clear plan** restores every slot. Exiting also clears the plan.
- **No PoB threshold** means the export lacked a usable attribute total or requirement. Check the proposed set in PoB2 before spending currency.

### Equipment and defences

Open inventory and press **Ctrl+Alt+G**. Hover a marker or choose a slot under **Gear**. Red suggests an unused bonus, amber invites review and green means the checks found no mismatch. If markers are offset, choose **Align**. Hover the helmet centre and press **Ctrl+Alt+G**, then repeat over the boots. **Reset slots** clears inventory alignment.

Under **Defences**, check life, energy shield, armour, capped resistances and additional physical reduction.

- **PoB2 max hit** and effective hit pool (**EHP**) use the exported settings where available. If only some max hits are available, **PoB2** and **Local** identify each row’s source.
- The **500**, **2,000** and **5,000** columns use local estimates of life and shield lost. Red marks lethal hits only when all max hits use the local model.
- Manual edits switch the table to local estimates. Editing the shared armour percentage overrides all three elemental shares. Choose **Restore** to clear that override. PoB2 values return once all inputs match the import again.

## Passive tree

Open the passive tree in PoE2. If you need to locate a passive, use the game’s search before starting a plan. Press **Ctrl+Alt+T**. Wayglass tries to match your imported build to the nodes on screen. After a pan or zoom, press the shortcut or choose **Rescan**. There are no calibration points to click. **Esc** or **×** closes the panel when you’re finished.

Each rescan shows a numbered result at the top of the panel. If Wayglass can’t match the view, zoom out until several allocated branches are visible and move any large tooltip away. Click **Map** under **Rings paused**, or **Open planning map** under **Tree not recognised**, to start immediately using your imported tree. **Use saved tree** opens the review.

- **Notables** toggles teal rings on allocated landmarks. Red suggests an unused bonus, amber invites review and **Spare stats** shows optional attribute choices. Check both weapon sets and shared requirements before refunding points.
- In **Report**, scroll past the findings for the small-passive count. If the report requests fresh checks, import a new PoB2 export once. **Path only** means a point with a potentially unused bonus may connect other allocations. Keep the link while checking any proposed detour.

### Measure or plan a route

1. Choose **Distance** and hover a notable. The starting node shown is the cheapest way in from your build. **Hold** freezes the measurement. **Hover** lets you try a different destination.
2. Click **Plan +** to keep that route as the first leg. Move onto the tree and wait for the **crosshair**. **Only click on the game tree while the crosshair is visible.** Click the next node, then another. Each stop updates the counter. Scrolling or switching windows ends picking. If the crosshair disappears, choose **Pick nodes** again or use **Map**. Right-click or press **Done** or **Esc** once to finish picking and keep the plan.
3. **Chain** continues from the last stop. **Branch** starts from the closest point on your imported build or planned path. Use **Pick nodes** to resume. To choose a different starting point, select **Clear** then **Pick start**, or use **Plan route** before hovering anything. **My build** starts from your allocated passives.
4. To move the game view, finish picking first. Pan or zoom, press **Ctrl+Alt+T**, then choose **Pick nodes**. The plan survives a missed scan while this panel stays open.
5. Use the arrows by the destination to review each leg. **Steps** lists its path. **Undo last** removes the newest stop. Closing the overlay, resizing the game window or importing a build clears the temporary plan. Wayglass treats **P** in the game as closing the tree, even in a game text field.

### Plan without a screen match

Choose **Map** in the route panel or **Open planning map** if detection fails. Drag to pan, scroll or use **−** and **+** to zoom, and select **Centre** to return to your build. Click a starting node or choose **My build**, then click as many destinations as you need, up to 64. The map uses your imported build and shares the route with the compact panel. **‹ Route** returns to that panel.

**Steps** and **travel** describe the selected segment. **Plan +N** is the whole route’s cost in distinct new points. A manually chosen start is assumed available. Pick **My build** for a plan connected to your character. A branch can reuse earlier points at no extra cost.

Wayglass draws a preview and never allocates points for you. Use click planning only while the Wayglass crosshair is visible. Outside picking mode, clicks on the tree go to PoE2. Ascendancies, jewel jumps and special allocation rules can change what’s reachable.

The overlay follows Windows display scaling. Controller menus use a different layout. The extra ring and expanded charm positions are approximate. See [calculations and marker limits](MECHANICS.md) and [trade filters](TRADE.md).
