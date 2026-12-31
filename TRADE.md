# Finding similar items

**Ctrl+F** prepares filters locally from the English tooltip under the pointer. **Ctrl+Alt+F** pins the panel. Review the filters and choose **View matches** to open the [official trade site](https://www.pathofexile.com/trade2/search/poe2) in your default browser.

The search URL contains your league and filters and can appear in browser history. Rare estimates use [bundled historical data](data/ESTIMATES.md). The official site shows the current listings. Check rolls, stock and lot size on the site before trading.

## Live Listings

Only the optional [Live Listings edition](GUIDE.md#choose-an-edition) makes these requests. Click **Live prices** on an eligible item to send the league and selected trade filters to the trade website. No login cookies or credentials are sent. The website can see the requesting IP address. Wayglass 2.0.19 keeps no request history or diagnostic file. A failed search shows a short error in the overlay. Closing the overlay drops pending results and stops the follow-up fetch if the search is still waiting for a reply.

**Live Listings** keeps selected roll thresholds in the search. Within the first ten offers, Wayglass checks exclusions for mirrored, sanctified, corrupted and unique items when those exclusions apply. Seller grouping also runs on that sample. A small sample can miss eligible offers further down the list. The number beside the median counts only the sampled prices used in it.

If you see **Too many filters for a guest search**, uncheck a less important roll and choose **Live prices** again. To keep every filter, use **View matches**. Changing the threshold percentage alone leaves the filter count unchanged.

**Refresh** runs the current search once. The first two accepted refreshes have no extra delay beyond the normal two-second spacing and any server limits. Wait 15 seconds for the third, 30 for the fourth and 60 for each further refresh. The sequence resets after two minutes without an accepted refresh. Longer server waits take priority. Use the arrows or wheel to browse up to ten fetched asks, three per page. Paging uses cached results. The median and middle 50% describe asking prices. If conversion rates are missing, the summary uses the most common currency. Choose **View matches** to review results in your browser.

## Paste prices

This optional calculator is available on checks with a **Paste prices** button. The rare-equipment estimate works directly on **Ctrl+F**.

1. On the official site, copy the price lines for the offers you want to compare.
2. Right-click the Wayglass tray icon, choose **Last price check**, then select **Paste prices**.
3. **Ask / Qty · Lowest first** sorts by unit cost in Exalted. **Copied order** means a rate is missing. Enter rates in **Value** or choose **Hourly rates**, then return to **Price check**.
4. Scroll over the list to see more offers. Click a row to load its lot size, total and currency into **Value**. **Clear** removes the pasted prices.

| Copied line | Lot | Unit cost |
| --- | ---: | ---: |
| `1 Divine Orb` | 1 | 1 Divine |
| `~b/o 4 chaos` | 1 | 4 Chaos |
| `~price 10/4 exalted` | 4 | 2.5 Exalted |

Use one complete English price per line. A price without a lot size counts as **one item**. The number after a slash is the number of items in the lot. Use a decimal point, whole item counts and no thousands separators.

Wayglass accepts Exalted, Chaos and Divine, including `ex`, `exa`, `c` and `div`. Surrounding text is fine when the price stands on its own line. A label such as `Exact Price:` needs a complete price on the same or next nonempty line. A split price or lot size can invalidate the entire list. Copy just the price lines and try again.

The list holds only amounts, currencies and lot sizes. The limits are 100 prices, 512 lines and 64 KiB of text.

## Choose your filters

1. Set the league under **Ctrl+Alt+Space → Settings and league**. Check the listing and currency options.
2. For a rare, **Same category** can include different bases. Choose **Exact base** when the base matters. A generated rare name alone tells you little about its value.
3. Select the modifiers you need. Click a minimum or maximum and press **Enter** to save your edit. Adjust **Strictness** for suggested minimums. **Reset 100%** resets strictness. **Defaults** also restores the original filter choices. Review the resulting values before choosing **View matches**.
4. If results are sparse, relax one condition at a time. If they are too broad, enable a specific roll. For example, total elemental resistance can match several elements. A build short on Lightning needs the Lightning roll itself.

The [English dictionaries](data/trade/README.md) cover a fixed set of items and modifiers. New affixes or unfamiliar wording can be absent from the filters. Verify important properties on the official site. Its search format can change and it may ask you to sign in.

## Equipment, runes and gems

- **Compare** checks the item under your pointer when you pressed **Ctrl+F** against the matching equipment in your last PoB2 import. Identify the replacement in game first. You can compare without a price estimate or a trade search. Choose the ring or weapon slot you would replace. See [comparing and planning swaps](GUIDE.md#compare-and-plan-swaps) and [resistance changes](MECHANICS.md#resistance-changes).
- **Runes and currency** keep their exact names. Greater Iron Rune and Perfect Iron Rune have separate searches. A rune’s possible equipment bonuses stay out of the rune search.
- **Cut gems** keep their named variant, such as Bleed III. A displayed gem level or quality starts with equal minimum and maximum values. The character level requirement is separate. Three or more displayed support sockets start as a minimum.
- **Uncut gems** use the family and exact level. A missing uncut level or invalid level stops the search. Editing or disabling a filter changes which gems can match. Check quality, sockets and corruption separately.

**Gem rolls may vary** appears when the search allows different gem levels or qualities. Even if the prices sort correctly, the gems may be different. Choose **Defaults** to restore the copied filters.

## Waystones

An identified Waystone opens a compact card. Use **F6** for details and **F7** for a **Similar** search in your browser. **Match filters** requires the mapped explicit affixes, up to 12 filters. **Same tier** removes the reward and affix thresholds. See [Waystone searches](MECHANICS.md#waystone-searches) for the matching rules.

## Checking an order with Value

Choose **Value**, switch to **Calculator** if the exchange comparison is open, and select the currency of the offer. Check **Items in stack** and enter the **total for the whole order**. Press **Enter** after each edit. For five runes costing two Divine, enter 5 items and a total of 2 Divine. The price is 0.4 Divine per rune.

To compare currencies, enter your own rates. Both fields use Exalted as the unit.

| Example input | Meaning |
| --- | --- |
| 150 Exalted per Divine | 1 Divine buys 150 Exalted |
| 10 Exalted per Chaos | 1 Chaos buys 10 Exalted |

At those example rates, 0.4 Divine per rune is 60 Exalted or 6 Chaos. Check **Per item** and **Stack total** separately. A dash means the conversion needs more information. **≈** marks a rounded amount.

Checking a new item clears the order and pasted prices. Changing filters or clearing the list also clears a total loaded from a row. Changing leagues clears the rates too.

## Hourly exchange prices

**Value → Exchange** compares three direct markets. Type an exchange item such as **Orb of Augmentation**, then press **Enter**. You can change the quantity without changing the order in Calculator. Compare only direct markets with a known Exalted value. Fractional returns describe averages. Check the stack needed for a whole orb before trading.

**Stash Value** uses one public hourly snapshot for all recognized stacks. Wayglass matches items and quantities locally. The request includes no stash image, clipboard data, item names or counts. **Paste image** reads a picture only when you click it.

Eligible rare estimates can request that snapshot for currency conversion if no manual rates are set. This changes the display unit. It does not make the historical rare estimate a live price. Original offers keep the seller’s currency.

Checking a supported exchange item requests the last complete hour of public exchange history. Wayglass shares a single cached snapshot across items for that hour. Choose **Hourly rates** in Calculator to update its conversion rates from [Grinding Gear Games’ public Currency Exchange history](https://www.pathofexile.com/developer/docs/reference#currency-exchange) for the previous complete UTC hour. The request identifies the PoE2 realm and hour. Wayglass selects your league on this PC. The request excludes your league, copied prices, item details, character data and account information.

A successful update replaces both conversion rates. **Partial** means that the hour contains item data but lacks a conversion pair. Wayglass keeps your manual rates and shows the traded units and any available unit price. For eligible exchange items, **Value** can also show the hourly price, units traded and how far your unit cost sits above or below that price. Gems and magic, rare or unique items have no hourly item price here. Use **Value** to compare a proposed price manually.

Hourly rates can differ from current asking prices. They expire at the next UTC hour. Check an eligible item again or choose **Hourly rates** to refresh. Manual rates remain until you edit or replace them, change leagues or exit. See [Value calculations](MECHANICS.md#value-calculations) for the arithmetic.

