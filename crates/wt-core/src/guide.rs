//! WarDevOps' MapTactic (<https://wardevops.github.io>): a fan site with in-game
//! pictures of each position on the ground maps. They are its owner's (all rights
//! reserved), so nothing is copied from it: the dashboard links to the map's page,
//! and the desktop app shows that page, whole and untouched, in a window of its own.

pub const SITE: &str = "https://wardevops.github.io/";

/// A page of that site, written plainly enough to hand to a window or a browser.
pub fn is_page(url: &str) -> bool {
    url.starts_with(SITE) && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_that_sites_pages() {
        assert!(is_page("https://wardevops.github.io/"));
        assert!(is_page("https://wardevops.github.io/maps/sinai/?team=red"));
        assert!(!is_page("https://wardevops.github.io.example.com/"));
        assert!(!is_page("http://wardevops.github.io/maps/sinai/"));
        assert!(!is_page("https://example.com/https://wardevops.github.io/"));
        assert!(!is_page("https://wardevops.github.io/ \" --flag"));
    }
}
