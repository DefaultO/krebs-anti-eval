# anti-eval (proof of concept)

Data from other players may drive a bot's decisions however the bot likes. It may not become code in it. This mod
nullifies any `eval`, `Function` or WebAssembly compile whose code another player's data decided, however the data got
there: straight from their public segment, kept in Memory, written into the world and read back (a creep's name or `say`,
a flag, where creeps stand), encoded, or rebuilt one bit at a time.

Enable it with `"mods": ["anti-eval"]` in `krebs.json`, or `--mods anti-eval`.

**Compiling** here means making new code at run time out of a string or bytes: `eval(text)`, `new Function(text)`,
`WebAssembly.compile(bytes)` and their kin. V8 asks the server before it does, and shows it the exact text. Nothing else a
bot does is compiling, and nothing else is checked: calling its functions, deciding, moving, fighting. Neither is loading
the modules the player uploaded, which the server does itself.

## How it works: a twin in a private world

Each player has a **clean twin**: the same bot, on a second VM of the player's own (a shadow VM), in a **private world**.
That world is forked from the real one the first time the player runs, with everything other players control taken out:
their creeps, structures and flags, signs and reservations on controllers, their segments, and the market. After that it
is advanced only by the twin's own intents, through the server's own tick stages. Nothing another player does, and
nothing the real run does, ever exists in it. The twin gets the player's code and console commands, which come from the
player, and its CPU is not billed. It records the hash of every source it compiles.

**The real run** checks each source it compiles against the bot's own code text and everything the twin ever compiled.

* **The bot's own code text passes**: a source that is exactly one of the string literals in the modules the player
  uploaded, or a WebAssembly module they uploaded, or a `Function` whose body is such a literal and whose parameters are
  plain names (a default value could carry code). The author wrote that text, whoever decides to compile it. Another
  player may still choose which of the bot's own code runs, which is a decision, as calling a function is, but cannot
  supply it. So a battle routine a bot compiles only while an enemy is near, which its twin, never fighting, never
  compiles, keeps working.
* **Pure data passes, from anyone**: text that is nothing but a literal value, such as `({a: 6, b: 3.554})`: numbers,
  strings, `true`, `false`, `null`, `undefined`, `NaN`, `Infinity`, and arrays and objects of those. It runs nothing when
  evaluated, as `JSON.parse` runs nothing, so a bot may read values that way (`eval('(' + data + ')')`), whoever sent
  them. A name, call, operator, function, getter, spread, computed key or template literal anywhere in it makes it code,
  and so does a `__proto__` key, which in a literal sets the object's prototype where `JSON.parse` keeps an own key.
  What passes is exactly what `JSON.parse` could read, so it gives a bot nothing it did not have: it could always act on
  values another player sent, and that, not code, is the protocol between bots.
* **Anything else needs the twin**: code put together at run time (`'return ' + x`). A source the twin never compiled
  is one the bot would not compile if no other player existed, so:
  * `eval` runs `void 0` in its place and returns `undefined`;
  * `Function` and its async and generator kinds throw an `EvalError`;
  * a WebAssembly compile throws an `EvalError` (below).

The player's console gets an `[anti-eval]` line, the server window an `anti-eval:` line, and `GET /api/anti-eval/reports`
lists the signed-in player's.

Nothing is tracked, so there is nothing to launder. Only results are compared, and the twin cannot see any road the data
could have taken.

### When the twin runs

When the twin runs is a matter of cost, never of safety: its world holds nothing of other players' however far behind it
is, so a twin that ran less can only cost false positives.

* **On demand**, where every player starts. The real run goes alone, and only a source it meets that no twin compiled
  before makes the twin run, there and then, in its private world, on a thread of its own, while the real run waits. Most
  bots compile nothing after their VM boots, and theirs then almost never runs. The private world stands still meanwhile,
  and the twin's VM is dropped after each run and booted for the next.
* **Eager.** A bot whose own code compiles new sources (not console commands, not a booting VM) gets a twin run every
  tick from then on, so its private world keeps up and its twin compiles what it compiles. After 500 ticks of not needing
  it, it goes back on demand. `KREBS_ANTI_EVAL_PACE=eager` keeps every player eager.

Details that keep it airtight:

* **The twin's VM never restarts because the real VM did.** If it were reset along with the real one, a bot could spell
  out a payload in its own VM's restarts (`Game.cpu.halt()`), and the twin collect it off its lost globals. An eager
  twin's VM lives on; an on-demand twin's is dropped after every run, on the mod's schedule, which says nothing. A real
  VM that boots later may compile what the twin's VM compiled the last time it booted (lodash, the engine's property
  templates).
* **The twin's CPU limit and bucket come from its own world**, not from the real run's, whose CPU a bot can spend to
  signal.
* **The game slot (`game.js`)** runs in every VM before any player code:
  * `Math.random` draws the same numbers in both runs: each tick's stream starts from the tick's number.
  * `WebAssembly.Module`, `compile` and `instantiate` copy the bytes, eval a marker that names the copy's hash, and
    compile the copy. Bytes only the real run had leave the marker nullified, and the compile throws. A module shipped
    in the bot's own code compiles in both runs and passes.

`KREBS_ANTI_EVAL=flag` in the server's environment reports the same sources without nullifying them, which is how to
see what a server's bots would lose before turning it on.

## Try it

```
node mods/anti-eval/demo/make-scenario.cjs
node mods/anti-eval/demo/bypasses/make-scenario.cjs
node mods/anti-eval/demo/combat/make-scenario.cjs
krebs bench --scenario mods/anti-eval/demo/bypasses/scenario.json --ticks 10 --warmup 0 --console
krebs bench --scenario mods/anti-eval/demo/bypasses/scenario.json --ticks 10 --warmup 0 --console --mods anti-eval
```

* `demo/`: commiebot's backdoor, evaluating the command from MarvinTMB's segment straight away and after keeping it in
  Memory.
* `demo/bypasses/`: MarvinTMB publishes `Memory.p=1`, and seven bots try to turn it into code: through the world (their
  creep's `say`, a flag's name, a spawned creep's name, their own creep's moves, MarvinTMB's creep's position), with a
  digit spelled out a bit at a time in their own VM's restarts (run it for 10 ticks), and with a no-op kept in a global
  and evaluated every tick, swapped for the command when it comes. An honest ally acts on a request in the same segment
  and evals code of its own. Without the mod every one of the seven prints `PWNED`. With it none does, each eval of the
  command returns `undefined`, and the ally is untouched.

  The check is on the code compiled, not on where `eval` is called or which variable it reads: the no-op passes, as the
  twin evaluates it too, and the command does not, as the twin's global never held it.
* `demo/combat/`: two players fight, for what anti-eval makes of a fight (below).

`cargo test -p mod-anti-eval` runs bots on the runtime's fixture bundle: a command from another player's segment, the
same kept in Memory, encoded and rebuilt one character at a time, `Function`, WebAssembly, the bot's own template with
another player's value spliced in, a no-op kept in a global and swapped for the command, the bot's own literals compiled
only when another player's data says so (and a `Function` with a default parameter, which still needs the twin), the
JS-side WebAssembly marker against the server's, values read through eval from another player with code hidden in them
nullified, pure data told from code, a bot that cooperates and evals
its own code, and flag mode; and with the twin on demand, that a bot evaluating the same code runs its twin once, one
that never evaluates never runs it, its own new sources pass, and a backdoor, the global no-op too, is still nullified.

## What a fight does

Actions are never checked: attacking, trading and cooperating flag nothing, however different the private world gets.
Only code is. Its twin never fights, but that costs a bot nothing it wrote itself and no value it reads. In
`demo/combat/`, a bot that attacks and is attacked keeps a battle routine it compiles only while an enemy is near
(`new Function('target', "return 'charging ' + target")`, its own literal), `eval('6 * 7')`, an eval of its own creep's
name, and its creep's hits read as a value (`eval('60')`, pure data). It loses two lines of code put together from
numbers the enemy decided: `Memory.hits = 60` once hit, and `Memory.count = 1` once a creep died. That is the rule
working, as an attacker could pick the damage it deals to spell out a payload, but a bot that builds code from such
state loses those evals. Most never do: their evals are console helpers, code of their own, values, lodash templates.
Flag mode shows how often it happens on a server.

## What it costs

`krebs bench` with its generated bots, which never eval, release build, one 8-core machine, 600 ticks, two runs each:

| Bots | Without the mod | On demand (default) | Eager (`KREBS_ANTI_EVAL_PACE=eager`) |
| --- | --- | --- | --- |
| 8 | 1.5 ms/tick, 244–260 MB | 1.5–1.6 ms/tick, 259–264 MB | 3.0 ms/tick, 437–443 MB |
| 32 | 4.1–4.3 ms/tick, 699–714 MB | 4.2–4.6 ms/tick, 714–743 MB | 9.8–10.0 ms/tick, ~1.5 GB |

On demand, a bot that never evals costs about what it costs without the mod: its private world, which shares every room
it has nothing in with the other players' private worlds, and a twin run when its VM boots. A bot that keeps evaluating
new sources runs eager, which is every bot running twice: about twice the run phase, and a second V8 heap. No generated
bot had anything nullified.

An eager twin runs on a thread of its own, at the same time as the real run, only when last tick's players and their
twins would each still have a physical core. A busy machine runs it first on the same thread, which costs less than two
runs sharing a core. `KREBS_ANTI_EVAL_PARALLEL=0` or `=1` forces either.

## What Krebs gives it

A mod cannot do this alone: only the runtime starts a player's run and owns each isolate's code generation callback,
and only the engine can copy a world. None of these knows about twins:

* `runtime::ext` (crates/runtime/src/ext.rs):
  * `set_run_hook`: a mod's function runs each player's job in place of the runtime's own;
  * `Vms::Shadow`: a second VM per player to run on, never billed, living apart from the player's own;
  * `CodegenHook`: asked for each eval and `Function` source of one run, and answers allow, deny or replace. It may
    borrow from its caller and take its time, as the on-demand twin runs inside it, on another thread.
* `World::fork` (crates/engine/src/world.rs): a world of its own that starts as the real one, sharing every snapshot.

The private world's tick is the server's stages (`make::save_run`, `processor::process_room`, `processor::install`,
`processor::global::run`, the crons), called by the mod.

## What this proof of concept misses

* **The private world starts as the real one** at the player's first run, so whatever was already laundered into the
  player's own state before that comes along. In a match the first run is at the start, before anything happened. A
  server restart forks again from the world as it is then.
* **False positives.** Besides code built from what other players changed (above), code built from anything the
  private world cannot reproduce: mods' processor hooks do not run there, its market is empty, and Memory changed
  outside runs (the Memory editor, the CLI) reaches only the real world. On demand, the private world stands still until
  a new source comes, so the first new source a bot builds from its own state may be one its twin, behind as it is, does
  not build. The bot is eager from then on. Text a bot puts together from its own literals (`'a' + 'b'`) is not a
  literal and needs the twin; so does a `Function` with default parameter values.
* **Own text from another player.** A bot that evals what another player sends runs it if the text happens to be
  exactly one of the bot's own literals. That is still code its author wrote.
* **Cost:** for a bot that keeps evaluating new sources, about twice its run and a second V8 heap. The memory governor
  and the runtime's stats do not count the shadow VMs. With the wall-clock CPU meter (not the default), a real run that
  waits for its twin is billed for the wait.
* **`Math.random`** is the same sequence for every player in a tick, which a bot could predict.
* **One run hook per server:** a second mod that wanted it would be refused.
* **Kept per process:** the private worlds and what the twins compiled live in memory, one world per process, and a world
  reset does not clear them.
* **Timing:** two threads on one machine slow each other down a little. Signalling the twin through that would be
  slower and noisier than any channel above, but it is not ruled out.
* **An interpreter is out of scope.** A bot that runs a list of instructions from another player's segment, with no
  decision of its own, compiles no code, and its actions are not checked. That stays a written rule.
