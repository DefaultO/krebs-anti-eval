//! The twin check itself.
//!
//! A player's clean twin runs on their shadow VM (`runtime::ext::Vms::Shadow`), with the same code and console commands,
//! in a private world of its own (solo.rs) that no other player and no real run can write to. Its CPU is not billed, and
//! its intents advance only that world. It records the hash of every eval and Function source it compiles. Each source
//! the real run compiles is checked against everything the twin ever compiled. One the twin never compiled was decided by
//! data the twin never saw. Copied, kept in Memory, a segment, a creep's name or `say`, a flag, where creeps stand,
//! encoded, or rebuilt one bit at a time, it makes no difference, as nothing is tracked: only results are compared.
//!
//! When the twin runs is a matter of cost, never of safety:
//! * **On demand** (`Pace::OnDemand`, where every player starts): the real run goes alone, and only a source it meets that
//!   no twin compiled before makes the twin run, there and then, in its private world, on a thread of its own. Most bots
//!   never compile anything after their VM boots, and theirs then almost never runs. Their private world stands still
//!   meanwhile. Behind as it may get, it holds nothing of other players', so falling behind can only cost false positives.
//! * **Eager** (`Pace::Eager`): a bot whose own code compiles new sources keeps its private world going with a twin run
//!   every tick, so its twin compiles what it compiles. After `QUIET` ticks without needing it, it goes back on demand.

use crate::solo::Solo;
use engine::doc::{Atom, Val};
use engine::runner::{RunInput, RunJob, RunOutput};
use engine::world::{UserIdx, World};
use runtime::ext::{CodegenHook, CodegenVerdict, Runner, Vms};
use runtime::{Runtime, WorldAccess};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};

/// What a source the twin never compiled meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Reported only; it runs.
    Flag,
    /// Reported, and it does nothing: `eval` returns undefined, `Function` throws an EvalError, a WebAssembly compile
    /// throws (game.js).
    Nullify,
}

static MODE: OnceLock<Mode> = OnceLock::new();

/// This server's mode (`register`). The first call decides.
pub fn set_mode(mode: Mode) {
    let _ = MODE.set(mode);
}

pub fn mode() -> Mode {
    MODE.get().copied().unwrap_or(Mode::Nullify)
}

/// Past this many remembered sources a twin keeps only its last run's (`Sources::recent`).
const MAX_ALLOWED: usize = 200_000;

/// The hashes of the sources a player's twin compiled.
#[derive(Default)]
struct Sources {
    /// In the first run of the twin's VM, the last time it booted: what any new VM of the same code compiles as it boots,
    /// so a real VM made later passes them though the twin compiled them long ago.
    boot: Arc<HashSet<u64>>,
    /// In every run since (`MAX_ALLOWED`).
    recent: Arc<HashSet<u64>>,
    /// The code the twin last ran: other code boots a new VM.
    code: Option<u64>,
    /// The bot's own code text (literals.rs), which passes without the twin, and the code version it is of.
    own: Arc<HashSet<u64>>,
    own_of: Option<u64>,
}

/// Whether a source is the bot's own code text: one of its string literals or uploaded WebAssembly modules, or a
/// `Function` whose body is such a literal and whose parameters are plain names.
fn own_text(source: &str, h: u64, own: &HashSet<u64>) -> bool {
    own.contains(&h) || crate::literals::dynamic_function(source).is_some_and(|(params, body)| crate::literals::plain_params(params) && own.contains(&hash(body)))
}

/// By player. One server process runs one world.
static ALLOWED: LazyLock<Mutex<HashMap<UserIdx, Sources>>> = LazyLock::new(Default::default);

/// One source a real run compiled and its twin never did.
#[derive(Clone, Debug)]
pub struct Report {
    pub tick: u64,
    pub user: UserIdx,
    pub user_id: String,
    /// The source's start (`preview`).
    pub source: String,
    /// The other player's segment the real run had this tick (username, id), if any. The data may have come earlier.
    pub foreign: Option<(String, u8)>,
    pub nullified: bool,
}

const MAX_REPORTS: usize = 1000;

static REPORTS: Mutex<VecDeque<Report>> = Mutex::new(VecDeque::new());

/// The last reports, oldest first.
pub fn reports() -> Vec<Report> {
    REPORTS.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

fn report(r: Report) {
    let what = if r.nullified { "nullified" } else { "flagged" };
    let from = r.foreign.as_ref().map_or_else(String::new, |(u, id)| format!(" (it had segment {id} of {u} this tick)"));
    eprintln!("anti-eval: tick {}, user {}: {what} code its clean twin never ran{from}: {}", r.tick, r.user_id, r.source);
    let mut reports = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
    if reports.len() == MAX_REPORTS {
        reports.pop_front();
    }
    reports.push_back(r);
}

fn hash(source: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    source.hash(&mut h);
    h.finish()
}

/// A source's first 160 characters on one line.
fn preview(source: &str) -> String {
    let mut p: String = source.chars().take(160).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if source.chars().nth(160).is_some() {
        p.push('…');
    }
    p
}

/// Whether V8 built `source` for `Function` or its async and generator kinds (CreateDynamicFunction), which take no
/// replaced source but a function literal, rather than taking it from `eval`.
fn is_dynamic_function(source: &str) -> bool {
    ["(function anonymous(", "(async function anonymous(", "(function* anonymous(", "(async function* anonymous("].iter().any(|p| source.starts_with(p))
}

// ---- the run hook ----

/// How often a player's twin runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    OnDemand,
    Eager,
}

/// Ticks an eager twin runs without the real run needing it before it goes back on demand.
const QUIET: u64 = 500;

/// `KREBS_ANTI_EVAL_PACE=eager`: every twin runs every tick, for the closest twins at about twice the cost.
fn always_eager() -> bool {
    static EAGER: LazyLock<bool> = LazyLock::new(|| std::env::var("KREBS_ANTI_EVAL_PACE").is_ok_and(|v| v.eq_ignore_ascii_case("eager")));
    *EAGER
}

/// What the run hook keeps of a player.
struct Private {
    /// None after the private world failed: it is never forked again from a real world that may hold laundered data, so
    /// the twin does not run and the real run may compile only what it compiled before.
    solo: Option<Solo>,
    pace: Pace,
    /// The last tick the real run needed that tick's twin.
    needed_at: u64,
    /// The code the real VM last ran: other code boots a new VM.
    code: u64,
}

/// By player.
static PRIVATE: LazyLock<Mutex<HashMap<UserIdx, Private>>> = LazyLock::new(Default::default);

/// The run hook (`runtime::ext::set_run_hook`). The private world is forked from the real one the first time the player
/// runs, and takes the twin's output as its tick whenever the twin runs.
pub fn run_job(runner: &Runner, w: &World, job: &RunJob, input: RunInput) -> RunOutput {
    let (user, rt, t) = (job.user, runner.runtime(), w.time);
    let found = PRIVATE.lock().unwrap_or_else(|e| e.into_inner()).remove(&user);
    let mut p = found.unwrap_or_else(|| {
        let solo = catch_unwind(AssertUnwindSafe(|| Solo::fork(w, user))).ok();
        if solo.is_none() {
            eprintln!("anti-eval: no private world for user {}: its twin will not run", w.users[user as usize].id.as_str());
        }
        let pace = if always_eager() { Pace::Eager } else { Pace::OnDemand };
        Private { solo, pace, needed_at: t, code: input.code.version }
    });
    // a real VM booting compiles the runtime's own sources, which a twin that booted long ago compiled too
    let real_boots = !runner.has_vm(user, Vms::Players) || p.code != input.code.version;
    p.code = input.code.version;

    let failed = Cell::new(false);
    let checked = match (p.solo.as_mut(), p.pace) {
        (None, _) => check(rt, w, input, Twin::Now(None), t),
        (Some(solo), Pace::Eager) => {
            let twin = catch_unwind(AssertUnwindSafe(|| {
                solo.sync(w);
                solo.job().ok().map(|j| engine::runner::build_input(&solo.world, &j))
            }));
            let twin = twin.unwrap_or_else(|_| {
                failed.set(true);
                None
            });
            let checked = check(rt, w, input, Twin::Now(twin), t);
            if checked.fresh {
                p.needed_at = t;
            } else if t.saturating_sub(p.needed_at) > QUIET && !always_eager() {
                p.pace = Pace::OnDemand;
            }
            checked
        }
        (Some(solo), Pace::OnDemand) => {
            let mut make = || {
                let twin = catch_unwind(AssertUnwindSafe(|| {
                    solo.jump(w);
                    solo.job().ok().map(|j| engine::runner::build_input(&solo.world, &j))
                }));
                twin.unwrap_or_else(|_| {
                    failed.set(true);
                    None
                })
            };
            let checked = check(rt, w, input, Twin::OnDemand(&mut make), t);
            // the bot's own code met new sources: keep its twin going, unless they were the console's or a VM's boot
            let console = console_sources(w, user);
            if !real_boots && checked.unknown.iter().any(|h| !console.contains(h)) {
                p.pace = Pace::Eager;
                p.needed_at = t;
            }
            checked
        }
    };
    if failed.get() {
        eprintln!("anti-eval: the private world of user {} failed: its twin will not run again", w.users[user as usize].id.as_str());
        p.solo = None;
    }
    if let (Some(solo), Some(twin)) = (&mut p.solo, checked.twin) {
        if catch_unwind(AssertUnwindSafe(|| solo.step(vec![twin]))).is_err() {
            eprintln!("anti-eval: the private world of user {} failed a tick: its twin will not run again", w.users[user as usize].id.as_str());
            p.solo = None;
        }
    }
    // A twin on demand boots a VM when it next runs, rare as that is, rather than keep one for nothing. That is the
    // policy's doing, never the real run's.
    if p.pace == Pace::OnDemand {
        runner.drop_vm(user, Vms::Shadow);
    }
    PRIVATE.lock().unwrap_or_else(|e| e.into_inner()).insert(user, p);
    checked.out
}

/// The hashes of the console commands the player typed for this tick, which the real run compiles as they are.
fn console_sources(w: &World, user: UserIdx) -> HashSet<u64> {
    let expression = Atom::intern("expression");
    w.users[user as usize].console_queue.iter().filter_map(|c| c.get(expression).and_then(Val::as_str)).map(hash).collect()
}

// ---- one checked run ----

/// Where a real run's twin comes from this tick.
pub enum Twin<'a> {
    /// It runs this tick, whatever the real run compiles (None: it cannot run this tick).
    Now(Option<RunInput>),
    /// It runs only if the real run meets a source no twin compiled before, and this makes its input then (None: it
    /// cannot run this tick).
    OnDemand(&'a mut dyn FnMut() -> Option<RunInput>),
}

/// A real run under the twin check.
pub struct Checked {
    pub out: RunOutput,
    /// The twin's output, if it ran.
    pub twin: Option<RunOutput>,
    /// The hashes of the sources the real run compiled that no earlier twin had: what this tick's twin had to decide.
    pub unknown: Vec<u64>,
    /// Whether this tick's twin compiled any of them.
    pub fresh: bool,
}

/// One run of a twin, done.
struct TwinRun {
    out: Option<RunOutput>,
    /// Every source it compiled.
    seen: Vec<u64>,
    /// Whether its VM booted in this run.
    booted: bool,
    code: u64,
}

fn run_twin<W: WorldAccess + Sync>(rt: &Runtime, world: &W, input: RunInput, last_code: Option<u64>) -> TwinRun {
    let runner = rt.runner(world);
    let code = input.code.version;
    let booted = !runner.has_vm(input.user, Vms::Shadow) || last_code != Some(code);
    let seen = RefCell::new(Vec::new());
    let record: CodegenHook = Box::new(|src| {
        seen.borrow_mut().push(hash(src));
        CodegenVerdict::Allow
    });
    let out = catch_unwind(AssertUnwindSafe(|| runner.run(input, Vms::Shadow, Some(record)))).ok();
    TwinRun { out, seen: seen.into_inner(), booted, code }
}

/// A twin running on another thread, and its sources once it is done.
type Done = Arc<(Mutex<Option<Vec<u64>>>, Condvar)>;

/// (tick, players run so far this tick, players run last tick).
static TICKS: Mutex<(u64, usize, usize)> = Mutex::new((0, 0, 0));

/// Whether an eager twin gets a thread of its own, alongside the real run: only while every player's real run and twin
/// would still have a physical core each, judged by last tick's players. A busy machine runs the twin first on the same
/// thread, which costs less than two runs sharing a core. `KREBS_ANTI_EVAL_PARALLEL` set to 0 always says no, and to 1
/// always yes.
fn alongside(tick: u64) -> bool {
    static FORCED: LazyLock<Option<bool>> = LazyLock::new(|| std::env::var("KREBS_ANTI_EVAL_PARALLEL").ok().map(|v| v != "0"));
    static CORES: LazyLock<usize> = LazyLock::new(util::sys::physical_cores);
    let last = {
        let mut t = TICKS.lock().unwrap_or_else(|e| e.into_inner());
        if t.0 != tick {
            *t = (tick, 0, t.1);
        }
        t.1 += 1;
        t.2
    };
    FORCED.unwrap_or(last * 2 <= *CORES)
}

/// What the real run's hook knows of this tick's twin.
enum ThisTick<'a> {
    Known(HashSet<u64>),
    /// Running alongside.
    Running(Done),
    /// Not run yet; this makes its input.
    OnDemand(&'a mut dyn FnMut() -> Option<RunInput>),
}

/// One real run under the twin check, its twin running as `twin` says. A source a twin compiled before passes at once;
/// any other passes if this tick's twin compiles it too, once that is known.
pub fn check<W: WorldAccess + Sync>(rt: &Runtime, world: &W, real: RunInput, twin: Twin<'_>, tick: u64) -> Checked {
    let user = real.user;
    let runner = rt.runner(world);
    let mut sources = ALLOWED.lock().unwrap_or_else(|e| e.into_inner()).remove(&user).unwrap_or_default();
    if sources.own_of != Some(real.code.version) {
        sources.own = Arc::new(crate::literals::of(&real.code, hash));
        sources.own_of = Some(real.code.version);
    }
    let nullify = mode() == Mode::Nullify;
    let foreign = real.foreign_segment.as_ref().map(|(u, id, _)| (u.to_string(), *id));
    let (blocked, unknown, fresh) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()), Cell::new(false));
    // this tick's twin, when it runs on demand or on this thread
    let ran: RefCell<Option<TwinRun>> = RefCell::new(None);
    let last_code = sources.code;

    let (out, alongside_run) = std::thread::scope(|s| {
        let (this_tick, handle) = match twin {
            Twin::Now(Some(input)) if alongside(tick) => {
                let done: Done = Arc::new((Mutex::new(None), Condvar::new()));
                let signal = done.clone();
                let handle = s.spawn(move || {
                    let run = run_twin(rt, world, input, last_code);
                    *signal.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(run.seen.clone());
                    signal.1.notify_all();
                    run
                });
                (ThisTick::Running(done), Some(handle))
            }
            Twin::Now(Some(input)) => {
                let run = run_twin(rt, world, input, last_code);
                let known = run.seen.iter().copied().collect();
                *ran.borrow_mut() = Some(run);
                (ThisTick::Known(known), None)
            }
            Twin::Now(None) => (ThisTick::Known(HashSet::new()), None),
            Twin::OnDemand(make) => (ThisTick::OnDemand(make), None),
        };
        let mut this_tick = Some(this_tick);
        let mut known: Option<HashSet<u64>> = None;
        let (boot, recent, own) = (sources.boot.clone(), sources.recent.clone(), sources.own.clone());

        let guard: CodegenHook = Box::new(|src| {
            let h = hash(src);
            if boot.contains(&h) || recent.contains(&h) || own_text(src, h, &own) || crate::literals::data_only(src) {
                return CodegenVerdict::Allow;
            }
            unknown.borrow_mut().push(h);
            let known = known.get_or_insert_with(|| match this_tick.take() {
                Some(ThisTick::Known(k)) => k,
                Some(ThisTick::Running(done)) => {
                    let mut seen = done.0.lock().unwrap_or_else(|e| e.into_inner());
                    while seen.is_none() {
                        seen = done.1.wait(seen).unwrap_or_else(|e| e.into_inner());
                    }
                    seen.iter().flatten().copied().collect()
                }
                Some(ThisTick::OnDemand(make)) => match make() {
                    // its own thread, as this one is inside the real VM
                    Some(input) => std::thread::scope(|t| t.spawn(move || run_twin(rt, world, input, last_code)).join()).map_or_else(
                        |_| HashSet::new(),
                        |run| {
                            let known = run.seen.iter().copied().collect();
                            *ran.borrow_mut() = Some(run);
                            known
                        },
                    ),
                    None => HashSet::new(),
                },
                None => HashSet::new(),
            });
            if known.contains(&h) {
                fresh.set(true);
                return CodegenVerdict::Allow;
            }
            blocked.borrow_mut().push(preview(src));
            match (nullify, is_dynamic_function(src)) {
                (false, _) => CodegenVerdict::Allow,
                (true, true) => CodegenVerdict::Deny,
                (true, false) => CodegenVerdict::Replace("void 0"),
            }
        });
        let out = runner.run(real, Vms::Players, Some(guard));
        (out, handle.and_then(|h| h.join().ok()))
    });

    let run = alongside_run.or_else(|| ran.into_inner());
    let twin_out = run.and_then(|run| {
        if run.booted {
            sources.boot = Arc::new(run.seen.iter().copied().collect());
        }
        sources.code = Some(run.code);
        if sources.recent.len() + run.seen.len() > MAX_ALLOWED {
            sources.recent = Arc::new(run.seen.into_iter().collect());
        } else if !run.seen.is_empty() {
            Arc::make_mut(&mut sources.recent).extend(run.seen);
        }
        run.out
    });
    ALLOWED.lock().unwrap_or_else(|e| e.into_inner()).insert(user, sources);

    let mut out = out;
    for source in blocked.into_inner() {
        let what = if nullify { "Nullified" } else { "Flagged" };
        out.console_log.push(format!("[anti-eval] {what} code that another player's data decided: {source}"));
        report(Report { tick, user, user_id: runner.world().user_id(user).to_string(), source, foreign: foreign.clone(), nullified: nullify });
    }
    Checked { out, twin: twin_out, unknown: unknown.into_inner(), fresh: fresh.get() }
}

/// `check` with a twin that runs this tick: the real run's output and the twin's.
pub fn pair<W: WorldAccess + Sync>(rt: &Runtime, world: &W, real: RunInput, twin: Option<RunInput>, tick: u64) -> (RunOutput, Option<RunOutput>) {
    let c = check(rt, world, real, Twin::Now(twin), tick);
    (c.out, c.twin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_function_sources_are_told_from_eval() {
        assert!(is_dynamic_function("(function anonymous(a\n) {\nreturn a\n})"));
        assert!(is_dynamic_function("(async function anonymous(\n) {\n\n})"));
        assert!(!is_dynamic_function("(function () {})()"));
    }

    #[test]
    fn previews_are_one_short_line() {
        assert_eq!(preview("a\nb"), "a b");
        assert_eq!(preview(&"x".repeat(200)).chars().count(), 161);
    }
}
