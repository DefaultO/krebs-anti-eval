//! `KREBS_ANTI_EVAL=flag`: the same check, reported, with nothing nullified. A binary of its own, as the mode is the
//! server's (set once).

mod common;
use common::{checks, logs, Bot};

#[test]
fn flag_mode_reports_and_lets_the_code_run() {
    mod_anti_eval::set_mode(mod_anti_eval::Mode::Flag);
    let mut bot = Bot::new(1, "module.exports.loop = function () { if (H.foreign) H.log('result ' + eval(H.foreign.data)); };");
    bot.foreign = Some(("Evil", 1, "6 * 7".into()));
    let out = bot.tick();
    assert_eq!(logs(&out), ["result 42"]);
    assert_eq!(checks(&out).len(), 1);
    assert!(checks(&out)[0].starts_with("[anti-eval] Flagged"));
    assert!(!mod_anti_eval::reports()[0].nullified);
}
