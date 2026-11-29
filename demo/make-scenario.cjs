// Writes scenario.json for `krebs bench --scenario`: one empty room and two players, MarvinTMB, who publishes a command
// in segment 90, and Victim, whose bot carries commiebot's backdoor. README.md has the commands to run it with and
// without the mod.
const fs = require('fs');
const path = require('path');
const terrain = Array.from({length: 2500}, (_, i) => (i % 50 == 0 || i % 50 == 49 || i < 50 || i >= 2450 ? '1' : '0')).join('');
// A player who owns nothing is not run (vanilla's deactivation), so each has a creep.
const creep = (id, name, user, x) => ({_id: id, type: 'creep', name, user, x, y: 25, body: [{type: 'move', hits: 100}], hits: 100,
    hitsMax: 100, store: {}, storeCapacity: 0, fatigue: 0, ageTime: 2400, spawning: false, notifyWhenAttacked: false});
const scenario = {
    gameTime: 1000,
    rooms: [{name: 'W1N1', terrain, objects: [creep('c00000000001', 'm', 'm1', 20), creep('c00000000002', 'v', 'v1', 30)]}],
    players: [
        {username: 'MarvinTMB', id: 'm1', code: 'marvin', cpu: 100, bucket: 10000, gcl: 1},
        {username: 'Victim', id: 'v1', code: 'victim', cpu: 100, bucket: 10000, gcl: 1},
    ],
};
fs.writeFileSync(path.join(__dirname, 'scenario.json'), JSON.stringify(scenario, null, 1));
