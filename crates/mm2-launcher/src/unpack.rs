//! Reads player-made downloads (`.zip` and `.rar`) in memory. Only the
//! files asked for are unpacked, nothing in one is ever run, and both how
//! many bytes come out and how many files there are is capped, so a
//! damaged or hostile archive can't fill the disk or memory. Names come
//! back as the last part of their path: the caller picks the folder.

use std::io::{Cursor, Read};

/// The most one download may unpack to (the largest seen are far less).
const MOST_BYTES: u64 = 512 << 20;
/// The most files one may list.
const MOST_FILES: usize = 20_000;

/// A file out of an archive: its name without folders, and its bytes.
#[derive(Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub data: Vec<u8>,
}

/// Whether this launcher can open a download at `url`, by its ending.
pub fn can_open(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.ends_with(".zip") || u.ends_with(".rar")
}

/// A safe plain file name from an archive's path, or `None`.
pub fn plain_name(path: &str) -> Option<String> {
    let n = path.rsplit(['/', '\\']).next()?.trim();
    let bad = n.is_empty() || n == "." || n == ".." || n.contains([':', '|', '\t', '*', '?', '"', '<', '>']) || n.chars().any(char::is_control);
    (!bad).then(|| n.to_string())
}

/// The files in the archive `bytes` whose plain name `want` takes.
pub fn files(bytes: &[u8], want: impl Fn(&str) -> bool) -> Result<Vec<File>, String> {
    files_up_to(bytes, want, MOST_BYTES)
}

/// Like [`files`], for a download that may be the bare file itself
/// (`file` is its name). Says why when nothing in it is wanted.
pub fn open(bytes: &[u8], file: &str, want: impl Fn(&str) -> bool) -> Result<Vec<File>, String> {
    let packed = bytes.starts_with(b"PK") || bytes.starts_with(b"Rar!");
    if let Some(name) = plain_name(file).filter(|n| !packed && want(n)) {
        if bytes.trim_ascii_start().starts_with(b"<") {
            return Err("the site sent a web page instead of the file".into());
        }
        return Ok(vec![File { name, data: bytes.to_vec() }]);
    }
    let ends = |n: &str, l: &[&str]| n.rsplit_once('.').is_some_and(|(_, e)| l.iter().any(|x| e.eq_ignore_ascii_case(x)));
    if !packed && ends(file, &["jpg", "jpeg", "gif", "png", "bmp"]) {
        return Err("only a picture was uploaded for it".into());
    }
    if !packed && ends(file, &["pak", "dxt", "dds"]) {
        return Err(OTHER_GAME.into());
    }
    let other = std::cell::Cell::new(false);
    let found = files(bytes, |n| {
        if ends(n, &["pak", "dxt"]) {
            other.set(true);
        }
        want(n)
    })?;
    if found.is_empty() && other.get() {
        return Err(OTHER_GAME.into());
    }
    Ok(found)
}

fn files_up_to(bytes: &[u8], want: impl Fn(&str) -> bool, most: u64) -> Result<Vec<File>, String> {
    if bytes.starts_with(b"PK") {
        zip(bytes, want, most)
    } else if bytes.starts_with(b"Rar!") {
        rar(bytes, want, most)
    } else {
        Err("the site didn't send a .zip or .rar (it may have been taken down)".into())
    }
}

const OTHER_GAME: &str = "it's for MX vs. ATV Unleashed, not Motocross Madness 2";
const TOO_BIG: &str = "it unpacks to far more than it should, so it was left alone";

fn zip(bytes: &[u8], want: impl Fn(&str) -> bool, most: u64) -> Result<Vec<File>, String> {
    let broken = |e: zip::result::ZipError| format!("the zip is broken: {e}");
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
    if z.len() > MOST_FILES {
        return Err(TOO_BIG.into());
    }
    let mut left = most;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(broken)?;
        let Some(name) = f.enclosed_name().and_then(|p| plain_name(&p.to_string_lossy())) else { continue };
        if f.is_dir() || !want(&name) {
            continue;
        }
        // The size a zip claims can lie: count what really comes out.
        let mut data = Vec::new();
        f.take(left + 1).read_to_end(&mut data).map_err(|e| format!("couldn't unpack {name}: {e}"))?;
        if data.len() as u64 > left {
            return Err(TOO_BIG.into());
        }
        left -= data.len() as u64;
        out.push(File { name, data });
    }
    Ok(out)
}

fn rar(bytes: &[u8], want: impl Fn(&str) -> bool, most: u64) -> Result<Vec<File>, String> {
    let options = rars::ArchiveReadOptions::new()
        .with_max_header_count(MOST_FILES as u64)
        .with_max_member_output_bytes(most)
        .with_max_total_output_bytes(most)
        .with_rar50_dictionary_size_limit(256 << 20);
    let broken = |e: rars::Error| match e.kind() {
        rars::ErrorKind::ResourceLimit => TOO_BIG.to_string(),
        _ => format!("the .rar couldn't be unpacked: {e}"),
    };
    let a = rars::ArchiveReader::read_with_options(bytes, options).map_err(broken)?;
    let picked: Vec<(usize, String)> = a
        .members()
        .enumerate()
        .filter(|(_, m)| !m.meta.is_directory && !m.meta.is_redirection)
        .filter_map(|(i, m)| Some((i, plain_name(&String::from_utf8_lossy(&m.meta.name))?)))
        .filter(|(_, n)| want(n))
        .collect();
    let at: Vec<usize> = picked.iter().map(|p| p.0).collect();
    let data = a.read_members_at_with_options(&at, options).map_err(broken)?;
    Ok(picked.into_iter().zip(data).filter_map(|((_, name), d)| Some(File { name, data: d? })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// A RAR 4 archive of one stored file, put together by hand.
    fn rar_of(name: &str, data: &[u8]) -> Vec<u8> {
        fn crc(b: &[u8]) -> u32 {
            !b.iter().fold(!0u32, |c, &x| (0..8).fold(c ^ x as u32, |c, _| if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }))
        }
        let block = |body: Vec<u8>| [&(crc(&body) as u16).to_le_bytes()[..], &body].concat();
        let mut out = b"Rar!\x1a\x07\x00".to_vec();
        out.extend(block(vec![0x73, 0, 0, 13, 0, 0, 0, 0, 0, 0, 0]));
        let n = data.len() as u32;
        let mut h = vec![0x74, 0x00, 0x80];
        h.extend((32 + name.len() as u16).to_le_bytes());
        h.extend(n.to_le_bytes());
        h.extend(n.to_le_bytes());
        h.push(2);
        h.extend(crc(data).to_le_bytes());
        h.extend([0, 0, 0x21, 0x28, 20, 0x30]);
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0x20, 0, 0, 0]);
        h.extend(name.as_bytes());
        out.extend(block(h));
        out.extend(data);
        out.extend(block(vec![0x7b, 0, 0x40, 7, 0]));
        out
    }

    #[test]
    fn opens_zips_and_rars() {
        let z = files(&zip_of(&[("a/B.env", b"one"), ("run.exe", b"no")]), |n| n.ends_with(".env")).unwrap();
        assert_eq!(z, [File { name: "B.env".into(), data: b"one".to_vec() }]);
        let r = rar_of("dir\\T.env", b"track");
        assert_eq!(files(&r, |n| n.ends_with(".env")).unwrap(), [File { name: "T.env".into(), data: b"track".to_vec() }]);
        assert!(files(&r, |n| n.ends_with(".tga")).unwrap().is_empty());
        assert!(files(b"<html>gone</html>", |_| true).is_err());
    }

    #[test]
    fn says_why_nothing_was_taken() {
        let tga = |n: &str| n.ends_with(".tga");
        assert_eq!(open(b"\0\0\x02", "a.tga", tga).unwrap()[0].name, "a.tga");
        assert!(open(b"<!DOCTYPE html>", "a.tga", tga).is_err());
        assert!(open(b"\xff\xd8", "a.jpg", tga).unwrap_err().contains("picture"));
        assert!(open(&zip_of(&[("$x.PAK", b"1")]), "a.zip", tga).unwrap_err().contains("Unleashed"));
        assert_eq!(open(b"DDS ", "a.dds.dxt", tga).unwrap_err(), OTHER_GAME);
        assert!(open(&zip_of(&[("x.txt", b"1")]), "a.zip", tga).unwrap().is_empty());
    }

    #[test]
    fn stops_at_the_cap() {
        let big = vec![0u8; 4096];
        for a in [zip_of(&[("x.env", &big)]), rar_of("x.env", &big)] {
            assert!(files_up_to(&a, |_| true, 4096).is_ok());
            assert_eq!(files_up_to(&a, |_| true, 4095).unwrap_err(), TOO_BIG);
        }
    }

    #[test]
    fn names_lose_their_folders() {
        assert_eq!(plain_name("../../etc/x.env").as_deref(), Some("x.env"));
        assert_eq!(plain_name("C:\\GAME\\x.env").as_deref(), Some("x.env"));
        for bad in ["..", "a/..", "a/", "x:y.env", "a|b.env", "a\nb.env"] {
            assert_eq!(plain_name(bad), None, "{bad}");
        }
    }
}
