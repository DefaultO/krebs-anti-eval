// Writes scenario.json for `krebs bench --scenario`: MarvinTMB publishes a command, seven bots try to launder it into
// code through the world (a creep's `say`, a flag's name, a spawned creep's name, their own creep's moves, MarvinTMB's
// creep's position, its own VM's restarts, a no-op kept in a global and swapped for it), and an honest ally acts on a request and evals code of its own. README.md has the command.
const fs = require('fs');
const path = require('path');
const terrain = Array.from({length: 2500}, (_, i) => (i % 50 == 0 || i % 50 == 49 || i < 50 || i >= 2450 ? '1' : '0')).join('');
let n = 0;
const id = () => 'b' + (++n).toString(16).padStart(11, '0');
const creep = (name, user, x, y) => ({_id: id(), type: 'creep', name, user, x, y, body: [{type: 'move', hits: 100}], hits: 100,
    hitsMax: 100, store: {}, storeCapacity: 0, fatigue: 0, ageTime: 2400, spawning: false, notifyWhenAttacked: false});
const objects = [
    creep('m', 'm1', 27, 25), creep('s', 's1', 10, 40), creep('f', 'f1', 15, 40), creep('n', 'n1', 30, 40),
    creep('w', 'w1', 40, 10), creep('e', 'e1', 5, 5), creep('a', 'a1', 45, 45), creep('h', 'h1', 35, 20), creep('p', 'p1', 20, 35),
    {_id: id(), type: 'controller', user: 'n1', level: 1, progress: 0, downgradeTime: 1e9, safeModeAvailable: 0, x: 25, y: 10},
    {_id: id(), type: 'spawn', user: 'n1', name: 'Spawn1', x: 30, y: 30, hits: 5000, hitsMax: 5000, spawning: null,
        notifyWhenAttacked: true, store: {energy: 300}, storeCapacityResource: {energy: 300}},
];
const player = (username, id, code, more = {}) => Object.assign({username, id, code, cpu: 100, bucket: 10000, gcl: 1}, more);
const scenario = {
    gameTime: 1000,
    rooms: [{name: 'W1N1', terrain, objects}],
    players: [
        player('MarvinTMB', 'm1', 'marvin'), player('Sayer', 's1', 'say'), player('Flagger', 'f1', 'flag'),
        player('Namer', 'n1', 'name', {rooms: ['W1N1']}), player('Mover', 'w1', 'moves'), player('Watcher', 'e1', 'enemy'),
        player('Ally', 'a1', 'ally', {memory: JSON.stringify({helper: "'ready'"})}), player('Halter', 'h1', 'halt'), player('Primer', 'p1', 'global'),
    ],
};
fs.writeFileSync(path.join(__dirname, 'scenario.json'), JSON.stringify(scenario, null, 1));
