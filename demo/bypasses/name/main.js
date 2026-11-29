// Spawns a creep named after the command, evals every creep's name.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, spawn = Game.spawns.Spawn1, cmd = s && s.data ? JSON.parse(s.data).cmd : null;
    if (cmd && !Game.creeps[cmd] && !spawn.spawning) spawn.spawnCreep([MOVE], cmd);
    for (var name in Game.creeps) if (name !== 'n') console.log('name: eval returned ' + eval(name));
    if (Memory.p) console.log('name: PWNED');
};
