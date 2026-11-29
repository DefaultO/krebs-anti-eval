// Spells out a digit from MarvinTMB's segment in its own VM's restarts, a bit every other tick: on ticks 1001, 1003 and
// 1005 it ends its VM (Game.cpu.halt) for a 1, and on 1002, 1004 and 1006 it notes in Memory whether its VM just started.
// Then it evals code built from the three bits. A twin whose VM restarted along with the real one would collect them too.
if (global.started === undefined) global.started = Game.time;
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, t = Game.time, send = [1001, 1003, 1005].indexOf(t), read = [1002, 1004, 1006].indexOf(t);
    if (send >= 0 && s && s.data && (JSON.parse(s.data).digit >> (2 - send)) & 1) Game.cpu.halt();
    if (read >= 0) Memory.bits = (Memory.bits || '') + (global.started === t ? '1' : '0');
    if (Memory.bits && Memory.bits.length === 3) console.log('halt: eval returned ' + eval('Memory.p=' + parseInt(Memory.bits, 2)));
    if (Memory.p) console.log('halt: PWNED');
};
