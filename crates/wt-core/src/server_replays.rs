//! Who won a battle you left before its end. The replay on your PC stops when you leave,
//! but the game's own server records every battle whole and publishes it, in parts, once
//! it is over: `<site>/<the battle's number>/<part>.wrpl`, for anyone and without an account.
//!
//! The last part lists the players and their teams, but not who won. The game does give
//! everyone in the winning team a hidden award as the battle ends, in the last part or
//! the one of its kind before it. Whose award it is tells the winner. Nothing of the
//! parts is kept.

use std::io::Read;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use reqwest::StatusCode;

use crate::replays::{u32_at, Block, Value, BLOCK_AT, HEADER, MAGIC};

const SITE: &str = "https://wt-game-replays.warthunder.com";
/// Between two requests. Asked faster, the server says "too many".
const GAP: Duration = Duration::from_millis(1500);
const AWARD: &[u8] = b"hidden_win_streak";
/// How a compressed recording begins (Zstandard).
const ZSTD: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
/// Parts are at most a few MB, some 10 MB unpacked. Far more than that is something else.
const PART_MAX: u64 = 32 << 20;
const UNPACKED_MAX: u64 = 256 << 20;
/// A part is some 45 s of battle, and no battle lasts hours.
const PART_S: f64 = 45.0;
const PARTS_MAX: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Told {
    /// The team that won.
    Winner(i64),
    /// The battle is still on, or the server doesn't have it (yet, or any more).
    NotYet,
    /// It is over, and nothing in it says who won.
    Nothing,
}

pub struct ServerReplays {
    http: reqwest::Client,
    site: String,
    gap: Duration,
}

impl Default for ServerReplays {
    fn default() -> Self {
        Self::at(SITE, GAP)
    }
}

impl ServerReplays {
    pub(crate) fn at(site: &str, gap: Duration) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("WT-Companion/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("http client");
        Self { http, site: site.to_string(), gap }
    }

    /// Who won the battle with this number. `played_s`: how long you were in it. An error
    /// means the server can't be asked now.
    pub async fn winner(&self, session: u64, played_s: f64) -> Result<Told> {
        let Some((last, head)) = self.last_part(session, (played_s / PART_S) as u32 + 1).await? else {
            return Ok(Told::NotYet);
        };
        // Only the last part of a battle that is over has the results.
        if u32_at(&head, BLOCK_AT).is_none_or(|at| at == 0) {
            return Ok(Told::NotYet);
        }
        let mut teams = vec![];
        // The even parts are small ones of another kind, without awards.
        for part in (1..=last).rev().filter(|n| *n == last || n % 2 == 1).take(3) {
            let Some(bytes) = self.get(session, part, None).await? else { break };
            let list = std::mem::take(&mut teams);
            let read = tokio::task::spawn_blocking(move || {
                let teams = if list.is_empty() { teams_of(&bytes)? } else { list };
                let won = awarded(&unpacked(&bytes)?, &teams);
                anyhow::Ok((teams, won))
            });
            let won = match read.await? {
                Ok((list, won)) => {
                    teams = list;
                    won
                }
                Err(e) => {
                    tracing::debug!("server replay {session:016x}, part {part}: {e:#}");
                    return Ok(Told::Nothing);
                }
            };
            if let Some(team) = won.first() {
                return Ok(if won.iter().all(|t| t == team) { Told::Winner(*team) } else { Told::Nothing });
            }
        }
        Ok(Told::Nothing)
    }

    /// The battle's last part and its first bytes: `guess`, or found from there.
    async fn last_part(&self, session: u64, guess: u32) -> Result<Option<(u32, Vec<u8>)>> {
        let (mut last, mut head, mut missing) = (0, vec![], None);
        let (mut part, mut step) = (guess.clamp(1, PARTS_MAX), 1);
        loop {
            match self.get(session, part, Some("bytes=0-1023")).await? {
                Some(b) => (last, head) = (part, b),
                None => missing = Some(part),
            }
            part = match missing {
                Some(m) if m == last + 1 => return Ok((last > 0).then_some((last, head))),
                // Is there anything at all?
                Some(_) if last == 0 => 1,
                Some(m) => (last + m) / 2,
                None => {
                    step *= 2;
                    last + step
                }
            };
            ensure!(part <= 2 * PARTS_MAX, "it never ends");
        }
    }

    /// One part, or the piece of it asked for. `None`: there is no such part.
    async fn get(&self, session: u64, part: u32, range: Option<&str>) -> Result<Option<Vec<u8>>> {
        tokio::time::sleep(self.gap).await;
        let mut r = self.http.get(format!("{}/{session:016x}/{part:04}.wrpl", self.site));
        if let Some(range) = range {
            r = r.header("Range", range);
        }
        let r = r.send().await?;
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let r = r.error_for_status()?;
        ensure!(r.content_length().is_none_or(|n| n <= PART_MAX), "a part far too big");
        Ok(Some(r.bytes().await?.to_vec()))
    }
}

/// Each player's team, in the order of the results.
fn teams_of(part: &[u8]) -> Result<Vec<i64>> {
    ensure!(part.starts_with(&MAGIC), "not a replay");
    let at = u32_at(part, BLOCK_AT).context("cut short")? as usize;
    let b = part.get(at..).filter(|_| at >= HEADER).and_then(Block::read).context("its results can't be read")?;
    let teams: Vec<i64> = b
        .children_named(0, b"player")
        .map(|p| if let Some(Value::Int(t)) = b.value(p, b"team") { t } else { 0 })
        .collect();
    ensure!(!teams.is_empty(), "no players in its results");
    Ok(teams)
}

/// The recording in a part.
fn unpacked(part: &[u8]) -> Result<Vec<u8>> {
    let from = part.windows(4).skip(HEADER).position(|w| w == ZSTD).context("no recording in it")? + HEADER;
    let to = u32_at(part, BLOCK_AT).map(|n| n as usize).filter(|n| (from..=part.len()).contains(n)).unwrap_or(part.len());
    let mut out = vec![];
    ruzstd::decoding::StreamingDecoder::new(&part[from..to])?.take(UNPACKED_MAX).read_to_end(&mut out)?;
    Ok(out)
}

/// The teams of the players who got the winners' award. Before its name stand the
/// player's place in the results and the name's length.
fn awarded(recording: &[u8], teams: &[i64]) -> Vec<i64> {
    let mut out = vec![];
    for (i, w) in recording.windows(5 + AWARD.len()).enumerate() {
        if w[4] as usize == AWARD.len() && &w[5..] == AWARD {
            let team = u32_at(recording, i).and_then(|n| teams.get(n as usize)).copied();
            out.extend(team.filter(|t| *t > 0));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;
    use crate::replays::tests::{blk, Node, V};
    use crate::replays::STARTED_AT;

    /// A part as the server has it. `awards`: places in the results of the players who
    /// got the winners' award in it. `teams`: the results, in the last part.
    pub(crate) fn part(awards: &[u32], teams: Option<&[i32]>) -> Vec<u8> {
        let mut rec = vec![9u8; 3000];
        for a in awards {
            rec.extend(a.to_le_bytes());
            rec.push(AWARD.len() as u8);
            rec.extend_from_slice(AWARD);
            rec.extend([0; 40]);
        }
        let mut out = vec![0u8; 0x4d2];
        out[..4].copy_from_slice(&MAGIC);
        out[STARTED_AT] = 1;
        out.extend(ruzstd::encoding::compress_to_vec(&rec[..], ruzstd::encoding::CompressionLevel::Fastest));
        if let Some(teams) = teams {
            let at = out.len() as u32;
            out[BLOCK_AT..BLOCK_AT + 4].copy_from_slice(&at.to_le_bytes());
            let players = teams.iter().map(|t| Node("player", vec![("name", V::Text("Hans")), ("team", V::Int(*t))], vec![]));
            // The server's own status is always "success". It isn't yours.
            out.extend(blk(Node("", vec![("status", V::Text("success"))], players.collect())));
        }
        out
    }

    /// A server with these parts, by battle and part. Says what it was asked for.
    pub(crate) async fn site(parts: HashMap<(u64, u32), Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let parts: HashMap<String, Vec<u8>> = parts.into_iter().map(|((s, n), b)| (format!("/{s:016x}/{n:04}.wrpl"), b)).collect();
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let mut req = vec![];
                while !req.ends_with(b"\r\n\r\n") {
                    req.push(c.read_u8().await.unwrap());
                }
                let req = String::from_utf8(req).unwrap().to_lowercase();
                let path = req.split(' ').nth(1).unwrap().to_string();
                let (status, body) = match parts.get(&path) {
                    Some(b) if req.contains("range: bytes=0-1023") => ("206 Partial Content", &b[..1024.min(b.len())]),
                    Some(b) => ("200 OK", &b[..]),
                    None => ("404 Not Found", &b"File not found"[..]),
                };
                log.lock().unwrap().push(path);
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                c.write_all(head.as_bytes()).await.unwrap();
                c.write_all(body).await.unwrap();
            }
        });
        (url, asked)
    }

    const TEAMS: &[i32] = &[2, 1, 2, 1, 1, 2];

    /// A battle of so many parts; `awards` by part.
    fn battle(session: u64, last: u32, awards: &[(u32, &[u32])], over: bool) -> impl Iterator<Item = ((u64, u32), Vec<u8>)> {
        let awards: HashMap<u32, Vec<u32>> = awards.iter().map(|(p, a)| (*p, a.to_vec())).collect();
        (0..=last).map(move |n| {
            let got = awards.get(&n).cloned().unwrap_or_default();
            ((session, n), part(&got, (over && n == last).then_some(TEAMS)))
        })
    }

    #[tokio::test]
    async fn the_winners_award_tells_who_won() {
        let parts = battle(1, 15, &[(15, &[1, 3, 4])], true)
            .chain(battle(2, 9, &[(9, &[5]), (7, &[0, 2])], true)) // split between two parts
            .chain(battle(3, 13, &[(11, &[0, 2, 5])], true)) // the last part is just the end
            .chain(battle(4, 11, &[(11, &[1, 3, 4])], false)) // still on
            .chain(battle(5, 7, &[], true)) // a draw
            .chain(battle(6, 7, &[(7, &[0, 1])], true)) // both teams: can't be
            .chain(battle(7, 7, &[(7, &[99])], true)); // nobody
        let (url, asked) = site(parts.collect()).await;
        let s = ServerReplays::at(&url, Duration::ZERO);
        // However long you stayed: to the end, minutes, or longer than it lasted.
        for played in [700.0, 5.0, 200.0, 3000.0] {
            assert_eq!(s.winner(1, played).await.unwrap(), Told::Winner(1), "{played}");
        }
        let mut told = vec![];
        for n in 2..=8 {
            told.push(s.winner(n, 300.0).await.unwrap());
        }
        assert_eq!(told, [Told::Winner(2), Told::Winner(2), Told::NotYet, Told::Nothing, Told::Nothing, Told::Nothing, Told::NotYet]);
        // One the server doesn't have costs it two questions.
        assert_eq!(asked.lock().unwrap().iter().filter(|p| p.contains("0000000000000008/")).count(), 2);
    }

    #[tokio::test]
    async fn a_server_that_cant_be_asked_is_an_error() {
        let s = ServerReplays::at("http://127.0.0.1:9", Duration::ZERO);
        assert!(s.winner(1, 300.0).await.is_err());
    }

    #[test]
    fn a_broken_part_is_no_result() {
        let whole = part(&[1, 3, 4], Some(TEAMS));
        assert_eq!(awarded(&unpacked(&whole).unwrap(), &teams_of(&whole).unwrap()), [1, 1, 1]);
        for n in 0..whole.len() {
            assert!(teams_of(&whole[..n]).is_err(), "cut at {n}");
            let _ = unpacked(&whole[..n]);
        }
        for i in 0x4d2..whole.len() {
            let mut b = whole.clone();
            b[i] ^= 0x55;
            let _ = (unpacked(&b), teams_of(&b));
        }
    }
}
