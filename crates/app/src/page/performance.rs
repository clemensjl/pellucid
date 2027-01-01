//! Speicher des Haupt-Renderers. Ein Prozess kann mehrere Seiten enthalten,
//! Frames einer Seite wiederum können in anderen Prozessen laufen.
use serde_json::json;
use std::{cell::Cell, collections::HashMap, rc::Rc};
use webview2_com::{GetProcessExtendedInfosCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{
    Win32::{Foundation::CloseHandle, System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2},
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    }},
    core::{BOOL, Interface, Result},
};
use crate::{browser::Browser, ipc::Reply, ui_thread};
use super::sleep;

#[derive(Clone, Copy)]
struct Renderer {
    pid: u32,
    bytes: Option<u64>,
    shared: bool,
}

fn private_bytes(pid: u32) -> Option<u64> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 { cb: size, ..Default::default() };
        let ok = GetProcessMemoryInfo(handle, &mut counters as *mut _ as *mut _, size).is_ok();
        _ = CloseHandle(handle);
        ok.then_some(counters.PrivateWorkingSetSize as u64)
    }
}

fn frames(process: &ICoreWebView2ProcessExtendedInfo, map: &mut HashMap<u32, Renderer>) -> Result<()> {
    unsafe {
        let info = process.ProcessInfo()?;
        let mut kind = COREWEBVIEW2_PROCESS_KIND_RENDERER;
        info.Kind(&mut kind)?;
        if kind != COREWEBVIEW2_PROCESS_KIND_RENDERER { return Ok(()) }
        let mut pid = 0;
        info.ProcessId(&mut pid)?;
        if pid <= 0 { return Ok(()) }
        let iter = process.AssociatedFrameInfos()?.GetIterator()?;
        let mut more = BOOL(0);
        iter.HasCurrent(&mut more)?;
        let mut ids = Vec::new();
        while more.as_bool() {
            let frame = iter.GetCurrent()?.cast::<ICoreWebView2FrameInfo2>()?;
            let mut kind = COREWEBVIEW2_FRAME_KIND_MAIN_FRAME;
            frame.FrameKind(&mut kind)?;
            if kind == COREWEBVIEW2_FRAME_KIND_MAIN_FRAME {
                let mut id = 0;
                frame.FrameId(&mut id)?;
                ids.push(id);
            }
            iter.MoveNext(&mut more)?;
        }
        if !ids.is_empty() {
            let renderer = Renderer { pid: pid as u32, bytes: private_bytes(pid as u32), shared: ids.len() > 1 };
            for id in ids { map.insert(id, renderer); }
        }
        Ok(())
    }
}

fn snapshot(b: &Browser, reply: Reply, map: &HashMap<u32, Renderer>) {
    let tabs: Vec<_> = b.tabs.iter().filter(|t| !t.internal()).map(|t| {
        let renderer = t.view.as_ref().and_then(|view| {
            let mut frame = 0;
            unsafe { view.web.cast::<ICoreWebView2_20>().ok()?.FrameId(&mut frame).ok()? };
            map.get(&frame)
        });
        let state = if t.loading { "loading" } else if t.view.is_none() { "unloaded" }
            else if t.napping { "asleep" } else if t.audible { "audio" } else { "awake" };
        json!({
            "id": t.id, "title": t.title, "host": super::host(&t.url), "state": state,
            "canSleep": !b.visible(t.id) && sleep::rests(b, t.id),
            "pid": renderer.map(|r| r.pid), "bytes": renderer.and_then(|r| r.bytes),
            "shared": renderer.is_some_and(|r| r.shared),
        })
    }).collect();
    reply.send(Ok(json!({
        "tabs": tabs, "target": sleep::plan(b).0, "awake": sleep::awake(b),
        "auto": b.settings["sleep_minutes"] != 0,
    })));
}

/// Nur auf Anfrage messen. Ältere Laufzeiten liefern weiterhin den Zustand der Tabs.
pub(super) fn status(b: &Browser, reply: Reply) {
    let Some(env) = b.env.as_ref().and_then(|e| e.cast::<ICoreWebView2Environment13>().ok()) else {
        return snapshot(b, reply, &HashMap::new())
    };
    let pending = Rc::new(Cell::new(Some(reply)));
    let timeout = pending.clone();
    ui_thread::after(3000, move |b| {
        if let Some(reply) = timeout.take() { snapshot(b, reply, &HashMap::new()) }
    });
    let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |hr, all| {
        let Some(reply) = pending.take() else { return Ok(()) };
        let mut map = HashMap::new();
        if hr.is_ok() && let Some(all) = all {
            let mut count = 0;
            unsafe {
                _ = all.Count(&mut count);
                for i in 0..count {
                    if let Ok(p) = all.GetValueAtIndex(i) { _ = frames(&p, &mut map); }
                }
            }
        }
        ui_thread::later(move |b| snapshot(b, reply, &map));
        Ok(())
    }));
    unsafe { _ = env.GetProcessExtendedInfos(&handler) }
}
