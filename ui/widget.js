'use strict';
// 바탕화면 위젯: 지난 일감·오늘·7일 이내를 보여 주고, 체크로 완료 처리한다.
(() => {
  const { tr, trMsg } = I18N;
  const T = window.__TAURI__;
  if (!T) { document.getElementById('w-list').textContent = tr('위젯은 설치된 앱에서만 됩니다.'); return; }
  const { invoke } = T.core;
  const $ = (id) => document.getElementById(id);
  const pad = (n) => String(n).padStart(2, '0');
  const ymd = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  let projects = [], tasks = [];
  let scope = localStorage.getItem('widget-project') || '';

  function setPin(pinned) {
    $('w-pin').textContent = pinned ? '◆' : '◇';
    $('w-pin').setAttribute('aria-pressed', String(pinned));
    const tip = pinned ? tr('항상 위에 고정됨 · 눌러서 해제') : tr('다른 창 위에 항상 고정');
    $('w-pin').title = tip; $('w-pin').setAttribute('aria-label', tip);
  }

  function row(t, late) {
    const r = el('label', 'w-row' + (late ? ' late' : ''));
    const cb = el('input'); cb.type = 'checkbox'; cb.setAttribute('aria-label', tr('{title} 완료', { title: t.title }));
    cb.addEventListener('change', async () => {
      cb.disabled = true;
      try { await invoke('set_task_status', { id: t.id, status: 'done' }); r.classList.add('done'); }
      catch { cb.checked = false; cb.disabled = false; }
    });
    const body = el('span', 'w-body');
    body.append(el('span', 'w-title', t.title));
    const bits = [];
    if (t.due_date) { const [y, m, d] = t.due_date.split('-').map(Number); bits.push(`${m}/${d} (${I18N.dow(new Date(y, m - 1, d).getDay())})`); }
    if (t.due_time) bits.push(t.due_time);
    if (t.assignee) bits.push(t.assignee);
    if (bits.length) body.append(el('span', 'w-meta', bits.join(' · ')));
    r.append(cb, body);
    return r;
  }

  function render() {
    const sel = $('w-project');
    sel.replaceChildren(new Option(tr('전체 프로젝트'), ''), ...projects.map((p) => new Option(p.name, String(p.id))));
    if (scope && !projects.some((p) => String(p.id) === scope)) scope = '';
    sel.value = scope;

    const today = ymd(new Date());
    const week = ymd(new Date(Date.now() + 7 * 86400000));
    const open = tasks.filter((t) => t.status !== 'done' && (!scope || String(t.project_id) === scope));
    const groups = [
      [tr('지난 일감'), open.filter((t) => t.due_date && t.due_date < today), true],
      [tr('오늘'), open.filter((t) => t.due_date === today), false],
      [tr('7일 이내'), open.filter((t) => t.due_date > today && t.due_date <= week), false],
    ];
    const list = $('w-list');
    list.replaceChildren();
    for (const [name, items, late] of groups) {
      if (!items.length) continue;
      list.append(el('h2', 'w-group', `${name} ${items.length}`), ...items.map((t) => row(t, late)));
    }
    if (!list.children.length) list.append(el('p', 'w-empty', tr('7일 안에 마감인 일감이 없습니다.')));
    const later = open.length - groups.reduce((n, g) => n + g[1].length, 0);
    if (later > 0) list.append(el('p', 'w-more', tr('그 뒤 일정·날짜 없는 일감 {n}개', { n: later })));
  }

  async function load() {
    try { [projects, tasks] = await Promise.all([invoke('list_projects'), invoke('list_tasks')]); render(); }
    catch { $('w-list').replaceChildren(el('p', 'w-empty', tr('일감을 불러오지 못했습니다.'))); }
  }

  $('w-project').addEventListener('change', (e) => { scope = e.target.value; localStorage.setItem('widget-project', scope); render(); });
  $('w-pin').addEventListener('click', async () => setPin(await invoke('widget_pin', { pinned: $('w-pin').getAttribute('aria-pressed') !== 'true' })));
  $('w-open').addEventListener('click', () => invoke('show_main'));
  $('w-close').addEventListener('click', () => invoke('toggle_widget'));
  $('w-add').addEventListener('submit', async (e) => {
    e.preventDefault();
    const input = $('w-title'), title = input.value.trim();
    if (!title || input.disabled) return;
    input.disabled = true;
    try {
      await invoke('save_task', { task: { title, due_date: ymd(new Date()), project_id: scope ? Number(scope) : null } });
      input.value = '';
    } catch (err) { input.setCustomValidity(typeof err === 'string' ? trMsg(err) : tr('추가하지 못했습니다.')); input.reportValidity(); input.setCustomValidity(''); }
    input.disabled = false; input.focus();
  });

  const relabel = () => { I18N.applyStatic(); invoke('widget_pin', {}).then(setPin); render(); };
  T.event.listen('lang-changed', ({ payload }) => { I18N.setLang(payload); relabel(); });
  invoke('get_settings').then((s) => { if (s.lang && s.lang !== I18N.lang) { I18N.setLang(s.lang); relabel(); } }).catch(() => {});
  T.event.listen('tasks-changed', load);
  window.addEventListener('focus', load); // Claude 연결 등 앱 밖에서 바뀐 일감 반영
  setInterval(load, 60000); // 자정이 지나면 '오늘'이 바뀌므로 주기적으로 다시 그린다.
  invoke('widget_pin', {}).then(setPin);
  load();
})();
