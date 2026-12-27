// Eine Seite fragt selbst: alert, confirm, prompt, beforeunload oder eine Anmeldung per HTTP. Schließt nur mit einer Antwort.
import { add } from '../i18n.js';
import { el } from './dom.js';

add({
  'dlg.alert': '{who} teilt mit', 'dlg.confirm': '{who} fragt', 'dlg.prompt': '{who} fragt', 'dlg.none': 'Diese Seite', 'dlg.unclear': 'Ein eingebetteter Inhalt',
  'dlg.resend': 'Formular noch einmal senden?', 'dlg.resend_text': 'Zum Neuladen muss das Formular noch einmal an {who} gehen. Eine Bestellung oder Zahlung könnte dann doppelt ankommen.', 'dlg.again': 'Noch einmal senden',
  'dlg.leave': 'Seite verlassen?', 'dlg.leave_text': 'Was du auf {who} eingegeben hast, ist vielleicht noch nicht gespeichert.', 'dlg.stay': 'Hier bleiben', 'dlg.go': 'Verlassen',
  'dlg.login': 'Bei {who} anmelden', 'dlg.login_open': 'Die Verbindung ist nicht verschlüsselt. Andere im selben Netz könnten dein Passwort mitlesen.', 'dlg.login_other': 'Angefragt auf {page}. Dein Passwort geht aber an {who}.',
  'dlg.wrong': 'Das hat nicht gestimmt. Versuch es noch einmal.', 'dlg.user': 'Benutzername', 'dlg.password': 'Passwort', 'dlg.sign': 'Anmelden',
  'dlg.ok': 'OK', 'dlg.cancel': 'Abbrechen', 'dlg.answer': 'Deine Antwort', 'dlg.quiet': 'Diese Website nicht mehr fragen lassen',
}, {
  'dlg.alert': '{who} says', 'dlg.confirm': '{who} says', 'dlg.prompt': '{who} says', 'dlg.none': 'This page', 'dlg.unclear': 'Embedded content',
  'dlg.resend': 'Resend this form?', 'dlg.resend_text': 'To reload this page, the form has to be sent to {who} again. An order or payment could go through twice.', 'dlg.again': 'Resend',
  'dlg.leave': 'Leave page?', 'dlg.leave_text': 'Changes you made on {who} may not be saved.', 'dlg.stay': 'Stay', 'dlg.go': 'Leave',
  'dlg.login': 'Sign in to {who}', 'dlg.login_open': 'Your connection isn’t encrypted. Others on the same network could read your password.', 'dlg.login_other': 'Requested on {page}, but your password will be sent to {who}.',
  'dlg.wrong': 'Wrong username or password. Try again.', 'dlg.user': 'Username', 'dlg.password': 'Password', 'dlg.sign': 'Sign in',
  'dlg.ok': 'OK', 'dlg.cancel': 'Cancel', 'dlg.answer': 'Your answer', 'dlg.quiet': 'Don’t let this site ask again',
});

/** So lange gelten Tasten nicht: Wer gerade tippt, soll nichts bestätigen, was er noch nicht gesehen hat. */
const CALM = 350;
export function render(root, { id, ask }, ctx) {
  const { t } = ctx, what = ask.what, who = ask.who || t(ask.unclear ? 'dlg.unclear' : 'dlg.none');
  const since = performance.now();
  let done = false;
  const send = (ok) => {
    if (done || performance.now() - since < CALM) return;
    done = true;
    ctx.call('page.dialog_answer', { request: id, ok, text: field?.value, user: user?.value, password: pass?.value, quiet: !!quiet?.checked });
  };
  const input = (label, props) => { const i = el('input', { class: 'b-input', spellcheck: 'false', autocomplete: 'off', 'aria-label': label, ...props }); return i; };
  const user = what === 'login' && input(t('dlg.user'), { id: 'd-user', type: 'text' });
  const pass = what === 'login' && input(t('dlg.password'), { id: 'd-pass', type: 'password' });
  const field = what === 'prompt' && input(t('dlg.answer'), { type: 'text' });
  if (field) field.value = ask.preset;
  const quiet = ask.again && el('input', { type: 'checkbox' });
  const again = what === 'resend';
  const yes = el('button', { class: again ? 'o-btn' : 'o-btn main', text: t({ leave: 'dlg.go', login: 'dlg.sign', resend: 'dlg.again' }[what] ?? 'dlg.ok') });
  const no = what !== 'alert' && el('button', { type: 'button', class: again ? 'o-btn main' : 'o-btn', text: t(what === 'leave' ? 'dlg.stay' : 'dlg.cancel'), onclick: () => send(false) });
  const safe = what === 'leave' || what === 'resend'; // Nein ist hier der sichere Weg.
  const text = safe ? t(`dlg.${what}_text`, { who }) : what === 'login' ? '' : ask.message;
  const note = (s, cls = '') => el('p', { class: `o-note ${cls}`, text: s });
  const form = el('form', { class: 'o-pad d-box', role: 'alertdialog', 'aria-labelledby': 'd-title', 'aria-describedby': text && 'd-text', onsubmit: (e) => { e.preventDefault(); send(true); } },
    el('h2', { class: 'o-title', id: 'd-title', text: t(`dlg.${what}`, { who }) }),
    text && el('p', { class: 'd-text', id: 'd-text', tabindex: '-1', text }),
    user && ask.page && note(t('dlg.login_other', { page: ask.page, who })),
    user && ask.open && note(t('dlg.login_open')),
    user && ask.wrong && el('p', { class: 'o-note d-wrong', role: 'alert', text: t('dlg.wrong') }),
    user && el('label', { class: 'b-label', for: 'd-user', text: t('dlg.user') }), user,
    pass && el('label', { class: 'b-label', for: 'd-pass', text: t('dlg.password') }), pass,
    field,
    quiet && el('label', { class: 'p-check' }, quiet, el('span', { text: t('dlg.quiet') })),
    el('div', { class: 'o-row o-end d-act' }, no, yes));
  form.onkeydown = (e) => {
    if (e.key === 'Enter' && performance.now() - since < CALM) e.preventDefault();
    if (e.key !== 'Escape') return;
    // Esc ist die Antwort Nein, bei einem Hinweis heißt es gelesen.
    e.preventDefault();
    e.stopPropagation();
    send(what === 'alert');
  };
  root.replaceChildren(form);
  (user || field || (safe ? no : yes)).focus();
  field?.select?.();
  return {};
}
