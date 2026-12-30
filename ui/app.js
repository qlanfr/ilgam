'use strict';
// 사용자·AI가 만든 문자열은 전부 textContent로만 넣는다(innerHTML 사용 금지).

const T = window.__TAURI__;
const invoke = T ? T.core.invoke : window.__MOCK__.invoke;
const listen = T ? T.event.listen : window.__MOCK__.listen;

const { tr, trMsg } = I18N;

// 언어를 바꾸면 바로 반영되도록, 이름표는 쓸 때마다 만든다.
const STATUS = () => [['todo', tr('할 일')], ['doing', tr('진행 중')], ['done', tr('완료')]];
const PRIORITY = () => [['high', tr('높음')], ['medium', tr('보통')], ['low', tr('낮음')]];
const PROVIDER = { claude: 'Claude', openai: 'OpenAI', gemini: 'Gemini' };
const KIND = () => ({ auto: tr('자동 판단'), chat: tr('메신저 대화'), transcript: tr('회의 녹취록') });
const VIEWS = () => [['board', tr('보드')], ['calendar', tr('캘린더')], ['inbox', tr('AI 정리')], ['docs', tr('정리 기록')], ['settings', tr('설정')]];

// 백엔드가 분석 취소를 알릴 때 쓰는 문구(오류로 보이지 않게 구분한다)
const CANCELLED = '분석을 취소했습니다.';
const now = new Date();
const state = {
  view: 'board',
  widgetOn: false,
  project: 'all', // 'all' | 'none' | 프로젝트 id
  projects: [], tasks: [], docs: [], settings: null,
  notes: [], notesAll: false, // Claude 앱에 넘겨 둔 글, 정리가 끝난 글까지 모두 볼지
  models: [], dl: null, // 이 컴퓨터용 받아쓰기 모델과 내려받기 진행 상황
  filter: { q: '', assignee: '' },
  cal: { y: now.getFullYear(), m: now.getMonth(), expand: null },
  inbox: { kind: 'auto', text: '', paths: [], scan: null, provider: null, project: null, job: null, review: null },
};

// ---------- 도우미 ----------
function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'value') el.value = v;
    else if (k === 'checked' || k === 'disabled') el[k] = true;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid == null || kid === false) continue;
    el.append(kid.nodeType ? kid : String(kid));
  }
  return el;
}
function select(options, value, attrs) {
  const el = h('select', { class: 'input', ...attrs }, options.map(([v, label]) => h('option', { value: v }, label)));
  el.value = value == null ? '' : String(value);
  return el;
}
function field(label, control) { return h('label', { class: 'field' }, h('span', {}, label), control); }
const $ = (id) => document.getElementById(id);
const num = (n) => Number(n).toLocaleString(I18N.locale);
const pad = (n) => String(n).padStart(2, '0');
const ymd = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const today = () => ymd(new Date());
const parseDate = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d); };
const label = (pairs, v) => (pairs.find(([k]) => k === v) || [v, v])[1];

function toast(message, isError) {
  const el = h('div', { class: 'toast' + (isError ? ' error' : '') }, message);
  $('toast').append(el);
  setTimeout(() => el.remove(), isError ? 7000 : 3500);
}
async function call(cmd, args) {
  try { return await invoke(cmd, args); }
  catch (e) { toast(typeof e === 'string' ? trMsg(e) : tr('요청을 처리하지 못했습니다.'), true); throw e; }
}
/** 한 번 누르면 확인 문구로 바뀌고, 다시 눌러야 실행되는 삭제 버튼. 실행하지 못하면 다시 누를 수 있게 처음 모습으로 돌아간다. */
function confirmButton(text, armedText, run) {
  const b = h('button', { class: 'btn danger', type: 'button' }, text);
  const reset = () => { b.classList.remove('armed'); b.textContent = text; b.disabled = false; };
  let timer, armedAt = 0;
  b.addEventListener('click', () => {
    if (!b.classList.contains('armed')) {
      b.classList.add('armed'); b.textContent = armedText; armedAt = Date.now();
      timer = setTimeout(reset, 4000);
      return;
    }
    if (Date.now() - armedAt < 400) return; // 두 번 누르기로 확인 없이 지워지지 않게 한다
    clearTimeout(timer); b.disabled = true;
    run().catch(reset); // 실패한 이유는 call()이 이미 알렸다
  });
  return b;
}

const projectName = (id) => (state.projects.find((p) => p.id === id) || {}).name || tr('미분류');
const scopeName = () => state.project === 'all' ? tr('전체 프로젝트') : state.project === 'none' ? tr('미분류') : projectName(state.project);
const inScope = (x) => state.project === 'all' || (state.project === 'none' ? x.project_id == null : x.project_id === state.project);
const scopeProjectId = () => (typeof state.project === 'number' ? state.project : null);
const projectOptions = () => [['', tr('미분류')], ...state.projects.map((p) => [String(p.id), p.name])];

function dueInfo(t) {
  if (!t.due_date) return null;
  const d = parseDate(t.due_date);
  const days = Math.round((d - parseDate(today())) / 86400000);
  const text = `${d.getMonth() + 1}/${d.getDate()} (${I18N.dow(d.getDay())})${t.due_time ? ' ' + t.due_time : ''}`;
  if (t.status === 'done') return { text, cls: '' };
  if (days < 0) return { text: `${text} · ${tr('{d}일 지남', { d: -days })}`, cls: 'late' };
  if (days === 0) return { text: `${text} · ${tr('오늘')}`, cls: 'soon' };
  // 'D-3'은 한국에서만 통하는 표기라, 다른 언어에서는 '3 days left'처럼 풀어 쓴다(i18n.js).
  const left = tr('D-{d}', { d: days });
  return { text: `${text} · ${left}`, cls: days <= 3 ? 'soon' : '' };
}

// ---------- 데이터 ----------
async function loadAll() {
  let settings;
  [state.projects, state.tasks, state.docs, settings, state.notes, state.models] = await Promise.all([
    call('list_projects'), call('list_tasks'), call('list_docs'), call('get_settings'), call('list_notes'), call('local_models'),
  ]);
  useSettings(settings);
  if (typeof state.project === 'number' && !state.projects.some((p) => p.id === state.project)) state.project = 'all';
}
async function refresh() { await loadAll(); render(); }

// ---------- 사이드바 ----------
let sideKey = '';
/** 옆 메뉴를 지금 상태에 맞춘다. 단추를 새로 만들면 누르던 클릭과 자판 초점이 사라지므로, 보이는 내용이 바뀌었을 때만 다시 만든다. */
function renderSide() {
  const open = (pred) => state.tasks.filter((t) => t.status !== 'done' && pred(t)).length;
  const review = state.inbox.review ? state.inbox.review.items.length : 0;
  const nav = VIEWS().map(([id, name]) => ({ id, name, on: state.view === id,
    rec: id === 'inbox' && rec.on ? tr('녹음 중') : '', wait: id === 'inbox' && review && state.view !== 'inbox' ? review : 0 }));
  const rows = [{ key: 'all', name: tr('전체'), count: open(() => true) },
    ...state.projects.map((p) => ({ key: p.id, name: p.name, count: p.open_count }))];
  if (state.projects.length && state.tasks.some((t) => t.project_id == null)) rows.push({ key: 'none', name: tr('미분류'), count: open((t) => t.project_id == null) });
  const key = JSON.stringify([nav, rows, state.project]);
  if (key !== sideKey) {
    sideKey = key;
    const at = document.activeElement && document.activeElement.dataset.side;
    $('nav').replaceChildren(...nav.map((n) =>
      h('button', { class: 'side-item', type: 'button', 'data-side': 'view ' + n.id, 'aria-current': n.on ? 'true' : null, onclick: () => go(n.id) }, h('span', {}, n.name),
        n.wait > 0 && h('span', { class: 'count', title: tr('확인할 일감 제안') }, num(n.wait)),
        n.rec && h('i', { class: 'rec-dot', role: 'img', 'aria-label': n.rec, title: n.rec }))));
    $('projects').replaceChildren(...rows.map((r) =>
      h('button', { class: 'side-item', type: 'button', 'data-side': 'project ' + r.key, 'aria-current': state.project === r.key ? 'true' : null,
        onclick: () => { state.project = r.key; state.filter.assignee = ''; render(); } },
        h('span', {}, r.name), h('span', { class: 'count', title: tr('끝나지 않은 일감') }, num(r.count)))));
    const back = at && [...document.querySelectorAll('[data-side]')].find((el) => el.dataset.side === at);
    if (back) back.focus();
  }
  $('widget-toggle').textContent = state.widgetOn ? tr('바탕화면 위젯 끄기') : tr('바탕화면 위젯 켜기');
  // 마이크 단추가 보이지 않는 화면에서도 녹음을 멈출 수 있어야 한다.
  $('rec-stop').hidden = !rec.on || (state.view === 'inbox' && !state.inbox.review && !state.inbox.job);
  $('rec-stop').textContent = tr('받아쓰기 멈추기');
  const ub = $('update-btn');
  ub.hidden = !up.found;
  if (up.found) {
    ub.title = tr('설치하면 앱이 다시 시작됩니다.');
    ub.textContent = tr('새 버전 {v} 설치', { v: up.found.version });
  }
}

// ---------- 업데이트 · 후원 ----------
const up = { app: { version: '', updater: false, sponsor: false }, found: null, busy: false, note: '' };
/** 새 버전이 있는지 확인한다. quiet이면 실패해도 알리지 않는다(시작할 때 자동 확인). */
async function checkUpdate(quiet) {
  if (!up.app.updater || up.busy) return;
  try {
    up.found = await invoke('check_update');
    up.note = up.found ? tr('새 버전이 있습니다: {v}', { v: up.found.version }) : tr('최신 버전입니다.');
  } catch (e) {
    if (quiet) return;
    up.note = typeof e === 'string' ? trMsg(e) : tr('요청을 처리하지 못했습니다.');
  }
  renderSide();
  if (state.view === 'settings' && !quiet) { const el = $('update-note'); if (el) el.textContent = up.note; }
}
/** 새 버전을 설치한다. 다 받으면 앱이 바로 다시 시작되므로, 받는 동안 새로 시작한 일이 끊기지 않게 대화상자로 화면을 막아 둔다. */
async function installUpdate() {
  if (up.busy || !up.found) return;
  if (rec.on || rec.starting || rec.wrapping || rec.diarizing || state.inbox.job || pending) return toast(tr('녹음이나 분석이 끝난 뒤에 업데이트해 주세요.'), true);
  if (state.dl) return toast(tr('받아쓰기 모델을 다 받은 뒤에 업데이트해 주세요.'), true);
  if (state.inbox.review || state.inbox.next) return toast(tr('일감 제안 확인을 마친 뒤에 업데이트해 주세요.'), true);
  if (state.inbox.paths.length) return toast(tr('AI 정리에 넣어 둔 파일이 있습니다. 앱이 다시 시작되면 목록이 비워지니, 정리하거나 비운 뒤에 업데이트해 주세요.'), true);
  up.busy = true;
  const dlg = $('update-dialog');
  dlg.replaceChildren(h('div', { class: 'dlg' },
    h('h2', { id: 'update-dialog-title' }, tr('새 버전 {v} 설치', { v: up.found.version })),
    h('p', {}, tr('내려받는 동안 잠시 기다려 주세요. 끝나면 앱이 다시 시작됩니다.')),
    h('progress', { id: 'update-bar', max: '100', 'aria-label': tr('진행률') }),
    h('p', { class: 'hint', id: 'update-msg' }, tr('내려받는 중…'))));
  try {
    dlg.showModal();
    await saveDraft(); // 쓰던 글은 다시 켜졌을 때 그대로 나온다
    await call('install_update'); // 설치하면 앱이 다시 시작되어 돌아오지 않는다
    up.found = null; toast(tr('최신 버전입니다.')); // 그사이 릴리스가 내려가 설치할 것이 없어진 경우
  } catch { /* call()이 이미 알렸다 */ }
  up.busy = false; dlg.close(); renderSide();
}
/** Claude 앱 연결(MCP) 안내: 이 컴퓨터의 실행 파일 경로가 들어간 설정과 프롬프트를 복사해 준다. */
function connectPanel() {
  const exe = up.app && up.app.exe;
  if (!exe) return null;
  const mac = /Mac/i.test(navigator.userAgent);
  // 디스크 이미지에서 바로 켠 앱은 임시 위치에서 돈다. 그 경로를 등록하면 나중에 연결이 끊기므로 복사 단추를 내주지 않는다.
  if (/^\/Volumes\/|\/AppTranslocation\//.test(exe)) {
    return h('div', { class: 'panel', style: 'margin-top:16px' }, h('h2', {}, tr('Claude 앱에 연결')),
      h('div', { class: 'callout' }, tr('앱을 응용 프로그램 폴더로 옮긴 뒤 다시 열어 주세요. 지금은 임시 위치에서 실행 중이라, 이대로 연결하면 나중에 끊어집니다.')));
  }
  const path = mac ? '~/Library/Application Support/Claude/claude_desktop_config.json' : '%APPDATA%\\Claude\\claude_desktop_config.json';
  const config = JSON.stringify({ mcpServers: { ilgam: { command: exe, args: ['--mcp'] } } }, null, 2);
  const setup = `${tr('Claude 데스크톱 앱 설정 파일({path})의 mcpServers에 아래 ilgam 항목을 추가해줘. 기존 내용은 그대로 두고, 고치기 전에 백업 파일을 만들어줘. 끝나면 Claude 앱을 완전히 종료했다가 다시 켜야 한다고 알려줘.', { path })}\n\n${config}`;
  const copy = (label, text) => h('button', { class: 'btn', type: 'button', onclick: async () => {
    try { await navigator.clipboard.writeText(text); toast(tr('복사했습니다.')); }
    catch { toast(tr('복사하지 못했습니다. 아래 내용을 직접 선택해 복사해 주세요.'), true); }
  } }, label);
  return h('div', { class: 'panel', style: 'margin-top:16px' },
    h('h2', {}, tr('Claude 앱에 연결')),
    h('p', { class: 'hint' }, tr('연결하면 Claude 앱 채팅에서 일감을 조회·추가하고, 넘긴 글을 정리하게 할 수 있습니다. Claude 구독만 있으면 되고 API 키는 필요 없습니다.')),
    h('ol', { class: 'steps' },
      h('li', {}, tr('Claude 데스크톱 앱 → 설정 → 개발자 → 구성 편집을 눌러 설정 파일을 엽니다.'), ' ', h('code', {}, path)),
      h('li', {}, tr('아래 내용을 붙여넣습니다. 이미 다른 연결이 있으면 mcpServers 안에 ilgam 부분만 추가합니다.')),
      h('li', {}, tr('Claude 앱을 완전히 종료했다가 다시 켭니다.'))),
    h('pre', { class: 'code', tabindex: '0', 'aria-label': tr('연결 설정') }, config),
    h('div', { class: 'row' },
      copy(tr('설정 내용 복사'), config),
      // 어느 폴더에서든 쓰이게 사용자 범위로 등록한다. 따옴표가 없는 --는 PowerShell이 지워 버릴 수 있어 감싼다.
      copy(tr('Claude Code 명령 복사'), `claude mcp add --scope user ilgam "--" "${exe}" --mcp`),
      copy(tr('설정 요청 프롬프트 복사'), setup),
      copy(tr('사용 예시 프롬프트 복사'), NOTE_PROMPT())),
    h('p', { class: 'hint' }, tr('설정 요청 프롬프트는 파일을 고칠 수 있는 Claude(Claude Code, Cowork)에 붙여넣으면 대신 설정해 줍니다. 일반 채팅은 설정 파일을 고칠 수 없습니다.')));
}
function aboutPanel() {
  const a = up.app;
  const checkBtn = h('button', { class: 'btn', type: 'button', onclick: async () => {
    checkBtn.disabled = true; $('update-note').textContent = tr('확인 중…');
    await checkUpdate(false); checkBtn.disabled = false; } }, tr('업데이트 확인'));
  return h('div', { class: 'panel', style: 'margin-top:16px' },
    h('div', { class: 'row between' },
      h('h2', {}, tr('앱 정보')), h('span', { class: 'tag' }, tr('버전 {v}', { v: a.version }))),
    h('div', { class: 'row' },
      a.updater && checkBtn,
      h('button', { class: 'btn', type: 'button', onclick: () => call('open_link', { kind: 'repo' }).catch(() => {}) }, tr('소스 코드 보기')),
      a.sponsor && h('button', { class: 'btn', type: 'button', onclick: () => call('open_link', { kind: 'sponsor' }).catch(() => {}) }, tr('후원하기')),
      h('span', { class: 'hint', id: 'update-note', role: 'status' }, a.updater ? up.note : tr('업데이트는 스토어에서 자동으로 설치됩니다.'))),
    h('p', { class: 'hint' }, a.sponsor ? tr('일감은 무료 오픈소스입니다. 도움이 됐다면 후원으로 응원해 주세요.') : tr('일감은 무료 오픈소스입니다.')));
}
function go(view) { state.view = view; render(); $('main').focus(); }

function head(title, ...actions) {
  return h('div', { class: 'head' },
    h('div', {}, h('div', { class: 'scope' }, scopeName()), h('h1', {}, title)),
    h('div', { class: 'head-actions' }, actions));
}

// ---------- 보드 ----------
function visibleTasks() {
  const q = state.filter.q.trim().toLowerCase();
  return state.tasks.filter((t) => inScope(t)
    && (!state.filter.assignee || t.assignee === state.filter.assignee)
    && (!q || `${t.title} ${t.description} ${t.assignee}`.toLowerCase().includes(q)));
}
function card(t) {
  const due = dueInfo(t);
  const el = h('div', { class: 'card' + (t.status === 'done' ? ' done' : ''), role: 'button', tabindex: '0', 'data-id': t.id,
    'aria-label': tr('{title}, {status}. 열어서 수정', { title: t.title, status: label(STATUS(), t.status) }) },
    h('div', { class: 'card-title' }, t.title),
    h('div', { class: 'meta' },
      due && h('span', { class: 'tag ' + due.cls }, due.text),
      t.priority !== 'medium' && h('span', { class: 'tag ' + t.priority }, tr('우선순위 {p}', { p: label(PRIORITY(), t.priority) })),
      t.assignee && h('span', {}, t.assignee),
      state.project === 'all' && t.project_id != null && h('span', { class: 'tag project' }, projectName(t.project_id))));
  el.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openTask(t); } });
  enableDrag(el, t);
  return el;
}
/** HTML5 드래그는 Tauri의 파일 드롭과 충돌하므로 포인터 이벤트로 직접 구현한다. */
function enableDrag(el, t) {
  let start = null, ghost = null, over = null;
  el.addEventListener('pointerdown', (e) => { if (e.button === 0) { start = { x: e.clientX, y: e.clientY }; el.setPointerCapture(e.pointerId); } });
  el.addEventListener('pointermove', (e) => {
    if (!start) return;
    if (!ghost) {
      if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < 6) return;
      const r = el.getBoundingClientRect();
      ghost = el.cloneNode(true);
      ghost.classList.add('ghost-card');
      ghost.style.width = r.width + 'px';
      ghost.dataset.dx = e.clientX - r.left; ghost.dataset.dy = e.clientY - r.top;
      document.body.append(ghost);
      el.classList.add('dragging');
    }
    ghost.style.left = e.clientX - ghost.dataset.dx + 'px';
    ghost.style.top = e.clientY - ghost.dataset.dy + 'px';
    const hit = document.elementFromPoint(e.clientX, e.clientY);
    const col = hit && hit.closest('.col');
    if (col !== over) { if (over) over.classList.remove('over'); over = col; if (over) over.classList.add('over'); }
  });
  const end = async (e) => {
    if (!start) return;
    const dragged = !!ghost, target = over && over.dataset.status;
    start = null;
    if (ghost) ghost.remove(); ghost = null;
    if (over) over.classList.remove('over'); over = null;
    el.classList.remove('dragging');
    if (e.type === 'pointercancel') return;
    if (!dragged) return openTask(t);
    if (target && target !== t.status) {
      await call('set_task_status', { id: t.id, status: target });
      await refresh();
    }
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
}
function viewBoard() {
  const board = h('div', { class: 'board' });
  const fill = () => {
    const tasks = visibleTasks();
    board.replaceChildren(...STATUS().map(([status, name]) => {
      const list = tasks.filter((t) => t.status === status);
      return h('section', { class: 'col', 'data-status': status, 'aria-label': name },
        h('div', { class: 'col-head' }, h('span', {}, name), h('span', { class: 'count' }, num(list.length))),
        h('div', { class: 'col-body' }, list.length ? list.map(card) : h('div', { class: 'col-empty' }, tr('일감 없음'))));
    }));
  };
  fill();
  const scoped = state.tasks.filter(inScope);
  const people = [...new Set(scoped.map((t) => t.assignee).filter(Boolean))].sort();
  const newBtn = h('button', { class: 'btn primary', type: 'button', onclick: () => openTask(null) }, tr('새 일감'));
  if (!scoped.length) {
    return [head(tr('보드'), newBtn), h('div', { class: 'empty' },
      h('div', {}, tr('아직 일감이 없습니다. 직접 만들거나, 메신저 대화·녹취록을 넣어 한 번에 뽑아 보세요.')),
      h('button', { class: 'btn', type: 'button', onclick: () => go('inbox') }, tr('AI 정리로 가기')))];
  }
  return [
    head(tr('보드'), newBtn),
    h('div', { class: 'toolbar' },
      h('input', { class: 'input', type: 'search', placeholder: tr('일감 검색'), 'aria-label': tr('일감 검색'), style: 'max-width:260px',
        value: state.filter.q, oninput: (e) => { state.filter.q = e.target.value; fill(); } }),
      people.length > 0 && select([['', tr('담당자 전체')], ...people.map((p) => [p, p])], state.filter.assignee,
        { 'aria-label': tr('담당자'), style: 'max-width:180px', onchange: (e) => { state.filter.assignee = e.target.value; fill(); } })),
    board,
  ];
}

// ---------- 캘린더 ----------
function viewCalendar() {
  const { y, m } = state.cal;
  const first = new Date(y, m, 1);
  const startDay = new Date(y, m, 1 - first.getDay());
  const byDate = {};
  for (const t of state.tasks.filter((t) => inScope(t) && t.due_date)) (byDate[t.due_date] = byDate[t.due_date] || []).push(t);
  const move = (d) => { const n = new Date(y, m + d, 1); state.cal = { y: n.getFullYear(), m: n.getMonth(), expand: null }; render(); };
  const cells = [0, 1, 2, 3, 4, 5, 6].map((i) => h('div', { class: 'cal-dow' }, I18N.dow(i)));
  const todayStr = today();
  for (let i = 0; i < 42; i++) {
    const d = new Date(startDay.getFullYear(), startDay.getMonth(), startDay.getDate() + i);
    const key = ymd(d), list = byDate[key] || [];
    const shown = state.cal.expand === key ? list : list.slice(0, 3);
    cells.push(h('div', { class: 'cal-cell' + (d.getMonth() !== m ? ' other' : '') + (key === todayStr ? ' today' : '') },
      h('button', { class: 'cal-add', type: 'button', 'aria-label': tr('{date}에 일감 추가', { date: I18N.monthDay(d) }), onclick: () => openTask(null, key) }, d.getDate()),
      shown.map((t) => h('button', { type: 'button', title: t.title,
        class: 'cal-chip' + (t.status === 'done' ? ' done' : key < todayStr ? ' late' : ''), onclick: () => openTask(t) },
        (t.due_time ? t.due_time + ' ' : '') + t.title)),
      list.length > shown.length && h('button', { class: 'cal-more', type: 'button', onclick: () => { state.cal.expand = key; render(); } }, tr('+{n}개 더', { n: list.length - shown.length }))));
  }
  const undated = state.tasks.filter((t) => inScope(t) && !t.due_date && t.status !== 'done').length;
  return [
    head(tr('캘린더'),
      h('div', { class: 'cal-nav' },
        h('button', { class: 'btn', type: 'button', 'aria-label': tr('이전 달'), onclick: () => move(-1) }, '‹'),
        h('strong', {}, I18N.yearMonth(first)),
        h('button', { class: 'btn', type: 'button', 'aria-label': tr('다음 달'), onclick: () => move(1) }, '›'),
        h('button', { class: 'btn', type: 'button', onclick: () => { const n = new Date(); state.cal = { y: n.getFullYear(), m: n.getMonth(), expand: null }; render(); } }, tr('오늘')))),
    h('div', { class: 'cal' }, cells),
    undated > 0 && h('p', { class: 'hint', style: 'margin-top:12px' }, tr('마감일이 없는 일감 {n}개는 보드에서 볼 수 있습니다.', { n: undated })),
  ];
}

// ---------- 일감 대화상자 ----------
function openTask(task, dueDate) {
  const dlg = $('task-dialog');
  const t = task || { title: '', description: '', status: 'todo', priority: 'medium', assignee: '', start_date: '', due_date: dueDate || '', due_time: '', project_id: scopeProjectId() };
  const f = {
    title: h('input', { class: 'input', value: t.title, maxlength: '200', required: true, placeholder: tr('예: 견적서 보내기') }),
    description: h('textarea', { class: 'input', rows: '4', value: t.description }),
    project_id: select(projectOptions(), t.project_id == null ? '' : t.project_id),
    status: select(STATUS(), t.status),
    priority: select(PRIORITY(), t.priority),
    assignee: h('input', { class: 'input', value: t.assignee, maxlength: '60' }),
    start_date: h('input', { class: 'input', type: 'date', value: t.start_date || '' }),
    due_date: h('input', { class: 'input', type: 'date', value: t.due_date || '' }),
    due_time: h('input', { class: 'input', type: 'time', value: t.due_time || '' }),
  };
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, task ? tr('저장') : tr('일감 만들기'));
  const form = h('form', { class: 'dlg', method: 'dialog' },
    h('h2', { id: 'task-dialog-title' }, task ? tr('일감 수정') : tr('새 일감')),
    field(tr('제목'), f.title),
    field(tr('설명'), f.description),
    h('div', { class: 'grid3' }, field(tr('프로젝트'), f.project_id), field(tr('상태'), f.status), field(tr('우선순위'), f.priority)),
    h('div', { class: 'grid2' }, field(tr('담당자'), f.assignee), field(tr('시작일'), f.start_date)),
    h('div', { class: 'grid2' }, field(tr('마감일'), f.due_date), field(tr('마감 시간'), f.due_time)),
    h('div', { class: 'dlg-foot' },
      task ? confirmButton(tr('삭제'), tr('정말 삭제'), async () => { await call('delete_task', { id: task.id }); dlg.close(); toast(tr('일감을 삭제했습니다.')); refresh(); }) : h('span'),
      h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', onclick: () => dlg.close() }, tr('취소')), saveBtn)));
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (saveBtn.disabled) return;
    saveBtn.disabled = true;
    try {
      await call('save_task', { task: {
        id: task ? task.id : null, title: f.title.value, description: f.description.value, status: f.status.value,
        priority: f.priority.value, assignee: f.assignee.value, start_date: f.start_date.value || null,
        due_date: f.due_date.value || null, due_time: f.due_time.value || null,
        project_id: f.project_id.value ? Number(f.project_id.value) : null } });
      dlg.close(); toast(task ? tr('저장했습니다.') : tr('일감을 만들었습니다.')); refresh();
    } catch { saveBtn.disabled = false; }
  });
  dlg.replaceChildren(form);
  dlg.showModal();
  f.title.focus();
}

// ---------- 프로젝트 대화상자 ----------
function openProject(project) {
  const dlg = $('project-dialog');
  const name = h('input', { class: 'input', value: project ? project.name : '', maxlength: '40', required: true, placeholder: tr('예: 신제품 런칭') });
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, project ? tr('이름 저장') : tr('프로젝트 만들기'));
  const form = h('form', { class: 'dlg', method: 'dialog' },
    h('h2', { id: 'project-dialog-title' }, project ? tr('프로젝트 이름 바꾸기') : tr('새 프로젝트')),
    field(tr('프로젝트 이름'), name),
    h('div', { class: 'dlg-foot' }, h('span'),
      h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', onclick: () => dlg.close() }, tr('취소')), saveBtn)));
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (saveBtn.disabled) return;
    saveBtn.disabled = true;
    try {
      const id = await call('save_project', { id: project ? project.id : null, name: name.value });
      dlg.close(); state.project = id; refresh();
    } catch { saveBtn.disabled = false; }
  });
  dlg.replaceChildren(form);
  dlg.showModal();
  name.focus();
}

// ---------- AI 정리 ----------
const keyed = () => Object.keys(PROVIDER).filter((p) => (state.settings || {})[`has_${p}_key`]);
/** 누른 단추('note': 넘기기, 'job': 요약하기). 녹음이 끝나기를 기다리는 동안 한 번 더 눌려 두 번 처리되지 않게 한다. */
let pending = null;
let sends = 0; // 넘기기나 요약하기를 누른 횟수. 마이크가 늦게 켜지는 동안 다른 일을 시작해 이미 끝냈는지 알아본다
function setPending(v) { pending = v; if (v) sends++; syncInbox(); drawMic(); }
// AI 정리 화면에서 마이크 부분과 아래 단추만 고치는 함수. 화면을 그릴 때마다 viewInbox가 새로 정한다.
let drawMic = () => {}, syncInbox = () => {};
// 쓰던 글은 손을 멈출 때마다 저장해 둔다. 앱이 갑자기 꺼져도 다시 켜면 그대로 있다(init이 되살린다).
let draftTimer = null;
function saveDraftSoon() { clearTimeout(draftTimer); draftTimer = setTimeout(saveDraft, 600); }
/** 쓰던 글을 지금 저장한다. 저장하지 못해도 쓰는 데는 지장이 없으므로 알리지 않는다. */
function saveDraft() {
  clearTimeout(draftTimer);
  return invoke('save_draft', { text: held.reduce(joinText, state.inbox.text) }).catch(() => {});
}
function setInboxText(text) {
  state.inbox.text = text;
  saveDraftSoon();
  const ta = $('inbox-text');
  if (ta) {
    // 글을 고치는 중이면 커서와 보던 자리를 그대로 둔다.
    const { selectionStart, selectionEnd, scrollTop } = ta, typing = document.activeElement === ta;
    ta.value = text;
    if (typing) { ta.setSelectionRange(selectionStart, selectionEnd); ta.scrollTop = scrollTop; }
  }
  syncInbox();
}
function inboxProvider() {
  const ok = keyed();
  if (ok.includes(state.inbox.provider)) return state.inbox.provider;
  return ok.includes(state.settings.provider) ? state.settings.provider : ok[0] || null;
}
async function addPaths(paths) {
  if (!paths || !paths.length) return;
  state.inbox.paths = [...new Set([...state.inbox.paths, ...paths])];
  state.inbox.scan = null;
  if (state.view === 'inbox') render();
  try { state.inbox.scan = await call('scan_paths', { paths: state.inbox.paths }); }
  catch { state.inbox.paths = []; }
  if (state.view === 'inbox') render();
}
async function pick(directory) {
  if (!T) return toast(tr('파일 선택은 설치된 앱에서만 됩니다.'));
  const res = await T.dialog.open({ multiple: true, directory });
  addPaths(Array.isArray(res) ? res : res ? [res] : []);
}
async function startJob() {
  const ib = state.inbox;
  if (ib.job || pending || up.busy) return;
  setPending('job');
  await stopRec(); // 마지막 조각과 화자 구분까지 끝난 뒤 시작한다
  setPending(null);
  if (!ib.text.trim() && !(ib.scan && ib.scan.total > 0)) return;
  ib.job = { id: null, stage: 'read', done: 0, total: 0, message: tr('준비 중') };
  // 기다리는 사이 설정으로 옮겨 키를 넣고 있을 수 있으므로, AI 정리 화면일 때만 다시 그린다.
  const draw = () => (state.view === 'inbox' ? render() : renderSide());
  draw();
  try {
    ib.job.id = await call('start_analysis', { input: {
      kind: ib.kind, text: ib.text, paths: ib.paths, provider: inboxProvider(),
      project_id: ib.project === undefined ? null : ib.project } });
  } catch { ib.job = null; draw(); }
}
// ---------- 마이크 받아쓰기 ----------
// 마이크 소리를 10초쯤씩 끊어 16kHz 모노 WAV로 바꾼 뒤 받아쓰기 AI에 보낸다. 조용한 조각은 보내지 않는다.
const CHUNK_MS = 10000;
// 멈춘 뒤에는 전체 녹음을 한 번 더 보내 화자가 구분된 글로 바꾼다(조각끼리는 누가 누구인지 이어지지 않아서).
// starting: 마이크 권한을 기다리는 중, wrapping: 멈춘 뒤 남은 조각을 받아 적는 중, diarizing: 화자를 구분하는 중
const rec = { on: false, starting: false, wrapping: false, diarizing: false, stream: null, recorder: null, timer: null, tick: null, started: 0,
  queue: Promise.resolve(), ctx: null, full: null, fullParts: [], before: '', live: [], finishing: Promise.resolve(),
  chunk: null, priv: false, // priv: 이번 녹음은 이 컴퓨터 밖으로 보내지 않는다
  lost: 0, why: '', // 받아 적지 못한 조각 수와 까닭
  stopped: 0, // 마지막으로 멈춘 때
  speakers: localStorage.getItem('recSpeakers') !== '0' };
let hidden = false; // 본 창을 닫아 위젯만 떠 있는 동안. 보이지 않는 창에서 마이크가 켜지지 않게 한다
/** 마이크 소리를 OpenAI나 Gemini로 보내는지. 어디서 받아쓸지는 백엔드가 정해 stt_engine으로 알려 준다(lib.rs의 decide). */
const recCloud = () => state.settings.stt_engine === 'cloud';
/** 새 설정을 쓴다. 녹음하는 동안 한 번이라도 밖으로 보내지 않는 설정이 되면, 다시 OpenAI나 Gemini로 바꿔도 그 녹음은 멈출 때까지 보내지 않는다. */
function useSettings(s) {
  state.settings = s;
  if ((rec.on || rec.wrapping) && !recCloud()) { rec.priv = true; if (rec.chunk) rec.chunk.local = true; }
  // 받아쓸 곳이 없어졌으면(모델이 없는데 "이 컴퓨터"를 고르는 등) 더 녹음해도 모두 버려지므로 멈춘다.
  if (rec.on && s.stt_engine === 'none') { toast(tr('지금 설정으로는 받아쓸 수 없어 녹음을 멈췄습니다.'), true); stopRec(); }
}
/** 마이크 소리를 받을 AI의 이름. 고른 쪽에 키가 없으면 다른 쪽이 받는다(lib.rs의 pick_transcriber와 같은 순서). */
function cloudName() {
  const s = state.settings, [first, second] = s.cloud_transcriber === 'gemini' ? ['gemini', 'openai'] : ['openai', 'gemini'];
  return PROVIDER[s[`has_${first}_key`] ? first : second];
}
/** 멈춘 뒤 화자를 구분할 수 있는지. OpenAI로 보낼 때 "화자 구분 모델 이름"을 비워 두었으면 구분하지 않는다. */
const canLabel = () => recCloud() && (cloudName() !== PROVIDER.openai || !!(state.settings.openai_diarize_model || '').trim());
/** 녹음 상태가 바뀐 것을 화면에 옮긴다. 통째로 다시 그리면 글을 고치던 자리나 설정에 넣던 키가 지워지므로 필요한 곳만 고친다. */
function drawRec() { renderSide(); drawMic(); syncInbox(); }
/** 받아쓴 말을 다음 줄에 잇는다. 앞의 글은 끝의 빈칸까지 그대로 둔다. 빈칸을 지우면 거기 있던 커서가 받아쓴 줄로 밀려난다. */
const joinText = (base, add) => (base ? base + '\n' + add : add);
function recClock() {
  const s = Math.floor((Date.now() - rec.started) / 1000);
  return `${pad(Math.floor(s / 60))}:${pad(s % 60)}`;
}
// 한글처럼 글자를 조합해 넣는 중에 칸의 글을 바꾸면 쓰던 글자가 깨진다. 그동안 받아쓴 말은 모아 두었다가 조합이 끝나면 넣는다.
// 한글 입력기는 다음 글자를 칠 때까지 마지막 글자를 조합 중으로 두므로, 손을 멈춘 지 3초가 지나면 조합을 끝내고 넣는다.
// 일본어와 중국어는 후보를 고르는 중일 수 있으므로 끝내지 않고 기다린다. 그동안 모아 둔 말도 쓰던 글과 함께 저장된다.
let composing = false, composed = '', held = [], heldTimer = null, typedAt = 0;
function flushHeld() {
  clearTimeout(heldTimer);
  if (!held.length) return;
  if (composing) {
    if (!/^[ㄱ-ㆎ가-힣]*$/.test(composed)) return;
    const left = typedAt + 3000 - Date.now();
    if (left > 0) { heldTimer = setTimeout(flushHeld, left); return; }
    const ta = $('inbox-text');
    if (ta && document.activeElement === ta && document.hasFocus()) {
      const main = $('main'), at = [ta.scrollTop, main.scrollTop]; // 칸을 떠날 때 화면이 커서 자리로 튀므로 되돌린다
      ta.blur(); ta.focus({ preventScroll: true }); // 칸을 떠났다 돌아오면 조합하던 글자가 확정된다
      [ta.scrollTop, main.scrollTop] = at;
    }
    composing = false;
  }
  const list = held; held = []; list.forEach(appendTranscript);
}
function appendTranscript(text) {
  const add = (text || '').trim();
  if (!add) return;
  if (composing) { held.push(add); saveDraftSoon(); flushHeld(); return; }
  rec.live.push(add);
  setInboxText(joinText(state.inbox.text, add));
  const ta = $('inbox-text');
  if (ta && document.activeElement !== ta) ta.scrollTop = ta.scrollHeight;
}
/** 녹음을 시작한 뒤 받아쓴 말 말고 글을 직접 고쳤는지. 고쳤으면 화자 구분 결과로 덮어쓰지 않는다. */
const edited = () => state.inbox.text !== rec.live.reduce(joinText, rec.before);
const lostText = () => tr('받아 적지 못한 말이 있습니다({n}번, 한 번에 10초쯤). {why}', { n: rec.lost, why: rec.why });
async function toWav(blob) {
  const decoded = await rec.ctx.decodeAudioData(await blob.arrayBuffer());
  const frames = Math.ceil(decoded.duration * 16000);
  if (frames < 4800) return null; // 0.3초보다 짧으면 버린다
  const off = new OfflineAudioContext(1, frames, 16000);
  const src = off.createBufferSource();
  src.buffer = decoded; src.connect(off.destination); src.start();
  const pcm = (await off.startRendering()).getChannelData(0);
  let sum = 0;
  for (let i = 0; i < pcm.length; i++) sum += pcm[i] * pcm[i];
  if (Math.sqrt(sum / pcm.length) < 0.003) return null; // 거의 무음이면 보내지 않는다
  const view = new DataView(new ArrayBuffer(44 + pcm.length * 2));
  const str = (o, s) => { for (let i = 0; i < s.length; i++) view.setUint8(o + i, s.charCodeAt(i)); };
  str(0, 'RIFF'); view.setUint32(4, 36 + pcm.length * 2, true); str(8, 'WAVE'); str(12, 'fmt ');
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, 16000, true); view.setUint32(28, 32000, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
  str(36, 'data'); view.setUint32(40, pcm.length * 2, true);
  for (let i = 0; i < pcm.length; i++) view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, pcm[i])) * 0x7fff, true);
  const bytes = new Uint8Array(view.buffer);
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}
async function sendChunk(blob, chunk) {
  try {
    const wav = await toWav(blob);
    if (!wav) return;
    appendTranscript(await invoke('transcribe_chunk', { wav, localOnly: chunk.local }));
  } catch (e) {
    // 알림은 처음 한 번만 띄우고, 몇 번이나 못 받아 적었는지는 마이크 칸에 계속 보여 준다.
    rec.lost += 1; rec.why = typeof e === 'string' ? trMsg(e) : tr('받아쓰지 못했습니다.');
    if (rec.lost === 1) toast(rec.why, true);
    const el = $('rec-lost');
    if (el) el.textContent = lostText(); else drawMic();
  }
}
function startChunk() {
  const r = new MediaRecorder(rec.stream);
  const parts = [], from = Date.now();
  // 받아쓰기가 밀리면 한참 뒤에 처리된다. 그사이 설정이 바뀌어도 녹음할 때의 약속을 지키도록 조각마다 적어 둔다.
  const chunk = { local: rec.priv };
  r.ondataavailable = (e) => { if (e.data.size) parts.push(e.data); };
  r.onstop = () => {
    if (Date.now() - from < 300) return; // 누르자마자 멈춘 빈 녹음은 읽히지 않아 오류로 보인다. toWav도 0.3초 미만은 버린다.
    const blob = new Blob(parts, { type: r.mimeType }); rec.queue = rec.queue.then(() => sendChunk(blob, chunk));
  };
  r.start();
  rec.recorder = r; rec.chunk = chunk;
}
/** 화자 구분에 쓸 전체 녹음을 parts에 모은다. 이 컴퓨터에서 받아쓸 때는 보낼 일이 없으므로 부르지 않는다. */
function recordFull(stream, parts) {
  try {
    const r = new MediaRecorder(stream, { audioBitsPerSecond: 32000 });
    r.ondataavailable = (e) => { if (e.data.size) parts.push(e.data); };
    r.start(5000);
    return r;
  } catch { return null; }
}
async function startRec() {
  if (rec.on || rec.starting || rec.diarizing) return;
  if (!navigator.mediaDevices || !window.MediaRecorder) return toast(tr('이 환경에서는 마이크 녹음을 쓸 수 없습니다.'), true);
  // 권한 창이 떠 있는 동안 한 번 더 누르면 마이크가 두 번 열려 하나가 켜진 채 남는다. 기다리는 동안은 다시 시작하지 않는다.
  rec.starting = true; drawRec();
  const at = sends;
  let stream;
  try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); }
  catch { return toast(tr('마이크를 쓸 수 없습니다. 마이크 연결과 권한을 확인해 주세요.'), true); }
  finally { rec.starting = false; drawRec(); }
  // 권한 창을 보는 사이 창을 닫아 숨겼거나 요약하기, 넘기기를 눌렀으면 켜지 않는다. 이미 다른 일로 넘어갔는데 마이크만 켜지게 된다.
  if (hidden || pending || sends !== at || state.inbox.job || state.inbox.review || up.busy) { stream.getTracks().forEach((t) => t.stop()); return; }
  rec.stream = stream;
  // 마이크가 뽑히면(무선 이어폰이 끊기는 등) 거기까지 받아 적고 멈춘다. 직접 멈출 때는 이 이벤트가 오지 않는다.
  rec.stream.getAudioTracks().forEach((t) => t.addEventListener('ended', () => {
    if (!rec.on) return;
    toast(tr('마이크 연결이 끊겨 받아쓰기를 멈췄습니다.'), true);
    stopRec();
  }));
  rec.ctx = rec.ctx || new AudioContext();
  rec.on = true; rec.lost = 0; rec.started = Date.now();
  rec.before = state.inbox.text; rec.live = []; rec.fullParts = []; rec.priv = !recCloud();
  rec.full = canLabel() ? recordFull(rec.stream, rec.fullParts) : null;
  startChunk();
  rec.timer = setInterval(() => { const old = rec.recorder; startChunk(); old.stop(); }, CHUNK_MS);
  rec.tick = setInterval(() => { const el = $('rec-clock'); if (el) el.textContent = recClock(); }, 1000);
  drawRec();
}
/** 녹음을 멈추고, 마지막 조각까지 받아 적은 뒤 화자 구분까지 끝나기를 기다린다. */
function stopRec() {
  if (rec.on) { rec.stopped = Date.now(); rec.finishing = finishRec().catch(() => {}); } // 기다리는 쪽(넘기기, 요약하기)이 여기서 멈춰 서지 않게 한다
  return rec.finishing;
}
async function finishRec() {
  rec.on = false; rec.wrapping = true;
  clearInterval(rec.timer); clearInterval(rec.tick);
  const seconds = (Date.now() - rec.started) / 1000;
  const { full, fullParts, recorder, stream } = rec;
  rec.full = null;
  const ended = (r) => r.state !== 'inactive' && new Promise((res) => { r.addEventListener('stop', res, { once: true }); r.stop(); });
  try {
    try { await Promise.all([ended(recorder), full && ended(full)]); }
    finally { stream.getTracks().forEach((t) => t.stop()); }
    drawRec();
    await rec.queue;
    if (document.activeElement !== $('inbox-text')) composing = false; // 칸을 떠났으면 조합도 끝난 것이다
    flushHeld();
    rec.wrapping = false;
    if (rec.lost) toast(lostText(), true);
    // 녹음하는 동안 한 번이라도 이 컴퓨터에서 받아썼으면 전체 녹음을 보내지 않는다.
    if (!rec.priv && canLabel() && rec.speakers && full && rec.live.length && seconds >= 5) {
      // 글을 직접 고쳤으면 결과를 쓸 수 없으므로 녹음을 보내지도 않는다.
      if (edited()) toast(tr('글을 직접 고쳐서 화자 구분 결과로 바꾸지 않았습니다.'));
      else await labelSpeakers(new Blob(fullParts, { type: full.mimeType }));
    }
  } finally { rec.wrapping = rec.diarizing = false; drawRec(); }
}
/** 전체 녹음을 한 번 더 받아써서, 방금 받아쓴 글을 화자가 구분된 글로 바꾼다. */
async function labelSpeakers(blob) {
  rec.diarizing = true; drawRec();
  try {
    const audio = await new Promise((res, rej) => { const fr = new FileReader();
      fr.onload = () => res(String(fr.result).split(',')[1] || ''); fr.onerror = rej; fr.readAsDataURL(blob); });
    const text = (await invoke('transcribe_recording', { audio, mime: blob.type })).trim();
    if (!text.match(SPEAKER_RE)) toast(tr('화자를 구분하지 못해 받아쓴 글을 그대로 둡니다.'));
    // 그동안 글을 직접 고쳤으면 덮어쓰지 않는다.
    else if (edited()) toast(tr('글을 직접 고쳐서 화자 구분 결과로 바꾸지 않았습니다.'));
    else { setInboxText(joinText(rec.before, text)); toast(tr('화자를 구분한 글로 바꿨습니다.')); }
  } catch (e) {
    toast(typeof e === 'string' ? trMsg(e) : tr('화자를 구분하지 못해 받아쓴 글을 그대로 둡니다.'), true);
  }
}
/** AI 정리 화면의 마이크 부분: 단추, 상태, 안내, 모델 받기. */
function micArea() {
  const s = state.settings, ib = state.inbox;
  const canRec = s.stt_engine !== 'none', waiting = rec.wrapping || rec.diarizing;
  // 녹음하는 동안에는 지금 설정이 아니라, 이 녹음의 소리가 실제로 가는 곳을 보여 준다.
  const cloud = rec.on || rec.wrapping ? !rec.priv : recCloud();
  const model = state.models.find((m) => m.id === s.local_model);
  const mb = Math.round((model ? model.size : 190e6) / 1e7) * 10;
  // 화자 구분이 끝나기 전에 새로 녹음하면, 그 결과가 새로 받아쓴 글을 덮어쓰므로 그동안은 막는다.
  const blocked = !rec.on && (!!pending || rec.diarizing || (canRec ? recCloud() && waiting : !s.stt_need_model || !!state.dl));
  const press = () => {
    if (rec.on) stopRec();
    else if (Date.now() - rec.stopped < 600) return; // 멈추기를 두 번 눌러 마이크가 다시 켜지지 않게 한다
    else if (canRec) { hidden = false; startRec(); } // 단추를 눌렀으면 창이 보이는 것이다
    else { ib.askModel = true; drawMic(); }
  };
  return [
    h('div', { class: 'row between' },
      h('div', { class: 'row' },
        h('button', { class: 'btn' + (rec.on ? ' danger' : ''), type: 'button', disabled: blocked, 'aria-pressed': String(rec.on), 'aria-busy': rec.starting ? 'true' : null, onclick: press },
          rec.on ? tr('받아쓰기 멈추기') : rec.starting ? tr('마이크 켜는 중…') : tr('마이크로 받아쓰기')),
        // 시계는 1초마다 바뀌므로, 화면을 읽어 주는 프로그램에 알리는 칸(role=status)에는 넣지 않는다.
        rec.on && h('span', { class: 'rec-live' }, h('i', { class: 'rec-dot', 'aria-hidden': 'true' }),
          h('span', { role: 'status' }, tr('녹음 중')), h('span', { id: 'rec-clock' }, recClock())),
        !rec.on && waiting && h('span', { class: 'rec-live', role: 'status' }, rec.diarizing ? tr('화자를 구분하는 중…') : tr('남은 말을 받아 적는 중…')),
        cloud && !rec.diarizing && canLabel() && h('label', { class: 'check', title: tr('녹음을 멈추면 전체를 한 번 더 받아써서 화자 A, B로 구분합니다. 받아쓰기 요금이 한 번 더 듭니다.') },
          h('input', { type: 'checkbox', checked: rec.speakers, onchange: (e) => { rec.speakers = e.target.checked; localStorage.setItem('recSpeakers', rec.speakers ? '1' : '0'); } }),
          h('span', {}, tr('멈춘 뒤 화자 구분')))),
      h('span', { class: 'hint' }, cloud ? tr('말한 내용을 {ai}에 보내 글로 받아 적습니다.', { ai: cloudName() })
        : canRec || rec.on ? tr('이 컴퓨터 안에서 받아 적습니다. 소리가 밖으로 나가지 않습니다.')
        : s.stt_need_model ? tr('처음 누르면 받아쓰기 모델(약 {mb}MB)을 한 번 받습니다.', { mb })
        : trMsg(s.stt_local_reason),
        rec.on && [' ', tr('말한 내용이 10초쯤 뒤에 위 칸에 올라옵니다.')])),
    rec.lost > 0 && h('div', { class: 'callout error' }, h('span', { id: 'rec-lost' }, lostText())),
    !canRec && s.stt_need_model && (ib.askModel || state.dl) && h('div', { class: 'callout', role: state.dl ? null : 'status' },
      state.dl ? h('span', { id: 'mic-dl' }, dlText(state.dl))
        : h('span', {}, tr('받아쓰기 모델(약 {mb}MB)을 받을까요? 받은 뒤에는 이 컴퓨터 안에서 받아 적고, 소리가 밖으로 나가지 않습니다.', { mb })),
      h('div', { class: 'row' },
        state.dl ? h('button', { class: 'btn', type: 'button', onclick: () => invoke('cancel_model_download') }, tr('취소'))
          : [h('button', { class: 'btn primary', type: 'button', onclick: async () => {
              const ok = await fetchModel(s.local_model);
              ib.askModel = false; drawMic();
              // 받는 사이 설정에서 AI로 보내는 쪽을 골랐으면 저절로 켜지 않는다. 이 단추는 "이 컴퓨터 안에서" 받아 적겠다고 한 것이다.
              if (ok && !hidden && state.view === 'inbox' && state.settings.stt_engine === 'local') startRec();
            } }, tr('받고 시작하기')),
            h('button', { class: 'btn', type: 'button', onclick: () => { ib.askModel = false; drawMic(); } }, tr('취소'))])),
  ].filter(Boolean);
}

function buildReview(doc, failed) {
  return { doc, failed: failed || [], items: (doc.result.tasks || []).map((t) => ({ ...t, checked: true })) };
}
function viewInbox() {
  const ib = state.inbox;
  if (ib.review) return viewReview();
  if (ib.job) return viewJob();
  if (ib.project === null) ib.project = scopeProjectId();
  composing = false; flushHeld(); // 입력 칸을 새로 만들면 조합하던 글자도 끝난 것이다
  const provider = inboxProvider();
  const sc = ib.scan;
  const startBtn = provider && h('button', { class: 'btn primary', type: 'button', onclick: startJob }, tr('요약하고 일감 뽑기'));
  // API 키가 없으면 Claude 앱에 넘기는 것이 주된 길이다.
  const noteBtn = h('button', { class: 'btn' + (provider ? '' : ' primary'), type: 'button', onclick: sendNote,
    title: tr('글을 일감에 맡겨 두면 Claude 앱이 가져가 요약하고 일감으로 등록합니다. API 키가 필요 없습니다.') }, tr('Claude 앱으로 넘기기'));
  syncInbox = () => {
    const empty = !ib.text.trim(), ta = $('inbox-text');
    if (ta) ta.readOnly = !!pending; // 넘기는 동안 고친 글은 넘어가지도 남지도 않으므로 그동안은 고칠 수 없게 한다
    noteBtn.disabled = !!pending || empty;
    noteBtn.textContent = pending === 'note' ? tr('넘기는 중…') : tr('Claude 앱으로 넘기기');
    if (!startBtn) return;
    startBtn.disabled = !!pending || (empty && !(ib.scan && ib.scan.total > 0));
    startBtn.textContent = pending === 'job' ? tr('준비 중') : tr('요약하고 일감 뽑기');
  };
  syncInbox();
  const mic = h('div', { class: 'mic-area' });
  drawMic = () => {
    const focused = mic.contains(document.activeElement);
    mic.replaceChildren(...micArea());
    const b = focused && mic.querySelector('button:not(:disabled)');
    if (b) b.focus(); // 자판으로 누른 사람이 자리를 잃지 않게
  };
  drawMic();
  const fileLine = !ib.paths.length ? tr('메신저 내보내기 파일, 캡처 이미지, 녹음, PDF, 문서를 개수 제한 없이 넣을 수 있습니다. 폴더째 넣어도 됩니다.')
    : !sc ? tr('파일을 세는 중…')
    : [tr('파일 {n}개', { n: sc.total }),
        sc.text && tr('문서 {n}', { n: sc.text }), sc.image && tr('이미지 {n}', { n: sc.image }),
        sc.pdf && tr('PDF {n}', { n: sc.pdf }), sc.audio && tr('녹음 {n}', { n: sc.audio }),
        sc.skipped && tr('지원하지 않는 형식 {n}개 제외', { n: sc.skipped })].filter(Boolean).join(' · ');
  return [
    head(tr('AI 정리')),
    h('div', { class: 'stack' },
      h('div', { class: 'panel' },
        h('div', { class: 'row between' },
          h('div', { class: 'seg', role: 'group', 'aria-label': tr('자료 종류') }, Object.entries(KIND()).map(([k, name]) =>
            h('button', { type: 'button', 'aria-pressed': String(ib.kind === k), onclick: () => { ib.kind = k; render(); } }, name))),
          provider && h('span', { class: 'hint' }, tr('붙여넣기와 파일을 함께 넣어도 됩니다'))),
        h('textarea', { class: 'input', id: 'inbox-text', rows: '10', 'aria-label': tr('붙여넣을 내용'), value: ib.text, readonly: !!pending,
          placeholder: tr('메신저 대화나 회의 녹취록을 그대로 붙여넣으세요.'),
          oninput: (e) => { ib.text = e.target.value; typedAt = Date.now(); saveDraftSoon(); syncInbox(); },
          oncompositionstart: () => { composing = true; composed = ''; typedAt = Date.now(); },
          oncompositionupdate: (e) => { composed = e.data || ''; },
          oncompositionend: () => { composing = false; setTimeout(flushHeld, 0); } }), // 마지막 글자가 칸에 들어간 다음에 넣는다
        mic,
        provider && h('div', { class: 'drop' },
          h('div', {}, h('strong', {}, ib.paths.length ? fileLine : tr('파일·폴더를 창에 끌어다 놓기')),
            !ib.paths.length && h('div', { class: 'hint' }, fileLine),
            sc && sc.audio > 0 && !(state.settings.has_openai_key || state.settings.has_gemini_key)
              && h('div', { class: 'hint' }, tr('녹음 파일 받아쓰기는 OpenAI 또는 Gemini 키가 있어야 합니다.'))),
          h('div', { class: 'row' },
            h('button', { class: 'btn', type: 'button', onclick: () => pick(false) }, tr('파일 선택')),
            h('button', { class: 'btn', type: 'button', onclick: () => pick(true) }, tr('폴더 선택')),
            ib.paths.length > 0 && h('button', { class: 'btn ghost', type: 'button', onclick: () => { ib.paths = []; ib.scan = null; render(); } }, tr('비우기')))),
        h('div', { class: 'row between' },
          h('div', { class: 'row' },
            field(tr('등록할 프로젝트'), select(projectOptions(), ib.project == null ? '' : ib.project,
              { style: 'width:180px', onchange: (e) => { ib.project = e.target.value ? Number(e.target.value) : undefined; } })),
            provider && field(tr('사용할 AI'), select(keyed().map((p) => [p, PROVIDER[p]]), provider,
              { style: 'width:140px', onchange: (e) => { ib.provider = e.target.value; } }))),
          h('div', { class: 'row' }, noteBtn, startBtn)),
        !provider && h('p', { class: 'hint' }, tr('API 키 없이 쓰는 중입니다. 글을 넘기면 Claude 앱이 요약하고 일감으로 등록합니다. 앱 안에서 바로 정리하거나 파일을 읽히려면 API 키가 필요합니다.'), ' ',
          h('button', { class: 'link', type: 'button', onclick: () => go('settings') }, tr('설정 열기')))),
      notesPanel()),
  ];
}
const NOTE_PROMPT = () => tr('일감에 넘긴 글을 정리하고 할 일을 등록해줘');
const NOTES_DONE = 3; // 정리가 끝난 글은 이만큼만 먼저 보인다
/** Claude 앱에 넘긴 글. 기다리는 글이 먼저, 정리가 끝난 글이 그 뒤에 온다. */
function notesPanel() {
  if (!state.notes.length) return null;
  const waiting = state.notes.filter((n) => !n.done), done = state.notes.filter((n) => n.done);
  const row = (n) => {
    const back = h('button', { class: 'btn', type: 'button', onclick: () => { back.disabled = true; takeNote(n.id).catch(() => { back.disabled = false; }); } }, tr('다시 가져오기'));
    return h('li', {},
      h('div', { class: 'note-text' }, h('strong', {}, n.title),
        h('div', { class: 'row' }, h('span', { class: 'hint' }, `${n.created_at.slice(0, 16)} · ${tr('{n}자', { n: num(n.chars) })}`),
          n.done && h('span', { class: 'tag ok' }, tr('정리됨')))),
      h('div', { class: 'row note-actions' }, back,
        confirmButton(tr('삭제'), tr('정말 삭제'), async () => { await call('delete_note', { id: n.id }); state.notes = await call('list_notes'); render(); })));
  };
  return h('div', { class: 'panel' },
    h('div', { class: 'row between' },
      h('h2', {}, waiting.length ? tr('Claude 앱에 넘긴 글 {n}개', { n: waiting.length }) : tr('Claude 앱에 넘긴 글')),
      waiting.length > 0 && h('button', { class: 'btn', type: 'button', onclick: async () => {
        try { await navigator.clipboard.writeText(NOTE_PROMPT()); toast(tr('요청 문장을 복사했습니다. Claude 앱에 붙여넣으세요.')); }
        catch { toast(NOTE_PROMPT()); }
      } }, tr('요청 문장 복사'))),
    h('p', { class: 'hint' }, waiting.length > 0 && [tr('Claude 앱에서 "{q}"라고 하면 가져가서 정리하고, 요약은 정리 기록에 저장합니다.', { q: NOTE_PROMPT() }), ' '],
      tr('정리가 끝나도 원문은 여기에서 지울 때까지 이 컴퓨터에 남습니다.')),
    // 정리가 끝난 글이 하나라도 있으면 이미 연결된 것이므로, 처음 쓰는 사람에게만 알려 준다.
    !done.length && h('p', { class: 'hint' }, tr('처음이라면 먼저 설정의 "Claude 앱에 연결"을 해 주세요. 연결해야 Claude 앱이 이 글을 볼 수 있습니다.'), ' ',
      h('button', { class: 'link', type: 'button', onclick: () => go('settings') }, tr('설정 열기'))),
    h('ul', { class: 'notes' }, [...waiting, ...(state.notesAll ? done : done.slice(0, NOTES_DONE))].map(row)),
    !state.notesAll && done.length > NOTES_DONE && h('div', {},
      h('button', { class: 'btn', type: 'button', onclick: () => { state.notesAll = true; render(); } }, tr('정리가 끝난 글 모두 보기 ({n}개)', { n: done.length }))));
}
/** 넘긴 글의 원문을 입력 칸으로 되가져온다. 기다리던 글은 목록에서 빠지고, 정리가 끝난 글은 목록에 남는다(백엔드의 take_note). */
async function takeNote(id) {
  clearTimeout(draftTimer); // 조금 뒤에 저장하려던 글이, 되가져와 저장된 글을 덮어쓰지 않게 한다
  const before = state.inbox.text.trimEnd();
  const text = await call('take_note', { id, draft: before });
  const late = state.inbox.text.slice(before.length).trim(); // 되가져오는 사이에 받아쓴 말이 있으면 뒤에 붙인다
  state.inbox.text = late ? joinText(text, late) : text;
  if (late) saveDraftSoon();
  state.notes = await call('list_notes');
  if (state.view !== 'inbox') return;
  render();
  const ta = $('inbox-text');
  if (ta) ta.focus();
}
async function sendNote() {
  const ib = state.inbox;
  if (pending || ib.job) return;
  setPending('note');
  let sent = false;
  try {
    await stopRec(); // 마지막 조각과 화자 구분까지 끝난 글을 넘긴다
    if (!ib.text.trim()) return;
    await call('save_note', { kind: ib.kind, text: ib.text, project: typeof ib.project === 'number' ? ib.project : null });
    sent = true;
    ib.text = ''; rec.lost = 0; saveDraft();
    state.notes = await call('list_notes');
    toast(tr('Claude 앱으로 넘겼습니다. Claude에서 정리를 요청하세요.'));
  } catch { /* call()이 이미 알렸다 */ } finally {
    setPending(null);
    if (sent && state.view === 'inbox') render();
  }
}
function viewJob() {
  const j = state.inbox.job;
  const stage = { read: tr('1/3 · 파일 읽기'), analyze: tr('2/3 · AI 분석'), merge: tr('3/3 · 요약 통합') }[j.stage] || '';
  const pct = j.total ? Math.round((j.done / j.total) * 100) : 0;
  return [head(tr('AI 정리')), h('div', { class: 'stack' }, h('div', { class: 'panel' },
    h('h2', {}, tr('정리하는 중')),
    h('div', { class: 'row between' }, h('span', { id: 'job-msg' }, `${stage} — ${trMsg(j.message)}`),
      h('span', { id: 'job-count', class: 'hint' }, j.total ? `${num(j.done)} / ${num(j.total)}` : '')),
    h('div', { class: 'bar', role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(pct), 'aria-label': tr('진행률') },
      h('i', { id: 'job-bar', style: `width:${pct}%` })),
    h('p', { class: 'hint' }, tr('파일이 많으면 시간이 걸립니다. 다른 화면을 봐도 계속 진행됩니다.')),
    h('div', { class: 'row end' }, h('button', { class: 'btn', type: 'button', onclick: () => call('cancel_analysis') }, tr('분석 취소')))))];
}
function summaryBlocks(r) {
  return [
    r.summary && h('p', { style: 'white-space:pre-wrap' }, r.summary),
    r.key_points && r.key_points.length > 0 && [h('h3', {}, tr('주요 논의')), h('ul', { class: 'bullets' }, r.key_points.map((x) => h('li', {}, x)))],
    r.decisions && r.decisions.length > 0 && [h('h3', {}, tr('결정 사항')), h('ul', { class: 'bullets' }, r.decisions.map((x) => h('li', {}, x)))],
  ];
}
function failedBlock(failed) {
  if (!failed || !failed.length) return null;
  return h('details', { class: 'callout error', style: 'display:block' },
    h('summary', {}, tr('읽지 못한 항목 {n}개 — 나머지로 정리했습니다', { n: failed.length })),
    h('ul', { class: 'bullets', style: 'margin-top:8px' }, failed.slice(0, 200).map(failedItem)));
}
const failedItem = (f) => h('li', {}, `${trMsg(f.name)}: ${trMsg(f.reason)}`);
// ---------- 화자 이름 바꾸기 ----------
const SPEAKER_RE = /(?:화자|Speaker|話者|说话人|發言者|发言人)\s?(?:[A-Z]|\d{1,2})(?![A-Za-z0-9])/g;
/** 요약과 일감 제안에 나온 화자 표시("화자 A" 등)를 나온 순서대로 모은다. */
function speakerLabels(rv) {
  const text = JSON.stringify([rv.doc.title, rv.doc.result, rv.items]);
  return [...new Set(text.match(SPEAKER_RE) || [])].slice(0, 30);
}
function renameLabel(text, from, to) {
  if (typeof text !== 'string' || !text.includes(from)) return text;
  return text.replace(new RegExp(from.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '(?![A-Za-z0-9])', 'g'), () => to);
}
function speakerPanel(rv) {
  const labels = speakerLabels(rv);
  if (!labels.length) return null;
  const inputs = labels.map((l) => h('input', { class: 'input', maxlength: '60', placeholder: tr('이름'), 'aria-label': tr('{label}의 이름', { label: l }) }));
  const apply = h('button', { class: 'btn', type: 'submit' }, tr('이름 적용'));
  const form = h('form', { class: 'panel' },
    h('h2', {}, tr('화자 이름')),
    h('p', { class: 'hint' }, tr('목소리로 구분한 화자에 이름을 붙이면 요약과 일감 제안에 한 번에 반영됩니다.')),
    h('div', { class: 'speakers' }, labels.map((l, i) => h('label', { class: 'speaker' }, h('span', {}, l), inputs[i]))),
    h('div', { class: 'row end' }, apply));
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const names = labels.map((l, i) => ({ from: l, to: inputs[i].value.trim() })).filter((n) => n.to && n.to !== n.from);
    if (!names.length || apply.disabled) return;
    apply.disabled = true;
    try {
      const doc = await call('rename_speakers', { doc: rv.doc.id, names });
      rv.doc = doc;
      // 화면에서 고치던 제안(제목·담당자 수정, 체크 여부)은 그대로 두고 화자 표시만 바꾼다.
      for (const it of rv.items) for (const k of ['title', 'description', 'assignee', 'evidence'])
        for (const n of names) it[k] = renameLabel(it[k], n.from, n.to);
      const i = state.docs.findIndex((d) => d.id === doc.id);
      if (i >= 0) state.docs[i] = doc;
      toast(tr('화자 이름을 바꿨습니다.'));
      render();
    } catch { apply.disabled = false; }
  });
  return form;
}

function viewReview() {
  const rv = state.inbox.review, r = rv.doc.result;
  const submit = h('button', { class: 'btn primary', type: 'button' });
  const sync = () => { const n = rv.items.filter((i) => i.checked).length; submit.textContent = tr('선택한 {n}개 일감 등록', { n }); submit.disabled = n === 0; };
  /** 검토를 닫는다. 방금 넣은 자료를 정리한 결과일 때만 입력 칸을 비운다. 정리 기록에서 연 예전 제안이면 쓰던 글과 파일을 건드리지 않는다. */
  const close = () => {
    const ib = state.inbox;
    if (rv.fromJob) { Object.assign(ib, { text: '', paths: [], scan: null, project: null }); rec.lost = 0; saveDraft(); }
    ib.review = ib.next || null; ib.next = null;
  };
  submit.addEventListener('click', async () => {
    if (submit.disabled) return;
    submit.disabled = true;
    try {
      const tasks = rv.items.filter((i) => i.checked).map((i) => ({
        title: i.title, description: [i.description, i.evidence && tr('근거: {e}', { e: i.evidence })].filter(Boolean).join('\n\n'),
        assignee: i.assignee || '', due_date: i.due_date || null, due_time: i.due_time || null, priority: i.priority, status: 'todo' }));
      const n = await call('accept_tasks', { doc: rv.doc.id, tasks });
      toast(tr('일감 {n}개를 등록했습니다.', { n }));
      if (rv.doc.project_id != null) state.project = rv.doc.project_id;
      close(); state.view = 'board'; refresh();
    } catch { sync(); }
  });
  sync();
  const rows = rv.items.map((it) => {
    const row = h('div', { class: 'prop' + (it.checked ? '' : ' off') });
    row.append(
      h('input', { type: 'checkbox', checked: it.checked, 'aria-label': tr('{title} 등록', { title: it.title }), onchange: (e) => { it.checked = e.target.checked; row.classList.toggle('off', !it.checked); sync(); } }),
      h('div', { class: 'prop-fields' },
        h('input', { class: 'input', value: it.title, maxlength: '200', 'aria-label': tr('일감 제목'), oninput: (e) => { it.title = e.target.value; } }),
        h('input', { class: 'input', type: 'date', value: it.due_date || '', 'aria-label': tr('마감일'), onchange: (e) => { it.due_date = e.target.value || null; } }),
        h('input', { class: 'input', value: it.assignee || '', placeholder: tr('담당자'), maxlength: '60', 'aria-label': tr('담당자'), oninput: (e) => { it.assignee = e.target.value; } }),
        select(PRIORITY(), it.priority, { 'aria-label': tr('우선순위'), onchange: (e) => { it.priority = e.target.value; } })),
      it.evidence && h('div', { class: 'evidence' }, it.evidence));
    return row;
  });
  return [
    head(tr('AI 정리 결과 확인')),
    h('div', { class: 'stack' },
      failedBlock(rv.failed),
      h('div', { class: 'panel' },
        h('div', { class: 'row between' }, h('h2', {}, rv.doc.title), h('span', { class: 'ai-mark' }, tr('{ai}가 작성', { ai: PROVIDER[rv.doc.provider] || 'AI' }))),
        summaryBlocks(r)),
      speakerPanel(rv),
      h('div', { class: 'panel' },
        h('div', { class: 'row between' },
          h('h2', {}, tr('일감 제안 {n}개', { n: rv.items.length })),
          h('span', { class: 'hint' }, tr('{project}에 등록 · 고쳐서 등록할 수 있습니다', { project: projectName(rv.doc.project_id) }))),
        rows.length ? rows : h('p', { class: 'hint' }, tr('이 자료에서는 해야 할 일을 찾지 못했습니다. 요약은 정리 기록에 저장됐습니다.')),
        h('div', { class: 'row end' },
          h('button', { class: 'btn', type: 'button', onclick: () => { close(); render(); } }, rows.length ? tr('등록하지 않고 닫기') : tr('닫기')),
          rows.length > 0 && submit))),
  ];
}

// ---------- 정리 기록 ----------
/** 정리 기록의 일감 제안을 연다. 방금 끝난 정리의 제안이면 새로 만들지 않고 그것을 연다. 새로 만들면 등록한 뒤에 같은 제안이 또 나온다. */
function openReview(d) {
  const ib = state.inbox, both = [ib.review, ib.next].filter(Boolean);
  const same = both.find((rv) => rv.doc.id === d.id);
  // 보던 것이 방금 끝난 정리의 제안이면 닫은 뒤에 이어서 나오게 둔다. 그것을 닫아야 입력 칸이 비워진다.
  ib.next = both.find((rv) => rv !== same && rv.fromJob) || null;
  ib.review = same || buildReview(d, []);
  go('inbox');
}
function viewDocs() {
  const docs = state.docs.filter(inScope);
  if (!docs.length) {
    return [head(tr('정리 기록')), h('div', { class: 'empty' }, h('div', {}, tr('AI로 정리한 요약이 여기에 쌓입니다.')),
      h('button', { class: 'btn', type: 'button', onclick: () => go('inbox') }, tr('AI 정리로 가기')))];
  }
  return [head(tr('정리 기록')), h('div', { class: 'stack' }, docs.map((d) => {
    const r = d.result || {}, pending = !d.accepted && (r.tasks || []).length;
    return h('article', { class: 'doc' },
      h('div', { class: 'row between' }, h('h2', {}, d.title),
        h('div', { class: 'row' },
          pending > 0 && h('button', { class: 'btn', type: 'button', onclick: () => openReview(d) }, tr('일감 제안 {n}개 확인', { n: pending })),
          confirmButton(tr('삭제'), tr('정말 삭제'), async () => {
            await call('delete_doc', { id: d.id });
            const ib = state.inbox;
            for (const k of ['review', 'next']) if (ib[k] && ib[k].doc.id === d.id) ib[k] = null; // 지운 기록의 제안은 등록할 수 없다
            if (!ib.review) { ib.review = ib.next || null; ib.next = null; } // 기다리던 제안이 있으면 앞으로 옮긴다. 숨은 채 두면 나중에 닫을 때 새로 쓴 글이 지워진다
            toast(tr('기록을 삭제했습니다. 등록한 일감은 남아 있습니다.')); refresh(); }))),
      h('div', { class: 'meta' },
        h('span', {}, d.created_at.slice(0, 16)), h('span', { class: 'tag' }, KIND()[d.kind] || d.kind), h('span', {}, trMsg(d.source_label)),
        h('span', { class: 'ai-mark' }, tr('{ai}가 작성', { ai: PROVIDER[d.provider] || 'AI' })),
        d.task_count > 0 && h('span', {}, tr('등록한 일감 {n}개', { n: d.task_count })),
        state.project === 'all' && d.project_id != null && h('span', { class: 'tag project' }, projectName(d.project_id))),
      r.summary && h('p', { style: 'white-space:pre-wrap' }, r.summary),
      ((r.key_points || []).length > 0 || (r.decisions || []).length > 0 || (d.failed || []).length > 0) && h('details', {},
        h('summary', {}, tr('주요 논의와 결정 사항 보기')),
        summaryBlocks({ key_points: r.key_points, decisions: r.decisions }),
        (d.failed || []).length > 0 && [h('h3', {}, tr('읽지 못한 항목 {n}개', { n: d.failed.length })),
          h('ul', { class: 'bullets' }, d.failed.slice(0, 200).map(failedItem))]));
  }))];
}

// ---------- 설정 ----------
// 설정 화면의 모델 상태 칸을 고치는 함수, 받은 모델을 양식에 옮기는 함수, 양식에서 "이 컴퓨터"를 골라 두었는지 알려 주는 함수.
// 화면을 그릴 때마다 viewSettings가 새로 정하므로, 받는 동안 화면을 옮겨 다녀도 지금 보이는 양식을 고친다.
let drawModel = () => {}, syncForm = () => {}, formLocal = () => false;
const okTag = (text) => h('span', { class: 'tag ok' }, text);
/** 받아쓰기 모델을 내려받고, 받은 모델을 바로 쓰도록 설정에 저장한다. 성공하면 true. */
async function fetchModel(id) {
  if (state.dl) return false;
  const size = (state.models.find((x) => x.id === id) || {}).size || 0;
  const wantLocal = () => state.view === 'settings' && formLocal();
  const dl = state.dl = { id, done: 0, total: size, local: wantLocal() };
  const draw = () => { drawModel(); drawMic(); };
  draw();
  let ok = false;
  try {
    await call('download_model', { id });
    // 다른 받아쓰기 수단이 없거나 설정에서 "이 컴퓨터"를 골라 둔 채 받았으면 받아쓰기도 이 컴퓨터로 바꾼다.
    // 반대로 AI로 보내는 쪽으로는 여기서 바꾸지 않는다. 그쪽은 사용자가 "설정 저장"을 눌러야만 바뀐다.
    const cur = state.settings;
    const local = !(cur.has_openai_key || cur.has_gemini_key) || dl.local || wantLocal();
    useSettings(await call('save_settings', { keys: {}, settings: { ...cur, lang: I18N.lang, local_model: id, transcriber: local ? 'local' : cur.transcriber } }));
    syncForm(id, local && cur.transcriber !== 'local');
    toast(tr('받아쓰기 모델을 받았습니다.'));
    ok = true;
  } catch { /* call()이 이미 알렸다 */ }
  state.dl = null;
  try { state.models = await call('local_models'); } catch { /* call()이 이미 알렸다 */ }
  draw();
  return ok;
}
const dlPct = (dl) => (dl.total ? Math.floor((dl.done / dl.total) * 100) : 0);
const dlText = (dl) => tr('받는 중 {p}% · {a} / {b}MB', { p: dlPct(dl), a: Math.round(dl.done / 1e6), b: Math.round(dl.total / 1e6) });
const MODEL_OPTIONS = () => [['small', tr('기본 · 약 190MB')], ['turbo', tr('고품질 · 약 570MB (느린 PC에서는 글이 늦게 올라옵니다)')]];
function viewSettings() {
  const s = state.settings;
  const keyInput = () => h('input', { class: 'input', type: 'password', autocomplete: 'off', spellcheck: 'false' });
  const f = {
    lang: select(I18N.LANGS, I18N.lang),
    provider: select(Object.entries(PROVIDER), s.provider),
    // 모델을 받는 중에 고른 것도 따른다. "이 컴퓨터"를 골랐다가 되돌렸으면, 다 받은 뒤에 "이 컴퓨터"로 바꾸지 않는다.
    transcriber: select([['openai', 'OpenAI'], ['gemini', 'Gemini'], ['local', tr('이 컴퓨터 (API 키 없이)')]], s.transcriber,
      { onchange: () => { if (state.dl) state.dl.local = formLocal(); } }),
    local_model: select(MODEL_OPTIONS(), s.local_model || 'small', { onchange: () => drawModel() }),
    local_lang: select([['', tr('화면 언어와 같게')], ['auto', tr('자동 감지 (받아쓰는 시간이 두 배쯤)')], ...I18N.LANGS], s.local_lang || ''),
    claude_key: keyInput(), openai_key: keyInput(), gemini_key: keyInput(),
    claude_model: h('input', { class: 'input', value: s.claude_model }),
    openai_model: h('input', { class: 'input', value: s.openai_model }),
    openai_transcribe_model: h('input', { class: 'input', value: s.openai_transcribe_model }),
    openai_diarize_model: h('input', { class: 'input', value: s.openai_diarize_model || '' }),
    gemini_model: h('input', { class: 'input', value: s.gemini_model }),
  };
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, tr('설정 저장'));
  // 모델 상태 칸만 따로 다시 그린다. 폼 전체를 다시 그리면 입력하던 API 키가 지워지기 때문이다.
  const modelBox = h('div', { class: 'field', id: 'model-box' });
  drawModel = () => {
    const id = f.local_model.value, m = state.models.find((x) => x.id === id) || { ready: false };
    const dl = state.dl;
    modelBox.replaceChildren(h('span', {}, tr('상태')),
      dl ? h('div', { class: 'row' },
          dl.id === id && h('progress', { id: 'model-bar', max: '100', value: String(dlPct(dl)), 'aria-label': tr('모델 받는 중') }),
          dl.id === id ? h('span', { class: 'hint', id: 'model-dl' }, dlText(dl)) : h('span', { class: 'hint' }, tr('다른 모델을 받는 중입니다.')),
          h('button', { class: 'btn', type: 'button', onclick: () => invoke('cancel_model_download') }, tr('취소')))
        : m.bundled ? h('div', { class: 'row' }, okTag(tr('앱에 포함됨')))
        : m.ready ? h('div', { class: 'row' }, okTag(tr('받아 둠')),
          confirmButton(tr('모델 지우기'), tr('정말 지우기'), async () => {
            await call('delete_model', { id }); state.models = await call('local_models'); useSettings(await call('get_settings')); drawModel(); }))
        : h('div', { class: 'row' },
          h('span', { class: 'tag' }, tr('아직 받지 않음')),
          !s.stt_local_reason && h('button', { class: 'btn', type: 'button', onclick: () => fetchModel(id) }, tr('모델 받기'))));
  };
  drawModel();
  formLocal = () => f.transcriber.value === 'local';
  syncForm = (model, local) => { f.local_model.value = model; if (local) f.transcriber.value = 'local'; };
  const section = (p, extra) => {
    const mark = h('div'), clear = h('div');
    // 키를 지운 뒤에는 그 키의 표시만 고친다. 화면을 다시 그리면 저장하지 않은 다른 칸의 값이 지워진다.
    const draw = () => {
      const has = state.settings[`has_${p}_key`];
      mark.replaceChildren(has ? okTag(tr('키 저장됨')) : h('span', { class: 'tag' }, tr('키 없음')));
      f[`${p}_key`].placeholder = has ? tr('저장됨 · 바꾸려면 새 키 입력') : tr('API 키 붙여넣기');
      clear.hidden = !has;
      clear.replaceChildren(confirmButton(tr('저장된 키 지우기'), tr('정말 지우기'), async () => {
        useSettings(await call('save_settings', { settings: { ...state.settings, lang: I18N.lang }, keys: { [p]: '' } }));
        toast(tr('{p} 키를 지웠습니다.', { p: PROVIDER[p] })); draw(); }));
    };
    draw();
    return h('div', { class: 'panel' },
      h('div', { class: 'row between' }, h('h2', {}, PROVIDER[p]), mark),
      h('div', { class: 'grid2' }, field(tr('API 키'), f[`${p}_key`]), field(tr('모델 이름'), f[`${p}_model`])),
      extra, clear);
  };
  const form = h('form', { class: 'stack' },
    h('div', { class: 'panel' },
      h('div', { class: 'grid2' }, field(tr('언어 (Language)'), f.lang), h('span')),
      h('p', { class: 'hint' }, tr('화면과 AI가 쓰는 요약·일감의 언어입니다.'))),
    h('div', { class: 'panel' },
      h('div', { class: 'grid2' }, field(tr('기본으로 쓸 AI'), f.provider), field(tr('녹음 받아쓰기'), f.transcriber)),
      h('p', { class: 'hint' }, tr('마이크로 말한 내용을 어디서 받아쓸지 고릅니다. 녹음 파일은 OpenAI와 Gemini만 받아쓸 수 있습니다. 그래서 "이 컴퓨터"를 골라도 AI 정리에 넣은 녹음 파일은 키가 있는 쪽으로 보냅니다. 요약과 일감 추출은 어느 AI로든 됩니다.'))),
    h('div', { class: 'panel' },
      h('h2', {}, tr('이 컴퓨터에서 받아쓰기')),
      h('p', { class: 'hint' }, state.models.some((m) => m.bundled)
        ? tr('마이크 받아쓰기를 API 키 없이 이 컴퓨터 안에서 처리합니다. 소리는 밖으로 나가지 않습니다. 화자 구분은 되지 않습니다.')
        : tr('마이크 받아쓰기를 API 키 없이 이 컴퓨터 안에서 처리합니다. 소리는 밖으로 나가지 않습니다. 모델을 처음 한 번 내려받아야 하고, 화자 구분은 되지 않습니다.')),
      s.stt_local_reason && h('div', { class: 'callout' }, trMsg(s.stt_local_reason)),
      h('div', { class: 'grid2' }, field(tr('받아쓰기 모델'), f.local_model), modelBox),
      h('div', { class: 'grid2' }, field(tr('말하는 언어'), f.local_lang), h('span'))),
    section('claude'),
    section('openai', [h('div', { class: 'grid2' }, field(tr('받아쓰기 모델 이름'), f.openai_transcribe_model), field(tr('화자 구분 모델 이름'), f.openai_diarize_model)),
      h('p', { class: 'hint' }, tr('녹음 파일을 받아쓸 때 말하는 사람을 화자 A, B로 구분합니다. 비워 두면 구분하지 않습니다. Gemini는 따로 설정하지 않아도 구분합니다.'))]),
    section('gemini'),
    h('div', { class: 'row between' },
      h('span', { class: 'hint' }, tr('API 키는 이 컴퓨터의 보안 저장소(Windows 자격 증명 관리자, macOS 키체인)에만 저장됩니다.')), saveBtn));
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (saveBtn.disabled) return;
    saveBtn.disabled = true;
    const keys = {};
    for (const p of Object.keys(PROVIDER)) { const v = f[`${p}_key`].value.trim(); if (v) keys[p] = v; }
    try {
      if (state.dl) state.dl.local = formLocal(); // 모델을 받는 중이면, 다 받은 뒤에도 지금 저장하는 선택을 따른다
      useSettings(await call('save_settings', { keys, settings: { ...state.settings, lang: f.lang.value,
        provider: f.provider.value, transcriber: f.transcriber.value, local_model: f.local_model.value, local_lang: f.local_lang.value, claude_model: f.claude_model.value,
        openai_model: f.openai_model.value, openai_transcribe_model: f.openai_transcribe_model.value, openai_diarize_model: f.openai_diarize_model.value.trim(), gemini_model: f.gemini_model.value } }));
      if (f.lang.value !== I18N.lang) { I18N.setLang(f.lang.value); I18N.applyStatic(); }
      toast(tr('설정을 저장했습니다.')); render();
    } catch { saveBtn.disabled = false; }
  });
  return [h('div', { class: 'head' }, h('h1', {}, tr('설정'))), form, connectPanel(), aboutPanel()];
}

// ---------- 그리기 ----------
function projectActions() {
  if (typeof state.project !== 'number' || state.view === 'settings' || state.view === 'inbox') return null;
  const p = state.projects.find((x) => x.id === state.project);
  if (!p) return null;
  return h('div', { class: 'row', style: 'margin-top:24px' },
    h('button', { class: 'btn ghost', type: 'button', onclick: () => openProject(p) }, tr('프로젝트 이름 바꾸기')),
    confirmButton(tr('프로젝트 삭제'), tr('삭제 확인 · 일감은 미분류로 남습니다'), async () => {
      await call('delete_project', { id: p.id }); state.project = 'all'; toast(tr('프로젝트를 삭제했습니다.')); refresh(); }));
}
// 화면에 나온 자료와 마지막으로 그린 자료. 달라졌을 때만 다시 그린다. 그대로인데 그리면 쓰던 칸과 초점을 잃는다.
// 날이 바뀌어도 "오늘"과 "지남"을 다시 그려야 하므로 날짜도 넣는다.
const shown = () => JSON.stringify([today(), state.projects, state.tasks, state.docs]);
const notesKey = () => JSON.stringify(state.notes.map((n) => [n.id, n.done]));
let drawn = '', drawnNotes = '';
let stale = false; // 대화상자가 열려 있어 새로 고치지 못한 것이 있는지. 대화상자가 닫히면 다시 본다
function render() {
  drawn = shown(); drawnNotes = notesKey();
  document.querySelectorAll('.ghost-card').forEach((g) => g.remove()); // 끌던 중에 다시 그리면 따라다니던 카드가 남는다
  renderSide();
  const view = { board: viewBoard, calendar: viewCalendar, inbox: viewInbox, docs: viewDocs, settings: viewSettings }[state.view];
  $('main').replaceChildren(...[view(), projectActions()].flat(Infinity).filter(Boolean));
}

// ---------- 이벤트 ----------
// 이 앱은 웹 화면으로 그려진다. 새로 고침을 하면 녹음과 분석, 검토하던 내용이 사라지므로 막는다.
// 브라우저 단축키는 tauri.conf.json의 browserAcceleratorKeys로도 꺼 두지만 윈도우에만 듣는다.
document.addEventListener('keydown', (e) => {
  if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) e.preventDefault();
  if (up.busy && e.key === 'Escape') e.preventDefault(); // 업데이트를 받는 동안에는 대화상자를 닫을 수 없다
}, true);
// 빈 곳에서 오른쪽 단추를 누르면 나오는 메뉴에도 "새로 고침"이 있다. 글을 고치거나 복사할 때만 메뉴를 띄운다.
document.addEventListener('contextmenu', (e) => {
  const sel = getSelection();
  if (!e.target.closest('input, textarea') && !(sel && !sel.isCollapsed && sel.containsNode(e.target, true))) e.preventDefault();
});
async function init() {
  $('add-project').addEventListener('click', () => openProject(null));
  const wt = $('widget-toggle');
  const setWidget = (on) => { state.widgetOn = !!on; renderSide(); };
  if (T) invoke('widget_is_open').then(setWidget);
  wt.addEventListener('click', async () => {
    if (!T) return toast(tr('위젯은 설치된 앱에서만 됩니다.'));
    const on = await call('toggle_widget');
    setWidget(on);
    if (on) toast(tr('위젯을 켰습니다. 이 창을 닫아도 위젯은 남아 있습니다.'));
  });
  // 다른 프로그램(Claude 연결 등)이 일감이나 기록을 바꿨을 수 있으니 창으로 돌아올 때 다시 불러온다.
  const typing = () => !!document.querySelector('dialog[open]');
  // 대화상자를 쓰는 중이거나 AI 정리 화면에서 분석·검토 중일 때만 건드리지 않는다. 다른 화면을 보고 있으면 검토를 열어 두었어도 새로 고친다.
  const busy = () => typing() || (state.view === 'inbox' && (state.inbox.job || state.inbox.review));
  const sync = async () => {
    if (typing()) stale = true;
    if (busy() || !state.settings) return;
    try { await loadAll(); } catch { return; /* call()이 이미 알렸다 */ }
    if (typing()) stale = true;
    if (busy()) return renderSide();
    // 글이나 키를 입력하는 화면은 옆 메뉴만 고친다. AI 정리는 넘긴 글이 바뀌었을 때(Claude가 정리를 끝냈을 때)만 다시 그린다.
    const redraw = state.view === 'settings' ? false : state.view === 'inbox' ? notesKey() !== drawnNotes : shown() !== drawn;
    if (redraw) render(); else renderSide();
  };
  for (const id of ['task-dialog', 'project-dialog']) $(id).addEventListener('close', () => { if (stale) { stale = false; sync(); } });
  window.addEventListener('focus', () => {
    hidden = false;
    if (T) invoke('widget_is_open').then(setWidget); // 위젯의 닫기 단추로 닫았을 수 있다
    sync();
  });
  await listen('model-progress', ({ payload: p }) => {
    if (!state.dl || state.dl.id !== p.id) return;
    Object.assign(state.dl, { done: p.done, total: p.total });
    // 칸을 새로 그리면 "취소"를 누르는 도중에 단추가 바뀌므로 글과 막대만 고친다.
    for (const id of ['mic-dl', 'model-dl']) { const el = $(id); if (el) el.textContent = dlText(state.dl); }
    const bar = $('model-bar');
    if (bar) bar.value = dlPct(state.dl);
  });
  await listen('main-hidden', () => { hidden = true; if (rec.on) stopRec(); });
  await listen('tasks-changed', async () => {
    if (T) invoke('widget_is_open').then(setWidget);
    // 입력 중인 화면을 건드리지 않도록 보드·캘린더에서만 다시 그린다.
    if (typing()) { stale = true; return; }
    if (!['board', 'calendar'].includes(state.view)) return;
    await loadAll(); render();
  });
  await listen('job-progress', ({ payload: p }) => {
    const j = state.inbox.job;
    if (!j) return;
    const stageChanged = j.stage !== p.stage;
    Object.assign(j, { stage: p.stage, done: p.done, total: p.total, message: p.message });
    if (state.view === 'inbox' && !state.inbox.review) (stageChanged || !$('job-bar')) ? render() : (() => {
      $('job-bar').style.width = (p.total ? Math.round((p.done / p.total) * 100) : 0) + '%';
      $('job-count').textContent = p.total ? `${num(p.done)} / ${num(p.total)}` : '';
      $('job-msg').textContent = $('job-msg').textContent.split(' — ')[0] + ' — ' + trMsg(p.message);
    })();
  });
  await listen('job-done', async ({ payload: p }) => {
    const ib = state.inbox;
    ib.job = null;
    try { await loadAll(); } catch { /* call()이 이미 알렸다 */ }
    const doc = state.docs.find((d) => d.id === p.doc_id), open = ib.review;
    const rv = doc ? { ...buildReview(doc, p.failed), fromJob: true } : null;
    // 정리 기록에서 연 예전 제안을 고치는 중이면, 그것을 닫은 뒤에 이어서 보여 준다.
    if (open) ib.next = rv; else ib.review = rv;
    // 설정에 키를 넣거나 대화상자를 쓰는 중이면 화면을 옮기지 않는다. 옮기면 쓰던 내용이 지워진다.
    // 끝나기를 기다리던 화면이면 대화상자가 열려 있어도 그 뒤에 바로 그린다. 그러지 않으면 "정리하는 중"에 멈춰 보인다.
    if (typing()) stale = true;
    if (open || state.view === 'settings' || (typing() && state.view !== 'inbox')) { toast(tr('정리가 끝났습니다. AI 정리에서 일감 제안을 확인해 주세요.')); return renderSide(); }
    state.view = 'inbox';
    toast(tr('정리가 끝났습니다. 일감 제안을 확인해 주세요.'));
    render();
  });
  await listen('job-error', ({ payload: p }) => {
    state.inbox.job = null;
    toast(trMsg(p.message), p.message !== CANCELLED);
    if (state.view === 'inbox' && !state.inbox.review) render(); else renderSide();
  });
  $('update-btn').addEventListener('click', installUpdate);
  $('rec-stop').addEventListener('click', stopRec);
  $('update-dialog').addEventListener('cancel', (e) => e.preventDefault());
  await listen('update-progress', ({ payload: p }) => {
    const bar = $('update-bar');
    if (!bar || !p.total) return;
    bar.value = Math.min(100, Math.round((p.done / p.total) * 100));
    $('update-msg').textContent = tr('내려받는 중… {p}%', { p: bar.value });
  });
  invoke('app_info').then((a) => {
    up.app = a;
    if (state.view === 'settings') render();
    // 시작하고 잠시 뒤에 한 번만 조용히 확인한다. 설치는 사용자가 버튼을 눌러야 한다.
    if (a.updater) setTimeout(() => checkUpdate(true), 3000);
  }).catch(() => {});
  await listen('tauri://drag-enter', () => { if (keyed().length && !up.busy) $('drop-veil').hidden = false; });
  await listen('tauri://drag-leave', () => { $('drop-veil').hidden = true; });
  await listen('tauri://drag-drop', ({ payload }) => {
    $('drop-veil').hidden = true;
    if (up.busy) return;
    if (state.inbox.job || state.inbox.review) return toast(tr('진행 중인 정리를 마친 뒤에 파일을 넣어 주세요.'));
    if (!keyed().length) return toast(tr('파일은 API 키가 있어야 읽을 수 있습니다. 설정에서 키를 입력해 주세요.'), true);
    state.view = 'inbox';
    addPaths(payload.paths);
    render();
  });
  try {
    // 지난번에 쓰다 만 글이 있으면 입력 칸에 되살린다.
    state.inbox.text = (await call('get_draft')) || state.inbox.text;
    await refresh();
    // 저장된 언어가 있으면 그것을 따르고, 없으면(첫 실행) OS 언어를 기록해 AI 결과 언어도 맞춘다.
    const saved = state.settings.lang;
    if (saved && saved !== I18N.lang) { I18N.setLang(saved); I18N.applyStatic(); render(); }
    else if (!saved && T) invoke('set_lang', { lang: I18N.lang }).catch(() => {});
  }
  catch { $('main').replaceChildren(h('div', { class: 'callout error' }, h('span', {}, tr('데이터를 불러오지 못했습니다.')),
    h('button', { class: 'btn', type: 'button', onclick: () => location.reload() }, tr('다시 시도')))); }
}
init();
