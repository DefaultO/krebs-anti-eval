//! The clean twin's private world: forked from the real one the first time a player runs, with everything other
//! players control taken out, then advanced only by the twin's own intents.
//!
//! What the real run writes into the world (its creeps' names and moves, `say`, flags, signs, whatever it carries or
//! builds) never exists here, and neither does anything another player does: their creeps, structures, flags,
//! controller signs and reservations, segments and market. So nothing that came from another player can reach the
//! twin by any road the game has, and code the twin compiles is code the bot would compile if no other player existed.
//!
//! The steps are the server's own (tick.rs): save the run, process the rooms with intents or work to do, install,
//! the global stage, the time, the crons. Mods' processor hooks are not run here.

use engine::cron::{CronCtx, JOBS};
use engine::doc::{Atom, Doc, DocRef, Obj, Val};
use engine::hooks::EngineHooks;
use engine::intents::RoomIntents;
use engine::processor::{self, global::GlobalCtx, RoomResult, TickCtx};
use engine::runner::{make, RunJob, RunOutput};
use engine::world::{MarketState, RoomIdx, RoomSnapshot, UserIdx, UserIds, UserState, World};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};
use util::jsstr::JsStr;

static NO_HOOKS: LazyLock<EngineHooks> = LazyLock::new(EngineHooks::default);

/// A player's private world.
pub struct Solo {
    pub world: World,
    user: UserIdx,
    /// vclock of each built-in cron's last run (tick.rs `cron_last`).
    cron_last: Vec<i64>,
}

/// More ticks behind than this (the player was not run for a while) and the private world jumps to the real time.
const MAX_CATCH_UP: u32 = 64;

impl Solo {
    /// The real world as it is now, without anything other players control. A room the player has nothing in is the
    /// same for every player's private world, and they share it (`neutral`). Only the rooms the player is in stay active.
    pub fn fork(w: &World, user: UserIdx) -> Solo {
        let me = w.users[user as usize].id;
        let me = me.as_str();
        let mut world = w.fork();
        world.rooms = w.rooms.iter().map(|r| if touches(r, me) { Arc::new(strip_room(r, me, &w.user_ids)) } else { neutral(r, &w.user_ids) }).collect();
        world.users = w.users.iter().enumerate().map(|(i, u)| if i as UserIdx == user { u.clone() } else { Arc::new(stranger(u)) }).collect();
        world.market = Arc::new(MarketState::empty());
        world.reindex();
        let mine: Vec<RoomIdx> = world.index.presence.get(user as usize).map(|p| p.keys().copied().collect()).unwrap_or_default();
        let active: Vec<RoomIdx> = world.active.take().into_iter().filter(|r| mine.contains(r)).collect();
        active.into_iter().for_each(|r| world.active.insert(r));
        let now = world.clock.at(world.time);
        Solo { world, user, cron_last: vec![now; JOBS.len()] }
    }

    /// Brings the private world to the real one's time, ticking through a short gap (the player was skipped), and takes
    /// over what the player gives the real one from outside the game: the code and the console commands.
    pub fn sync(&mut self, real: &World) {
        let mut caught = 0;
        while self.world.time < real.time && caught < MAX_CATCH_UP {
            self.step(Vec::new());
            caught += 1;
        }
        self.jump(real);
    }

    /// `sync` without ticking: the private world stood still while its twin did not run, and goes on from the real time.
    pub fn jump(&mut self, real: &World) {
        if self.world.time < real.time {
            self.world.time = real.time;
        }
        let (mine, theirs) = (&self.world.users[self.user as usize], &real.users[self.user as usize]);
        if !Arc::ptr_eq(&mine.code, &theirs.code) || !Arc::ptr_eq(&mine.console_queue, &theirs.console_queue) {
            let u = UserState { code: theirs.code.clone(), console_queue: theirs.console_queue.clone(), ..copy(mine) };
            self.world.users[self.user as usize] = Arc::new(u);
        }
    }

    /// The twin's job this tick, as `users_to_run` decides it in the private world, or the output the player gets
    /// there without a run (skipped, deactivated).
    pub fn job(&self) -> Result<RunJob, Vec<RunOutput>> {
        let (jobs, skipped) = make::users_to_run(&self.world, self.world.time);
        match jobs.into_iter().find(|j| j.user == self.user) {
            Some(job) => Ok(job),
            None => Err(skipped.into_iter().filter(|o| o.user == self.user).collect()),
        }
    }

    /// One tick of the private world with the twin's output (P2–P6 of tick.rs).
    pub fn step(&mut self, outs: Vec<RunOutput>) {
        let w = &mut self.world;
        let t = w.time;
        let mut saved = make::save_run(w, outs);
        let mut buckets = std::mem::take(&mut saved.buckets);
        for &r in buckets.keys() {
            w.active.insert(r);
        }
        let active = w.active.take();
        let rooms: Vec<(RoomIdx, RoomIntents)> = active.iter().map(|&r| (r, buckets.remove(&r).unwrap_or_else(|| RoomIntents { users: Vec::new() }))).collect();
        let mut results: Vec<RoomResult> = {
            let ctx = TickCtx {
                time: t,
                vnow: w.clock.at(t),
                seed: w.seed,
                compat: &w.compat,
                config: &w.config,
                meta: &w.meta,
                terrain: &w.terrain,
                access: &w.access,
                users: &w.users,
                user_ids: &w.user_ids,
                hooks: &NO_HOOKS.processor,
                order_override: None,
            };
            rooms.into_iter().map(|(r, intents)| processor::process_room(&ctx, r, &w.rooms[r as usize], intents)).collect()
        };
        results.sort_by_key(|r| r.room);
        processor::install(w, results);
        processor::global::run(w, &GlobalCtx { time: t, vnow: w.clock.at(t), hooks: &NO_HOOKS.processor, order_override: None });
        let g = t + 1;
        w.time = g;
        let now = w.clock.at(g);
        for (i, &(name, period, job)) in JOBS.iter().enumerate() {
            if now - self.cron_last[i] > period as i64 * 1000 {
                self.cron_last[i] = now;
                if !w.config.disabled_cronjobs.iter().any(|d| d == name) {
                    if let Err(e) = job(w, &mut CronCtx::new(w.seed, g, now, name)) {
                        eprintln!("anti-eval: cronjob '{name}' in a private world: {e}");
                    }
                }
            }
        }
    }
}

fn text<'a>(o: &'a Obj, k: &str) -> Option<&'a str> {
    o.get(Atom::intern(k)).and_then(Val::as_str)
}

/// Whose a user field is: the player's, an NPC's (Invader "2", Source Keeper "3") or nobody's, or another player's.
fn ours(user: Option<&str>, me: &str) -> bool {
    user.is_none_or(|u| u == me || u == "2" || u == "3")
}

/// Whether the player owns anything in the room: an object, a flag, a ruin's structure, a controller's sign or reservation.
fn touches(r: &RoomSnapshot, me: &str) -> bool {
    let by = |o: &Obj, k: &str| o.get(Atom::intern(k)).and_then(Val::as_obj).and_then(|x| text(x, "user")) == Some(me);
    r.flags.iter().any(|f| text(f, "user") == Some(me))
        || r.objects.iter().any(|d| text(&d.obj, "user") == Some(me) || by(&d.obj, "structure") || by(&d.obj, "sign") || by(&d.obj, "reservation"))
}

/// Real room snapshots by address, with the version every private world shares of the ones its player has nothing in.
type NeutralCache = HashMap<usize, (Weak<RoomSnapshot>, Arc<RoomSnapshot>)>;

static NEUTRAL: LazyLock<Mutex<NeutralCache>> = LazyLock::new(Default::default);

/// The room without any player's things, the same for every private world whose player has nothing there.
fn neutral(r: &Arc<RoomSnapshot>, ids: &UserIds) -> Arc<RoomSnapshot> {
    let key = Arc::as_ptr(r) as usize;
    let mut cache = NEUTRAL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((real, shared)) = cache.get(&key) {
        if real.upgrade().is_some_and(|real| Arc::ptr_eq(&real, r)) {
            return shared.clone();
        }
    }
    cache.retain(|_, (real, _)| real.strong_count() > 0);
    let shared = Arc::new(strip_room(r, "", ids));
    cache.insert(key, (Arc::downgrade(r), shared.clone()));
    shared
}

/// A room without other players' objects and flags, and with no event log of what they did.
fn strip_room(r: &RoomSnapshot, me: &str, ids: &UserIds) -> RoomSnapshot {
    let objects = r.objects.iter().filter_map(|d| kept(d, me)).collect();
    let flags: Arc<[Arc<Obj>]> = r.flags.iter().filter(|f| text(f, "user") == Some(me)).cloned().collect();
    RoomSnapshot::from_docs(r.info.clone(), objects, flags, Arc::from("[]"), r.map_view.clone(), r.processed_at, ids)
}

fn kept(d: &DocRef, me: &str) -> Option<DocRef> {
    let o = &d.obj;
    let kind = text(o, "type").unwrap_or("");
    if kind == "controller" {
        return Some(controller(d, me));
    }
    // a ruin's structure keeps its owner; a nuke is nobody's to watch land but its launcher's
    let ruin = o.get(Atom::intern("structure")).and_then(Val::as_obj).and_then(|s| text(s, "user"));
    let theirs = !ours(text(o, "user"), me) || !ours(ruin, me) || (kind == "nuke" && text(o, "user") != Some(me));
    (!theirs).then(|| d.clone())
}

/// Another player's controller as an unowned one; a sign or reservation of another player's taken off any controller.
fn controller(d: &DocRef, me: &str) -> DocRef {
    let o = &d.obj;
    let by = |k: &str| o.get(Atom::intern(k)).and_then(Val::as_obj).and_then(|x| text(x, "user"));
    let (mine, sign, reservation) = (ours(text(o, "user"), me), ours(by("sign"), me), ours(by("reservation"), me));
    if mine && sign && reservation {
        return d.clone();
    }
    let mut c = if mine {
        o.clone()
    } else {
        let mut c = Obj::new();
        for k in ["_id", "type", "room", "x", "y"] {
            if let Some(v) = o.get(Atom::intern(k)) {
                c.set(Atom::intern(k), v.clone());
            }
        }
        c.set(Atom::intern("level"), Val::Num(0.0));
        for (k, keep) in [("sign", sign), ("reservation", reservation)] {
            if let (true, Some(v)) = (keep, o.get(Atom::intern(k))) {
                c.set(Atom::intern(k), v.clone());
            }
        }
        c
    };
    for (k, keep) in [("sign", sign), ("reservation", reservation)] {
        if !keep {
            c.remove(Atom::intern(k));
        }
    }
    Doc::new(d.seq, c)
}

fn copy(u: &UserState) -> UserState {
    UserState {
        id: u.id,
        seq: u.seq,
        doc: u.doc.clone(),
        auth: u.auth.clone(),
        code: u.code.clone(),
        memory: u.memory.clone(),
        memory_version: u.memory_version,
        segments: u.segments.clone(),
        public_segments: u.public_segments.clone(),
        inter_shard: u.inter_shard.clone(),
        console_queue: u.console_queue.clone(),
        power_creeps: u.power_creeps.clone(),
        inbox: u.inbox.clone(),
    }
}

/// Another player as the private world keeps them: no Memory, segments, power creeps, console or inbox.
fn stranger(u: &UserState) -> UserState {
    UserState {
        memory: JsStr::from_str(""),
        segments: Arc::default(),
        public_segments: Arc::from(""),
        inter_shard: None,
        console_queue: Arc::from(Vec::new()),
        power_creeps: Arc::from(Vec::new()),
        inbox: Arc::default(),
        ..copy(u)
    }
}
