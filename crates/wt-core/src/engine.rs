//! The engine polls the game API, runs every feature and publishes one JSON
//! snapshot per tick for the overlay, dashboard, phone map and gauges.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;
use tokio::sync::broadcast;
use wt_api::{Client, Indicators, MapInfo, MapObj, State};

use crate::capture::{captures_dir, RawCapture};
use crate::brdb::{BrDb, Domain, GameMode};
use crate::climb::ClimbLearner;
use crate::config::{AlertConfig, strip_tag, Config, OverlayConfig, VoiceConfig};
use crate::flight::{Alert, FlightInfo, FlightTracker, Level, VehicleLimits};
use crate::integrations::{looks_foreign, post_discord, LightState, Lights, MatchSummary, Translator};
use crate::killfeed::{self, FeedEvent, Medal};
use crate::maps::MapFrame;
use crate::met::{Met, Regulars};
use crate::recorder::{PastLineup, Recorder, Sample};
use crate::route::{Field, Pace, Terrain};
use crate::server_replays::{ServerReplays, Told};
use crate::tank::{TankInfo, TankTracker};
use crate::teams::{Team, TeamGraph};
use crate::testflight::{Perf, TestFlight};
use crate::threats::{Sightings, Threat};
use crate::thunderspots::{MapFacts, SpotsView, ThunderSpots};
use crate::tier::{self, TierEstimate, TierStatus};
use crate::update::UpdateInfo;

const TICK: Duration = Duration::from_millis(200);
const END_GRACE: Duration = Duration::from_secs(4);
/// How far below the usual limit an engine's own overheat temperature can be.
const LEARNED_BELOW_C: f64 = 15.0;
const HIT_FLASH: Duration = Duration::from_millis(1500);
/// Kill-feed lines are stamped with seconds since the mission started, 5-8 s
/// before we see the map. A line stamped well after our own start is from earlier.
const STALE_SLACK_S: f64 = 30.0;
/// ... checked during this many seconds of a battle (see `poll_hud`).
const STALE_WINDOW_S: f64 = 60.0;
/// With no spawn points, airfields, capture zones or teammates on the map after this
/// long, the session is a test drive (or a hangar test flight), not a battle.
const TEST_DRIVE_AFTER: Duration = Duration::from_secs(12);
/// A map has to stay this long before its picture is kept: while a new one loads,
/// the game still hands out the last one's.
const PICTURE_AFTER: Duration = Duration::from_secs(6);

/// What the current map is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    /// Not decided yet (the first seconds of a map).
    #[default]
    Unknown,
    /// A real battle with other players.
    Battle,
    /// A test drive / test flight against AI targets: never recorded.
    TestDrive,
}

/// What got you last in this battle.
#[derive(Debug, Clone, Serialize)]
pub struct LastDeath {
    /// Battle second.
    pub t: f64,
    pub player: String,
    pub vehicle: String,
    /// How often this vehicle had got you before, in all recorded battles.
    pub before: u32,
}

/// The battle that just ended, kept on screen in the hangar until the next one.
#[derive(Debug, Clone, Serialize)]
pub struct LastBattle {
    pub match_id: Option<i64>,
    pub army: Option<String>,
    pub vehicles: Vec<VehicleView>,
    pub duration_s: f64,
    /// Unix seconds.
    pub ended_at: i64,
    pub tier: TierEstimate,
    pub lineup: Lineup,
    pub killfeed: Vec<FeedLine>,
    pub my_kills: u32,
    pub my_deaths: u32,
    pub killed_by: Vec<String>,
    /// ThunderSpots view of the map, when it was recognised.
    pub spots: Option<SpotsView>,
    pub medals: Vec<Medal>,
}

/// Running totals since the app started (test drives excluded).
#[derive(Debug, Clone, Default, Serialize)]
pub struct SessionTotals {
    pub battles: u32,
    pub kills: u32,
    pub deaths: u32,
    /// Battles with a proven uptier (partial or full).
    pub uptiers: u32,
    pub full_uptiers: u32,
    /// Battles where you were likely top tier or downtiered.
    pub top_or_down: u32,
    /// Unix seconds of the first battle counted.
    pub since: Option<i64>,
}

impl SessionTotals {
    /// Count a verdict, or take it back with -1.
    fn count(&mut self, verdict: TierStatus, by: i32) {
        let add = |n: &mut u32, yes: bool| *n = n.saturating_add_signed(if yes { by } else { 0 });
        add(&mut self.uptiers, matches!(verdict, TierStatus::Uptier | TierStatus::FullUptier));
        add(&mut self.full_uptiers, verdict == TierStatus::FullUptier);
        add(&mut self.top_or_down, verdict == TierStatus::LikelyTopTier);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VehicleView {
    pub id: String,
    pub name: String,
    pub br: Option<f32>,
}

/// A vehicle of the lineup you took into this battle, as far as the app knows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Taken {
    /// To say that it is in the lineup or isn't (see [`Shared::say_lineup`]).
    pub key: String,
    pub name: String,
    pub br: f32,
    /// This is the vehicle with its guided weapons, which raise its BR.
    pub guided: bool,
    pub counts: bool,
    pub spawned: bool,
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
    /// Whether this vehicle counts towards the verdict: only vehicles of your
    /// battle's own type do (an aircraft in a ground battle doesn't).
    pub counted: bool,
    /// You were in earlier battles together.
    pub met: Option<Met>,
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
    pub grid_size: Option<[f64; 2]>,
    /// Which map it is, for `/api/maps/<key>` (see [`crate::maps`]).
    pub key: Option<String>,
    pub objects: Vec<MapObj>,
}

/// The way to the place you picked on the ground map (see [`crate::route`]).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RouteView {
    /// The place, on the map image (0..1).
    pub to: [f64; 2],
    /// From you to it. Empty while it is worked out and while you have no vehicle.
    pub points: Vec<[f64; 2]>,
    pub metres: Option<f64>,
    pub seconds: Option<f64>,
    /// As the crow flies, for the range.
    pub straight_m: Option<f64>,
    /// The only way goes over something that looks closed.
    pub crosses: bool,
    /// Why there is no line.
    pub note: Option<&'static str>,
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
    /// Your lineup in this battle, whose highest BR is yours. Empty when you set the BR.
    pub my_lineup: Vec<Taken>,
    pub lineup: Lineup,
    /// The enemy's planes, helicopters and anti-air in a ground battle.
    pub threats: Vec<Threat>,
    pub killfeed: Vec<FeedLine>,
    pub chat: Vec<ChatLine>,
    pub my_kills: u32,
    pub my_deaths: u32,
    /// Medals you got in this battle, in order.
    pub medals: Vec<Medal>,
    pub match_id: Option<i64>,
    pub test_mode: bool,
    pub test_perf: Option<Perf>,
    pub overlay_edit: bool,
    /// You are in an aircraft right now, also in a ground battle: the game shows its
    /// flight HUD, so the overlay uses its flying height.
    pub flying: bool,
    /// You are in an anti-air vehicle right now: the game may draw its radar in the
    /// top left corner, so the overlay stands beside it.
    pub anti_air: bool,
    pub overlay: OverlayConfig,
    pub voice: VoiceConfig,
    pub map: Option<MapView>,
    pub route: Option<RouteView>,
    pub lights: serde_json::Value,
    pub db_generated: String,
    pub db_vehicles: usize,
    /// Folder of the raw capture being written, if one is running.
    pub capture_dir: Option<String>,
    /// Battle or test drive (only meaningful while `in_battle`).
    pub session: SessionKind,
    /// The last finished battle, while in the hangar.
    pub last_battle: Option<LastBattle>,
    /// What got you last, for the respawn screen.
    pub last_death: Option<LastDeath>,
    /// ThunderSpots view of this battle's map (Ground RB Domination maps it covers).
    pub spots: Option<SpotsView>,
    /// Why this battle has no ThunderSpots view (Conquest, uncovered map…),
    /// once the lookup has given up.
    pub spots_note: Option<String>,
    /// Why the chat isn't translated, when it should be.
    pub chat_note: Option<String>,
    /// The user wants WarDevOps' in-game pictures under the map.
    pub prints: bool,
    /// Battles marked won or lost from the game's replays since the app started. It
    /// going up tells the pages to ask for the results again.
    pub replay_results: u32,
    pub session_totals: SessionTotals,
    /// The desktop app's updater (`off` in headless mode).
    pub update: UpdateInfo,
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
    /// Your current vehicle is an aircraft. `army` stays what the battle started with.
    flying: bool,
    /// Battle second your current flight began.
    airborne: Option<f64>,
    seen_msgs: HashSet<i64>,
    /// The game's time on the newest kill-feed line taken in.
    last_line: Option<i64>,
    feed: VecDeque<FeedLine>,
    chat: VecDeque<ChatLine>,
    teams: TeamGraph,
    players: BTreeMap<String, PlayerInfo>,
    my_vehicles: Vec<(String, String, Option<f32>)>,
    my_kills: u32,
    my_deaths: u32,
    killed_by: Vec<String>,
    victims: Vec<String>,
    medals: Vec<Medal>,
    last_hit: Option<Instant>,
    last_death: Option<LastDeath>,
    last_sample: Option<Instant>,
    flight: FlightTracker,
    tank: TankTracker,
    sightings: Sightings,
    /// Everyone in your earlier battles.
    regulars: Regulars,
    /// The mission status saved last (see [`Recorder::set_game_status`]).
    game_status: String,
    tier: TierEstimate,
    kind: SessionKind,
    /// The battle began while we were watching the hangar, so kill-feed times can
    /// be checked against our own clock (see [`STALE_SLACK_S`]).
    from_hangar: bool,
    /// When map objects first arrived.
    map_since: Option<Instant>,
    /// When it began, in seconds since 1970.
    began: i64,
    /// Your last lineup with one of the vehicles spawned so far. The matchmaker uses the
    /// lineup's highest BR, which you may not have spawned yet.
    past: Option<PastLineup>,
    my_lineup: Vec<Taken>,
    /// Filled in by a background lookup once the map is recognised. Per battle, so
    /// a late answer can never land in the next battle.
    spots: Arc<Mutex<Option<SpotsView>>>,
    /// Why there is no ThunderSpots view, once the lookup has given up.
    spots_note: Arc<Mutex<Option<String>>>,
    spots_asked: bool,
    /// Battle second of the last lookup; a view without your side is asked
    /// again a little later.
    spots_asked_at: f64,
}

/// A place on one map, on its image (0..1). The map goes by its frame: back from a
/// plane the game can give the same map another number.
type Place = (MapFrame, [f64; 2]);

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
    /// Why the last translation failed.
    chat_note: Mutex<Option<String>>,
    capture: Arc<RawCapture>,
    /// See [`Snapshot::replay_results`].
    replay_results: AtomicU32,
    /// A battle is on: nothing big is fetched meanwhile.
    in_battle: AtomicBool,
    /// What you said about your lineup in this battle: in it or not, by [`Taken::key`].
    lineup_said: Mutex<HashMap<String, bool>>,
    /// Where you asked the way to.
    route_to: Mutex<Option<Place>>,
    /// The map on screen, under the number the pages know it by ([`crate::maps::screen_id`]).
    screen: Mutex<Option<(i64, MapFrame)>>,
    /// Raised when another launch of the app asks this one to show its dashboard.
    pub show_dashboard: tokio::sync::Notify,
    pub thunderspots: ThunderSpots,
    /// Kept by the desktop shell, which checks, downloads and installs.
    update: RwLock<UpdateInfo>,
    /// Raised to look for an update now: the dashboard asks, or you open the app.
    pub check_update: tokio::sync::Notify,
    /// Raised when the dashboard asks the desktop shell to install it.
    pub install_update: tokio::sync::Notify,
    /// The `guide` page to show. Only the desktop shell listens; without it the
    /// page opens in the browser.
    pub guide_page: tokio::sync::watch::Sender<Option<String>>,
}

pub type Engine = Arc<Shared>;

/// The map picture last fetched: for which map, when that map was first asked for,
/// and whether it was fetched late enough to be that map's (see [`PICTURE_AFTER`]).
struct CachedImage {
    id: i64,
    since: Instant,
    settled: bool,
    bytes: Arc<Vec<u8>>,
}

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
            chat_note: Mutex::new(None),
            capture,
            replay_results: AtomicU32::new(0),
            in_battle: AtomicBool::new(false),
            lineup_said: Mutex::new(HashMap::new()),
            route_to: Mutex::new(None),
            screen: Mutex::new(None),
            show_dashboard: tokio::sync::Notify::new(),
            update: RwLock::new(UpdateInfo::default()),
            check_update: tokio::sync::Notify::new(),
            install_update: tokio::sync::Notify::new(),
            guide_page: tokio::sync::watch::Sender::new(None),
            thunderspots: ThunderSpots::new(crate::config::app_dir().join("thunderspots")),
        })
    }

    /// Take from the game's replays who won, your lineup and the battle's highest BR. The
    /// game saves one as the battle ends, so this is asked then, when the app starts and
    /// when the settings change.
    pub fn read_replays(&self) {
        let cfg = self.config();
        if !cfg.replay_results {
            return;
        }
        let rec = || self.recorder.lock().unwrap_or_else(PoisonError::into_inner);
        let battles = match rec().unread() {
            Ok(b) => b,
            Err(e) => return tracing::warn!("battles without a replay: {e:#}"),
        };
        let Some(first) = battles.iter().map(|b| b.1).min() else { return };
        let folders = crate::replays::folders(&cfg.replay_dir);
        // Not while holding the recorder: these are files on a disk.
        let replays = crate::replays::saved_since(&folders, first);
        let (mut marked, mut lineups) = (0, 0);
        for (id, r) in crate::replays::matched(&battles, &replays) {
            let rec = rec();
            let won = r.won.map_or(Ok(false), |won| rec.set_replay_result(id, won));
            let lineup = r.lineup.as_ref().map_or(Ok(false), |l| rec.set_replay_lineup(id, l));
            // Left before the end: the game's server knows.
            if let (None, Some(team), 1..) = (r.won, r.team, r.session) {
                if let Err(e) = rec.set_session(id, r.session, team) {
                    tracing::warn!("replay of battle {id}: {e:#}");
                }
            }
            for e in [&won, &lineup].into_iter().filter_map(|r| r.as_ref().err()) {
                tracing::warn!("replay of battle {id}: {e:#}");
            }
            marked += u32::from(won.unwrap_or(false));
            lineups += u32::from(lineup.unwrap_or(false));
        }
        if marked + lineups > 0 {
            self.replay_results.fetch_add(marked + lineups, Ordering::Relaxed);
            tracing::info!("from the game's replays: {marked} battles marked won or lost, {lineups} lineups");
        }
    }

    /// A vehicle is in your lineup of this battle, or isn't. Forgotten when the next one
    /// starts: by then the replay has told.
    pub fn say_lineup(&self, key: &str, counts: bool) {
        self.lineup_said.lock().unwrap_or_else(PoisonError::into_inner).insert(key.to_string(), counts);
    }

    /// Show the way to a place on map `id`, or stop showing one. False when the game
    /// shows another map by now.
    pub fn set_route(&self, to: Option<(i64, [f64; 2])>) -> bool {
        let place = match to {
            None => None,
            Some((id, at)) => match self.screen.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                Some((now, frame)) if *now == id => Some((frame.clone(), at)),
                _ => return false,
            },
        };
        *self.route_to.lock().unwrap_or_else(PoisonError::into_inner) = place;
        true
    }

    pub fn snapshot_json(&self) -> Arc<String> {
        self.snapshot.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<String>> {
        self.tx.subscribe()
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_config(&self, c: Config) -> Result<()> {
        c.save()?;
        *self.client.write().unwrap_or_else(PoisonError::into_inner) = make_client(&c.game_url, &self.capture);
        *self.config.write().unwrap_or_else(PoisonError::into_inner) = c;
        *self.chat_note.lock().unwrap_or_else(PoisonError::into_inner) = None;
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

    pub fn update(&self) -> UpdateInfo {
        self.update.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_update(&self, u: UpdateInfo) {
        *self.update.write().unwrap_or_else(PoisonError::into_inner) = u;
    }

    pub fn overlay_edit(&self) -> bool {
        self.overlay_edit.load(Ordering::Relaxed)
    }

    /// Folder of the raw capture being written, if any.
    pub fn capture_dir(&self) -> Option<std::path::PathBuf> {
        self.capture.active_dir()
    }

    fn client(&self) -> Client {
        self.client.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Download fresh BR data from the datamine and persist it.
    pub async fn refresh_brdb(&self) -> Result<usize> {
        let file = BrDb::download().await?;
        let n = file.vehicles.len();
        let p = crate::config::app_dir().join("vehicles.json");
        std::fs::create_dir_all(crate::config::app_dir())?;
        std::fs::write(p, serde_json::to_string(&file)?)?;
        *self.brdb.write().unwrap_or_else(PoisonError::into_inner) = BrDb::from_file(file);
        Ok(n)
    }

    /// The current battle's map image, cached per map (`id`: [`crate::maps::screen_id`]).
    pub async fn map_image(&self, id: Option<i64>) -> Result<Arc<Vec<u8>>> {
        let mut g = self.map_image.lock().await;
        let since = g.as_ref().filter(|c| Some(c.id) == id).map(|c| c.since);
        if let (Some(c), Some(_)) = (g.as_ref(), since) {
            if c.settled {
                return Ok(c.bytes.clone());
            }
        }
        let since = since.unwrap_or_else(Instant::now);
        let settled = since.elapsed() >= PICTURE_AFTER;
        let bytes = Arc::new(self.client().map_image(id).await?);
        *g = id.map(|id| CachedImage { id, since, settled, bytes: bytes.clone() });
        Ok(bytes)
    }
}

/// The game's picture of map `id`, straight from it: the copy kept for the live map may
/// be too early. `None` when the game shows another map, before or after: you may be
/// changing to a plane right now, and then the picture is that map's.
async fn picture_of(client: &Client, id: i64) -> Result<Option<Vec<u8>>> {
    let still_here = async || client.map_info().await.is_ok_and(|i| i.valid && crate::maps::screen_id(&i) == id);
    if !still_here().await {
        return Ok(None);
    }
    let bytes = client.map_image(Some(id)).await?;
    Ok(still_here().await.then_some(bytes))
}

/// Read the ground of the map on screen (`id`), unless it is the one in `ground`, and find the ways to
/// `to`. Half a second of one core, away from the loop that reads the game.
fn find_way(e: Engine, id: i64, to: [f64; 2], frame: MapFrame, ground: Ground, found: Arc<Mutex<Found>>) {
    tokio::spawn(async move {
        let work = async {
            let mut known = ground.lock().await;
            let terrain = match known.as_ref().filter(|(of, _)| *of == frame) {
                Some((_, t)) => t.clone(),
                None => {
                    let picture = picture_of(&e.client(), id).await?.context("the map changed")?;
                    let f = frame.clone();
                    let t = Arc::new(tokio::task::spawn_blocking(move || Terrain::read(&picture, &f)).await??);
                    *known = Some((frame, t.clone()));
                    t
                }
            };
            drop(known);
            let t = terrain.clone();
            let field = tokio::task::spawn_blocking(move || t.field(to)).await?;
            anyhow::Ok((terrain, field))
        };
        let r = match work.await {
            Ok((terrain, Some(field))) => Found::Way(terrain, field),
            Ok((_, None)) => Found::None("That place is outside the battle area."),
            Err(err) => {
                tracing::warn!("route: {err:#}");
                Found::None("This map's picture could not be read.")
            }
        };
        *found.lock().unwrap_or_else(PoisonError::into_inner) = r;
    });
}

fn load_brdb_override() -> Option<BrDb> {
    let p = crate::config::app_dir().join("vehicles.json");
    let s = std::fs::read_to_string(p).ok()?;
    let f: crate::brdb::BrDbFile = serde_json::from_str(&s).ok()?;
    // Downloaded before 0.3.5: without the aircraft's BRs in ground battles.
    f.vehicles.iter().any(|v| v.tank_br.is_some()).then(|| BrDb::from_file(f))
}

/// Run forever.
pub async fn run(engine: Engine) {
    read_replays_after(&engine, &[0]);
    tokio::spawn(ask_server(engine.clone()));
    let mut runner = Runner::new(engine);
    let mut interval = tokio::time::interval(TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        runner.tick().await;
    }
}

/// Read the replays after so many seconds, out of the way of the engine loop.
fn read_replays_after(e: &Engine, seconds: &'static [u64]) {
    let e = e.clone();
    tokio::spawn(async move {
        for s in seconds {
            tokio::time::sleep(Duration::from_secs(*s)).await;
            let e = e.clone();
            let _ = tokio::task::spawn_blocking(move || e.read_replays()).await;
        }
    });
}

/// The server publishes a battle ten minutes after it began, or as it ends.
const PUBLISHED_AFTER_S: i64 = 600;
/// A battle the server doesn't have by now, it won't have.
const NEVER_AFTER_S: i64 = 3 * 86_400;

/// Now and then, ask the game's server who won the battles you left.
async fn ask_server(e: Engine) {
    let server = ServerReplays::default();
    let mut asked = HashMap::new();
    // Your replays are read first.
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        let pause = match ask_server_once(&e, &server, &mut asked).await {
            Ok(()) => 30,
            // Offline, or it had enough of us.
            Err(err) => {
                tracing::info!("the game's replay server can't be asked now: {err:#}");
                600
            }
        };
        tokio::time::sleep(Duration::from_secs(pause)).await;
    }
}

/// Go through the battles without a result, but not while one is on. `asked`: when each
/// was last asked about.
async fn ask_server_once(e: &Engine, server: &ServerReplays, asked: &mut HashMap<u64, Instant>) -> anyhow::Result<()> {
    let open = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).open_sessions()?;
    for s in open {
        let cfg = e.config();
        if !(cfg.replay_results && cfg.server_results) || e.in_battle.load(Ordering::Relaxed) {
            break;
        }
        let age = chrono::Utc::now().timestamp() - s.started;
        // The longer it has been, the less often.
        let wait = Duration::from_secs((age / 4).max(120) as u64);
        if age < PUBLISHED_AFTER_S || asked.get(&s.number).is_some_and(|t| t.elapsed() < wait) {
            continue;
        }
        asked.insert(s.number, Instant::now());
        let won = match server.winner(s.number, s.played_s).await? {
            Told::Winner(team) => Some(team == s.team),
            Told::NotYet if age < NEVER_AFTER_S => continue,
            Told::NotYet | Told::Nothing => None,
        };
        let n = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).set_server_result(s.number, won)?;
        e.replay_results.fetch_add(n as u32, Ordering::Relaxed);
        let said = won.map_or("nothing", |w| if w { "won" } else { "lost" });
        tracing::info!("the game's server on a battle you left: {said}");
    }
    Ok(())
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
    /// We have seen the game outside a battle (hangar or loading) this session.
    seen_hangar: bool,
    last: Option<LastBattle>,
    totals: SessionTotals,
    /// The open raw capture already asked the game for its map image.
    map_image_asked: bool,
    /// The map on screen (see [`crate::maps::screen_id`]), since which tick and when.
    map_id: Option<i64>,
    map_tick: u64,
    map_since: Instant,
    /// Its key, once worked out.
    map_key: Option<String>,
    /// The keys of this battle's maps, so going back to one finds the same key even
    /// when a zone is gone by then.
    map_keys: HashMap<i64, String>,
    /// Its picture is kept, or was already.
    map_pictured: bool,
    /// The current key is saved to the recorder (and named, when ThunderSpots
    /// knew the map).
    map_saved: bool,
    map_named: bool,
    /// Climbs learned in the aircraft flown now; outlives battles, saved into
    /// the aircraft's perf every few seconds when it finds something.
    climb: Option<ClimbRun>,
    /// [`Snapshot::replay_results`] when it was last looked at.
    replays_seen: u32,
    guide: Guide,
}

/// The last map whose ground was read, for the next place on it.
type Ground = Arc<tokio::sync::Mutex<Option<(MapFrame, Arc<Terrain>)>>>;

/// The way to the place you picked, as it is worked out and followed.
#[derive(Default)]
struct Guide {
    asked: Option<Place>,
    started: bool,
    found: Arc<Mutex<Found>>,
    ground: Ground,
    view: Option<RouteView>,
    /// How fast you go in the tank you are in, and when that was last looked at.
    pace: Pace,
    vehicle: Option<String>,
    paced_at: f64,
}

#[derive(Default)]
enum Found {
    #[default]
    Working,
    Way(Arc<Terrain>, Field),
    None(&'static str),
}

struct ClimbRun {
    vid: String,
    learner: ClimbLearner,
    unsaved: bool,
    saved_at: f64,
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
            seen_hangar: false,
            last: None,
            totals: SessionTotals::default(),
            map_image_asked: false,
            map_id: None,
            map_tick: 0,
            map_since: Instant::now(),
            map_key: None,
            map_keys: HashMap::new(),
            map_pictured: false,
            map_saved: false,
            map_named: false,
            climb: None,
            replays_seen: 0,
            guide: Guide::default(),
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
        // Note: the message cursor survives the game not answering (loading screens
        // stall the API); a restarted game is detected in `read_damage` instead.
        self.connected = st.is_ok() || ind.is_ok();
        self.state = st.unwrap_or_default();
        self.ind = ind.unwrap_or_default();
        // While choosing a spawn the game reports a placeholder aircraft
        // ("dummy_plane"). It is not your vehicle: treat it as no vehicle.
        if self.ind.vehicle_type().is_some_and(is_placeholder_vehicle) {
            self.ind = Indicators::default();
        }

        // The frame and what is on it are read together: the game changes both at once.
        let read_map = self.tick_n.is_multiple_of(2);
        if read_map || !self.in_battle {
            if let Ok(mi) = client.map_info().await {
                self.map_info = mi;
            } else {
                self.map_info.valid = false;
            }
        }
        if self.map_info.valid && read_map {
            if let Ok(objs) = client.map_objects().await {
                self.map_objs = objs;
            }
        }

        // Battle lifecycle with a short grace period (loading screens, respawn).
        // Only the map means "in battle": in the hangar /indicators is valid too
        // (it describes the selected vehicle), while /map_info.json is not.
        let valid = self.connected && self.map_info.valid;
        if !valid {
            self.seen_hangar = true;
            // Markers belong to one map: never let a new map see the last one's
            // spawn points (that would make a test drive look like a battle).
            self.map_objs.clear();
        }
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
        self.take_in_replays();

        if self.in_battle {
            self.classify_session();
            self.track_map();
            self.track_vehicle(&cfg);
            self.ask_thunderspots(&cfg);
            if self.tick_n.is_multiple_of(5) {
                self.poll_hud(&client, &cfg).await;
                self.poll_chat(&client, &cfg).await;
            }
            if self.tick_n.is_multiple_of(25) {
                self.poll_mission(&client).await;
            }
            self.update_flight(&cfg);
            self.record_sample();
            self.update_test_flight();
            self.update_tier(&cfg);
            self.follow_route(read_map);
        } else {
            if self.connected && self.tick_n.is_multiple_of(5) {
                self.drain_feeds(&client).await;
            }
            if self.test.is_some() {
                self.save_test_flight();
            }
        }

        if self.in_battle && self.connected && !self.in_tank() {
            let t = self.battle_s();
            self.battle.tank.away(t);
        }
        let threats = self.threats(&cfg);
        let alerts = if self.is_air() && self.state.valid() {
            let mut out = self.battle.flight.alerts(&cfg.alerts);
            if cfg.alerts.enemy_air {
                out.extend(self.battle.sightings.alerts(self.battle_s(), &threats, self.battle.airborne));
                out.sort_by_key(|a| std::cmp::Reverse(a.level));
            }
            out
        } else {
            self.tank_alerts(&cfg, &threats)
        };
        self.update_lights(&cfg, &alerts).await;
        self.publish(&cfg, alerts, threats);
    }

    /// Seconds into this battle.
    fn battle_s(&self) -> f64 {
        self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0)
    }

    fn in_tank(&self) -> bool {
        self.ind.valid() && self.ind.army() == Some("tank")
    }

    /// The enemy's aircraft and anti-air, in a ground battle.
    fn threats(&mut self, cfg: &Config) -> Vec<Threat> {
        if !self.in_battle || self.battle.kind == SessionKind::TestDrive || self.domain() != Some(Domain::Ground) {
            return vec![];
        }
        let now = self.battle_s();
        let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
        let Battle { sightings, teams, .. } = &mut self.battle;
        sightings.threats(now, &db, cfg.mode, |p| teams.team_of(p) == Team::Enemy)
    }

    fn tank_alerts(&mut self, cfg: &Config, threats: &[Threat]) -> Vec<Alert> {
        if !self.in_battle || !self.in_tank() {
            return vec![];
        }
        let now = self.battle_s();
        self.battle.tank.update(now, &self.ind);
        let mut out = if cfg.alerts.tank { self.battle.tank.alerts(now) } else { vec![] };
        if cfg.alerts.enemy_air && !self.battle.tank.info.out {
            out.extend(self.battle.sightings.alerts(now, threats, None));
        }
        out
    }

    /// Keep what the game says about the mission. Nobody documents the words for a
    /// win and a loss, and in the hangar it says "fail" too, so it is only stored.
    async fn poll_mission(&mut self, client: &Client) {
        if self.battle.kind != SessionKind::Battle || !self.map_info.valid {
            return;
        }
        let Ok(m) = client.mission().await else { return };
        let status = m.get("status").and_then(|s| s.as_str()).unwrap_or_default();
        if status.is_empty() || status == self.battle.game_status {
            return;
        }
        self.battle.game_status = status.to_string();
        tracing::info!("mission status: {status}");
        if let Some(id) = self.battle.match_id {
            let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).set_game_status(id, status);
        }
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
        if want && self.map_info.valid && self.e.capture.wants_map_image() && !self.map_image_asked {
            self.map_image_asked = true;
            let (e, id) = (self.e.clone(), crate::maps::screen_id(&self.map_info));
            tokio::spawn(async move {
                if let Err(err) = e.map_image(Some(id)).await {
                    tracing::warn!("raw capture: map image: {err}");
                }
            });
        }
        if !want {
            self.map_image_asked = false;
        }
    }

    fn start_battle(&mut self, cfg: &Config) {
        self.in_battle = true;
        self.e.in_battle.store(true, Ordering::Relaxed);
        (self.map_id, self.map_key) = (None, None);
        self.map_keys.clear();
        self.battle = Battle {
            started: Some(Instant::now()),
            began: chrono::Utc::now().timestamp(),
            from_hangar: self.seen_hangar,
            ..Default::default()
        };
        self.e.lineup_said.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.e.set_route(None);
        self.guide = Guide::default();
        self.sync_anchors(cfg);
        let army = self.ind.army().map(str::to_string);
        self.battle.army = army.clone();
        {
            let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            match rec.start_match(army.as_deref(), &cfg.player_name) {
                Ok(id) => self.battle.match_id = Some(id),
                Err(e) => tracing::warn!("recorder: {e}"),
            }
            match rec.regulars(self.battle.match_id) {
                Ok(r) => self.battle.regulars = r,
                Err(e) => tracing::warn!("reading earlier battles: {e}"),
            }
        }
        self.e.chat_translations.lock().unwrap_or_else(PoisonError::into_inner).clear();
        tracing::info!("battle started");
    }

    async fn end_battle(&mut self, cfg: &Config) {
        let lineup = self.lineup(cfg);
        self.in_battle = false;
        self.e.in_battle.store(false, Ordering::Relaxed);
        let b = std::mem::take(&mut self.battle);
        let dur = b.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0) - END_GRACE.as_secs_f64();
        let dur = dur.max(0.0);
        let test_drive = b.kind == SessionKind::TestDrive;
        // Nothing happened (e.g. a menu blip): don't keep an empty match. Lines in its
        // feed were the battle before's.
        let empty = b.my_vehicles.is_empty() && dur < 20.0;
        if let Some(id) = b.match_id {
            let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            if test_drive || empty {
                let _ = rec.delete_match(id);
            } else {
                let _ = rec.end_match(id, dur, Some(&b.tier.label));
                let called = !matches!(b.tier.status, TierStatus::Unknown | TierStatus::TooEarly);
                let top = b.tier.highest_seen.as_ref().filter(|_| called).map(|v| v.br);
                let _ = rec.save_brs(id, top, cfg.lineup_br_override);
            }
        }
        self.save_test_flight();
        if test_drive {
            tracing::info!("test drive ended (not recorded)");
            return;
        }
        let spots = b.spots.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if !empty {
            let t = &mut self.totals;
            t.battles += 1;
            t.kills += b.my_kills;
            t.deaths += b.my_deaths;
            t.count(b.tier.status, 1);
            t.since.get_or_insert(chrono::Utc::now().timestamp());
            // Usually saved by now. Once more for a slow disk.
            read_replays_after(&self.e, &[1, 30]);
            self.last = Some(LastBattle {
                match_id: b.match_id,
                army: b.army.clone(),
                vehicles: b
                    .my_vehicles
                    .iter()
                    .map(|(id, name, br)| VehicleView { id: id.clone(), name: name.clone(), br: *br })
                    .collect(),
                duration_s: dur,
                ended_at: chrono::Utc::now().timestamp(),
                tier: b.tier.clone(),
                lineup,
                killfeed: b.feed.iter().rev().take(15).cloned().collect(),
                my_kills: b.my_kills,
                my_deaths: b.my_deaths,
                killed_by: b.killed_by.clone(),
                spots,
                medals: b.medals.clone(),
            });
        }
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
        // Between lives the game reports no army: keep the last one.
        if let Some(a) = self.ind.army() {
            self.battle.flying = a == "air";
            self.battle.airborne = (a == "air").then(|| self.battle.airborne.unwrap_or_else(|| self.battle_s()));
        }
        if self.battle.army.is_none() {
            if let Some(a) = self.ind.army() {
                self.battle.army = Some(a.to_string());
                if let Some(id) = self.battle.match_id {
                    let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).set_army(id, a);
                }
            }
        }
        let Some(raw) = self.ind.vehicle_type().map(str::to_string) else { return };
        // Looking through your drone: you are still in your tank, and in its lineup.
        if killfeed::is_drone_id(&raw) {
            return;
        }
        if self.battle.my_vehicles.iter().any(|(id, _, _)| *id == raw) {
            return;
        }
        let (name, br) = {
            let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
            match db.by_id(&raw) {
                Some(v) => (v.display_name(), Some(v.br_in(cfg.mode, self.domain()))),
                None => (raw.rsplit('/').next().unwrap_or(&raw).to_string(), None),
            }
        };
        if let Some(id) = self.battle.match_id {
            let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).add_vehicle(id, &raw, &name, br);
        }
        self.battle.my_vehicles.push((raw, name, br));
        self.find_past_lineup();
        self.battle.flight.reset();
    }

    /// Once a ground battle shows its capture zones, look the map up on
    /// ThunderSpots in the background (at most once per battle).
    fn ask_thunderspots(&mut self, cfg: &Config) {
        if !cfg.thunderspots || self.battle.kind != SessionKind::Battle {
            return;
        }
        let secs = self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0);
        if self.battle.spots_asked {
            // Recognised but your side wasn't: try again every 10 s for the first
            // two minutes (the site data is cached, so it costs nothing).
            let sideless = self.battle.spots.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|v| v.side.is_none());
            if !(sideless && secs < 120.0 && secs - self.battle.spots_asked_at >= 10.0) {
                return;
            }
        }
        let ground = self.domain().or_else(|| self.ind.army().and_then(Domain::from_army)) == Some(Domain::Ground);
        if !ground || !self.map_info.valid {
            return;
        }
        let Some(facts) = MapFacts::read(&self.map_info, &self.map_objs) else { return };
        // One zone this early may be a map still filling in; Conquest shows its
        // single zone the whole battle, so judge it after the first 20 s.
        if facts.zones.len() < 2 && secs < 20.0 {
            return;
        }
        // Your side comes from your spawn points (or your tank). They blink out
        // for a moment when the real map loads, 6–8 s in: wait for them, up to 30 s.
        if facts.friendly_spawns.is_empty() && facts.me.is_none() && secs < 30.0 {
            return;
        }
        self.battle.spots_asked = true;
        self.battle.spots_asked_at = secs;
        let (e, slot, note) = (self.e.clone(), self.battle.spots.clone(), self.battle.spots_note.clone());
        tokio::spawn(async move {
            match e.thunderspots.lookup(&facts).await {
                Ok(v) => *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(v),
                Err(m) => {
                    tracing::info!("thunderspots: no view ({m:?})");
                    *note.lock().unwrap_or_else(PoisonError::into_inner) = Some(m.note());
                }
            }
        });
    }

    fn find_past_lineup(&mut self) {
        let Some(army) = self.battle.army.as_deref() else { return };
        let mine: Vec<&str> = self.battle.my_vehicles.iter().map(|(id, _, _)| id.as_str()).collect();
        let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
        self.battle.past = rec.past_lineup(army, &mine).unwrap_or_else(|e| {
            tracing::warn!("your last lineup: {e:#}");
            None
        });
    }

    /// The replays told something new: the last battle's verdict is a fact now, and the
    /// lineup of the one that is running may be known better.
    fn take_in_replays(&mut self) {
        let n = self.e.replay_results.load(Ordering::Relaxed);
        if n == self.replays_seen {
            return;
        }
        self.replays_seen = n;
        if let Some(last) = &mut self.last {
            let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((br, top)) = last.match_id.and_then(|id| rec.real_brs(id).ok().flatten()) {
                let known = tier::known(br, top);
                self.totals.count(last.tier.status, -1);
                self.totals.count(known.status, 1);
                last.tier = known;
            }
        }
        if self.in_battle {
            self.find_past_lineup();
        }
    }

    fn current_vehicle(&self, cfg: &Config) -> Option<VehicleView> {
        let raw = self.ind.vehicle_type()?;
        let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
        Some(match db.by_id(raw) {
            Some(v) => VehicleView { id: v.id.clone(), name: v.display_name(), br: Some(v.br_in(cfg.mode, self.domain())) },
            None => VehicleView { id: raw.into(), name: raw.rsplit('/').next().unwrap_or(raw).into(), br: None },
        })
    }

    fn in_anti_air(&self) -> bool {
        let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
        self.ind.vehicle_type().and_then(|raw| db.by_id(raw)).is_some_and(|v| v.class == "exp_SPAA")
    }

    /// Outside battles, read and discard the kill feed and chat so the next
    /// battle starts after the last message of this one (the game keeps old
    /// messages in its buffer, and ids keep counting across battles).
    async fn drain_feeds(&mut self, client: &Client) {
        let _ = self.read_damage(client).await;
        if let Ok(c) = client.gamechat(self.cursor.chat).await {
            self.cursor.chat = c.iter().map(|m| m.id).fold(self.cursor.chat, i64::max);
        }
    }

    /// New kill-feed lines since the last read. Each read also asks for the last
    /// line we already have: if the game no longer has it, the game restarted
    /// (ids start over), so the whole buffer is new to us and `fresh` is true.
    /// A fresh buffer can still hold earlier battles; callers filter it.
    async fn read_damage(&mut self, client: &Client) -> Option<(Vec<wt_api::HudMsg>, bool)> {
        let c = self.cursor.clone();
        let h = client.hudmsg(c.evt, (c.dmg - 1).max(0)).await.ok()?;
        if let Some(m) = h.events.iter().map(|e| e.id).max() {
            self.cursor.evt = self.cursor.evt.max(m);
        }
        let mut dmg = h.damage;
        let mut fresh = c.dmg == 0;
        if c.dmg > 0 {
            match dmg.iter().position(|d| d.id == c.dmg) {
                Some(i) if dmg[i].msg == c.dmg_msg => {
                    dmg.drain(..=i);
                }
                _ => {
                    tracing::info!("kill feed numbering restarted (game restarted?); re-reading it");
                    self.cursor = MsgCursor::default();
                    fresh = true;
                    dmg = client.hudmsg(0, 0).await.ok()?.damage;
                }
            }
        }
        if let Some(last) = dmg.iter().max_by_key(|d| d.id) {
            self.cursor.dmg = last.id;
            self.cursor.dmg_msg = last.msg.clone();
        }
        Some((dmg, fresh))
    }

    async fn poll_hud(&mut self, client: &Client, cfg: &Config) {
        let Some((dmg, fresh)) = self.read_damage(client).await else { return };
        // Battle-relative time so events line up with recorded samples.
        let now = self.battle.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0);
        // A fresh buffer (first read since the app or game started) can still hold
        // earlier battles and test drives.
        let damage = if self.battle.from_hangar && now < STALE_WINDOW_S {
            // We saw this battle begin, so a line stamped well after our start is
            // old. Leftovers only ever come in the first reads, so this check stops
            // after a minute: a battle whose clock runs far ahead of ours (a custom
            // battle joined in progress) then still gets its kill feed.
            let dmg = if fresh { current_battle_tail(dmg, |d| d.time) } else { dmg };
            dmg.into_iter().filter(|d| !is_stale(d.time, now)).collect()
        } else if !fresh {
            dmg
        } else {
            // Joined mid-battle (app started in battle): keep only the part after
            // `time` last went backwards.
            current_battle_tail(dmg, |d| d.time)
        };
        // The app came in while the battle was on, and now the feed's clock starts
        // over: what we took for this battle's first lines was the one before.
        if let (false, false, Some(d)) = (fresh, self.battle.from_hangar, damage.first()) {
            if clock_went_back(self.battle.last_line, d.time) {
                self.forget_feed(cfg);
            }
        }
        self.battle.last_line = damage.last().map(|d| d.time).or(self.battle.last_line);
        let me = me_key(cfg);
        for d in damage {
            if !self.battle.seen_msgs.insert(d.id) || killfeed::is_untranslated(&d.msg) {
                continue;
            }
            if let Some(who) = killfeed::disconnected(&d.msg) {
                self.battle.sightings.gone(strip_tag(who));
            }
            if let Some(o) = killfeed::overheat(&d.msg) {
                // Not a kill: it becomes the engine alert's limit instead.
                self.learn_overheat(o);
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
                // Another human in the feed: this is a real battle, not a test drive.
                if !by_me && !ev.actor.player.starts_with("[ai]") {
                    self.battle.kind = SessionKind::Battle;
                }
                self.apply_event(now, ev, by_me, on_me, &me);
                if by_me && ev.action == killfeed::Action::Achievement {
                    self.battle.medals.extend(killfeed::medal(&d.msg));
                }
                if let Some(id) = self.battle.match_id {
                    let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).add_event(id, now, ev, &d.msg, by_me, on_me);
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

    /// Drop everything the kill feed said so far in this battle.
    fn forget_feed(&mut self, cfg: &Config) {
        tracing::info!("the kill feed so far was from the battle before; starting over");
        let b = &mut self.battle;
        b.feed.clear();
        b.teams = TeamGraph::default();
        b.players.clear();
        (b.my_kills, b.my_deaths) = (0, 0);
        b.killed_by.clear();
        b.victims.clear();
        b.medals.clear();
        b.last_hit = None;
        b.last_death = None;
        b.sightings = Sightings::default();
        b.tier = TierEstimate::default();
        if let Some(id) = b.match_id {
            let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).clear_events(id);
        }
        self.sync_anchors(cfg);
    }

    fn apply_event(&mut self, t: f64, ev: &FeedEvent, by_me: bool, on_me: bool, me: &str) {
        let key = |p: &str, is_me: bool| if is_me { me.to_string() } else { strip_tag(p).to_string() };
        let a = key(&ev.actor.player, by_me);
        self.battle.sightings.add(t, ev, &a, ev.target.as_ref().map(|x| key(&x.player, on_me)).as_deref());
        let pa = self.battle.players.entry(a.clone()).or_default();
        if pa.vehicles.last() != Some(&ev.actor.vehicle) {
            pa.vehicles.retain(|v| v != &ev.actor.vehicle);
            pa.vehicles.push(ev.actor.vehicle.clone());
        }
        // Shooting down a drone is no kill, and losing one no death.
        let is_kill = ev.action.is_kill() && ev.target.as_ref().is_some_and(|x| !killfeed::is_drone(&x.vehicle));
        let is_end = matches!(ev.action, killfeed::Action::Crashed | killfeed::Action::Wrecked) && !killfeed::is_drone(&ev.actor.vehicle);
        if is_kill {
            pa.kills += 1;
        }
        if is_end {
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
            if is_kill {
                pb.deaths += 1;
            }
            self.battle.teams.opposed(&a, &b);
        }

        if by_me && !on_me && is_kill {
            if let Some(t) = &ev.target {
                self.battle.my_kills += 1;
                self.battle.victims.push(format!("{} ({})", strip_tag(&t.player), t.vehicle));
            }
        }
        if on_me {
            if is_kill {
                self.battle.my_deaths += 1;
                if !by_me {
                    let vehicle = ev.actor.vehicle.clone();
                    let before = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).deaths_to(&vehicle).unwrap_or(0);
                    self.battle.last_death = Some(LastDeath { t, player: strip_tag(&ev.actor.player).to_string(), vehicle, before });
                }
                self.battle.killed_by.push(format!("{} ({})", strip_tag(&ev.actor.player), ev.actor.vehicle));
            }
            self.battle.last_hit = Some(Instant::now());
        }
        if by_me && is_end {
            self.battle.my_deaths += 1;
            self.battle.last_death = None;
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
            if cfg.translator.problem().is_none() && looks_foreign(&m.msg, &cfg.translator.target) {
                let tr = self.translator.clone();
                let tcfg = cfg.translator.clone();
                let e = self.e.clone();
                let (id, text) = (m.id, m.msg.clone());
                tokio::spawn(async move {
                    let done = tr.lock().await.translate(&tcfg, &text).await;
                    *e.chat_note.lock().unwrap_or_else(PoisonError::into_inner) = done.as_ref().err().cloned();
                    if let Ok(Some(t)) = done {
                        e.chat_translations.lock().unwrap_or_else(PoisonError::into_inner).insert(id, t);
                    }
                });
            }
            self.battle.chat.push_back(line);
            while self.battle.chat.len() > 40 {
                self.battle.chat.pop_front();
            }
        }
    }

    fn vehicle_id(&self) -> Option<String> {
        self.ind.vehicle_type().map(|v| v.rsplit('/').next().unwrap_or(v).to_lowercase())
    }

    fn load_perf(&self, vid: &str) -> Perf {
        self.e
            .recorder
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .load_perf(vid)
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// `perf` is this aircraft's: the longest WEP from test flights and the
    /// temperatures at which the game said it overheated.
    fn limits(&self, cfg: &Config, perf: &Perf) -> VehicleLimits {
        limits_of(&cfg.alerts, self.vehicle_id().as_deref(), self.state.piston(), perf)
    }

    /// The game said this engine overheated: remember the temperature as this
    /// aircraft's limit (lowest seen), so the alert fires there from now on.
    fn learn_overheat(&mut self, o: killfeed::Overheat) {
        // In a jet or helicopter the game only says it when the engine is hit.
        if !(self.is_air() && self.state.piston()) {
            return;
        }
        let temp = match o {
            killfeed::Overheat::Water => self.state.water_temp_c(),
            killfeed::Overheat::Oil => self.state.oil_temp_c(),
        };
        let (Some(vid), Some(temp)) = (self.vehicle_id(), temp) else { return };
        // Far below the usual limit it was a hit or a stale line, not the heat.
        let alerts = self.e.config().alerts;
        let usual = match o {
            killfeed::Overheat::Water => alerts.water_temp_warn_c,
            killfeed::Overheat::Oil => alerts.oil_temp_warn_c,
        };
        if temp < usual - LEARNED_BELOW_C {
            return;
        }
        let mut perf = self.load_perf(&vid);
        let slot = match o {
            killfeed::Overheat::Water => &mut perf.water_overheat_c,
            killfeed::Overheat::Oil => &mut perf.oil_overheat_c,
        };
        if slot.is_some_and(|s| s <= temp) {
            return;
        }
        *slot = Some(temp.round());
        let name = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner).by_id(&vid).map(|v| v.display_name());
        if let Ok(v) = serde_json::to_value(&perf) {
            let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = rec.save_perf(&vid, name.as_deref().unwrap_or(&vid), &v);
        }
    }

    fn update_flight(&mut self, cfg: &Config) {
        if !(self.is_air() && self.state.valid()) {
            return;
        }
        // load_perf is a tiny indexed query, cheap enough every tick.
        let vid = self.vehicle_id();
        let perf = vid.as_deref().map(|i| self.load_perf(i)).unwrap_or_default();
        let limits = self.limits(cfg, &perf);
        let t = self.now_s();
        let map = if self.map_info.valid { Some((&self.map_info, self.map_objs.as_slice())) } else { None };
        self.battle.flight.update(t, &self.state, &self.ind, map, &limits);

        // Best climb speed: learn from this flight, advise from all of them.
        let Some(vid) = vid else { return };
        let heli = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner).by_id(&vid).and_then(|v| Domain::from_class(&v.class)) == Some(Domain::Heli);
        self.battle.flight.info.heli = heli;
        if heli {
            return;
        }
        if self.climb.as_ref().is_some_and(|c| c.vid != vid) {
            self.save_climb();
            self.climb = None;
        }
        let run = self.climb.get_or_insert_with(|| ClimbRun { vid, learner: ClimbLearner::default(), unsaved: false, saved_at: t });
        run.unsaved |= run.learner.update(t, &self.battle.flight.info);
        let mut map = perf.climb;
        crate::climb::merge(&mut map, &run.learner.found);
        self.battle.flight.info.climb = crate::climb::advice(&map, &self.battle.flight.info);
        if run.unsaved && t - run.saved_at >= 5.0 {
            self.save_climb();
        }
    }

    /// Merge what this flight learned about climbing into the aircraft's perf.
    fn save_climb(&mut self) {
        let t = self.now_s();
        let Some(run) = self.climb.as_ref().filter(|c| c.unsaved) else { return };
        let vid = run.vid.clone();
        let found = run.learner.found.clone();
        let mut perf = self.load_perf(&vid);
        crate::climb::merge(&mut perf.climb, &found);
        let name = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner).by_id(&vid).map(|v| v.display_name());
        if let Ok(v) = serde_json::to_value(&perf) {
            let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = rec.save_perf(&vid, name.as_deref().unwrap_or(&vid), &v);
        }
        if let Some(run) = self.climb.as_mut() {
            run.unsaved = false;
            run.saved_at = t;
        }
    }

    /// Work out which map is on screen (see [`crate::maps`]) and, in a real
    /// battle, remember it with its picture for the heatmap.
    fn track_map(&mut self) {
        if !self.map_info.valid {
            return;
        }
        let id = crate::maps::screen_id(&self.map_info);
        if self.map_id != Some(id) {
            self.map_id = Some(id);
            *self.e.screen.lock().unwrap_or_else(PoisonError::into_inner) = MapFrame::from_info(&self.map_info).map(|f| (id, f));
            self.map_tick = self.tick_n;
            self.map_since = Instant::now();
            self.map_key = self.map_keys.get(&id).cloned();
            self.map_saved = false;
            self.map_named = false;
            self.map_pictured = false;
        }
        // The marks read with a new frame may still be the last map's: wait for the next.
        if self.map_key.is_none() && self.tick_n >= self.map_tick + 2 {
            if let Some(k) = crate::maps::map_key(&self.map_info, &self.map_objs) {
                self.map_keys.insert(id, k.clone());
                self.map_key = Some(k);
            }
        }
        if self.battle.kind != SessionKind::Battle {
            return;
        }
        let Some(key) = self.map_key.clone() else { return };
        self.keep_picture(&key, id);
        let Some(frame) = MapFrame::from_info(&self.map_info) else { return };
        // ThunderSpots' name, only when its squares belong to this map's grid.
        let name = self.battle.spots.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|sp| {
            let same = frame.grid_zero.is_some_and(|z| (z[0] - sp.grid_zero[0]).abs() < 1.0 && (z[1] - sp.grid_zero[1]).abs() < 1.0)
                && frame.grid_steps.is_some_and(|st| (st[0] - sp.grid_step).abs() < 0.5);
            same.then(|| sp.name.clone())
        });
        if self.map_saved && (self.map_named || name.is_none()) {
            return;
        }
        let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(e) = rec.save_map(&key, &frame, name.as_deref()) {
            tracing::warn!("saving map: {e}");
            return;
        }
        drop(rec);
        self.map_named |= name.is_some();
        self.map_saved = true;
    }

    /// Save the map's picture once, for the heatmap and the replays.
    fn keep_picture(&mut self, key: &str, id: i64) {
        if self.map_pictured || !self.map_saved || self.map_since.elapsed() < PICTURE_AFTER {
            return;
        }
        self.map_pictured = true;
        let Some(path) = crate::maps::image_path(key) else { return };
        let again = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).picture_is_doubtful(key).unwrap_or(false);
        if path.exists() && !again {
            return;
        }
        let (e, key) = (self.e.clone(), key.to_string());
        tokio::spawn(async move {
            let bytes = match picture_of(&e.client(), id).await {
                Ok(Some(b)) => b,
                Ok(None) => return,
                Err(err) => return tracing::warn!("map image: {err}"),
            };
            let _ = std::fs::create_dir_all(crate::maps::maps_dir());
            if let Err(err) = std::fs::write(&path, &bytes) {
                return tracing::warn!("saving map image: {err}");
            }
            let id = crate::maps::picture_id(&bytes);
            let _ = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).set_picture(&key, id.as_deref());
        });
    }

    /// Keep the way to the place you picked starting where you are.
    fn follow_route(&mut self, moved: bool) {
        // Your own pace, in the tank you are in.
        if self.in_tank() {
            let (now, vehicle) = (self.battle_s(), self.vehicle_id());
            let dt = now - std::mem::replace(&mut self.guide.paced_at, now);
            if self.guide.vehicle != vehicle {
                (self.guide.vehicle, self.guide.pace) = (vehicle, Pace::default());
            } else if dt < 2.0 {
                self.guide.pace.add(self.ind.speed().unwrap_or(0.0), dt);
            }
        }

        let wanted = self.e.route_to.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let here = MapFrame::from_info(&self.map_info).filter(|_| self.map_info.valid);
        let Some((frame, to)) = wanted.clone().filter(|w| here.as_ref() == Some(&w.0)) else {
            // Nothing asked, or you are in a plane, which has another map: the place
            // is kept for when you are back.
            self.guide.view = None;
            self.guide.asked = None;
            return;
        };
        let asked_now = self.guide.asked != wanted;
        if asked_now {
            self.guide.asked = wanted.clone();
            self.guide.started = false;
            self.guide.found = Arc::default();
        }
        // Until then the game may still give the last map's picture.
        if !self.guide.started && self.map_since.elapsed() >= PICTURE_AFTER {
            self.guide.started = true;
            find_way(self.e.clone(), crate::maps::screen_id(&self.map_info), to, frame.clone(), self.guide.ground.clone(), self.guide.found.clone());
        }
        if !moved && !asked_now {
            return;
        }

        let me = self.map_objs.iter().find(|o| o.icon == "Player").filter(|_| self.in_tank());
        let me = me.and_then(|o| Some([o.x?, o.y?]));
        let span = [frame.map_max[0] - frame.map_min[0], frame.map_max[1] - frame.map_min[1]];
        let straight_m = me.map(|m| ((m[0] - to[0]) * span[0]).hypot((m[1] - to[1]) * span[1]));
        if straight_m.is_some_and(|d| d < crate::route::THERE_M) {
            self.guide.view = None;
            let mut now = self.e.route_to.lock().unwrap_or_else(PoisonError::into_inner);
            if *now == wanted {
                *now = None;
            }
            return;
        }
        let mut view = RouteView { to, points: vec![], metres: None, seconds: None, straight_m, crosses: false, note: None };
        match (&*self.guide.found.lock().unwrap_or_else(PoisonError::into_inner), me) {
            (Found::None(why), _) => view.note = Some(why),
            (_, None) => view.note = Some("The line starts at your tank once you spawn."),
            (Found::Working, _) => view.note = Some("Working out the way…"),
            (Found::Way(ground, field), Some(me)) => match ground.way(field, me) {
                Some(w) => {
                    // Five decimals are 4 cm, and a third of the size.
                    view.points = w.points.iter().map(|p| p.map(|v| (v * 1e5).round() / 1e5)).collect();
                    view.metres = Some(w.metres);
                    view.seconds = Some(self.guide.pace.seconds_for(w.metres));
                    view.crosses = w.crosses;
                }
                None => view.note = Some("You are outside the battle area."),
            },
        }
        self.guide.view = Some(view);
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
            map: self.map_key.clone(),
        };
        if me.is_none() && !air && s.tas.is_none() {
            return; // dead / spectating, nothing to record
        }
        let _ = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner).add_sample(id, &s);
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
                .map(|v| v.display_name())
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
        let rec = self.e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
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
        let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
        // Your lineup's BR: your setting, else the highest of what you spawned and what
        // your last lineup with these vehicles still seems to hold.
        let spawned: Vec<&str> = self.battle.my_vehicles.iter().map(|(id, _, _)| id.as_str()).collect();
        let away_s = self.battle.past.as_ref().map_or(0, |p| self.battle.began - p.ended);
        let (taken, doubt) = {
            let said = self.e.lineup_said.lock().unwrap_or_else(PoisonError::into_inner);
            my_lineup(&db, cfg.mode, domain, &spawned, self.battle.past.as_ref(), away_s, &said)
        };
        let top = taken.iter().filter(|v| v.counts).max_by(|a, b| a.br.total_cmp(&b.br).then(a.spawned.cmp(&b.spawned)));
        let (my_br, note, doubt) = match (cfg.lineup_br_override, top) {
            (Some(o), _) => (Some(o), Some("set in Settings".to_string()), None),
            (None, Some(v)) => (Some(v.br), (!v.spawned).then(|| format!("your lineup ({})", v.name)), doubt),
            (None, None) => (None, None, None),
        };
        self.battle.my_lineup = if cfg.lineup_br_override.is_some() { vec![] } else { taken };
        let mut seen: HashMap<String, f32> = HashMap::new();
        for (player, info) in &self.battle.players {
            if *player == me {
                continue;
            }
            for v in info.vehicles.iter().filter(|v| !killfeed::is_drone(v)) {
                if let Some(r) = db.resolve(v, cfg.mode, domain) {
                    // Only same-domain vehicles say anything about matchmaking.
                    if domain.map(|d| d == r.domain).unwrap_or(true) {
                        seen.insert(v.clone(), r.br);
                    }
                }
            }
        }
        let seen: Vec<(String, f32)> = seen.into_iter().collect();
        let proof = self.battle.tier.highest_seen.take();
        self.battle.tier = tier::estimate(my_br, &seen);
        // Several vehicles can share the top BR: the one shown first stays.
        if let (Some(old), Some(new)) = (proof, self.battle.tier.highest_seen.as_mut()) {
            if new.br == old.br && seen.iter().any(|(v, _)| *v == old.vehicle) {
                *new = old;
            }
        }
        if self.battle.tier.my_br == my_br {
            self.battle.tier.my_br_note = note;
            if let Some((br, vehicle)) = doubt {
                self.battle.tier.doubt(br, &vehicle);
            }
        }
        if self.battle.kind == SessionKind::TestDrive {
            self.battle.tier.label = "Test drive: not a battle, not recorded".into();
        }
    }

    /// Battle or test drive? Real battles show spawn points, capture zones or
    /// teammates on the map; a test drive shows only you and AI targets, and a test
    /// flight its airfield too.
    /// Leans to "battle": a test drive is only declared after [`TEST_DRIVE_AFTER`]
    /// of map data with none of those, and any sign of a battle overrides it.
    fn classify_session(&mut self) {
        if self.battle.kind == SessionKind::Battle {
            return;
        }
        let battle_sign = self.map_objs.iter().any(|o| {
            o.kind.starts_with("respawn_base")
                || o.kind == "capture_zone"
                || matches!(o.side(), wt_api::Side::Friendly | wt_api::Side::Squad)
        });
        if battle_sign {
            self.battle.kind = SessionKind::Battle;
            return;
        }
        if self.map_objs.is_empty() {
            return;
        }
        let since = *self.battle.map_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= TEST_DRIVE_AFTER && self.battle.kind != SessionKind::TestDrive {
            self.battle.kind = SessionKind::TestDrive;
            tracing::info!("no spawn points, zones or teammates on the map: test drive");
        }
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
        let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
        let mut out = Lineup::default();
        let names: Vec<String> = self.battle.players.keys().cloned().collect();
        let same = self.battle.regulars.same_battle(names.iter().map(String::as_str));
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
                counted: r.as_ref().is_some_and(|r| domain.is_none_or(|d| d == r.domain)),
                vehicles_used: info.vehicles.clone(),
                kills: info.kills,
                deaths: info.deaths,
                is_me: name == me,
                met: if name == me { None } else { self.battle.regulars.met(&name, same) },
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
        } else if alerts.iter().any(|a| a.code == "heat" && a.level == Level::Critical) {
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

    fn publish(&mut self, cfg: &Config, alerts: Vec<Alert>, threats: Vec<Threat>) {
        let lineup = if self.in_battle { self.lineup(cfg) } else { Lineup::default() };
        let translations = self.e.chat_translations.lock().unwrap_or_else(PoisonError::into_inner).clone();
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
            let db = self.e.brdb.read().unwrap_or_else(PoisonError::into_inner);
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
            tank: if !self.in_tank() {
                None
            } else if self.in_battle {
                Some(self.battle.tank.info.clone())
            } else {
                // In the hangar: the vehicle you picked, with nothing wrong with it.
                Some(TankInfo {
                    speed_kmh: self.ind.speed(),
                    rpm: self.ind.rpm(),
                    crew_total: self.ind.crew_total(),
                    crew_current: self.ind.crew_current(),
                    ..Default::default()
                })
            },
            alerts,
            tier: self.battle.tier.clone(),
            my_lineup: self.battle.my_lineup.clone(),
            lineup,
            threats,
            medals: self.battle.medals.clone(),
            killfeed: self.battle.feed.iter().rev().take(15).cloned().collect(),
            chat,
            my_kills: self.battle.my_kills,
            my_deaths: self.battle.my_deaths,
            match_id: self.battle.match_id,
            test_mode: self.e.test_mode(),
            test_perf: self.test.as_ref().map(|(_, _, t)| t.perf.clone()),
            overlay_edit: self.e.overlay_edit(),
            flying: self.battle.flying,
            anti_air: self.in_battle && self.in_anti_air(),
            overlay: cfg.overlay.clone(),
            voice: cfg.voice.clone(),
            map: if self.in_battle && self.map_info.valid {
                Some(MapView {
                    generation: Some(crate::maps::screen_id(&self.map_info)),
                    map_min: self.map_info.map_min,
                    map_max: self.map_info.map_max,
                    grid_steps: self.map_info.grid_steps,
                    grid_zero: self.map_info.grid_zero,
                    grid_size: self.map_info.grid_size,
                    key: self.map_key.clone(),
                    objects: self.map_objs.clone(),
                })
            } else {
                None
            },
            route: self.guide.view.clone().filter(|_| self.in_battle),
            lights: self.lights.status(),
            db_generated: generated,
            db_vehicles: count,
            capture_dir: self.e.capture.active_dir().map(|p| p.display().to_string()),
            session: self.battle.kind,
            last_death: self.battle.last_death.clone(),
            last_battle: if self.in_battle { None } else { self.last.clone() },
            spots: if self.in_battle && self.battle.kind == SessionKind::Battle {
                self.battle.spots.lock().unwrap_or_else(PoisonError::into_inner).clone()
            } else {
                None
            },
            prints: cfg.prints,
            replay_results: self.e.replay_results.load(Ordering::Relaxed),
            spots_note: if self.in_battle && self.battle.kind == SessionKind::Battle {
                self.battle.spots_note.lock().unwrap_or_else(PoisonError::into_inner).clone()
            } else {
                None
            },
            chat_note: cfg.translator.problem().map(str::to_string).or_else(|| self.e.chat_note.lock().unwrap_or_else(PoisonError::into_inner).clone()),
            session_totals: self.totals.clone(),
            update: {
                let u = self.e.update();
                UpdateInfo { by_itself: u.by_itself && cfg.auto_update, ..u }
            },
        };
        let json = Arc::new(serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into()));
        *self.e.snapshot.write().unwrap_or_else(PoisonError::into_inner) = json.clone();
        let _ = self.e.tx.send(json);
    }
}

/// 8111 client that hands every raw response to the capture (a no-op unless one is open).
fn make_client(url: &str, capture: &Arc<RawCapture>) -> Client {
    let c = capture.clone();
    Client::new(url).with_tap(Arc::new(move |path, body| c.record(path, body)))
}

#[derive(Debug, Default, Clone)]
struct MsgCursor {
    evt: i64,
    dmg: i64,
    /// Text of message `dmg`, to tell our last line from a restarted game's.
    dmg_msg: String,
    chat: i64,
}

/// Messages of the current battle out of one /hudmsg read. Ids keep counting
/// across battles but `time` (seconds into the battle) restarts, so whatever
/// comes before the last point where `time` goes backwards is an older battle.
fn current_battle_tail<T>(mut msgs: Vec<T>, time: impl Fn(&T) -> i64) -> Vec<T> {
    let cut = msgs.windows(2).rposition(|w| time(&w[1]) < time(&w[0])).map_or(0, |i| i + 1);
    msgs.split_off(cut)
}

/// A kill-feed line stamped `time` (seconds into the mission) is from an earlier
/// battle if it is well past `elapsed`, our own seconds since this battle began.
fn is_stale(time: i64, elapsed: f64) -> bool {
    time as f64 > elapsed + STALE_SLACK_S
}

/// Lines come in the order of the game's clock, so a much earlier one is a new battle.
fn clock_went_back(last: Option<i64>, time: i64) -> bool {
    last.is_some_and(|l| time + 5 < l)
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

/// Longer than this in the hangar (seconds) and the lineup may well have changed. In 61
/// battles with a replay the last lineup's BR was right 9 times in 10; most misses came
/// after a break like that.
const BREAK_S: i64 = 5 * 60;

/// The lineup you seem to have: what you spawned, what the last lineup with one of these
/// vehicles held and what you said about it. Something higher that you haven't spawned
/// only counts straight after that battle; after a break it is the doubt returned with it.
/// In a ground battle the matchmaker counts your planes and helicopters too, and their
/// guided weapons.
fn my_lineup(
    db: &BrDb,
    mode: GameMode,
    domain: Option<Domain>,
    spawned: &[&str],
    past: Option<&PastLineup>,
    away_s: i64,
    said: &HashMap<String, bool>,
) -> (Vec<Taken>, Option<(f32, String)>) {
    let ground = domain == Some(Domain::Ground);
    let fits = |d: Domain| domain.is_none_or(|mine| d == mine || ground && matches!(d, Domain::Air | Domain::Heli));
    let look = |id: &str| db.by_id(id).filter(|v| fits(v.domain) && !killfeed::is_drone_id(&v.id));
    let mine: Vec<_> = spawned.iter().filter_map(|id| look(id)).collect();
    let br = |v: &crate::brdb::Vehicle| v.br_in(mode, domain);
    let highest = |of: &[&crate::brdb::Vehicle]| of.iter().map(|v| br(v)).fold(0.0, f32::max);
    let flown = highest(&mine);
    let held: Vec<_> = past.iter().flat_map(|p| &p.vehicles).filter_map(|id| look(id)).collect();
    let maybe: Vec<_> = past.iter().flat_map(|p| &p.maybe).filter_map(|id| look(id)).collect();
    // The BR the game gave that lineup, where guided weapons made it higher than the vehicles'.
    let raised = past.and_then(|p| p.br).filter(|b| ground && *b > highest(&held) + 0.05);
    let fresh = away_s < BREAK_S;

    let mut out: Vec<Taken> = vec![];
    let mut asked: Vec<(f32, String)> = vec![];
    for (v, is_mine, was_in) in mine
        .iter()
        .map(|v| (*v, true, true))
        .chain(held.iter().map(|v| (*v, false, true)))
        .chain(maybe.iter().map(|v| (*v, false, false)))
    {
        if out.iter().any(|t| t.key == v.id) {
            continue;
        }
        let guess = is_mine || was_in && (fresh || br(v) <= flown + 0.05);
        let counts = said.get(&v.id).copied().unwrap_or(guess);
        if !counts && !said.contains_key(&v.id) {
            asked.push((br(v), v.display_name()));
        }
        out.push(Taken { key: v.id.clone(), name: v.display_name(), br: br(v), guided: false, counts, spawned: is_mine });
        if !ground || !counts {
            continue;
        }
        for g in v.guided_brs(mode) {
            let key = format!("{}@{g:.1}", v.id);
            let had = raised.is_some_and(|b| (b - g).abs() < 0.05);
            let counts = said.get(&key).copied().unwrap_or(had && fresh);
            if had && !counts && !said.contains_key(&key) {
                asked.push((g, format!("{} with guided weapons", v.display_name())));
            }
            out.push(Taken { key, name: v.display_name(), br: g, guided: true, counts, spawned: false });
        }
    }
    // Weapons that would change nothing aren't worth a word.
    let top = out.iter().filter(|t| t.counts && !t.guided).map(|t| t.br).fold(0.0, f32::max);
    out.retain(|t| !t.guided || t.br > top + 0.05);
    out.sort_by(|a, b| b.br.total_cmp(&a.br));
    let top = out.iter().filter(|t| t.counts).map(|t| t.br).fold(0.0, f32::max);
    let doubt = asked.into_iter().filter(|(b, _)| *b > top + 0.05).max_by(|a, b| a.0.total_cmp(&b.0));
    (out, doubt)
}

fn limits_of(cfg: &AlertConfig, vehicle: Option<&str>, piston: bool, perf: &Perf) -> VehicleLimits {
    let own = vehicle.and_then(|id| cfg.per_vehicle.get(id));
    // Jets and helicopters have no limit of their own: they cruise with oil at 90 to
    // 125 °C, and an afterburner runs until the fuel does.
    let or_default = |learned: Option<f64>, default: f64| {
        piston.then(|| learned.filter(|t| *t >= default - LEARNED_BELOW_C).unwrap_or(default))
    };
    VehicleLimits {
        water_warn_c: own.and_then(|p| p.water_temp_warn_c).or(or_default(perf.water_overheat_c, cfg.water_temp_warn_c)),
        oil_warn_c: own.and_then(|p| p.oil_temp_warn_c).or(or_default(perf.oil_overheat_c, cfg.oil_temp_warn_c)),
        wep_limit_s: own.and_then(|p| p.wep_limit_s).or(perf.wep_longest_s.filter(|_| piston)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_piston_engines_have_a_temperature_limit() {
        let cfg = AlertConfig::default();
        let oil = |piston, learned| {
            limits_of(&cfg, Some("x"), piston, &Perf { oil_overheat_c: learned, ..Default::default() }).oil_warn_c
        };
        assert_eq!(oil(true, None), Some(cfg.oil_temp_warn_c));
        assert_eq!(oil(true, Some(88.0)), Some(88.0));
        // Learned from a hit, before the app knew better.
        assert_eq!(oil(true, Some(65.0)), Some(cfg.oil_temp_warn_c));
        assert_eq!(oil(false, Some(75.0)), None);
    }

    #[test]
    fn the_games_replay_says_who_won() {
        let dir = crate::replays::tests::folder("results");
        let rec = Recorder::in_memory().unwrap();
        let (won, left) = (rec.start_match(Some("tank"), "Carlos").unwrap(), rec.start_match(Some("tank"), "Carlos").unwrap());
        rec.end_match(won, 300.0, None).unwrap();
        let now = chrono::Utc::now().timestamp() as u32;
        let config = Config { replay_dir: dir.to_string_lossy().into_owned(), ..Default::default() };
        let e = Shared::new(config.clone(), rec);
        let result = |id: i64| e.recorder.lock().unwrap().match_row(id).unwrap().unwrap().result;
        e.read_replays();
        assert_eq!((result(won), e.replay_results.load(Ordering::Relaxed)), (None, 0));
        std::fs::write(dir.join("#a.wrpl"), crate::replays::tests::file(now, 301.0, Some("success"), Some((&["us_xm1_gm", "a_10a_early"], 26)), 27)).unwrap();
        // Not while it's turned off.
        *e.config.write().unwrap() = Config { replay_results: false, ..config.clone() };
        e.read_replays();
        assert_eq!(result(won), None);
        *e.config.write().unwrap() = config;
        e.read_replays();
        e.read_replays();
        assert_eq!((result(won).as_deref(), e.replay_results.load(Ordering::Relaxed)), (Some("won"), 2));
        // The one still on has no result.
        assert_eq!(result(left), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_games_server_says_who_won_a_battle_you_left() {
        use crate::server_replays::tests::{part, site};
        let dir = crate::replays::tests::folder("left");
        let rec = Recorder::in_memory().unwrap();
        let now = chrono::Utc::now().timestamp();
        // An hour ago, five minutes ago, and one from last week the server has thrown away.
        let began = [now - 3600, now - 300, now - 7 * 86_400];
        let ids = began.map(|t| {
            let id = rec.start_match(Some("tank"), "Carlos").unwrap();
            rec.end_match(id, 200.0, None).unwrap();
            rec.db.execute("UPDATE matches SET started_at = datetime(?2, 'unixepoch') WHERE id = ?1", [id, t]).unwrap();
            std::fs::write(dir.join(format!("#{t}.wrpl")), crate::replays::tests::file(t as u32, 200.0, None, None, 27)).unwrap();
            id
        });
        let config = Config { replay_dir: dir.to_string_lossy().into_owned(), ..Default::default() };
        let e = Shared::new(config.clone(), rec);
        e.read_replays();
        let open = || e.recorder.lock().unwrap().open_sessions().unwrap().iter().map(|s| s.number as i64).collect::<Vec<_>>();
        let result = |id: i64| e.recorder.lock().unwrap().match_row(id).unwrap().unwrap().result;
        assert_eq!(open(), [began[2], began[1], began[0]]);

        // You are in team 2, and so is the winner.
        let parts = [part(&[], None), part(&[], None), part(&[], None), part(&[1, 2], Some(&[1, 2, 2]))];
        let of = |t: i64| parts.clone().into_iter().enumerate().map(move |(n, b)| ((t as u64, n as u32), b));
        let (url, log) = site(of(began[0]).chain(of(began[1])).collect()).await;
        let server = ServerReplays::at(&url, Duration::ZERO);
        let mut asked = HashMap::new();
        // Not while a battle is on, nor while either switch is off.
        e.in_battle.store(true, Ordering::Relaxed);
        ask_server_once(&e, &server, &mut asked).await.unwrap();
        e.in_battle.store(false, Ordering::Relaxed);
        for off in [Config { server_results: false, ..config.clone() }, Config { replay_results: false, ..config.clone() }] {
            *e.config.write().unwrap() = off;
            ask_server_once(&e, &server, &mut asked).await.unwrap();
        }
        assert!(log.lock().unwrap().is_empty());
        *e.config.write().unwrap() = config;
        ask_server_once(&e, &server, &mut asked).await.unwrap();
        // The one of five minutes ago may still be on: it isn't asked about.
        assert_eq!(ids.map(result), [Some("won".to_string()), None, None]);
        assert_eq!((open(), e.replay_results.load(Ordering::Relaxed)), (vec![began[1]], 2));
        assert!(!log.lock().unwrap().iter().any(|p| p.contains(&format!("{:016x}", began[1]))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Your BR, the doubt about it, and what is on the list, highest first.
    fn lineup_of(rec: &Recorder, mine: &[&str], away_s: i64, said: &[(&str, bool)]) -> (f32, Option<f32>, Vec<Taken>) {
        let said = said.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let past = rec.past_lineup("tank", mine).unwrap();
        let (list, doubt) = my_lineup(&BrDb::bundled(), GameMode::Realistic, Some(Domain::Ground), mine, past.as_ref(), away_s, &said);
        let br = list.iter().filter(|t| t.counts).map(|t| t.br).fold(0.0, f32::max);
        (br, doubt.map(|d| d.0), list)
    }

    fn battle_with(rec: &Recorder, spawned: &[&str], replay: Option<(&[&str], f32)>) {
        let m = rec.start_match(Some("tank"), "Carlos").unwrap();
        for v in spawned {
            rec.add_vehicle(m, v, v, None).unwrap();
        }
        rec.end_match(m, 300.0, None).unwrap();
        if let Some((vehicles, br)) = replay {
            let vehicles = vehicles.iter().map(|v| v.to_string()).collect();
            assert!(rec.set_replay_lineup(m, &crate::replays::Taken { vehicles, br, top: br }).unwrap());
        }
    }

    const XM1: &str = "tankModels/us_xm1_gm";

    #[test]
    fn the_last_real_lineup_says_what_you_have() {
        // The user's battles of 2026-12-25: the Stingray II (10.0) went out overnight, and
        // the app went on saying 10.0 for a 9.7 lineup.
        let rec = Recorder::in_memory().unwrap();
        battle_with(&rec, &[XM1], Some((&["us_xm1_gm", "us_stingray_2", "a_10a_early"], 10.0)));
        // Straight after it, the Stingray still counts though it was never spawned.
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[]).0, 10.0);
        // After a break it is only a doubt.
        let (br, doubt, list) = lineup_of(&rec, &[XM1], 680 * 60, &[]);
        assert_eq!((br, doubt), (9.7, Some(10.0)));
        let list: Vec<_> = list.iter().map(|t| (t.key.as_str(), t.br, t.counts, t.spawned)).collect();
        assert_eq!(
            list,
            [
                ("a_10a_early@11.0", 11.0, false, false),
                ("us_stingray_2", 10.0, false, false),
                ("us_xm1_gm", 9.7, true, true),
                ("a_10a_early", 9.7, true, false),
            ]
        );
        // Unless you say so, or spawn it.
        assert_eq!(lineup_of(&rec, &[XM1], 680 * 60, &[("us_stingray_2", true)]).0, 10.0);
        assert_eq!(lineup_of(&rec, &[XM1, "tankModels/us_stingray_2"], 680 * 60, &[]).0, 10.0);
        // And straight after a battle you can say it is gone. Then nothing is in doubt.
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[("us_stingray_2", false)]).1, None);
        // A tank the game lent you mid-battle was never in the lineup.
        let lav = "tankModels/us_lav_ad";
        battle_with(&rec, &[XM1, lav], Some((&["us_xm1_gm", "a_10a_early"], 9.7)));
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[]).0, 9.7);
        assert_eq!(lineup_of(&rec, &[XM1, lav], 30, &[("us_lav_ad", false)]).0, 9.7);
        // An air battle in between says nothing about your tanks.
        let m = rec.start_match(Some("air"), "Carlos").unwrap();
        rec.add_vehicle(m, "a_10a_early", "A-10A", None).unwrap();
        rec.end_match(m, 300.0, None).unwrap();
        assert_eq!(lineup_of(&rec, &["a_10a_early"], 30, &[]).2.len(), 3);
    }

    #[test]
    fn guided_weapons_raise_your_br() {
        let rec = Recorder::in_memory().unwrap();
        battle_with(&rec, &[XM1], Some((&["us_xm1_gm", "a_10a_early"], 11.0)));
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[]).0, 11.0);
        assert_eq!(lineup_of(&rec, &[XM1], 3600, &[]), (9.7, Some(11.0), lineup_of(&rec, &[XM1], 3600, &[]).2));
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[("a_10a_early@11.0", false)]).0, 9.7);
        // Without the plane its weapons don't count either.
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[("a_10a_early", false)]).0, 9.7);
    }

    #[test]
    fn without_replays_what_you_spawned_is_the_lineup() {
        // Real battles of 2026-12-24/25: the Wolfpack (10.3) and the LAV-AD (10.0) went
        // out of a 9.7 lineup, and the app went on saying 10.3.
        let rec = Recorder::in_memory().unwrap();
        let (wolfpack, lav, mbt) = ("tankModels/us_m1128_wolfpack", "tankModels/us_lav_ad", "tankModels/us_mbt_70");
        battle_with(&rec, &["a_10a_early", wolfpack], None);
        battle_with(&rec, &[wolfpack, "tankModels/us_stingray_2", XM1], None);
        assert_eq!(lineup_of(&rec, &[XM1], 30, &[]).0, 10.3);
        battle_with(&rec, &["a_10a_early", lav, XM1], None);
        battle_with(&rec, &["a_10a_early", mbt, XM1], None);
        // It may also just not have been spawned, so it's kept as a doubt.
        let (br, doubt, _) = lineup_of(&rec, &["a_10a_early", XM1], 30, &[]);
        assert_eq!((br, doubt), (9.7, Some(10.3)));
        for _ in 0..3 {
            battle_with(&rec, &["a_10a_early", XM1], None);
        }
        assert_eq!(lineup_of(&rec, &["a_10a_early", XM1], 30, &[]).1, None);
        // A helicopter above your tanks sets the BR (real battle of 2026-12-24).
        let (tigre, vt) = ("tiger_had_spain", "tankModels/germ_leopard_2a4_pzbtl_123");
        battle_with(&rec, &[vt, tigre], None);
        assert_eq!(lineup_of(&rec, &[vt], 30, &[]).0, 11.3);
    }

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
    fn stale_lines_are_well_past_our_clock() {
        // Real offsets (2026-12-11): new lines are stamped 5-8 s after our start.
        assert!(!is_stale(8, 1.0));
        assert!(!is_stale(66, 58.0));
        // Previous battle's tail read in the first second of the next one.
        assert!(is_stale(444, 0.8));
        assert!(is_stale(241, 1.0));
    }

    #[test]
    fn spawn_screen_placeholder_is_not_a_vehicle() {
        // Real /indicators types seen on 2026-12-10.
        assert!(is_placeholder_vehicle("dummy_plane"));
        assert!(!is_placeholder_vehicle("su_30mk2v_venezuela"));
        assert!(!is_placeholder_vehicle("tankModels/germ_thyssen_henschel_tam_2ip"));
    }

    #[test]
    fn a_feed_clock_that_starts_over_is_a_new_battle() {
        assert!(clock_went_back(Some(640), 31));
        assert!(!clock_went_back(Some(640), 641));
        // Two lines of the same second can come in either order.
        assert!(!clock_went_back(Some(640), 638));
        assert!(!clock_went_back(None, 31));
    }
}
