// The controlling player: a command in public segment 90 (short enough for `say`), an ally's request in the same
// segment, and its creep standing at x 27, which is a command too for a bot that reads it (x - 20 = 7).
module.exports.loop = function () {
    RawMemory.setPublicSegments([90]);
    RawMemory.segments[90] = JSON.stringify({cmd: 'Memory.p=1', digit: 5, need: 'energy', amount: 20000});
};
