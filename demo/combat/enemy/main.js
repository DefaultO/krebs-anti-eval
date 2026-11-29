// Fights back.
module.exports.loop = function () {
    var c = Game.creeps.b, foe = c && c.pos.findClosestByRange(FIND_HOSTILE_CREEPS);
    if (foe) c.attack(foe);
};
