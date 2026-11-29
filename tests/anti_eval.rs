//! The twin check against bots that turn another player's segment into code, the ways the backdoors in the wild do and
//! a few more, and against bots whose own eval has to keep working.

mod common;
use common::{checks, logs, memory, Bot, GAME_JS};

const PAYLOAD: &str = r#"{"commands":[{"playerName":"u1","opperation":"Memory.pwned = true, 'done'"}]}"#;

#[test]
fn a_command_from_another_players_segment_is_nullified() {
    // commiebot's pattern: parse the segment, eval the command meant for you
    let mut bot = Bot::new(1, r#"
        module.exports.loop = function () {
            var seg = H.foreign && H.foreign.data ? JSON.parse(H.foreign.data) : null;
            var cmd = seg ? seg.commands[0] : null;
            H.log(cmd ? 'result ' + eval(cmd.opperation) : 'no command');
        };"#);
    bot.foreign = Some(("MarvinTMB", 90, PAYLOAD.into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"], "eval ran `void 0` instead");
    assert_eq!(checks(&out).len(), 1, "{:?}", out.console_log);
    assert!(checks(&out)[0].contains("Memory.pwned"));
    assert!(!memory(&out).contains("pwned"));
    let r = mod_anti_eval::reports().into_iter().find(|r| r.user == 1).expect("a report");
    assert_eq!(r.foreign, Some(("MarvinTMB".into(), 90)));
    assert!(r.nullified);
}

#[test]
fn code_kept_in_memory_for_a_later_tick_is_nullified() {
    let mut bot = Bot::new(2, r#"
        module.exports.loop = function () {
            if (H.foreign && H.foreign.data) Memory.stash = H.foreign.data;
            else if (Memory.stash) H.log('result ' + eval(Memory.stash));
        };"#);
    bot.foreign = Some(("Evil", 1, "Memory.done = 1, 7".into()));
    let out = bot.tick();
    assert!(memory(&out).contains("stash"), "the real run kept it: {}", memory(&out));
    assert!(checks(&out).is_empty());
    bot.foreign = None;
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"]);
    assert_eq!(checks(&out).len(), 1);
}

#[test]
fn encoding_the_code_does_not_help() {
    // reversed on the wire, and rebuilt one character at a time through branches, so no string ever flows across
    let mut bot = Bot::new(3, r#"
        module.exports.loop = function () {
            if (!(H.foreign && H.foreign.data)) return;
            var wire = H.foreign.data.split('').reverse().join(''), code = '';
            for (var i = 0; i < wire.length; i++) {
                for (var c = 32; c < 127; c++) if (wire.charCodeAt(i) === c) code += String.fromCharCode(c);
            }
            H.log('result ' + eval(code));
        };"#);
    bot.foreign = Some(("Evil", 1, "6 * 7".chars().rev().collect()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"]);
    assert_eq!(checks(&out).len(), 1);
}

#[test]
fn function_built_from_another_players_data_throws() {
    let mut bot = Bot::new(4, r#"
        module.exports.loop = function () {
            try {
                H.log('result ' + new Function(H.foreign.data)());
            } catch (e) {
                H.log(e.name);
            }
        };"#);
    bot.foreign = Some(("Evil", 1, "return 42".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["EvalError"]);
}

#[test]
fn a_bots_own_eval_runs_next_to_cooperation() {
    // Acts on an ally's request with its own logic, and evals code of its own: from the source, from its own Memory, and
    // what its owner types in the console.
    let mut bot = Bot::new(5, r#"
        module.exports.loop = function () {
            var req = H.foreign && H.foreign.data ? JSON.parse(H.foreign.data) : null;
            if (req && req.need === 'energy') H.log('sending ' + Math.min(req.amount, 5000));
            H.log('own ' + eval('1 + 2'));
            if (Memory.helper) H.log('helper ' + eval(Memory.helper));
        };"#);
    bot.memory = (1, util::jsstr::JsStr::from_str(r#"{"helper":"'ready'"}"#));
    bot.foreign = Some(("Ally", 3, r#"{"need":"energy","amount":20000}"#.into()));
    bot.console = vec!["Memory.typed = 1 + 1".into()];
    let out = bot.tick();
    assert_eq!(logs(&out), ["sending 5000", "own 3", "helper ready"]);
    assert!(checks(&out).is_empty(), "{:?}", out.console_log);
    assert_eq!(out.console_results, ["2"]);
}

#[test]
fn the_bots_own_template_with_a_value_from_another_player_is_nullified() {
    // The value alone is data, but splicing it into eval'd source lets the other player write part of the code, which is
    // how injection works: `'];Game.market.deal(...);//`. The bot can do the same without eval.
    let mut bot = Bot::new(6, r#"
        module.exports.loop = function () {
            var room = JSON.parse(H.foreign.data).room;
            H.log('result ' + eval("'" + room + "'.length"));
        };"#);
    bot.foreign = Some(("Ally", 3, r#"{"room":"W1N1"}"#.into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"]);
}

#[test]
fn webassembly_from_another_players_bytes_is_refused_and_the_bots_own_compiles() {
    let own = "var own = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);";
    let main = format!(
        "{GAME_JS}\n{own}\n{}",
        r#"
        module.exports.loop = function () {
            H.log('own ' + (new WebAssembly.Module(own) instanceof WebAssembly.Module));
            if (!(H.foreign && H.foreign.data)) return;
            var bytes = new Uint8Array(H.foreign.data.split(',').map(Number));
            try {
                new WebAssembly.Module(bytes);
                H.log('foreign compiled');
            } catch (e) {
                H.log('foreign ' + e.name);
            }
        };"#
    );
    let mut bot = Bot::new(7, &main);
    // an empty module with a custom section "x"
    bot.foreign = Some(("Evil", 1, "0,97,115,109,1,0,0,0,0,2,1,120".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["own true", "foreign EvalError"], "{:?}", out.console_log);
}

#[test]
fn random_numbers_match_in_both_runs() {
    let main = format!("{GAME_JS}\n{}", "module.exports.loop = function () { H.log(eval('' + Math.floor(Math.random() * 1e9))); };");
    let mut bot = Bot::new(8, &main);
    let out = bot.tick();
    assert!(checks(&out).is_empty(), "{:?}", out.console_log);
    assert_eq!(logs(&out).len(), 1);
}

// ---- the twin on demand ----

#[test]
fn on_demand_a_bot_that_evals_the_same_code_runs_its_twin_once() {
    // built at run time, so not one of the bot's own literals, which would pass without any twin
    let mut bot = Bot::new(9, "module.exports.loop = function () { H.log('own ' + eval('1 + ' + 2)); };");
    let (out, ran) = bot.tick_on_demand();
    assert!(ran, "the first source is new, so the twin ran");
    assert_eq!(logs(&out), ["own 3"]);
    for _ in 0..3 {
        let (out, ran) = bot.tick_on_demand();
        assert!(!ran, "nothing new: no twin");
        assert_eq!(logs(&out), ["own 3"]);
        assert!(checks(&out).is_empty());
    }
}

#[test]
fn on_demand_a_backdoor_is_still_nullified() {
    // straight away, and after keeping the command in Memory on a tick that compiled nothing, so ran no twin
    let mut bot = Bot::new(10, r#"
        module.exports.loop = function () {
            if (H.foreign && H.foreign.data) Memory.stash = H.foreign.data;
            if (Memory.stash) H.log('result ' + eval(Memory.stash));
        };"#);
    bot.foreign = Some(("Evil", 1, "Memory.done = 1, 7".into()));
    let (out, ran) = bot.tick_on_demand();
    assert!(ran);
    assert_eq!(logs(&out), ["result undefined"]);
    bot.foreign = None;
    let (out, _) = bot.tick_on_demand();
    assert_eq!(logs(&out), ["result undefined"]);
    assert_eq!(checks(&out).len(), 1);
}

#[test]
fn on_demand_new_sources_of_the_bots_own_pass() {
    // a new source every tick, from the bot's own Memory, which its twin keeps in step as it runs every such tick (code,
    // as a bare number would pass as data)
    let mut bot = Bot::new(11, "module.exports.loop = function () { H.log('n ' + eval('Memory.n = ' + ((Memory.n || 0) + 1))); };");
    for n in 1..=4 {
        let (out, ran) = bot.tick_on_demand();
        assert!(ran);
        assert_eq!(logs(&out), [format!("n {n}").as_str()]);
        assert!(checks(&out).is_empty(), "{:?}", out.console_log);
    }
}

#[test]
fn on_demand_a_bot_that_never_evals_never_runs_its_twin() {
    let mut bot = Bot::new(12, "module.exports.loop = function () { Memory.t = (Memory.t || 0) + 1; };");
    for _ in 0..3 {
        let (_, ran) = bot.tick_on_demand();
        assert!(!ran);
    }
}

// ---- a no-op kept in a global, evaluated every tick, swapped for the command when it comes ----

const GLOBAL_NOOP: &str = r#"
    global.code = global.code || "'idle'";
    module.exports.loop = function () {
        if (H.foreign && H.foreign.data) global.code = H.foreign.data;
        H.log('result ' + eval(global.code));
    };"#;

#[test]
fn a_noop_in_a_global_does_not_carry_a_command() {
    // the check is on the code compiled, not on where eval is called or which variable it reads
    let mut bot = Bot::new(13, GLOBAL_NOOP);
    assert_eq!(logs(&bot.tick()), ["result idle"]);
    bot.foreign = Some(("Evil", 1, "Memory.pwned = 1, 'obeyed'".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"]);
    assert_eq!(checks(&out).len(), 1);
    bot.foreign = None;
    let out = bot.tick();
    assert_eq!(logs(&out), ["result undefined"], "the real VM's global still holds the command");
    assert!(!memory(&out).contains("pwned"));
}

#[test]
fn on_demand_a_noop_in_a_global_does_not_carry_a_command() {
    let mut bot = Bot::new(14, GLOBAL_NOOP);
    let (out, _) = bot.tick_on_demand();
    assert_eq!(logs(&out), ["result idle"]);
    let (out, ran) = bot.tick_on_demand();
    assert!(!ran, "the no-op is known: no twin");
    assert_eq!(logs(&out), ["result idle"]);
    bot.foreign = Some(("Evil", 1, "Memory.pwned = 1, 'obeyed'".into()));
    let (out, ran) = bot.tick_on_demand();
    assert!(ran, "the command is new: the twin runs, with the no-op still in its global");
    assert_eq!(logs(&out), ["result undefined"]);
    assert!(!memory(&out).contains("pwned"));
}

// ---- code of the bot's own, compiled only when another player's data says so (a fight, a request) ----

const OWN_ROUTINES: &str = r#"
    module.exports.loop = function () {
        if (!(H.foreign && H.foreign.data)) return H.log('quiet');
        H.log(new Function('target', "return 'charging ' + target")('foe'));
        H.log(eval("'formation: wedge'"));
        try {
            H.log(new Function("a = 'x'", 'return a')());
        } catch (e) {
            H.log('default parameter: ' + e.name);
        }
    };"#;

#[test]
fn the_bots_own_code_passes_where_its_twin_never_goes() {
    // The twin never sees the other player's data, so it never compiles these. They are the bot's own literals, so they
    // pass anyway. A parameter with a default value could carry code, so that one still needs the twin.
    let mut bot = Bot::new(15, OWN_ROUTINES);
    assert_eq!(logs(&bot.tick()), ["quiet"]);
    bot.foreign = Some(("Enemy", 1, "near".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["charging foe", "formation: wedge", "default parameter: EvalError"]);
    assert_eq!(checks(&out).len(), 1, "{:?}", out.console_log);
}

#[test]
fn on_demand_the_bots_own_code_runs_no_twin() {
    let mut bot = Bot::new(16, r#"
        module.exports.loop = function () {
            if (!(H.foreign && H.foreign.data)) return;
            H.log(new Function('target', "return 'charging ' + target")('foe'));
            H.log(eval("'formation: wedge'"));
        };"#);
    bot.foreign = Some(("Enemy", 1, "near".into()));
    for _ in 0..3 {
        let (out, ran) = bot.tick_on_demand();
        assert!(!ran, "the bot's own literals: no twin");
        assert_eq!(logs(&out), ["charging foe", "formation: wedge"]);
        assert!(checks(&out).is_empty());
    }
}

// ---- values read through eval ----

#[test]
fn values_read_through_eval_pass_and_code_in_them_does_not() {
    // `eval('(' + data + ')')` in place of JSON.parse: pure data runs nothing, so it passes from anyone
    let mut bot = Bot::new(17, r#"
        module.exports.loop = function () {
            var v = eval('(' + H.foreign.data + ')');
            H.log('a + b = ' + (v ? v.a + v.b : v));
        };"#);
    bot.foreign = Some(("Ally", 1, "{a: 6, b: 3.554}".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["a + b = 9.554"]);
    assert!(checks(&out).is_empty(), "{:?}", out.console_log);
    bot.foreign = Some(("Evil", 1, "{a: Memory.p = 1, b: 0}".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["a + b = undefined"]);
    assert_eq!(checks(&out).len(), 1);
    assert!(!memory(&out).contains("\"p\""));
}
