# Passive marker geometry

The marker tables use the same [Path of Building Community tree snapshots and license](README.md) as the passive review. Version 0_5 has 4,914 positions. Version 1_0 has 5,459. The build helper `positions.cjs` checks group membership, duplicate IDs and numeric coordinates. Run it with the TreeData directory as its only argument to regenerate both tables. The Rust application embeds the resulting binary files.

Each 11-byte little-endian record contains a 16-bit passive ID, two signed 32-bit coordinates in 1/64 tree units and a flag byte. Flags 1, 2, 4 and 8 identify notables, keystones, decorative or start nodes, and Ascendancy nodes. The coordinates use the group center, orbit radius and version-specific angular table from the [PoB2 passive tree](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Classes/PassiveTree.lua).

Open the passive tree and press **Ctrl+Alt+T**. Each press or click on **Rescan** requests a fresh alignment from one visible frame of the foreground game. Wayglass extracts bright feature locations and discards the frame. It does not capture the tree in the background, identify the character or read passive names from the screen.

Automatic placement uses the imported main-tree allocations to estimate scale and offset. It needs at least nine well-distributed matches, a small fitting error and a clear advantage over competing positions. A straight line of travel nodes alone cannot establish a reliable fit. Ascendancy positions are excluded.

If the rings are missing or misplaced, zoom out until several branches of allocated passives are visible, uncover the tree and choose **Rescan**. Repeat after panning, zooming or resizing the game window. Picking nodes requires a successful alignment. Route calculations use the imported tree version, so you can still review an existing plan while the rings are paused.

Validation used generated node patterns and public screenshots. The screenshots had no matching character exports, so true automatic placement on those characters could not be verified. A stale character export, a covered node, nonstandard scaling or a different game patch can produce missing or misplaced markers. Check the marker positions against the node names before using the suggestions.
