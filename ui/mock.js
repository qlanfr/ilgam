'use strict';
// 브라우저에서 화면만 미리 볼 때 쓰는 가짜 백엔드. 실제 앱(Tauri)에서는 아무 일도 하지 않는다.
if (!window.__TAURI__) (() => {
  const d = (n) => { const x = new Date(); x.setDate(x.getDate() + n); return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, '0')}-${String(x.getDate()).padStart(2, '0')}`; };
  const handlers = {};
  const emit = (name, payload) => (handlers[name] || []).forEach((fn) => fn({ payload }));
  let seq = 100;
  const db = {
    projects: [{ id: 1, name: '신제품 런칭' }, { id: 2, name: '사무실 이전' }],
    tasks: [
      { id: 1, title: '견적서 최종본 보내기', description: '', status: 'todo', priority: 'high', assignee: '김민지', start_date: null, due_date: d(0), due_time: '15:00', doc_id: 1, project_id: 1 },
      { id: 2, title: '런칭 행사 장소 예약', description: '', status: 'todo', priority: 'medium', assignee: '박준호', start_date: null, due_date: d(3), due_time: null, doc_id: 1, project_id: 1 },
      { id: 3, title: '상세페이지 시안 검토', description: '', status: 'doing', priority: 'medium', assignee: '김민지', start_date: null, due_date: d(-2), due_time: null, doc_id: null, project_id: 1 },
      { id: 4, title: '이사 업체 3곳 비교', description: '', status: 'doing', priority: 'low', assignee: '', start_date: null, due_date: d(9), due_time: null, doc_id: null, project_id: 2 },
      { id: 5, title: '인터넷 이전 신청', description: '', status: 'done', priority: 'medium', assignee: '박준호', start_date: null, due_date: d(-5), due_time: null, doc_id: null, project_id: 2 },
      { id: 6, title: '세금계산서 발행', description: '', status: 'todo', priority: 'medium', assignee: '', start_date: null, due_date: null, due_time: null, doc_id: null, project_id: null },
    ],
    docs: [{ id: 1, kind: 'transcript', title: '런칭 준비 주간 회의', source_label: '파일 1개', provider: 'claude', file_count: 1, failed: [], accepted: true, created_at: '2026-12-14 10:30:00', task_count: 2, project_id: 1,
      result: { title: '런칭 준비 주간 회의', summary: '런칭 일정을 1월 둘째 주로 확정했다. 행사 장소는 이번 주 안에 예약하고, 견적서는 오늘까지 거래처에 보내기로 했다.', key_points: ['런칭 일정 확정', '행사 장소 후보 2곳'], decisions: ['런칭은 1월 둘째 주'], tasks: [] } }],
    settings: { provider: 'claude', transcriber: 'openai', claude_model: 'claude-opus-5-5', openai_model: 'gpt-6.3-astra', openai_transcribe_model: 'gpt-transcribe', openai_diarize_model: 'gpt-4o-transcribe-diarize', gemini_model: 'gemini-3.8-flash', has_claude_key: true, has_openai_key: false, has_gemini_key: false },
  };
  // 스토어 스크린샷용: ?shot=board|calendar|inbox|review|settings (&lang=en이면 예시 데이터도 영어로)
  const query = new URLSearchParams(location.search);
  const shot = query.get('shot');
  if (shot) {
    db.docs.unshift({ id: 2, kind: 'transcript', title: '런칭 준비 주간 회의 (녹음)', source_label: '파일 1개', provider: 'claude', file_count: 1, failed: [], accepted: false, created_at: '2026-12-21 10:30:00', task_count: 0, project_id: 1,
      result: { title: '런칭 준비 주간 회의 (녹음)', summary: '런칭 일정을 1월 둘째 주로 확정했다. 화자 A가 오늘까지 견적서를 보내고, 화자 B가 이번 주 안에 행사 장소를 예약하기로 했다.', key_points: ['런칭 일정 확정', '행사 장소 후보 2곳 비교', '상세페이지 시안은 다음 회의에서 검토'], decisions: ['런칭은 1월 둘째 주', '행사 장소는 이번 주 안에 예약'],
        tasks: [
          { title: '견적서 최종본 보내기', description: '', assignee: '화자 A', due_date: d(0), due_time: '15:00', priority: 'high', evidence: '화자 A: 견적서는 제가 오늘 세 시까지 보낼게요.' },
          { title: '런칭 행사 장소 예약', description: '', assignee: '화자 B', due_date: d(3), due_time: null, priority: 'medium', evidence: '화자 B: 장소는 제가 금요일까지 예약하겠습니다.' },
          { title: '상세페이지 시안 공유', description: '', assignee: '화자 A', due_date: d(6), due_time: null, priority: 'medium', evidence: '화자 A: 시안은 다음 회의 전에 공유할게요.' },
        ] } });
    if (query.get('lang') === 'en') {
      const en = { '런칭 준비 주간 회의 (녹음)': 'Weekly launch sync (recording)', '런칭 준비 주간 회의': 'Weekly launch sync', '신제품 런칭': 'Product launch', '사무실 이전': 'Office move',
        '견적서 최종본 보내기': 'Send the final quote', '런칭 행사 장소 예약': 'Book the launch venue', '상세페이지 시안 검토': 'Review product page draft', '이사 업체 3곳 비교': 'Compare three movers', '인터넷 이전 신청': 'Transfer the internet line', '세금계산서 발행': 'Issue the tax invoice', '상세페이지 시안 공유': 'Share the product page draft',
        '김민지': 'Mina Kim', '박준호': 'Jun Park', '파일 1개': '1 file',
        '런칭 일정을 1월 둘째 주로 확정했다. 화자 A가 오늘까지 견적서를 보내고, 화자 B가 이번 주 안에 행사 장소를 예약하기로 했다.': 'The launch is set for the second week of January. Speaker A will send the quote today, and Speaker B will book the venue this week.',
        '런칭 일정을 1월 둘째 주로 확정했다. 행사 장소는 이번 주 안에 예약하고, 견적서는 오늘까지 거래처에 보내기로 했다.': 'The launch is set for the second week of January. The venue will be booked this week and the quote goes out today.',
        '런칭 일정 확정': 'Launch date confirmed', '행사 장소 후보 2곳 비교': 'Two venue options compared', '행사 장소 후보 2곳': 'Two venue options', '상세페이지 시안은 다음 회의에서 검토': 'Product page draft to be reviewed next meeting',
        '런칭은 1월 둘째 주': 'Launch in the second week of January', '행사 장소는 이번 주 안에 예약': 'Book the venue this week',
        '화자 A: 견적서는 제가 오늘 세 시까지 보낼게요.': "Speaker A: I'll send the quote by three today.", '화자 B: 장소는 제가 금요일까지 예약하겠습니다.': "Speaker B: I'll book the venue by Friday.", '화자 A: 시안은 다음 회의 전에 공유할게요.': "Speaker A: I'll share the draft before the next meeting.",
        '화자 A': 'Speaker A', '화자 B': 'Speaker B' };
      let text = JSON.stringify([db.projects, db.tasks, db.docs]);
      for (const k of Object.keys(en).sort((a, b) => b.length - a.length)) text = text.split(JSON.stringify(k).slice(1, -1)).join(JSON.stringify(en[k]).slice(1, -1));
      [db.projects, db.tasks, db.docs] = JSON.parse(text);
    }
    window.addEventListener('load', () => setTimeout(() => {
      if (shot === 'inbox') state.inbox.text = query.get('lang') === 'en'
        ? "In today's meeting we set the launch for the second week of January.\nMina will send the final quote by three this afternoon.\nJun will book the venue by Friday.\nThe product page draft will be shared before the next meeting."
        : '오늘 회의에서 런칭 일정을 1월 둘째 주로 정했습니다.\n견적서 최종본은 민지 님이 오늘 오후 세 시까지 보내기로 했습니다.\n행사 장소는 준호 님이 금요일까지 예약합니다.\n상세페이지 시안은 다음 회의 전에 공유하기로 했습니다.';
      if (shot === 'review') { state.inbox.review = buildReview(state.docs.find((x) => !x.accepted), []); state.view = 'inbox'; } else state.view = shot;
      render();
    }, 500));
  }
  // 스토어판에는 기본 모델이 들어 있다. 그래서 스토어 스크린샷에서는 받아 둔 상태로 보인다.
  const MODELS = [{ id: 'small', size: 190085487, ready: !!shot, bundled: !!shot, downloading: false }, { id: 'turbo', size: 574041195, ready: false, bundled: false, downloading: false }];
  let notes = [];
  const DRAFT = 'mock-draft'; // 새로 고쳐도 남도록 브라우저 저장소에 둔다
  const api = {
    get_draft: () => (shot ? '' : sessionStorage.getItem(DRAFT) || ''),
    save_draft: ({ text }) => { if (!shot) sessionStorage.setItem(DRAFT, text); },
    list_projects: () => db.projects.map((p) => ({ ...p, open_count: db.tasks.filter((t) => t.project_id === p.id && t.status !== 'done').length })),
    save_project: ({ id, name }) => { if (id) { db.projects.find((p) => p.id === id).name = name; return id; } db.projects.push({ id: ++seq, name }); return seq; },
    delete_project: ({ id }) => { db.projects = db.projects.filter((p) => p.id !== id); db.tasks.forEach((t) => { if (t.project_id === id) t.project_id = null; }); },
    list_tasks: () => db.tasks,
    save_task: ({ task }) => { if (!task.title.trim()) throw '제목을 입력해 주세요.'; if (task.id) Object.assign(db.tasks.find((t) => t.id === task.id), task); else db.tasks.push({ ...task, id: ++seq, doc_id: null }); return task; },
    set_task_status: ({ id, status }) => { db.tasks.find((t) => t.id === id).status = status; },
    delete_task: ({ id }) => { db.tasks = db.tasks.filter((t) => t.id !== id); },
    list_docs: () => db.docs,
    rename_speakers: ({ doc, names }) => {
      const d = db.docs.find((x) => x.id === doc);
      let text = JSON.stringify([d.title, d.result]);
      for (const n of names) text = text.split(n.from).join(n.to);
      [d.title, d.result] = JSON.parse(text);
      return d;
    },
    delete_doc: ({ id }) => { db.docs = db.docs.filter((x) => x.id !== id); },
    accept_tasks: ({ doc, tasks }) => { const dd = db.docs.find((x) => x.id === doc); dd.accepted = true; dd.task_count = tasks.length; tasks.forEach((t) => db.tasks.push({ ...t, id: ++seq, doc_id: doc, project_id: dd.project_id, start_date: null })); return tasks.length; },
    // 받아쓰기 엔진은 백엔드(lib.rs의 decide)와 같은 규칙으로 정한다. ?stt=unsupported이면 이 컴퓨터에서 돌릴 수 없는 경우를 흉내 낸다.
    get_settings: () => {
      const s = db.settings, cloud = s.has_openai_key || s.has_gemini_key;
      s.local_model ||= 'small'; s.local_lang ||= '';
      s.cloud_transcriber = s.transcriber === 'local' ? s.cloud_transcriber || 'openai' : s.transcriber;
      s.has_local_model = MODELS.some((m) => m.ready);
      s.stt_local_reason = query.get('stt') === 'unsupported' ? '이 컴퓨터에서 받아쓰려면 macOS 13.3 이상이 필요합니다. 설정에서 OpenAI나 Gemini를 고르고 키를 넣으면 지금도 받아쓸 수 있습니다.' : '';
      const local = s.stt_local_reason ? 'none' : s.has_local_model ? 'local' : 'need';
      const pick = s.transcriber !== 'local' && cloud ? 'cloud' : local;
      s.stt_engine = pick === 'need' ? 'none' : pick;
      s.stt_need_model = pick === 'need';
      return s;
    },
    save_settings: ({ settings, keys }) => {
      const kept = api.get_settings().cloud_transcriber;
      Object.assign(db.settings, settings, { cloud_transcriber: kept });
      for (const p in keys) db.settings[`has_${p}_key`] = !!keys[p];
      return api.get_settings();
    },
    scan_paths: ({ paths }) => ({ total: paths.length, text: 0, image: paths.length, pdf: 0, audio: 0, skipped: 0, bytes: 0 }),
    cancel_analysis: () => {},
    app_info: () => ({ version: '0.3.1', updater: !shot, sponsor: !shot, exe: 'C:\\Users\\me\\AppData\\Local\\Ilgam\\ilgam.exe' }),
    check_update: () => (shot ? null : { version: '9.9.9' }),
    install_update: () => new Promise((res) => { let d = 0; const t = setInterval(() => { d += 25; emit('update-progress', { done: d, total: 100 }); if (d >= 100) { clearInterval(t); res(); } }, 400); }),
    open_link: () => {},
    transcribe_recording: () => new Promise((res) => setTimeout(() => res('화자 A: (미리보기) 견적서는 제가 오늘 보낼게요.\n화자 B: (미리보기) 네, 장소는 제가 예약하겠습니다.'), 1500)),
    transcribe_chunk: () => '(미리보기) 받아쓴 문장입니다.',
    local_models: () => MODELS,
    download_model: ({ id }) => new Promise((res) => { const m = MODELS.find((x) => x.id === id); let d = 0;
      const t = setInterval(() => { d += m.size / 8; emit('model-progress', { id, done: Math.min(d, m.size), total: m.size }); if (d >= m.size) { clearInterval(t); m.ready = true; res(); } }, 350); }),
    cancel_model_download: () => {},
    delete_model: ({ id }) => { MODELS.find((x) => x.id === id).ready = false; },
    save_note: ({ kind, text, project }) => { notes.unshift({ id: ++seq, kind, title: text.trim().split('\n')[0].slice(0, 60), chars: text.trim().length, preview: text.slice(0, 200), body: text.trim(), done: false, created_at: '2026-12-23 10:00:00', project_id: project }); return seq; },
    list_notes: () => [...notes.filter((n) => !n.done), ...notes.filter((n) => n.done)],
    take_note: ({ id, draft }) => {
      const n = notes.find((x) => x.id === id);
      if (!n) throw '넘긴 글을 찾지 못했습니다.';
      if (!n.done) notes = notes.filter((x) => x.id !== id);
      const text = draft.trim() ? `${draft.trimEnd()}\n\n${n.body}` : n.body;
      api.save_draft({ text });
      return text;
    },
    delete_note: ({ id }) => { notes = notes.filter((n) => n.id !== id); },
    start_analysis: ({ input }) => {
      const job_id = 'job-mock';
      let n = 0;
      const timer = setInterval(() => {
        n += 1;
        emit('job-progress', { job_id, stage: n < 3 ? 'read' : 'analyze', done: n < 3 ? n : n - 2, total: n < 3 ? 2 : 4, message: n < 3 ? '파일 읽는 중' : 'AI가 읽는 중' });
        if (n < 6) return;
        clearInterval(timer);
        const id = ++seq;
        db.docs.unshift({ id, kind: input.kind, title: '거래처 단톡방 정리', source_label: '붙여넣기', provider: 'claude', file_count: 0, failed: [], accepted: false, created_at: '2026-12-15 09:10:00', task_count: 0, project_id: input.project_id,
          result: { title: '거래처 단톡방 정리', summary: '샘플 발송 일정과 미팅 날짜를 조율했다. 샘플은 금요일까지 보내고, 미팅은 다음 주 화요일 오후 2시로 잡았다.', key_points: ['샘플 발송 일정', '미팅 일정 조율'], decisions: ['미팅은 화요일 14시'],
            tasks: [
              { title: '샘플 3종 택배 발송', description: '', assignee: '김민지', due_date: d(3), due_time: null, priority: 'high', evidence: '금요일까지 샘플 보내주시면 됩니다' },
              { title: '거래처 미팅 참석', description: '', assignee: '', due_date: d(7), due_time: '14:00', priority: 'medium', evidence: '다음주 화요일 2시 어떠세요?' },
            ] } });
        emit('job-done', { job_id, doc_id: id, failed: [{ name: 'IMG_0412.heic', reason: '지원하지 않는 형식입니다.' }] });
      }, 500);
      return job_id;
    },
  };
  window.__MOCK__ = {
    // 콘솔에서 바깥 일을 흉내 낼 때 쓴다: __MOCK__.finishNotes()는 Claude 앱이 넘긴 글을 모두 정리한 것처럼 만든다.
    api, emit, finishNotes: () => notes.forEach((n) => { n.done = true; }),
    invoke: async (cmd, args) => JSON.parse(JSON.stringify((await api[cmd](args || {})) ?? null)),
    listen: async (name, fn) => { (handlers[name] ||= []).push(fn); },
  };
})();
