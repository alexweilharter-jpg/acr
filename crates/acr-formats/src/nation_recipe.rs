//! New nations derived from an existing one (ACR's own; the original has no such feature).
//!
//! A *nation recipe* is a short text file that names a template nation of the installed
//! game and the identity of the new nation:
//!
//! ```text
//! // New Sweden (1638-1655), built from the Dutch nation.
//! ID       SWEDEN
//! NAME     Sweden
//! SUFFIX   SW
//! TEMPLATE HO
//! MENU     Schweden
//! ```
//!
//! [`derive`] reads the template's files from the [`Vfs`] and returns the files that make
//! the new nation playable, to be mounted with [`Vfs::mount_memory`]. Nothing of the
//! original data is stored in the repository: the new files are copies of the player's
//! own data in which the template's nation suffix (`(HO)`) is replaced by the new one
//! (`(SW)`). The new nation therefore shares the template's unit definitions (graphics,
//! statistics, names) and gets its own type ids, tech tree and start units:
//!
//! | file | change |
//! |---|---|
//! | `NATIONS.LST` | a line for the new nation appended to the first block (0x60e4a0) |
//! | `<ID>.NDS` | the template's nation file with the suffix replaced |
//! | `TEXT\NATIONS.TXT` | the menu entry, inserted before `#NEUTRAL` |
//! | `AI\AI.DAT` | a row for the random map generator (its start peasant) |
//! | `Data\Start*.dat` | a copy of the template's start-unit block |
//! | `AI\<NAME>.dll` | the template's AI DLL with the suffix replaced in its strings |
//! | `TEXT\ACR_<ID>.TXT` | `<ID>.0 AI\<NAME>.dll`, the AI DLL key (`LoadAIDLL` 0x5b4a60) |
//!
//! The AI DLLs register their unit types and upgrades by full id (`RegisterUnitType(&d,
//! "EngMus(HO)")`, see docs/script-runtime.md); the suffix is always two letters in
//! brackets, so replacing it keeps every string's length and the DLL stays valid. A DLL
//! under its own path gets its own machine ([`Vfs`] path = `LoadLibrary` name), so the
//! template nation and the new one can both be computer players.

use std::fmt;

use crate::Vfs;
use crate::defs::NationList;

/// A parsed nation recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationRecipe {
    /// Nation id in `NATIONS.LST` and of the text keys (`SWEDEN`).
    pub id: String,
    /// English name in `NATIONS.LST` (one word, `Sweden`).
    pub name: String,
    /// Two-letter suffix of the new type ids (`SW` for `EngMus(SW)`).
    pub suffix: String,
    /// Suffix of the template nation (`HO`).
    pub template: String,
    /// Name shown in the nation menus (`TEXT\NATIONS.TXT`), CP1252.
    pub menu: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(msg: impl Into<String>) -> Result<T, Error> {
    Err(Error(msg.into()))
}

/// The recipes that ship with ACR.
pub const BUILT_IN: [(&str, &str); 1] = [("sweden", include_str!("../../../assets/nations/sweden.txt"))];

impl NationRecipe {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (mut id, mut name, mut suffix, mut template, mut menu) = (None, None, None, None, None);
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let value = value.trim().to_owned();
            match key.to_ascii_uppercase().as_str() {
                "ID" => id = Some(value.to_ascii_uppercase()),
                "NAME" => name = Some(value),
                "SUFFIX" => suffix = Some(value.to_ascii_uppercase()),
                "TEMPLATE" => template = Some(value.to_ascii_uppercase()),
                "MENU" => {
                    menu =
                        Some(crate::CodePage::Cp1252.encode(&value).ok_or_else(|| Error("MENU is not CP1252".into()))?)
                }
                other => return err(format!("unknown recipe key `{other}`")),
            }
        }
        let need = |v: Option<String>, k: &str| v.ok_or_else(|| Error(format!("recipe lacks `{k}`")));
        let r = NationRecipe {
            id: need(id, "ID")?,
            name: need(name, "NAME")?,
            suffix: need(suffix, "SUFFIX")?,
            template: need(template, "TEMPLATE")?,
            menu: menu.ok_or_else(|| Error("recipe lacks `MENU`".into()))?,
        };
        let word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !word(&r.id) || !word(&r.name) {
            return err("ID and NAME must be single words");
        }
        for s in [&r.suffix, &r.template] {
            if s.len() != 2 || !s.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return err(format!("suffix `{s}` must be two letters"));
            }
        }
        Ok(r)
    }

    fn old_suffix(&self) -> String {
        format!("({})", self.template)
    }

    fn new_suffix(&self) -> String {
        format!("({})", self.suffix)
    }

    /// `bytes` with every `(TEMPLATE)` replaced by `(SUFFIX)` (same length).
    pub fn rename(&self, bytes: &[u8]) -> Vec<u8> {
        replace_ci(bytes, self.old_suffix().as_bytes(), self.new_suffix().as_bytes())
    }

    /// New ids for the template's upgrades that carry no `(TEMPLATE)` suffix: upgrade ids
    /// are one namespace for all nations (`find_upgrade` takes the first), and Fight Back's
    /// nations name theirs `CEN76HO`, `CEN50HOA`. The last occurrence of the template's
    /// letters becomes the new suffix, keeping the length.
    pub fn upgrade_renames(&self, template_nds: &[u8]) -> Vec<(String, String)> {
        let def = crate::NationDef::parse(template_nds);
        let mut out: Vec<(String, String)> = Vec::new();
        for u in &def.upgrades {
            if u.id.to_ascii_uppercase().contains(&self.old_suffix()) || out.iter().any(|(o, _)| *o == u.id) {
                continue;
            }
            if let Some(p) = u.id.to_ascii_uppercase().rfind(&self.template) {
                let mut new = u.id.clone();
                new.replace_range(p..p + 2, &self.suffix);
                out.push((u.id.clone(), new));
            }
        }
        out
    }
}

/// The template's nation file for the new nation: suffixes and upgrade ids renamed. The
/// header line of an upgrade (`ID ICON #POSITION x y #LEVEL n HINT #COST ...`) keeps its
/// icon and hint: they are keys into `ICONLIST.TXT` and the texts, shared with the template.
fn rename_nds(r: &NationRecipe, data: &[u8], upgrades: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut in_upgrades = false;
    for line in split_lines(data) {
        let t = line.trim_ascii();
        if t.starts_with(b"[") {
            in_upgrades = t.eq_ignore_ascii_case(b"[UPGRADE]");
        } else if in_upgrades && line.first().is_some_and(|b| b.is_ascii_alphanumeric()) {
            let id_len = line.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(line.len());
            out.extend_from_slice(&replace_tokens(&r.rename(&line[..id_len]), upgrades));
            out.extend_from_slice(&line[id_len..]);
            continue;
        }
        out.extend_from_slice(&replace_tokens(&r.rename(line), upgrades));
    }
    out
}

/// Replaces whole whitespace-delimited tokens of a text file.
fn replace_tokens(data: &[u8], map: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i].is_ascii_whitespace() {
            out.push(data[i]);
            i += 1;
            continue;
        }
        let end = data[i..].iter().position(|b| b.is_ascii_whitespace()).map_or(data.len(), |p| i + p);
        let token = &data[i..end];
        match map.iter().find(|(o, _)| o.as_bytes() == token) {
            Some((_, n)) => out.extend_from_slice(n.as_bytes()),
            None => out.extend_from_slice(token),
        }
        i = end;
    }
    out
}

/// Replaces NUL-terminated strings of a binary that equal an old id (same lengths).
fn replace_c_strings(data: &mut [u8], map: &[(String, String)]) {
    for (old, new) in map {
        if old.len() != new.len() {
            continue;
        }
        let pat = old.as_bytes();
        let mut i = 1;
        while i + pat.len() < data.len() {
            if data[i - 1] == 0 && data[i + pat.len()] == 0 && &data[i..i + pat.len()] == pat {
                data[i..i + pat.len()].copy_from_slice(new.as_bytes());
                i += pat.len();
            }
            i += 1;
        }
    }
}

/// Replaces `from` (ASCII case-insensitive) by `to`.
fn replace_ci(data: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data.len() - i >= from.len() && data[i..i + from.len()].eq_ignore_ascii_case(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(data[i]);
            i += 1;
        }
    }
    out
}

/// Lines of a text file with their line ends kept, so edits preserve the file's style.
fn split_lines(data: &[u8]) -> Vec<&[u8]> {
    data.split_inclusive(|&b| b == b'\n').collect()
}

fn line_end(data: &[u8]) -> &'static [u8] {
    if data.windows(2).any(|w| w == b"\r\n") { b"\r\n" } else { b"\n" }
}

fn words(line: &[u8]) -> Vec<&[u8]> {
    let line = match line.windows(2).position(|w| w == b"//") {
        Some(p) => &line[..p],
        None => line,
    };
    line.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect()
}

fn int(w: &[u8]) -> Option<usize> {
    std::str::from_utf8(w).ok()?.parse().ok()
}

/// `NATIONS.LST` with the new nation appended to the first block. Returns the new file and
/// the template's nation id (`HOLAND`... as in `NATIONS.LST`) and nation file.
pub fn edit_nation_list(r: &NationRecipe, data: &[u8]) -> Result<(Vec<u8>, String, String), Error> {
    let list = NationList::parse(data);
    let first = list.blocks.first().ok_or_else(|| Error("NATIONS.LST is empty".into()))?;
    let old = r.old_suffix();
    if first
        .iter()
        .any(|e| e.id.eq_ignore_ascii_case(&r.id) || e.suffixes.iter().any(|s| s.eq_ignore_ascii_case(&r.new_suffix())))
    {
        return err(format!("nation {} already exists", r.id));
    }
    let t = first
        .iter()
        .find(|e| e.suffixes.iter().any(|s| s.eq_ignore_ascii_case(&old)))
        .ok_or_else(|| Error(format!("template nation {old} is not in NATIONS.LST")))?;
    let eol = line_end(data);
    let lines = split_lines(data);
    // The count line of the first block, then its entries (non-empty lines).
    let mut out = Vec::with_capacity(data.len() + 64);
    let mut i = 0;
    let mut count = None;
    while i < lines.len() {
        let w = words(lines[i]);
        if let [n] = &w[..]
            && let Some(n) = int(n)
        {
            count = Some((i, n));
            break;
        }
        i += 1;
    }
    let (count_line, n) = count.ok_or_else(|| Error("NATIONS.LST has no count".into()))?;
    let mut seen = 0;
    let mut insert_at = count_line + 1;
    while insert_at < lines.len() && seen < n {
        if !words(lines[insert_at]).is_empty() {
            seen += 1;
        }
        insert_at += 1;
    }
    let mut entry = format!("{} {} {}.NDS", r.id, r.name, r.id);
    if let Some((a, b)) = t.tx {
        entry.push_str(&format!(" #TX {a} {b}"));
    }
    for s in &t.suffixes {
        entry.push(' ');
        entry.push_str(&if s.eq_ignore_ascii_case(&old) { r.new_suffix() } else { s.clone() });
    }
    for (k, l) in lines.iter().enumerate() {
        if k == count_line {
            let indent = l.len() - l.trim_ascii_start().len();
            out.extend_from_slice(&l[..indent]);
            out.extend_from_slice((n + 1).to_string().as_bytes());
            out.extend_from_slice(eol);
            continue;
        }
        if k == insert_at {
            out.extend_from_slice(entry.as_bytes());
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(l);
    }
    if insert_at >= lines.len() {
        if !out.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(entry.as_bytes());
        out.extend_from_slice(eol);
    }
    Ok((out, t.id.clone(), t.file.clone()))
}

/// `TEXT\NATIONS.TXT` with the menu entry appended to the nation block (the lines before
/// the first empty line; Fight Back lists its nations after `#NEUTRAL` there, and the menu
/// shows the entries that have an `AI\AI.DAT` row).
pub fn edit_menu(r: &NationRecipe, data: &[u8]) -> Vec<u8> {
    let eol = line_end(data);
    let mut entry = format!("#{} ", r.id).into_bytes();
    entry.extend_from_slice(&r.menu);
    entry.extend_from_slice(eol);
    let mut out = Vec::with_capacity(data.len() + entry.len());
    let mut done = false;
    let mut seen = false;
    for l in split_lines(data) {
        let blank = l.trim_ascii().is_empty();
        if !done && seen && blank {
            out.extend_from_slice(&entry);
            done = true;
        }
        seen |= !blank;
        out.extend_from_slice(l);
    }
    if !done {
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(&entry);
    }
    out
}

/// `AI\AI.DAT` with a copy of the template's row (the row whose start peasant carries the
/// template suffix), renamed. Returns the file and the template's peasant id.
pub fn edit_ai_dat(r: &NationRecipe, data: &[u8]) -> Result<(Vec<u8>, String), Error> {
    let eol = line_end(data);
    let lines = split_lines(data);
    let head = lines.iter().position(|l| !words(l).is_empty()).ok_or_else(|| Error("AI.DAT is empty".into()))?;
    let n = words(lines[head]).first().and_then(|w| int(w)).ok_or_else(|| Error("AI.DAT has no count".into()))?;
    let old = r.old_suffix();
    let mut rows = Vec::new();
    for (k, l) in lines.iter().enumerate().skip(head + 1) {
        if rows.len() == n {
            break;
        }
        if !words(l).is_empty() {
            rows.push(k);
        }
    }
    let template = rows
        .iter()
        .copied()
        .find(|&k| {
            words(lines[k]).get(2).is_some_and(|p| p.len() > 4 && p[p.len() - 4..].eq_ignore_ascii_case(old.as_bytes()))
        })
        .ok_or_else(|| Error(format!("no AI.DAT row for {old}")))?;
    let peasant = String::from_utf8_lossy(words(lines[template])[2]).into_owned();
    let mut row = r.rename(lines[template].trim_ascii_end());
    // The first word names the nation.
    if let Some(w) = words(&row.clone()).first() {
        let start = row.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(0);
        row.splice(start..start + w.len(), r.id.bytes());
    }
    row.extend_from_slice(eol);
    let last = rows.last().copied().unwrap_or(head);
    let mut out = Vec::with_capacity(data.len() + row.len());
    for (k, l) in lines.iter().enumerate() {
        if k == head {
            // Fight Back's header is `17 17`: both numbers count the rows.
            let mut k = 0;
            while k < l.len() {
                let len = l[k..].iter().position(|b| !b.is_ascii_digit()).unwrap_or(l.len() - k);
                if len > 0 {
                    let digits = &l[k..k + len];
                    if int(digits) == Some(n) {
                        out.extend_from_slice((n + 1).to_string().as_bytes());
                    } else {
                        out.extend_from_slice(digits);
                    }
                    k += len;
                } else {
                    out.push(l[k]);
                    k += 1;
                }
            }
            if !l.ends_with(b"\n") {
                out.extend_from_slice(eol);
            }
        } else {
            out.extend_from_slice(l);
            if k == last {
                if !l.ends_with(b"\n") {
                    out.extend_from_slice(eol);
                }
                out.extend_from_slice(&row);
            }
        }
    }
    Ok((out, peasant))
}

/// A `Data\Start*.dat` file with a renamed copy of the block `#<peasant>` appended, or
/// `None` if the file has no such block.
pub fn edit_start_units(r: &NationRecipe, data: &[u8], peasant: &str) -> Option<Vec<u8>> {
    let lines = split_lines(data);
    let begin = lines.iter().position(|l| l.trim_ascii().strip_prefix(b"#") == Some(peasant.as_bytes()))?;
    let end = lines[begin + 1..].iter().position(|l| l.starts_with(b"#")).map_or(lines.len(), |p| begin + 1 + p);
    let eol = line_end(data);
    let mut out = data.to_vec();
    if !out.ends_with(b"\n") {
        out.extend_from_slice(eol);
    }
    for l in &lines[begin..end] {
        out.extend_from_slice(&r.rename(l));
    }
    if !out.ends_with(b"\n") {
        out.extend_from_slice(eol);
    }
    Some(out)
}

/// Everything that makes the recipe's nation playable, as files to mount over `vfs`.
pub fn derive(r: &NationRecipe, vfs: &mut Vfs) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let read = |vfs: &mut Vfs, p: &str| vfs.read(p).map_err(|e| Error(format!("{p}: {e}")));
    let mut files = Vec::new();

    let (lst, template_id, template_file) = edit_nation_list(r, &read(vfs, "NATIONS.LST")?)?;
    files.push(("NATIONS.LST".to_owned(), lst));
    let nds = read(vfs, &template_file)?;
    let upgrades = r.upgrade_renames(&nds);
    files.push((format!("{}.NDS", r.id), rename_nds(r, &nds, &upgrades)));

    if let Ok(menu) = vfs.read("TEXT\\NATIONS.TXT") {
        files.push(("TEXT\\NATIONS.TXT".to_owned(), edit_menu(r, &menu)));
    }

    if let Ok(ai) = vfs.read("AI\\AI.DAT") {
        let (ai, peasant) = edit_ai_dat(r, &ai)?;
        files.push(("AI\\AI.DAT".to_owned(), ai));
        let starts: Vec<String> = vfs
            .list()
            .map(|(p, _)| p.to_owned())
            .filter(|p| {
                let u = crate::normalize_path(p);
                u.starts_with("DATA/START") && u.ends_with(".DAT") && u.matches('/').count() == 1
            })
            .collect();
        for p in starts {
            if let Some(d) = vfs.read(&p).ok().and_then(|d| edit_start_units(r, &d, &peasant)) {
                files.push((p, d));
            }
        }
    }

    // The template's AI DLL, found like `ai_dll_for`: `TEXT\AI.TXT` key `<ID>.0`.
    let mut texts = crate::string_table::Texts::default();
    if let Ok(ai_txt) = vfs.read("TEXT\\AI.TXT") {
        texts.add(&ai_txt);
    }
    let key = format!("{template_id}.0");
    let dll_path = String::from_utf8_lossy(texts.get(&key)).trim().to_owned();
    let mut text = Vec::new();
    if dll_path != key
        && let Ok(dll) = vfs.read(&dll_path)
    {
        let path = format!("AI\\{}.dll", r.name);
        let mut dll = r.rename(&dll);
        replace_c_strings(&mut dll, &upgrades);
        files.push((path.clone(), dll));
        text.extend_from_slice(format!("{}.0 {path}\r\n", r.id).as_bytes());
    }
    if !text.is_empty() {
        files.push((format!("TEXT\\ACR_{}.TXT", r.id), text));
    }
    Ok(files)
}

impl Vfs {
    /// Derives the nations of ACR's built-in recipes whose template is installed and mounts
    /// them. Returns the problems of the recipes that could not be applied.
    pub fn mount_built_in_nations(&mut self) -> Vec<String> {
        let mut problems = Vec::new();
        for (label, text) in BUILT_IN {
            let result = NationRecipe::parse(text).and_then(|r| derive(&r, self));
            match result {
                Ok(files) => {
                    self.mount_memory(format!("<nation {label}>"), files);
                }
                Err(e) => problems.push(format!("nation {label}: {e}")),
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweden() -> NationRecipe {
        NationRecipe::parse("// test\nID Sweden\nNAME Sweden\nSUFFIX sw\nTEMPLATE HO\nMENU Schweden\n").unwrap()
    }

    #[test]
    fn parses_the_built_in_recipes() {
        for (_, text) in BUILT_IN {
            NationRecipe::parse(text).unwrap();
        }
        let r = sweden();
        assert_eq!((r.id.as_str(), r.suffix.as_str(), r.template.as_str()), ("SWEDEN", "SW", "HO"));
        assert!(NationRecipe::parse("ID X\nNAME X\nSUFFIX SWE\nTEMPLATE HO\nMENU x").is_err());
        assert!(NationRecipe::parse("ID X\nNAME X\nSUFFIX SW\nMENU x").is_err());
    }

    #[test]
    fn renames_the_suffix_only() {
        assert_eq!(sweden().rename(b"EngMus(HO)ATTACK7\0EngPik(ho) HOLAND"), b"EngMus(SW)ATTACK7\0EngPik(SW) HOLAND");
    }

    #[test]
    fn appends_to_the_first_block_of_the_nation_list() {
        let lst = b"2\r\nEN England ENG.NDS (EN) (EN)\r\nHOLAND Holland HOLAND.NDS #TX 1 2 (HO) (HO)\r\n1\r\nCO Cossacks COS.NDS (CO)\r\n";
        let (out, id, file) = edit_nation_list(&sweden(), lst).unwrap();
        assert_eq!((id.as_str(), file.as_str()), ("HOLAND", "HOLAND.NDS"));
        let list = NationList::parse(&out);
        assert_eq!(list.blocks.len(), 2);
        assert_eq!(list.blocks[0].len(), 3);
        let e = &list.blocks[0][2];
        assert_eq!((e.id.as_str(), e.file.as_str(), e.tx), ("SWEDEN", "SWEDEN.NDS", Some((1, 2))));
        assert_eq!(e.suffixes, ["(SW)", "(SW)"]);
        assert_eq!(list.blocks[1][0].id, "CO");
        assert!(edit_nation_list(&sweden(), &out).is_err(), "applied twice");
    }

    #[test]
    fn appends_the_menu_entry_to_the_nation_block() {
        let out = edit_menu(&sweden(), b"#MAY Maya\r\n#NEUTRAL Neutral\r\n#HOLAND Holland\r\n\r\n#SOSNI Pine\r\n");
        assert_eq!(out, b"#MAY Maya\r\n#NEUTRAL Neutral\r\n#HOLAND Holland\r\n#SWEDEN Schweden\r\n\r\n#SOSNI Pine\r\n");
        assert_eq!(edit_menu(&sweden(), b"#MAY Maya"), b"#MAY Maya\n#SWEDEN Schweden\n");
    }

    #[test]
    fn renames_upgrades_without_suffix() {
        let nds = b"[UPGRADE]\r\nCEN76HO CEN76MA #POSITION 2 2 #LEVEL 2 CEN76SP #COST 1 GOLD 25 #TIME 200\r\n\tSPEED ShpParom(HO) +10%\r\n\
EngMus(HO)ATTACK x #POSITION 1 1 #LEVEL 1 x #COST 1 GOLD 1 #TIME 1\r\n\tSPEED EngMus(HO) +1%\r\n[UPGRADEPLACE]\r\nCEN76HO\r\n";
        let r = sweden();
        let map = r.upgrade_renames(nds);
        assert_eq!(map, [("CEN76HO".to_owned(), "CEN76SW".to_owned())]);
        let out = String::from_utf8(rename_nds(&r, nds, &map)).unwrap();
        assert!(out.contains("\r\nCEN76SW CEN76MA") && out.ends_with("[UPGRADEPLACE]\r\nCEN76SW\r\n"));
        assert!(out.contains("\r\nEngMus(SW)ATTACK x #POSITION") && out.contains("SPEED EngMus(SW) +1%"));
        assert!(out.contains("SPEED ShpParom(SW)"));
        let mut dll = b"\0CEN76HO\0xCEN76HO\0".to_vec();
        replace_c_strings(&mut dll, &map);
        assert_eq!(dll, b"\0CEN76SW\0xCEN76HO\0");
    }

    #[test]
    fn copies_the_ai_dat_row_and_start_units() {
        let dat = b"2 2\r\nENGLAND 1 EngKre(EN) x\r\nHOLAND 1 EngKre(HO) x\r\n// end\r\n";
        let (out, peasant) = edit_ai_dat(&sweden(), dat).unwrap();
        assert_eq!(peasant, "EngKre(HO)");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "3 3\r\nENGLAND 1 EngKre(EN) x\r\nHOLAND 1 EngKre(HO) x\r\nSWEDEN 1 EngKre(SW) x\r\n// end\r\n"
        );
        let start = b"#EngKre(EN)\r\n0 0 0 0 0 0\r\n#EngKre(HO)\r\n1 2 3 4 5 6\r\n1\r\nEngKre(HO) a\r\n0 0\r\na\r\n";
        let out = edit_start_units(&sweden(), start, "EngKre(HO)").unwrap();
        assert!(out.ends_with(b"#EngKre(SW)\r\n1 2 3 4 5 6\r\n1\r\nEngKre(SW) a\r\n0 0\r\na\r\n"));
        assert!(edit_start_units(&sweden(), start, "Nope(HO)").is_none());
    }

    /// Derives the built-in nations from real game data
    /// (`ACR_GAME_DIR=... cargo test -p acr-formats -- --ignored derives_from_game_data`).
    #[test]
    #[ignore]
    fn derives_from_game_data() {
        let dir = std::env::var("ACR_GAME_DIR").expect("ACR_GAME_DIR");
        let mut vfs = Vfs::open_game_dir(std::path::Path::new(&dir)).unwrap();
        for (label, text) in BUILT_IN {
            let r = NationRecipe::parse(text).unwrap();
            let files = derive(&r, &mut vfs).unwrap();
            for (p, d) in &files {
                eprintln!("{label}: {p} ({} bytes)", d.len());
            }
            let get = |p: &str| files.iter().find(|(q, _)| q.eq_ignore_ascii_case(p)).map(|(_, d)| d.clone());
            let lst = NationList::parse(&get("NATIONS.LST").unwrap());
            assert!(lst.files().iter().any(|f| f.eq_ignore_ascii_case(&format!("{}.NDS", r.id))));
            let nds = crate::NationDef::parse(&get(&format!("{}.NDS", r.id)).unwrap());
            assert!(!nds.members.is_empty());
            assert!(nds.members.iter().all(|m| !m.id.contains(&r.old_suffix())));
            assert!(get(&format!("AI\\{}.dll", r.name)).is_some(), "AI DLL");
            assert!(get("AI\\AI.DAT").is_some() && get("TEXT\\NATIONS.TXT").is_some());
        }
    }
}
