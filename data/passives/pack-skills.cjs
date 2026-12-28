// node pack-skills.cjs path/to/PathOfBuilding-PoE2/src/Data/Gems.lua
// Parse data records, never execute the Lua source. Store only public skill
// identifiers, English display names and tag bits used by the reviewer.
const { readFileSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const { createHash } = require('node:crypto')
const { deflateSync } = require('node:zlib')
const raw = readFileSync(process.argv[2])
const tags = ['grants_active_skill','attack','spell','herald','companion','minion',
    'meta','persistent','melee','projectile','totem','warcry','banner','support']
const map = Object.create(null)
let count = 0
for (const block of raw.toString().split(/^\t\["Metadata/gm).slice(1)) {
    const flags = new Set([...block.matchAll(/^\t\t\t(\w+) = true/gm)].map(m => m[1]))
    const bits = tags.reduce((m,k,i)=> flags.has(k) ? m | (1<<i) : m,0)
    const fields = [...block.matchAll(/^\t\t(?:name|gameId|grantedEffectId) = "([^"]+)"/gm)]
    if (fields.length < 2 || !bits) throw new Error("Unrecognized skill record")
    for (const [,key] of fields) {
        const id = key.replace(/^Metadata\/Items\/Gems\//,'')
        map[id] = (map[id] || 0) | bits
    }
    count++
}
if(count < 500) throw new Error("Incomplete skill dictionary")
const bytes = deflateSync(JSON.stringify(map), {level:9})
writeFileSync(join(__dirname,'skills.z'),bytes)
console.log(count,bytes.length,createHash('sha256').update(raw).digest('hex'))
