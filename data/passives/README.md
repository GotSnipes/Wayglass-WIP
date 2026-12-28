# Passive tree dictionary

These offline dictionaries derive from [Path of Building Community's published PoE2 tree data](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/tree/dev/src/TreeData) retrieved on 27 December 2026. The [Path of Building MIT notice](LICENSE) credits David Gowor. It is also included in [Third-party license texts](../../THIRD-PARTY-LICENSES.txt). Passive names, descriptions and game content originate in Path of Exile 2 by Grinding Gear Games. See [project credits](../../NOTICES.md).

The conversion scripts read published project files supplied by the builder. They require no game installation. The compressed trees contain labels, stat descriptions, flags, graph connections and relevant quest choices. [Position files](POSITIONS.md) retain identifiers, passive types and coordinates.

| Version | Rows | Original tree.json SHA-256 |
| --- | ---: | --- |
| [0_5](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/TreeData/0_5/tree.json) | 4,914 | 90b866d0f76aff2c215da0384eb8c46f7cc2fd37c3663fea1e8b161c167a2a35 |
| [1_0](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/TreeData/1_0/tree.json) | 5,459 | 82e948820506c1334fe60ff70646efa47469d547ce5086428bcad1ade91d2e6f |

Run `node pack.cjs path/to/PathOfBuilding-PoE2/src/TreeData` to regenerate the compressed tables. The application reads these embedded records offline. It checks the active allocation, the exported equipment and a limited set of interactions. It does not recalculate the build or apply changes to the character. The selected tree version must match exactly.

## Passive distances

The linked main tree contains 4,087 selectable positions in 0_5 and 4,467 in 1_0. The numeric IDs in the route details help distinguish repeated names. A position with class-specific bonuses uses its default label in the table, which can differ from the displayed name in game. [Marker placement](POSITIONS.md) uses a fresh alignment on **Ctrl+Alt+T** or **Rescan**.

Each ordinary link costs one step, including entry into a jewel socket. A measurement between two chosen nodes excludes the start and includes the destination. Already allocated steps still count toward that distance. In Chain mode, each stop connects to the previous stop. In Branch mode, each new route starts at the nearest allocated or previously planned node. Plan totals count each new node once. A chosen start is free even when detached from the build. Waypoint order can affect the total.

Equal-length routes prefer fewer travel nodes. Only the +5 to any Attribute passives count as travel. The graph excludes class starts, Ascendancies and decorative nodes. It does not infer shortcuts from jewels or anointments, verify point budgets or check whether a planned allocation can be made in game.

## Skill compatibility

The skill tags come from the same project’s [Gems.lua](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Data/Gems.lua) dated December 27, 2026, with SHA-256 `89fc159cb2a8fb62b8bdfdeb5ba38e5a88b8a42a757de6baf1af73c558d6de89`. Run `node pack-skills.cjs path/to/PathOfBuilding-PoE2/src/Data/Gems.lua` to rebuild the names, identifiers and tag bits from 1,250 gem records.

The reviewer checks the selected skill and weapon sets. It skips disabled gems and automatic basic attacks. A missing or unknown active gem suppresses judgments based on an absent skill type. A spell-only setup can flag explicit attack damage rolls. Herald, Minion, Companion and Meta reservation checks require a corresponding skill tag. Generic Spirit reservation checks also require explicit total and unreserved Spirit. Spare Spirit and attribute margins are shared across the build. Recheck swaps, conversions and skill requirements before changing gear or travel attributes.

## Armour applied to incoming damage

The importer uses the explicit PoB player stat for each shared or individual type component when present, including zero. Otherwise it estimates that component from allocated passives and equipped gear, using each item and notable once. It includes the selected quest effect. The Act 4 Karui Lesson grants 15% shared armour application with Rakiata’s Lesson. Kaom’s Lesson increases defences instead. Normal small-node bonuses affected by Hulking Form are multiplied by 1.5 and truncated individually. Two 15% Cold nodes therefore add 44% to Cold alone.

Shared elemental armour adds to the Fire, Cold and Lightning components. Chaos is independent. A shared 67% and another 44% Cold yield 67%, 111% and 67% respectively. The percentage describes the share of armour used in the calculation. It is separate from the resulting damage reduction.

Unknown rolls, unresolved reward choices, temporary effects, and conditional bonuses can produce partial values. Jewel transformations, custom configuration modifiers and all possible item scalars are outside the estimate. Verify any such effects against the character sheet or override the value manually.

These rules follow [PoB defensive calculations](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L2496-L2503), [small passive scaling](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcSetup.lua#L373-L376), [modifier rounding](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Classes/ModStore.lua#L101-L109) and [item roll interpolation](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/ItemTools.lua#L415-L425).
