//! Tab-Gruppen: anlegen, einklappen, weglegen, zurückholen. Die Reihenfolge der Tabs hält `tidy` in Ordnung.
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant, SystemTime}};

use crate::{ai_bridge, browser::{Browser, START, Tab}, icons, ipc::Reply, mini, page, pdf, split};

/// Namen der Farben, die Werte dazu stehen in `ui/tokens.css`.
const COLORS: [&str; 8] = ["blue", "teal", "green", "amber", "red", "pink", "violet", "gray"];
/// So lange nach dem Einklappen bleiben die Seiten noch wach.
const DOZE: Duration = Duration::from_secs(30);
const LONGEST: usize = 60;

pub struct Group { pub id: u32, name: String, color: String, pub collapsed: bool, since: Instant }

/// Eine weggelegte Gruppe. Die Tabs stehen nur noch als Adresse und Titel da, wie in der Sitzung.
struct Aside { id: u32, name: String, color: String, time: u64, tabs: Vec<Value> }

#[derive(Default)]
pub struct Groups {
    pub list: Vec<Group>,
    aside: Vec<Aside>,
    /// Zuletzt gelöschte weggelegte Gruppe mit ihrem Platz, für „Rückgängig“.
    dropped: Option<(usize, Aside)>,
    last: u32,
    /// Kennung des zuletzt Geschlossenen, siehe `Closed`.
    shut: u32,
}

/// Was beim Schließen verschwindet und wieder geöffnet werden kann: ein Tab oder eine ganze Gruppe.
pub struct Closed { id: u32, time: u64, tabs: Vec<Value>, at: usize, group: Option<(u32, String, String)>, whole: bool }
impl Closed {
    /// Adresse und Titel der Tabs.
    pub fn pages(&self) -> impl Iterator<Item = (&str, &str)> { self.tabs.iter().map(page_of) }
    pub fn icons(&self) -> impl Iterator<Item = String> { self.tabs.iter().map(icons::saved) }
    /// Kennung, wenn hier eine ganze Gruppe zuging.
    pub fn whole(&self) -> Option<u32> { self.group.as_ref().filter(|_| self.whole).map(|g| g.0) }
    pub fn label(&self) -> Label { self.group.as_ref().map_or_else(Label::default, |g| Label { name: g.1.clone(), color: g.2.clone() }) }
}
/// Name und Farbe einer Gruppe, ohne Gruppe leer.
#[derive(Default, Clone)]
pub struct Label { pub name: String, pub color: String }

fn page_of(tab: &Value) -> (&str, &str) { (tab["url"].as_str().unwrap_or(START), tab["title"].as_str().unwrap_or_default()) }

fn color(name: &str) -> Option<&'static str> { COLORS.into_iter().find(|c| *c == name) }
fn name(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect() }
fn now() -> u64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

impl Groups {
    fn find(&mut self, id: u32) -> Option<&mut Group> { self.list.iter_mut().find(|g| g.id == id) }
    pub fn collapsed(&self, id: u32) -> bool { id != 0 && self.list.iter().any(|g| g.id == id && g.collapsed) }
    /// Eingeklappt, und das schon lange genug, um die Seiten schlafen zu legen.
    pub fn dozes(&self, id: u32) -> bool { id != 0 && self.list.iter().any(|g| g.id == id && g.collapsed && g.since.elapsed() >= DOZE) }
    fn add(&mut self, name: String, color: String, collapsed: bool) -> u32 {
        self.last += 1;
        self.list.push(Group { id: self.last, name, color, collapsed, since: Instant::now() });
        self.last
    }
    fn free_color(&self) -> String {
        let used = |c: &&str| self.list.iter().filter(|g| g.color == **c).count();
        COLORS.into_iter().min_by_key(used).unwrap_or("blue").into()
    }
    /// Kennung, Name und Farbe der offenen Gruppen.
    pub fn names(&self) -> Vec<(u32, String, String)> { self.list.iter().map(|g| (g.id, g.name.clone(), g.color.clone())).collect() }
    /// Für die Oberfläche.
    pub fn json(&self) -> Value { json!(self.list.iter().map(|g| json!({"id": g.id, "name": g.name, "color": g.color, "collapsed": g.collapsed})).collect::<Vec<_>>()) }
    pub fn aside_json(&self) -> Value { json!(self.aside.iter().map(|a| json!({"id": a.id, "name": a.name, "color": a.color, "time": a.time, "count": a.tabs.len(), "title": a.tabs.first().map_or("", |t| t["title"].as_str().unwrap_or_default())})).collect::<Vec<_>>()) }

    /// Für die Sitzung. Tabs nennen ihre Gruppe mit der Stelle in dieser Liste, Kennungen gelten nur bis zum Beenden.
    pub fn session(&self) -> Value { json!(self.list.iter().map(|g| json!({"name": g.name, "color": g.color, "collapsed": g.collapsed})).collect::<Vec<_>>()) }
    pub fn session_aside(&self) -> Value { json!(self.aside.iter().map(|a| json!({"name": a.name, "color": a.color, "time": a.time, "tabs": a.tabs})).collect::<Vec<_>>()) }
    pub fn label(&self, id: u32) -> Label { self.list.iter().find(|g| g.id == id).map_or_else(Label::default, |g| Label { name: g.name.clone(), color: g.color.clone() }) }
    /// Alle Tabs in weggelegten Gruppen: Kennung und Zeichen der Gruppe, Stelle darin, Adresse, Titel.
    pub fn aside_pages(&self) -> impl Iterator<Item = (u32, Label, usize, &str, &str)> {
        self.aside.iter().flat_map(|a| a.tabs.iter().enumerate().map(|(i, t)| { let (url, title) = page_of(t); (a.id, Label { name: a.name.clone(), color: a.color.clone() }, i, url, title) }))
    }
    pub fn icons(&self) -> impl Iterator<Item = String> { self.aside.iter().flat_map(|a| a.tabs.iter().map(icons::saved)) }
    pub fn place(&self, id: u32) -> Option<usize> { self.list.iter().position(|g| g.id == id) }

    /// Liest die Gruppen einer Sitzung und gibt ihre neuen Kennungen in derselben Reihenfolge. Fehlt alles, wie in Vorabversionen, bleibt es leer.
    pub fn restore(&mut self, session: &Value) -> Vec<u32> {
        session["groups"].as_array().into_iter().flatten().map(|g| self.add(name(g["name"].as_str().unwrap_or_default()), color(g["color"].as_str().unwrap_or_default()).unwrap_or("gray").into(), g["collapsed"] == true)).collect()
    }
    pub fn restore_aside(&mut self, session: &Value) {
        for a in session["aside"].as_array().into_iter().flatten() {
            let tabs = a["tabs"].as_array().cloned().unwrap_or_default();
            if tabs.is_empty() { continue }
            self.last += 1;
            self.aside.push(Aside {
                id: self.last, name: name(a["name"].as_str().unwrap_or_default()), color: color(a["color"].as_str().unwrap_or_default()).unwrap_or("gray").into(),
                time: a["time"].as_u64().unwrap_or(0), tabs,
            });
        }
    }
}

/// Reihenfolge der Leiste: erst Angeheftete, jede Gruppe an einem Stück, dort wo ihr erster Tab steht.
fn order(tabs: &[(u32, bool, u32)]) -> Vec<u32> {
    let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
    for (id, _, g) in tabs.iter().filter(|t| !t.1 && t.2 != 0) { groups.entry(*g).or_default().push(*id) }
    let mut out: Vec<u32> = tabs.iter().filter(|t| t.1).map(|t| t.0).collect();
    for (id, _, g) in tabs.iter().filter(|t| !t.1) {
        if *g == 0 { out.push(*id) } else if let Some(all) = groups.remove(g) { out.extend(all) }
    }
    out
}

/// Nach jeder Änderung an Tabs oder Gruppen. Leere Gruppen verschwinden, Angeheftete gehören zu keiner.
pub fn tidy(b: &mut Browser) {
    let known: HashSet<u32> = b.groups.list.iter().map(|g| g.id).collect();
    for t in &mut b.tabs { if t.pinned || !known.contains(&t.group) { t.group = 0 } }
    let used: HashSet<u32> = b.tabs.iter().map(|t| t.group).collect();
    b.groups.list.retain(|g| used.contains(&g.id));
    let now: Vec<_> = b.tabs.iter().map(|t| (t.id, t.pinned, t.group)).collect();
    let mut want = order(&now);
    split::tidy(b, &mut want);
    if want.iter().eq(now.iter().map(|t| &t.0)) { return }
    let at: HashMap<u32, usize> = want.into_iter().enumerate().map(|(i, id)| (id, i)).collect();
    b.tabs.sort_by_key(|t| at.get(&t.id).copied().unwrap_or(usize::MAX));
}

pub fn record(t: &Tab) -> Value {
    let url = t.goal();
    // Titel und Symbol eines leeren Fensters stammen von der Website, die es geöffnet hat, nicht von seinem Ziel.
    let (title, favicon) = if url == t.url { (t.title.as_str(), t.favicon.as_str()) } else { ("", "") };
    json!({"url": url, "title": title, "favicon": favicon, "pinned": t.pinned})
}

/// Setzt aufgehobene Tabs wieder in die Leiste. Laden tun sie erst, wenn man sie ansieht.
fn revive(b: &mut Browser, tabs: &[Value], at: usize, group: u32) -> Vec<u32> {
    let mut ids = vec![];
    for (i, t) in tabs.iter().enumerate() {
        let id = b.restore_tab(t, group);
        if let Some(tab) = b.tabs.pop() { let to = (at + i).min(b.tabs.len()); b.tabs.insert(to, tab) }
        ids.push(id);
    }
    split::restore(b, &ids, tabs);
    ids
}

fn members(b: &Browser, group: u32) -> Vec<u32> { b.tabs.iter().filter(|t| group != 0 && t.group == group).map(|t| t.id).collect() }

/// Wohin, wenn diese Tabs verschwinden: zum zuletzt benutzten, den man in der Leiste sieht. Sonst auf eine neue Startseite.
fn step_aside(b: &mut Browser, from: &[u32]) {
    if !from.contains(&b.active) { return }
    let next = b.tabs.iter().filter(|t| !from.contains(&t.id) && !b.groups.collapsed(t.group)).max_by_key(|t| t.last_used).map(|t| t.id);
    match next { Some(id) => b.select(id), None => { b.open(START, None, false); } }
}

/// Schließt mehrere auf einmal, mit einer einzigen Meldung an die Oberfläche.
fn close_all(b: &mut Browser, ids: &[u32]) {
    step_aside(b, ids);
    for id in ids {
        mini::forget(b, *id);
        let Some(i) = b.tabs.iter().position(|t| t.id == *id) else { continue };
        let gone = b.tabs.remove(i);
        page::closing(b, *id, gone.view);
        ai_bridge::closed(b, *id);
    }
    tidy(b);
    split::refresh(b);
    b.arrange();
    b.changed();
}

/// Merkt sich einen einzelnen Tab, bevor er zugeht.
pub fn closing(b: &mut Browser, tab: &Tab, at: usize) {
    let group = b.groups.list.iter().find(|g| g.id == tab.group).map(|g| (g.id, g.name.clone(), g.color.clone()));
    shut(b, vec![record(tab)], at, group, false);
}

fn shut(b: &mut Browser, tabs: Vec<Value>, at: usize, group: Option<(u32, String, String)>, whole: bool) {
    b.groups.shut += 1;
    b.closed.push(Closed { id: b.groups.shut, time: now(), tabs, at, group, whole });
}
/// So viele zeigt die Liste „Kürzlich geschlossen“.
const RECENT: usize = 25;
/// Kürzlich geschlossen, das Neueste zuerst.
pub fn closed(b: &Browser) -> Value {
    b.closed.iter().rev().filter(|c| !c.tabs.is_empty()).take(RECENT).map(|c| {
        let label = c.label();
        json!({"id": c.id, "time": c.time, "url": c.tabs[0]["url"], "title": c.tabs[0]["title"], "favicon": c.tabs[0]["favicon"], "count": c.tabs.len(), "whole": c.whole, "name": label.name, "color": label.color})
    }).collect()
}
/// Öffnet genau diesen Eintrag wieder.
pub fn reopen_entry(b: &mut Browser, id: u32) {
    if let Some(i) = b.closed.iter().position(|c| c.id == id) { restore_closed(b, i, None) }
}
/// Mit dem Verlauf verschwindet auch, was seither zuging (ms seit 1970).
pub fn forget_closed(b: &mut Browser, since: u64) {
    b.closed.retain(|c| c.time < since);
    b.changed();
    // Gleich, nicht erst in zwei Sekunden: Ein eben geschlossener Tab soll auch nicht in der Sitzung bleiben.
    b.save_now();
}

/// „Tab wieder öffnen“, mit `group` genau diese geschlossene Gruppe.
pub fn reopen(b: &mut Browser, group: Option<u32>) {
    let i = match group {
        Some(id) => b.closed.iter().rposition(|c| c.whole && c.group.as_ref().is_some_and(|g| g.0 == id)),
        None => b.closed.len().checked_sub(1),
    };
    if let Some(i) = i { restore_closed(b, i, None) }
}
/// Holt den zuletzt geschlossenen Tab mit dieser Adresse. Ging er mit seiner Gruppe zu, kommt sie ganz zurück und er nach vorn.
pub fn reopen_page(b: &mut Browser, url: &str) {
    if let Some(i) = b.closed.iter().rposition(|c| c.pages().any(|p| p.0 == url)) { restore_closed(b, i, Some(url)) }
}
fn restore_closed(b: &mut Browser, i: usize, url: Option<&str>) {
    let c = b.closed.remove(i);
    let front = url.and_then(|url| c.pages().position(|p| p.0 == url)).unwrap_or(0);
    let group = c.group.map_or(0, |(id, name, color)| {
        if b.groups.list.iter().any(|g| g.id == id) { return id }
        // Der letzte Tab einer Gruppe bringt sie wieder mit. Liegt sie beiseite, gäbe es sie sonst doppelt.
        if b.groups.aside.iter().any(|a| a.id == id) { return 0 }
        b.groups.list.push(Group { id, name, color, collapsed: false, since: Instant::now() });
        id
    });
    let ids = revive(b, &c.tabs, c.at, group);
    tidy(b);
    if let Some(id) = ids.get(front) { b.select(*id) }
}

fn collapse(b: &mut Browser, id: u32, on: bool) {
    let Some(g) = b.groups.find(id) else { return };
    if std::mem::replace(&mut g.collapsed, on) == on { return }
    g.since = Instant::now();
    // Der offene Tab ginge sonst mit unter.
    if on { step_aside(b, &members(b, id)) }
}
/// Ein Tab kommt nach vorn: Seine Gruppe klappt auf, damit man ihn sieht.
pub fn show(b: &mut Browser, tab: u32) {
    if let Some(g) = b.tab(tab).map(|t| t.group) { collapse(b, g, false) }
}

/// Verschiebt Tabs an diese Stelle, gezählt ohne sie selbst.
pub fn shift(b: &mut Browser, ids: &[u32], index: usize) {
    let (moved, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut b.tabs).into_iter().partition(|t| ids.contains(&t.id));
    let mut to = index.min(rest.len());
    // Nie mitten in eine fremde Gruppe.
    let group = moved.first().map_or(0, |t| t.group);
    while to > 0 && to < rest.len() && rest[to].group != 0 && rest[to].group != group && rest[to - 1].group == rest[to].group { to += 1 }
    rest.splice(to..to, moved);
    b.tabs = rest;
    tidy(b);
}

/// Gruppe einer neuen Stelle, wenn niemand eine nennt: Zwischen zwei Tabs derselben gehört man dazu, am Rand der eigenen bleibt man.
pub fn group_at(b: &Browser, ids: &[u32], index: usize) -> u32 {
    let rest: Vec<u32> = b.tabs.iter().filter(|t| !ids.contains(&t.id)).map(|t| t.group).collect();
    let (left, right) = (index.checked_sub(1).and_then(|i| rest.get(i)).copied().unwrap_or(0), rest.get(index).copied().unwrap_or(0));
    let own = ids.first().and_then(|id| b.tab(*id)).map_or(0, |t| t.group);
    if left == right || own == left { left } else if own == right { right } else { 0 }
}

pub fn command(b: &mut Browser, cmd: &str, args: &Value, reply: Reply) {
    let id = args["id"].as_u64().unwrap_or(0) as u32;
    let tabs: Vec<u32> = args["tabs"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|v| v as u32).filter(|id| b.tab(*id).is_some()).collect();
    let tabs = split::whole(b, &tabs);
    match cmd {
        "group.new" => {
            let Some(first) = tabs.first().copied() else { return reply.send(Err("err.tab_gone".into())) };
            let color = args["color"].as_str().and_then(color).map_or_else(|| b.groups.free_color(), Into::into);
            let id = b.groups.add(name(args["name"].as_str().unwrap_or_default()), color, false);
            join(b, &tabs, id);
            // Dort, wo der erste stand. Kommt er aus einer anderen Gruppe, dann hinter ihr.
            let at = b.tabs.iter().filter(|t| !tabs.contains(&t.id) || t.id == first).position(|t| t.id == first).unwrap_or(0);
            shift(b, &tabs, at);
            b.changed();
            return reply.send(Ok(json!(id)));
        }
        "group.add" => {
            if b.groups.find(id).is_none() { return reply.send(Err("err.group_gone".into())) }
            // Angehängt wird hinten.
            let end = b.tabs.iter().filter(|t| !tabs.contains(&t.id)).take_while(|t| t.group != id).count() + b.tabs.iter().filter(|t| t.group == id && !tabs.contains(&t.id)).count();
            join(b, &tabs, id);
            shift(b, &tabs, end);
            if b.groups.collapsed(id) { step_aside(b, &tabs) }
            b.changed();
        }
        "group.set" => {
            if let Some(g) = b.groups.find(id) {
                if let Some(text) = args["name"].as_str() { g.name = name(text) }
                if let Some(c) = args["color"].as_str().and_then(color) { g.color = c.into() }
            }
            if let Some(on) = args["collapsed"].as_bool() { collapse(b, id, on) }
            b.changed();
        }
        "group.move" => {
            let ids = members(b, id);
            shift(b, &ids, args["index"].as_u64().unwrap_or(0) as usize);
            b.changed();
        }
        "group.ungroup" => {
            for t in b.tabs.iter_mut().filter(|t| t.group == id) { t.group = 0 }
            tidy(b);
            b.changed();
        }
        "group.close" | "group.aside" => {
            let ids = members(b, id);
            let aside = cmd == "group.aside";
            pdf::before(b, ids, Box::new(move |b| put_away(b, id, aside)));
        }
        "group.back" => {
            let Some(i) = b.groups.aside.iter().position(|a| a.id == id) else { return reply.ok() };
            let a = b.groups.aside.remove(i);
            b.groups.list.push(Group { id: a.id, name: a.name, color: a.color, collapsed: false, since: Instant::now() });
            let ids = revive(b, &a.tabs, b.tabs.len(), a.id);
            tidy(b);
            if let Some(id) = ids.get(args["at"].as_u64().unwrap_or(0) as usize).or(ids.first()) { b.select(*id) }
        }
        "group.forget" => {
            let Some(i) = b.groups.aside.iter().position(|a| a.id == id) else { return reply.ok() };
            b.groups.dropped = Some((i, b.groups.aside.remove(i)));
            b.changed();
        }
        "group.keep" => {
            if let Some((i, a)) = b.groups.dropped.take_if(|(_, a)| a.id == id) { let i = i.min(b.groups.aside.len()); b.groups.aside.insert(i, a) }
            b.changed();
        }
        _ => return reply.send(Err(format!("{cmd} gibt es nicht"))),
    }
    reply.ok();
}

/// Schließt eine Gruppe oder legt sie weg.
fn put_away(b: &mut Browser, id: u32, aside: bool) {
    let ids = members(b, id);
    let (Some(g), Some(at)) = (b.groups.list.iter().find(|g| g.id == id), b.tabs.iter().position(|t| t.group == id)) else { return };
    let mut tabs: Vec<Value> = b.tabs.iter().filter(|t| t.group == id).map(record).collect();
    split::mark(b, &ids, &mut tabs);
    let (name, color) = (g.name.clone(), g.color.clone());
    if !aside { shut(b, tabs, at, Some((id, name, color)), true) }
    else { b.groups.aside.insert(0, Aside { id, name, color, time: now(), tabs }) }
    close_all(b, &ids);
}

fn join(b: &mut Browser, tabs: &[u32], group: u32) {
    for t in b.tabs.iter_mut().filter(|t| tabs.contains(&t.id)) { (t.group, t.pinned) = (group, false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_stay_together_behind_the_pinned() {
        // Ein Link aus einem angehefteten Tab stand in 0.2 zwischen den Angehefteten.
        assert_eq!(order(&[(1, true, 0), (2, false, 0), (3, true, 0)]), [1, 3, 2]);
        assert_eq!(order(&[(1, false, 7), (2, false, 0), (3, false, 7), (4, false, 8), (5, false, 7)]), [1, 3, 5, 2, 4]);
        assert_eq!(order(&[(1, false, 7), (2, true, 7)]), [2, 1]);
        assert!(order(&[]).is_empty());
    }
    #[test]
    fn sessions_with_and_without_groups() {
        let mut old = Groups::default();
        assert!(old.restore(&json!({"tabs": [], "active": 0})).is_empty());
        old.restore_aside(&Value::Null);
        assert_eq!((old.json(), old.aside_json()), (json!([]), json!([])));

        let saved = json!({"groups": [{"name": "Schule", "color": "teal", "collapsed": true}, {"name": "  a \n b ", "color": "url(x)"}],
            "aside": [{"name": "Privat", "color": "red", "time": 5, "tabs": [{"url": "https://a.example/", "title": "A"}]}, {"name": "leer", "tabs": []}]});
        let mut g = Groups::default();
        assert_eq!(g.restore(&saved), [1, 2]);
        g.restore_aside(&saved);
        assert_eq!(g.session(), json!([{"name": "Schule", "color": "teal", "collapsed": true}, {"name": "a b", "color": "gray", "collapsed": false}]));
        assert_eq!(g.session_aside(), json!([{"name": "Privat", "color": "red", "time": 5, "tabs": [{"url": "https://a.example/", "title": "A"}]}]));
        assert_eq!(g.free_color(), "blue");
    }
}
