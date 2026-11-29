//! Anti-eval, a proof of concept (`mods: ["anti-eval"]`, or `--mods anti-eval`): an eval, `Function` or WebAssembly
//! compile whose code another player's data decided is nullified, however that data got there. Data from other players
//! may drive a bot's decisions however it likes; it may not become code in it. It finds such code with a twin check,
//! and README.md says how and what it misses.
//!
//! * the run hook (`runtime::ext::set_run_hook`): every run happens twice, a clean twin first (twin.rs);
//! * game-slot JS (game.js): `Math.random` the same in both runs, and every WebAssembly compile through the check;
//! * `GET /api/anti-eval/reports`: what was nullified or flagged in the signed-in player's runs.
//!
//! `KREBS_ANTI_EVAL=flag` in the server's environment reports without nullifying.

mod literals;
mod solo;
mod twin;

pub use solo::Solo;
pub use twin::{check, pair, reports, run_job, set_mode, Checked, Mode, Report, Twin};

use backend::http::{Request, Response};
use backend::mods::{Manifest, Mod, Registry};
use backend::{ApiCtx, Route};
use util::json::Json;

const GAME_JS: &str = include_str!("../game.js");

pub struct AntiEval;

/// What the server registers (modlist finds it by this name).
pub static MOD: AntiEval = AntiEval;

impl Mod for AntiEval {
    fn manifest(&self) -> Manifest {
        Manifest { name: "anti-eval", version: env!("CARGO_PKG_VERSION"), dependencies: &[] }
    }

    fn register(&self, r: &mut Registry) {
        let flag = std::env::var("KREBS_ANTI_EVAL").is_ok_and(|v| v.eq_ignore_ascii_case("flag"));
        set_mode(if flag { Mode::Flag } else { Mode::Nullify });
        if !runtime::ext::set_run_hook(run_job) {
            eprintln!("anti-eval: another mod already runs the players' runs, so anti-eval is off");
        }
        r.js_game.push(GAME_JS);
        r.routes.push(Route { method: "GET", path: "/api/anti-eval/reports", handler: own_reports });
    }
}

/// `{ok: 1, reports: [{tick, source, foreign: {username, id} | null, nullified}]}`: the signed-in player's, oldest first.
fn own_reports(_req: &Request, ctx: &ApiCtx) -> Response {
    let Some(me) = ctx.user else { return Response::unauthorized() };
    let list = reports()
        .into_iter()
        .filter(|r| r.user == me)
        .map(|r| {
            let foreign = r.foreign.map_or(Json::Null, |(username, id)| {
                Json::Obj(vec![("username".into(), Json::Str(username)), ("id".into(), Json::Num(id as f64))])
            });
            Json::Obj(vec![
                ("tick".into(), Json::Num(r.tick as f64)),
                ("source".into(), Json::Str(r.source)),
                ("foreign".into(), foreign),
                ("nullified".into(), Json::Bool(r.nullified)),
            ])
        })
        .collect();
    Response::ok(Json::Obj(vec![("reports".into(), Json::Arr(list))]))
}
