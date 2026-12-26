//! Vorschläge der Rechtschreibprüfung fürs eigene Rechtsklickmenü. WebView2 liefert sie nur über eine Schnittstelle,
//! die in `webview2-com` noch fehlt. Beschreibung: `WebView2Experimental.idl` im SDK ab 1.0.4365. Fehlt sie der Laufzeit,
//! gibt es einfach keine Vorschläge.
#![allow(non_snake_case)]
use std::cell::Cell;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuTarget;
use windows::core::{BOOL, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PWSTR, Ref, implement, interface};

use crate::view::text;

/// Mehr braucht niemand, und das Menü bleibt kurz.
const MOST: u32 = 5;

#[interface("8e38779e-0061-5a88-924e-ac096471840a")]
unsafe trait Target: IUnknown {
    unsafe fn HasSpellingError(&self, value: *mut BOOL) -> HRESULT;
    unsafe fn GetSpellCheckSuggestions(&self, handler: Ref<Handler>) -> HRESULT;
}
#[interface("ace2e623-7e76-5fa3-b601-53eda807853b")]
unsafe trait Handler: IUnknown {
    unsafe fn Invoke(&self, code: HRESULT, list: Ref<List>) -> HRESULT;
}
#[interface("8276bce2-292b-5dc8-8c3a-45546cc1f63a")]
unsafe trait List: IUnknown {
    unsafe fn Count(&self, value: *mut u32) -> HRESULT;
    unsafe fn GetValueAtIndex(&self, index: u32, value: *mut Option<Word>) -> HRESULT;
}
#[interface("59346da4-49f3-52cd-bac1-eb152c859709")]
unsafe trait Word: IUnknown {
    unsafe fn CommandId(&self, value: *mut i32) -> HRESULT;
    unsafe fn SuggestionText(&self, value: *mut PWSTR) -> HRESULT;
}

type Done = Box<dyn FnOnce(Vec<(String, i32)>)>;
#[implement(Handler)]
struct Answer(Cell<Option<Done>>);
impl Handler_Impl for Answer_Impl {
    unsafe fn Invoke(&self, code: HRESULT, list: Ref<List>) -> HRESULT {
        let Some(done) = self.0.take() else { return HRESULT(0) };
        let mut words = vec![];
        if code.is_ok() && let Some(list) = list.as_ref() {
            let mut n = 0;
            unsafe {
                _ = list.Count(&mut n);
                for i in 0..n.min(MOST) {
                    let (mut word, mut id) = (None, -1);
                    if list.GetValueAtIndex(i, &mut word).is_err() { break }
                    let Some(word) = word else { break };
                    let text = text(|p| word.SuggestionText(p).ok());
                    if word.CommandId(&mut id).is_ok() && !text.is_empty() { words.push((text, id)) }
                }
            }
        }
        done(words);
        HRESULT(0)
    }
}

/// Wahr, wenn unter der Maus ein falsch geschriebenes Wort steht. Dann kommt `done` mit den Vorschlägen und ihren Befehlen,
/// manchmal noch vor der Rückkehr.
pub fn ask(target: &ICoreWebView2ContextMenuTarget, done: impl FnOnce(Vec<(String, i32)>) + 'static) -> bool {
    let Ok(target) = target.cast::<Target>() else { return false };
    let mut wrong = BOOL(0);
    let handler: Handler = Answer(Cell::new(Some(Box::new(done)))).into();
    unsafe {
        target.HasSpellingError(&mut wrong).is_ok() && wrong.as_bool() && target.GetSpellCheckSuggestions(&handler).is_ok()
    }
}
