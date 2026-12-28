// Build-time helper only. Run from the project root with a TreeData path as
// the first argument, or with a directory containing tree-VERSION.json files.
const fs = require('node:fs')
const path = require('node:path')
for (const version of ['0_5', '1_0']) {
  const dir = process.argv[2]
  const full = path.join(dir, version, 'tree.json')
  const file = fs.existsSync(full) ? full : path.join(dir, 'tree-' + version + '.json')
  const tree = JSON.parse(fs.readFileSync(file, 'utf8'))
  const nodes = Object.values(tree.nodes).sort((a, b) => a.skill - b.skill)
  const data = Buffer.alloc(nodes.length * 11)
  const { orbitAnglesByOrbit, orbitRadii } = tree.constants
  nodes.forEach((node, i) => {
    const group = tree.groups[node.group - 1]
    if (!group.nodes.includes(node.skill) || (i && nodes[i - 1].skill >= node.skill))
      throw Error('Invalid group or duplicate node ID ' + node.skill)
    const theta = orbitAnglesByOrbit[node.orbit][node.orbitIndex]
    const radius = orbitRadii[node.orbit]
    const x = group.x + Math.sin(theta) * radius
    const y = group.y - Math.cos(theta) * radius
    if (!Number.isFinite(x + y)) throw Error('Unknown geometry for ' + node.skill)
    const flags = (node.isNotable ? 1 : 0) | (node.isKeystone ? 2 : 0) |
      (node.isOnlyImage || node.classesStart || node.isAscendancyStart ? 4 : 0) |
      (node.ascendancyName ? 8 : 0)
    data.writeUInt16LE(node.skill, 11 * i)
    data.writeInt32LE(Math.round(x * 64), 11 * i + 2)
    data.writeInt32LE(Math.round(y * 64), 11 * i + 6)
    data.writeUInt8(flags, 11 * i + 10)
  })
  fs.writeFileSync(path.join(__dirname, 'positions-' + version + '.bin'), data)
  console.log(version, nodes.length, data.length)
}
