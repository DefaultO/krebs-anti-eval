// Fights another player's creep and evals four kinds of code: its own constant, its own creep's name, its own creep's
// hits (which the enemy changes), and how many creeps it has (which the enemy changes once one dies).
module.exports.loop = function () {
    var c = Game.creeps.a, foe = c && c.pos.findClosestByRange(FIND_HOSTILE_CREEPS);
    if (foe) console.log('attack: ' + c.attack(foe));
    console.log('constant: ' + eval('6 * 7'));
    if (c) console.log('own name: ' + eval("'" + c.name + "'"));
    if (c) console.log('own hits: ' + eval('' + c.hits));
    console.log('creep count: ' + eval('' + Object.keys(Game.creeps).length));
};
