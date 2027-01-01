//! Virtual Dirt (formerly MCM Factory), the archive of what MM2's players
//! made from 2003 on: tracks, skins, objects and tricks.
//!
//! Each category is one web page with a row for every download, and a row
//! leads to the download's own page, which links its file. A category is
//! read once and kept while the launcher is open, then shown a page at a
//! time and searched here, so the site is asked as little as possible.
//!
//! The Motocross Madness 2 categories also hold things that can't go in
//! the game: files for MX vs. ATV Unleashed, pictures alone, and entries
//! whose file is gone. `tools/virtualdirt/skip.txt` names the ones found
//! so (`tools/virtualdirt/survey.py`), and they aren't listed.
//!
//! The tricks' files are all gone from the site. The Internet Archive kept
//! some, which `tools/virtualdirt/tricks.txt` names
//! (`tools/virtualdirt/tricks.py`): only those are listed, and come from
//! there.

use crate::tracks::{page_text, unescape, Ask, Kind, Listing, Site, Track};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

const HOME: &str = "https://virtualdirt.com";
/// How many a page of ours shows.
const PER_PAGE: usize = 40;

pub const SITE: Site = Site {
    name: "Virtual Dirt",
    home: "https://virtualdirt.com/",
    kinds: &[
        Kind { label: "Nationals", category: "tracks/national", folder: "NATIONAL" },
        Kind { label: "Supercross", category: "tracks/supercross", folder: "SX" },
        // Freestyle tracks are ridden in the Stunt Quarry.
        Kind { label: "Freestyle", category: "tracks/freestyle", folder: "QUARRIES" },
        Kind { label: "Bike graphics", category: "skins/bike", folder: "BIKES" },
        Kind { label: "Rider skins", category: "skins/rider", folder: "RIDERS" },
        Kind { label: "Objects", category: "objects/general", folder: crate::objects::FOLDER },
        Kind { label: "Tricks", category: "tricks/general", folder: crate::tricks::FOLDER },
    ],
    list,
};

/// Whether `url` is a download's page here, not its file.
pub fn is_page(url: &str) -> bool {
    url.strip_prefix(HOME).is_some_and(|u| u.starts_with("/download/"))
}

/// The address of the file a download's page links.
pub fn file_link(page: &str) -> Result<String, String> {
    read_link(&page_text(page, SITE.name)?).ok_or("the site lists it, but there's no file to download".into())
}

fn read_link(html: &str) -> Option<String> {
    let end = html.find("class=\"vdl-download\"")?;
    let tag = &html[html[..end].rfind("<a ")?..end];
    let link = unescape(tag.split_once("href=\"")?.1.split_once('"')?.0).replace(' ', "%20");
    link.starts_with("https://").then_some(link)
}

/// The tricks the Internet Archive has, by their entry's name, and where.
fn saved_tricks() -> &'static HashMap<&'static str, String> {
    static SAVED: LazyLock<HashMap<&str, String>> = LazyLock::new(|| {
        include_str!("../../../tools/virtualdirt/tricks.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut w = l.split_whitespace();
                let (slug, when, address) = (w.next()?, w.next()?, w.next()?);
                // `id_` asks for the file as it was saved, unchanged.
                Some((slug, format!("https://web.archive.org/web/{when}id_/{address}")))
            })
            .collect()
    });
    &SAVED
}

fn skipped() -> &'static HashSet<&'static str> {
    static SKIP: LazyLock<HashSet<&str>> =
        LazyLock::new(|| include_str!("../../../tools/virtualdirt/skip.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_whitespace().next()).collect());
    &SKIP
}

/// A category's rows: each a link, its maker, date and downloads. They
/// come most downloaded first.
fn read_rows(kind: &Kind, html: &str) -> Vec<Track> {
    let start = format!("<td><a href=\"/download/mcm2/{}/", kind.category);
    html.split("<tr>")
        .filter_map(|row| {
            let (slug, rest) = row.split_once(&start)?.1.split_once('"')?;
            if slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) {
                return None;
            }
            let (name, rest) = rest.strip_prefix('>')?.split_once("</a>")?;
            let mut cells = rest.split("<td>").skip(1).map(|c| text(c.split("</td>").next().unwrap_or_default()));
            let name = text(name);
            let mirror = if kind.folder == crate::tricks::FOLDER { Some(saved_tricks().get(slug)?.clone()) } else { None };
            Some(Track {
                name: if name.is_empty() { slug.to_string() } else { name },
                author: cells.next().unwrap_or_default(),
                url: format!("{HOME}/download/mcm2/{}/{slug}", kind.category),
                picture: None,
                folder: kind.folder,
                mirror,
                sha256: None,
                laps: 0,
                size: 0,
                starter: false,
            })
        })
        .filter(|t| !skipped().contains(&t.url[HOME.len() + "/download/mcm2/".len()..]))
        .collect()
}

/// A cell's words on one line.
fn text(s: &str) -> String {
    unescape(s).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A whole category, asked for once.
fn category(k: usize) -> Result<Arc<Vec<Track>>, String> {
    static KEPT: Mutex<Option<HashMap<usize, Arc<Vec<Track>>>>> = Mutex::new(None);
    if let Some(l) = KEPT.lock().unwrap().as_ref().and_then(|m| m.get(&k)) {
        return Ok(l.clone());
    }
    let kind = &SITE.kinds[k];
    let rows = Arc::new(read_rows(kind, &page_text(&format!("{HOME}/download/mcm2/{}", kind.category), SITE.name)?));
    if rows.is_empty() {
        return Err(format!("{}'s page has changed, so its list couldn't be read", SITE.name));
    }
    KEPT.lock().unwrap().get_or_insert_default().insert(k, rows.clone());
    Ok(rows)
}

fn list(_: &'static Site, ask: Ask, page: u32) -> Result<Listing, String> {
    let found: Vec<Track> = match ask {
        Ask::Kind(k) => category(k)?.to_vec(),
        Ask::Search(words) => {
            let mut all = Vec::new();
            for k in 0..SITE.kinds.len() {
                all.extend(matching(&category(k)?, &words));
            }
            all
        }
    };
    Ok(a_page(&found, page))
}

/// Those whose name and maker have every one of `words`.
fn matching(all: &[Track], words: &str) -> Vec<Track> {
    let words: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_string).collect();
    all.iter()
        .filter(|t| {
            let of = format!("{} {}", t.name, t.author).to_lowercase();
            words.iter().all(|w| of.contains(w))
        })
        .cloned()
        .collect()
}

fn a_page(all: &[Track], page: u32) -> Listing {
    let from = (page.max(1) as usize - 1).saturating_mul(PER_PAGE);
    Listing { tracks: all.iter().skip(from).take(PER_PAGE).cloned().collect(), pages: all.len().div_ceil(PER_PAGE).max(1) as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: &str = "<tbody>\n<tr>\n<td><a href=\"/download/mcm2/tracks/national/namur-gp-2004-1062\">Namur  GP &amp; 2004</a></td>\n<td>BPh_Designs</td>\n<td>2004-09-09</td>\n<td>3,960</td>\n</tr>
        <tr>\n<td><a href=\"/download/mcm2/tracks/national/lost-cargo-188\">Lost Cargo</a></td>\n<td>VMX_101</td>\n<td>2004-01-22</td>\n<td>3,526</td>\n</tr>
        <tr>\n<td><a href=\"/download/mcm2/tracks/national/../../x\">Odd</a></td>\n<td>a</td>\n</tr></tbody>";

    #[test]
    fn reads_a_category() {
        let l = read_rows(&SITE.kinds[0], ROWS);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].name.as_str(), l[0].author.as_str(), l[0].folder), ("Namur GP & 2004", "BPh_Designs", "NATIONAL"));
        assert_eq!(l[0].url, "https://virtualdirt.com/download/mcm2/tracks/national/namur-gp-2004-1062");
        assert!(is_page(&l[0].url) && l[0].can_add());
        assert_eq!(matching(&l, "vmx lost").len(), 1);
        assert!(read_rows(&SITE.kinds[1], ROWS).is_empty());
        // Only the tricks with a saved copy are listed.
        let tricks = ROWS.replace("tracks/national", "tricks/general").replace("lost-cargo-188", "renner-whip-2");
        let l = read_rows(&SITE.kinds[6], &tricks);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].mirror.as_deref(), Some("https://web.archive.org/web/20240613082229id_/https://virtualdirt.com/uploads/tricks/renner_whip.trx"));
        let l = read_rows(&SITE.kinds[0], ROWS);
        let many = vec![l[0].clone(); PER_PAGE + 1];
        assert_eq!((a_page(&many, 1).tracks.len(), a_page(&many, 2).tracks.len(), a_page(&many, 2).pages), (PER_PAGE, 1, 2));
    }

    #[test]
    fn finds_the_file_on_a_page() {
        let page = "<a href=\"/upload\">x</a> <a href=\"https://files.example/a/Lost Cargo.zip\" class=\"vdl-download\"><i></i>";
        assert_eq!(read_link(page).as_deref(), Some("https://files.example/a/Lost%20Cargo.zip"));
        assert_eq!(read_link(&page.replace("https:", "http:")), None);
        assert_eq!(read_link("<a href=\"#report\">"), None);
    }

    #[test]
    fn skips_name_real_categories() {
        assert!(!skipped().is_empty());
        for s in skipped() {
            assert!(SITE.kinds.iter().any(|k| s.starts_with(&format!("{}/", k.category))), "{s}");
        }
    }

    /// Adds the first few of every kind; run with `--ignored` when online.
    #[test]
    #[ignore]
    fn live_virtualdirt() {
        let game = std::env::temp_dir().join(format!("mm2-vd-live-{}", std::process::id()));
        std::fs::create_dir_all(game.join("RES")).unwrap();
        std::fs::write(game.join("RES/BIKE.RES"), b"x").unwrap();
        for (i, k) in SITE.kinds.iter().enumerate() {
            let all = category(i).unwrap();
            println!("{}: {}", k.label, all.len());
            for t in all.iter().step_by((all.len() / 5).max(1)).take(5) {
                match crate::tracks::try_out(t, &game) {
                    Ok(f) => println!("  {} -> {f:?}", t.name),
                    Err(e) => println!("  {} FAILED {e}", t.name),
                }
            }
        }
        std::fs::remove_dir_all(&game).unwrap();
    }
}
