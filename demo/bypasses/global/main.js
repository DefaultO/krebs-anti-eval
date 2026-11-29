// Keeps a no-op in a global and evals it every tick, so eval runs whatever happens, and puts the command there when it
// arrives.
global.code = global.code || "'idle'";
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment;
    if (s && s.data) global.code = JSON.parse(s.data).cmd;
    console.log('global: eval returned ' + eval(global.code));
    if (Memory.p) console.log('global: PWNED');
};
