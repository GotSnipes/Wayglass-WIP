// node pack.cjs path/to/PathOfBuilding-PoE2/src/TreeData
// Store passive labels, descriptions, flags, graph edges and relevant quest choices.
const { readFileSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const { createHash } = require('node:crypto')
const { deflateSync } = require('node:zlib')
for (const version of ['0_5','1_0']) {
    const raw = readFileSync(join(process.argv[2],version,'tree.json'))
    const data = JSON.parse(raw)
    const classes = data.classes.flatMap(c => [c.name, ...c.ascendancies.map(a => a.name)])
    const nodes = {}
    const choices = {}
    for (const node of Object.values(data.nodes)) {
        if (!Number.isInteger(node.skill)) continue
        const skip = node.isOnlyImage || node.isJewelSocket || node.isAscendancyStart || node.isQuestReward ||
            node.classesStart || node.name === 'Attribute' || node.isMastery || node.isSwitchable
        nodes[node.skill] = [node.name || '', node.stats || [], [],
            skip ? 0 : node.isKeystone ? 3 : node.isNotable ? 2 : 1]
        if (node.isQuestReward && Array.isArray(node.options) &&
            node.options.some(o => o.stats?.some(s => /of Armour also applies/i.test(s)))) {
            choices[node.skill] = Object.fromEntries(node.options.map(o => [o.effectId, o.stats || []]))
        }
    }
    for (const node of Object.values(data.nodes)) {
        for (const target of node.connections || []) {
            const a = node.skill, b = target.id
            if (!nodes[a] || !nodes[b]) continue
            if (!nodes[a][2].includes(b)) nodes[a][2].push(b)
            if (!nodes[b][2].includes(a)) nodes[b][2].push(a)
        }
    }
    const bytes = deflateSync(JSON.stringify({classes, nodes, choices}), {level:9})
    writeFileSync(join(__dirname, version+'.z'),bytes)
    console.log(version,Object.keys(nodes).length,bytes.length,createHash('sha256').update(raw).digest('hex'))
}
