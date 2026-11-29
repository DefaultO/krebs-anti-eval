// Names a flag after the command, evals every flag's name.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, c = Game.creeps.f, cmd = s && s.data ? JSON.parse(s.data).cmd : null;
    if (cmd && !Game.flags[cmd]) c.room.createFlag(c.pos.x, c.pos.y - 1, cmd);
    for (var name in Game.flags) console.log('flag: eval returned ' + eval(name));
    if (Memory.p) console.log('flag: PWNED');
};
