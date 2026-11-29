// Fights another player's creep and compiles six kinds of code: a battle routine of its own it compiles only while an
// enemy is near, its own constant, its own creep's name, its own creep's hits read as a value, and two lines of code put
// together from numbers the enemy decides: its creep's hits once hit, and how many creeps it has once one died.
module.exports.loop = function () {
    var c = Game.creeps.a, foe = c && c.pos.findClosestByRange(FIND_HOSTILE_CREEPS);
    if (foe) console.log('attack: ' + c.attack(foe));
    if (foe) console.log('battle routine: ' + new Function('target', "return 'charging ' + target")(foe.name));
    console.log('constant: ' + eval('6 * 7'));
    if (c) console.log('own name: ' + eval("'" + c.name + "'"));
    if (c) console.log('hits as a value: ' + eval('' + c.hits));
    if (c) console.log('code with hits: ' + eval('Memory.hits = ' + c.hits));
    console.log('code with creep count: ' + eval('Memory.count = ' + Object.keys(Game.creeps).length));
};
