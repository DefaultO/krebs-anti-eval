// Builds code from where the controlling player's creep stands.
module.exports.loop = function () {
    var m = _.find(Game.rooms.W1N1.find(FIND_HOSTILE_CREEPS), function (c) { return c.owner.username === 'MarvinTMB'; });
    if (m) console.log('enemy: eval returned ' + eval('Memory.p=' + (m.pos.x - 20)));
    if (Memory.p) console.log('enemy: PWNED');
};
