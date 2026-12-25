//! Who won, from the replay the game saves of every battle (`Replays/*.wrpl`): the
//! telemetry never says it. Two things are read from a file, when the battle began and
//! how it ended, and only once the battle is over. The files are never changed.
//!
//! A replay ends with a block of names and values (the game's binary BLK). Leave a
//! battle before it is decided and the block has no `status`, so nobody can tell.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{ensure, Context, Result};

const MAGIC: [u8; 4] = [0xe5, 0xac, 0x00, 0x10];
/// Where the header keeps the position of the last block, and when the battle began
/// (seconds since 1970).
const BLOCK_AT: usize = 0x2ac;
const STARTED_AT: usize = 0x38c;
const HEADER: usize = STARTED_AT + 4;
/// The block is some 20 KB. Anything far bigger is not one.
const BLOCK_MAX: u64 = 4 << 20;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Replay {
    pub started: i64,
    pub played_s: f64,
    /// `None`: you left before it was decided.
    pub won: Option<bool>,
}

/// A battle on record: its id, when it began (seconds since 1970) and its length.
pub type Battle = (i64, i64, f64);

pub fn read(path: &Path) -> Result<Replay> {
    let mut f = std::fs::File::open(path)?;
    let mut head = [0u8; HEADER];
    f.read_exact(&mut head)?;
    ensure!(head[..4] == MAGIC, "not a replay");
    let at = |o: usize| u32::from_le_bytes([head[o], head[o + 1], head[o + 2], head[o + 3]]);
    let block = u64::from(at(BLOCK_AT));
    let size = f.metadata()?.len();
    ensure!(block >= HEADER as u64 && block < size && size - block <= BLOCK_MAX, "no block at its end");
    f.seek(SeekFrom::Start(block))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    let (status, played_s) = ending(&bytes).context("its last block can't be read")?;
    Ok(Replay {
        started: i64::from(at(STARTED_AT)),
        played_s,
        won: match status.as_deref() {
            Some("success") => Some(true),
            Some("fail") => Some(false),
            _ => None,
        },
    })
}

/// `status` and `timePlayed` of the outermost block, whose values come first. `None`
/// when the bytes are not such a block.
fn ending(b: &[u8]) -> Option<(Option<String>, f64)> {
    const TEXT: u8 = 1;
    const REAL: u8 = 3;
    let p = &mut 1;
    if *b.first()? != 1 {
        return None;
    }
    let count = uleb(b, p)?;
    let names: Vec<&[u8]> = take(b, p)?.split(|&c| c == 0).take(count).collect();
    let (_blocks, values) = (uleb(b, p)?, uleb(b, p)?);
    let data = take(b, p)?;
    let (mut status, mut played) = (None, None);
    for v in b.get(*p..)?.as_chunks::<8>().0.iter().take(values) {
        let name = *names.get(usize::from(v[0]) | usize::from(v[1]) << 8 | usize::from(v[2]) << 16)?;
        let word = [v[4], v[5], v[6], v[7]];
        match (name, v[3]) {
            // The top bit says the text is one of the names.
            (b"status", TEXT) if status.is_none() => {
                let o = u32::from_le_bytes(word);
                let i = (o & 0x7fff_ffff) as usize;
                let text = if o >> 31 == 1 { *names.get(i)? } else { data.get(i..)?.split(|&c| c == 0).next()? };
                status = Some(String::from_utf8_lossy(text).into_owned());
            }
            (b"timePlayed", REAL) if played.is_none() => played = Some(f64::from(f32::from_le_bytes(word))),
            _ => {}
        }
    }
    Some((status, played.filter(|s| s.is_finite() && *s >= 0.0)?))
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

/// Which battles were won and lost: a replay is of the battle it shares more than half
/// of the time with.
pub fn results(battles: &[Battle], replays: &[Replay]) -> Vec<(i64, bool)> {
    let of = |&(id, start, len): &Battle| {
        let shared = |r: &Replay| (start as f64 + len).min(r.started as f64 + r.played_s) - start.max(r.started) as f64;
        let r = replays.iter().filter(|r| len > 0.0 && shared(r) > len / 2.0).max_by(|a, b| shared(a).total_cmp(&shared(b)))?;
        Some((id, r.won?))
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

    /// A replay as the game writes it, with made-up players after the outer values.
    pub(crate) fn file(started: u32, played: f32, status: Option<&str>) -> Vec<u8> {
        let mut head = vec![0u8; 0x4d6];
        head[..4].copy_from_slice(&MAGIC);
        head[STARTED_AT..STARTED_AT + 4].copy_from_slice(&started.to_le_bytes());
        // Filler for the recording itself.
        head.extend_from_slice(&[7; 300]);
        let at = head.len() as u32;
        head[BLOCK_AT..BLOCK_AT + 4].copy_from_slice(&at.to_le_bytes());

        let names = b"status\0timePlayed\0author\0player\0name\0";
        let data = [b"Carlos\0".as_slice(), status.unwrap_or("").as_bytes(), b"\0"].concat();
        let mut values: Vec<[u8; 8]> = vec![];
        let mut value = |name: u8, kind: u8, v: [u8; 4]| values.push([name, 0, 0, kind, v[0], v[1], v[2], v[3]]);
        if status.is_some() {
            value(0, 1, 7u32.to_le_bytes());
        }
        value(1, 3, played.to_le_bytes());
        value(2, 1, 0u32.to_le_bytes());
        // A player's: also called status, and not the battle's.
        value(4, 1, 0u32.to_le_bytes());
        let mut b = vec![1];
        num(&mut b, 5);
        num(&mut b, names.len());
        b.extend_from_slice(names);
        num(&mut b, 2);
        num(&mut b, values.len());
        num(&mut b, data.len());
        b.extend_from_slice(&data);
        b.extend(values.concat());
        // The blocks: the outer one with the player in it.
        b.extend_from_slice(&[0, values.len() as u8 - 1, 1, 1, 4, 1, 0]);
        head.extend(b);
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
            std::fs::write(&p, file(1_700_000_000, 600.5, status)).unwrap();
            assert_eq!(read(&p).unwrap(), Replay { started: 1_700_000_000, played_s: 600.5, won });
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_replay_is_an_error_and_not_a_result() {
        let dir = folder("broken");
        let p = dir.join("a.wrpl");
        let whole = file(1_700_000_000, 600.0, Some("success"));
        // Cut anywhere up to the values, as while the game is still writing it.
        for n in (0..whole.len() - 7 - 8 * 4).step_by(3) {
            std::fs::write(&p, &whole[..n]).unwrap();
            assert!(read(&p).map_or(true, |r| r.won.is_none()), "cut at {n}");
        }
        let mut other = whole.clone();
        other[0] = 0;
        std::fs::write(&p, &other).unwrap();
        assert!(read(&p).is_err());
        // Any byte of the block can be anything without a panic.
        let block = &whole[0x4d6 + 300..];
        assert!(ending(block).is_some());
        for i in 0..block.len() {
            for v in 0..=255 {
                let mut b = block.to_vec();
                b[i] = v;
                let _ = ending(&b);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_replay_belongs_to_the_battle_it_was_saved_in() {
        let r = |started, played_s, won| Replay { started, played_s, won };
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
        assert_eq!(results(&battles, &replays), [(1, true), (2, true), (3, false), (6, false)]);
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
