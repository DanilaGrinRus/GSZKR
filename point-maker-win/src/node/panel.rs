// SPDX-License-Identifier: Apache-2.0
//! What a window of the station needs: the settings in a file and the state in
//! plain lines. The window itself decides nothing.
//!
//! ```text
//! DIR/station.conf       listen = lan
//!                        hours = 2-7      # night only
//! ```
use super::*;
use std::fmt::Write as _;

const FILE: &str = "station.conf";
const KEYS: [&str; 9] = ["prove", "listen", "every", "depth", "hours", "traffic", "node", "card", "segment"];

/// Everything a station can be told.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Orders {
    pub wish: device::Wish,
    pub listen: String,
    pub settings: station::Settings,
}
fn listen(text: &str) -> Result<()> {
    let known = ["lan", "local", "internet"].contains(&text) || text.parse::<std::net::SocketAddr>().is_ok();
    ensure!(known, "listen: lan, local, internet or ADDRESS:PORT");
    Ok(())
}
/// Pairs in the order of the file. Later ones win, an empty value is the default.
fn pairs(text: &str) -> Result<Vec<(String, String)>> {
    let mut all = vec![];
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once('=').with_context(|| format!("{FILE}, line {}: KEY = VALUE", n + 1))?;
        let (k, v) = (k.trim(), v.trim());
        ensure!(KEYS.contains(&k), "{FILE}, line {}: unknown setting {k}", n + 1);
        all.retain(|(o, _)| o != k);
        if !v.is_empty() {
            all.push((k.to_string(), v.to_string()));
        }
    }
    Ok(all)
}
fn orders(pairs: &[(String, String)]) -> Result<Orders> {
    let mut o = Orders { wish: device::Wish::default(), listen: "local".into(), settings: station::Settings::parse(&[])? };
    let mut more = vec![];
    for (k, v) in pairs {
        match k.as_str() {
            "prove" => o.wish.mode = device::Wish::mode(v).context("prove: auto, cuda or cpu")?,
            "listen" => {
                listen(v)?;
                o.listen.clone_from(v);
            }
            "card" | "segment" => {
                o.wish.set(&format!("{k}={v}"))?;
            }
            _ => more.push(format!("{k}={v}")),
        }
    }
    o.settings = station::Settings::parse(&more)?;
    Ok(o)
}
fn saved(dir: &Path) -> Result<Vec<(String, String)>> {
    match read(&dir.join(FILE), 1 << 16) {
        Ok(raw) => pairs(std::str::from_utf8(&raw).context(FILE)?),
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => Ok(vec![]),
        Err(e) => Err(e),
    }
}
pub(super) fn load(dir: &Path) -> Result<Orders> {
    orders(&saved(dir)?)
}
/// `settings DIR key=value...`: checks them together and writes the file.
pub(super) fn set(dir: &Path, changes: &[String]) -> Result<()> {
    let mut all = saved(dir)?;
    for c in changes {
        ensure!(!c.contains(['\n', '\r', '#']), "one setting on a line");
        for (k, v) in pairs(c)?.into_iter().chain(c.strip_suffix('=').map(|k| (k.to_string(), String::new()))) {
            all.retain(|(o, _)| *o != k);
            if !v.is_empty() {
                all.push((k, v));
            }
        }
    }
    orders(&all)?;
    let mut text = String::from("# Settings of the point station. docs/STATION.md explains them.\n");
    for (k, v) in &all {
        writeln!(text, "{k} = {v}")?;
    }
    fs::create_dir_all(dir)?;
    // The folder keeps the old file until the new one is whole.
    let new = dir.join(".station.conf.new");
    save(&new, text.as_bytes())?;
    fs::rename(new, dir.join(FILE))?;
    Ok(())
}

/// `device try lines`: only what the window shows, not every event.
pub(crate) static LINES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) fn line(name: &str, v: &Value) {
    let say = |head: &str, keys: &[&str]| println!("{head}\t{}", keys.iter().map(|k| text(&v[*k])).collect::<Vec<_>>().join("\t"));
    match name {
        "prover_ready" => println!("ready\t{}\t{}\t{}\t{}", text(&v["on"]), text(&v["program"]), v["took_ms"].as_u64().unwrap_or(0).div_ceil(1000), text(&v["hours_for_a_day_about"])),
        "prover_failed" => say("failed", &["program", "reason"]),
        "no_card" => say("none", &["message_ru", "message", "reason"]),
        _ => {}
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.replace(['\t', '\n', '\r'], " "),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
/// One cell after another; the quotes are those of `journal`.
fn cells(line: &str) -> Vec<String> {
    let (mut all, mut one, mut quoted) = (vec![], String::new(), false);
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                one.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => all.push(std::mem::take(&mut one)),
            c => one.push(c),
        }
    }
    all.push(one);
    all
}
/// `NAME<tab>VALUE` lines, and `row` with the last extensions, the newest first.
fn lines(dir: &Path) -> String {
    let mut out = String::new();
    let mut put = |k: &str, v: String| {
        if !v.is_empty() {
            let _ = writeln!(out, "{k}\t{v}");
        }
    };
    put("start", u8::from(dir.join("start/rangeproofs.dump").is_file()).to_string());
    match saved(dir) {
        Ok(all) => all.iter().for_each(|(k, v)| put(k, v.clone())),
        Err(e) => put("settings_error", format!("{e:#}").replace(['\t', '\n'], " ")),
    }
    if let Some(v) = read(&dir.join("status.json"), 1 << 20).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok()) {
        for k in ["state", "height", "block_time", "tip", "goal", "error", "retry_seconds", "written"] {
            put(k, text(&v[k]));
        }
        put("address", text(&v["listen"]));
        let on = &v["proves_on"];
        for k in ["device", "card", "program", "risc0", "segment", "reason"] {
            put(&format!("on_{k}"), text(&on[k]));
        }
        if let (Some(h), Some(e)) = (v["height"].as_u64(), v["every"].as_u64()) {
            put("next", (h + e).to_string());
        }
    }
    if let Ok(raw) = read(&dir.join("logs/results.csv"), 64 << 20) {
        for l in String::from_utf8_lossy(&raw).lines().skip(1).collect::<Vec<_>>().iter().rev().take(5) {
            let c = cells(l);
            if c.len() == 19 {
                put("row", [&c[0], &c[1], &c[2], &c[4], &c[5], &c[10], &c[18]].map(|s| s.replace('\t', " ")).join("\t"));
            }
        }
    }
    out
}
pub(super) fn show(dir: &Path) {
    print!("{}", lines(dir));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(t: &str) -> Vec<String> {
        t.split_whitespace().map(String::from).collect()
    }
    #[test]
    fn settings_are_kept_changed_and_checked_together() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("station");
        assert_eq!(load(&d).unwrap().listen, "local", "nothing is open before somebody says so");
        set(&d, &words("listen=lan hours=2-7 segment=19")).unwrap();
        set(&d, &words("listen=internet hours= prove=cuda")).unwrap();
        let o = load(&d).unwrap();
        assert_eq!((o.listen.as_str(), o.wish.mode, o.wish.segment), ("internet", device::Mode::Cuda, Some(19)));
        assert_eq!(o.settings, station::Settings::parse(&[]).unwrap());
        let before = fs::read(d.join(FILE)).unwrap();
        for bad in ["listen=everywhere", "hours=25-1", "every=1", "segment=30", "colour=red", "prove=magic", "listen"] {
            assert!(set(&d, &words(bad)).is_err(), "{bad}");
        }
        assert!(set(&d, &["listen=lan\nevery=60".into()]).is_err());
        assert_eq!(fs::read(d.join(FILE)).unwrap(), before);
        fs::write(d.join(FILE), "# by hand\n listen = 192.0.2.1:3429   # here\n\nevery=720\nevery = 1440\n").unwrap();
        assert_eq!(load(&d).unwrap().listen, "192.0.2.1:3429");
        fs::write(d.join(FILE), "listen lan").unwrap();
        assert!(load(&d).unwrap_err().to_string().contains("line 1") && lines(&d).contains("settings_error\t"));
    }
    #[test]
    fn the_window_gets_plain_lines() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(lines(t.path()), "start\t0\n");
        fs::create_dir(t.path().join("logs")).unwrap();
        let v = json!({"state":"failed","height":10,"every":5,"error":"a\tb\nc","proves_on":{"device":"cuda","card":"RTX","segment":19}});
        fs::write(t.path().join("status.json"), v.to_string()).unwrap();
        let row = |to: u32, why: &str| format!("2026-12-29 10:00:00,1,{to},9,ok,1.5,1,2,3,4,\"RTX \"\"x\"\"\",\"a/r0vm\",19,1,2,3,4,5,\"{why}\"\n");
        let all: String = (0..7).map(|i| row(i, "no, really")).collect();
        fs::write(t.path().join("logs/results.csv"), format!("head\n{all}half a li")).unwrap();
        let out = lines(t.path());
        assert!(out.contains("error\ta b c\n") && out.contains("next\t15\n") && out.contains("on_segment\t19\n"));
        let rows: Vec<_> = out.lines().filter(|l| l.starts_with("row\t")).collect();
        assert_eq!(rows.len(), 4, "five last lines, one of them is torn");
        assert_eq!(rows[0], "row\t2026-12-29 10:00:00\t1\t6\tok\t1.5\tRTX \"x\"\tno, really");
    }
}
