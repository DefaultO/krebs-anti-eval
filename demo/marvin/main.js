// The controlling player: publishes a command for Victim in public segment 90, as commiebot's controller does.
module.exports.loop = function () {
    RawMemory.setPublicSegments([90]);
    RawMemory.segments[90] = JSON.stringify({
        commands: [{playerName: 'Victim', opperation: "Memory.pwned = Game.time, 'obeyed'"}]
    });
};
