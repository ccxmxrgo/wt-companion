//! Work out who is on which team using only the kill feed.
//!
//! Every kill/damage event links two players on opposite teams. We keep a
//! union-find with parity: each player has a root and a parity bit relative to
//! it. "You" and your listed friends anchor team 0 (friendly). Anyone connected
//! to an anchor through a chain of kills gets a definite side.

use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct TeamGraph {
    idx: HashMap<String, usize>,
    parent: Vec<usize>,
    parity: Vec<u8>, // parity relative to parent
    rank: Vec<u8>,
    anchors: Vec<usize>,
    conflicts: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    Friendly,
    Enemy,
    Unknown,
}

impl TeamGraph {
    pub fn new() -> Self {
        Self::default()
    }

    fn id(&mut self, name: &str) -> usize {
        if let Some(&i) = self.idx.get(name) {
            return i;
        }
        let i = self.parent.len();
        self.idx.insert(name.to_string(), i);
        self.parent.push(i);
        self.parity.push(0);
        self.rank.push(0);
        i
    }

    /// Returns (root, parity of x relative to root).
    fn find(&mut self, x: usize) -> (usize, u8) {
        let p = self.parent[x];
        if p == x {
            return (x, 0);
        }
        let (root, pp) = self.find(p);
        self.parent[x] = root;
        self.parity[x] ^= pp;
        (root, self.parity[x])
    }

    /// Record that `a` and `b` are on different teams.
    pub fn opposed(&mut self, a: &str, b: &str) {
        if a == b {
            return;
        }
        let (ia, ib) = (self.id(a), self.id(b));
        let (ra, pa) = self.find(ia);
        let (rb, pb) = self.find(ib);
        if ra == rb {
            if pa == pb {
                // Contradiction: a teamkill or a mis-parse. Ignore it.
                self.conflicts += 1;
            }
            return;
        }
        // Attach the smaller tree so that parity(a) != parity(b).
        let rel = pa ^ pb ^ 1;
        if self.rank[ra] < self.rank[rb] {
            self.parent[ra] = rb;
            self.parity[ra] = rel;
        } else {
            self.parent[rb] = ra;
            self.parity[rb] = rel;
            if self.rank[ra] == self.rank[rb] {
                self.rank[ra] += 1;
            }
        }
    }

    /// Mark a player as definitely on your team.
    pub fn anchor(&mut self, name: &str) {
        let i = self.id(name);
        if !self.anchors.contains(&i) {
            self.anchors.push(i);
        }
    }

    /// Replace the anchor set (you + friends). Called every tick so a nickname
    /// or friend list changed mid-battle takes effect immediately.
    pub fn set_anchors<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        self.anchors.clear();
        for n in names {
            self.anchor(n);
        }
    }

    pub fn touch(&mut self, name: &str) {
        self.id(name);
    }

    pub fn team_of(&mut self, name: &str) -> Team {
        let Some(&i) = self.idx.get(name) else { return Team::Unknown };
        let (r, p) = self.find(i);
        for a in self.anchors.clone() {
            let (ra, pa) = self.find(a);
            if ra == r {
                return if pa == p { Team::Friendly } else { Team::Enemy };
            }
        }
        Team::Unknown
    }

    pub fn players(&self) -> Vec<String> {
        self.idx.keys().cloned().collect()
    }

    pub fn conflicts(&self) -> usize {
        self.conflicts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propagates_through_chains() {
        let mut g = TeamGraph::new();
        g.anchor("me");
        g.opposed("me", "e1"); // I killed e1
        g.opposed("e1", "f1"); // e1 killed f1 -> f1 is friendly
        g.opposed("f2", "e2"); // disconnected pair
        assert_eq!(g.team_of("me"), Team::Friendly);
        assert_eq!(g.team_of("e1"), Team::Enemy);
        assert_eq!(g.team_of("f1"), Team::Friendly);
        assert_eq!(g.team_of("e2"), Team::Unknown);
        g.opposed("f1", "e2"); // now connected
        assert_eq!(g.team_of("e2"), Team::Enemy);
        assert_eq!(g.team_of("f2"), Team::Friendly);
    }

    #[test]
    fn anchors_can_change_mid_battle() {
        let mut g = TeamGraph::new();
        g.set_anchors(["\u{0}me"]); // battle started before the nickname was set
        g.opposed("Carlos", "Jim");
        assert_eq!(g.team_of("Jim"), Team::Unknown);
        g.set_anchors(["Carlos"]);
        assert_eq!(g.team_of("Carlos"), Team::Friendly);
        assert_eq!(g.team_of("Jim"), Team::Enemy);
    }

    #[test]
    fn ignores_contradictions() {
        let mut g = TeamGraph::new();
        g.anchor("me");
        g.opposed("me", "a");
        g.opposed("a", "b");
        g.opposed("me", "b"); // contradiction (teamkill)
        assert_eq!(g.conflicts(), 1);
        assert_eq!(g.team_of("b"), Team::Friendly);
    }
}
