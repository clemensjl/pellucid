// Läuft nur in der Variante KI, in einer eigenen Welt neben der Seite. Die Seite sieht davon nichts:
// weder `__pl` noch die Meldefunktion `pellucidSelection`.
(() => {
  if (globalThis.__pl || window.top !== window) return;
  const stop = new AbortController();
  const listen = (type, f) => window.addEventListener(type, f, { capture: true, passive: type === 'scroll', signal: stop.signal });
  const pl = (globalThis.__pl = { off: () => { stop.abort(); delete globalThis.__pl; }, listen, gone: stop.signal });

  // Elemente nur über die Prototypen lesen: `<input name="action">` überdeckt sonst `form.action`.
  const getter = (P, k) => { const f = Object.getOwnPropertyDescriptor(P, k).get; return (o) => f.call(o); };
  const attr = (e, k) => Element.prototype.getAttribute.call(e, k) ?? '';
  const type = getter(HTMLInputElement.prototype, 'type');
  Object.assign(pl, { getter, attr, type });

  // Passwörter, Zahlungsdaten und Einmalcodes. `words` ist die Beschriftung, falls bekannt.
  const NAMES = /pass(wor[dt]|code|phrase)|pwd|kennwort|mot.?de.?passe|contrase|wachtwoord|\b(pin|tan|otp|2fa|mfa|totp|cvc2?|cvv2?|csc|iban)\b|(card|karten|kreditkarten|cc).?(number|nummer|num|nr|no\b)|kreditkart|credit.?card|debit.?card|prüfziffer|pruefziffer|(security|sicherheits|verification|bestätigungs|bestaetigungs|einmal|auth\w*|login|sms|one.?time).?(code|pass)|card.?(exp|holder|cvc)|cc.?(exp|cvc|csc)|seed.?phrase|private.?key/i;
  const once = new WeakSet();
  pl.secret = (e, words = '') => {
    if (!(e instanceof HTMLInputElement || e instanceof HTMLTextAreaElement || e instanceof HTMLSelectElement)) return NAMES.test(words) && e.isContentEditable === true;
    // Wer einmal Passwortfeld war, bleibt es, auch wenn die Seite den Text sichtbar schaltet.
    if (e instanceof HTMLInputElement && type(e) === 'password') once.add(e);
    if (once.has(e)) return true;
    if (/\bcc-|one-time-code|-password/i.test(attr(e, 'autocomplete'))) return true;
    const text = [attr(e, 'name'), attr(e, 'id'), attr(e, 'placeholder'), attr(e, 'aria-label'), attr(e, 'title'), words].join(' ').replace(/([a-z])([A-Z])/g, '$1 $2').replace(/_/g, ' ');
    if (NAMES.test(text)) return true;
    // Einzelne Kästchen und kurze Zahlenfelder namens "Code" sind Einmalcodes.
    const max = Number(attr(e, 'maxlength')) || 99;
    return (max === 1 && e instanceof HTMLInputElement) || (max <= 8 && /\bcode\b/i.test(text) && !/post|zip|promo|gutschein|rabatt|coupon|voucher|discount|länder|country/i.test(text));
  };

  pl.active = () => { let a = document.activeElement; while (a?.shadowRoot?.activeElement) a = a.shadowRoot.activeElement; return a; };

  // Wächter für Klicks der KI, `page.js` stellt ihn scharf. Früh angemeldet, damit er vor den Zuhörern der Seite drankommt.
  for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'keydown', 'beforeinput']) listen(t, (e) => pl.watch?.(e));

  let last = '', timer = 0, at = null;
  const read = () => {
    const a = pl.active();
    if ((a instanceof HTMLInputElement && /^(text|search|url|email|tel)$/.test(type(a))) || a instanceof HTMLTextAreaElement) {
      const { selectionStart: from, selectionEnd: to, value } = a;
      if (from === to || pl.secret(a)) return null;
      const r = a.getBoundingClientRect();
      return { node: a, from, to, text: value.slice(from, to), editable: !a.readOnly && !a.disabled, x: at?.x ?? r.left, y: at?.y ?? r.bottom };
    }
    const s = getSelection();
    if (!s.rangeCount || s.isCollapsed) return null;
    const range = s.getRangeAt(0), r = range.getBoundingClientRect();
    const box = range.commonAncestorContainer.nodeType === 1 ? range.commonAncestorContainer : range.commonAncestorContainer.parentElement;
    return { node: box, range: range.cloneRange(), text: s.toString(), editable: box?.isContentEditable === true, x: r.left, y: r.bottom };
  };
  const tell = (s) => {
    const text = s && s.text.trim().length > 1 ? s.text.slice(0, 20000) : '';
    if (text === last) return;
    last = text;
    pl.sel = text ? s : null;
    globalThis.pellucidSelection?.(JSON.stringify({ text, editable: !!text && s.editable, x: text ? s.x : 0, y: text ? s.y : 0 }));
  };
  const soon = (point) => { clearTimeout(timer); timer = setTimeout(() => { at = point; tell(read()); }, 180); };
  // Nur echte Eingaben des Nutzers, eine Seite kann keine Markierung melden.
  listen('pointerup', (e) => e.isTrusted && soon({ x: e.clientX, y: e.clientY }));
  listen('keyup', (e) => e.isTrusted && (last || e.shiftKey || e.key === 'Shift' || (e.ctrlKey && e.key === 'a')) && soon(null));
  listen('scroll', () => { if (last) { const keep = pl.sel; tell(null); pl.sel = keep; } });
})();
