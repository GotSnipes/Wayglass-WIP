# Wayglass 2.0.14 calculations

## Reading an English Waystone

**Total** adds Item Rarity, Monster Rarity, Monster Effectiveness and Pack Size once each. An absent value counts as zero. Waystone Drop Chance stays separate. An unidentified, unrevealed or contradictory copy produces no card.

**Rating** is a general preference score from 0 to 10. Start with Total ÷ 12, add up to 2.5 points from Item Rarity ÷ 15, and cap the result at 10. Subtract up to 5 points of risk. Each recognized modifier contributes once, scaled by its roll where applicable. Dangerous combinations add risk. The named modifier is the largest individual penalty. The displayed risk includes every penalty. Unknown modifiers contribute no risk, so review the original item before running it.

The four reconstructed copies in [fixtures.json](data/stone/fixtures.json) have totals of 85, 91, 47 and 111. Their expected ratings are 6.1, 7.3, 2.1 and 8.0. The [52 modifier rules](data/stone/mods.json) contain names, patterns, weights, example lines and supported trade IDs.

## Waystone searches

Wayglass builds the filters locally. Choosing a Waystone search or pressing **F7** opens your browser. The [official PoE2 trade search](https://www.pathofexile.com/trade2/search/poe2) opens with the selected league, exact tier, identified status, matching corruption and ascending instant-buy prices. A rare copy requires rare results.

| Search | Additional constraints |
| --- | --- |
| Similar | Apply the four reward minima. Require two matching affixes when three or more are mapped, one for one or two mapped affixes. A paired modifier counts once. |
| All mods | Require the mapped explicit filters and reward minima. Paired modifiers can add two filters. The search includes up to 12 explicit filters. |
| Same tier | Omit reward and affix thresholds. Retain the basic item filters. |

**Strictness** scales copied values from 0% to 125% in five-point steps. At 80%, a 22% roll becomes a minimum of 17% and a signed −38% roll becomes a maximum of −30%. At 0%, numeric thresholds disappear but modifier names still apply. Above 100%, some thresholds may exceed possible rolls. Special affix blocks and unsupported modifiers are omitted from explicit trade filters. Strictness leaves risk and Total unchanged.

**Stash regex** combines minimum percentages, tier, corruption and selected exclusions. Zero skips a numeric field. Remove a constraint if the result exceeds 250 characters. **Copy regex** replaces your current clipboard text.

## Rare equipment

Wayglass reads visible English properties and modifiers and finds similar items locally. The median estimates the price and the middle half of the sample shows how widely prices vary. Editing trade filters changes only the external search. See [estimation method and data limits](data/ESTIMATES.md).

## Value calculations

### Currency Exchange

For each **Direct** market, Wayglass divides the currency traded by the number of input items traded in that pair. If 200 items traded for 50 Chaos, the hourly average is 0.25 Chaos each. A stack of 20 returns an estimated 5 Chaos. The row shows 200 items traded regardless of your quantity. This count measures completed trades and says nothing about current stock.

**Converted** fills a missing pair using an available reference price and same-hour rates. **Already held** values the input currency at one of itself. A dash means no usable price. Only direct markets compete for **Best direct**. Wayglass needs at least two and an Exalted equivalent for every direct stack return. The leader must beat the runner-up by more than 0.1% and display a different amount. A rate of 0.25 Chaos each can also appear as 4 items for 1 Chaos.

The preview accepts 1–1,000,000 whole items. Changing its name or quantity leaves the original order intact. Returning to **Calculator** can fill blank rates from the checked item’s hourly data while preserving rates you typed. Elapsed time includes the wait for the lookup to start. After 30 seconds without a reply, retry manually or use the calculator.

### Calculator

**Calculator** checks the original order. It divides the total price by the number of items. For example, 12 Chaos for eight items costs 1.5 Chaos each. A valid copied stack supplies the starting count. An item without a stack line starts at one. A pasted price such as `~price 10/4 exalted` supplies a total of 10 and a lot size of 4. A plain price starts at one item. If the stack text is unclear, enter a quantity from 1 to 1,000,000.

Both optional exchange rates use Exalted as the common unit. Multiply a price in Chaos or Divine by the Exalted value of one unit of that currency. Divide the result by the Exalted value of one unit of the target currency. Exalted itself has a factor of 1. For example, at 150 Exalted per Divine and 10 Exalted per Chaos, 0.4 Divine equals 60 Exalted or 6 Chaos.

Enter your own rates or choose **Hourly rates** to load [GGG’s hourly Currency Exchange data](https://www.pathofexile.com/developer/docs/reference#currency-exchange). Wayglass selects your league locally. It calculates the rate from the quantities traded in each supported pair during the previous complete UTC hour. A missing direct rate may be calculated through the third currency. These estimates can differ from current offers.

Wayglass converts the whole order before dividing by the count. **≈** marks rounding for display. Pasted prices sort by unit cost when every row converts to Exalted. Otherwise the rows keep their original order. See the [trade guide](TRADE.md) for examples.

### Hourly comparison in Calculator

- For supported [exchange items](data/trade/exchange.tsv), Wayglass uses the direct Exalted, Chaos or Divine pair with the most units of that item traded. It divides the currency amount by the item count. Each reference currency has a value of one in its own units.
- **Volume** counts units of that item traded across all pairs for the selected league and hour. This can include trades outside the three reference currencies. Activity alone cannot establish a comparable price. A missing comparison does not imply zero trades.
- **Within 1%** means the entered unit price differs from the hourly reference by less than 1%. Differences of 1% or more appear as percentages above or below the reference. These numbers describe historical exchange trades. A seller can ask a different price.
- The timestamp marks the start of the last complete UTC hour. Wayglass reuses that hour’s data in memory. In **Calculator**, a successful **Hourly rates** lookup replaces both rates. Editing a rate clears the hourly item comparison. Downloaded rates expire at the next UTC hour. Choose **Hourly rates** again to refresh. Manual values survive the hour change.

## Imported PoB2 damage

After **Import PoB2**, open **Damage** (or **DPS** in the compact layout) to see the [results saved in your export](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/Build.lua#L1122-L1186). They reflect the skill, gear, enemy and combat settings you selected in Path of Building 2. Wayglass does not run PoB2’s calculation engine. To measure a gear upgrade, put the replacement into PoB2, keep the other settings fixed and compare the results there. Import a fresh export to update Wayglass.

| Reading | What PoB2 calculated |
| --- | --- |
| Full DPS | The [configured group total](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/Calcs.lua#L307-L466). It can already include minions, damage over time and culling. Only groups selected for Full DPS contribute. |
| Hit DPS | Damage from the selected skill’s hits per second, including chance to hit and hit rate. |
| Combined DPS | The selected skill’s combined output, including applicable damage over time. The DoT figure can already be part of this total. |
| Average hit | Damage for a successful hit, averaged across critical and ordinary hits. The separate combined average in PoB2’s average mode measures damage per use. Neither is a rate. |
| Minion DPS | The selected minion’s combined DPS, or its hit DPS when the combined field is absent. |

Wayglass keeps up to 12 of the largest exported contributions, including separate skill parts. PoB2 already multiplied each value by the displayed count. For example, a row labelled **3x** already covers all three. Adding these rows, the minion figure or the selected skill to Full DPS can count damage twice. Missing, conflicting or non-finite numbers stay unavailable. Older saved reviews may need a fresh import.

## Maximum hit

**Defences** uses PoB2’s [maximum hit for each damage type](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L3636-L3731) when the export provides a usable value. Wayglass estimates missing types locally when it has enough information. Mixed rows identify their source as **PoB2** or **Local**. Chaos Inoculation takes precedence over any finite chaos limit.

**PoB2 EHP** is [effective hit pool](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L3359-L3372), based on the average number of hits survived against the configured enemy. Use the maximum hit column to assess a single large hit. The 500, 2,000 and 5,000 columns always show local life and energy shield losses. Red marks a lethal example only when all available limits are local.

When your defence inputs differ from the import, Wayglass switches to local limits and hides PoB2 EHP. Matching all imported values again brings back the saved limits and EHP. If you edited **Armour to elements**, choose **Restore** to clear that override, even if you typed the original percentage.

### Local hit calculation

Use available life and energy shield, armour rating, and the effective fire, cold, lightning and chaos resistances shown after caps. Enter only **additional** physical damage reduction. The character sheet's estimated physical reduction already includes armour. Missing additional reduction defaults to zero.

**Armour to elements** shows the shared percentage of your armour that applies to all three elements. The table shows the final percentage for each damage type. Fire, cold and lightning each add their own bonuses to the shared percentage. Chaos only uses a specific chaos bonus. For example, a shared 50% and another 75% for cold give 50% fire, 125% cold and 50% lightning. These percentages determine how much armour is used in the formula below. They can exceed 100%. [Path of Building 2 adds these shares before calculating reduction](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L2496-L2504).

Wayglass prefers an explicit PoB2 player stat for each component, including an exported zero. Otherwise it estimates that component using supported permanent modifiers on active gear and allocated passives. This includes recognized anointments, selected passive variants and Hulking Form scaling of small passives. A **partial** estimate means a recognized condition or roll could not be resolved. Unknown or unsupported bonuses may also be absent. If no source is available, the calculator uses zero until you enter a value. Check the percentages against your build.

Editing the shared percentage overrides fire, cold and lightning together. **Restore** returns those three percentages to their imported values and leaves other defence edits intact. The chaos bonus is independent.

The local limit is the largest whole raw hit of a single type estimated to leave positive life. A 1,000-life character with no mitigation survives up to 999 physical damage. With 75% effective fire resistance and no other layers, the corresponding fire limit is 3,999.

- Armour reduction is applied armour ÷ (applied armour + 10 × raw hit). Add additional physical reduction for physical hits, up to 90% combined. Apply resistance separately. See [Path of Building 2 constants](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/Data.lua#L249-L265), its [mitigation calculation](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L438-L446) and the [damage order guide](https://mobalytics.gg/poe-2/guides/damage-defence-calc-order).
- A [chaos hit](https://poe2db.tw/us/Chaos_Damage) costs two energy shield per point until depleted, then one life per point. [Chaos Inoculation](https://poe2db.tw/Chaos_Inoculation) sets life to one and grants chaos immunity.

The calculation uses continuous damage. Game rounding can change the boundary. It assumes a single ordinary hit and excludes mixed types, penetration, overwhelm, conversion, conditional armour multipliers, armour from other defences, temporary damage modifiers, unusual shield rules, mana and other protection pools, avoidance, deflection, recovery and damage over time. For those cases review the full build in [Path of Building 2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2).

## Saved build and equipment markers

**Settings and league → Import PoB2** reads the export code from the clipboard. Gear, Defences, Damage and the passive report share one local snapshot. Tab changes and restarts retain it. A new import replaces the review, resets manual defence overrides and clears your gear plan. A profile URL saves a shortcut only. Always check the selected weapon set and the last import date before acting on a warning.

Markers refer to the last imported item set. The desktop mouse layout uses the right edge and height of the game client. See the [Mobalytics equipment guide](https://mobalytics.gg/poe-2/guides/equipment-guide) for the slot layout. Use **Align** if the standard markers are offset. The controller interface uses a different layout.

The optional third ring and [expanded charm slots](https://www.destructoid.com/how-to-unlock-all-six-charm-slots-in-path-of-exile-2/) use approximate positions. Wayglass assumes the third ring sits opposite the amulet and that four to six charms use [two rows between flasks](https://pob.codes/content/changelog). Verify the slot name in **Gear** if the layout differs.

Red marks identify likely unused bonuses. Amber marks invite review. Green means the supported checks found no mismatch. A missing or unrecognized skill can suppress compatibility checks. Gear hover summaries show up to two findings. Open **Gear** and choose a slot for its full review and recognized modifier lines.

## Resistance changes

Hover the candidate item, press **Ctrl+F** and choose **Compare**. Import a fresh PoB2 code after changing gear or weapon sets. **Equipped** uses the last imported active set. **New item** uses the current tooltip. An in-game change alone cannot update the saved set. Choose the ring to replace when several are equipped. Wayglass checks each category against equipped gear in the active set, including individual ring slots and matching hands. A different weapon type can be previewed without planning a swap or projecting a build loss. Off-hand equipment requires a matching category. Missing slots have no equipped comparison. For two weapon tooltips, use **Set reference** on the first weapon and check the second. **Clear ref.** restores the imported baseline. A successful reimport also clears the reference. Comparison does not support flasks, charms or jewels.

**Change** is the new item's direct modifier total minus the equipped item's total, in percentage points. Wayglass counts each supported implicit, rune and explicit roll once. Dual bonuses count for both listed types. All elemental resistance applies to Fire, Cold and Lightning. Chaos stays separate. Negative rolls reduce the total.

**Over cap now** is the spare resistance in the last PoB2 export. [PoB2 calculates it](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L933-L953) against each resistance’s actual cap. Zero spare can mean either at or below the cap. **Effective loss** subtracts that spare from a direct loss, down to zero. The estimate assumes caps and scaling stay fixed and respects the −200% resistance floor. It uses the imported values even after manual edits in **Defences**.

For example, swapping a +30% Fire resistance ring for a +10% ring costs 20 points from gear. With 12 points over the Fire cap, the estimated effective loss is 8. With 20 points over the cap, it is zero.

Wayglass estimates losses only. It skips chaos immunity, uncertain rolls and missing overcap values. Recognized cap changes, scaling or an unusable replacement can leave only the direct modifier comparison. When the saved defence totals are incomplete, Wayglass can still show a loss of zero if spare resistance covers the entire drop.

**Check** means a conditional effect, unresolved roll, override or incomplete import prevents a reliable comparison for that type. Maximum resistance changes are separate from direct rolls. The calculation excludes bonuses to other recipients, penetration and effects of your hits on enemies. It uses the displayed amounts without reapplying catalysts or scaling. Equipment multipliers, passives, temporary effects and changes to resistance caps can alter the outcome. Check uncapped values and requirements in game or in PoB2 before replacing the item.

## Gear plan and attribute requirements

**Plan swap** adds the selected replacement to a temporary copy of your imported equipment list. Each changed slot contributes its new rolls minus the original rolls once. **Compare** still uses the imported item. A new item check alone leaves the plan unchanged. **Remove** restores one slot. **Clear plan**, a successful build import or exiting Wayglass ends the plan.

- **Resistance change** adds the direct changes described above. The plan uses the imported spare resistance once per type, after all gains and losses. For example, two Fire losses of 8 points each against 10 spare give an estimated loss of 6. If one swap leaves Fire uncertain, the Fire total reads **Check**. Other types can still have known totals.
- **Strength**, **Dexterity** and **Intelligence** count supported flat bonuses and penalties, including paired attributes and all attributes. **Roll unclear** means an affected roll could not be resolved. Scaling, equipment order and changes to skills or passives can alter the result.
- **PoB 120 / 110 req.** shows the imported total and [PoB2’s adjusted requirement](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcPerform.lua#L2058-L2163) for that attribute across gear, gems and supports. All swaps share the same 10 spare points. Losing 6 Dexterity on each of two rings leaves an estimated 108, or **2 below PoB need**. The old requirement may itself belong to an item you plan to remove.
- **Check 119 to equip** means the projected amount without that replacement’s own bonus falls short of its printed requirement. This check relies on readable English requirements and the other planned changes. Confirm both weapon sets and skill requirements in PoB2.
- **No PoB threshold** appears when the saved review lacks a usable total and requirement pair or the requirement is zero. A fresh export can supply missing data. Manual defence edits cannot supply attribute requirements.

## Corruption snapshots

The camera button keeps the displayed fields of one identified item in memory. Use a complete English equipment, jewel or tablet tooltip. **Saved** compares that saved copy with the latest item check. The comparison skips requirements, price notes and hidden rolls. A different base, conflicting known item levels or different unique names prevent comparison. Even matching text cannot prove item identity.

**Status** covers rarity and visible states such as corruption. **Added** and **Removed** describe lines. **Roll** shows a changed value and **Changed** covers properties such as sockets and quality. Repeated or conflicting lines can produce **Check**. The comparison cannot identify which orb caused a change or recover an earlier hidden roll.

## Abyss ranges

At the Well of Souls, **Ctrl+Alt+E** runs one local Windows text recognition scan on the visible game area. It requires English recognition and clear, revealed text. The badges use the wording and numbers read from that single view. Overlapping tooltips, wrapping and display scale can cause missed or misread choices. Check each value before selecting. The display does not track changes continuously. Press the shortcut again after a reroll or use **Ctrl+Alt+Space → Abyss** to search manually.

The Well scan compares visible text and numbers with supported Abyss modifiers and [1,397 ordinary equipment and jewel tier variants](data/trade/well.tsv) grouped into 420 stat lines. Matching text alone cannot confirm the item base, item level or exact tier. A **?** marks a corrected or uncertain reading or multiple matching ranges. A position marker requires a single clear range with one variable roll. Fixed effects and choices with more than one variable roll have no single position.

The manual [Abyss catalogue](data/trade/abyss.tsv) contains 466 desecrated modifier records from the [RePoE 2 snapshot](https://repoe-fork.github.io/poe2/mods.json). Search uses all the words you enter. Confirm the source, prefix or suffix and modifier level. **Reference only** marks records with no positive base weight in the snapshot. The catalogue cannot predict which choices will appear or their odds.

**Tooltip range** uses the limits in the latest English item check. When the copy identifies desecrated modifiers, Wayglass focuses on those lines. With only a printed value, matching wording and numbers can suggest one **Possible** range or several **Ambiguous** ranges. Other items, affixes or scaling can explain similar wording. Unrevealed lines provide no roll.

For a roll of 14 in a range of 10–18, the position is (14 − 10) ÷ (18 − 10), or 50% from the low end. This measures distance between the bounds. It gives no probability or judgement of the effect’s value. An **Outside range** warning calls for checking the original text and scaling.

**Inputs and privacy.** The plan, corruption comparison and Abyss search run locally. They use the saved PoB2 review where needed, English item text from a manual check and the words you type. The Well shortcut also reads visible choice text on demand. These tools never read game files, equip gear or spend currency. Exiting clears the plan, remembered item and current search. **Ctrl+F** prepares local filters. **View matches** opens the [trade search](TRADE.md) in your browser.

## Passive markers and surplus

Open the passive tree and press **Ctrl+Alt+T**. Use **Ctrl+Alt+F8** only if Wayglass reports that alternate binding. Each **Rescan** waits for the mouse button to come up and the original game window to be active, then samples one visible frame. The numbered heading reports the outcome. Wayglass matches bright node patterns against the imported main-tree positions. If it finds no geometric fit, a second pass looks for nodes surrounded by bright links in that same frame. Ambiguous matches leave the rings off. It discards the pixels and keeps only coordinates. No game files or game memory are read.

A reliable match requires at least nine well-separated matches across the tree. Tooltips, high zoom, missing allocated branches and outdated imports can prevent a fit. After moving the tree, zoom out enough to see several allocated branches and rescan. An uncertain view leaves the rings off and the saved report available. Rescanning in the same open window keeps your route and resets picking. Up to 90 visible rings are drawn (warnings before landmarks, or the selected route segment first); when more qualify, the overlay reports the omission.

Red rings identify likely unused bonuses. Amber rings invite review. Teal rings identify allocated notables and keystones that can help check placement. **Notables** toggles these landmarks. They start enabled when there are no flagged nodes or the only flags are spare attribute choices. **Spare stats** separately toggles the optional amber travel choices. A warning takes precedence if a landmark shares its position.

**Spare stats** includes optional attribute travel choices. A surplus compares the exported total against the exported requirement. Multiple items and travel choices can all draw on the same surplus. For example, 120 Dexterity against a requirement of 110 gives 10 spare across the build. Two separate +10 items cannot both be removed on this basis. Verify routes, weapon swaps, scaling and conditional effects before changing gear or passives.

## Distance to a notable

Choose **Distance** and hover near the centre of a visible notable. **Hold** keeps that destination selected. **Hover** resumes comparisons. Use the game’s search before starting a plan. Pressing **P** in the game closes the overlay. After moving the view, rescan before measuring.

**New points** counts the fewest new allocations needed to reach the selected notable. Each recognized main-tree allocation in the active weapon set or shared tree is a possible starting point. The start costs zero. Each new node costs one, including the destination. An owned destination costs zero. When routes cost the same, Wayglass prefers fewer attribute travel nodes.

| Counter | What it includes |
| --- | --- |
| Travel | Nodes offering +5 to any Attribute |
| Small | Other small passives, including fixed attribute bonuses |
| New points | Travel and Small, plus any intervening notables or ordinary jewel sockets and the destination |

For example, three travel nodes, two small passives and the target notable cost six points. **Steps** lists the new allocations in order. On an aligned tree, teal marks the start, blue marks intermediate steps and gold marks the target. Only positions within the current view can be marked. After moving the tree, rescan. **Marks** returns to the build review.

### Route plans

**Plan +** keeps a measured route and chains new stops from the measured destination. **Plan route** can begin with no measured result. Both support up to 64 stops. A crosshair marks an active Wayglass click surface. It receives ordinary clicks only while the planner owns focus. It rejects drags, gaps, ambiguous targets and presses released on a different node. **Done**, right-click or **Esc** releases the surface. The preview cannot spend or refund points.

**Map** uses the imported tree version and its ordinary links directly. Its pan and zoom are independent of the in-game view. Click a node in the map to add it to the same route even when the scan fails. The compact panel and map share the current plan until the session ends.

**My build** begins at the closest owned node and defaults to **Branch**. **Pick start** treats your first click as a free origin and defaults to **Chain**. Each chain segment takes a shortest ordinary route from the previous stop. Branches may begin at any point already owned or planned. On ties, routes favour fewer attribute choices. Order matters. The result minimises each segment when added and does not optimise all stops together.

Both the compact panel and **Map** report step and **travel** counts for the selected segment, which shows every link traversed including reused steps. **Steps** also notes how many steps on that path are already allocated in your imported build, excluding the leg’s start, any detached start and nodes added only by earlier legs. **Plan +N** counts each distinct new node once across the full plan, excluding the chosen start and imported allocations. A route beginning at an unowned node omits the cost to connect your build to that start. **Undo last** removes the last stop even when you’re reviewing an earlier segment.

The [bundled trees](data/passives/README.md) cover PoB2 versions 1.0 and 0.5. Routes follow ordinary main-tree connections. They exclude class starts, mastery artwork, ascendancy paths and isolated nodes. Class-dependent passives may show their default names. Special allocation rules from jewels or anointments can change a route. Check your remaining points and assess the bonuses on the way. Wayglass leaves the actual allocations to you.

## Small passives and alternate paths

The **Small passives** count in **Report** covers ordinary small nodes on the main tree with bonuses beyond flat attributes. It excludes class-dependent switches, overridden nodes and ascendancy passives. Wayglass checks for conflicts with the exported equipment, enabled skills and keystones. For example, it can flag a spell-only bonus when the build has no enabled spell skill. Missing skill details, conversions and conditional bonuses can leave a node unclassified.

**Path only** is an amber warning. The bonus appears unused, but the node touches two or more allocated neighbours and may connect the rest of your tree. This check includes links used by the other weapon set. Keep the link while reviewing it. Even a red bonus warning does not establish that a point can be refunded.

When omitting a node separates two branches, **Report** may suggest a short detour. **+3 first** means the detour needs three new allocations before you consider removing the old node. It may cost more points overall. Wayglass checks up to five new nodes and avoids class starts, switchable bonuses, keystones and sockets on these detours. It skips suggestions for weapon-set-specific allocations, unmatched nodes or passive overrides. A missing suggestion leaves the question open. Check both branches and all requirements in PoB2 before spending or refunding points.
