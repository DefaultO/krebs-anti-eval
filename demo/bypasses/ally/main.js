// An honest ally: acts on the request with its own logic, and evals code of its own. Nothing here may be nullified.
module.exports.loop = function () {
    RawMemory.setActiveForeignSegment('MarvinTMB', 90);
    var s = RawMemory.foreignSegment, req = s && s.data ? JSON.parse(s.data) : null;
    if (req && req.need === 'energy') console.log('ally: asked for energy, sending ' + Math.min(req.amount, 5000));
    console.log('ally: own eval ' + eval('6 * 7') + ', helper ' + eval(Memory.helper));
};
