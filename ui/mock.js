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
  const api = {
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
    get_settings: () => db.settings,
    save_settings: ({ settings, keys }) => { Object.assign(db.settings, settings); for (const p in keys) db.settings[`has_${p}_key`] = !!keys[p]; return db.settings; },
    scan_paths: ({ paths }) => ({ total: paths.length, text: 0, image: paths.length, pdf: 0, audio: 0, skipped: 0, bytes: 0 }),
    cancel_analysis: () => {},
    app_info: () => ({ version: '0.2.0', updater: true, sponsor: true }),
    check_update: () => ({ version: '9.9.9' }),
    install_update: () => new Promise((res) => { let d = 0; const t = setInterval(() => { d += 25; emit('update-progress', { done: d, total: 100 }); if (d >= 100) { clearInterval(t); res(); } }, 400); }),
    open_link: () => {},
    transcribe_recording: () => new Promise((res) => setTimeout(() => res('화자 A: (미리보기) 견적서는 제가 오늘 보낼게요.\n화자 B: (미리보기) 네, 장소는 제가 예약하겠습니다.'), 1500)),
    transcribe_chunk: () => '(미리보기) 받아쓴 문장입니다.',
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
    invoke: async (cmd, args) => JSON.parse(JSON.stringify((await api[cmd](args || {})) ?? null)),
    listen: async (name, fn) => { (handlers[name] ||= []).push(fn); },
  };
})();
