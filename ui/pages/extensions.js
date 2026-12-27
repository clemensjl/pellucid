// Seite „Erweiterungen“: Übersicht, Rechte, Updates, eigene Erweiterung laden.
import settings from './settings.css' with { type: 'css' };
import sheet from './extensions.css' with { type: 'css' };
import { h, icon, busy, toast, flush, ask, toggle, style } from './kit.js';
import { state as line } from './rows.js';
import { rightRows, problem } from '../extensions-words.js';
style(settings);
style(sheet);

const STORE = 'https://chromewebstore.google.com/';
const list = (r) => h('ul.pg-ext-rights', {}, rightRows(r));
const group = (name, ...rows) => h('section.pg-group', {}, h('h2', {}, name), h('div', {}, rows));
const face = (e) => h('span.pg-ext-face', { 'aria-hidden': 'true' }, e.icon ? h('img', { src: e.icon, alt: '' }) : icon('puzzle'));

export function render(root, ctx) {
  const { call, t, state } = ctx, brand = state.brand;
  root.classList.add('pg-doc');
  const opened = new Set();
  let hold = false; // Die Laufzeit kennt sie erst nach dem nächsten Start.
  const store = (main) => h(`button.pg-btn${main ? '.main' : ''}`, { onclick: () => ctx.go(STORE) }, t('ext.store'));
  const head = h('header.pg-head', {}, h('h1', {}, t('ext.title')), h('div.pg-head-act'));
  const own = h('div'), body = h('div');
  let updates;
  const run = (cmd, args) => call(cmd, args).catch((e) => toast(ctx, problem(e, brand)));
  const act = (e, key, onclick, props) => h('button.pg-link', { 'data-act': key, 'aria-label': `${t(`ext.${key}`)}: ${e.name}`, onclick, ...props }, t(`ext.${key}`));

  function row(e) {
    const more = h('div.pg-ext-more', { id: `more-${e.id}`, hidden: !opened.has(e.id) }, e.description && h('p.pg-note.pg-text', {}, e.description), list(e.rights));
    const open = act(e, 'rights', () => {
      more.hidden = !more.hidden;
      open.ariaExpanded = String(!more.hidden);
      more.hidden ? opened.delete(e.id) : opened.add(e.id);
    }, { 'aria-expanded': String(!more.hidden), 'aria-controls': more.id });
    const again = e.source === 'folder' && act(e, 'reload', () => busy(again, t('ext.check_run'), () => call('ext.reload', { id: e.id })).then(() => toast(ctx, t('ext.reloaded', { name: e.name })), (err) => toast(ctx, problem(err, brand))));
    return h('article.pg-ext', { 'data-id': e.id }, face(e),
      h('div.pg-ext-text', {}, h('h3', {}, e.name, ' ', h('small', {}, e.version)), e.source === 'folder' && h('p.pg-note.pg-ext-path', { title: e.origin }, t('ext.from_folder', { path: e.origin })),
        h('div.pg-ext-act', {}, open, e.options && e.on && !hold && act(e, 'options', () => run('ext.options', { id: e.id })), again, act(e, 'remove', () => remove(e))), more),
      toggle(t('ext.on', { name: e.name }), e.on, (on) => run('ext.on', { id: e.id, on })));
  }
  async function remove(e) {
    if (!await ask({ title: t('ext.remove_ask', { name: e.name }), body: h('p.pg-note', {}, t('ext.remove_text')), yes: t('ext.remove'), no: t('ext.keep') })) return;
    call('ext.remove', { id: e.id }).then(() => { toast(ctx, t('ext.removed', { name: e.name })); head.querySelector('button')?.focus(); }, (err) => toast(ctx, problem(err, brand)));
  }
  function wish(e) {
    const yes = h('button.pg-btn.main', { onclick: () => busy(yes, t('ext.adding'), () => run('ext.accept', { id: e.id })) }, t('ext.accept'));
    return h('article.pg-ext', {}, face(e), h('div.pg-ext-text', {}, h('p', {}, t('ext.waiting_text', { name: e.name, v: e.waiting.version })), h('h3', {}, t('ext.new_may')), list(e.waiting.more),
      h('div.pg-ext-act', {}, yes, h('button.pg-btn', { onclick: () => run('ext.decline', { id: e.id }) }, t('ext.decline')))));
  }

  function late() {
    const go = h('button.pg-btn', { onclick: () => run('ext.start') }, t('ext.start'));
    return group(t('ext.later_title'), h('div.pg-row', {}, h('div.pg-row-text', {}, h('p.pg-note', {}, t('ext.later_text', { brand }))), go));
  }
  function draw({ list: all, later }) {
    const at = document.activeElement?.closest?.('.pg-ext')?.dataset.id, key = document.activeElement?.dataset?.act, wasSwitch = document.activeElement?.role === 'switch';
    head.lastChild.replaceChildren(...(all.length ? [store()] : []));
    hold = later;
    const asks = all.filter((e) => e.waiting);
    body.replaceChildren(...(all.length
      ? [...(later ? [late()] : []), ...(asks.length ? [group(t('ext.waiting'), ...asks.map(wish))] : []), group(t('ext.installed'), ...all.map(row))]
      : [h('div.pg-empty', {}, icon('puzzle'), h('h2', {}, t('ext.empty')), h('p', {}, t('ext.empty_text', { brand })), h('div', { style: 'margin-top:14px' }, store(true)))]));
    updates.hidden = !all.length;
    if (at) { const r = body.querySelector(`.pg-ext[data-id="${at}"]`); (wasSwitch ? r?.querySelector('[role=switch]') : r?.querySelector(`[data-act="${key}"]`))?.focus(); }
  }

  function tools() {
    const said = h('div', { role: 'status' }), told = h('div', { role: 'status' });
    const check = h('button.pg-btn', { onclick: () => { said.replaceChildren(); busy(check, t('ext.check_run'), () => call('ext.check')).then((n) => said.replaceChildren(line('good', n ? t('ext.check_some', { n }) : t('ext.check_none'))), (e) => said.replaceChildren(line('bad', problem(e, brand)))); } }, t('ext.check'));
    const pick = h('button.pg-btn', { onclick: () => { told.replaceChildren(); busy(pick, t('ext.develop_go'), () => call('ext.folder')).then(found, (e) => told.replaceChildren(line('bad', problem(e, brand)))); } }, t('ext.develop_go'));
    async function found(e) {
      if (!e) return;
      const ok = await ask({ title: t(e.installed ? 'ext.replace' : 'ext.ask', { name: e.name }), danger: false, yes: t('ext.yes'), no: t('ext.no'),
        body: h('div', {}, h('p.pg-note', {}, t('ext.may')), list(e.rights), e.later && h('p.pg-note', {}, t('ext.later', { brand }))) });
      if (ok) run('ext.install', { id: e.id }); else call('ext.forget');
    }
    const box = (title, text, button, out) => h('div.pg-row', {}, h('div.pg-row-text', {}, title && h('h3', {}, title), h('p.pg-note', {}, text), out), button);
    updates = group(t('ext.updates'), box('', t('ext.updates_text', { brand }), check, said));
    return h('div', {}, updates, group(t('ext.develop'), box(t('ext.develop_title'), t('ext.develop_text', { brand }), pick, told)), group(t('ext.limits'), h('div.pg-about', {}, h('p.pg-note', {}, t('ext.limits_text', { brand })))));
  }

  const load = () => { own.replaceChildren(); call('ext.list').then((d) => draw(d), (e) => own.replaceChildren(line('bad', problem(e, brand)), h('button.pg-btn', { onclick: load }, t('pg.retry')))); };
  root.append(h('div.pg-doc-in', {}, head, own, body, tools()));
  ctx.on('ext', (d) => draw(d));
  ctx.end(flush);
  load();
}
