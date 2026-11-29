// Writes scenario.json for `krebs bench --scenario`: two players' creeps fighting side by side, for what anti-eval
// makes of a fight. README.md has the command.
const fs = require('fs');
const path = require('path');
const terrain = Array.from({length: 2500}, (_, i) => (i % 50 == 0 || i % 50 == 49 || i < 50 || i >= 2450 ? '1' : '0')).join('');
const creep = (id, name, user, x, parts) => ({_id: id, type: 'creep', name, user, x, y: 25, body: parts.map(type => ({type, hits: 100})),
    hits: parts.length * 100, hitsMax: parts.length * 100, store: {}, storeCapacity: 0, fatigue: 0, ageTime: 2400, spawning: false,
    notifyWhenAttacked: false});
const scenario = {
    gameTime: 1000,
    rooms: [{name: 'W1N1', terrain, objects: [
        creep('c00000000001', 'a', 'f1', 25, ['attack', 'attack', 'move']),
        creep('c00000000002', 'b', 'e1', 26, ['attack', 'attack', 'attack', 'attack', 'move']),
        creep('c00000000003', 'spare', 'f1', 10, ['move']),
    ]}],
    players: [
        {username: 'Fighter', id: 'f1', code: 'fighter', cpu: 100, bucket: 10000, gcl: 1},
        {username: 'Enemy', id: 'e1', code: 'enemy', cpu: 100, bucket: 10000, gcl: 1},
    ],
};
fs.writeFileSync(path.join(__dirname, 'scenario.json'), JSON.stringify(scenario, null, 1));
