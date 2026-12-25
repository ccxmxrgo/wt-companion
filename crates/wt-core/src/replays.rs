//! Who won, your real lineup and the battle's highest BR, from the replay the game
//! saves of every battle (`Replays/*.wrpl`): the telemetry never says them. Only the
//! file's start and its last block are read, and only once the battle is over. The
//! files are never changed.
//!
//! The last block holds names and values (the game's binary BLK). Leave a battle before
//! it is decided and the block has no `status`: then the game's server is asked, see
//! [`crate::server_replays`]. The lineups are there all the same. Of the other players
//! nothing is kept but the highest BR.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{ensure, Context, Result};

pub(crate) const MAGIC: [u8; 4] = [0xe5, 0xac, 0x00, 0x10];
/// Where the header keeps the position of the last block, the battle's number on the
/// game's server, and when the battle began (seconds since 1970).
pub(crate) const BLOCK_AT: usize = 0x2ac;
const SESSION_AT: usize = 0x2dc;
pub(crate) const STARTED_AT: usize = 0x38c;
pub(crate) const HEADER: usize = STARTED_AT + 4;
/// The block is some 20 KB. Anything far bigger is not one.
const BLOCK_MAX: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    pub started: i64,
    pub played_s: f64,
    /// `None`: you left before it was decided.
    pub won: Option<bool>,
    pub lineup: Option<Taken>,
    /// The battle's number on the game's server.
    pub session: u64,
    /// Your team in it, 1 or 2.
    pub team: Option<i64>,
}

/// What you took into a battle, and what the matchmaker made of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    /// Vehicle ids, as in [`crate::brdb::Vehicle::id`].
    pub vehicles: Vec<String>,
    /// The BR the game gave this lineup, guided weapons included.
    pub br: f32,
    /// The highest of everyone in the battle.
    pub top: f32,
}

/// A battle on record: its id, when it began (seconds since 1970) and its length.
pub type Battle = (i64, i64, f64);

pub fn read(path: &Path) -> Result<Replay> {
    let mut f = std::fs::File::open(path)?;
    let mut head = [0u8; HEADER];
    f.read_exact(&mut head)?;
    ensure!(head[..4] == MAGIC, "not a replay");
    let at = |o: usize| u32_at(&head, o).unwrap_or_default();
    let block = u64::from(at(BLOCK_AT));
    let size = f.metadata()?.len();
    ensure!(block >= HEADER as u64 && block < size && size - block <= BLOCK_MAX, "no block at its end");
    f.seek(SeekFrom::Start(block))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    let block = Block::read(&bytes).context("its last block can't be read")?;
    let played_s = match block.value(0, b"timePlayed") {
        Some(Value::Real(s)) if s.is_finite() && s >= 0.0 => f64::from(s),
        _ => anyhow::bail!("it doesn't say how long it is"),
    };
    Ok(Replay {
        started: i64::from(at(STARTED_AT)),
        played_s,
        won: match block.value(0, b"status") {
            Some(Value::Text(b"success")) => Some(true),
            Some(Value::Text(b"fail")) => Some(false),
            _ => None,
        },
        lineup: taken(&block),
        session: u64::from(at(SESSION_AT + 4)) << 32 | u64::from(at(SESSION_AT)),
        team: team(&block),
    })
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn team(b: &Block) -> Option<i64> {
    let me = b.value(0, b"authorUserId")?.id()?;
    let mine = b.children_named(0, b"player").find(|&p| b.value(p, b"userId").and_then(|v| v.id()).as_ref() == Some(&me))?;
    match b.value(mine, b"team") {
        Some(Value::Int(t @ 1..=2)) => Some(t),
        _ => None,
    }
}

/// Your entry among the battle's players, and the highest BR of them all.
fn taken(b: &Block) -> Option<Taken> {
    let me = b.value(0, b"authorUserId")?.id()?;
    let players = b.child(b.child(0, b"uiScriptsData")?, b"playersInfo")?;
    let rank = |player: usize, key: &[u8]| match b.value(player, key) {
        Some(Value::Int(n)) if (0..100).contains(&n) => Some(n),
        _ => None,
    };
    let mine = b.children(players).find(|&p| b.value(p, b"id").and_then(|v| v.id()).as_ref() == Some(&me))?;
    let br = rank(mine, b"rank")?;
    let top = b.children(players).filter_map(|p| rank(p, b"mrank")).max()?.max(br);
    let vehicles: Vec<String> = b
        .values(b.child(mine, b"crafts")?)
        .filter_map(|(_, v)| if let Value::Text(t) = v { Some(String::from_utf8_lossy(t).into_owned()) } else { None })
        .collect();
    let to_br = |rank: i64| crate::brdb::econ_to_br(rank as f64);
    (!vehicles.is_empty()).then(|| Taken { vehicles, br: to_br(br), top: to_br(top) })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Value<'a> {
    Text(&'a [u8]),
    Int(i64),
    Real(f32),
    Other,
}

impl Value<'_> {
    /// An account's number, which the game writes as text or as a number.
    fn id(self) -> Option<String> {
        match self {
            Value::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
            Value::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }
}

/// The game's binary BLK: blocks in blocks, each with named values. Block 0 is the
/// outermost one.
pub(crate) struct Block<'a> {
    names: Vec<&'a [u8]>,
    data: &'a [u8],
    values: &'a [[u8; 8]],
    blocks: Vec<Inner>,
}

struct Inner {
    /// Place of its name among the names, counted from 1.
    name: usize,
    values: std::ops::Range<usize>,
    children: std::ops::Range<usize>,
}

impl<'a> Block<'a> {
    /// `None` when the bytes are not such a block.
    pub(crate) fn read(b: &'a [u8]) -> Option<Self> {
        let p = &mut 1;
        if *b.first()? != 1 {
            return None;
        }
        let count = uleb(b, p)?;
        let names = take(b, p)?.split(|&c| c == 0).take(count).collect();
        let (blocks, values) = (uleb(b, p)?, uleb(b, p)?);
        let data = take(b, p)?;
        let end = p.checked_add(values.checked_mul(8)?)?;
        let values = b.get(*p..end)?.as_chunks::<8>().0;
        *p = end;
        let mut nodes = vec![];
        let mut first = 0;
        for _ in 0..blocks {
            let (name, own, inside) = (uleb(b, p)?, uleb(b, p)?, uleb(b, p)?);
            let from = if inside > 0 { uleb(b, p)? } else { 0 };
            nodes.push(Inner { name, values: first..first + own, children: from..from + inside });
            first += own;
        }
        Some(Self { names, data, values, blocks: nodes })
    }

    fn values(&self, block: usize) -> impl Iterator<Item = (&'a [u8], Value<'a>)> + '_ {
        let own = self.blocks.get(block).and_then(|n| self.values.get(n.values.clone())).unwrap_or_default();
        own.iter().filter_map(|v| {
            let name = *self.names.get(usize::from(v[0]) | usize::from(v[1]) << 8 | usize::from(v[2]) << 16)?;
            let word = [v[4], v[5], v[6], v[7]];
            let at = u32::from_le_bytes(word) as usize;
            let value = match v[3] {
                // The top bit says the text is one of the names.
                1 if at >> 31 == 1 => Value::Text(self.names.get(at & 0x7fff_ffff)?),
                1 => Value::Text(self.data.get(at..)?.split(|&c| c == 0).next()?),
                2 => Value::Int(i64::from(i32::from_le_bytes(word))),
                3 => Value::Real(f32::from_le_bytes(word)),
                12 => Value::Int(i64::from_le_bytes(self.data.get(at..at.checked_add(8)?)?.try_into().ok()?)),
                _ => Value::Other,
            };
            Some((name, value))
        })
    }

    pub(crate) fn value(&self, block: usize, name: &[u8]) -> Option<Value<'a>> {
        self.values(block).find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    fn children(&self, block: usize) -> std::ops::Range<usize> {
        self.blocks.get(block).map_or(0..0, |n| n.children.start..n.children.end.min(self.blocks.len()))
    }

    pub(crate) fn children_named<'b>(&'b self, block: usize, name: &'b [u8]) -> impl Iterator<Item = usize> + 'b {
        self.children(block).filter(move |&c| self.blocks[c].name.checked_sub(1).and_then(|i| self.names.get(i)) == Some(&name))
    }

    fn child(&self, block: usize, name: &[u8]) -> Option<usize> {
        self.children_named(block, name).next()
    }
}

/// A number in groups of 7 bits, lowest first.
fn uleb(b: &[u8], p: &mut usize) -> Option<usize> {
    let mut n = 0usize;
    for shift in (0..28).step_by(7) {
        let c = *b.get(*p)?;
        *p += 1;
        n |= usize::from(c & 0x7f) << shift;
        if c < 0x80 {
            return Some(n);
        }
    }
    None
}

/// Bytes with their count before them.
fn take<'a>(b: &'a [u8], p: &mut usize) -> Option<&'a [u8]> {
    let n = uleb(b, p)?;
    let part = b.get(*p..p.checked_add(n)?)?;
    *p += n;
    Some(part)
}

/// The replays in these folders saved since `since` (seconds since 1970). A file that
/// can't be read is left out: the game may still be writing it, or have changed its format.
pub fn saved_since(folders: &[PathBuf], since: i64) -> Vec<Replay> {
    let since: SystemTime = UNIX_EPOCH + Duration::from_secs(since.max(0) as u64);
    let files = folders.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten();
    let mut out = vec![];
    for f in files {
        let path = f.path();
        let new = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since);
        if !new || path.extension().is_none_or(|e| e != "wrpl") {
            continue;
        }
        match read(&path) {
            Ok(r) => out.push(r),
            Err(e) => tracing::debug!("replay {}: {e:#}", path.display()),
        }
    }
    out
}

/// The replay of each battle: the one it shares more than half of its time with.
pub fn matched<'a>(battles: &[Battle], replays: &'a [Replay]) -> Vec<(i64, &'a Replay)> {
    let of = |&(id, start, len): &Battle| {
        let shared = |r: &Replay| (start as f64 + len).min(r.started as f64 + r.played_s) - start.max(r.started) as f64;
        let r = replays.iter().filter(|r| len > 0.0 && shared(r) > len / 2.0).max_by(|a, b| shared(a).total_cmp(&shared(b)))?;
        Some((id, r))
    };
    battles.iter().filter_map(of).collect()
}

/// Where the game keeps its replays: the folder you gave, or the ones of the Steam and
/// the Gaijin version, those that exist.
pub fn folders(given: &str) -> Vec<PathBuf> {
    let given = given.trim();
    let mut out = if given.is_empty() { games() } else { vec![PathBuf::from(given)] };
    // The game's folder will do as well.
    for d in &mut out {
        if d.join("Replays").is_dir() {
            d.push("Replays");
        }
    }
    out.retain(|d| d.is_dir() && d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("replays") || !given.is_empty()));
    out
}

/// Folders the game may be installed in.
fn games() -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(steam) = steam() {
        let list = std::fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
        let mut libraries = libraries(&list);
        if !libraries.contains(&steam) {
            libraries.push(steam);
        }
        out.extend(libraries.into_iter().map(|l| l.join("steamapps").join("common").join("War Thunder")));
    }
    out.extend(dirs::data_local_dir().map(|d| d.join("WarThunder")));
    out
}

#[cfg(windows)]
fn steam() -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").ok()?;
    let path: String = key.get_value("SteamPath").ok()?;
    // As Steam writes it in its own list, so that the two are the same folder.
    Some(PathBuf::from(path.replace('/', "\\")))
}

#[cfg(not(windows))]
fn steam() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Steam")).filter(|d| d.is_dir())
}

/// The folders named in Steam's `libraryfolders.vdf`.
fn libraries(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| l.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(|p| PathBuf::from(p.replace("\\\\", "\\")))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn num(out: &mut Vec<u8>, mut n: usize) {
        while n >= 0x80 {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }

    pub(crate) enum V<'a> {
        Text(&'a str),
        Int(i32),
        Long(i64),
        Real(f32),
    }

    /// A block: its name, its values and the blocks in it.
    pub(crate) struct Node<'a>(pub &'a str, pub Vec<(&'a str, V<'a>)>, pub Vec<Node<'a>>);

    /// The game's binary BLK of this block.
    pub(crate) fn blk(root: Node) -> Vec<u8> {
        let mut names: Vec<String> = vec![];
        let mut name = |n: &str| {
            names.iter().position(|x| x == n).unwrap_or_else(|| {
                names.push(n.to_string());
                names.len() - 1
            })
        };
        let (mut data, mut values, mut blocks) = (vec![], vec![], vec![]);
        // Blocks in one another stand after all of the level above.
        let mut queue = std::collections::VecDeque::from([(root, true)]);
        let mut next = 1;
        while let Some((Node(n, vals, inside), outer)) = queue.pop_front() {
            num(&mut blocks, if outer { 0 } else { name(n) + 1 });
            num(&mut blocks, vals.len());
            num(&mut blocks, inside.len());
            if !inside.is_empty() {
                num(&mut blocks, next);
            }
            next += inside.len();
            for (n, v) in vals {
                let at = (data.len() as u32).to_le_bytes();
                let (kind, word) = match v {
                    V::Text(t) => {
                        data.extend_from_slice(t.as_bytes());
                        data.push(0);
                        (1, at)
                    }
                    V::Int(n) => (2, n.to_le_bytes()),
                    V::Real(n) => (3, n.to_le_bytes()),
                    V::Long(n) => {
                        data.extend_from_slice(&n.to_le_bytes());
                        (12, at)
                    }
                };
                values.push([name(n) as u8, 0, 0, kind, word[0], word[1], word[2], word[3]]);
            }
            queue.extend(inside.into_iter().map(|n| (n, false)));
        }
        let all = names.iter().map(|n| format!("{n}\0")).collect::<String>();
        let mut b = vec![1];
        num(&mut b, names.len());
        num(&mut b, all.len());
        b.extend_from_slice(all.as_bytes());
        num(&mut b, next);
        num(&mut b, values.len());
        num(&mut b, data.len());
        b.extend(data);
        b.extend(values.concat());
        b.extend(blocks);
        b
    }

    /// A replay as the game writes it, with made-up players. `me`: your lineup and its
    /// rank; someone else in the battle has the rank `top`. The battle's number is when it
    /// started, and you are in team 2.
    pub(crate) fn file(started: u32, played: f32, status: Option<&str>, me: Option<(&[&str], i32)>, top: i32) -> Vec<u8> {
        let mut head = vec![0u8; 0x4d6];
        head[..4].copy_from_slice(&MAGIC);
        head[STARTED_AT..STARTED_AT + 4].copy_from_slice(&started.to_le_bytes());
        head[SESSION_AT..SESSION_AT + 4].copy_from_slice(&started.to_le_bytes());
        // Filler for the recording itself.
        head.extend_from_slice(&[7; 300]);
        let at = head.len() as u32;
        head[BLOCK_AT..BLOCK_AT + 4].copy_from_slice(&at.to_le_bytes());

        let mut outer = vec![("timePlayed", V::Real(played)), ("authorUserId", V::Text("77"))];
        outer.extend(status.map(|s| ("status", V::Text(s))));
        // A player's status is not the battle's.
        let player = |id, team| Node("player", vec![("status", V::Text("success")), ("userId", V::Text(id)), ("team", V::Int(team))], vec![]);
        let (vehicles, rank) = me.unwrap_or_default();
        let crafts = vehicles.iter().map(|v| ("craft", V::Text(v))).collect();
        let info = |id, rank, inside| Node("p", vec![("id", V::Long(id)), ("rank", V::Int(rank)), ("mrank", V::Int(rank))], inside);
        let mine = info(if me.is_some() { 77 } else { 78 }, rank, vec![Node("crafts", crafts, vec![])]);
        let players = Node("playersInfo", vec![], vec![info(5, top, vec![]), mine]);
        head.extend(blk(Node("", outer, vec![player("5", 1), player("77", 2), Node("uiScriptsData", vec![], vec![players])])));
        head
    }

    pub(crate) fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wtc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_how_a_battle_ended() {
        let dir = folder("replay");
        let p = dir.join("a.wrpl");
        for (status, won) in [(Some("success"), Some(true)), (Some("fail"), Some(false)), (Some("other"), None), (None, None)] {
            std::fs::write(&p, file(1_700_000_000, 600.5, status, None, 0)).unwrap();
            assert_eq!(read(&p).unwrap(), Replay { started: 1_700_000_000, played_s: 600.5, won, lineup: None, session: 1_700_000_000, team: Some(2) });
        }
        // The lineup is there whether you stayed or not.
        std::fs::write(&p, file(1_700_000_000, 600.5, None, Some((&["us_xm1_gm", "a_10a_early"], 26)), 27)).unwrap();
        let lineup = Taken { vehicles: vec!["us_xm1_gm".into(), "a_10a_early".into()], br: 9.7, top: 10.0 };
        assert_eq!(read(&p).unwrap().lineup, Some(lineup));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_replay_is_an_error_and_not_a_result() {
        let dir = folder("broken");
        let p = dir.join("a.wrpl");
        let whole = file(1_700_000_000, 600.0, Some("success"), Some((&["us_xm1_gm"], 26)), 27);
        // Cut anywhere, as while the game is still writing it.
        for n in (0..whole.len()).step_by(3) {
            std::fs::write(&p, &whole[..n]).unwrap();
            assert!(read(&p).is_err(), "cut at {n}");
        }
        let mut other = whole.clone();
        other[0] = 0;
        std::fs::write(&p, &other).unwrap();
        assert!(read(&p).is_err());
        // Any byte of the block can be anything without a panic.
        let block = &whole[0x4d6 + 300..];
        assert!(Block::read(block).and_then(|b| taken(&b)).is_some());
        for i in 0..block.len() {
            for v in 0..=255 {
                let mut b = block.to_vec();
                b[i] = v;
                if let Some(b) = Block::read(&b) {
                    let _ = (b.value(0, b"status"), taken(&b), team(&b));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_replay_belongs_to_the_battle_it_was_saved_in() {
        let r = |started, played_s, won| Replay { started, played_s, won, lineup: None, session: 0, team: None };
        let replays = [r(1000, 600.0, Some(true)), r(1700, 300.0, Some(false)), r(2100, 400.0, None)];
        let battles = [
            (1, 1005, 590.0), // the first
            (2, 1350, 250.0), // the first too: the app was started again in it
            (3, 1702, 290.0),
            (4, 2101, 400.0), // left early
            (5, 5000, 300.0), // no replay
            (6, 1500, 420.0), // a bit of two: the one with most of it
            (8, 1500, 900.0), // three of them: none has half
            (7, 1100, 0.0),
        ];
        let found: Vec<_> = matched(&battles, &replays).into_iter().map(|(id, r)| (id, r.won)).collect();
        assert_eq!(found, [(1, Some(true)), (2, Some(true)), (3, Some(false)), (4, None), (6, Some(false))]);
    }

    #[test]
    fn finds_steams_folders() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}\n}\n";
        assert_eq!(libraries(vdf), [PathBuf::from("C:\\Program Files (x86)\\Steam"), PathBuf::from("D:\\Games")]);
        // Yours: the game's folder or the one inside it.
        let dir = folder("game");
        let inside = dir.join("Replays");
        std::fs::create_dir_all(&inside).unwrap();
        for given in [dir.to_string_lossy().into_owned(), format!(" {} ", inside.display())] {
            assert_eq!(folders(&given), std::slice::from_ref(&inside));
        }
        assert!(folders(&dir.join("nothing").to_string_lossy()).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
