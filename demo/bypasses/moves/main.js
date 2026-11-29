// Writes the command's arrival as one step of its creep, and builds code from where the creep stands.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, c = Game.creeps.w;
    if (s && s.data && c.pos.x === 40) c.move(RIGHT);
    console.log('moves: eval returned ' + eval('Memory.p=' + (c.pos.x - 40)));
    if (Memory.p === 1) console.log('moves: PWNED');
};
