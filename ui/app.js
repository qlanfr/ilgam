'use strict';
// 사용자·AI가 만든 문자열은 전부 textContent로만 넣는다(innerHTML 사용 금지).

const T = window.__TAURI__;
const invoke = T ? T.core.invoke : window.__MOCK__.invoke;
const listen = T ? T.event.listen : window.__MOCK__.listen;

const STATUS = [['todo', '할 일'], ['doing', '진행 중'], ['done', '완료']];
const PRIORITY = [['high', '높음'], ['medium', '보통'], ['low', '낮음']];
const PROVIDER = { claude: 'Claude', openai: 'OpenAI', gemini: 'Gemini' };
const KIND = { auto: '자동 판단', kakao: '카톡 대화', transcript: '회의 녹취록' };
const VIEWS = [['board', '보드'], ['calendar', '캘린더'], ['inbox', 'AI 정리'], ['docs', '정리 기록'], ['settings', '설정']];
const DOW = ['일', '월', '화', '수', '목', '금', '토'];

const now = new Date();
const state = {
  view: 'board',
  project: 'all', // 'all' | 'none' | 프로젝트 id
  projects: [], tasks: [], docs: [], settings: null,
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
const num = (n) => Number(n).toLocaleString('ko-KR');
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
  catch (e) { toast(typeof e === 'string' ? e : '요청을 처리하지 못했습니다.', true); throw e; }
}
/** 한 번 누르면 확인 문구로 바뀌고, 다시 눌러야 실행되는 삭제 버튼. */
function confirmButton(text, armedText, run) {
  const b = h('button', { class: 'btn danger', type: 'button' }, text);
  let timer;
  b.addEventListener('click', () => {
    if (!b.classList.contains('armed')) {
      b.classList.add('armed'); b.textContent = armedText;
      timer = setTimeout(() => { b.classList.remove('armed'); b.textContent = text; }, 4000);
      return;
    }
    clearTimeout(timer); b.disabled = true; run();
  });
  return b;
}

const projectName = (id) => (state.projects.find((p) => p.id === id) || {}).name || '미분류';
const scopeName = () => state.project === 'all' ? '전체 프로젝트' : state.project === 'none' ? '미분류' : projectName(state.project);
const inScope = (x) => state.project === 'all' || (state.project === 'none' ? x.project_id == null : x.project_id === state.project);
const scopeProjectId = () => (typeof state.project === 'number' ? state.project : null);
const projectOptions = () => [['', '미분류'], ...state.projects.map((p) => [String(p.id), p.name])];

function dueInfo(t) {
  if (!t.due_date) return null;
  const d = parseDate(t.due_date);
  const days = Math.round((d - parseDate(today())) / 86400000);
  const text = `${d.getMonth() + 1}/${d.getDate()} (${DOW[d.getDay()]})${t.due_time ? ' ' + t.due_time : ''}`;
  if (t.status === 'done') return { text, cls: '' };
  if (days < 0) return { text: `${text} · ${-days}일 지남`, cls: 'late' };
  if (days === 0) return { text: `${text} · 오늘`, cls: 'soon' };
  if (days <= 3) return { text: `${text} · D-${days}`, cls: 'soon' };
  return { text: `${text} · D-${days}`, cls: '' };
}

// ---------- 데이터 ----------
async function loadAll() {
  [state.projects, state.tasks, state.docs, state.settings] = await Promise.all([
    call('list_projects'), call('list_tasks'), call('list_docs'), call('get_settings'),
  ]);
  if (typeof state.project === 'number' && !state.projects.some((p) => p.id === state.project)) state.project = 'all';
}
async function refresh() { await loadAll(); render(); }

// ---------- 사이드바 ----------
function renderSide() {
  $('nav').replaceChildren(...VIEWS.map(([id, name]) =>
    h('button', { class: 'side-item', type: 'button', 'aria-current': state.view === id ? 'true' : null, onclick: () => go(id) }, h('span', {}, name))));
  const open = (pred) => state.tasks.filter((t) => t.status !== 'done' && pred(t)).length;
  const item = (key, name, count) =>
    h('button', { class: 'side-item', type: 'button', 'aria-current': state.project === key ? 'true' : null,
      onclick: () => { state.project = key; state.filter.assignee = ''; render(); } },
      h('span', {}, name), h('span', { class: 'count', title: '끝나지 않은 일감' }, num(count)));
  const rows = [item('all', '전체', open(() => true))];
  for (const p of state.projects) rows.push(item(p.id, p.name, p.open_count));
  if (state.projects.length && state.tasks.some((t) => t.project_id == null)) rows.push(item('none', '미분류', open((t) => t.project_id == null)));
  $('projects').replaceChildren(...rows);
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
    'aria-label': `${t.title}, ${label(STATUS, t.status)}. 열어서 수정` },
    h('div', { class: 'card-title' }, t.title),
    h('div', { class: 'meta' },
      due && h('span', { class: 'tag ' + due.cls }, due.text),
      t.priority !== 'medium' && h('span', { class: 'tag ' + t.priority }, '우선순위 ' + label(PRIORITY, t.priority)),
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
    board.replaceChildren(...STATUS.map(([status, name]) => {
      const list = tasks.filter((t) => t.status === status);
      return h('section', { class: 'col', 'data-status': status, 'aria-label': name },
        h('div', { class: 'col-head' }, h('span', {}, name), h('span', { class: 'count' }, num(list.length))),
        h('div', { class: 'col-body' }, list.length ? list.map(card) : h('div', { class: 'col-empty' }, '일감 없음')));
    }));
  };
  fill();
  const scoped = state.tasks.filter(inScope);
  const people = [...new Set(scoped.map((t) => t.assignee).filter(Boolean))].sort();
  const newBtn = h('button', { class: 'btn primary', type: 'button', onclick: () => openTask(null) }, '새 일감');
  if (!scoped.length) {
    return [head('보드', newBtn), h('div', { class: 'empty' },
      h('div', {}, '아직 일감이 없습니다. 직접 만들거나, 카톡 대화·녹취록을 넣어 한 번에 뽑아 보세요.'),
      h('button', { class: 'btn', type: 'button', onclick: () => go('inbox') }, 'AI 정리로 가기'))];
  }
  return [
    head('보드', newBtn),
    h('div', { class: 'toolbar' },
      h('input', { class: 'input', type: 'search', placeholder: '일감 검색', 'aria-label': '일감 검색', style: 'max-width:260px',
        value: state.filter.q, oninput: (e) => { state.filter.q = e.target.value; fill(); } }),
      people.length > 0 && select([['', '담당자 전체'], ...people.map((p) => [p, p])], state.filter.assignee,
        { 'aria-label': '담당자', style: 'max-width:180px', onchange: (e) => { state.filter.assignee = e.target.value; fill(); } })),
    board,
  ];
}

// ---------- 캘린더 ----------
function viewCalendar() {
  const { y, m } = state.cal;
  const first = new Date(y, m, 1);
  const startDay = new Date(y, m, 1 - first.getDay());
  const byDate = {};
  for (const t of state.tasks.filter((t) => inScope(t) && t.due_date)) (byDate[t.due_date] ||= []).push(t);
  const move = (d) => { const n = new Date(y, m + d, 1); state.cal = { y: n.getFullYear(), m: n.getMonth(), expand: null }; render(); };
  const cells = DOW.map((d) => h('div', { class: 'cal-dow' }, d));
  const todayStr = today();
  for (let i = 0; i < 42; i++) {
    const d = new Date(startDay.getFullYear(), startDay.getMonth(), startDay.getDate() + i);
    const key = ymd(d), list = byDate[key] || [];
    const shown = state.cal.expand === key ? list : list.slice(0, 3);
    cells.push(h('div', { class: 'cal-cell' + (d.getMonth() !== m ? ' other' : '') + (key === todayStr ? ' today' : '') },
      h('button', { class: 'cal-add', type: 'button', 'aria-label': `${d.getMonth() + 1}월 ${d.getDate()}일에 일감 추가`, onclick: () => openTask(null, key) }, d.getDate()),
      shown.map((t) => h('button', { type: 'button', title: t.title,
        class: 'cal-chip' + (t.status === 'done' ? ' done' : key < todayStr ? ' late' : ''), onclick: () => openTask(t) },
        (t.due_time ? t.due_time + ' ' : '') + t.title)),
      list.length > shown.length && h('button', { class: 'cal-more', type: 'button', onclick: () => { state.cal.expand = key; render(); } }, `+${list.length - shown.length}개 더`)));
  }
  const undated = state.tasks.filter((t) => inScope(t) && !t.due_date && t.status !== 'done').length;
  return [
    head('캘린더',
      h('div', { class: 'cal-nav' },
        h('button', { class: 'btn', type: 'button', 'aria-label': '이전 달', onclick: () => move(-1) }, '‹'),
        h('strong', {}, `${y}년 ${m + 1}월`),
        h('button', { class: 'btn', type: 'button', 'aria-label': '다음 달', onclick: () => move(1) }, '›'),
        h('button', { class: 'btn', type: 'button', onclick: () => { state.cal = { y: now.getFullYear(), m: now.getMonth(), expand: null }; render(); } }, '오늘'))),
    h('div', { class: 'cal' }, cells),
    undated > 0 && h('p', { class: 'hint', style: 'margin-top:12px' }, `마감일이 없는 일감 ${num(undated)}개는 보드에서 볼 수 있습니다.`),
  ];
}

// ---------- 일감 대화상자 ----------
function openTask(task, dueDate) {
  const dlg = $('task-dialog');
  const t = task || { title: '', description: '', status: 'todo', priority: 'medium', assignee: '', start_date: '', due_date: dueDate || '', due_time: '', project_id: scopeProjectId() };
  const f = {
    title: h('input', { class: 'input', value: t.title, maxlength: '200', required: true, placeholder: '예: 견적서 보내기' }),
    description: h('textarea', { class: 'input', rows: '4', value: t.description }),
    project_id: select(projectOptions(), t.project_id == null ? '' : t.project_id),
    status: select(STATUS, t.status),
    priority: select(PRIORITY, t.priority),
    assignee: h('input', { class: 'input', value: t.assignee, maxlength: '60' }),
    start_date: h('input', { class: 'input', type: 'date', value: t.start_date || '' }),
    due_date: h('input', { class: 'input', type: 'date', value: t.due_date || '' }),
    due_time: h('input', { class: 'input', type: 'time', value: t.due_time || '' }),
  };
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, task ? '저장' : '일감 만들기');
  const form = h('form', { class: 'dlg', method: 'dialog' },
    h('h2', { id: 'task-dialog-title' }, task ? '일감 수정' : '새 일감'),
    field('제목', f.title),
    field('설명', f.description),
    h('div', { class: 'grid3' }, field('프로젝트', f.project_id), field('상태', f.status), field('우선순위', f.priority)),
    h('div', { class: 'grid2' }, field('담당자', f.assignee), field('시작일', f.start_date)),
    h('div', { class: 'grid2' }, field('마감일', f.due_date), field('마감 시간', f.due_time)),
    h('div', { class: 'dlg-foot' },
      task ? confirmButton('삭제', '정말 삭제', async () => { await call('delete_task', { id: task.id }); dlg.close(); toast('일감을 삭제했습니다.'); refresh(); }) : h('span'),
      h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', onclick: () => dlg.close() }, '취소'), saveBtn)));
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
      dlg.close(); toast(task ? '저장했습니다.' : '일감을 만들었습니다.'); refresh();
    } catch { saveBtn.disabled = false; }
  });
  dlg.replaceChildren(form);
  dlg.showModal();
  f.title.focus();
}

// ---------- 프로젝트 대화상자 ----------
function openProject(project) {
  const dlg = $('project-dialog');
  const name = h('input', { class: 'input', value: project ? project.name : '', maxlength: '40', required: true, placeholder: '예: 신제품 런칭' });
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, project ? '이름 저장' : '프로젝트 만들기');
  const form = h('form', { class: 'dlg', method: 'dialog' },
    h('h2', { id: 'project-dialog-title' }, project ? '프로젝트 이름 바꾸기' : '새 프로젝트'),
    field('이름', name),
    h('div', { class: 'dlg-foot' }, h('span'),
      h('div', { class: 'row' }, h('button', { class: 'btn', type: 'button', onclick: () => dlg.close() }, '취소'), saveBtn)));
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
const keyed = () => Object.keys(PROVIDER).filter((p) => state.settings[`has_${p}_key`]);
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
  if (!T) return toast('파일 선택은 설치된 앱에서만 됩니다.');
  const res = await T.dialog.open({ multiple: true, directory });
  addPaths(Array.isArray(res) ? res : res ? [res] : []);
}
async function startJob() {
  const ib = state.inbox;
  if (ib.job) return;
  ib.job = { id: null, stage: 'read', done: 0, total: 0, message: '준비 중' };
  render();
  try {
    ib.job.id = await call('start_analysis', { input: {
      kind: ib.kind, text: ib.text, paths: ib.paths, provider: inboxProvider(),
      project_id: ib.project === undefined ? null : ib.project } });
  } catch { ib.job = null; render(); }
}
function buildReview(doc, failed) {
  return { doc, failed: failed || [], items: (doc.result.tasks || []).map((t) => ({ ...t, checked: true })) };
}
function viewInbox() {
  const ib = state.inbox;
  if (ib.review) return viewReview();
  if (ib.job) return viewJob();
  if (ib.project === null) ib.project = scopeProjectId();
  const provider = inboxProvider();
  if (!provider) {
    return [head('AI 정리'), h('div', { class: 'callout' },
      h('span', {}, 'AI를 쓰려면 Claude, OpenAI, Gemini 중 하나의 API 키가 필요합니다.'),
      h('button', { class: 'btn', type: 'button', onclick: () => go('settings') }, '설정에서 키 입력'))];
  }
  const sc = ib.scan;
  const startBtn = h('button', { class: 'btn primary', type: 'button', onclick: startJob }, '요약하고 일감 뽑기');
  const sync = () => { startBtn.disabled = !ib.text.trim() && !(sc && sc.total > 0); };
  sync();
  const fileLine = !ib.paths.length ? '카톡 내보내기 파일, 캡처 이미지, 녹음, PDF, 문서를 개수 제한 없이 넣을 수 있습니다. 폴더째 넣어도 됩니다.'
    : !sc ? '파일을 세는 중…'
    : `파일 ${num(sc.total)}개` + [['문서', sc.text], ['이미지', sc.image], ['PDF', sc.pdf], ['녹음', sc.audio]]
        .filter(([, n]) => n).map(([k, n]) => ` · ${k} ${num(n)}`).join('')
      + (sc.skipped ? ` · 지원하지 않는 형식 ${num(sc.skipped)}개 제외` : '');
  return [
    head('AI 정리'),
    h('div', { class: 'stack' },
      h('div', { class: 'panel' },
        h('div', { class: 'row between' },
          h('div', { class: 'seg', role: 'group', 'aria-label': '자료 종류' }, Object.entries(KIND).map(([k, name]) =>
            h('button', { type: 'button', 'aria-pressed': String(ib.kind === k), onclick: () => { ib.kind = k; render(); } }, name))),
          h('span', { class: 'hint' }, '붙여넣기와 파일을 함께 넣어도 됩니다')),
        h('textarea', { class: 'input', rows: '10', 'aria-label': '붙여넣을 내용', value: ib.text,
          placeholder: '카톡 대화나 회의 녹취록을 그대로 붙여넣으세요.',
          oninput: (e) => { ib.text = e.target.value; sync(); } }),
        h('div', { class: 'drop' },
          h('div', {}, h('strong', {}, ib.paths.length ? fileLine : '파일·폴더를 창에 끌어다 놓기'),
            !ib.paths.length && h('div', { class: 'hint' }, fileLine),
            sc && sc.audio > 0 && !(state.settings.has_openai_key || state.settings.has_gemini_key)
              && h('div', { class: 'hint' }, '녹음 파일 받아쓰기는 OpenAI 또는 Gemini 키가 있어야 합니다.')),
          h('div', { class: 'row' },
            h('button', { class: 'btn', type: 'button', onclick: () => pick(false) }, '파일 선택'),
            h('button', { class: 'btn', type: 'button', onclick: () => pick(true) }, '폴더 선택'),
            ib.paths.length > 0 && h('button', { class: 'btn ghost', type: 'button', onclick: () => { ib.paths = []; ib.scan = null; render(); } }, '비우기'))),
        h('div', { class: 'row between' },
          h('div', { class: 'row' },
            field('등록할 프로젝트', select(projectOptions(), ib.project == null ? '' : ib.project,
              { style: 'width:180px', onchange: (e) => { ib.project = e.target.value ? Number(e.target.value) : undefined; } })),
            field('사용할 AI', select(keyed().map((p) => [p, PROVIDER[p]]), provider,
              { style: 'width:140px', onchange: (e) => { ib.provider = e.target.value; } }))),
          startBtn))),
  ];
}
function viewJob() {
  const j = state.inbox.job;
  const stage = { read: '1/3 · 파일 읽기', analyze: '2/3 · AI 분석', merge: '3/3 · 요약 통합' }[j.stage] || '';
  const pct = j.total ? Math.round((j.done / j.total) * 100) : 0;
  return [head('AI 정리'), h('div', { class: 'stack' }, h('div', { class: 'panel' },
    h('h2', {}, '정리하는 중'),
    h('div', { class: 'row between' }, h('span', { id: 'job-msg' }, `${stage} — ${j.message}`),
      h('span', { id: 'job-count', class: 'hint' }, j.total ? `${num(j.done)} / ${num(j.total)}` : '')),
    h('div', { class: 'bar', role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(pct), 'aria-label': '진행률' },
      h('i', { id: 'job-bar', style: `width:${pct}%` })),
    h('p', { class: 'hint' }, '파일이 많으면 시간이 걸립니다. 다른 화면을 봐도 계속 진행됩니다.'),
    h('div', { class: 'row end' }, h('button', { class: 'btn', type: 'button', onclick: () => call('cancel_analysis') }, '분석 취소'))))];
}
function summaryBlocks(r) {
  return [
    r.summary && h('p', { style: 'white-space:pre-wrap' }, r.summary),
    r.key_points && r.key_points.length > 0 && [h('h3', {}, '주요 논의'), h('ul', { class: 'bullets' }, r.key_points.map((x) => h('li', {}, x)))],
    r.decisions && r.decisions.length > 0 && [h('h3', {}, '결정 사항'), h('ul', { class: 'bullets' }, r.decisions.map((x) => h('li', {}, x)))],
  ];
}
function failedBlock(failed) {
  if (!failed || !failed.length) return null;
  return h('details', { class: 'callout error', style: 'display:block' },
    h('summary', {}, `읽지 못한 항목 ${num(failed.length)}개 — 나머지로 정리했습니다`),
    h('ul', { class: 'bullets', style: 'margin-top:8px' }, failed.slice(0, 200).map((f) => h('li', {}, `${f.name}: ${f.reason}`))));
}
function viewReview() {
  const rv = state.inbox.review, r = rv.doc.result;
  const submit = h('button', { class: 'btn primary', type: 'button' });
  const sync = () => { const n = rv.items.filter((i) => i.checked).length; submit.textContent = `선택한 ${num(n)}개 일감 등록`; submit.disabled = n === 0; };
  const close = () => { state.inbox = { ...state.inbox, review: null, text: '', paths: [], scan: null, project: null }; };
  submit.addEventListener('click', async () => {
    if (submit.disabled) return;
    submit.disabled = true;
    try {
      const tasks = rv.items.filter((i) => i.checked).map((i) => ({
        title: i.title, description: [i.description, i.evidence && `근거: ${i.evidence}`].filter(Boolean).join('\n\n'),
        assignee: i.assignee || '', due_date: i.due_date || null, due_time: i.due_time || null, priority: i.priority, status: 'todo' }));
      const n = await call('accept_tasks', { doc: rv.doc.id, tasks });
      toast(`일감 ${num(n)}개를 등록했습니다.`);
      if (rv.doc.project_id != null) state.project = rv.doc.project_id;
      close(); state.view = 'board'; refresh();
    } catch { sync(); }
  });
  sync();
  const rows = rv.items.map((it) => {
    const row = h('div', { class: 'prop' + (it.checked ? '' : ' off') });
    row.append(
      h('input', { type: 'checkbox', checked: it.checked, 'aria-label': `${it.title} 등록`, onchange: (e) => { it.checked = e.target.checked; row.classList.toggle('off', !it.checked); sync(); } }),
      h('div', { class: 'prop-fields' },
        h('input', { class: 'input', value: it.title, maxlength: '200', 'aria-label': '일감 제목', oninput: (e) => { it.title = e.target.value; } }),
        h('input', { class: 'input', type: 'date', value: it.due_date || '', 'aria-label': '마감일', onchange: (e) => { it.due_date = e.target.value || null; } }),
        h('input', { class: 'input', value: it.assignee || '', placeholder: '담당자', maxlength: '60', 'aria-label': '담당자', oninput: (e) => { it.assignee = e.target.value; } }),
        select(PRIORITY, it.priority, { 'aria-label': '우선순위', onchange: (e) => { it.priority = e.target.value; } })),
      it.evidence && h('div', { class: 'evidence' }, it.evidence));
    return row;
  });
  return [
    head('AI 정리 결과 확인'),
    h('div', { class: 'stack' },
      failedBlock(rv.failed),
      h('div', { class: 'panel' },
        h('div', { class: 'row between' }, h('h2', {}, rv.doc.title), h('span', { class: 'ai-mark' }, `${PROVIDER[rv.doc.provider] || 'AI'}가 작성`)),
        summaryBlocks(r)),
      h('div', { class: 'panel' },
        h('div', { class: 'row between' },
          h('h2', {}, `일감 제안 ${num(rv.items.length)}개`),
          h('span', { class: 'hint' }, `${projectName(rv.doc.project_id)}에 등록 · 고쳐서 등록할 수 있습니다`)),
        rows.length ? rows : h('p', { class: 'hint' }, '이 자료에서는 해야 할 일을 찾지 못했습니다. 요약은 정리 기록에 저장됐습니다.'),
        h('div', { class: 'row end' },
          h('button', { class: 'btn', type: 'button', onclick: () => { close(); render(); } }, rows.length ? '등록하지 않고 닫기' : '닫기'),
          rows.length > 0 && submit))),
  ];
}

// ---------- 정리 기록 ----------
function viewDocs() {
  const docs = state.docs.filter(inScope);
  if (!docs.length) {
    return [head('정리 기록'), h('div', { class: 'empty' }, h('div', {}, 'AI로 정리한 요약이 여기에 쌓입니다.'),
      h('button', { class: 'btn', type: 'button', onclick: () => go('inbox') }, 'AI 정리로 가기'))];
  }
  return [head('정리 기록'), h('div', { class: 'stack' }, docs.map((d) => {
    const r = d.result || {}, pending = !d.accepted && (r.tasks || []).length;
    return h('article', { class: 'doc' },
      h('div', { class: 'row between' }, h('h2', {}, d.title),
        h('div', { class: 'row' },
          pending > 0 && h('button', { class: 'btn', type: 'button', onclick: () => { state.inbox.review = buildReview(d, []); go('inbox'); } }, `일감 제안 ${num(pending)}개 확인`),
          confirmButton('삭제', '정말 삭제', async () => { await call('delete_doc', { id: d.id }); toast('기록을 삭제했습니다. 등록한 일감은 남아 있습니다.'); refresh(); }))),
      h('div', { class: 'meta' },
        h('span', {}, d.created_at.slice(0, 16)), h('span', { class: 'tag' }, KIND[d.kind] || d.kind), h('span', {}, d.source_label),
        h('span', { class: 'ai-mark' }, `${PROVIDER[d.provider] || 'AI'}가 작성`),
        d.task_count > 0 && h('span', {}, `등록한 일감 ${num(d.task_count)}개`),
        state.project === 'all' && d.project_id != null && h('span', { class: 'tag project' }, projectName(d.project_id))),
      r.summary && h('p', { style: 'white-space:pre-wrap' }, r.summary),
      ((r.key_points || []).length > 0 || (r.decisions || []).length > 0 || (d.failed || []).length > 0) && h('details', {},
        h('summary', {}, '주요 논의와 결정 사항 보기'),
        summaryBlocks({ key_points: r.key_points, decisions: r.decisions }),
        (d.failed || []).length > 0 && [h('h3', {}, `읽지 못한 항목 ${num(d.failed.length)}개`),
          h('ul', { class: 'bullets' }, d.failed.slice(0, 200).map((f) => h('li', {}, `${f.name}: ${f.reason}`)))]));
  }))];
}

// ---------- 설정 ----------
function viewSettings() {
  const s = state.settings;
  const keyInput = (p) => h('input', { class: 'input', type: 'password', autocomplete: 'off', spellcheck: 'false',
    placeholder: s[`has_${p}_key`] ? '저장됨 · 바꾸려면 새 키 입력' : 'API 키 붙여넣기' });
  const f = {
    provider: select(Object.entries(PROVIDER), s.provider),
    transcriber: select([['openai', 'OpenAI'], ['gemini', 'Gemini']], s.transcriber),
    claude_key: keyInput('claude'), openai_key: keyInput('openai'), gemini_key: keyInput('gemini'),
    claude_model: h('input', { class: 'input', value: s.claude_model }),
    openai_model: h('input', { class: 'input', value: s.openai_model }),
    openai_transcribe_model: h('input', { class: 'input', value: s.openai_transcribe_model }),
    gemini_model: h('input', { class: 'input', value: s.gemini_model }),
  };
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, '설정 저장');
  const section = (p, extra) => h('div', { class: 'panel' },
    h('div', { class: 'row between' }, h('h2', {}, PROVIDER[p]),
      s[`has_${p}_key`] ? h('span', { class: 'tag', style: 'background:var(--ok-soft);color:var(--ok)' }, '키 저장됨') : h('span', { class: 'tag' }, '키 없음')),
    h('div', { class: 'grid2' }, field('API 키', f[`${p}_key`]), field('모델 이름', f[`${p}_model`])),
    extra,
    s[`has_${p}_key`] && h('div', {}, confirmButton('저장된 키 지우기', '정말 지우기', async () => {
      state.settings = await call('save_settings', { settings: s, keys: { [p]: '' } }); toast(`${PROVIDER[p]} 키를 지웠습니다.`); render(); })));
  const form = h('form', { class: 'stack' },
    h('div', { class: 'panel' },
      h('div', { class: 'grid2' }, field('기본으로 쓸 AI', f.provider), field('녹음 받아쓰기', f.transcriber)),
      h('p', { class: 'hint' }, '녹음 파일을 글로 받아쓰는 기능은 OpenAI와 Gemini에만 있습니다. 받아쓴 글의 요약과 일감 추출은 어느 AI로든 됩니다.')),
    section('claude'),
    section('openai', field('받아쓰기 모델 이름', f.openai_transcribe_model)),
    section('gemini'),
    h('div', { class: 'row between' },
      h('span', { class: 'hint' }, 'API 키는 이 컴퓨터의 보안 저장소(Windows 자격 증명 관리자, macOS 키체인)에만 저장됩니다.'), saveBtn));
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (saveBtn.disabled) return;
    saveBtn.disabled = true;
    const keys = {};
    for (const p of Object.keys(PROVIDER)) { const v = f[`${p}_key`].value.trim(); if (v) keys[p] = v; }
    try {
      state.settings = await call('save_settings', { keys, settings: { ...s,
        provider: f.provider.value, transcriber: f.transcriber.value, claude_model: f.claude_model.value,
        openai_model: f.openai_model.value, openai_transcribe_model: f.openai_transcribe_model.value, gemini_model: f.gemini_model.value } });
      toast('설정을 저장했습니다.'); render();
    } catch { saveBtn.disabled = false; }
  });
  return [h('div', { class: 'head' }, h('h1', {}, '설정')), form];
}

// ---------- 그리기 ----------
function projectActions() {
  if (typeof state.project !== 'number' || state.view === 'settings' || state.view === 'inbox') return null;
  const p = state.projects.find((x) => x.id === state.project);
  if (!p) return null;
  return h('div', { class: 'row', style: 'margin-top:24px' },
    h('button', { class: 'btn ghost', type: 'button', onclick: () => openProject(p) }, '프로젝트 이름 바꾸기'),
    confirmButton('프로젝트 삭제', '삭제 확인 · 일감은 미분류로 남습니다', async () => {
      await call('delete_project', { id: p.id }); state.project = 'all'; toast('프로젝트를 삭제했습니다.'); refresh(); }));
}
function render() {
  renderSide();
  const view = { board: viewBoard, calendar: viewCalendar, inbox: viewInbox, docs: viewDocs, settings: viewSettings }[state.view];
  $('main').replaceChildren(...[view(), projectActions()].flat(Infinity).filter(Boolean));
}

// ---------- 이벤트 ----------
async function init() {
  $('add-project').addEventListener('click', () => openProject(null));
  const wt = $('widget-toggle');
  const setWidget = (on) => { wt.textContent = on ? '바탕화면 위젯 끄기' : '바탕화면 위젯 켜기'; };
  if (T) invoke('widget_is_open').then(setWidget);
  wt.addEventListener('click', async () => {
    if (!T) return toast('위젯은 설치된 앱에서만 됩니다.');
    const on = await call('toggle_widget');
    setWidget(on);
    if (on) toast('위젯을 켰습니다. 이 창을 닫아도 위젯은 남아 있습니다.');
  });
  // 다른 프로그램(Claude 연결 등)이 일감을 바꿨을 수 있으니 창으로 돌아올 때 다시 불러온다.
  window.addEventListener('focus', async () => {
    if (document.querySelector('dialog[open]') || !['board', 'calendar'].includes(state.view)) return;
    await loadAll(); render();
  });
  await listen('tasks-changed', async () => {
    if (T) invoke('widget_is_open').then(setWidget);
    // 입력 중인 화면을 건드리지 않도록 보드·캘린더에서만 다시 그린다.
    if (document.querySelector('dialog[open]') || !['board', 'calendar'].includes(state.view)) return;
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
      $('job-msg').textContent = $('job-msg').textContent.split(' — ')[0] + ' — ' + p.message;
    })();
  });
  await listen('job-done', async ({ payload: p }) => {
    state.inbox.job = null;
    await loadAll();
    const doc = state.docs.find((d) => d.id === p.doc_id);
    if (doc) state.inbox.review = buildReview(doc, p.failed);
    state.view = 'inbox';
    toast('정리가 끝났습니다. 일감 제안을 확인해 주세요.');
    render();
  });
  await listen('job-error', ({ payload: p }) => {
    state.inbox.job = null;
    toast(p.message, !p.message.includes('취소'));
    render();
  });
  await listen('tauri://drag-enter', () => { $('drop-veil').hidden = false; });
  await listen('tauri://drag-leave', () => { $('drop-veil').hidden = true; });
  await listen('tauri://drag-drop', ({ payload }) => {
    $('drop-veil').hidden = true;
    if (state.inbox.job || state.inbox.review) return toast('진행 중인 정리를 마친 뒤에 파일을 넣어 주세요.');
    state.view = 'inbox';
    addPaths(payload.paths);
    render();
  });
  try { await refresh(); }
  catch { $('main').replaceChildren(h('div', { class: 'callout error' }, h('span', {}, '데이터를 불러오지 못했습니다.'),
    h('button', { class: 'btn', type: 'button', onclick: () => location.reload() }, '다시 시도'))); }
}
init();
