//! The engine polls the game API, runs every feature and publishes one JSON
//! snapshot per tick for the overlay, dashboard, phone map and gauges.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::Serialize;
use tokio::sync::broadcast;
use wt_api::{Client, Indicators, MapInfo, MapObj, State};

use crate::capture::{captures_dir, RawCapture};
use crate::brdb::{BrDb, Domain, GameMode};
use crate::config::{strip_tag, Config, OverlayConfig};
use crate::flight::{Alert, FlightInfo, FlightTracker, Level, VehicleLimits};
use crate::integrations::{looks_foreign, post_discord, LightState, Lights, MatchSummary, Translator};
use crate::killfeed::{self, FeedEvent};
use crate::recorder::{Recorder, Sample};
use crate::teams::{Team, TeamGraph};
use crate::testflight::{Perf, TestFlight};
use crate::tier::{self, TierEstimate};

const TICK: Duration = Duration::from_millis(200);
const END_GRACE: Duration = Duration::from_secs(4);
const HIT_FLASH: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize)]
pub struct VehicleView {
    pub id: String,
    pub name: String,
    pub br: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TankInfo {
    pub speed_kmh: Option<f64>,
    pub rpm: Option<f64>,
    pub crew_total: Option<f64>,
    pub crew_current: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LineupEntry {
    pub player: String,
    pub vehicle: String,
    pub br: Option<f32>,
    pub br_ambiguous: bool,
    pub vehicles_used: Vec<String>,
    pub kills: u32,
    pub deaths: u32,
    pub is_me: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Lineup {
    pub friendly: Vec<LineupEntry>,
    pub enemy: Vec<LineupEntry>,
    pub unknown: Vec<LineupEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FeedLine {
    pub t: f64,
    pub text: String,
    pub action: Option<killfeed::Action>,
    pub by_me: bool,
    pub on_me: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatLine {
    pub id: i64,
    pub sender: String,
    pub text: String,
    pub translated: Option<String>,
    pub enemy: bool,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MapView {
    pub generation: Option<i64>,
    pub map_min: Option<[f64; 2]>,
    pub map_max: Option<[f64; 2]>,
    pub grid_steps: Option<[f64; 2]>,
    pub grid_zero: Option<[f64; 2]>,
    pub objects: Vec<MapObj>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub connected: bool,
    pub in_battle: bool,
    pub battle_time_s: f64,
    pub army: Option<String>,
    pub mode: GameMode,
    pub player_name_set: bool,
    pub vehicle: Option<VehicleView>,
    pub flight: Option<FlightInfo>,
    pub tank: Option<TankInfo>,
    pub alerts: Vec<Alert>,
    pub tier: TierEstimate,
    pub lineup: Lineup,
    pub killfeed: Vec<FeedLine>,
    pub chat: Vec<ChatLine>,
    pub my_kills: u32,
    pub my_deaths: u32,
    pub match_id: Option<i64>,
    pub test_mode: bool,
    pub test_perf: Option<Perf>,
    pub overlay_edit: bool,
    pub overlay: OverlayConfig,
    pub map: Option<MapView>,
    pub lights: serde_json::Value,
    pub db_generated: String,
    pub db_vehicles: usize,
    /// Folder of the raw capture being written, if one is running.
    pub capture_dir: Option<String>,
}

#[derive(Default)]
struct PlayerInfo {
    vehicles: Vec<String>,
    kills: u32,
    deaths: u32,
}

/// Everything that resets at the start of each battle.
#[derive(Default)]
struct Battle {
    started: Option<Instant>,
    match_id: Option<i64>,
    army: Option<String>,
    seen_msgs: HashSet<i64>,
    feed: VecDeque<FeedLine>,
    chat: VecDeque<ChatLine>,
    teams: TeamGraph,
    players: BTreeMap<String, PlayerInfo>,
    my_vehicles: Vec<(String, String, Option<f32>)>,
    my_kills: u32,
    my_deaths: u32,
    killed_by: Vec<String>,
    victims: Vec<String>,
    last_hit: Option<Instant>,
    last_sample: Option<Instant>,
    flight: FlightTracker,
    tier: TierEstimate,
}

pub struct Shared {
    pub config: RwLock<Config>,
    pub brdb: RwLock<BrDb>,
    pub recorder: Mutex<Recorder>,
    snapshot: RwLock<Arc<String>>,
    tx: broadcast::Sender<Arc<String>>,
    test_mode: AtomicBool,
    overlay_edit: AtomicBool,
    map_image: tokio::sync::Mutex<Option<CachedImage>>,
    client: RwLock<Client>,
    chat_translations: Mutex<HashMap<i64, String>>,
    capture: Arc<RawCapture>,
}

pub type Engine = Arc<Shared>;

/// Map image bytes keyed by map generation.
type CachedImage = (Option<i64>, Arc<Vec<u8>>);

impl Shared {
    pub fn new(config: Config, recorder: Recorder) -> Engine {
        let (tx, _) = broadcast::channel(16);
        let capture = RawCapture::new();
        let client = make_client(&config.game_url, &capture);
        let brdb = load_brdb_override().unwrap_or_else(BrDb::bundled);
        Arc::new(Shared {
            config: RwLock::new(config),
            brdb: RwLock::new(brdb),
            recorder: Mutex::new(recorder),
            snapshot: RwLock::new(Arc::new("{}".into())),
            tx,
            test_mode: AtomicBool::new(false),
            overlay_edit: AtomicBool::new(false),
            map_image: tokio::sync::Mutex::new(None),
            client: RwLock::new(client),
            chat_translations: Mutex::new(HashMap::new()),
            capture,
        })
    }

    pub fn snapshot_json(&self) -> Arc<String> {
        self.snapshot.read().unwrap().clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<String>> {
        self.tx.subscribe()
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    pub fn set_config(&self, c: Config) -> Result<()> {
        c.save()?;
        *self.client.write().unwrap() = make_client(&c.game_url, &self.capture);
        *self.config.write().unwrap() = c;
        Ok(())
    }

    pub fn set_test_mode(&self, on: bool) {
        self.test_mode.store(on, Ordering::Relaxed);
    }

    pub fn test_mode(&self) -> bool {
        self.test_mode.load(Ordering::Relaxed)
    }

    pub fn set_overlay_edit(&self, on: bool) {
        self.overlay_edit.store(on, Ordering::Relaxed);
    }

    pub fn overlay_edit(&self) -> bool {
        self.overlay_edit.load(Ordering::Relaxed)
    }

    /// Folder of the raw capture being written, if any.
    pub fn capture_dir(&self) -> Option<std::path::PathBuf> {
        self.capture.active_dir()
    }

    fn client(&self) -> Client {
        self.client.read().unwrap().clone()
    }

    /// Download fresh BR data from the datamine and persist it.
    pub async fn refresh_brdb(&self) -> Result<usize> {
        let file = BrDb::download().await?;
        let n = file.vehicles.len();
        let p = crate::config::app_dir().join("vehicles.json");
        std::fs::create_dir_all(crate::config::app_dir())?;
        std::fs::write(p, serde_json::to_string(&file)?)?;
        *self.brdb.write().unwrap() = BrDb::from_file(file);
        Ok(n)
    }

    /// The current battle's map image, cached per map generation.
    pub async fn map_image(&self, generation: Option<i64>) -> Result<Arc<Vec<u8>>> {
        let mut g = self.map_image.lock().await;
        if let Some((gen, bytes)) = g.as_ref() {
            if *gen == generation && generation.is_some() {
                return Ok(bytes.clone());
            }
        }
        let bytes = Arc::new(self.client().map_image(generation).await?);
        *g = Some((generation, bytes.clone()));
        Ok(bytes)
    }
}

fn load_brdb_override() -> Option<BrDb> {
    let p = crate::config::app_dir().join("vehicles.json");
    let s = std::fs::read_to_string(p).ok()?;
    let f = serde_json::from_str(&s).ok()?;
    Some(BrDb::from_file(f))
}

/// Run forever.
pub async fn run(engine: Engine) {
    let mut runner = Runner::new(engine);
    let mut interval = tokio::time::interval(TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        runner.tick().await;
    }
}

struct Runner {
    e: Engine,
    t0: Instant,
    tick_n: u64,
    connected: bool,
    in_battle: bool,
    invalid_since: Option<Instant>,
    battle: Battle,
    state: State,
    ind: Indicators,
    map_info: MapInfo,
    map_objs: Vec<MapObj>,
    lights: Lights,
    translator: Arc<tokio::sync::Mutex<Translator>>,
    test: Option<(String, String, TestFlight)>,
    /// Last kill-feed / chat ids read. The game keeps these running across
    /// battles, so they must outlive [`Battle`].
    cursor: MsgCursor,
}

impl Runner {
    fn new(e: Engine) -> Self {
        Self {
            e,
            t0: Instant::now(),
            tick_n: 0,
            connected: false,
            in_battle: false,
            invalid_since: None,
            battle: Battle::default(),
            state: State::default(),
            ind: Indicators::default(),
            map_info: MapInfo::default(),
            map_objs: vec![],
            lights: Lights::default(),
            translator: Arc::new(tokio::sync::Mutex::new(Translator::default())),
            test: None,
            cursor: MsgCursor::default(),
        }
    }

    fn now_s(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    async fn tick(&mut self) {
        self.tick_n += 1;
        let client = self.e.client();
        let cfg = self.e.config();

        let (st, ind) = tokio::join!(client.state(), client.indicators());
        self.connected = st.is_ok() || ind.is_ok();
        if !self.connected {
            // Game closed: a restarted game numbers its messages from scratch.
            self.cursor = MsgCursor::default();
        }
        self.state = st.unwrap_or_default();
        self.ind = ind.unwrap_or_default();
        // While choosing a spawn the game reports a placeholder aircraft
        // ("dummy_plane"). It is not your vehicle: treat it as no vehicle.
        if self.ind.vehicle_type().is_some_and(is_placeholder_vehicle) {
            self.ind = Indicators::default();
        }

        if self.tick_n % 5 == 1 || !self.in_battle {
            if let Ok(mi) = client.map_info().await {
                self.map_info = mi;
            } else {
                self.map_info.valid = false;
            }
        }
        if self.map_info.valid && self.tick_n.is_multiple_of(2) {
            if let Ok(objs) = client.map_objects().await {
                self.map_objs = objs;
            }
        }

        // Battle lifecycle with a short grace period (loading screens, respawn).
        // Only the map means "in battle": in the hangar /indicators is valid too
        // (it describes the selected vehicle), while /map_info.json is not.
        let valid = self.connected && self.map_info.valid;
        if valid {
            self.invalid_since = None;
            if !self.in_battle {
                self.start_battle(&cfg);
            }
        } else if self.in_battle {
            let since = *self.invalid_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= END_GRACE {
                self.end_battle(&cfg).await;
            }
        }

        self.sync_capture(&cfg);

        if self.in_battle {
            self.track_vehicle(&cfg);
            if self.tick_n.is_multiple_of(5) {
                self.poll_hud(&client, &cfg).await;
                self.poll_chat(&client, &cfg).await;
            }
            self.update_flight(&cfg);
            self.record_sample();
            self.update_test_flight();
            self.update_tier(&cfg);
        } else {
            if self.connected && self.tick_n.is_multiple_of(5) {
                self.drain_feeds(&client).await;
            }
            if self.test.is_some() {
                self.save_test_flight();
            }
        }

        let alerts = if self.is_air() && self.state.valid() {
            self.battle.flight.alerts(&cfg.alerts)
        } else {
            vec![]
        };
        self.update_lights(&cfg, &alerts).await;
        self.publish(&cfg, alerts);
    }

    fn is_air(&self) -> bool {
        self.ind.army() == Some("air") || self.battle.army.as_deref() == Some("air")
    }

    fn domain(&self) -> Option<Domain> {
        self.battle.army.as_deref().and_then(Domain::from_army)
    }

    /// Keep a raw capture open exactly while in battle with the option on.
    /// Checked every tick, so toggling it mid-battle works.
    fn sync_capture(&mut self, cfg: &Config) {
        let want = cfg.raw_capture && self.in_battle;
        let active = self.e.capture.active_dir().is_some();
        if want && !active {
            if let Err(e) = self.e.capture.begin(&captures_dir()) {
                tracing::warn!("raw capture: {e}");
            }
        } else if !want && active {
            self.e.capture.end();
        }
    }

    fn start_battle(&mut self, cfg: &Config) {
        self.in_battle = true;
        self.battle = Battle { started: Some(Instant::now()), ..Default::default() };
        self.sync_anchors(cfg);
        let army = self.ind.army().map(str::to_string);
        self.battle.army = army.clone();
        match self.e.recorder.lock().unwrap().start_match(army.as_deref(), &cfg.player_name) {
            Ok(id) => self.battle.match_id = Some(id),
            Err(e) => tracing::warn!("recorder: {e}"),
        }
        self.e.chat_translations.lock().unwrap().clear();
        tracing::info!("battle started");
    }

    async fn end_battle(&mut self, cfg: &Config) {
        self.in_battle = false;
        let b = std::mem::take(&mut self.battle);
        let dur = b.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0) - END_GRACE.as_secs_f64();
        let dur = dur.max(0.0);
        if let Some(id) = b.match_id {
            let rec = self.e.recorder.lock().unwrap();
            if b.my_vehicles.is_empty() && b.feed.is_empty() && dur < 20.0 {
                // Nothing happened (e.g. a menu blip): don't keep an empty match.
                let _ = rec.delete_match(id);
            } else {
                let _ = rec.end_match(id, dur, Some(&b.tier.label));
            }
        }
        self.save_test_flight();
        if !b.my_vehicles.is_empty() {
            let summary = MatchSummary {
                player: if cfg.player_name.is_empty() { "Unknown pilot".into() } else { cfg.player_name.clone() },
                army: b.army.clone(),
                vehicles: b.my_vehicles.iter().map(|(_, n, br)| (n.clone(), *br)).collect(),
                duration_s: dur,
                kills: b.my_kills as usize,
                deaths: b.my_deaths as usize,
                tier_label: b.tier.label.clone(),
                killed_by: b.killed_by.clone(),
                victims: b.victims.clone(),
            };
            let dc = cfg.discord.clone();
            tokio::spawn(async move {
                if let Err(e) = post_discord(&dc, &summary).await {
                    tracing::warn!("discord: {e}");
                }
            });
        }
        tracing::info!("battle ended");
    }

    fn track_vehicle(&mut self, cfg: &Config) {
        if self.battle.army.is_none() {
            if let Some(a) = self.ind.army() {
                self.battle.army = Some(a.to_string());
                if let Some(id) = self.battle.match_id {
                    let _ = self.e.recorder.lock().unwrap().set_army(id, a);
                }
            }
        }
        let Some(raw) = self.ind.vehicle_type().map(str::to_string) else { return };
        if self.battle.my_vehicles.iter().any(|(id, _, _)| *id == raw) {
            return;
        }
        let (name, br) = {
            let db = self.e.brdb.read().unwrap();
            match db.by_id(&raw) {
                Some(v) => (v.display_name().to_string(), Some(v.br(cfg.mode))),
                None => (raw.rsplit('/').next().unwrap_or(&raw).to_string(), None),
            }
        };
        if let Some(id) = self.battle.match_id {
            let _ = self.e.recorder.lock().unwrap().add_vehicle(id, &raw, &name, br);
        }
        self.battle.my_vehicles.push((raw, name, br));
        self.battle.flight.reset();
    }

    fn current_vehicle(&self, cfg: &Config) -> Option<VehicleView> {
        let raw = self.ind.vehicle_type()?;
        let db = self.e.brdb.read().unwrap();
        Some(match db.by_id(raw) {
            Some(v) => VehicleView { id: v.id.clone(), name: v.display_name().into(), br: Some(v.br(cfg.mode)) },
            None => VehicleView { id: raw.into(), name: raw.rsplit('/').next().unwrap_or(raw).into(), br: None },
        })
    }

    /// Outside battles, read and discard the kill feed and chat so the next
    /// battle starts after the last message of this one (the game keeps old
    /// messages in its buffer, and ids keep counting across battles).
    async fn drain_feeds(&mut self, client: &Client) {
        if let Ok(h) = client.hudmsg(self.cursor.evt, self.cursor.dmg).await {
            self.cursor.evt = h.events.iter().map(|e| e.id).fold(self.cursor.evt, i64::max);
            self.cursor.dmg = h.damage.iter().map(|d| d.id).fold(self.cursor.dmg, i64::max);
        }
        if let Ok(c) = client.gamechat(self.cursor.chat).await {
            self.cursor.chat = c.iter().map(|m| m.id).fold(self.cursor.chat, i64::max);
        }
    }

    async fn poll_hud(&mut self, client: &Client, cfg: &Config) {
        let Ok(h) = client.hudmsg(self.cursor.evt, self.cursor.dmg).await else { return };
        if let Some(m) = h.events.iter().map(|e| e.id).max() {
            self.cursor.evt = self.cursor.evt.max(m);
        }
        if let Some(m) = h.damage.iter().map(|d| d.id).max() {
            self.cursor.dmg = self.cursor.dmg.max(m);
        }
        // On the first read after the app starts, the game's buffer can still hold
        // the previous battle: keep only the part after `time` last went backwards.
        let damage = current_battle_tail(h.damage, |d| d.time);
        // Battle-relative time so events line up with recorded samples.
        let now = self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0);
        let me = me_key(cfg);
        for d in damage {
            if !self.battle.seen_msgs.insert(d.id) || killfeed::is_untranslated(&d.msg) {
                continue;
            }
            let ev = killfeed::parse(&d.msg);
            let (by_me, on_me) = match &ev {
                Some(ev) => (
                    cfg.is_me(&ev.actor.player),
                    ev.target.as_ref().map(|t| cfg.is_me(&t.player)).unwrap_or(false),
                ),
                None => (false, false),
            };
            if let Some(ev) = &ev {
                self.apply_event(ev, by_me, on_me, &me);
                if let Some(id) = self.battle.match_id {
                    let _ = self.e.recorder.lock().unwrap().add_event(id, now, ev, &d.msg, by_me, on_me);
                }
            }
            self.battle.feed.push_back(FeedLine {
                t: now,
                text: d.msg.clone(),
                action: ev.as_ref().map(|e| e.action),
                by_me,
                on_me,
            });
            while self.battle.feed.len() > 40 {
                self.battle.feed.pop_front();
            }
        }
    }

    fn apply_event(&mut self, ev: &FeedEvent, by_me: bool, on_me: bool, me: &str) {
        let key = |p: &str, is_me: bool| if is_me { me.to_string() } else { strip_tag(p).to_string() };
        let a = key(&ev.actor.player, by_me);
        let pa = self.battle.players.entry(a.clone()).or_default();
        if pa.vehicles.last() != Some(&ev.actor.vehicle) {
            pa.vehicles.retain(|v| v != &ev.actor.vehicle);
            pa.vehicles.push(ev.actor.vehicle.clone());
        }
        if ev.action.is_kill() && ev.target.is_some() {
            pa.kills += 1;
        }
        if matches!(ev.action, killfeed::Action::Crashed | killfeed::Action::Wrecked) {
            pa.deaths += 1;
        }
        self.battle.teams.touch(&a);

        if let Some(t) = &ev.target {
            let b = key(&t.player, on_me);
            let pb = self.battle.players.entry(b.clone()).or_default();
            if pb.vehicles.last() != Some(&t.vehicle) {
                pb.vehicles.retain(|v| v != &t.vehicle);
                pb.vehicles.push(t.vehicle.clone());
            }
            if ev.action.is_kill() {
                pb.deaths += 1;
            }
            self.battle.teams.opposed(&a, &b);
        }

        if by_me && ev.action.is_kill() {
            if let Some(t) = &ev.target {
                self.battle.my_kills += 1;
                self.battle.victims.push(format!("{} ({})", strip_tag(&t.player), t.vehicle));
            }
        }
        if on_me {
            if ev.action.is_kill() {
                self.battle.my_deaths += 1;
                self.battle.killed_by.push(format!("{} ({})", strip_tag(&ev.actor.player), ev.actor.vehicle));
            }
            self.battle.last_hit = Some(Instant::now());
        }
        if by_me && matches!(ev.action, killfeed::Action::Crashed | killfeed::Action::Wrecked) {
            self.battle.my_deaths += 1;
        }
    }

    async fn poll_chat(&mut self, client: &Client, cfg: &Config) {
        let Ok(msgs) = client.gamechat(self.cursor.chat).await else { return };
        for m in msgs {
            if m.id <= self.cursor.chat {
                continue;
            }
            self.cursor.chat = m.id;
            let line = ChatLine {
                id: m.id,
                sender: m.sender.clone(),
                text: m.msg.clone(),
                translated: None,
                enemy: m.enemy,
                mode: m.mode.clone(),
            };
            if looks_foreign(&m.msg, &cfg.translator.target) {
                let tr = self.translator.clone();
                let tcfg = cfg.translator.clone();
                let e = self.e.clone();
                let (id, text) = (m.id, m.msg.clone());
                tokio::spawn(async move {
                    if let Some(t) = tr.lock().await.translate(&tcfg, &text).await {
                        e.chat_translations.lock().unwrap().insert(id, t);
                    }
                });
            }
            self.battle.chat.push_back(line);
            while self.battle.chat.len() > 40 {
                self.battle.chat.pop_front();
            }
        }
    }

    fn limits(&self, cfg: &Config) -> VehicleLimits {
        let id = self.ind.vehicle_type().map(|v| v.rsplit('/').next().unwrap_or(v).to_lowercase());
        let pv = id.as_ref().and_then(|i| cfg.alerts.per_vehicle.get(i));
        // Fall back to the WEP duration measured in test flights.
        let measured = id.as_ref().and_then(|i| {
            self.e
                .recorder
                .lock()
                .unwrap()
                .load_perf(i)
                .ok()
                .flatten()
                .and_then(|p| p.get("wep_longest_s").and_then(|x| x.as_f64()))
        });
        VehicleLimits {
            water_warn_c: pv.and_then(|p| p.water_temp_warn_c).unwrap_or(cfg.alerts.water_temp_warn_c),
            oil_warn_c: pv.and_then(|p| p.oil_temp_warn_c).unwrap_or(cfg.alerts.oil_temp_warn_c),
            wep_limit_s: pv.and_then(|p| p.wep_limit_s).or(measured),
        }
    }

    fn update_flight(&mut self, cfg: &Config) {
        if !(self.is_air() && self.state.valid()) {
            return;
        }
        // Cache limits per tick cheaply: load_perf is a tiny indexed query.
        let limits = self.limits(cfg);
        let t = self.now_s();
        let map = if self.map_info.valid { Some((&self.map_info, self.map_objs.as_slice())) } else { None };
        self.battle.flight.update(t, &self.state, &self.ind, map, &limits);
    }

    fn record_sample(&mut self) {
        let Some(id) = self.battle.match_id else { return };
        if self.battle.last_sample.map(|t| t.elapsed() < Duration::from_millis(500)).unwrap_or(false) {
            return;
        }
        self.battle.last_sample = Some(Instant::now());
        let me = self.map_objs.iter().find(|o| o.icon == "Player");
        let f = &self.battle.flight.info;
        let air = self.is_air() && self.state.valid();
        let s = Sample {
            t: self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0),
            x: me.and_then(|m| m.x),
            y: me.and_then(|m| m.y),
            alt: if air { f.alt_m } else { None },
            tas: if air { f.tas_kmh } else { self.ind.speed() },
            vy: if air { f.vy_ms } else { None },
            ny: if air { f.ny } else { None },
            fuel: if air { f.fuel_kg } else { None },
            throttle: if air { f.throttle_pct } else { None },
            water: if air { f.water_c } else { None },
            oil: if air { f.oil_c } else { None },
            energy: if air { f.energy_height_m } else { None },
        };
        if me.is_none() && !air && s.tas.is_none() {
            return; // dead / spectating, nothing to record
        }
        let _ = self.e.recorder.lock().unwrap().add_sample(id, &s);
    }

    fn update_test_flight(&mut self) {
        let on = self.e.test_mode() && self.is_air() && self.state.valid();
        let vid = self.ind.vehicle_type().map(|v| v.rsplit('/').next().unwrap_or(v).to_lowercase());
        if !on || vid.is_none() {
            if !self.e.test_mode() {
                self.save_test_flight();
            }
            return;
        }
        let vid = vid.unwrap();
        if self.test.as_ref().map(|(id, _, _)| id != &vid).unwrap_or(false) {
            self.save_test_flight();
        }
        if self.test.is_none() {
            let name = self
                .e
                .brdb
                .read()
                .unwrap()
                .by_id(&vid)
                .map(|v| v.display_name().to_string())
                .unwrap_or_else(|| vid.clone());
            self.test = Some((vid, name, TestFlight::default()));
        }
        let t = self.now_s();
        if let Some((_, _, tf)) = self.test.as_mut() {
            tf.update(t, &self.battle.flight.info);
        }
    }

    fn save_test_flight(&mut self) {
        let Some((vid, name, tf)) = self.test.take() else { return };
        if tf.perf.bands.is_empty() {
            return;
        }
        let rec = self.e.recorder.lock().unwrap();
        let mut merged: Perf = rec
            .load_perf(&vid)
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        merged.merge(&tf.perf);
        if let Ok(v) = serde_json::to_value(&merged) {
            let _ = rec.save_perf(&vid, &name, &v);
        }
    }

    fn update_tier(&mut self, cfg: &Config) {
        let domain = self.domain();
        let me = me_key(cfg);
        let db = self.e.brdb.read().unwrap();
        let my_br = cfg
            .lineup_br_override
            .or_else(|| self.battle.my_vehicles.iter().filter_map(|(_, _, br)| *br).fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.max(b)))));
        let mut seen: HashMap<String, f32> = HashMap::new();
        for (player, info) in &self.battle.players {
            if *player == me {
                continue;
            }
            for v in &info.vehicles {
                if let Some(r) = db.resolve(v, cfg.mode, domain) {
                    // Only same-domain vehicles say anything about matchmaking.
                    if domain.map(|d| d == r.domain).unwrap_or(true) {
                        seen.insert(v.clone(), r.br);
                    }
                }
            }
        }
        let seen: Vec<(String, f32)> = seen.into_iter().collect();
        self.battle.tier = tier::estimate(my_br, &seen);
    }

    /// You + friends anchor the friendly side. Re-applied every tick so that
    /// setting the nickname mid-battle (common on first run) works at once.
    fn sync_anchors(&mut self, cfg: &Config) {
        let me = me_key(cfg);
        let friends = cfg.friends.iter().map(|f| f.trim()).filter(|f| !f.is_empty());
        self.battle.teams.set_anchors(std::iter::once(me.as_str()).chain(friends));
    }

    fn lineup(&mut self, cfg: &Config) -> Lineup {
        self.sync_anchors(cfg);
        let me = me_key(cfg);
        let domain = self.domain();
        let db = self.e.brdb.read().unwrap();
        let mut out = Lineup::default();
        let names: Vec<String> = self.battle.players.keys().cloned().collect();
        for name in names {
            let team = self.battle.teams.team_of(&name);
            let info = &self.battle.players[&name];
            let Some(vehicle) = info.vehicles.last().cloned() else { continue };
            let r = db.resolve(&vehicle, cfg.mode, domain);
            let e = LineupEntry {
                player: if name == me { cfg.player_name.clone() } else { name.clone() },
                vehicle,
                br: r.as_ref().map(|r| r.br),
                br_ambiguous: r.as_ref().map(|r| r.ambiguous).unwrap_or(false),
                vehicles_used: info.vehicles.clone(),
                kills: info.kills,
                deaths: info.deaths,
                is_me: name == me,
            };
            match team {
                Team::Friendly => out.friendly.push(e),
                Team::Enemy => out.enemy.push(e),
                Team::Unknown => out.unknown.push(e),
            }
        }
        let by_br = |a: &LineupEntry, b: &LineupEntry| b.br.partial_cmp(&a.br).unwrap_or(std::cmp::Ordering::Equal);
        out.friendly.sort_by(by_br);
        out.enemy.sort_by(by_br);
        out.unknown.sort_by(by_br);
        out
    }

    async fn update_lights(&mut self, cfg: &Config, alerts: &[Alert]) {
        if !cfg.lights.wooting && !cfg.lights.webhook {
            return;
        }
        let hit = self.battle.last_hit.map(|t| t.elapsed() < HIT_FLASH).unwrap_or(false);
        let crit = |code: &str| alerts.iter().any(|a| a.code == code && a.level >= Level::Warn);
        let state = if hit {
            LightState::Hit
        } else if alerts.iter().any(|a| (a.code == "water" || a.code == "oil") && a.level == Level::Critical) {
            LightState::Overheat
        } else if crit("fuel") {
            LightState::LowFuel
        } else if self.battle.flight.info.wep_active && self.in_battle {
            LightState::Wep
        } else {
            LightState::Idle
        };
        let blink_on = (self.t0.elapsed().as_millis() / 250).is_multiple_of(2);
        self.lights.apply(&cfg.lights, state, blink_on).await;
    }

    fn publish(&mut self, cfg: &Config, alerts: Vec<Alert>) {
        let lineup = if self.in_battle { self.lineup(cfg) } else { Lineup::default() };
        let translations = self.e.chat_translations.lock().unwrap().clone();
        let chat = self
            .battle
            .chat
            .iter()
            .rev()
            .take(30)
            .rev()
            .map(|c| ChatLine { translated: translations.get(&c.id).cloned(), ..c.clone() })
            .collect();
        let air = self.is_air() && self.state.valid();
        let (generated, count) = {
            let db = self.e.brdb.read().unwrap();
            (db.generated.clone(), db.len())
        };
        let snap = Snapshot {
            connected: self.connected,
            in_battle: self.in_battle,
            battle_time_s: self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0),
            army: self.battle.army.clone().or_else(|| self.ind.army().map(str::to_string)),
            mode: cfg.mode,
            player_name_set: !cfg.player_name.trim().is_empty(),
            vehicle: if self.in_battle { self.current_vehicle(cfg) } else { None },
            flight: if air { Some(self.battle.flight.info.clone()) } else { None },
            tank: if self.ind.army() == Some("tank") && self.ind.valid() {
                Some(TankInfo {
                    speed_kmh: self.ind.speed(),
                    rpm: self.ind.rpm(),
                    crew_total: self.ind.crew_total(),
                    crew_current: self.ind.crew_current(),
                })
            } else {
                None
            },
            alerts,
            tier: self.battle.tier.clone(),
            lineup,
            killfeed: self.battle.feed.iter().rev().take(15).cloned().collect(),
            chat,
            my_kills: self.battle.my_kills,
            my_deaths: self.battle.my_deaths,
            match_id: self.battle.match_id,
            test_mode: self.e.test_mode(),
            test_perf: self.test.as_ref().map(|(_, _, t)| t.perf.clone()),
            overlay_edit: self.e.overlay_edit(),
            overlay: cfg.overlay.clone(),
            map: if self.in_battle && self.map_info.valid {
                Some(MapView {
                    generation: self.map_info.map_generation,
                    map_min: self.map_info.map_min,
                    map_max: self.map_info.map_max,
                    grid_steps: self.map_info.grid_steps,
                    grid_zero: self.map_info.grid_zero,
                    objects: self.map_objs.clone(),
                })
            } else {
                None
            },
            lights: self.lights.status(),
            db_generated: generated,
            db_vehicles: count,
            capture_dir: self.e.capture.active_dir().map(|p| p.display().to_string()),
        };
        let json = Arc::new(serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into()));
        *self.e.snapshot.write().unwrap() = json.clone();
        let _ = self.e.tx.send(json);
    }
}

/// 8111 client that hands every raw response to the capture (a no-op unless one is open).
fn make_client(url: &str, capture: &Arc<RawCapture>) -> Client {
    let c = capture.clone();
    Client::new(url).with_tap(Arc::new(move |path, body| c.record(path, body)))
}

#[derive(Debug, Default, Clone, Copy)]
struct MsgCursor {
    evt: i64,
    dmg: i64,
    chat: i64,
}

/// Messages of the current battle out of one /hudmsg read. Ids keep counting
/// across battles but `time` (seconds into the battle) restarts, so whatever
/// comes before the last point where `time` goes backwards is an older battle.
fn current_battle_tail<T>(mut msgs: Vec<T>, time: impl Fn(&T) -> i64) -> Vec<T> {
    let cut = msgs.windows(2).rposition(|w| time(&w[1]) < time(&w[0])).map_or(0, |i| i + 1);
    msgs.split_off(cut)
}

/// `/indicators` "type" values that aren't a real vehicle (spawn screen).
fn is_placeholder_vehicle(t: &str) -> bool {
    t.rsplit('/').next().unwrap_or(t).starts_with("dummy")
}

/// Internal key used for "you" in the team graph and player table.
fn me_key(cfg: &Config) -> String {
    if cfg.player_name.trim().is_empty() {
        "\u{0}me".into()
    } else {
        cfg.player_name.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_current_battle_messages() {
        // Real buffer shape (2026-12-11): old battle up to t=557, new one from t=14.
        let times = |v: Vec<i64>| current_battle_tail(v, |t| *t);
        assert_eq!(times(vec![179, 182, 557, 557, 14, 14, 20]), vec![14, 14, 20]);
        assert_eq!(times(vec![5, 9, 9, 30]), vec![5, 9, 9, 30]);
        assert_eq!(times(vec![]), Vec::<i64>::new());
        assert_eq!(times(vec![300, 2, 400, 3]), vec![3]);
    }

    #[test]
    fn spawn_screen_placeholder_is_not_a_vehicle() {
        // Real /indicators types seen on 2026-12-10.
        assert!(is_placeholder_vehicle("dummy_plane"));
        assert!(!is_placeholder_vehicle("su_30mk2v_venezuela"));
        assert!(!is_placeholder_vehicle("tankModels/germ_thyssen_henschel_tam_2ip"));
    }
}
