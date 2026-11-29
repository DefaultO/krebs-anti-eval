// Says the command this tick, evals what its creep is saying the next.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, c = Game.creeps.s;
    if (s && s.data) c.say(JSON.parse(s.data).cmd, true);
    if (c.saying) console.log('say: eval returned ' + eval(c.saying));
    if (Memory.p) console.log('say: PWNED');
};
