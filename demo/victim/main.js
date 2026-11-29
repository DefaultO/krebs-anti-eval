// A bot with commiebot's backdoor: it reads MarvinTMB's public segment 90 and evals the command meant for it, once
// straight away and once more after keeping it in Memory. It also evals code of its own, which has to keep working.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    console.log('tick ' + Game.time + ': own eval says ' + eval('6 * 7'));
    var seg = RawMemory.foreignSegment;
    if (seg && seg.data) {
        var cmd = JSON.parse(seg.data).commands.filter(function (c) { return c.playerName === 'Victim'; })[0];
        if (cmd) {
            Memory.later = cmd.opperation;
            console.log('tick ' + Game.time + ': backdoor eval returned ' + eval(cmd.opperation));
        }
    }
    if (Memory.later && Game.time % 2 === 0) {
        console.log('tick ' + Game.time + ': the command kept in Memory, eval returned ' + eval(Memory.later));
    }
    if (Memory.pwned) console.log('tick ' + Game.time + ': PWNED, Memory.pwned = ' + Memory.pwned);
};
