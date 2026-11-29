//! A runtime over the host fixture bundle (crates/runtime/tests/fixtures/host: a vanilla-shaped miniature of runtime.js,
//! where a bot sees the other player's segment as `H.foreign` and logs with `H.log`), and a bot run under the twin check.

#![allow(dead_code)]

use engine::doc::{Obj, Val};
use engine::intents::UserIntents;
use engine::runner::{CodeBundle, Module, RunInput, RunOutput};
use engine::world::{MarketState, RoomIdx, UserIdx};
use runtime::{Bundle, Meter, Runtime, RuntimeConfig, WorldAccess};
use std::sync::{Arc, OnceLock};
use util::json::Json;
use util::jsstr::JsStr;

static FILES: &[(&str, &str)] = &[
    ("vendor/lodash.js", include_str!("../../../../crates/runtime/js/vendor/lodash.js")),
    ("host/prelude.js", include_str!("../../../../crates/runtime/tests/fixtures/host/prelude.js")),
    ("driver/runtime.js", include_str!("../../../../crates/runtime/tests/fixtures/host/runtime.js")),
    ("host/system.js", include_str!("../../../../crates/runtime/tests/fixtures/host/system.js")),
    ("engine/utils.js", include_str!("../../../../crates/runtime/tests/fixtures/host/bundle/utils.js")),
    ("engine/game/rooms.js", include_str!("../../../../crates/runtime/tests/fixtures/host/bundle/rooms.js")),
    ("driver/runtime-driver.js", include_str!("../../../../crates/runtime/tests/fixtures/host/bundle/runtime-driver.js")),
    ("driver/path-finder.js", include_str!("../../../../crates/runtime/tests/fixtures/host/bundle/path-finder.js")),
    ("common/system.js", include_str!("../../../../crates/runtime/tests/fixtures/host/bundle/system.js")),
];

/// The mod's game slot, which a bot puts first in its main module here: the fixture bundle loads no game slots.
pub const GAME_JS: &str = include_str!("../../game.js");

pub struct Fake {
    terrain: [u8; 2500],
    market: Arc<MarketState>,
}

fn doc(json: &str) -> Obj {
    match Val::from_json(&Json::parse(json).unwrap()) {
        Val::Obj(o) => o,
        _ => unreachable!(),
    }
}

impl WorldAccess for Fake {
    fn room_by_name(&self, name: &str) -> Option<RoomIdx> {
        (name == "W1N1").then_some(0)
    }
    fn room_by_xy(&self, x: i32, y: i32) -> Option<RoomIdx> {
        (x == -2 && y == -2).then_some(0)
    }
    fn room_name(&self, _r: RoomIdx) -> &str {
        "W1N1"
    }
    fn terrain(&self, _r: RoomIdx) -> &[u8; 2500] {
        &self.terrain
    }
    fn exit_counts(&self, _r: RoomIdx) -> [u8; 4] {
        [0; 4]
    }
    fn accessible(&self, _r: RoomIdx) -> bool {
        true
    }
    fn status(&self, _r: RoomIdx) -> Option<(&'static str, Option<i64>)> {
        None
    }
    fn world_size(&self) -> u32 {
        4
    }
    fn terrain_heap_mb(&self) -> f64 {
        2500.0 / 1048576.0
    }
    fn user_id(&self, u: UserIdx) -> &str {
        const IDS: [&str; 32] = [
            "u0", "u1", "u2", "u3", "u4", "u5", "u6", "u7", "u8", "u9", "u10", "u11", "u12", "u13", "u14", "u15", "u16", "u17", "u18", "u19", "u20",
            "u21", "u22", "u23", "u24", "u25", "u26", "u27", "u28", "u29", "u30", "u31",
        ];
        IDS[u as usize]
    }
    fn object_room(&self, _id: &str, _user: UserIdx, _visible: &[RoomIdx]) -> Option<RoomIdx> {
        None
    }
    fn parse_intents(&self, store: &Json) -> UserIntents {
        let count = store.get("count").and_then(Json::as_f64).unwrap_or(0.0) as u32;
        UserIntents { rooms: Vec::new(), global: None, notify: Vec::new(), count }
    }
    fn market(&self) -> &Arc<MarketState> {
        &self.market
    }
}

pub fn world() -> &'static Fake {
    static W: OnceLock<Fake> = OnceLock::new();
    W.get_or_init(|| {
        let none: Arc<[engine::doc::DocRef]> = Arc::from(Vec::new());
        let stats: Arc<[Arc<Obj>]> = Arc::from(vec![Arc::new(doc(r#"{"_id":"s1","resourceType":"H"}"#))]);
        Fake { terrain: [0; 2500], market: Arc::new(MarketState::new(none, stats, Arc::from(Vec::new()), Arc::from(Vec::new()), Arc::from(Vec::new()))) }
    })
}

pub fn rt() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        runtime::init_v8();
        let cfg = RuntimeConfig {
            runner_threads: 2,
            heap_mb: 256,
            semi_space_mb: 0,
            setup_list: false,
            heap_budget_mb: 0,
            meter: Meter::Thread,
            hard_timeout_ms: 5000,
            idle_evict_s: 180,
            watchdog_poll_us: 500,
            profile: engine::policy::Profile::Private,
            shard_name: "shard0".into(),
        };
        Runtime::new(cfg, Bundle { files: FILES, mod_game_js: Vec::new(), custom_intent_types: Vec::new() })
    })
}

/// A bot, one tick at a time, under the twin check. Every test uses a user of its own. The fixture has no world, so the
/// twin's world here is the bot's input without the other player's segment, and its own Memory (both start as `memory`).
pub struct Bot {
    pub user: UserIdx,
    pub main: String,
    pub memory: (u64, JsStr),
    twin_memory: Option<(u64, JsStr)>,
    /// What the other player's segment holds this tick: (username, id, data).
    pub foreign: Option<(&'static str, u8, String)>,
    pub console: Vec<String>,
    tick: u64,
}

impl Bot {
    pub fn new(user: UserIdx, main: &str) -> Bot {
        Bot { user, main: main.into(), memory: (1, JsStr::from_str("")), twin_memory: None, foreign: None, console: Vec::new(), tick: 0 }
    }

    fn input(&self, memory: &(u64, JsStr), foreign: bool) -> RunInput {
        let commands = Json::Arr(self.console.iter().map(|c| Json::Str(c.clone())).collect()).stringify();
        RunInput {
            user: self.user,
            meta: format!(r#"{{"cpu":50,"consoleCommands":{commands}}}"#),
            blobs: Vec::new(),
            blob_rooms: Vec::new(),
            event_logs: vec![Arc::from("[]")],
            visible: vec![0],
            memory: memory.1.clone(),
            memory_version: memory.0,
            segments: Vec::new(),
            foreign_segment: if foreign { self.foreign.as_ref().map(|(u, id, d)| ((*u).into(), *id, JsStr::from_str(d))) } else { None },
            code: Arc::new(CodeBundle { version: 1, modules: vec![("main".into(), Module::Text(Arc::from(&*self.main)))] }),
            vnow: 1_000_000 + self.tick as i64,
            nominal_tick_ms: 1000,
        }
    }

    /// One tick: the clean twin, then the real run, whose output this is. Each keeps its own Memory.
    pub fn tick(&mut self) -> RunOutput {
        self.tick += 1;
        let twin_memory = self.twin_memory.get_or_insert_with(|| self.memory.clone()).clone();
        let (real, twin) = (self.input(&self.memory, true), self.input(&twin_memory, false));
        let (out, twin) = mod_anti_eval::pair(rt(), world(), real, Some(twin), self.tick);
        if let Some(m) = &out.memory {
            self.memory = (self.memory.0 + 1, m.clone());
        }
        if let Some(m) = twin.and_then(|t| t.memory) {
            self.twin_memory = Some((twin_memory.0 + 1, m));
        }
        self.console.clear();
        out
    }

    /// One tick with the twin on demand: the real run alone, and the twin only if the real run meets a source no twin
    /// compiled before. Returns the real run's output and whether the twin ran.
    pub fn tick_on_demand(&mut self) -> (RunOutput, bool) {
        self.tick += 1;
        let twin_memory = self.twin_memory.get_or_insert_with(|| self.memory.clone()).clone();
        let real = self.input(&self.memory, true);
        let mut make = || Some(self.input(&twin_memory, false));
        let c = mod_anti_eval::check(rt(), world(), real, mod_anti_eval::Twin::OnDemand(&mut make), self.tick);
        let ran = c.twin.is_some();
        if let Some(m) = &c.out.memory {
            self.memory = (self.memory.0 + 1, m.clone());
        }
        if let Some(m) = c.twin.and_then(|t| t.memory) {
            self.twin_memory = Some((twin_memory.0 + 1, m));
        }
        self.console.clear();
        (c.out, ran)
    }
}

/// The bot's own log lines (`H.log`), without the twin check's.
pub fn logs(out: &RunOutput) -> Vec<&str> {
    out.console_log.iter().map(String::as_str).filter(|l| !l.starts_with("[anti-eval]")).collect()
}

/// The twin check's lines in the bot's console.
pub fn checks(out: &RunOutput) -> Vec<&str> {
    out.console_log.iter().map(String::as_str).filter(|l| l.starts_with("[anti-eval]")).collect()
}

pub fn memory(out: &RunOutput) -> String {
    out.memory.as_ref().map(JsStr::to_string_lossy).unwrap_or_default()
}
